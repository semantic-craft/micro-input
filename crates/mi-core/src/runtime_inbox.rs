//! Bounded work queues and wakeups for the workbench event loop.
use crate::runtime::{HardwareLoopEvent, LiveSessionSource};
use mi_session::InputEventKind;
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::Notify;

pub(crate) const INPUT_CAPACITY: usize = 256;
pub(crate) const INPUT_BATCH: usize = 32;
pub(crate) const CONTROL_BATCH: usize = 10;
pub(crate) const V070_PROFILE_LAYER_CAPACITY: usize = 16;
pub(crate) const CHEAT_SHEET_NOTIF_CAPACITY: usize = 16;
pub(crate) const AGENT_RPC_CAPACITY: usize = 16;

pub(crate) struct AgentReplySender(
    std::sync::mpsc::SyncSender<mi_ipc::agent_protocol::AgentRpcResponse>,
);

impl AgentReplySender {
    pub(crate) fn send(self, response: mi_ipc::agent_protocol::AgentRpcResponse) {
        let _ = self.0.send(response);
    }
}

pub(crate) fn agent_reply_channel() -> (
    AgentReplySender,
    std::sync::mpsc::Receiver<mi_ipc::agent_protocol::AgentRpcResponse>,
) {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    (AgentReplySender(tx), rx)
}

const RPC_PENDING: u8 = 0;
const RPC_CLAIMED: u8 = 1;
const RPC_CANCELLED: u8 = 2;

#[derive(Clone, Default)]
pub(crate) struct AgentRpcClaim(Arc<AtomicU8>);

impl AgentRpcClaim {
    pub(crate) fn new() -> Self {
        Self(Arc::new(AtomicU8::new(RPC_PENDING)))
    }

    pub(crate) fn try_claim(&self) -> bool {
        self.0
            .compare_exchange(
                RPC_PENDING,
                RPC_CLAIMED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    pub(crate) fn try_cancel(&self) -> bool {
        self.0
            .compare_exchange(
                RPC_PENDING,
                RPC_CANCELLED,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    #[cfg(test)]
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire) == RPC_CANCELLED
    }
}

pub(crate) struct PendingAgentRpc {
    pub request: mi_ipc::agent_protocol::AgentRpcRequest,
    pub reply: AgentReplySender,
    pub claim: AgentRpcClaim,
}

impl PendingAgentRpc {
    pub(crate) fn try_claim(&self) -> bool {
        self.claim.try_claim()
    }

    #[cfg(test)]
    pub(crate) fn is_cancelled(&self) -> bool {
        self.claim.is_cancelled()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentRpcEnqueueError {
    Closed,
    Busy,
}

fn detach_if_preview_started(event: HardwareLoopEvent) {
    if let HardwareLoopEvent::LightingPreviewStarted {
        result: Ok(handle), ..
    } = event
    {
        handle.detach_on_drop();
    }
}

#[derive(Default)]
struct Pending {
    session: Option<u64>,
    input: VecDeque<HardwareLoopEvent>,
    cheat_sheet_notifications: VecDeque<HardwareLoopEvent>,
    source_closed: bool,
    closed: bool,
    gap: Option<HardwareLoopEvent>,
    disconnected: Option<HardwareLoopEvent>,
    discovery: Option<HardwareLoopEvent>,
    acceptance: Option<HardwareLoopEvent>,
    antigravity_candidates: Option<HardwareLoopEvent>,
    codex_candidates: Option<HardwareLoopEvent>,
    v070_capability: Option<HardwareLoopEvent>,
    v070_profile_layer: VecDeque<HardwareLoopEvent>,
    encoder_hold_timer: Option<HardwareLoopEvent>,
    lighting_preview_started: Option<HardwareLoopEvent>,
    lighting_preview_ended: Option<HardwareLoopEvent>,
    agent_rpc: VecDeque<PendingAgentRpc>,
}

impl Pending {
    fn has_any(&self) -> bool {
        !self.input.is_empty()
            || !self.cheat_sheet_notifications.is_empty()
            || self.gap.is_some()
            || self.disconnected.is_some()
            || self.discovery.is_some()
            || self.acceptance.is_some()
            || self.antigravity_candidates.is_some()
            || self.codex_candidates.is_some()
            || self.v070_capability.is_some()
            || !self.v070_profile_layer.is_empty()
            || self.encoder_hold_timer.is_some()
            || self.lighting_preview_started.is_some()
            || self.lighting_preview_ended.is_some()
            || !self.agent_rpc.is_empty()
    }
}

pub(crate) type WakeHook = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Default)]
pub(crate) struct RuntimeInbox {
    pending: Arc<Mutex<Pending>>,
    ready: Arc<Notify>,
    wake_hook: Arc<Mutex<Option<WakeHook>>>,
    wake_signaled: Arc<AtomicBool>,
}

impl RuntimeInbox {
    pub(crate) fn set_wake_callback(&self, hook: Option<WakeHook>) {
        let measured = hook.map(|callback| {
            Arc::new(move || {
                mi_macos::perf::inc_main_wake_signals();
                callback();
            }) as WakeHook
        });
        *self.wake_hook.lock().unwrap() = measured;
    }

    pub(crate) fn notify_wake(&self) {
        if !self.wake_signaled.swap(true, Ordering::SeqCst) {
            let hook = self.wake_hook.lock().unwrap().clone();
            if let Some(cb) = hook {
                cb();
            }
        }
    }

    pub(crate) fn reset_wake_signal(&self) {
        self.wake_signaled.store(false, Ordering::SeqCst);
    }

    pub(crate) fn has_pending(&self) -> bool {
        self.pending.lock().unwrap().has_any()
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.pending.lock().unwrap().closed
    }

    pub(crate) fn send_agent_rpc(&self, rpc: PendingAgentRpc) -> Result<(), AgentRpcEnqueueError> {
        {
            let mut pending = self.pending.lock().unwrap();
            if pending.closed {
                return Err(AgentRpcEnqueueError::Closed);
            }
            if pending.agent_rpc.len() >= AGENT_RPC_CAPACITY {
                return Err(AgentRpcEnqueueError::Busy);
            }
            pending.agent_rpc.push_back(rpc);
        }
        self.ready.notify_one();
        self.notify_wake();
        Ok(())
    }

    pub(crate) fn take_agent_rpcs(&self) -> Vec<PendingAgentRpc> {
        self.wake_signaled.store(false, Ordering::SeqCst);
        let mut pending = self.pending.lock().unwrap();
        pending.agent_rpc.drain(..).collect()
    }
    pub(crate) fn open_source(&self, session_id: u64) {
        let mut pending = self.pending.lock().unwrap();
        pending.session = Some(session_id);
        pending.input.clear();
        pending.cheat_sheet_notifications.clear();
        pending.gap = None;
        pending.disconnected = None;
        pending.acceptance = None;
        pending.v070_capability = None;
        pending.v070_profile_layer.clear();
        pending.encoder_hold_timer = None;
        pending.source_closed = false;
    }

    pub(crate) fn source_closed(&self, session_id: u64) -> bool {
        let pending = self.pending.lock().unwrap();
        pending.closed || (pending.session == Some(session_id) && pending.source_closed)
    }

    pub(crate) fn close(&self) {
        let stale_started = {
            let mut pending = self.pending.lock().unwrap();
            let stale = pending.lighting_preview_started.take();
            *pending = Pending {
                closed: true,
                ..Pending::default()
            };
            stale
        };
        if let Some(event) = stale_started {
            detach_if_preview_started(event);
        }
        self.ready.notify_waiters();
    }

    pub(crate) fn send(&self, event: HardwareLoopEvent) -> Result<(), ()> {
        let mut pending = self.pending.lock().unwrap();
        if pending.closed {
            drop(pending);
            detach_if_preview_started(event);
            return Err(());
        }
        let mut discarded: Option<HardwareLoopEvent> = None;
        let mut accepted = false;
        match event {
            HardwareLoopEvent::Input(mut input) => {
                if pending.session != Some(input.session_id) || pending.source_closed {
                    return Ok(());
                }
                if input.kind == InputEventKind::InputStreamGap
                    || pending.input.len() == INPUT_CAPACITY
                {
                    input.lost_count = input.lost_count.saturating_add(
                        pending.input.len() as u64
                            + u64::from(input.kind != InputEventKind::InputStreamGap),
                    );
                    input.kind = InputEventKind::InputStreamGap;
                    pending.input.clear();
                    pending.source_closed = true;
                    pending.gap = Some(HardwareLoopEvent::Input(input));
                } else {
                    pending.input.push_back(HardwareLoopEvent::Input(input));
                }
                accepted = true;
            }
            HardwareLoopEvent::Disconnected { session_id } => {
                if pending.session != Some(session_id) {
                    return Ok(());
                }
                pending.source_closed = true;
                pending.input.clear();
                pending.encoder_hold_timer = None;
                pending.disconnected = Some(HardwareLoopEvent::Disconnected { session_id });
                accepted = true;
            }
            event @ HardwareLoopEvent::HardwareAutoAccepted { session_id, .. } => {
                if pending.session == Some(session_id) {
                    pending.acceptance = Some(event);
                    accepted = true;
                }
            }
            event @ HardwareLoopEvent::DiscoveryChanged { epoch } => {
                if !matches!(&pending.discovery, Some(HardwareLoopEvent::DiscoveryChanged { epoch: old }) if *old > epoch)
                {
                    pending.discovery = Some(event);
                    accepted = true;
                }
            }
            event @ HardwareLoopEvent::LiveCandidatesUpdated { epoch, source, .. } => {
                let target = match source {
                    LiveSessionSource::Antigravity => &mut pending.antigravity_candidates,
                    LiveSessionSource::Codex => &mut pending.codex_candidates,
                };
                if !matches!(target, Some(HardwareLoopEvent::LiveCandidatesUpdated { epoch: old, .. }) if *old > epoch)
                {
                    *target = Some(event);
                    accepted = true;
                }
            }
            event @ HardwareLoopEvent::V070CapabilityOutcome { seq, .. } => {
                let replace = match &pending.v070_capability {
                    Some(HardwareLoopEvent::V070CapabilityOutcome { seq: old, .. }) => {
                        *old == 0 || (seq != 0 && seq >= *old)
                    }
                    _ => true,
                };
                if replace {
                    pending.v070_capability = Some(event);
                    accepted = true;
                }
            }
            event @ HardwareLoopEvent::V070ProfileLayerChanged { .. } => {
                if pending.v070_profile_layer.len() >= V070_PROFILE_LAYER_CAPACITY {
                    pending.v070_profile_layer.pop_front();
                }
                pending.v070_profile_layer.push_back(event);
                accepted = true;
            }
            event @ HardwareLoopEvent::CheatSheetNotification { .. } => {
                if pending.cheat_sheet_notifications.len() >= CHEAT_SHEET_NOTIF_CAPACITY {
                    pending.cheat_sheet_notifications.pop_front();
                }
                pending.cheat_sheet_notifications.push_back(event);
                accepted = true;
            }
            event @ HardwareLoopEvent::EncoderHoldTimer { session_id, .. } => {
                if (pending.session.is_none() || pending.session == Some(session_id))
                    && !pending.source_closed
                {
                    pending.encoder_hold_timer = Some(event);
                    accepted = true;
                }
            }
            event @ HardwareLoopEvent::LightingPreviewStarted { generation, .. } => {
                let keep_existing = matches!(
                    &pending.lighting_preview_started,
                    Some(HardwareLoopEvent::LightingPreviewStarted { generation: old, .. }) if *old > generation
                );
                if keep_existing {
                    discarded = Some(event);
                } else {
                    discarded = pending.lighting_preview_started.replace(event);
                    accepted = true;
                }
            }
            event @ HardwareLoopEvent::LightingPreviewEnded { generation } => {
                if !matches!(
                    &pending.lighting_preview_ended,
                    Some(HardwareLoopEvent::LightingPreviewEnded { generation: old }) if *old > generation
                ) {
                    pending.lighting_preview_ended = Some(event);
                    accepted = true;
                }
            }
        }
        drop(pending);
        if let Some(stale) = discarded {
            detach_if_preview_started(stale);
        }
        if accepted {
            self.ready.notify_one();
            self.notify_wake();
        }
        Ok(())
    }

    pub(crate) fn take_batch(&self) -> Vec<HardwareLoopEvent> {
        self.wake_signaled.store(false, Ordering::SeqCst);
        let mut pending = self.pending.lock().unwrap();
        let mut batch = Vec::with_capacity(
            CONTROL_BATCH
                + INPUT_BATCH
                + pending.v070_profile_layer.len()
                + pending.cheat_sheet_notifications.len(),
        );
        for event in [
            pending.gap.take(),
            pending.disconnected.take(),
            pending.acceptance.take(),
            pending.discovery.take(),
            pending.antigravity_candidates.take(),
            pending.codex_candidates.take(),
            pending.v070_capability.take(),
        ]
        .into_iter()
        .flatten()
        {
            batch.push(event);
        }
        batch.extend(pending.v070_profile_layer.drain(..));
        for event in [
            pending.encoder_hold_timer.take(),
            pending.lighting_preview_ended.take(),
            pending.lighting_preview_started.take(),
        ]
        .into_iter()
        .flatten()
        {
            batch.push(event);
        }
        for _ in 0..INPUT_BATCH {
            let Some(event) = pending.input.pop_front() else {
                break;
            };
            batch.push(event);
        }
        batch.extend(pending.cheat_sheet_notifications.drain(..));
        batch
    }

    pub(crate) async fn recv(&self) -> HardwareLoopEvent {
        loop {
            let ready = self.ready.notified();
            {
                let mut pending = self.pending.lock().unwrap();
                if let Some(event) = pending
                    .gap
                    .take()
                    .or_else(|| pending.disconnected.take())
                    .or_else(|| pending.acceptance.take())
                    .or_else(|| pending.discovery.take())
                    .or_else(|| pending.antigravity_candidates.take())
                    .or_else(|| pending.codex_candidates.take())
                    .or_else(|| pending.v070_capability.take())
                    .or_else(|| pending.v070_profile_layer.pop_front())
                    .or_else(|| pending.encoder_hold_timer.take())
                    .or_else(|| pending.lighting_preview_ended.take())
                    .or_else(|| pending.lighting_preview_started.take())
                    .or_else(|| pending.input.pop_front())
                    .or_else(|| pending.cheat_sheet_notifications.pop_front())
                {
                    return event;
                }
            }
            ready.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mi_session::InputEvent;

    fn input(session_id: u64) -> HardwareLoopEvent {
        HardwareLoopEvent::Input(InputEvent {
            session_id,
            board_layer: None,
            sequence: 1,
            ingress_sequence: 1,
            radial_center: None,
            radial_position: None,
            timestamp_ms: 0,
            kind: InputEventKind::Pressed,
            logical_switch: None,
            binding_id: Some("AG11".into()),
            physical_control: None,
            keycap_group: None,
            action_role: None,
            lost_count: 0,
            action_eligible: true,
        })
    }

    #[test]
    fn overflow_discards_backlog_and_delivers_loss_disconnect_and_control() {
        let inbox = RuntimeInbox::default();
        inbox.open_source(7);
        for _ in 0..INPUT_CAPACITY {
            inbox.send(input(7)).unwrap();
        }
        inbox
            .send(HardwareLoopEvent::DiscoveryChanged { epoch: 4 })
            .unwrap();
        inbox.send(input(7)).unwrap();
        inbox
            .send(HardwareLoopEvent::Disconnected { session_id: 7 })
            .unwrap();
        let batch = inbox.take_batch();
        assert_eq!(batch.len(), 3);
        assert!(
            matches!(&batch[0], HardwareLoopEvent::Input(event) if event.kind == InputEventKind::InputStreamGap && event.lost_count == INPUT_CAPACITY as u64 + 1)
        );
        assert!(matches!(
            batch[1],
            HardwareLoopEvent::Disconnected { session_id: 7 }
        ));
        assert!(matches!(
            batch[2],
            HardwareLoopEvent::DiscoveryChanged { epoch: 4 }
        ));
        inbox.send(input(7)).unwrap();
        assert!(
            inbox.take_batch().is_empty(),
            "consuming gap never reopens the lost source"
        );
    }

    #[test]
    fn input_batches_are_bounded_and_old_sources_cannot_close_a_replacement() {
        let inbox = RuntimeInbox::default();
        inbox.open_source(1);
        inbox.send(input(1)).unwrap();
        inbox.open_source(2);
        inbox
            .send(HardwareLoopEvent::Disconnected { session_id: 1 })
            .unwrap();
        inbox.send(input(1)).unwrap();
        for _ in 0..INPUT_CAPACITY {
            inbox.send(input(2)).unwrap();
        }
        for _ in 0..INPUT_CAPACITY / INPUT_BATCH {
            let batch = inbox.take_batch();
            assert_eq!(batch.len(), INPUT_BATCH);
            assert!(batch.iter().all(|event| matches!(event, HardwareLoopEvent::Input(input) if input.session_id == 2 && input.kind == InputEventKind::Pressed)));
        }
        assert!(inbox.take_batch().is_empty());
    }

    #[test]
    fn control_updates_coalesce_without_reviving_an_old_epoch() {
        let inbox = RuntimeInbox::default();
        for epoch in 0..1000 {
            inbox
                .send(HardwareLoopEvent::DiscoveryChanged { epoch })
                .unwrap();
            inbox
                .send(HardwareLoopEvent::LiveCandidatesUpdated {
                    epoch,
                    source: LiveSessionSource::Antigravity,
                    catalog: None,
                })
                .unwrap();
            inbox
                .send(HardwareLoopEvent::LiveCandidatesUpdated {
                    epoch,
                    source: LiveSessionSource::Codex,
                    catalog: None,
                })
                .unwrap();
        }
        inbox
            .send(HardwareLoopEvent::DiscoveryChanged { epoch: 0 })
            .unwrap();
        let batch = inbox.take_batch();
        assert_eq!(batch.len(), 3);
        assert!(matches!(
            batch[0],
            HardwareLoopEvent::DiscoveryChanged { epoch: 999 }
        ));
        assert!(matches!(
            batch[1],
            HardwareLoopEvent::LiveCandidatesUpdated {
                epoch: 999,
                source: LiveSessionSource::Antigravity,
                ..
            }
        ));
        assert!(matches!(
            batch[2],
            HardwareLoopEvent::LiveCandidatesUpdated {
                epoch: 999,
                source: LiveSessionSource::Codex,
                ..
            }
        ));
        inbox.close();
        assert!(
            inbox.send(input(2)).is_err(),
            "background publishers terminate after owner teardown"
        );
    }

    #[test]
    fn v070_capability_coalescing_preserves_command_outcomes_over_snapshots() {
        let inbox = RuntimeInbox::default();
        let outcome = |seq| HardwareLoopEvent::V070CapabilityOutcome {
            session_id: 1,
            seq,
            result: Ok(crate::v070_hardware::V070BridgeOutcome::ProfileLayer {
                profile_index: Some(1),
                layer_index: 2,
            }),
        };

        inbox.send(outcome(1)).unwrap();
        inbox.send(outcome(0)).unwrap();
        let batch = inbox.take_batch();
        assert_eq!(batch.len(), 1);
        assert!(matches!(
            batch[0],
            HardwareLoopEvent::V070CapabilityOutcome { seq: 1, .. }
        ));

        inbox.send(outcome(1)).unwrap();
        inbox.send(outcome(2)).unwrap();
        let batch = inbox.take_batch();
        assert_eq!(batch.len(), 1);
        assert!(matches!(
            batch[0],
            HardwareLoopEvent::V070CapabilityOutcome { seq: 2, .. }
        ));

        inbox.send(outcome(0)).unwrap();
        inbox.send(outcome(1)).unwrap();
        let batch = inbox.take_batch();
        assert_eq!(batch.len(), 1);
        assert!(matches!(
            batch[0],
            HardwareLoopEvent::V070CapabilityOutcome { seq: 1, .. }
        ));
    }

    #[test]
    fn cheat_sheet_notifications_bypass_session_filter_preserve_fifo_and_bound_at_16() {
        let inbox = RuntimeInbox::default();
        inbox.open_source(1);

        for (seq, kind) in [
            (10, crate::CheatSheetNotificationKind::Show),
            (11, crate::CheatSheetNotificationKind::Hide),
            (12, crate::CheatSheetNotificationKind::Toggle),
        ] {
            inbox
                .send(HardwareLoopEvent::CheatSheetNotification {
                    session_id: 99,
                    ingress_sequence: seq,
                    kind,
                })
                .unwrap();
        }
        let batch = inbox.take_batch();
        assert_eq!(batch.len(), 3);
        let kinds: Vec<_> = batch
            .iter()
            .map(|e| match e {
                HardwareLoopEvent::CheatSheetNotification {
                    session_id,
                    ingress_sequence,
                    kind,
                } => (*session_id, *ingress_sequence, *kind),
                other => panic!("unexpected event: {other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                (99, 10, crate::CheatSheetNotificationKind::Show),
                (99, 11, crate::CheatSheetNotificationKind::Hide),
                (99, 12, crate::CheatSheetNotificationKind::Toggle),
            ]
        );

        for seq in 0..20_u64 {
            inbox
                .send(HardwareLoopEvent::CheatSheetNotification {
                    session_id: 7,
                    ingress_sequence: seq,
                    kind: crate::CheatSheetNotificationKind::Show,
                })
                .unwrap();
        }
        let bounded = inbox.take_batch();
        assert_eq!(bounded.len(), CHEAT_SHEET_NOTIF_CAPACITY);
        let seqs: Vec<u64> = bounded
            .iter()
            .map(|e| match e {
                HardwareLoopEvent::CheatSheetNotification {
                    ingress_sequence, ..
                } => *ingress_sequence,
                other => panic!("unexpected event: {other:?}"),
            })
            .collect();
        assert_eq!(seqs, (4..20).collect::<Vec<_>>());

        inbox
            .send(HardwareLoopEvent::CheatSheetNotification {
                session_id: 7,
                ingress_sequence: 100,
                kind: crate::CheatSheetNotificationKind::Show,
            })
            .unwrap();
        inbox.open_source(2);
        assert!(inbox.take_batch().is_empty());
    }

    #[test]
    fn lighting_preview_slots_preserve_latest_generation_and_detach_superseded_or_closed_handles() {
        use std::future::Future;
        use std::pin::Pin;
        use std::sync::atomic::{AtomicUsize, Ordering};

        #[derive(Debug)]
        struct CountingHandle(Arc<AtomicUsize>);

        impl crate::store::LightingPreviewHandle for CountingHandle {
            fn update(
                &self,
                _: mi_model::lighting::Zone,
                _: mi_model::lighting::Edit,
            ) -> Result<(), String> {
                Ok(())
            }
            fn replace(&self, _: mi_model::lighting::Lighting) -> Result<(), String> {
                Ok(())
            }
            fn phase(&self) -> crate::store::LightingPreviewPhase {
                crate::store::LightingPreviewPhase::Active
            }
            fn end_future(
                &self,
            ) -> Pin<Box<dyn Future<Output = crate::store::LightingPreviewPhase> + Send + 'static>>
            {
                Box::pin(async { crate::store::LightingPreviewPhase::Stopped })
            }
            fn detach_on_drop(&self) {
                self.0.fetch_add(1, Ordering::AcqRel);
            }
        }

        let inbox = RuntimeInbox::default();
        let d1 = Arc::new(AtomicUsize::new(0));
        let d2 = Arc::new(AtomicUsize::new(0));
        let d3 = Arc::new(AtomicUsize::new(0));
        let d4 = Arc::new(AtomicUsize::new(0));

        inbox
            .send(HardwareLoopEvent::LightingPreviewStarted {
                generation: 2,
                result: Ok(Box::new(CountingHandle(Arc::clone(&d2)))),
            })
            .unwrap();
        inbox
            .send(HardwareLoopEvent::LightingPreviewStarted {
                generation: 1,
                result: Ok(Box::new(CountingHandle(Arc::clone(&d1)))),
            })
            .unwrap();
        assert_eq!(d1.load(Ordering::Acquire), 1);
        assert_eq!(d2.load(Ordering::Acquire), 0);

        inbox
            .send(HardwareLoopEvent::LightingPreviewEnded { generation: 2 })
            .unwrap();
        inbox
            .send(HardwareLoopEvent::DiscoveryChanged { epoch: 5 })
            .unwrap();
        inbox.open_source(9);

        let batch = inbox.take_batch();
        assert_eq!(batch.len(), 3);
        assert!(matches!(
            batch[0],
            HardwareLoopEvent::DiscoveryChanged { epoch: 5 }
        ));
        assert!(matches!(
            batch[1],
            HardwareLoopEvent::LightingPreviewEnded { generation: 2 }
        ));
        assert!(matches!(
            batch[2],
            HardwareLoopEvent::LightingPreviewStarted {
                generation: 2,
                result: Ok(_)
            }
        ));

        inbox
            .send(HardwareLoopEvent::LightingPreviewStarted {
                generation: 3,
                result: Ok(Box::new(CountingHandle(Arc::clone(&d3)))),
            })
            .unwrap();
        inbox.close();
        assert_eq!(d3.load(Ordering::Acquire), 1);

        assert!(inbox
            .send(HardwareLoopEvent::LightingPreviewStarted {
                generation: 4,
                result: Ok(Box::new(CountingHandle(Arc::clone(&d4)))),
            })
            .is_err());
        assert_eq!(d4.load(Ordering::Acquire), 1);
    }

    #[test]
    fn v070_profile_layer_events_preserve_fifo_order_and_bound_at_16() {
        let inbox = RuntimeInbox::default();
        inbox.open_source(1);

        for layer in [2_u8, 3, 4] {
            inbox
                .send(HardwareLoopEvent::V070ProfileLayerChanged {
                    session_id: 7,
                    profile_index: 1,
                    layer_index: layer,
                })
                .unwrap();
        }
        let batch = inbox.take_batch();
        let layers: Vec<u8> = batch
            .iter()
            .map(|ev| match ev {
                HardwareLoopEvent::V070ProfileLayerChanged { layer_index, .. } => *layer_index,
                other => panic!("unexpected event: {other:?}"),
            })
            .collect();
        assert_eq!(layers, vec![2, 3, 4]);

        for idx in 1_u8..=20 {
            inbox
                .send(HardwareLoopEvent::V070ProfileLayerChanged {
                    session_id: 7,
                    profile_index: 1,
                    layer_index: idx,
                })
                .unwrap();
        }
        let bounded = inbox.take_batch();
        assert_eq!(bounded.len(), V070_PROFILE_LAYER_CAPACITY);
        let bounded_layers: Vec<u8> = bounded
            .iter()
            .map(|ev| match ev {
                HardwareLoopEvent::V070ProfileLayerChanged { layer_index, .. } => *layer_index,
                other => panic!("unexpected event: {other:?}"),
            })
            .collect();
        assert_eq!(bounded_layers, (5_u8..=20).collect::<Vec<_>>());
    }

    #[test]
    fn agent_rpc_queue_bounds_at_16_wakes_owner_survives_open_source_and_closes_cleanly() {
        use mi_ipc::agent_protocol::{AgentRpcOp, AgentRpcRequest, AgentRpcResponse};
        use std::sync::atomic::{AtomicUsize, Ordering};

        let inbox = RuntimeInbox::default();
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_clone = Arc::clone(&wakes);
        inbox.set_wake_callback(Some(Arc::new(move || {
            wakes_clone.fetch_add(1, Ordering::AcqRel);
        })));

        let mut receivers = Vec::new();
        for _ in 0..AGENT_RPC_CAPACITY {
            let (tx, rx) = agent_reply_channel();
            inbox
                .send_agent_rpc(PendingAgentRpc {
                    request: AgentRpcRequest::new(AgentRpcOp::Status),
                    reply: tx,
                    claim: AgentRpcClaim::new(),
                })
                .unwrap();
            receivers.push(rx);
        }
        assert!(inbox.has_pending());
        assert_eq!(wakes.load(Ordering::Acquire), 1);

        let (overflow_tx, _overflow_rx) = agent_reply_channel();
        assert_eq!(
            inbox.send_agent_rpc(PendingAgentRpc {
                request: AgentRpcRequest::new(AgentRpcOp::Status),
                reply: overflow_tx,
                claim: AgentRpcClaim::new(),
            }),
            Err(AgentRpcEnqueueError::Busy)
        );

        inbox.open_source(42);
        let drained = inbox.take_agent_rpcs();
        assert_eq!(drained.len(), AGENT_RPC_CAPACITY);
        assert!(!inbox.has_pending());
        for rpc in drained {
            assert!(rpc.try_claim());
            rpc.reply
                .send(AgentRpcResponse::ok(serde_json::json!({"ok": true})));
        }
        for rx in receivers {
            assert!(rx.recv().unwrap().ok);
        }

        let (cancel_tx, _cancel_rx) = agent_reply_channel();
        let cancel_claim = AgentRpcClaim::new();
        inbox
            .send_agent_rpc(PendingAgentRpc {
                request: AgentRpcRequest::new(AgentRpcOp::Status),
                reply: cancel_tx,
                claim: cancel_claim.clone(),
            })
            .unwrap();
        assert!(cancel_claim.try_cancel());
        let cancelled_batch = inbox.take_agent_rpcs();
        assert_eq!(cancelled_batch.len(), 1);
        assert!(cancelled_batch[0].is_cancelled());
        assert!(!cancelled_batch[0].try_claim());

        let (tx, rx) = agent_reply_channel();
        inbox
            .send_agent_rpc(PendingAgentRpc {
                request: AgentRpcRequest::new(AgentRpcOp::Status),
                reply: tx,
                claim: AgentRpcClaim::new(),
            })
            .unwrap();
        inbox.close();
        assert!(rx.recv().is_err());

        let (closed_tx, _closed_rx) = agent_reply_channel();
        assert_eq!(
            inbox.send_agent_rpc(PendingAgentRpc {
                request: AgentRpcRequest::new(AgentRpcOp::Status),
                reply: closed_tx,
                claim: AgentRpcClaim::new(),
            }),
            Err(AgentRpcEnqueueError::Closed)
        );
    }
}
