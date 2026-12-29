use mi_macos::HostActionReceipt;
use mi_model::host_router::ResolvedHostAction;
use std::time::{Duration, Instant};

pub const ENCODER_HOLD_THRESHOLD: Duration = Duration::from_millis(350);
pub const MODEL_PICKER_IDLE_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncoderOverlayKind {
    ModelPicker,
    SearchConversations,
    SubagentPicker,
}

impl EncoderOverlayKind {
    pub fn from_action(action: &ResolvedHostAction) -> Option<Self> {
        match action {
            ResolvedHostAction::AgentCommand { command, .. } => match command.as_str() {
                "model" | "model-picker-open" | "model-picker-prev" | "model-picker-next" => {
                    Some(Self::ModelPicker)
                }
                "search" => Some(Self::SearchConversations),
                "subagent" | "subagent-open" | "subagent-prev" | "subagent-next" => {
                    Some(Self::SubagentPicker)
                }
                _ => None,
            },
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncoderHoldState {
    pub session_id: u64,
    pub pressed_at: Instant,
    pub hold_generation: u64,
    pub turned_while_pressed: bool,
    pub hold_fired: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveModelPickerSession {
    pub adapter: String,
    pub kind: EncoderOverlayKind,
    pub opened_at: Instant,
    pub last_activity_at: Instant,
}

#[derive(Clone, Debug)]
struct ActiveOverlay {
    session: ActiveModelPickerSession,
    route: Option<EncoderRoute>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelPickerCommand {
    ModelPickerOpen,
    ModelPickerPrev,
    ModelPickerNext,
    ModelPickerConfirm,
    EffortRight,
    EffortLeft,
    ModelPickerCancel,
    SearchPrev,
    SearchNext,
    SearchConfirm,
    SubagentPrev,
    SubagentNext,
    SubagentConfirm,
}

impl ModelPickerCommand {
    pub const fn as_command_str(self) -> &'static str {
        match self {
            Self::ModelPickerOpen => "model-picker-open",
            Self::ModelPickerPrev => "model-picker-prev",
            Self::ModelPickerNext => "model-picker-next",
            Self::ModelPickerConfirm => "model-picker-confirm",
            Self::EffortRight => "model-picker-effort-right",
            Self::EffortLeft => "model-picker-effort-left",
            Self::ModelPickerCancel => "model-picker-cancel",
            Self::SearchPrev => "search-prev",
            Self::SearchNext => "search-next",
            Self::SearchConfirm => "search-confirm",
            Self::SubagentPrev => "subagent-prev",
            Self::SubagentNext => "subagent-next",
            Self::SubagentConfirm => "subagent-confirm",
        }
    }

    pub fn into_host_action(self, adapter: impl Into<String>) -> ResolvedHostAction {
        ResolvedHostAction::AgentCommand {
            adapter: adapter.into(),
            command: self.as_command_str().to_string(),
        }
    }

    pub fn is_open_model_picker_action(action: &ResolvedHostAction) -> bool {
        matches!(
            action,
            ResolvedHostAction::AgentCommand { command, .. }
                if matches!(command.as_str(), "model" | "model-picker-open")
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncoderHoldTimerOutcome {
    Ignored,
    FiredHold {
        adapter: Option<String>,
        overlay_kind: Option<EncoderOverlayKind>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncoderTurnOutcome {
    NormalSlot,
    FastScroll { clockwise: bool },
    ModelPicker(ModelPickerCommand),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncoderReleaseOutcome {
    Consumed,
    ShortPress,
    FiredHold {
        adapter: Option<String>,
        overlay_kind: Option<EncoderOverlayKind>,
    },
    ModelPickerConfirm {
        adapter: String,
        command: ModelPickerCommand,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayTransition {
    None,
    Entered(EncoderOverlayKind),
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmExecutionDisposition {
    Completed,
    FallbackToShortPress,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EncoderRoute {
    pub profile_id: String,
    pub layer: u8,
    pub bundle_id: Option<String>,
}

#[derive(Clone, Debug)]
struct Press<T> {
    state: EncoderHoldState,
    context: Option<HoldContext<T>>,
}

// T carries the caller's admission token without coupling the picker to a transport.
#[derive(Clone, Debug)]
struct HoldContext<T> {
    route: EncoderRoute,
    hold_action: Option<ResolvedHostAction>,
    adapter: Option<String>,
    target_overlay_kind: Option<EncoderOverlayKind>,
    token: T,
}

pub(crate) enum EncoderStep {
    Slot,
    Consumed,
    Hold(
        EncoderRoute,
        ResolvedHostAction,
        Option<String>,
        Option<EncoderOverlayKind>,
    ),
    Confirm(String, ResolvedHostAction),
    Turn(String, ResolvedHostAction),
}

impl EncoderStep {
    pub(crate) fn resolved_action(&self) -> Option<ResolvedHostAction> {
        match self {
            Self::Slot | Self::Consumed => None,
            Self::Hold(_, action, ..) | Self::Confirm(_, action) | Self::Turn(_, action) => {
                Some(action.clone())
            }
        }
    }
}

pub(crate) enum EncoderResult {
    Slot,
    Handled(Option<HostActionReceipt>, OverlayTransition),
}

#[derive(Clone, Debug)]
pub struct EncoderModelPicker<T = ()> {
    next_hold_generation: u64,
    hold: Option<Press<T>>,
    // With no hold binding the slot runs on press, but scroll still accelerates until release.
    immediate_press: Option<u64>,
    active: Option<ActiveOverlay>,
}

pub type EncoderModelPickerState = EncoderModelPicker;

impl<T> Default for EncoderModelPicker<T> {
    fn default() -> Self {
        Self {
            next_hold_generation: 0,
            hold: None,
            immediate_press: None,
            active: None,
        }
    }
}

impl EncoderModelPicker {
    pub fn new() -> Self {
        Self::default()
    }
}

fn already_closed(detail: &str) -> bool {
    detail.ends_with("/model-picker-already-closed")
        || detail.ends_with("/subagent-picker-already-closed")
}

pub(crate) fn is_closed_confirmation(receipt: &HostActionReceipt) -> bool {
    receipt.succeeded() && already_closed(&receipt.detail)
}

impl EncoderHoldState {
    fn due(&self, now: Instant) -> bool {
        !self.hold_fired
            && !self.turned_while_pressed
            && now.saturating_duration_since(self.pressed_at) >= ENCODER_HOLD_THRESHOLD
    }
}

impl<T> EncoderModelPicker<T> {
    pub(crate) fn press(
        &mut self,
        session_id: u64,
        now: Instant,
        route: EncoderRoute,
        hold_action: Option<ResolvedHostAction>,
        adapter: Option<&str>,
        token: T,
    ) -> EncoderStep {
        self.expire_if_idle(now);
        if hold_action.is_none() && self.active.is_none() {
            self.hold = None;
            self.immediate_press = Some(session_id);
            return EncoderStep::Slot;
        }
        let adapter = match &hold_action {
            Some(ResolvedHostAction::AgentCommand { adapter, .. })
                if matches!(
                    adapter.as_str(),
                    "antigravity" | "codex" | "dsh-desktop" | "cursor"
                ) =>
            {
                Some(adapter.clone())
            }
            _ => adapter
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_owned),
        };
        let target_overlay_kind = hold_action
            .as_ref()
            .and_then(EncoderOverlayKind::from_action);
        self.on_encoder_press(session_id, now);
        self.hold.as_mut().unwrap().context = Some(HoldContext {
            route,
            hold_action,
            adapter,
            target_overlay_kind,
            token,
        });
        EncoderStep::Consumed
    }

    pub(crate) fn hold_route(&self) -> Option<&EncoderRoute> {
        Some(&self.hold.as_ref()?.context.as_ref()?.route)
    }

    pub(crate) fn active_route(&self) -> Option<&EncoderRoute> {
        self.active.as_ref()?.route.as_ref()
    }

    pub(crate) fn due_hold(&self, now: Instant) -> Option<(u64, u64, &T)> {
        let press = self.hold.as_ref()?;
        let state = &press.state;
        let ctx = press.context.as_ref()?;
        (ctx.hold_action.is_some() && state.due(now)).then_some((
            state.session_id,
            state.hold_generation,
            &ctx.token,
        ))
    }

    pub(crate) fn timer(&mut self, now: Instant) -> EncoderStep {
        self.expire_if_idle(now);
        let Some(press) = self.hold.as_mut().filter(|p| p.state.due(now)) else {
            return EncoderStep::Consumed;
        };
        let Some(ctx) = press.context.as_mut() else {
            return EncoderStep::Consumed;
        };
        let Some(action) = ctx.hold_action.take() else {
            return EncoderStep::Consumed;
        };
        press.state.hold_fired = true;
        EncoderStep::Hold(
            ctx.route.clone(),
            action,
            ctx.adapter.take(),
            ctx.target_overlay_kind,
        )
    }

    pub(crate) fn release(&mut self, session_id: u64, now: Instant) -> EncoderStep {
        if self.immediate_press == Some(session_id) {
            self.immediate_press = None;
        }
        if self.hold_state().is_none_or(|h| h.session_id != session_id) {
            return EncoderStep::Consumed;
        }
        // A delayed timer and the first release after the threshold fire exactly the same step.
        if self.due_hold(now).is_some() {
            let step = self.timer(now);
            self.hold = None;
            return step;
        }
        let profile = self.hold_route().map(|r| r.profile_id.clone());
        match self.on_encoder_release(session_id, None, false, now) {
            EncoderReleaseOutcome::ShortPress => EncoderStep::Slot,
            EncoderReleaseOutcome::ModelPickerConfirm { adapter, command } => EncoderStep::Confirm(
                profile.unwrap_or_default(),
                command.into_host_action(adapter),
            ),
            _ => EncoderStep::Consumed,
        }
    }

    pub(crate) fn turn(
        &mut self,
        clockwise: bool,
        now: Instant,
        profile: &str,
        adapter: &str,
    ) -> EncoderStep {
        match self.on_encoder_turn(clockwise, now) {
            EncoderTurnOutcome::NormalSlot => EncoderStep::Slot,
            EncoderTurnOutcome::FastScroll { clockwise } => EncoderStep::Turn(
                profile.into(),
                ResolvedHostAction::AgentCommand {
                    adapter: adapter.into(),
                    command: if clockwise {
                        "scroll-down-fast"
                    } else {
                        "scroll-up-fast"
                    }
                    .into(),
                },
            ),
            EncoderTurnOutcome::ModelPicker(cmd) => {
                let active = self.active.as_ref().unwrap();
                let profile = active.route.as_ref().map_or(profile, |r| &r.profile_id);
                EncoderStep::Turn(
                    profile.into(),
                    cmd.into_host_action(&active.session.adapter),
                )
            }
        }
    }

    fn prepare_slot(&self, binding: &str, action: &mut ResolvedHostAction, adapter: Option<&str>) {
        if let ResolvedHostAction::AgentCommand {
            adapter: target,
            command,
        } = action
        {
            if binding == "ENC_CLK"
                && matches!(target.as_str(), "host" | "active-agent")
                && !mi_model::is_host_global_command(command)
            {
                if let Some(adapter) = adapter {
                    *target = adapter.into();
                }
            }
            if self.is_encoder_pressed()
                && matches!(binding, "AG13" | "AG14" | "ENC_CC" | "ENC_CCW" | "ENC_CW")
                && matches!(command.as_str(), "scroll-up" | "scroll-down")
            {
                command.push_str("-fast");
            }
        }
    }

    pub(crate) fn run_slot(
        &mut self,
        route: EncoderRoute,
        binding: &str,
        mut action: ResolvedHostAction,
        adapter: Option<&str>,
        now: Instant,
        execute: impl FnOnce(&ResolvedHostAction) -> Option<HostActionReceipt>,
    ) -> (Option<HostActionReceipt>, OverlayTransition) {
        self.prepare_slot(binding, &mut action, adapter);
        let receipt = execute(&action);
        let Some(ok) = receipt.as_ref().filter(|r| r.succeeded()) else {
            return (receipt, OverlayTransition::None);
        };
        let adapter = match &action {
            ResolvedHostAction::AgentCommand { adapter, .. }
                if !matches!(adapter.as_str(), "host" | "active-agent") =>
            {
                adapter.as_str()
            }
            _ => adapter.unwrap_or("antigravity"),
        };
        let transition =
            self.activate_overlay_after_action_with_detail(adapter, &action, &ok.detail, now);
        if let (OverlayTransition::Entered(_), Some(active)) = (transition, &mut self.active) {
            active.route = Some(route);
        }
        (receipt, transition)
    }

    pub(crate) fn run(
        &mut self,
        step: EncoderStep,
        now: Instant,
        mut execute: impl FnMut(&str, &ResolvedHostAction) -> Option<HostActionReceipt>,
    ) -> EncoderResult {
        match step {
            EncoderStep::Slot => EncoderResult::Slot,
            EncoderStep::Consumed => EncoderResult::Handled(None, OverlayTransition::None),
            EncoderStep::Turn(profile, action) => {
                EncoderResult::Handled(execute(&profile, &action), OverlayTransition::None)
            }
            EncoderStep::Confirm(profile, action) => {
                let receipt = execute(&profile, &action);
                let disposition = self.apply_confirm_execution_outcome(
                    receipt.as_ref().is_some_and(HostActionReceipt::succeeded),
                    receipt.as_ref().map_or("", |r| &r.detail),
                );
                if disposition == ConfirmExecutionDisposition::FallbackToShortPress {
                    EncoderResult::Slot
                } else {
                    EncoderResult::Handled(receipt, OverlayTransition::None)
                }
            }
            EncoderStep::Hold(route, mut action, adapter, kind) => {
                let kind = kind.filter(|_| adapter.is_some());
                if let (true, Some(target)) =
                    (self.prepare_for_hold_action(kind), adapter.as_deref())
                {
                    let cancel = ModelPickerCommand::ModelPickerCancel.into_host_action(target);
                    execute(&route.profile_id, &cancel);
                }
                self.prepare_slot("ENC_CLK", &mut action, adapter.as_deref());
                let receipt = execute(&route.profile_id, &action);
                let transition = self.apply_hold_execution_outcome(
                    adapter.unwrap_or_default(),
                    kind,
                    receipt.as_ref().is_some_and(HostActionReceipt::succeeded),
                    now,
                );
                if let Some(active) = self.active.as_mut() {
                    active.route = Some(route);
                }
                EncoderResult::Handled(receipt, transition)
            }
        }
    }

    pub fn hold_state(&self) -> Option<&EncoderHoldState> {
        self.hold.as_ref().map(|p| &p.state)
    }

    pub fn is_encoder_pressed(&self) -> bool {
        self.hold.is_some() || self.immediate_press.is_some()
    }

    pub fn turned_while_pressed(&self) -> bool {
        self.hold_state()
            .is_some_and(|hold| hold.turned_while_pressed)
    }

    pub fn active_session(&self) -> Option<&ActiveModelPickerSession> {
        self.active.as_ref().map(|active| &active.session)
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        let hold_deadline = self.hold.as_ref().and_then(|press| {
            let ctx = press.context.as_ref()?;
            (ctx.hold_action.is_some()
                && !press.state.hold_fired
                && !press.state.turned_while_pressed)
                .then(|| press.state.pressed_at + ENCODER_HOLD_THRESHOLD)
        });
        let idle_deadline = self.active.as_ref().map(|active| {
            active.session.last_activity_at + MODEL_PICKER_IDLE_TIMEOUT + Duration::from_millis(1)
        });
        match (hold_deadline, idle_deadline) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.active_session().is_some_and(|session| {
            now.saturating_duration_since(session.last_activity_at) <= MODEL_PICKER_IDLE_TIMEOUT
        })
    }

    pub fn active_adapter(&self, now: Instant) -> Option<&str> {
        self.is_active(now)
            .then(|| self.active_session().map(|s| s.adapter.as_str()))
            .flatten()
    }

    pub fn active_kind(&self, now: Instant) -> Option<EncoderOverlayKind> {
        self.is_active(now)
            .then(|| self.active_session().map(|s| s.kind))
            .flatten()
    }

    pub fn expire_if_idle(&mut self, now: Instant) -> Option<ActiveModelPickerSession> {
        if self.active_session().is_some_and(|session| {
            now.saturating_duration_since(session.last_activity_at) > MODEL_PICKER_IDLE_TIMEOUT
        }) {
            return self.active.take().map(|a| a.session);
        }
        None
    }

    pub fn on_encoder_press(&mut self, session_id: u64, now: Instant) -> u64 {
        self.expire_if_idle(now);
        self.next_hold_generation = self.next_hold_generation.wrapping_add(1).max(1);
        let generation = self.next_hold_generation;
        self.immediate_press = None;
        self.hold = Some(Press {
            context: None,
            state: EncoderHoldState {
                session_id,
                pressed_at: now,
                hold_generation: generation,
                turned_while_pressed: false,
                hold_fired: false,
            },
        });
        generation
    }

    pub fn prepare_for_hold_action(&mut self, next_kind: Option<EncoderOverlayKind>) -> bool {
        let was_popup_overlay = self.active_session().is_some_and(|s| {
            matches!(
                s.kind,
                EncoderOverlayKind::ModelPicker | EncoderOverlayKind::SubagentPicker
            )
        });
        let entering_search = next_kind == Some(EncoderOverlayKind::SearchConversations);
        self.active = None;
        was_popup_overlay && entering_search
    }

    pub fn apply_hold_execution_outcome(
        &mut self,
        adapter: impl Into<String>,
        kind: Option<EncoderOverlayKind>,
        succeeded: bool,
        now: Instant,
    ) -> OverlayTransition {
        if succeeded {
            if let Some(kind) = kind {
                self.enter_active_session(adapter, kind, now);
                return OverlayTransition::Entered(kind);
            }
            OverlayTransition::None
        } else {
            self.cancel();
            OverlayTransition::Cancelled
        }
    }

    pub fn apply_confirm_execution_outcome(
        &mut self,
        succeeded: bool,
        detail: &str,
    ) -> ConfirmExecutionDisposition {
        self.cancel();
        if succeeded && already_closed(detail) {
            ConfirmExecutionDisposition::FallbackToShortPress
        } else {
            ConfirmExecutionDisposition::Completed
        }
    }

    pub fn activate_overlay_after_action(
        &mut self,
        adapter: impl Into<String>,
        action: &ResolvedHostAction,
        now: Instant,
    ) -> OverlayTransition {
        self.activate_overlay_after_action_with_detail(adapter, action, "", now)
    }

    pub fn activate_overlay_after_action_with_detail(
        &mut self,
        adapter: impl Into<String>,
        action: &ResolvedHostAction,
        detail: &str,
        now: Instant,
    ) -> OverlayTransition {
        if matches!(action, ResolvedHostAction::Shortcut { key_code: 0x35, .. })
            || matches!(
                action,
                ResolvedHostAction::AgentCommand { command, .. }
                    if matches!(command.as_str(), "model-picker-cancel" | "subagent-cancel")
            )
        {
            self.cancel();
            return OverlayTransition::Cancelled;
        }
        if detail.ends_with("/subagent-opened-direct") {
            self.cancel();
            return OverlayTransition::None;
        }
        if let Some(kind) = EncoderOverlayKind::from_action(action) {
            self.enter_active_session(adapter, kind, now);
            return OverlayTransition::Entered(kind);
        }
        OverlayTransition::None
    }

    pub fn on_hold_timer(
        &mut self,
        hold_generation: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        now: Instant,
    ) -> EncoderHoldTimerOutcome {
        let target_kind = if has_hold_action && adapter.is_some_and(|a| !a.trim().is_empty()) {
            Some(EncoderOverlayKind::ModelPicker)
        } else {
            None
        };
        self.on_hold_timer_with_picker_mode(
            hold_generation,
            adapter,
            has_hold_action,
            target_kind,
            now,
        )
    }

    pub fn on_hold_timer_with_picker_mode(
        &mut self,
        hold_generation: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        target_kind: Option<EncoderOverlayKind>,
        now: Instant,
    ) -> EncoderHoldTimerOutcome {
        self.expire_if_idle(now);
        let Some(hold) = self.hold.as_mut().map(|p| &mut p.state) else {
            return EncoderHoldTimerOutcome::Ignored;
        };
        if hold.hold_generation != hold_generation || !has_hold_action || !hold.due(now) {
            return EncoderHoldTimerOutcome::Ignored;
        }
        hold.hold_fired = true;
        let normalized_adapter = adapter
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_owned);
        let overlay_kind = if target_kind.is_some() && normalized_adapter.is_some() {
            target_kind
        } else {
            None
        };
        EncoderHoldTimerOutcome::FiredHold {
            adapter: normalized_adapter,
            overlay_kind,
        }
    }

    pub fn on_encoder_turn(&mut self, clockwise: bool, now: Instant) -> EncoderTurnOutcome {
        self.expire_if_idle(now);
        if let Some(active) = self.active.as_mut() {
            if let Some(hold) = self.hold.as_mut().map(|p| &mut p.state) {
                hold.turned_while_pressed = true;
            }
            active.session.last_activity_at = now;
            let cmd = match (active.session.kind, clockwise) {
                (EncoderOverlayKind::SearchConversations, true) => ModelPickerCommand::SearchNext,
                (EncoderOverlayKind::SearchConversations, false) => ModelPickerCommand::SearchPrev,
                (EncoderOverlayKind::SubagentPicker, true) => ModelPickerCommand::SubagentNext,
                (EncoderOverlayKind::SubagentPicker, false) => ModelPickerCommand::SubagentPrev,
                (EncoderOverlayKind::ModelPicker, true) => ModelPickerCommand::ModelPickerNext,
                (EncoderOverlayKind::ModelPicker, false) => ModelPickerCommand::ModelPickerPrev,
            };
            return EncoderTurnOutcome::ModelPicker(cmd);
        }
        if let Some(hold) = self.hold.as_mut().map(|p| &mut p.state) {
            if !hold.hold_fired {
                hold.turned_while_pressed = true;
                return EncoderTurnOutcome::FastScroll { clockwise };
            }
        }
        EncoderTurnOutcome::NormalSlot
    }

    pub fn on_encoder_release(
        &mut self,
        session_id: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        now: Instant,
    ) -> EncoderReleaseOutcome {
        let target_kind = if has_hold_action && adapter.is_some_and(|a| !a.trim().is_empty()) {
            Some(EncoderOverlayKind::ModelPicker)
        } else {
            None
        };
        self.on_encoder_release_with_picker_mode(
            session_id,
            adapter,
            has_hold_action,
            target_kind,
            now,
        )
    }

    pub fn on_encoder_release_with_picker_mode(
        &mut self,
        session_id: u64,
        adapter: Option<&str>,
        has_hold_action: bool,
        target_kind: Option<EncoderOverlayKind>,
        now: Instant,
    ) -> EncoderReleaseOutcome {
        self.expire_if_idle(now);
        let Some(current) = self.hold_state() else {
            return EncoderReleaseOutcome::Consumed;
        };
        if current.session_id != session_id {
            return EncoderReleaseOutcome::Consumed;
        }
        let hold = self.hold.take().unwrap().state;
        if hold.hold_fired || hold.turned_while_pressed {
            return EncoderReleaseOutcome::Consumed;
        }
        if has_hold_action && hold.due(now) {
            let normalized_adapter = adapter
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_owned);
            let overlay_kind = if target_kind.is_some() && normalized_adapter.is_some() {
                target_kind
            } else {
                None
            };
            return EncoderReleaseOutcome::FiredHold {
                adapter: normalized_adapter,
                overlay_kind,
            };
        }
        if let Some(active) = self.active.take() {
            let command = match active.session.kind {
                EncoderOverlayKind::ModelPicker => ModelPickerCommand::ModelPickerConfirm,
                EncoderOverlayKind::SearchConversations => ModelPickerCommand::SearchConfirm,
                EncoderOverlayKind::SubagentPicker => ModelPickerCommand::SubagentConfirm,
            };
            return EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: active.session.adapter,
                command,
            };
        }
        EncoderReleaseOutcome::ShortPress
    }

    pub fn enter_active_session(
        &mut self,
        adapter: impl Into<String>,
        kind: EncoderOverlayKind,
        now: Instant,
    ) {
        self.active = Some(ActiveOverlay {
            session: ActiveModelPickerSession {
                adapter: adapter.into(),
                kind,
                opened_at: now,
                last_activity_at: now,
            },
            route: None,
        });
    }

    pub fn cancel(&mut self) -> Option<ActiveModelPickerSession> {
        self.hold = None;
        self.immediate_press = None;
        self.active.take().map(|a| a.session)
    }

    pub fn cancel_all(&mut self) -> bool {
        let had = self.active.is_some() || self.hold.is_some() || self.immediate_press.is_some();
        self.hold = None;
        self.immediate_press = None;
        self.active = None;
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route() -> EncoderRoute {
        EncoderRoute {
            profile_id: "profile".into(),
            layer: 2,
            bundle_id: Some("bundle".into()),
        }
    }

    #[test]
    fn timed_and_release_holds_use_the_same_press_context_and_transition() {
        for timed in [true, false] {
            let mut picker = EncoderModelPicker::<u64>::default();
            let start = mi_test_support::epoch();
            let now = start + ENCODER_HOLD_THRESHOLD;
            picker.enter_active_session("codex", EncoderOverlayKind::ModelPicker, start);
            let search = ResolvedHostAction::AgentCommand {
                adapter: "active-agent".into(),
                command: "search".into(),
            };
            picker.press(7, start, route(), Some(search), Some("codex"), 42);
            assert!(matches!(picker.release(8, now), EncoderStep::Consumed));
            assert_eq!(picker.due_hold(now), Some((7, 1, &42)));
            let step = if timed {
                picker.timer(now)
            } else {
                picker.release(7, now)
            };
            let mut calls = vec![];
            let result = picker.run(step, now, |profile, action| {
                assert_eq!(profile, "profile");
                let receipt = mi_macos::SimulatedHostActionExecutor::new()
                    .execute(profile, "ENC_CLK", action);
                calls.push(receipt.detail.clone());
                Some(receipt)
            });
            assert_eq!(calls, ["codex/model-picker-cancel", "codex/search"]);
            assert!(matches!(
                result,
                EncoderResult::Handled(
                    Some(_),
                    OverlayTransition::Entered(EncoderOverlayKind::SearchConversations)
                )
            ));
            assert_eq!(picker.active_route(), Some(&route()));
            assert!(picker.due_hold(now).is_none());
            assert!(matches!(picker.release(7, now), EncoderStep::Consumed));
        }
    }

    #[test]
    fn immediate_slot_scroll_accelerates_only_until_release_or_cancel() {
        let mut picker = EncoderModelPicker::new();
        let now = mi_test_support::epoch();
        let scroll = |picker: &mut EncoderModelPicker| {
            let action = ResolvedHostAction::AgentCommand {
                adapter: "host".into(),
                command: "scroll-up".into(),
            };
            picker
                .run_slot(route(), "AG13", action, None, now, |action| {
                    Some(
                        mi_macos::SimulatedHostActionExecutor::new()
                            .execute("profile", "AG13", action),
                    )
                })
                .0
                .unwrap()
                .detail
        };
        for cancel in [false, true] {
            assert!(matches!(
                picker.press(1, now, route(), None, None, ()),
                EncoderStep::Slot
            ));
            assert_eq!(scroll(&mut picker), "host/scroll-up-fast");
            if cancel {
                picker.cancel();
            } else {
                picker.release(1, now);
            }
            assert_eq!(scroll(&mut picker), "host/scroll-up");
        }
    }

    #[test]
    fn failed_closed_confirm_is_reported_without_replaying_short_press() {
        let mut picker = EncoderModelPicker::new();
        let now = mi_test_support::epoch();
        for marker in [
            "model-picker-already-closed",
            "subagent-picker-already-closed",
        ] {
            picker.enter_active_session("codex", EncoderOverlayKind::SubagentPicker, now);
            picker.press(1, now, route(), None, None, ());
            let step = picker.release(1, now);
            let result = picker.run(step, now, |profile, action| {
                let mut receipt = mi_macos::SimulatedHostActionExecutor::new()
                    .execute(profile, "ENC_CLK", action);
                receipt.outcome = "failed".into();
                receipt.detail = format!("codex/{marker}");
                Some(receipt)
            });
            assert!(matches!(
                result,
                EncoderResult::Handled(Some(_), OverlayTransition::None)
            ));
            assert!(!picker.is_active(now));
        }
    }

    #[test]
    fn hold_timer_fires_while_still_held_and_consumes_subsequent_release_without_short_press() {
        let mut picker = EncoderModelPicker::new();
        let t0 = mi_test_support::epoch();
        let gen = picker.on_encoder_press(7, t0);
        assert_eq!(gen, 1);

        assert_eq!(
            picker.on_hold_timer(
                gen,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(349)
            ),
            EncoderHoldTimerOutcome::Ignored
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(349)));

        assert_eq!(
            picker.on_hold_timer(
                gen + 1,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(350)
            ),
            EncoderHoldTimerOutcome::Ignored
        );

        assert_eq!(
            picker.on_hold_timer(
                gen,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(350)
            ),
            EncoderHoldTimerOutcome::FiredHold {
                adapter: Some("antigravity".into()),
                overlay_kind: Some(EncoderOverlayKind::ModelPicker),
            }
        );
        picker.apply_hold_execution_outcome(
            "antigravity",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t0 + Duration::from_millis(350),
        );
        assert!(picker.is_active(t0 + Duration::from_millis(350)));
        assert_eq!(
            picker.active_adapter(t0 + Duration::from_millis(350)),
            Some("antigravity")
        );
        assert_eq!(
            picker.active_kind(t0 + Duration::from_millis(350)),
            Some(EncoderOverlayKind::ModelPicker)
        );

        assert_eq!(
            picker.on_hold_timer(
                gen,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(400)
            ),
            EncoderHoldTimerOutcome::Ignored
        );

        assert_eq!(
            picker.on_encoder_turn(true, t0 + Duration::from_millis(420)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerNext)
        );

        assert_eq!(
            picker.on_encoder_release(
                7,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(600)
            ),
            EncoderReleaseOutcome::Consumed
        );
        assert!(picker.is_active(t0 + Duration::from_millis(600)));
    }

    #[test]
    fn turn_before_hold_threshold_cancels_hold_into_fast_scroll_and_consumes_release() {
        let mut picker = EncoderModelPicker::new();
        let t0 = mi_test_support::epoch();
        let gen = picker.on_encoder_press(3, t0);

        assert_eq!(
            picker.on_encoder_turn(false, t0 + Duration::from_millis(120)),
            EncoderTurnOutcome::FastScroll { clockwise: false }
        );
        assert!(picker.turned_while_pressed());

        assert_eq!(
            picker.on_hold_timer(gen, Some("codex"), true, t0 + Duration::from_millis(380)),
            EncoderHoldTimerOutcome::Ignored
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(380)));

        assert_eq!(
            picker.on_encoder_release(3, Some("codex"), true, t0 + Duration::from_millis(500)),
            EncoderReleaseOutcome::Consumed
        );
        assert!(!picker.is_encoder_pressed());
    }

    #[test]
    fn synchronous_release_fallback_and_short_tap_confirm_or_slot_dispatch() {
        let mut picker = EncoderModelPicker::new();
        let t0 = mi_test_support::epoch();

        picker.on_encoder_press(1, t0);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t0 + Duration::from_millis(120)),
            EncoderReleaseOutcome::ShortPress
        );

        let t1 = t0 + Duration::from_secs(1);
        picker.on_encoder_press(1, t1);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t1 + Duration::from_millis(360)),
            EncoderReleaseOutcome::FiredHold {
                adapter: Some("codex".into()),
                overlay_kind: Some(EncoderOverlayKind::ModelPicker),
            }
        );
        picker.apply_hold_execution_outcome(
            "codex",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t1 + Duration::from_millis(360),
        );
        assert!(picker.is_active(t1 + Duration::from_millis(360)));

        let t_turn = t1 + Duration::from_secs(8);
        assert_eq!(
            picker.on_encoder_turn(false, t_turn),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerPrev)
        );
        assert_eq!(
            picker.on_encoder_turn(true, t_turn + Duration::from_secs(8)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerNext)
        );

        let t_tap = t_turn + Duration::from_secs(9);
        picker.on_encoder_press(1, t_tap);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t_tap + Duration::from_millis(90)),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "codex".into(),
                command: ModelPickerCommand::ModelPickerConfirm,
            }
        );
        assert!(!picker.is_active(t_tap + Duration::from_millis(90)));

        let t_after = t_tap + Duration::from_secs(1);
        picker.on_encoder_press(1, t_after);
        assert_eq!(
            picker.on_encoder_release(1, Some("codex"), true, t_after + Duration::from_millis(80)),
            EncoderReleaseOutcome::ShortPress
        );
    }

    #[test]
    fn idle_timeout_and_cancel_behave_deterministically() {
        let mut picker = EncoderModelPicker::new();
        let t0 = mi_test_support::epoch();

        let gen = picker.on_encoder_press(5, t0);
        picker.on_hold_timer(
            gen,
            Some("dsh-desktop"),
            true,
            t0 + Duration::from_millis(350),
        );
        picker.apply_hold_execution_outcome(
            "dsh-desktop",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t0 + Duration::from_millis(350),
        );
        picker.on_encoder_release(
            5,
            Some("dsh-desktop"),
            true,
            t0 + Duration::from_millis(400),
        );

        let t_expired =
            t0 + Duration::from_millis(350) + Duration::from_secs(12) + Duration::from_millis(1);
        assert_eq!(
            picker.on_encoder_turn(true, t_expired),
            EncoderTurnOutcome::NormalSlot
        );
        assert!(!picker.is_active(t_expired));

        let gen2 = picker.on_encoder_press(5, t_expired);
        picker.on_hold_timer(
            gen2,
            Some("dsh-desktop"),
            true,
            t_expired + Duration::from_millis(350),
        );
        picker.apply_hold_execution_outcome(
            "dsh-desktop",
            Some(EncoderOverlayKind::ModelPicker),
            true,
            t_expired + Duration::from_millis(350),
        );
        assert!(picker.cancel().is_some());
        assert!(!picker.is_active(t_expired + Duration::from_millis(350)));
        assert!(!picker.is_encoder_pressed());
    }

    #[test]
    fn search_conversations_overlay_routes_turns_and_confirm() {
        let mut picker = EncoderModelPicker::new();
        let t0 = mi_test_support::epoch();

        picker.enter_active_session("antigravity", EncoderOverlayKind::SearchConversations, t0);
        assert!(picker.is_active(t0));
        assert_eq!(
            picker.active_kind(t0),
            Some(EncoderOverlayKind::SearchConversations)
        );

        assert_eq!(
            picker.on_encoder_turn(false, t0 + Duration::from_millis(50)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::SearchPrev)
        );
        assert_eq!(
            picker.on_encoder_turn(true, t0 + Duration::from_millis(60)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::SearchNext)
        );

        picker.on_encoder_press(2, t0 + Duration::from_millis(100));
        assert_eq!(
            picker.on_encoder_turn(true, t0 + Duration::from_millis(120)),
            EncoderTurnOutcome::ModelPicker(ModelPickerCommand::SearchNext)
        );
        assert_eq!(
            picker.on_encoder_release(
                2,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(130)
            ),
            EncoderReleaseOutcome::Consumed
        );

        picker.on_encoder_press(3, t0 + Duration::from_millis(140));
        assert_eq!(
            picker.on_encoder_release(
                3,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(150)
            ),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "antigravity".into(),
                command: ModelPickerCommand::SearchConfirm,
            }
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(150)));
    }

    #[test]
    fn model_picker_to_search_long_hold_transition_signals_escape() {
        let mut picker = EncoderModelPicker::new();
        let t0 = mi_test_support::epoch();

        picker.enter_active_session("antigravity", EncoderOverlayKind::ModelPicker, t0);
        assert!(picker.is_active(t0));

        let search_action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        };
        let next_kind = EncoderOverlayKind::from_action(&search_action);
        assert_eq!(next_kind, Some(EncoderOverlayKind::SearchConversations));

        let must_esc = picker.prepare_for_hold_action(next_kind);
        assert!(must_esc);
        assert!(!picker.is_active(t0));

        let transition = picker.apply_hold_execution_outcome(
            "antigravity",
            next_kind,
            true,
            t0 + Duration::from_millis(50),
        );
        assert_eq!(
            transition,
            OverlayTransition::Entered(EncoderOverlayKind::SearchConversations)
        );
        assert!(picker.is_active(t0 + Duration::from_millis(50)));
        assert_eq!(
            picker.active_kind(t0 + Duration::from_millis(50)),
            Some(EncoderOverlayKind::SearchConversations)
        );
    }

    #[test]
    fn idle_turn_actions_activate_model_picker_and_reopened_confirm_restores_session() {
        let mut picker = EncoderModelPicker::new();
        let t0 = mi_test_support::epoch();

        for cmd in ["model-picker-prev", "model-picker-next"] {
            picker.cancel();
            let action = ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: cmd.into(),
            };
            assert_eq!(
                picker.on_encoder_turn(true, t0),
                EncoderTurnOutcome::NormalSlot
            );
            let transition = picker.activate_overlay_after_action("antigravity", &action, t0);
            assert_eq!(
                transition,
                OverlayTransition::Entered(EncoderOverlayKind::ModelPicker)
            );
            assert!(picker.is_active(t0));
        }

        picker.on_encoder_press(10, t0 + Duration::from_millis(60));
        assert_eq!(
            picker.on_encoder_release(
                10,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(100)
            ),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "antigravity".into(),
                command: ModelPickerCommand::ModelPickerConfirm,
            }
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(100)));

        let fallback =
            picker.apply_confirm_execution_outcome(true, "antigravity/model-picker-already-closed");
        assert_eq!(fallback, ConfirmExecutionDisposition::FallbackToShortPress);
        assert!(!picker.is_active(t0 + Duration::from_millis(105)));

        picker.enter_active_session(
            "antigravity",
            EncoderOverlayKind::ModelPicker,
            t0 + Duration::from_millis(120),
        );
        picker.on_encoder_press(11, t0 + Duration::from_millis(150));
        assert_eq!(
            picker.on_encoder_release(
                11,
                Some("antigravity"),
                true,
                t0 + Duration::from_millis(190)
            ),
            EncoderReleaseOutcome::ModelPickerConfirm {
                adapter: "antigravity".into(),
                command: ModelPickerCommand::ModelPickerConfirm,
            }
        );
        let closed =
            picker.apply_confirm_execution_outcome(true, "antigravity/model-picker-confirm");
        assert_eq!(closed, ConfirmExecutionDisposition::Completed);
        assert!(!picker.is_active(t0 + Duration::from_millis(195)));

        let subagent_action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "subagent".into(),
        };
        assert_eq!(
            picker.activate_overlay_after_action_with_detail(
                "antigravity",
                &subagent_action,
                "antigravity/subagent-opened-direct",
                t0 + Duration::from_millis(200),
            ),
            OverlayTransition::None
        );
        assert!(!picker.is_active(t0 + Duration::from_millis(200)));
        assert_eq!(
            picker.activate_overlay_after_action_with_detail(
                "antigravity",
                &subagent_action,
                "antigravity/subagent-picker-opened",
                t0 + Duration::from_millis(210),
            ),
            OverlayTransition::Entered(EncoderOverlayKind::SubagentPicker)
        );
        assert!(picker.is_active(t0 + Duration::from_millis(210)));
    }
}
