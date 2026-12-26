use super::state::{ExecutionAdmission, ExecutionPolicy};
use super::{activation_to_input_event, RoutingContext};
use crate::store::session_navigation::{
    NavigationCommand, NavigationDispatch, PhysicalNavigationIntent,
};
use crate::store::LiveSessionSource;
use mi_model::apply::AppliedSixLayerPlan;
use mi_model::{
    direct_controls::{CONTROL_BINDINGS, DIRECT_CONTROLS},
    host_router::ResolvedHostAction,
};
use mi_transport::UserCommandReceiver;
#[cfg(test)]
use std::thread;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};

pub(crate) fn navigation_source_for_dispatch(
    context: &RoutingContext,
    plan: &AppliedSixLayerPlan,
    control_layer: u8,
    profile_id: &str,
    action: &ResolvedHostAction,
) -> Option<LiveSessionSource> {
    if matches!(
        action,
        ResolvedHostAction::AgentCommand { adapter, command }
            if adapter == "navigation" && matches!(command.as_str(), "back" | "forward")
    ) {
        return None;
    }
    if matches!(
        action,
        ResolvedHostAction::AgentCommand { adapter, .. } if adapter == "unified-inbox"
    ) {
        return None;
    }
    if matches!(action, ResolvedHostAction::AgentCommand { adapter, .. } if adapter == "codex")
        || profile_id == "codex"
    {
        return Some(LiveSessionSource::Codex);
    }
    match &context.mode {
        crate::six_layer_runtime::SixLayerRoutingMode::BoardLayers {
            layer_one,
            layer_two,
            layer_three,
            ..
        } => {
            let layer_plan = match control_layer {
                1 => layer_one.as_deref(),
                2 => layer_two.as_deref(),
                3 => layer_three.as_deref(),
                _ => None,
            };
            if let Some(lp) = layer_plan {
                if lp.bundle_id.as_deref() == Some("com.openai.codex") || lp.profile_id == "codex" {
                    return Some(LiveSessionSource::Codex);
                }
                if lp.bundle_id.is_some() {
                    return Some(LiveSessionSource::Antigravity);
                }
            }
            if let Some(host) = plan.hosts.iter().find(|h| h.profile_id == profile_id) {
                return if host.adapter == "codex" {
                    Some(LiveSessionSource::Codex)
                } else {
                    Some(LiveSessionSource::Antigravity)
                };
            }
            if control_layer == 1 {
                Some(LiveSessionSource::Codex)
            } else {
                Some(LiveSessionSource::Antigravity)
            }
        }
        crate::six_layer_runtime::SixLayerRoutingMode::Locked(pinned)
        | crate::six_layer_runtime::SixLayerRoutingMode::ManualPinned(pinned) => {
            if pinned.bundle_id.as_deref() == Some("com.openai.codex") {
                Some(LiveSessionSource::Codex)
            } else {
                Some(LiveSessionSource::Antigravity)
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn execute_clicks(
    receiver: &UserCommandReceiver,
    plan: &AppliedSixLayerPlan,
    stop: &AtomicBool,
    policy: &ExecutionPolicy,
    observed: &AtomicU8,
    first: &AtomicBool,
    routing: &Mutex<RoutingContext>,
    receipts: &std::sync::mpsc::SyncSender<mi_macos::HostActionReceipt>,
    navigation: Option<&NavigationDispatch>,
    mut next: impl FnMut() -> Result<Option<mi_transport::Activation>, String>,
    mut check_connection: impl FnMut() -> Result<(), String>,
    mut execute: impl FnMut(
        &str,
        &str,
        &ResolvedHostAction,
        ExecutionAdmission,
    ) -> mi_macos::HostActionReceipt,
) {
    while !stop.load(Ordering::Acquire) {
        let event = match next() {
            Ok(Some(event)) => event,
            Ok(None) => {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            Err(_) => return,
        };
        let admission = policy.capture(event.received_at);
        if event.generation != receiver.generation() {
            continue;
        }
        if event.released {
            continue;
        }
        let control = &DIRECT_CONTROLS[event.control as usize];
        let context = routing.lock().unwrap().clone();
        let control_layer = event.layer_override.unwrap_or(control.layer);
        observed.store(control_layer, Ordering::Release);
        first.store(true, Ordering::Release);
        let Some((profile_id, action)) =
            context.resolve_control(plan, control_layer, control.slot as usize)
        else {
            continue;
        };
        if !policy.admits(admission, action) {
            continue;
        }
        if let Err(error) = check_connection() {
            receiver.invalidate(&error);
            return;
        }
        if stop.load(Ordering::Acquire) || receiver.failure().is_some() {
            return;
        }
        if event.is_expired_at(Instant::now()) {
            continue;
        }
        if let (Some(command), Some(dispatch)) =
            (NavigationCommand::from_action(action), navigation)
        {
            if !policy.admits(admission, action) {
                continue;
            }
            let snapshot = dispatch.slots.lock().unwrap().clone();
            let source =
                navigation_source_for_dispatch(&context, plan, control_layer, profile_id, action);
            let revision = match source {
                Some(src) => snapshot.revision_for_source(src),
                None => snapshot.revision,
            };
            if dispatch
                .tx
                .try_send(PhysicalNavigationIntent {
                    command,
                    source,
                    revision,
                    input_generation: event.generation.clone(),
                    admission,
                    received_at: event.received_at,
                    profile: profile_id.to_owned(),
                    binding: CONTROL_BINDINGS[control.slot as usize].into(),
                })
                .is_err()
            {
                receiver.invalidate("会话导航积压，输入已暂停");
                return;
            }
            continue;
        }
        let receipt = execute(
            profile_id,
            CONTROL_BINDINGS[control.slot as usize],
            action,
            admission,
        );
        if receipts.try_send(receipt).is_err() {
            receiver.invalidate("执行回执积压，输入已暂停");
            return;
        }
    }
}

struct PressAdmission {
    admission: ExecutionAdmission,
    input_generation: String,
}

const HOLD_TO_TALK_TIMEOUT: Duration = Duration::from_secs(120);

fn hold_expired(start: Instant, now: Instant) -> bool {
    now.saturating_duration_since(start) >= HOLD_TO_TALK_TIMEOUT
}

#[test]
fn hold_to_talk_expires_at_two_minutes() {
    let start = Instant::now();
    assert!(!hold_expired(start, start + Duration::from_millis(119_999)));
    assert!(hold_expired(start, start + Duration::from_secs(120)));
}

#[test]
fn unified_inbox_dispatch_returns_source_none() {
    let mut draft = mi_model::draft::Draft::default();
    mi_model::preset::install_agent_starter_profiles(&mut draft).unwrap();
    let id = |name: &str| {
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired = mi_model::board_layers::BoardLayerPlan::recommended(
        id("Codex"),
        id("Antigravity"),
        id("DeepSeek Coder (DSH)"),
    );
    let plan = AppliedSixLayerPlan::compile(
        &desired,
        &draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();
    let action = ResolvedHostAction::AgentCommand {
        adapter: "unified-inbox".into(),
        command: "slot-open:0".into(),
    };
    let board_ctx = RoutingContext::default();
    assert_eq!(
        navigation_source_for_dispatch(&board_ctx, &plan, 1, "codex", &action),
        None
    );
    assert_eq!(
        navigation_source_for_dispatch(&board_ctx, &plan, 2, "antigravity", &action),
        None
    );
    let locked_ctx = RoutingContext {
        mode: crate::six_layer_runtime::SixLayerRoutingMode::Locked(Box::new(
            crate::six_layer_runtime::PinnedProfilePlan {
                profile_id: "codex".into(),
                bundle_id: Some("com.openai.codex".into()),
                actions: std::array::from_fn(|_| None),
                encoder_hold_action: None,
            },
        )),
        bundle_id: Some("com.openai.codex".into()),
    };
    assert_eq!(
        navigation_source_for_dispatch(&locked_ctx, &plan, 1, "codex", &action),
        None
    );
}

struct PressedSwitches {
    layer: u8,
    slot: usize,
    members: u64,
    profile: String,
    admission: ExecutionAdmission,
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn execute_clicks_with_encoder_picker(
    receiver: &UserCommandReceiver,
    plan: &AppliedSixLayerPlan,
    stop: &AtomicBool,
    policy: &ExecutionPolicy,
    observed: &AtomicU8,
    first: &AtomicBool,
    routing: &Mutex<RoutingContext>,
    receipts: &std::sync::mpsc::SyncSender<mi_macos::HostActionReceipt>,
    navigation: Option<&NavigationDispatch>,
    mut next: impl FnMut() -> Result<Option<mi_transport::Activation>, String>,
    check_connection: impl FnMut() -> Result<(), String>,
    execute: impl FnMut(
        &str,
        &str,
        &ResolvedHostAction,
        ExecutionAdmission,
    ) -> mi_macos::HostActionReceipt,
) {
    execute_clicks_with_encoder_picker_wait(
        receiver,
        plan,
        stop,
        policy,
        observed,
        first,
        routing,
        receipts,
        navigation,
        |_, timeout| match next() {
            Ok(Some(event)) => Ok(Some(event)),
            Ok(None) => {
                thread::sleep(
                    timeout
                        .unwrap_or(Duration::from_millis(5))
                        .min(Duration::from_millis(5)),
                );
                Ok(None)
            }
            Err(err) => Err(err),
        },
        check_connection,
        execute,
        || unreachable!("unexpected dictation release"),
        || {},
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_clicks_with_encoder_picker_wait(
    receiver: &UserCommandReceiver,
    plan: &AppliedSixLayerPlan,
    stop: &AtomicBool,
    policy: &ExecutionPolicy,
    observed: &AtomicU8,
    first: &AtomicBool,
    routing: &Mutex<RoutingContext>,
    receipts: &std::sync::mpsc::SyncSender<mi_macos::HostActionReceipt>,
    navigation: Option<&NavigationDispatch>,
    mut next_timeout: impl FnMut(
        u64,
        Option<Duration>,
    ) -> Result<Option<mi_transport::Activation>, String>,
    mut check_connection: impl FnMut() -> Result<(), String>,
    mut execute: impl FnMut(
        &str,
        &str,
        &ResolvedHostAction,
        ExecutionAdmission,
    ) -> mi_macos::HostActionReceipt,
    mut release: impl FnMut() -> Option<mi_macos::HostActionReceipt>,
    wake: impl Fn(),
) {
    use crate::encoder_model_picker::{
        EncoderModelPicker, EncoderResult, EncoderRoute, EncoderStep,
    };

    let mut picker = EncoderModelPicker::<PressAdmission>::default();
    let mut switches: Option<PressedSwitches> = None;
    let mut release_switches = || {
        if let Some(receipt) = release() {
            if receipts.try_send(receipt).is_err() {
                receiver.invalidate("执行回执积压，输入已暂停");
                wake();
                return false;
            }
        }
        true
    };
    let cursor_start = ResolvedHostAction::AgentCommand {
        adapter: "cursor".into(),
        command: "push-to-talk".into(),
    };

    // Only the bottom switches emit key-up for dictation. Never start a
    // recording from a click-only slot or a deferred encoder action.
    let mut execute = |profile: &str, binding: &str, action: &ResolvedHostAction, admission| {
        if action == &cursor_start && !CONTROL_BINDINGS[10..=11].contains(&binding) {
            return mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                profile_id: profile.into(),
                target: "cursor".into(),
                outcome: "blocked".into(),
                detail: "blocked:dictation_requires_key_up".into(),
                text_byte_len: None,
                timestamp_ms: 0,
            };
        }
        execute(profile, binding, action, admission)
    };

    let dispatch = |picker: &mut EncoderModelPicker<PressAdmission>,
                    step: EncoderStep,
                    binding: &str,
                    at: Instant,
                    admission: ExecutionAdmission,
                    check: &mut dyn FnMut() -> Result<(), String>,
                    execute: &mut dyn FnMut(
        &str,
        &str,
        &ResolvedHostAction,
        ExecutionAdmission,
    ) -> mi_macos::HostActionReceipt| {
        if let Some(action) = step.resolved_action() {
            if !policy.admits(admission, &action) {
                if matches!(step, EncoderStep::Hold(..)) {
                    picker.cancel();
                }
                return Ok(false);
            }
            if let Err(error) = check() {
                receiver.invalidate(&error);
                return Err(());
            }
            if stop.load(Ordering::Acquire) || receiver.failure().is_some() {
                return Err(());
            }
        }
        match picker.run(step, at, |profile, action| {
            Some(execute(profile, binding, action, admission))
        }) {
            EncoderResult::Slot => Ok(true),
            EncoderResult::Handled(receipt, _) => {
                if let Some(receipt) = receipt {
                    if receipts.try_send(receipt).is_err() {
                        receiver.invalidate("执行回执积压，输入已暂停");
                        wake();
                        return Err(());
                    }
                }
                Ok(false)
            }
        }
    };

    let mut needs_wake = false;
    loop {
        let wake_epoch = receiver.wake_epoch();
        if stop.load(Ordering::Acquire) {
            break;
        }
        if needs_wake {
            needs_wake = false;
            wake();
        }
        let loop_now = Instant::now();
        if switches.as_ref().is_some_and(|hold| {
            hold_expired(hold.admission.received_at, loop_now)
                || observed.load(Ordering::Acquire) != hold.layer
                || !policy.admits(hold.admission, &cursor_start)
                || routing
                    .lock()
                    .unwrap()
                    .resolve_control(plan, hold.layer, hold.slot)
                    .is_none_or(|(profile, action)| {
                        profile != hold.profile || action != &cursor_start
                    })
                || check_connection().is_err()
        }) {
            switches = None;
            if !release_switches() {
                return;
            }
            needs_wake = true;
        }
        if !policy.state.lock().unwrap().enabled
            || picker.active_route().is_some_and(|route| {
                let ctx = routing.lock().unwrap();
                ctx.effective_profile_id_str(plan, route.layer) != Some(&route.profile_id)
                    || ctx.bundle_id != route.bundle_id
            })
        {
            picker.cancel();
        }
        picker.expire_if_idle(loop_now);
        if let Some((_, _, token)) = picker.due_hold(loop_now) {
            if token.input_generation != receiver.generation() {
                picker.cancel();
            } else {
                let admission = token.admission;
                let step = picker.timer(loop_now);
                if dispatch(
                    &mut picker,
                    step,
                    "ENC_CLK",
                    loop_now,
                    admission,
                    &mut check_connection,
                    &mut execute,
                )
                .is_err()
                {
                    return;
                }
                needs_wake = true;
            }
        }

        if needs_wake {
            needs_wake = false;
            wake();
        }

        let switch_deadline = switches
            .as_ref()
            .map(|hold| hold.admission.received_at + HOLD_TO_TALK_TIMEOUT);
        let next_deadline = match (switch_deadline, picker.next_deadline()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let wait_timeout =
            next_deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
        let event = match next_timeout(wake_epoch, wait_timeout) {
            Ok(Some(event)) => event,
            Ok(None) => continue,
            Err(_) => {
                if switches.take().is_some() {
                    let _ = release_switches();
                }
                wake();
                return;
            }
        };
        needs_wake = true;
        let admission = policy.capture(event.received_at);
        if event.generation != receiver.generation() {
            continue;
        }
        let Some(input_event) = activation_to_input_event(&event, 0) else {
            continue;
        };
        let control = &DIRECT_CONTROLS[event.control as usize];
        let binding = CONTROL_BINDINGS[control.slot as usize];
        let context = routing.lock().unwrap().clone();
        let control_layer = event.layer_override.unwrap_or(control.layer);
        if !event.released || binding == "ENC_CLK" {
            observed.store(control_layer, Ordering::Release);
            first.store(true, Ordering::Release);
        }

        let slot = control.slot as usize;
        let is_bottom = matches!(slot, 10 | 11);
        let bit = 1u64 << event.control;
        let combined = plan.bottom_row_layout.is_merged() && is_bottom;
        let slot = if combined { 10 } else { slot };

        if let Some(hold) = switches.as_mut() {
            if hold.layer == control_layer && hold.slot == slot && is_bottom {
                if event.released {
                    hold.members &= !bit;
                    if hold.members == 0 {
                        switches = None;
                        if !release_switches() {
                            return;
                        }
                    }
                } else {
                    hold.members |= bit;
                }
                continue;
            }
            if !event.released && hold.layer != control_layer {
                switches = None;
                if !release_switches() {
                    return;
                }
            }
        }
        if !event.released && is_bottom && !event.is_expired_at(Instant::now()) {
            if let Some((profile, action)) = context.resolve_control(plan, control_layer, slot) {
                if action == &cursor_start {
                    if policy.admits(admission, action) && check_connection().is_ok() {
                        let receipt = execute(profile, binding, action, admission);
                        if receipt.succeeded() || receipt.outcome == "unconfirmed" {
                            switches = Some(PressedSwitches {
                                layer: control_layer,
                                slot,
                                members: bit,
                                profile: profile.to_owned(),
                                admission,
                            });
                        }
                        if receipts.try_send(receipt).is_err() {
                            receiver.invalidate("执行回执积压，输入已暂停");
                            return;
                        }
                    }
                    continue;
                }
            }
        }

        let profile = context.effective_profile_id_str(plan, control_layer);
        if picker
            .active_route()
            .is_some_and(|route| route.layer != control_layer || profile != Some(&route.profile_id))
        {
            picker.cancel();
        }
        let route = |profile_id: String| EncoderRoute {
            profile_id,
            layer: control_layer,
            bundle_id: context.bundle_id.clone(),
        };
        let layer_adapter = context.resolve_layer_adapter(plan, control_layer);
        let adapter = layer_adapter.map(|(_, a)| a);
        let at = event.received_at;
        let step = if binding == "ENC_CLK" {
            match input_event.kind {
                mi_session::InputEventKind::Pressed => {
                    if event.is_expired_at(Instant::now()) {
                        continue;
                    }
                    let (profile_id, action) =
                        match context.resolve_encoder_hold(plan, control_layer) {
                            Some((id, action)) => (id, Some(action)),
                            None => (profile.unwrap_or_default().into(), None),
                        };
                    picker.press(
                        0,
                        at,
                        route(profile_id),
                        action,
                        adapter,
                        PressAdmission {
                            admission,
                            input_generation: event.generation.clone(),
                        },
                    )
                }
                mi_session::InputEventKind::Released => picker.release(0, at),
                _ => continue,
            }
        } else if event.released {
            continue;
        } else if matches!(binding, "AG13" | "AG14") {
            let Some(profile) = layer_adapter.map(|(id, _)| id).or(profile) else {
                continue;
            };
            picker.turn(binding == "AG14", at, profile, adapter.unwrap_or("host"))
        } else {
            EncoderStep::Slot
        };
        match dispatch(
            &mut picker,
            step,
            binding,
            at,
            admission,
            &mut check_connection,
            &mut execute,
        ) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(()) => return,
        }

        let Some((profile_id, action)) =
            context.resolve_control(plan, control_layer, control.slot as usize)
        else {
            continue;
        };
        if picker.is_active(event.received_at) {
            picker.cancel();
        }
        if !policy.admits(admission, action) {
            continue;
        }
        if let Err(error) = check_connection() {
            receiver.invalidate(&error);
            return;
        }
        if stop.load(Ordering::Acquire) || receiver.failure().is_some() {
            return;
        }
        if event.is_expired_at(Instant::now()) && binding != "ENC_CLK" {
            continue;
        }
        if let (Some(command), Some(dispatch)) =
            (NavigationCommand::from_action(action), navigation)
        {
            if !policy.admits(admission, action) {
                continue;
            }
            let snapshot = dispatch.slots.lock().unwrap().clone();
            let source =
                navigation_source_for_dispatch(&context, plan, control_layer, profile_id, action);
            let revision = match source {
                Some(src) => snapshot.revision_for_source(src),
                None => snapshot.revision,
            };
            if dispatch
                .tx
                .try_send(PhysicalNavigationIntent {
                    command,
                    source,
                    revision,
                    input_generation: event.generation.clone(),
                    admission,
                    received_at: event.received_at,
                    profile: profile_id.to_owned(),
                    binding: binding.into(),
                })
                .is_err()
            {
                receiver.invalidate("会话导航积压，输入已暂停");
                return;
            }
            continue;
        }
        let (receipt, _) = picker.run_slot(
            route(profile_id.into()),
            binding,
            action.clone(),
            adapter,
            at,
            |action| Some(execute(profile_id, binding, action, admission)),
        );
        let Some(receipt) = receipt else {
            continue;
        };
        if receipts.try_send(receipt).is_err() {
            receiver.invalidate("执行回执积压，输入已暂停");
            wake();
            return;
        }
    }
    wake();
}
