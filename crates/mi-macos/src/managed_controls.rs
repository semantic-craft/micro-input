use crate::antigravity_ax_labels as ag;
use crate::ax_catalog::{
    classify_ax_control, codex_activity_view_state_from_label, codex_side_panel_state_from_label,
    is_codex_activity_view_active_marker, is_codex_activity_view_toggle,
    is_codex_explicit_effort_trigger, is_codex_fallback_reasoning_trigger,
    is_codex_full_view_step_button, is_codex_hide_sidebar_button, is_codex_open_sidebar_button,
    is_codex_popover_menu_item, is_codex_side_panel_toggle, is_codex_subagent_picker_trigger,
    is_codex_toggle_sidebar_button, is_dsh_model_picker_trigger, is_dsh_subagent_picker_trigger,
    is_grokbot_voice_chat_end, is_grokbot_voice_chat_start, AxControlClass, ManagedAdapter,
};
use crate::executor::DialScrollRequest;
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use WindowActivationPolicy::{InteractiveBringToFront, PreserveFocus};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContainerIdentity {
    pub bundle_id: String,
    pub pid: i32,
    pub window_id: u64,
    pub scope_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedWindowIdentity {
    pub bundle_id: String,
    pub pid: i32,
    pub window_id: u64,
    pub scope_id: u64,
    pub title: String,
}

impl ManagedWindowIdentity {
    pub fn container(&self) -> ContainerIdentity {
        ContainerIdentity {
            bundle_id: self.bundle_id.clone(),
            pid: self.pid,
            window_id: self.window_id,
            scope_id: self.scope_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedControl {
    pub id: u64,
    pub role: String,
    pub label: String,
    pub enabled: bool,
    pub pressable: bool,
    pub editable: bool,
    pub focused: bool,
    pub expanded: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedWindow {
    pub identity: ManagedWindowIdentity,
    pub controls: Vec<ManagedControl>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservedDictationState {
    Idle,
    Recording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObservedContainerDictation {
    Idle,
    Recording,
    Finishing,
    Indeterminate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedControlReadiness {
    pub editable_inputs: usize,
    pub dictation: Result<ObservedDictationState, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowActivationPolicy {
    InteractiveBringToFront,
    PreserveFocus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureScope {
    FocusedPane,
    FullWindow,
    /// Ordered sidebar nodes, including project headings and the hub title.
    ProjectSidebar,
    Scroll,
    /// Prefer the focused pane, but allow window-wide shortcuts when ambiguous.
    WindowKey,
}

#[doc(hidden)]
pub use crate::replay_compat::ReplayProvider as ManagedAxProvider;

pub(crate) mod provider {
    use super::*;

    pub trait ManagedAxProvider: Send {
        fn retain_target(&mut self, _target: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn release_target(&mut self, _target: &ManagedWindowIdentity) {}
        fn activate_window(&mut self, _target: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }

        fn process_has_exited(&self, _pid: i32) -> bool {
            false
        }
        fn capture(
            &mut self,
            bundle_id: &str,
            scope: CaptureScope,
            activation: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String>;
        fn capture_window_identity(
            &mut self,
            bundle_id: &str,
            activation: WindowActivationPolicy,
        ) -> Result<ManagedWindowIdentity, String> {
            self.capture(bundle_id, CaptureScope::FullWindow, activation)
                .map(|window| window.identity)
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String>;
        fn read_container(
            &mut self,
            target: &ManagedWindowIdentity,
        ) -> Result<ManagedWindow, String> {
            self.read(target)
        }
        fn read_control(
            &mut self,
            target: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            read(self, target)?
                .controls
                .into_iter()
                .find(|item| item.id == control)
                .ok_or_else(|| blocked("ax_control_removed"))
        }
        fn read_focused_input(
            &mut self,
            _target: &ManagedWindowIdentity,
        ) -> Result<Option<ManagedControl>, String> {
            Ok(None)
        }
        fn try_capture_focused_input(
            &mut self,
            _bundle_id: &str,
            _activation: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindowIdentity, ManagedControl)>, String> {
            Ok(None)
        }
        fn try_capture_focused_composer(
            &mut self,
            _bundle_id: &str,
            _activation: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            Ok(None)
        }
        fn read_composer(
            &mut self,
            target: &ManagedWindowIdentity,
        ) -> Result<ManagedWindow, String> {
            self.read(target)
        }
        fn try_capture_window_identity(
            &mut self,
            _bundle_id: &str,
            _activation: WindowActivationPolicy,
        ) -> Result<Option<ManagedWindowIdentity>, String> {
            Ok(None)
        }
        fn try_read_active_picker_trigger(
            &mut self,
            _bundle_id: &str,
            _target: &ManagedWindowIdentity,
            _trigger_id: u64,
            _activation: WindowActivationPolicy,
        ) -> Result<Option<ManagedControl>, String> {
            Ok(None)
        }
        fn try_fast_scroll(
            &mut self,
            _bundle_id: &str,
            _request: &DialScrollRequest,
            _activation: WindowActivationPolicy,
        ) -> Option<Result<(), String>> {
            None
        }
        fn capture_picker_menu(
            &mut self,
            bundle_id: &str,
            activation: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            self.capture(bundle_id, CaptureScope::WindowKey, activation)
        }
        fn read_picker_menu(
            &mut self,
            target: &ManagedWindowIdentity,
        ) -> Result<ManagedWindow, String> {
            self.read(target)
        }
        fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
        fn focus(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
        fn focus_control(
            &mut self,
            _target: &ManagedWindowIdentity,
            _control: u64,
        ) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            target: &ManagedWindowIdentity,
            request: &DialScrollRequest,
        ) -> Result<(), String>;
        fn shortcut(
            &mut self,
            target: &ManagedWindowIdentity,
            control: u64,
            key: u16,
            modifiers: &[String],
        ) -> Result<(), String>;
        fn insert_text(
            &mut self,
            target: &ManagedWindowIdentity,
            control: u64,
            text: &str,
        ) -> Result<(), String>;
        fn submit(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
        fn send_window_key(
            &mut self,
            _target: &ManagedWindowIdentity,
            _key_code: u16,
            _modifiers: &[String],
        ) -> Result<(), String> {
            Err(blocked("window_key_unavailable"))
        }
        fn step_sidebar_conversation(
            &mut self,
            _target: &ManagedWindowIdentity,
            _direction: SidebarStepDirection,
        ) -> Result<(), String> {
            Err(blocked("sidebar_conversations_unavailable"))
        }
        fn archive_conversation(&mut self, _target: &ManagedWindowIdentity) -> Result<(), String> {
            Err(blocked("archive_control_unavailable"))
        }
        fn active_conversation_id(
            &mut self,
            _target: &ManagedWindowIdentity,
        ) -> Result<String, String> {
            Err(blocked("no_active_conversation"))
        }
        fn active_codex_deeplink(
            &mut self,
            _target: &ManagedWindowIdentity,
        ) -> Result<String, String> {
            Err(blocked("unsupported_agent_adapter"))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarStepDirection {
    Previous,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AntigravitySidebarGrouping {
    Status,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexSidebarView {
    Activity,
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexReasoningAction {
    DecreaseEffort,
    IncreaseEffort,
    ToggleFastMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelPickerConfirmResult {
    Confirmed,
    PopupAlreadyClosed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubagentOpenResult {
    PopupOpened,
    OpenedDirectly,
}

const MODEL_PICKER_FALLBACK_TTL: Duration = Duration::from_secs(12);
const BROWSER_PRE_MUTATION_DISCOVERY_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObservedModelPickerPopupState {
    Open,
    Closed,
    Unknown,
}

fn select_unique_model_trigger(
    window: &ManagedWindow,
    matches_label: fn(&str) -> bool,
) -> Result<Option<&ManagedControl>, String> {
    let popup_candidates: Vec<&ManagedControl> = window
        .controls
        .iter()
        .filter(|c| {
            c.enabled && c.pressable && c.role == "AXPopUpButton" && matches_label(&c.label)
        })
        .collect();
    if let [trigger] = popup_candidates.as_slice() {
        return Ok(Some(*trigger));
    }
    if popup_candidates.len() > 1 {
        return Err(blocked("ambiguous_model_picker_control"));
    }
    let button_candidates: Vec<&ManagedControl> = window
        .controls
        .iter()
        .filter(|c| c.enabled && c.pressable && c.role == "AXButton" && matches_label(&c.label))
        .collect();
    if let [trigger] = button_candidates.as_slice() {
        return Ok(Some(*trigger));
    }
    if button_candidates.len() > 1 {
        return Err(blocked("ambiguous_model_picker_control"));
    }
    Ok(None)
}

fn has_codex_popover_menu_items(window: &ManagedWindow) -> bool {
    window
        .controls
        .iter()
        .any(|c| c.role == "AXMenuItem" && is_codex_popover_menu_item(&c.label))
}

fn unique_codex_model_trigger(window: &ManagedWindow) -> Option<&ManagedControl> {
    // Prefer a model popup, then a model button, then an effort popup.
    // Ambiguity at the highest available priority blocks lower priorities.
    let mut candidates = [Vec::new(), Vec::new(), Vec::new()];
    for c in window.controls.iter().filter(|c| c.enabled && c.pressable) {
        let role = c.role.as_str();
        let class = classify_ax_control(
            Some(ManagedAdapter::Codex),
            role,
            &c.label,
            c.pressable,
            c.editable,
        );
        match (role, class) {
            ("AXPopUpButton", Some(AxControlClass::ModelPicker)) => candidates[0].push(c),
            ("AXButton", Some(AxControlClass::ModelPicker)) => candidates[1].push(c),
            ("AXPopUpButton", Some(AxControlClass::Reasoning)) => candidates[2].push(c),
            _ => {}
        }
    }
    let best = candidates.iter().find(|items| !items.is_empty())?;
    match best.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

fn is_codex_model_popover_visible(window: &ManagedWindow) -> bool {
    has_codex_popover_menu_items(window)
        || unique_codex_model_trigger(window).is_some_and(|c| c.expanded == Some(true))
}

fn observe_model_picker_popup_state(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> Result<ObservedModelPickerPopupState, String> {
    match adapter {
        ManagedAdapter::Antigravity => {
            let trigger = select_unique_model_trigger(window, ag::is_model_picker_trigger)?;
            Ok(match trigger.and_then(|c| c.expanded) {
                Some(true) => ObservedModelPickerPopupState::Open,
                Some(false) => ObservedModelPickerPopupState::Closed,
                None => ObservedModelPickerPopupState::Unknown,
            })
        }
        ManagedAdapter::Dsh => {
            let trigger = select_unique_model_trigger(window, is_dsh_model_picker_trigger)?;
            Ok(match trigger.and_then(|c| c.expanded) {
                Some(true) => ObservedModelPickerPopupState::Open,
                Some(false) => ObservedModelPickerPopupState::Closed,
                None => ObservedModelPickerPopupState::Unknown,
            })
        }
        ManagedAdapter::Codex => {
            if is_codex_model_popover_visible(window) {
                return Ok(ObservedModelPickerPopupState::Open);
            }
            if unique_codex_model_trigger(window).and_then(|c| c.expanded) == Some(false) {
                return Ok(ObservedModelPickerPopupState::Closed);
            }
            Ok(ObservedModelPickerPopupState::Unknown)
        }
        ManagedAdapter::GrokBot => Ok(ObservedModelPickerPopupState::Unknown),
    }
}

fn confirm_popup_expansion_with_reason<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    control_id: u64,
    timeout: Duration,
    unconfirmed_reason: &str,
) -> Result<bool, String> {
    let deadline = Instant::now() + timeout;
    let mut backoff_ms = 2u64;
    loop {
        let ctrl = provider
            .read_control(target, control_id)
            .map_err(|error| format!("unconfirmed:{error}"))?;
        match ctrl.expanded {
            Some(true) => return Ok(true),
            None => return Ok(false),
            Some(false) => {
                let now = Instant::now();
                if now >= deadline {
                    return Err(format!("unconfirmed:{unconfirmed_reason}"));
                }
                let remaining = deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms).min(15);
            }
        }
    }
}

fn confirm_popup_expansion<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    control_id: u64,
    timeout: Duration,
) -> Result<bool, String> {
    confirm_popup_expansion_with_reason(
        provider,
        target,
        control_id,
        timeout,
        "model_picker_open_readback",
    )
}

fn poll_optional_popup_expansion<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    control_id: u64,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    let mut backoff_ms = 2u64;
    loop {
        let Ok(ctrl) = provider.read_control(target, control_id) else {
            return false;
        };
        match ctrl.expanded {
            Some(true) => return true,
            None => return false,
            Some(false) => {
                let now = Instant::now();
                if now >= deadline {
                    return false;
                }
                let remaining = deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms).min(15);
            }
        }
    }
}

fn select_latest_subagent_trigger(
    window: &ManagedWindow,
    matches_popup_label: fn(&str) -> bool,
    matches_button_label: Option<fn(&str) -> bool>,
) -> Option<&ManagedControl> {
    if let Some(popup) = window.controls.iter().rfind(|c| {
        c.enabled && c.pressable && c.role == "AXPopUpButton" && matches_popup_label(&c.label)
    }) {
        return Some(popup);
    }
    let button_matcher = matches_button_label?;
    window
        .controls
        .iter()
        .rfind(|c| c.enabled && c.pressable && c.role == "AXButton" && button_matcher(&c.label))
}

fn observe_subagent_picker_popup_state(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> ObservedModelPickerPopupState {
    let trigger = match adapter {
        ManagedAdapter::Antigravity => {
            select_latest_subagent_trigger(window, ag::is_subagent_popup_trigger, None)
        }
        ManagedAdapter::Dsh => select_latest_subagent_trigger(
            window,
            is_dsh_subagent_picker_trigger,
            Some(is_dsh_subagent_picker_trigger),
        ),
        ManagedAdapter::Codex => select_latest_subagent_trigger(
            window,
            is_codex_subagent_picker_trigger,
            Some(is_codex_subagent_picker_trigger),
        ),
        ManagedAdapter::GrokBot => None,
    };
    match trigger.and_then(|c| c.expanded) {
        Some(true) => ObservedModelPickerPopupState::Open,
        Some(false) => ObservedModelPickerPopupState::Closed,
        None => ObservedModelPickerPopupState::Unknown,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivePickerKind {
    Model,
    Subagent,
}

struct ActivePickerTarget {
    kind: ActivePickerKind,
    adapter: ManagedAdapter,
    target: ManagedWindowIdentity,
    container: ContainerIdentity,
    updated_at: Instant,
    ax_open_confirmed: bool,
    trigger_id: Option<u64>,
}

struct DismissRequest {
    target: Option<ManagedWindowIdentity>,
    popover_item_id: Option<u64>,
    generation: u64,
    deadline: Option<Instant>,
    shutdown: bool,
    owned_by_us: bool,
}

struct DismissState {
    lock: Mutex<DismissRequest>,
    cvar: Condvar,
}

pub struct ManagedAxControls<P: 'static> {
    provider: Arc<Mutex<P>>,
    readback_timeout: Duration,
    auto_dismiss_delay: Duration,
    dictation_leases: Mutex<DictationLeaseRegistry>,
    active_picker_target: Mutex<Option<ActivePickerTarget>>,
    dismiss_state: Arc<DismissState>,
    worker_handle: Option<std::thread::JoinHandle<()>>,
}

impl<P> std::fmt::Debug for ManagedAxControls<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ManagedAxControls")
            .field("readback_timeout", &self.readback_timeout)
            .field("auto_dismiss_delay", &self.auto_dismiss_delay)
            .finish()
    }
}

impl<P: 'static> Drop for ManagedAxControls<P> {
    fn drop(&mut self) {
        {
            let mut state = self.dismiss_state.lock.lock().unwrap();
            state.shutdown = true;
            self.dismiss_state.cvar.notify_all();
        }
        if let Some(handle) = self.worker_handle.take() {
            let _ = handle.join();
        }
    }
}

impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    pub fn new(provider: P) -> Self {
        Self::with_timeouts(
            provider,
            Duration::from_millis(900),
            Duration::from_millis(1500),
        )
    }

    pub fn with_readback_timeout(provider: P, readback_timeout: Duration) -> Self {
        Self::with_timeouts(provider, readback_timeout, Duration::from_millis(1500))
    }

    pub fn with_auto_dismiss_delay(provider: P, auto_dismiss_delay: Duration) -> Self {
        Self::with_timeouts(provider, Duration::from_millis(900), auto_dismiss_delay)
    }

    pub fn with_timeouts(
        provider: P,
        readback_timeout: Duration,
        auto_dismiss_delay: Duration,
    ) -> Self {
        let provider = Arc::new(Mutex::new(provider));
        let dismiss_state = Arc::new(DismissState {
            lock: Mutex::new(DismissRequest {
                target: None,
                popover_item_id: None,
                generation: 0,
                deadline: None,
                shutdown: false,
                owned_by_us: false,
            }),
            cvar: Condvar::new(),
        });
        let worker_provider = Arc::clone(&provider);
        let worker_state = Arc::clone(&dismiss_state);
        let worker_handle = std::thread::spawn(move || loop {
            let mut state = worker_state.lock.lock().unwrap();
            if state.shutdown {
                break;
            }
            match state.deadline {
                None => {
                    state = worker_state.cvar.wait(state).unwrap();
                }
                Some(deadline) => {
                    let now = Instant::now();
                    if now < deadline {
                        let wait_time = deadline - now;
                        let (next_state, _) =
                            worker_state.cvar.wait_timeout(state, wait_time).unwrap();
                        state = next_state;
                    } else {
                        let gen = state.generation;
                        let target = state.target.clone();
                        state.deadline = None;
                        drop(state);

                        if let Some(target) = target {
                            let mut p = worker_provider.lock().unwrap();
                            let current = worker_state.lock.lock().unwrap();
                            if current.generation == gen && !current.shutdown {
                                drop(current);
                                if p.process_has_exited(target.pid) {
                                    let mut current = worker_state.lock.lock().unwrap();
                                    if current.generation == gen && !current.shutdown {
                                        current.owned_by_us = false;
                                        current.target = None;
                                        current.popover_item_id = None;
                                    }
                                } else if let Ok(window) = p.read(&target) {
                                    let has_popover = window.controls.iter().any(|c| {
                                        c.role == "AXMenuItem"
                                            && is_codex_popover_menu_item(&c.label)
                                    });
                                    if has_popover {
                                        let current = worker_state.lock.lock().unwrap();
                                        if current.generation == gen && !current.shutdown {
                                            drop(current);
                                            let _ = p.send_window_key(&target, 0x35, &[]);
                                            let mut current = worker_state.lock.lock().unwrap();
                                            if current.generation == gen && !current.shutdown {
                                                current.owned_by_us = false;
                                                current.target = None;
                                                current.popover_item_id = None;
                                            }
                                        }
                                    } else {
                                        let mut current = worker_state.lock.lock().unwrap();
                                        if current.generation == gen && !current.shutdown {
                                            current.owned_by_us = false;
                                            current.target = None;
                                            current.popover_item_id = None;
                                        }
                                    }
                                } else {
                                    let mut current = worker_state.lock.lock().unwrap();
                                    if current.generation == gen && !current.shutdown {
                                        current.owned_by_us = false;
                                        current.target = None;
                                        current.popover_item_id = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        Self {
            provider,
            readback_timeout,
            auto_dismiss_delay,
            dictation_leases: Mutex::new(DictationLeaseRegistry::default()),
            active_picker_target: Mutex::new(None),
            dismiss_state,
            worker_handle: Some(worker_handle),
        }
    }

    pub fn auto_dismiss_delay(&self) -> Duration {
        self.auto_dismiss_delay
    }

    fn begin_codex_reasoning_turn(&self) -> bool {
        self.begin_codex_reasoning_turn_with_popover().0
    }

    fn begin_codex_reasoning_turn_with_popover(
        &self,
    ) -> (bool, Option<(ManagedWindowIdentity, u64)>) {
        let mut state = self.dismiss_state.lock.lock().unwrap();
        state.generation = state.generation.wrapping_add(1);
        state.deadline = None;
        self.dismiss_state.cvar.notify_all();
        let cached = state.target.clone().zip(state.popover_item_id);
        (state.owned_by_us, cached)
    }

    fn record_codex_popover_item(&self, target: &ManagedWindowIdentity, item_id: Option<u64>) {
        let mut state = self.dismiss_state.lock.lock().unwrap();
        state.target = item_id.map(|_| target.clone());
        state.popover_item_id = item_id;
    }

    fn set_codex_popover_owned(&self, owned: bool) {
        let mut state = self.dismiss_state.lock.lock().unwrap();
        state.generation = state.generation.wrapping_add(1);
        state.deadline = None;
        state.owned_by_us = owned;
        if !owned {
            state.target = None;
            state.popover_item_id = None;
        }
        self.dismiss_state.cvar.notify_all();
    }

    fn schedule_auto_dismiss(&self, target: &ManagedWindowIdentity) {
        let mut state = self.dismiss_state.lock.lock().unwrap();
        state.generation = state.generation.wrapping_add(1);
        state.target = Some(target.clone());
        state.owned_by_us = true;
        state.deadline = Some(Instant::now() + self.auto_dismiss_delay);
        self.dismiss_state.cvar.notify_all();
    }

    pub fn inspect(&self, adapter: &str) -> Result<ManagedControlReadiness, String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            PreserveFocus,
        )?;
        Ok(ManagedControlReadiness {
            editable_inputs: window
                .controls
                .iter()
                .filter(|control| {
                    control.enabled && control.editable && control.role == "AXTextArea"
                })
                .count(),
            dictation: dictation_control(&window, adapter).map(|(state, _)| state),
        })
    }

    pub fn toggle_dictation(&self, adapter: &str) -> Result<ObservedDictationState, String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = provider
            .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
            .and_then(|(w, _)| {
                (w.identity.bundle_id == adapter.bundle_id()
                    && dictation_control(&w, adapter).is_ok())
                .then_some(w)
            });
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::FocusedPane,
                InteractiveBringToFront,
            )?,
        };
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
        let (state, control) = dictation_control(&window, adapter)?;
        let desired = match state {
            ObservedDictationState::Idle => ObservedDictationState::Recording,
            ObservedDictationState::Recording => ObservedDictationState::Idle,
        };
        let result = press_and_confirm(
            &mut *provider,
            &window.identity,
            adapter,
            control,
            desired,
            self.readback_timeout,
        );
        if result.is_ok() && desired == ObservedDictationState::Idle {
            leases.release_claim(&mut *provider, &window.identity.bundle_id);
        } else if result.is_ok()
            || result
                .as_ref()
                .is_err_and(|error| error.starts_with("unconfirmed:"))
        {
            leases.retain_claim(&mut *provider, &window.identity)?;
        }
        result?;
        Ok(desired)
    }

    pub fn toggle_live_voice(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if !matches!(
            adapter,
            ManagedAdapter::Antigravity | ManagedAdapter::GrokBot
        ) {
            return Err(blocked("unsupported_live_voice_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        match adapter {
            ManagedAdapter::Antigravity => {
                let composer_window = provider
                    .try_capture_focused_composer(
                        ManagedAdapter::Antigravity.bundle_id(),
                        InteractiveBringToFront,
                    )?
                    .and_then(|(w, _)| {
                        (w.identity.bundle_id == ManagedAdapter::Antigravity.bundle_id()
                            && live_voice_control(&w).is_ok())
                        .then_some(w)
                    });
                let window = match composer_window {
                    Some(window) => window,
                    None => capture(
                        &mut *provider,
                        ManagedAdapter::Antigravity,
                        CaptureScope::FocusedPane,
                        InteractiveBringToFront,
                    )?,
                };
                let (active, control) = live_voice_control(&window)?;
                provider.press(&window.identity, control)?;
                let deadline = Instant::now() + self.readback_timeout;
                let mut backoff_ms = 2u64;
                loop {
                    let current = read_composer(&mut *provider, &window.identity)
                        .map_err(|error| format!("unconfirmed:{error}"))?;
                    if live_voice_control(&current)
                        .is_ok_and(|(now_active, _)| now_active != active)
                    {
                        return Ok(());
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        return Err("unconfirmed:live_voice_readback".into());
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                }
            }
            ManagedAdapter::GrokBot => {
                let window = capture(
                    &mut *provider,
                    ManagedAdapter::GrokBot,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?;
                let (active, control) = grokbot_live_voice_control(&window)?;
                provider.press(&window.identity, control)?;
                let deadline = Instant::now() + self.readback_timeout;
                let mut backoff_ms = 2u64;
                loop {
                    let current = read(&mut *provider, &window.identity)
                        .map_err(|error| format!("unconfirmed:{error}"))?;
                    let has_hangup = current
                        .controls
                        .iter()
                        .any(|c| is_grokbot_voice_chat_end(&c.label));
                    if (!active && has_hangup) || (active && !has_hangup) {
                        return Ok(());
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        return Err("unconfirmed:live_voice_readback".into());
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                }
            }
            _ => unreachable!(),
        }
    }

    pub fn stop_dictation(&self, adapter: &str) -> Result<bool, String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = provider
            .try_capture_focused_composer(adapter.bundle_id(), PreserveFocus)?
            .and_then(|(w, _)| {
                (w.identity.bundle_id == adapter.bundle_id()
                    && w.controls
                        .iter()
                        .any(|control| adapter.matches_dictation_label(&control.label)))
                .then_some(w)
            });
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::FocusedPane,
                PreserveFocus,
            )?,
        };
        self.stop_in_window(&mut *provider, &window, adapter)
    }

    pub fn start_dictation(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = provider
            .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
            .and_then(|(w, _)| {
                (w.identity.bundle_id == adapter.bundle_id()
                    && dictation_control(&w, adapter).is_ok())
                .then_some(w)
            });
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::FocusedPane,
                InteractiveBringToFront,
            )?,
        };
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
        let (state, control) = dictation_control(&window, adapter)?;
        if state != ObservedDictationState::Idle {
            return Err(blocked("dictation_already_recording"));
        }
        let result = press_and_confirm(
            &mut *provider,
            &window.identity,
            adapter,
            control,
            ObservedDictationState::Recording,
            self.readback_timeout,
        );
        if result.is_ok()
            || result
                .as_ref()
                .is_err_and(|error| error.starts_with("unconfirmed:"))
        {
            leases.retain_claim(&mut *provider, &window.identity)?;
        }
        result
    }

    pub(crate) fn retains_dictation_target(&self, adapter: &str) -> bool {
        managed_adapter(adapter).is_ok_and(|adapter| {
            self.dictation_leases
                .lock()
                .map_or(true, |leases| leases.has_claim(adapter.bundle_id()))
        })
    }

    pub fn stop_owned_dictations(&self) -> Result<(), String> {
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.stop_all_owned(&mut *provider, self.readback_timeout)
    }

    fn stop_in_window(
        &self,
        provider: &mut P,
        window: &ManagedWindow,
        adapter: ManagedAdapter,
    ) -> Result<bool, String> {
        self.stop_in_window_with_snapshot(provider, window, adapter, false)
            .map(|(stopped, _)| stopped)
    }

    fn stop_in_window_with_snapshot(
        &self,
        provider: &mut P,
        window: &ManagedWindow,
        adapter: ManagedAdapter,
        reuse_captured_snapshot: bool,
    ) -> Result<(bool, ManagedWindow), String> {
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.reconcile_for_captured_window(provider, window, adapter)?;
        let allow_absent = !leases.has_claim(&window.identity.bundle_id);
        let result = stop_in_window_with_snapshot(
            provider,
            window,
            adapter,
            self.readback_timeout,
            allow_absent,
            reuse_captured_snapshot && allow_absent,
        );
        if result.is_ok() {
            leases.release_claim(provider, &window.identity.bundle_id);
        } else if result
            .as_ref()
            .is_err_and(|error| error.starts_with("unconfirmed:"))
        {
            leases.retain_claim(provider, &window.identity)?;
        }
        result
    }

    pub fn focus_input(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((identity, control)) =
            provider.try_capture_focused_input(adapter.bundle_id(), InteractiveBringToFront)?
        {
            if identity.bundle_id == adapter.bundle_id()
                && control.role == "AXTextArea"
                && control.enabled
                && control.editable
                && control.focused
            {
                return confirm_focused_input(
                    &mut *provider,
                    &identity,
                    control.id,
                    self.readback_timeout,
                )
                .map(|_| ());
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;
        focus_in_window(&mut *provider, &window.identity, self.readback_timeout).map(|_| ())
    }

    pub fn set_side_panel_open(&self, adapter: &str, open: bool) -> Result<(), String> {
        let target_adapter = managed_adapter(adapter)?;
        if !matches!(
            target_adapter,
            ManagedAdapter::Antigravity | ManagedAdapter::Codex
        ) {
            return Err(blocked("unsupported_side_panel_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            target_adapter,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        if target_adapter == ManagedAdapter::Codex {
            return self.set_codex_side_panel_open_in_window(&mut *provider, window, open);
        }
        let btn = window
            .controls
            .iter()
            .find(|c| c.role == "AXButton" && ag::is_toggle_side_panel(&c.label))
            .ok_or_else(|| blocked("side_panel_control_not_found"))?;
        if !btn.enabled || !btn.pressable {
            return Err(blocked("side_panel_unavailable"));
        }
        let btn_id = btn.id;
        let current_open = btn
            .expanded
            .ok_or_else(|| blocked("side_panel_state_unknown"))?;
        if current_open == open {
            return Ok(());
        }
        provider.press(&window.identity, btn_id)?;
        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        let deadline = Instant::now() + timeout;
        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let mut backoff_ms = 2u64;
        loop {
            let observed_expanded = match provider.read_control(&window.identity, btn_id) {
                Ok(ctrl) => ctrl.expanded,
                Err(err) if is_transient_removal(&err) => {
                    let refreshed = read(&mut *provider, &window.identity)
                        .map_err(|e| format!("unconfirmed:{e}"))?;
                    refreshed
                        .controls
                        .iter()
                        .find(|c| c.role == "AXButton" && ag::is_toggle_side_panel(&c.label))
                        .and_then(|c| c.expanded)
                }
                Err(error) => return Err(format!("unconfirmed:{error}")),
            };
            if observed_expanded == Some(open) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!(
                    "unconfirmed:{}",
                    if open {
                        "side_panel_open"
                    } else {
                        "side_panel_close"
                    }
                ));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    fn set_codex_side_panel_open_in_window(
        &self,
        provider: &mut P,
        window: ManagedWindow,
        open: bool,
    ) -> Result<(), String> {
        fn find_toggle(snapshot: &ManagedWindow) -> Option<&ManagedControl> {
            snapshot.controls.iter().find(|c| {
                matches!(
                    c.role.as_str(),
                    "AXCheckBox" | "AXToggleButton" | "AXSwitch" | "AXButton"
                ) && is_codex_side_panel_toggle(&c.label)
            })
        }
        fn observe_open(ctrl: &ManagedControl) -> Option<bool> {
            codex_side_panel_state_from_label(&ctrl.label).or(ctrl.expanded)
        }

        let btn = find_toggle(&window).ok_or_else(|| blocked("side_panel_control_not_found"))?;
        if !btn.enabled || !btn.pressable {
            return Err(blocked("side_panel_unavailable"));
        }
        let current_open = observe_open(btn).ok_or_else(|| blocked("side_panel_state_unknown"))?;
        if current_open == open {
            return Ok(());
        }
        let mut active_btn_id = btn.id;
        let mut stepped_from_full_view = !open && is_codex_full_view_step_button(&btn.label);
        let identity = window.identity;
        provider.press(&identity, active_btn_id)?;

        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        let deadline = Instant::now() + timeout;
        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let mut backoff_ms = 2u64;
        loop {
            let latest_ctrl = match provider.read_control(&identity, active_btn_id) {
                Ok(ctrl) if is_codex_side_panel_toggle(&ctrl.label) => Some(ctrl),
                Ok(_) => {
                    let refreshed =
                        read(provider, &identity).map_err(|e| format!("unconfirmed:{e}"))?;
                    find_toggle(&refreshed).cloned().inspect(|c| {
                        active_btn_id = c.id;
                    })
                }
                Err(err) if is_transient_removal(&err) => {
                    let refreshed =
                        read(provider, &identity).map_err(|e| format!("unconfirmed:{e}"))?;
                    find_toggle(&refreshed).cloned().inspect(|c| {
                        active_btn_id = c.id;
                    })
                }
                Err(error) => return Err(format!("unconfirmed:{error}")),
            };
            if let Some(ctrl) = latest_ctrl.as_ref() {
                let observed = observe_open(ctrl);
                if observed == Some(open) {
                    return Ok(());
                }
                if stepped_from_full_view
                    && !open
                    && observed == Some(true)
                    && !is_codex_full_view_step_button(&ctrl.label)
                    && ctrl.enabled
                    && ctrl.pressable
                {
                    stepped_from_full_view = false;
                    active_btn_id = ctrl.id;
                    provider.press(&identity, active_btn_id)?;
                    backoff_ms = 2;
                    continue;
                }
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!(
                    "unconfirmed:{}",
                    if open {
                        "side_panel_open"
                    } else {
                        "side_panel_close"
                    }
                ));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn set_codex_sidebar_view(
        &self,
        adapter: &str,
        view: CodexSidebarView,
    ) -> Result<(), String> {
        if ManagedAdapter::parse(adapter) != Some(ManagedAdapter::Codex) {
            return Err(blocked("unsupported_codex_sidebar_view_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let mut current = capture(
            &mut *provider,
            ManagedAdapter::Codex,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = current.identity.clone();
        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        fn find_activity_toggle(snapshot: &ManagedWindow) -> Option<&ManagedControl> {
            snapshot.controls.iter().find(|c| {
                matches!(
                    c.role.as_str(),
                    "AXCheckBox" | "AXToggleButton" | "AXSwitch" | "AXButton"
                ) && is_codex_activity_view_toggle(&c.label)
            })
        }
        fn find_collapsed_sidebar_toggle(snapshot: &ManagedWindow) -> Option<&ManagedControl> {
            snapshot.controls.iter().find(|c| {
                matches!(
                    c.role.as_str(),
                    "AXButton" | "AXCheckBox" | "AXToggleButton"
                ) && (is_codex_open_sidebar_button(&c.label)
                    || (is_codex_toggle_sidebar_button(&c.label)
                        && !is_codex_hide_sidebar_button(&c.label)
                        && c.expanded == Some(false)))
            })
        }
        fn observe_activity_active(
            snapshot: Option<&ManagedWindow>,
            ctrl: &ManagedControl,
        ) -> Option<bool> {
            codex_activity_view_state_from_label(&ctrl.label)
                .or(ctrl.expanded)
                .or_else(|| {
                    snapshot.and_then(|win| {
                        win.controls
                            .iter()
                            .any(|c| is_codex_activity_view_active_marker(&c.label))
                            .then_some(true)
                    })
                })
        }

        if find_activity_toggle(&current).is_none() {
            let toggle = find_collapsed_sidebar_toggle(&current)
                .ok_or_else(|| blocked("codex_activity_view_control_not_found"))?;
            if !toggle.enabled || !toggle.pressable {
                return Err(blocked("codex_activity_view_unavailable"));
            }
            let toggle_id = toggle.id;
            provider.press(&identity, toggle_id)?;
            let expand_deadline = Instant::now() + timeout;
            let mut backoff_ms = 2u64;
            loop {
                let polled = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                if find_activity_toggle(&polled).is_some() {
                    current = polled;
                    break;
                }
                let now = Instant::now();
                if now >= expand_deadline {
                    return Err(blocked("codex_activity_view_control_not_found"));
                }
                let remaining = expand_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
            }
        }

        let want_active = matches!(view, CodexSidebarView::Activity);
        let trigger = find_activity_toggle(&current)
            .ok_or_else(|| blocked("codex_activity_view_control_not_found"))?;
        if !trigger.enabled || !trigger.pressable {
            return Err(blocked("codex_activity_view_unavailable"));
        }
        let current_active = observe_activity_active(Some(&current), trigger)
            .ok_or_else(|| blocked("codex_activity_view_state_unknown"))?;
        if current_active == want_active {
            return Ok(());
        }
        let mut trigger_id = trigger.id;
        provider.press(&identity, trigger_id)?;

        let deadline = Instant::now() + timeout;
        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let mut backoff_ms = 2u64;
        loop {
            let observed_active = match provider.read_control(&identity, trigger_id) {
                Ok(ctrl) if is_codex_activity_view_toggle(&ctrl.label) => {
                    match observe_activity_active(None, &ctrl) {
                        Some(state) => Some(state),
                        None => {
                            let refreshed =
                                read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                            find_activity_toggle(&refreshed).and_then(|c| {
                                trigger_id = c.id;
                                observe_activity_active(Some(&refreshed), c)
                            })
                        }
                    }
                }
                Ok(_) => {
                    let refreshed = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                    find_activity_toggle(&refreshed).and_then(|c| {
                        trigger_id = c.id;
                        observe_activity_active(Some(&refreshed), c)
                    })
                }
                Err(err) if is_transient_removal(&err) => {
                    let refreshed = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                    find_activity_toggle(&refreshed).and_then(|c| {
                        trigger_id = c.id;
                        observe_activity_active(Some(&refreshed), c)
                    })
                }
                Err(error) => return Err(unconfirmed_error(error)),
            };
            if observed_active == Some(want_active) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!(
                    "unconfirmed:{}",
                    if want_active {
                        "codex_activity_view_open"
                    } else {
                        "codex_activity_view_close"
                    }
                ));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn set_sidebar_grouping(
        &self,
        adapter: &str,
        grouping: AntigravitySidebarGrouping,
    ) -> Result<(), String> {
        if !matches!(
            ManagedAdapter::parse(adapter),
            Some(ManagedAdapter::Antigravity)
        ) {
            return Err(blocked("unsupported_sidebar_grouping_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let mut current = capture(
            &mut *provider,
            ManagedAdapter::Antigravity,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = current.identity.clone();
        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        let focus_settle = if self.readback_timeout >= Duration::from_millis(100) {
            Duration::from_millis(35)
        } else {
            Duration::ZERO
        };
        let escape_settle = if self.readback_timeout >= Duration::from_millis(100) {
            Duration::from_millis(30)
        } else {
            Duration::ZERO
        };

        if find_customize_sidebar_trigger(&current).is_none() {
            let toggle = find_collapsed_sidebar_toggle(&current)
                .ok_or_else(|| blocked("sidebar_customize_control_not_found"))?;
            if !toggle.enabled || !toggle.pressable {
                return Err(blocked("sidebar_customize_unavailable"));
            }
            let toggle_id = toggle.id;
            provider.press(&identity, toggle_id)?;
            let expand_deadline = Instant::now() + timeout;
            let mut backoff_ms = 2u64;
            loop {
                let polled = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                if find_customize_sidebar_trigger(&polled).is_some() {
                    current = polled;
                    break;
                }
                let now = Instant::now();
                if now >= expand_deadline {
                    return Err(blocked("sidebar_customize_control_not_found"));
                }
                let remaining = expand_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
            }
        }

        let trigger = find_customize_sidebar_trigger(&current)
            .ok_or_else(|| blocked("sidebar_customize_control_not_found"))?;
        if !trigger.enabled || !trigger.pressable {
            return Err(blocked("sidebar_customize_unavailable"));
        }
        let trigger_id = trigger.id;
        let trigger_expanded = trigger.expanded;

        if find_group_by_menu_item(&current).is_none()
            && matching_sidebar_grouping_options(&current, grouping).is_empty()
        {
            if trigger_expanded != Some(true) {
                provider.press(&identity, trigger_id)?;
            }
            let menu_deadline = Instant::now() + timeout;
            let mut backoff_ms = 2u64;
            loop {
                let polled = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                if find_group_by_menu_item(&polled).is_some() {
                    current = polled;
                    break;
                }
                let now = Instant::now();
                if now >= menu_deadline {
                    if find_customize_sidebar_trigger(&polled)
                        .is_some_and(|c| c.expanded == Some(true))
                    {
                        let _ = provider.send_window_key(&identity, 0x35, &[]);
                    }
                    return Err("unconfirmed:sidebar_customize_menu_open".into());
                }
                let remaining = menu_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
            }
        }

        if find_group_by_menu_item(&current)
            .is_some_and(|item| group_by_menu_item_matches_grouping(&item.label, grouping))
        {
            let close_timeout = timeout.min(Duration::from_millis(400));
            let close_deadline = Instant::now() + close_timeout;
            let escape_fallback_at =
                Instant::now() + (close_timeout / 3).min(Duration::from_millis(120));
            let mut sent_escape = false;
            let close_with_escape = |provider: &mut P, snapshot: &ManagedWindow| {
                let has_submenu = has_sidebar_grouping_submenu_items(snapshot);
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                if has_submenu {
                    if !escape_settle.is_zero() {
                        std::thread::sleep(escape_settle);
                    }
                    let _ = provider.send_window_key(&identity, 0x35, &[]);
                }
            };
            if let Some(close_trigger) = find_customize_sidebar_trigger(&current)
                .filter(|c| c.enabled && c.pressable && c.expanded == Some(true))
            {
                if provider.press(&identity, close_trigger.id).is_err() {
                    close_with_escape(&mut *provider, &current);
                    sent_escape = true;
                }
            } else {
                close_with_escape(&mut *provider, &current);
                sent_escape = true;
            }
            let mut close_backoff_ms = 2u64;
            loop {
                if let Ok(polled) = read(&mut *provider, &identity) {
                    if is_sidebar_customize_menu_closed(&polled) {
                        return Ok(());
                    }
                    if !sent_escape && Instant::now() >= escape_fallback_at {
                        close_with_escape(&mut *provider, &polled);
                        sent_escape = true;
                        close_backoff_ms = 2;
                    }
                }
                let now = Instant::now();
                if now >= close_deadline {
                    if !sent_escape {
                        close_with_escape(&mut *provider, &current);
                    }
                    return Ok(());
                }
                let remaining = close_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(close_backoff_ms)));
                close_backoff_ms = next_readback_backoff_ms(close_backoff_ms);
            }
        }

        let initial_options = matching_sidebar_grouping_options(&current, grouping);
        if initial_options.len() > 1 {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(blocked("sidebar_grouping_option_unavailable"));
        }
        if initial_options.is_empty() {
            let Some(group_by_item) = find_group_by_menu_item(&current) else {
                dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                return Err(blocked("sidebar_grouping_option_unavailable"));
            };
            let group_by_id = group_by_item.id;
            if let Err(error) = provider.focus_control(&identity, group_by_id) {
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                return Err(error);
            }
            if !focus_settle.is_zero() {
                std::thread::sleep(focus_settle);
            }
            if let Err(error) = provider.activate_window(&identity) {
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                return Err(error);
            }
            if let Err(error) = provider.send_window_key(&identity, 0x7C, &[]) {
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                return Err(error);
            }
            let submenu_deadline = Instant::now() + timeout;
            let mut submenu_backoff_ms = 2u64;
            loop {
                let polled = match read(&mut *provider, &identity) {
                    Ok(window) => window,
                    Err(error) => {
                        dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                        return Err(unconfirmed_error(error));
                    }
                };
                let options = matching_sidebar_grouping_options(&polled, grouping);
                if options.len() == 1 {
                    current = polled;
                    break;
                }
                if options.len() > 1 {
                    dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                    return Err(blocked("sidebar_grouping_option_unavailable"));
                }
                let now = Instant::now();
                if now >= submenu_deadline {
                    dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                    return Err("unconfirmed:sidebar_grouping_submenu_open".into());
                }
                let remaining = submenu_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(submenu_backoff_ms)));
                submenu_backoff_ms = next_readback_backoff_ms(submenu_backoff_ms);
            }
        }

        let target_options = matching_sidebar_grouping_options(&current, grouping);
        let [target_option] = target_options.as_slice() else {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(blocked("sidebar_grouping_option_unavailable"));
        };
        if !target_option.enabled || !target_option.pressable {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(blocked("sidebar_grouping_option_unavailable"));
        }
        let target_option_id = target_option.id;
        if let Err(error) = provider.press(&identity, target_option_id) {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(error);
        }

        let readback_deadline = Instant::now() + timeout;
        let mut readback_backoff_ms = 2u64;
        loop {
            let polled = match read(&mut *provider, &identity) {
                Ok(window) => window,
                Err(error) => {
                    dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                    return Err(unconfirmed_error(error));
                }
            };
            if is_sidebar_customize_menu_closed(&polled) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= readback_deadline {
                dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                return Err("unconfirmed:sidebar_grouping_readback".into());
            }
            let remaining = readback_deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(readback_backoff_ms)));
            readback_backoff_ms = next_readback_backoff_ms(readback_backoff_ms);
        }
    }

    pub fn open_side_question(&self, adapter: &str) -> Result<(), String> {
        if managed_adapter(adapter)? != ManagedAdapter::Antigravity {
            return Err(blocked("unsupported_side_question_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            ManagedAdapter::Antigravity,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = window.identity.clone();
        provider.activate_window(&identity)?;

        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(1200)
        } else if self.readback_timeout < Duration::from_millis(100) {
            self.readback_timeout * 2
        } else {
            self.readback_timeout.max(Duration::from_millis(1200))
        };
        let deadline = Instant::now() + timeout;
        let mut initial_window = Some(window);
        let mut pressed_toggle_panel = false;
        let mut pressed_new_tab = false;
        let mut pressed_side_question = false;
        let mut pressed_new_side_question = false;
        let mut backoff_ms = 2u64;

        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };

        loop {
            let pressed_any = pressed_toggle_panel
                || pressed_new_tab
                || pressed_side_question
                || pressed_new_side_question;

            if initial_window.is_none() && Instant::now() >= deadline {
                if pressed_any {
                    return Err("unconfirmed:side_question_open".into());
                } else {
                    return Err(blocked("side_question_control_not_found"));
                }
            }

            let current = match initial_window.take() {
                Some(snapshot) => snapshot,
                None => match read(&mut *provider, &identity) {
                    Ok(window) => window,
                    Err(error) if pressed_any => return Err(format!("unconfirmed:{error}")),
                    Err(error) => return Err(error),
                },
            };

            let side_question_input = current.controls.iter().find(|c| {
                c.enabled
                    && c.editable
                    && matches!(c.role.as_str(), "AXTextArea" | "AXTextField")
                    && is_side_question_input(c)
            });

            if let Some(input) = side_question_input {
                let id = input.id;
                if let Err(err) = provider.focus(&identity, id) {
                    if pressed_any && is_transient_removal(&err) && Instant::now() < deadline {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                        backoff_ms = next_readback_backoff_ms(backoff_ms);
                        continue;
                    }
                    return Err(err);
                }
                let focus_timeout = if self.readback_timeout.is_zero() {
                    Duration::from_millis(1200)
                } else {
                    self.readback_timeout.max(Duration::from_millis(300))
                };
                let focus_deadline = Instant::now() + focus_timeout;
                let mut focus_backoff_ms = 2u64;
                loop {
                    let control = provider
                        .read_control(&identity, id)
                        .map_err(|error| format!("unconfirmed:{error}"))?;
                    if control.id == id && control.editable && control.focused {
                        return Ok(());
                    }
                    let now = Instant::now();
                    if now >= focus_deadline {
                        return Err("unconfirmed:input_focus".into());
                    }
                    let remaining = focus_deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(focus_backoff_ms)));
                    focus_backoff_ms = next_readback_backoff_ms(focus_backoff_ms);
                }
            }

            let toggle_panel_btn = current.controls.iter().find(|c| {
                c.role == "AXButton"
                    && ag::is_toggle_side_panel(&c.label)
                    && c.enabled
                    && c.pressable
            });

            if let Some(btn) = current.controls.iter().find(|c| {
                c.role == "AXButton"
                    && ag::is_new_side_question(&c.label)
                    && c.enabled
                    && c.pressable
            }) {
                if !pressed_new_side_question {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_new_side_question = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_side_question(&c.label))
            {
                if !btn.enabled || !btn.pressable {
                    return Err(blocked("side_question_unavailable"));
                }
                if !pressed_side_question {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_side_question = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = toggle_panel_btn.filter(|btn| btn.expanded == Some(false)) {
                if !pressed_toggle_panel {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_toggle_panel = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = current.controls.iter().find(|c| {
                c.role == "AXButton" && ag::is_new_tab(&c.label) && c.enabled && c.pressable
            }) {
                if !pressed_new_tab {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_new_tab = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = toggle_panel_btn.filter(|btn| btn.expanded != Some(true)) {
                if !pressed_toggle_panel {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_toggle_panel = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            }

            let remaining = deadline.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn open_browser(&self, adapter: &str) -> Result<(), String> {
        if managed_adapter(adapter)? != ManagedAdapter::Antigravity {
            return Err(blocked("unsupported_browser_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            ManagedAdapter::Antigravity,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = window.identity.clone();
        provider.activate_window(&identity)?;

        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(3500)
        } else if self.readback_timeout < Duration::from_millis(100) {
            self.readback_timeout * 2
        } else {
            self.readback_timeout.max(Duration::from_millis(3500))
        };
        let started = Instant::now();
        let deadline = started + timeout;
        let discovery_deadline = started + timeout.min(BROWSER_PRE_MUTATION_DISCOVERY_TIMEOUT);
        let mut initial_window = Some(window);
        let mut pressed_toggle_panel = false;
        let mut pressed_new_tab = false;
        let mut pressed_clear_search = false;
        let mut pressed_browser = false;
        let mut backoff_ms = 2u64;

        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let wrap_post_mutation = |err: String, pressed_any: bool| {
            if pressed_any && !err.starts_with("unconfirmed:") {
                format!("unconfirmed:{err}")
            } else {
                err
            }
        };
        let try_press = |provider: &mut P,
                         flag: &mut bool,
                         control_id: u64,
                         pressed_any: bool|
         -> Result<bool, String> {
            if *flag {
                return Ok(false);
            }
            match provider.press(&identity, control_id) {
                Ok(()) => {
                    *flag = true;
                    Ok(true)
                }
                Err(err)
                    if pressed_any && is_transient_removal(&err) && Instant::now() < deadline =>
                {
                    Ok(false)
                }
                Err(err) => Err(wrap_post_mutation(err, pressed_any)),
            }
        };

        loop {
            let pressed_any =
                pressed_toggle_panel || pressed_new_tab || pressed_clear_search || pressed_browser;
            let active_deadline = if pressed_any {
                deadline
            } else {
                discovery_deadline
            };

            if initial_window.is_none() && Instant::now() >= active_deadline {
                if pressed_any {
                    return Err("unconfirmed:browser_open".into());
                } else {
                    return Err(blocked("browser_control_not_found"));
                }
            }

            let current = match initial_window.take() {
                Some(snapshot) => snapshot,
                None => match read(&mut *provider, &identity) {
                    Ok(snapshot) => snapshot,
                    Err(error) => return Err(wrap_post_mutation(error, pressed_any)),
                },
            };

            let toggle_panel_btn = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_toggle_side_panel(&c.label));
            let panel_collapsed = toggle_panel_btn.is_some_and(|btn| btn.expanded == Some(false));

            if panel_collapsed {
                let btn = toggle_panel_btn.expect("panel_collapsed implies toggle_panel_btn");
                if !pressed_toggle_panel {
                    if !btn.enabled || !btn.pressable {
                        return Err(wrap_post_mutation(
                            blocked("browser_unavailable"),
                            pressed_any,
                        ));
                    }
                    if try_press(
                        &mut provider,
                        &mut pressed_toggle_panel,
                        btn.id,
                        pressed_any,
                    )? {
                        backoff_ms = 2;
                    }
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
                continue;
            }

            if is_antigravity_browser_open(&current) {
                return Ok(());
            }

            if pressed_browser {
                let remaining = deadline.saturating_duration_since(Instant::now());
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
                continue;
            }

            let has_new_tab_search = current
                .controls
                .iter()
                .any(|c| c.role == "AXTextField" && ag::is_search_for_content_to_open(&c.label));

            let browser_btn = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_browser(&c.label))
                .or_else(|| {
                    has_new_tab_search.then(|| {
                        current
                            .controls
                            .iter()
                            .find(|c| c.role == "AXButton" && ag::is_preview(&c.label))
                    })?
                });

            if let Some(btn) = browser_btn {
                if !btn.enabled || !btn.pressable {
                    return Err(wrap_post_mutation(
                        blocked("browser_unavailable"),
                        pressed_any,
                    ));
                }
                if try_press(&mut provider, &mut pressed_browser, btn.id, pressed_any)? {
                    backoff_ms = 2;
                }
            } else if has_new_tab_search {
                if let Some(btn) = current.controls.iter().find(|c| {
                    c.role == "AXButton"
                        && ag::is_clear_search(&c.label)
                        && c.enabled
                        && c.pressable
                }) {
                    if try_press(
                        &mut provider,
                        &mut pressed_clear_search,
                        btn.id,
                        pressed_any,
                    )? {
                        backoff_ms = 2;
                    }
                }
            } else if let Some(btn) = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_new_tab(&c.label))
            {
                if !pressed_new_tab {
                    if !btn.enabled || !btn.pressable {
                        return Err(wrap_post_mutation(
                            blocked("browser_unavailable"),
                            pressed_any,
                        ));
                    }
                    if try_press(&mut provider, &mut pressed_new_tab, btn.id, pressed_any)? {
                        backoff_ms = 2;
                    }
                }
            } else if let Some(btn) = toggle_panel_btn.filter(|btn| btn.expanded != Some(true)) {
                if !pressed_toggle_panel {
                    if !btn.enabled || !btn.pressable {
                        return Err(wrap_post_mutation(
                            blocked("browser_unavailable"),
                            pressed_any,
                        ));
                    }
                    if try_press(
                        &mut provider,
                        &mut pressed_toggle_panel,
                        btn.id,
                        pressed_any,
                    )? {
                        backoff_ms = 2;
                    }
                }
            }

            let next_deadline = if pressed_toggle_panel
                || pressed_new_tab
                || pressed_clear_search
                || pressed_browser
            {
                deadline
            } else {
                discovery_deadline
            };
            let remaining = next_deadline.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn new_conversation_in_project(&self, adapter: &str) -> Result<(), String> {
        match ManagedAdapter::parse(adapter) {
            Some(ManagedAdapter::Antigravity) => {
                let mut provider = self
                    .provider
                    .lock()
                    .map_err(|_| blocked("ax_lock_poisoned"))?;
                let window = capture(
                    &mut *provider,
                    ManagedAdapter::Antigravity,
                    CaptureScope::ProjectSidebar,
                    InteractiveBringToFront,
                )?;
                if let Some(id) = project_conversation_control(&window) {
                    return provider.press(&window.identity, id);
                }
            }
            Some(ManagedAdapter::Dsh) => {}
            _ => return Err(blocked("unsupported_project_navigation")),
        }
        self.shortcut(adapter, crate::executor::KEY_CODE_N, &["command".into()])
    }

    pub fn archive_conversation(&self, adapter: &str) -> Result<(), String> {
        if adapter != "antigravity" {
            return Err(blocked("unsupported_agent_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let identity = match provider.try_capture_window_identity(
            ManagedAdapter::Antigravity.bundle_id(),
            InteractiveBringToFront,
        )? {
            Some(identity) => {
                validate_target(&identity, ManagedAdapter::Antigravity.bundle_id())?;
                identity
            }
            None => {
                capture(
                    &mut *provider,
                    ManagedAdapter::Antigravity,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?
                .identity
            }
        };
        provider.archive_conversation(&identity)
    }

    pub fn active_conversation_id(&self, adapter: &str) -> Result<String, String> {
        if adapter != "antigravity" {
            return Err(blocked("unsupported_agent_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let identity = provider.capture_window_identity(
            ManagedAdapter::Antigravity.bundle_id(),
            InteractiveBringToFront,
        )?;
        validate_target(&identity, ManagedAdapter::Antigravity.bundle_id())?;
        let cid = provider.active_conversation_id(&identity)?;
        let trimmed = cid.trim();
        if trimmed.is_empty() {
            return Err(blocked("no_active_conversation"));
        }
        Ok(trimmed.to_string())
    }

    pub fn active_codex_deeplink(&self) -> Result<String, String> {
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let identity =
            provider.capture_window_identity(ManagedAdapter::Codex.bundle_id(), PreserveFocus)?;
        validate_target(&identity, ManagedAdapter::Codex.bundle_id())?;
        let deeplink = provider.active_codex_deeplink(&identity)?;
        let trimmed = deeplink.trim();
        if trimmed.is_empty() {
            return Err(blocked("no_active_conversation"));
        }
        Ok(trimmed.to_string())
    }

    pub fn scroll(&self, request: &DialScrollRequest) -> Result<(), String> {
        let Some(
            adapter @ (ManagedAdapter::Antigravity | ManagedAdapter::Dsh | ManagedAdapter::Codex),
        ) = ManagedAdapter::from_bundle_id(&request.target_bundle_id)
        else {
            return Err(blocked("unsupported_scroll_target"));
        };
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if request.sidebar && adapter == ManagedAdapter::Antigravity {
            let direction = if request.delta_lines < 0 {
                SidebarStepDirection::Previous
            } else {
                SidebarStepDirection::Next
            };
            let identity = match provider
                .try_capture_window_identity(adapter.bundle_id(), InteractiveBringToFront)?
            {
                Some(identity) => {
                    validate_target(&identity, adapter.bundle_id())?;
                    identity
                }
                None => {
                    capture(
                        &mut *provider,
                        adapter,
                        CaptureScope::FullWindow,
                        InteractiveBringToFront,
                    )?
                    .identity
                }
            };
            return provider.step_sidebar_conversation(&identity, direction);
        }
        if !request.jump_to_bottom {
            if let Some(result) =
                provider.try_fast_scroll(adapter.bundle_id(), request, InteractiveBringToFront)
            {
                return result;
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::Scroll,
            InteractiveBringToFront,
        )?;
        provider.scroll(&window.identity, request)?;
        if request.jump_to_bottom {
            focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
        }
        Ok(())
    }

    pub fn submit(&self, adapter: &str, prompt: Option<&str>) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_hit = provider
            .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
            .filter(|(w, _)| w.identity.bundle_id == adapter.bundle_id());
        let (window, fast_focused_input) = match composer_hit {
            Some((w, focused_id)) => (w, Some(focused_id)),
            None => (
                capture(
                    &mut *provider,
                    adapter,
                    CaptureScope::FocusedPane,
                    InteractiveBringToFront,
                )?,
                None,
            ),
        };
        if adapter == ManagedAdapter::GrokBot && prompt.is_none() {
            let has_claim = {
                let mut leases = self
                    .dictation_leases
                    .lock()
                    .map_err(|_| blocked("ax_lock_poisoned"))?;
                leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
                leases.has_claim(&window.identity.bundle_id)
            };
            let current = if fast_focused_input.is_some() && !has_claim {
                window.clone()
            } else {
                read_composer(&mut *provider, &window.identity)?
            };
            let is_recording = current
                .controls
                .iter()
                .any(|c| adapter.matches_stop_label(&c.label));
            let is_finishing = current
                .controls
                .iter()
                .any(|c| adapter.matches_finishing_label(&c.label));
            if is_recording {
                if let Some(send_id) = unique_grokbot_send_button(&current) {
                    provider.press(&window.identity, send_id)?;
                    let deadline = Instant::now() + self.readback_timeout;
                    let mut backoff_ms = 2u64;
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    loop {
                        let polled = match read_composer(&mut *provider, &window.identity) {
                            Ok(snapshot) => snapshot,
                            Err(error) => {
                                leases.retain_claim(&mut *provider, &window.identity)?;
                                return Err(format!("unconfirmed:{error}"));
                            }
                        };
                        if !polled
                            .controls
                            .iter()
                            .any(|c| adapter.matches_stop_label(&c.label))
                        {
                            leases.release_claim(&mut *provider, &window.identity.bundle_id);
                            return Ok(());
                        }
                        let now = Instant::now();
                        if now >= deadline {
                            leases.retain_claim(&mut *provider, &window.identity)?;
                            return Err("unconfirmed:dictation_submit_readback".into());
                        }
                        let remaining = deadline.saturating_duration_since(now);
                        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                        backoff_ms = next_readback_backoff_ms(backoff_ms);
                    }
                }
            } else if is_finishing {
                self.stop_in_window(&mut *provider, &window, adapter)?;
                let deadline = Instant::now() + self.readback_timeout;
                let mut backoff_ms = 2u64;
                loop {
                    let polled = read_composer(&mut *provider, &window.identity)?;
                    if let Some(send_id) = unique_grokbot_send_button(&polled) {
                        return provider.press(&window.identity, send_id);
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                }
                let control =
                    focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
                self.stop_in_window(&mut *provider, &window, adapter)?;
                return provider.submit(&window.identity, control);
            } else if let Some(send_id) = unique_grokbot_send_button(&current) {
                {
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    leases.release_claim(&mut *provider, &window.identity.bundle_id);
                }
                return provider.press(&window.identity, send_id);
            }
        }
        if adapter == ManagedAdapter::Antigravity && prompt.is_none() {
            let is_recording = window
                .controls
                .iter()
                .any(|c| adapter.matches_stop_label(&c.label));
            let is_finishing = window
                .controls
                .iter()
                .any(|c| adapter.matches_finishing_label(&c.label));
            if is_recording || is_finishing {
                {
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
                }
                if let Some(send_id) = unique_submit_button(&window) {
                    provider.press(&window.identity, send_id)?;
                    if !is_recording {
                        let mut leases = self
                            .dictation_leases
                            .lock()
                            .map_err(|_| blocked("ax_lock_poisoned"))?;
                        leases.release_claim(&mut *provider, &window.identity.bundle_id);
                        return Ok(());
                    }
                    let start = Instant::now();
                    let mut deadline = start + self.readback_timeout;
                    let finishing_deadline = if self.readback_timeout >= Duration::from_millis(100)
                    {
                        start + self.readback_timeout.max(Duration::from_millis(3500))
                    } else {
                        deadline
                    };
                    let mut backoff_ms = 2u64;
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    loop {
                        let polled = match read_composer(&mut *provider, &window.identity) {
                            Ok(snapshot) => snapshot,
                            Err(error) => {
                                leases.retain_claim(&mut *provider, &window.identity)?;
                                return Err(format!("unconfirmed:{error}"));
                            }
                        };
                        let still_recording = polled
                            .controls
                            .iter()
                            .any(|c| adapter.matches_stop_label(&c.label));
                        let still_finishing = polled
                            .controls
                            .iter()
                            .any(|c| adapter.matches_finishing_label(&c.label));
                        if !still_recording && !still_finishing {
                            leases.release_claim(&mut *provider, &window.identity.bundle_id);
                            return Ok(());
                        }
                        if still_finishing {
                            deadline = finishing_deadline;
                        }
                        let now = Instant::now();
                        if now >= deadline {
                            leases.retain_claim(&mut *provider, &window.identity)?;
                            return Err("unconfirmed:dictation_submit_readback".into());
                        }
                        let remaining = deadline.saturating_duration_since(now);
                        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                        backoff_ms = next_readback_backoff_ms(backoff_ms);
                    }
                }
            }
        }
        let (stopped, post_stop_window) = self.stop_in_window_with_snapshot(
            &mut *provider,
            &window,
            adapter,
            fast_focused_input.is_some(),
        )?;
        let control = match fast_focused_input {
            Some(id)
                if !stopped
                    && post_stop_window.controls.iter().any(|c| {
                        c.id == id && c.role == "AXTextArea" && c.enabled && c.editable && c.focused
                    }) =>
            {
                id
            }
            Some(id)
                if !stopped
                    && post_stop_window.controls.iter().any(|c| {
                        c.id == id && c.role == "AXTextArea" && c.enabled && c.editable
                    }) =>
            {
                confirm_focused_input(&mut *provider, &window.identity, id, self.readback_timeout)?
            }
            _ => focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?,
        };
        if let Some(prompt) = prompt {
            provider.insert_text(&window.identity, control, prompt)?;
            self.stop_in_window(&mut *provider, &window, adapter)?;
        }
        provider.submit(&window.identity, control)
    }
    pub fn shortcut(&self, adapter: &str, key: u16, modifiers: &[String]) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((identity, control)) =
            provider.try_capture_focused_input(adapter.bundle_id(), InteractiveBringToFront)?
        {
            if identity.bundle_id == adapter.bundle_id()
                && control.role == "AXTextArea"
                && control.enabled
                && control.editable
                && control.focused
            {
                return provider.shortcut(&identity, control.id, key, modifiers);
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;
        let control = focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
        provider.shortcut(&window.identity, control, key, modifiers)
    }

    pub fn insert_prompt(&self, adapter: &str, prompt: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((identity, control)) =
            provider.try_capture_focused_input(adapter.bundle_id(), InteractiveBringToFront)?
        {
            if identity.bundle_id == adapter.bundle_id()
                && control.role == "AXTextArea"
                && control.enabled
                && control.editable
                && control.focused
            {
                return provider.insert_text(&identity, control.id, prompt);
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;
        let control = focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
        provider.insert_text(&window.identity, control, prompt)
    }

    fn active_picker_state(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
        identity: &ManagedWindowIdentity,
    ) -> Option<bool> {
        let Ok(mut guard) = self.active_picker_target.lock() else {
            return None;
        };
        let active = guard.as_ref()?;
        if active.updated_at.elapsed() >= MODEL_PICKER_FALLBACK_TTL {
            *guard = None;
            return None;
        }
        (active.kind == kind
            && active.adapter == adapter
            && active.container == identity.container())
        .then_some(active.ax_open_confirmed)
    }

    fn effective_popup_state(
        &self,
        window: &ManagedWindow,
        adapter: ManagedAdapter,
    ) -> Result<ObservedModelPickerPopupState, String> {
        match observe_model_picker_popup_state(window, adapter)? {
            ObservedModelPickerPopupState::Open => Ok(ObservedModelPickerPopupState::Open),
            ObservedModelPickerPopupState::Closed => {
                let has_focused_editable = window.controls.iter().any(|c| c.editable && c.focused);
                if adapter == ManagedAdapter::Codex
                    && self.active_picker_state(ActivePickerKind::Model, adapter, &window.identity)
                        == Some(false)
                    && !has_focused_editable
                {
                    Ok(ObservedModelPickerPopupState::Unknown)
                } else {
                    Ok(ObservedModelPickerPopupState::Closed)
                }
            }
            ObservedModelPickerPopupState::Unknown => Ok(ObservedModelPickerPopupState::Unknown),
        }
    }

    fn active_picker_trigger(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
    ) -> Option<(ManagedWindowIdentity, u64)> {
        let Ok(mut guard) = self.active_picker_target.lock() else {
            return None;
        };
        let active = guard.as_ref()?;
        if active.updated_at.elapsed() >= MODEL_PICKER_FALLBACK_TTL {
            *guard = None;
            return None;
        }
        if active.kind == kind && active.adapter == adapter && active.ax_open_confirmed {
            active.trigger_id.map(|id| (active.target.clone(), id))
        } else {
            None
        }
    }

    fn refresh_active_picker_target(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
        identity: &ManagedWindowIdentity,
    ) {
        if let Ok(mut guard) = self.active_picker_target.lock() {
            if let Some(active) = guard.as_mut() {
                if active.updated_at.elapsed() >= MODEL_PICKER_FALLBACK_TTL {
                    *guard = None;
                } else if active.kind == kind
                    && active.adapter == adapter
                    && active.container == identity.container()
                {
                    active.updated_at = Instant::now();
                }
            }
        }
    }

    fn record_active_picker_target(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
        identity: &ManagedWindowIdentity,
        ax_open_confirmed: bool,
        trigger_id: Option<u64>,
    ) {
        if let Ok(mut guard) = self.active_picker_target.lock() {
            *guard = Some(ActivePickerTarget {
                kind,
                adapter,
                target: identity.clone(),
                container: identity.container(),
                updated_at: Instant::now(),
                ax_open_confirmed,
                trigger_id,
            });
        }
    }

    fn clear_active_picker_target(&self) {
        if let Ok(mut guard) = self.active_picker_target.lock() {
            *guard = None;
        }
    }

    fn press_subagent_trigger_in_window(
        provider: &mut P,
        window: &ManagedWindow,
        trigger: &ManagedControl,
    ) -> Result<(ManagedWindowIdentity, bool, Option<u64>), String> {
        let trigger_id = trigger.id;
        let initial_expanded = trigger.expanded;
        let is_popup = trigger.role == "AXPopUpButton";
        provider.activate_window(&window.identity)?;
        let confirmed = if initial_expanded == Some(true) {
            true
        } else {
            provider.press(&window.identity, trigger_id)?;
            if is_popup && initial_expanded == Some(false) {
                confirm_popup_expansion_with_reason(
                    provider,
                    &window.identity,
                    trigger_id,
                    Duration::from_millis(250),
                    "subagent_picker_open_readback",
                )?
            } else {
                false
            }
        };
        Ok((
            window.identity.clone(),
            confirmed,
            is_popup.then_some(trigger_id),
        ))
    }

    fn open_subagent_picker_in_window(
        &self,
        provider: &mut P,
        adapter: ManagedAdapter,
        window: ManagedWindow,
    ) -> Result<(ManagedWindowIdentity, bool, Option<u64>, SubagentOpenResult), String> {
        match adapter {
            ManagedAdapter::Antigravity => {
                if let Some(trigger) =
                    select_latest_subagent_trigger(&window, ag::is_subagent_popup_trigger, None)
                {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                let full_window = if window.identity.scope_id == 0 {
                    window
                } else {
                    capture(
                        provider,
                        adapter,
                        CaptureScope::FullWindow,
                        InteractiveBringToFront,
                    )?
                };
                if let Some(trigger) = select_latest_subagent_trigger(
                    &full_window,
                    ag::is_subagent_popup_trigger,
                    None,
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &full_window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                if let Some(overview_btn) = full_window.controls.iter().rfind(|c| {
                    c.enabled
                        && c.pressable
                        && c.role == "AXButton"
                        && ag::is_overview_subagents_button(&c.label)
                }) {
                    provider.activate_window(&full_window.identity)?;
                    provider.press(&full_window.identity, overview_btn.id)?;
                    return Ok((
                        full_window.identity,
                        false,
                        None,
                        SubagentOpenResult::OpenedDirectly,
                    ));
                }
                if let Some(open_btn) = full_window.controls.iter().rfind(|c| {
                    c.enabled
                        && c.pressable
                        && c.role == "AXButton"
                        && ag::is_open_subagent_button(&c.label)
                }) {
                    provider.activate_window(&full_window.identity)?;
                    provider.press(&full_window.identity, open_btn.id)?;
                    return Ok((
                        full_window.identity,
                        false,
                        None,
                        SubagentOpenResult::OpenedDirectly,
                    ));
                }
                Err(blocked("subagent_picker_unavailable"))
            }
            ManagedAdapter::Dsh => {
                if let Some(trigger) = select_latest_subagent_trigger(
                    &window,
                    is_dsh_subagent_picker_trigger,
                    Some(is_dsh_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                if window.identity.scope_id == 0 {
                    return Err(blocked("subagent_picker_unavailable"));
                }
                let full_window = capture(
                    provider,
                    adapter,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?;
                if let Some(trigger) = select_latest_subagent_trigger(
                    &full_window,
                    is_dsh_subagent_picker_trigger,
                    Some(is_dsh_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &full_window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                Err(blocked("subagent_picker_unavailable"))
            }
            ManagedAdapter::Codex => {
                if let Some(trigger) = select_latest_subagent_trigger(
                    &window,
                    is_codex_subagent_picker_trigger,
                    Some(is_codex_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                if window.identity.scope_id == 0 {
                    return Err(blocked("subagent_picker_unavailable"));
                }
                let full_window = capture(
                    provider,
                    adapter,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?;
                if let Some(trigger) = select_latest_subagent_trigger(
                    &full_window,
                    is_codex_subagent_picker_trigger,
                    Some(is_codex_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &full_window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                Err(blocked("subagent_picker_unavailable"))
            }
            ManagedAdapter::GrokBot => Err(blocked("subagent_picker_unavailable")),
        }
    }

    fn open_model_picker_in_window(
        &self,
        provider: &mut P,
        adapter: ManagedAdapter,
        window: ManagedWindow,
    ) -> Result<(ManagedWindowIdentity, bool, Option<u64>), String> {
        match adapter {
            ManagedAdapter::Antigravity => {
                if let Some(trigger) =
                    select_unique_model_trigger(&window, ag::is_model_picker_trigger)?
                {
                    let trigger_id = trigger.id;
                    let is_popup = trigger.role == "AXPopUpButton";
                    let initial_expanded = trigger.expanded;
                    provider.activate_window(&window.identity)?;
                    let confirmed = if initial_expanded == Some(true) {
                        true
                    } else {
                        provider.press(&window.identity, trigger_id)?;
                        if initial_expanded == Some(false) {
                            confirm_popup_expansion(
                                provider,
                                &window.identity,
                                trigger_id,
                                Duration::from_millis(250),
                            )?
                        } else {
                            false
                        }
                    };
                    return Ok((window.identity, confirmed, is_popup.then_some(trigger_id)));
                }
                let fallback_window = if window.identity.scope_id == 0
                    && window
                        .controls
                        .iter()
                        .filter(|c| c.role == "AXTextArea" && c.enabled && c.editable)
                        .count()
                        == 1
                {
                    window
                } else {
                    capture(
                        provider,
                        adapter,
                        CaptureScope::FocusedPane,
                        InteractiveBringToFront,
                    )?
                };
                let control =
                    focus_in_window(provider, &fallback_window.identity, self.readback_timeout)?;
                let cmd = vec!["command".to_string()];
                provider.shortcut(&fallback_window.identity, control, 0x2C, &cmd)?;
                Ok((fallback_window.identity, false, None))
            }
            ManagedAdapter::Codex => {
                provider.activate_window(&window.identity)?;
                let expanded_popup_id = unique_codex_model_trigger(&window)
                    .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                    .map(|c| c.id);
                if is_codex_model_popover_visible(&window) {
                    return Ok((window.identity, true, expanded_popup_id));
                }
                let observable_popup_id = unique_codex_model_trigger(&window)
                    .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(false))
                    .map(|c| c.id);
                let ctrl_shift = vec!["control".to_string(), "shift".to_string()];
                if provider
                    .send_window_key(&window.identity, 0x2E, &ctrl_shift)
                    .is_ok()
                {
                    let (confirmed, tracked_trigger) = if let Some(trigger_id) = observable_popup_id
                    {
                        if poll_optional_popup_expansion(
                            provider,
                            &window.identity,
                            trigger_id,
                            Duration::from_millis(60),
                        ) {
                            (true, Some(trigger_id))
                        } else {
                            (
                                read(provider, &window.identity)
                                    .is_ok_and(|updated| is_codex_model_popover_visible(&updated)),
                                None,
                            )
                        }
                    } else {
                        (false, None)
                    };
                    return Ok((window.identity, confirmed, tracked_trigger));
                }
                let trigger = unique_codex_model_trigger(&window)
                    .ok_or_else(|| blocked("model_picker_control_unavailable"))?;
                let trigger_id = trigger.id;
                let was_collapsed_popup =
                    trigger.role == "AXPopUpButton" && trigger.expanded == Some(false);
                provider.press(&window.identity, trigger_id)?;
                let popup_expanded = if was_collapsed_popup {
                    poll_optional_popup_expansion(
                        provider,
                        &window.identity,
                        trigger_id,
                        Duration::from_millis(60),
                    )
                } else {
                    false
                };
                let mut confirmed = popup_expanded;
                if let Ok(updated) = read(provider, &window.identity) {
                    if is_codex_model_popover_visible(&updated) {
                        confirmed = true;
                    }
                    let select_model_items: Vec<&ManagedControl> = updated
                        .controls
                        .iter()
                        .filter(|c| {
                            c.enabled
                                && c.pressable
                                && c.role == "AXMenuItem"
                                && c.label.trim().eq_ignore_ascii_case("select model")
                        })
                        .collect();
                    if let [item] = select_model_items.as_slice() {
                        let _ = provider.press(&window.identity, item.id);
                    }
                }
                Ok((
                    window.identity,
                    confirmed,
                    popup_expanded.then_some(trigger_id),
                ))
            }
            ManagedAdapter::Dsh => {
                provider.activate_window(&window.identity)?;
                if let Some(trigger) =
                    select_unique_model_trigger(&window, is_dsh_model_picker_trigger)?
                {
                    let trigger_id = trigger.id;
                    let is_popup = trigger.role == "AXPopUpButton";
                    let initial_expanded = trigger.expanded;
                    let confirmed = if initial_expanded == Some(true) {
                        true
                    } else {
                        provider.press(&window.identity, trigger_id)?;
                        if initial_expanded == Some(false) {
                            confirm_popup_expansion(
                                provider,
                                &window.identity,
                                trigger_id,
                                Duration::from_millis(250),
                            )?
                        } else {
                            false
                        }
                    };
                    return Ok((window.identity, confirmed, is_popup.then_some(trigger_id)));
                }
                let cmd = vec!["command".to_string()];
                if let Ok(control) =
                    focus_in_window(provider, &window.identity, self.readback_timeout)
                {
                    provider.shortcut(&window.identity, control, 0x2C, &cmd)?;
                } else {
                    provider.send_window_key(&window.identity, 0x2C, &cmd)?;
                }
                Ok((window.identity, false, None))
            }
            ManagedAdapter::GrokBot => Err(blocked("model_picker_control_unavailable")),
        }
    }

    pub fn open_model_picker(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = match adapter {
            ManagedAdapter::Antigravity => provider
                .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
                .and_then(|(w, _)| {
                    (validate_target(&w.identity, adapter.bundle_id()).is_ok()
                        && matches!(
                            select_unique_model_trigger(&w, ag::is_model_picker_trigger),
                            Ok(Some(_))
                        ))
                    .then_some(w)
                }),
            ManagedAdapter::Dsh => provider
                .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
                .and_then(|(w, _)| {
                    (validate_target(&w.identity, adapter.bundle_id()).is_ok()
                        && matches!(
                            select_unique_model_trigger(&w, is_dsh_model_picker_trigger),
                            Ok(Some(_))
                        ))
                    .then_some(w)
                }),
            ManagedAdapter::Codex | ManagedAdapter::GrokBot => None,
        };
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::WindowKey,
                InteractiveBringToFront,
            )?,
        };
        let (target_identity, ax_open_confirmed, trigger_id) =
            self.open_model_picker_in_window(&mut *provider, adapter, window)?;
        self.record_active_picker_target(
            ActivePickerKind::Model,
            adapter,
            &target_identity,
            ax_open_confirmed,
            trigger_id,
        );
        Ok(())
    }

    pub fn step_model_picker(&self, adapter: &str, key_code: u16) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Model, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    provider.send_window_key(&target, key_code, &[])?;
                    self.record_active_picker_target(
                        ActivePickerKind::Model,
                        adapter,
                        &target,
                        true,
                        Some(trigger_id),
                    );
                    return Ok(());
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let prior_ax_confirmed =
            self.active_picker_state(ActivePickerKind::Model, adapter, &window.identity);
        let observed = self.effective_popup_state(&window, adapter)?;
        let is_open = match observed {
            ObservedModelPickerPopupState::Open => true,
            ObservedModelPickerPopupState::Closed => false,
            ObservedModelPickerPopupState::Unknown => prior_ax_confirmed.is_some(),
        };
        let (target_identity, ax_open_confirmed, trigger_id) = if is_open {
            let observed_trigger_id = if observed == ObservedModelPickerPopupState::Open {
                match adapter {
                    ManagedAdapter::Antigravity => {
                        select_unique_model_trigger(&window, ag::is_model_picker_trigger)
                            .ok()
                            .flatten()
                            .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                            .map(|c| c.id)
                    }
                    ManagedAdapter::Dsh => {
                        select_unique_model_trigger(&window, is_dsh_model_picker_trigger)
                            .ok()
                            .flatten()
                            .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                            .map(|c| c.id)
                    }
                    ManagedAdapter::Codex => unique_codex_model_trigger(&window)
                        .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                        .map(|c| c.id),
                    ManagedAdapter::GrokBot => None,
                }
            } else {
                None
            };
            (
                window.identity,
                observed == ObservedModelPickerPopupState::Open
                    || prior_ax_confirmed.unwrap_or(false),
                observed_trigger_id,
            )
        } else {
            self.open_model_picker_in_window(&mut *provider, adapter, window)?
        };
        provider.send_window_key(&target_identity, key_code, &[])?;
        self.record_active_picker_target(
            ActivePickerKind::Model,
            adapter,
            &target_identity,
            ax_open_confirmed,
            trigger_id,
        );
        Ok(())
    }

    pub fn confirm_model_picker(&self, adapter: &str) -> Result<ModelPickerConfirmResult, String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Model, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    self.clear_active_picker_target();
                    provider.send_window_key(&target, 0x24, &[])?;
                    return Ok(ModelPickerConfirmResult::Confirmed);
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        match self.effective_popup_state(&window, adapter)? {
            ObservedModelPickerPopupState::Closed => {
                self.clear_active_picker_target();
                Ok(ModelPickerConfirmResult::PopupAlreadyClosed)
            }
            ObservedModelPickerPopupState::Open | ObservedModelPickerPopupState::Unknown => {
                self.clear_active_picker_target();
                provider.send_window_key(&window.identity, 0x24, &[])?;
                Ok(ModelPickerConfirmResult::Confirmed)
            }
        }
    }

    pub fn open_subagent_picker(&self, adapter: &str) -> Result<SubagentOpenResult, String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let (target_identity, ax_open_confirmed, trigger_id, mode) =
            self.open_subagent_picker_in_window(&mut *provider, adapter, window)?;
        match mode {
            SubagentOpenResult::PopupOpened => {
                self.record_active_picker_target(
                    ActivePickerKind::Subagent,
                    adapter,
                    &target_identity,
                    ax_open_confirmed,
                    trigger_id,
                );
            }
            SubagentOpenResult::OpenedDirectly => {
                self.clear_active_picker_target();
            }
        }
        Ok(mode)
    }

    pub fn step_subagent_picker(&self, adapter: &str, key_code: u16) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Subagent, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    provider.send_window_key(&target, key_code, &[])?;
                    self.record_active_picker_target(
                        ActivePickerKind::Subagent,
                        adapter,
                        &target,
                        true,
                        Some(trigger_id),
                    );
                    return Ok(());
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let mut resolved_window = window.clone();
        let mut prior_ax_confirmed =
            self.active_picker_state(ActivePickerKind::Subagent, adapter, &window.identity);
        let mut observed = observe_subagent_picker_popup_state(&window, adapter);
        if observed == ObservedModelPickerPopupState::Unknown && window.identity.scope_id != 0 {
            if let Ok(full_window) = capture(
                &mut *provider,
                adapter,
                CaptureScope::FullWindow,
                InteractiveBringToFront,
            ) {
                let full_observed = observe_subagent_picker_popup_state(&full_window, adapter);
                let full_prior = self.active_picker_state(
                    ActivePickerKind::Subagent,
                    adapter,
                    &full_window.identity,
                );
                if full_observed != ObservedModelPickerPopupState::Unknown || full_prior.is_some() {
                    resolved_window = full_window;
                    observed = full_observed;
                    prior_ax_confirmed = full_prior;
                }
            }
        }
        let is_open = match observed {
            ObservedModelPickerPopupState::Open => true,
            ObservedModelPickerPopupState::Closed => false,
            ObservedModelPickerPopupState::Unknown => prior_ax_confirmed.is_some(),
        };
        let (target_identity, ax_open_confirmed, trigger_id) = if is_open {
            let observed_trigger_id = if observed == ObservedModelPickerPopupState::Open {
                let matcher: fn(&str) -> bool = match adapter {
                    ManagedAdapter::Antigravity => ag::is_subagent_popup_trigger,
                    ManagedAdapter::Dsh => is_dsh_subagent_picker_trigger,
                    ManagedAdapter::Codex => is_codex_subagent_picker_trigger,
                    ManagedAdapter::GrokBot => |_| false,
                };
                select_latest_subagent_trigger(&resolved_window, matcher, None)
                    .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                    .map(|c| c.id)
            } else {
                None
            };
            (
                resolved_window.identity,
                observed == ObservedModelPickerPopupState::Open
                    || prior_ax_confirmed.unwrap_or(false),
                observed_trigger_id,
            )
        } else {
            let (id, confirmed, trigger_id, mode) =
                self.open_subagent_picker_in_window(&mut *provider, adapter, window)?;
            if mode == SubagentOpenResult::OpenedDirectly {
                self.clear_active_picker_target();
                return Ok(());
            }
            (id, confirmed, trigger_id)
        };
        provider.send_window_key(&target_identity, key_code, &[])?;
        self.record_active_picker_target(
            ActivePickerKind::Subagent,
            adapter,
            &target_identity,
            ax_open_confirmed,
            trigger_id,
        );
        Ok(())
    }

    pub fn confirm_subagent_picker(
        &self,
        adapter: &str,
    ) -> Result<ModelPickerConfirmResult, String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Subagent, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    self.clear_active_picker_target();
                    provider.send_window_key(&target, 0x24, &[])?;
                    return Ok(ModelPickerConfirmResult::Confirmed);
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let mut target_identity = window.identity.clone();
        let mut prior_ax_confirmed =
            self.active_picker_state(ActivePickerKind::Subagent, adapter, &window.identity);
        let mut observed = observe_subagent_picker_popup_state(&window, adapter);
        if observed == ObservedModelPickerPopupState::Unknown && window.identity.scope_id != 0 {
            if let Ok(full_window) = capture(
                &mut *provider,
                adapter,
                CaptureScope::FullWindow,
                InteractiveBringToFront,
            ) {
                let full_observed = observe_subagent_picker_popup_state(&full_window, adapter);
                let full_prior = self.active_picker_state(
                    ActivePickerKind::Subagent,
                    adapter,
                    &full_window.identity,
                );
                if full_observed != ObservedModelPickerPopupState::Unknown || full_prior.is_some() {
                    target_identity = full_window.identity;
                    observed = full_observed;
                    prior_ax_confirmed = full_prior;
                }
            }
        }
        match observed {
            ObservedModelPickerPopupState::Closed => {
                self.clear_active_picker_target();
                Ok(ModelPickerConfirmResult::PopupAlreadyClosed)
            }
            ObservedModelPickerPopupState::Unknown if prior_ax_confirmed.is_none() => {
                self.clear_active_picker_target();
                Ok(ModelPickerConfirmResult::PopupAlreadyClosed)
            }
            ObservedModelPickerPopupState::Open | ObservedModelPickerPopupState::Unknown => {
                self.clear_active_picker_target();
                provider.send_window_key(&target_identity, 0x24, &[])?;
                Ok(ModelPickerConfirmResult::Confirmed)
            }
        }
    }

    pub fn send_model_picker_key(&self, adapter: &str, key_code: u16) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if matches!(key_code, 0x7B | 0x7C) {
            if let Some((target, trigger_id)) =
                self.active_picker_trigger(ActivePickerKind::Model, adapter)
            {
                if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                    adapter.bundle_id(),
                    &target,
                    trigger_id,
                    InteractiveBringToFront,
                ) {
                    if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                        provider.send_window_key(&target, key_code, &[])?;
                        self.refresh_active_picker_target(
                            ActivePickerKind::Model,
                            adapter,
                            &target,
                        );
                        return Ok(());
                    }
                }
            }
        }
        let identity =
            provider.capture_window_identity(adapter.bundle_id(), InteractiveBringToFront)?;
        validate_target(&identity, adapter.bundle_id())?;
        if key_code == 0x35 {
            self.clear_active_picker_target();
        } else if matches!(key_code, 0x7B | 0x7C) {
            self.refresh_active_picker_target(ActivePickerKind::Model, adapter, &identity);
        }
        provider.send_window_key(&identity, key_code, &[])
    }

    pub fn codex_reasoning(&self, action: CodexReasoningAction) -> Result<(), String> {
        let (prior_owned_by_us, cached_popover) = self.begin_codex_reasoning_turn_with_popover();
        let adapter = ManagedAdapter::Codex;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if matches!(
            action,
            CodexReasoningAction::DecreaseEffort | CodexReasoningAction::IncreaseEffort
        ) {
            if let Some((target, item_id)) = cached_popover {
                if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                    adapter.bundle_id(),
                    &target,
                    item_id,
                    InteractiveBringToFront,
                ) {
                    if control.role == "AXMenuItem" && is_codex_popover_menu_item(&control.label) {
                        let key_code = match action {
                            CodexReasoningAction::DecreaseEffort => 0x7B,
                            CodexReasoningAction::IncreaseEffort => 0x7C,
                            _ => unreachable!(),
                        };
                        if let Err(e) = provider.send_window_key(&target, key_code, &[]) {
                            if prior_owned_by_us {
                                let _ = provider.send_window_key(&target, 0x35, &[]);
                                self.set_codex_popover_owned(false);
                            }
                            return Err(e);
                        }
                        if prior_owned_by_us {
                            self.schedule_auto_dismiss(&target);
                        }
                        return Ok(());
                    }
                }
            }
        }
        let mut window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;

        let popover_item_id = |w: &ManagedWindow| {
            w.controls
                .iter()
                .find(|c| c.role == "AXMenuItem" && is_codex_popover_menu_item(&c.label))
                .map(|c| c.id)
        };
        let is_popover_visible = |w: &ManagedWindow| popover_item_id(w).is_some();

        let popover_owned = if !is_popover_visible(&window) {
            let mut explicit = Vec::new();
            let mut fallback = Vec::new();
            for c in &window.controls {
                if c.role == "AXPopUpButton" && c.enabled && c.pressable {
                    if is_codex_explicit_effort_trigger(&c.label) {
                        explicit.push(c);
                    } else if is_codex_fallback_reasoning_trigger(&c.label) {
                        fallback.push(c);
                    }
                }
            }
            let candidates = if !explicit.is_empty() {
                explicit
            } else {
                fallback
            };
            let trigger = match candidates.as_slice() {
                [t] => *t,
                _ => return Err(blocked("reasoning_control_unavailable")),
            };
            provider.press(&window.identity, trigger.id)?;

            let deadline = Instant::now() + Duration::from_millis(400);
            let mut popover_appeared = false;
            let mut backoff_ms = 2u64;
            while Instant::now() < deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
                window = read(&mut *provider, &window.identity)?;
                if is_popover_visible(&window) {
                    popover_appeared = true;
                    break;
                }
            }
            if !popover_appeared {
                self.set_codex_popover_owned(false);
                return Err(blocked("reasoning_popover_unavailable"));
            }
            self.set_codex_popover_owned(true);
            true
        } else {
            prior_owned_by_us
        };
        self.record_codex_popover_item(&window.identity, popover_item_id(&window));

        match action {
            CodexReasoningAction::DecreaseEffort | CodexReasoningAction::IncreaseEffort => {
                let key_code = match action {
                    CodexReasoningAction::DecreaseEffort => 0x7B,
                    CodexReasoningAction::IncreaseEffort => 0x7C,
                    _ => unreachable!(),
                };
                if let Err(e) = provider.send_window_key(&window.identity, key_code, &[]) {
                    if popover_owned {
                        let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                        self.set_codex_popover_owned(false);
                    }
                    return Err(e);
                }
                if popover_owned {
                    self.schedule_auto_dismiss(&window.identity);
                }
                Ok(())
            }
            CodexReasoningAction::ToggleFastMode => {
                let fast_items: Vec<&ManagedControl> = window
                    .controls
                    .iter()
                    .filter(|c| {
                        c.role == "AXMenuItem"
                            && (c.label.trim().eq_ignore_ascii_case("enable fast mode")
                                || c.label.trim().eq_ignore_ascii_case("enable standard mode"))
                    })
                    .collect();
                let fast_item = match fast_items.as_slice() {
                    [item] => *item,
                    _ => {
                        if popover_owned {
                            let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                            self.set_codex_popover_owned(false);
                        }
                        return Err(blocked("fast_mode_unavailable"));
                    }
                };
                let initial_label = fast_item.label.trim().to_lowercase();
                let target_label = if initial_label == "enable fast mode" {
                    "enable standard mode"
                } else {
                    "enable fast mode"
                };

                if let Err(e) = provider.press(&window.identity, fast_item.id) {
                    if popover_owned {
                        let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                        self.set_codex_popover_owned(false);
                    }
                    return Err(e);
                }

                let deadline = Instant::now() + Duration::from_millis(350);
                let mut flipped = false;
                let mut backoff_ms = 2u64;
                while Instant::now() < deadline {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                    let Ok(cur_window) = read(&mut *provider, &window.identity) else {
                        break;
                    };
                    if !is_popover_visible(&cur_window) {
                        self.set_codex_popover_owned(false);
                        break;
                    }
                    if cur_window.controls.iter().any(|c| {
                        c.role == "AXMenuItem" && c.label.trim().eq_ignore_ascii_case(target_label)
                    }) {
                        self.record_codex_popover_item(
                            &cur_window.identity,
                            popover_item_id(&cur_window),
                        );
                        flipped = true;
                        break;
                    }
                }
                if !flipped {
                    if popover_owned {
                        let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                        self.set_codex_popover_owned(false);
                    }
                    return Err("unconfirmed:fast_mode_toggle_readback".into());
                }
                if popover_owned {
                    self.schedule_auto_dismiss(&window.identity);
                }
                Ok(())
            }
        }
    }
}

impl<P: provider::ManagedAxProvider + Default + 'static> Default for ManagedAxControls<P> {
    fn default() -> Self {
        Self::new(P::default())
    }
}

pub fn managed_adapter(adapter: &str) -> Result<ManagedAdapter, String> {
    ManagedAdapter::parse(adapter).ok_or_else(|| blocked("unsupported_adapter"))
}

pub fn blocked(reason: &str) -> String {
    format!("blocked:{reason}")
}

pub(crate) fn project_conversation_control(window: &ManagedWindow) -> Option<u64> {
    let title = window
        .controls
        .iter()
        .find(|c| c.role == "AXWebArea" && !c.label.trim().is_empty())
        .map_or(window.identity.title.as_str(), |c| c.label.as_str());
    let stem = title.trim().strip_suffix(" - Antigravity").map(str::trim);
    let mut project: Option<(&str, usize)> = None;
    let mut first = None;
    let mut best = None;
    for (index, control) in window.controls.iter().enumerate() {
        let label = control.label.trim();
        if matches!(control.role.as_str(), "AXLink" | "AXButton")
            && ag::is_new_conversation_in_project(label)
        {
            // Resolve the project before testing availability. A disabled active
            // project must never redirect the press to another project.
            first.get_or_insert(control);
            if let (Some(stem), Some((name, pos))) = (stem, project) {
                if index - pos <= 6
                    && (stem == name || stem.ends_with(&format!(" - {name}")))
                    && best.is_none_or(|(len, _)| name.len() >= len)
                {
                    best = Some((name.len(), control));
                }
            }
        } else if control.role == "AXButton"
            && !label.is_empty()
            && !ag::is_sidebar_section_header(label)
            && !ag::is_project_options(label)
        {
            project = Some((label, index));
        }
    }
    best.map(|(_, control)| control)
        .or(first)
        .filter(|c| c.enabled && c.pressable)
        .map(|c| c.id)
}

fn validate_target(target: &ManagedWindowIdentity, bundle: &str) -> Result<(), String> {
    if target.pid <= 0 || target.window_id == 0 || target.bundle_id != bundle {
        return Err(blocked("target_identity_mismatch"));
    }
    Ok(())
}

fn capture<P: provider::ManagedAxProvider>(
    provider: &mut P,
    adapter: ManagedAdapter,
    scope: CaptureScope,
    activation: WindowActivationPolicy,
) -> Result<ManagedWindow, String> {
    let bundle = adapter.bundle_id();
    let window = provider.capture(bundle, scope, activation)?;
    validate_target(&window.identity, bundle)?;
    Ok(window)
}

fn read<P: provider::ManagedAxProvider + ?Sized>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
) -> Result<ManagedWindow, String> {
    let window = provider.read(target)?;
    if window.identity != *target {
        return Err(blocked("target_identity_changed"));
    }
    Ok(window)
}

fn read_composer<P: provider::ManagedAxProvider + ?Sized>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
) -> Result<ManagedWindow, String> {
    let window = provider.read_composer(target)?;
    if window.identity != *target {
        return Err(blocked("target_identity_changed"));
    }
    Ok(window)
}

fn next_readback_backoff_ms(current: u64) -> u64 {
    match current {
        2 => 5,
        5 => 10,
        _ => 25,
    }
}

pub(crate) fn select_input_scope(
    input_paths: &[Vec<u64>],
    focus_path: &[u64],
) -> Result<Option<u64>, String> {
    if input_paths.len() <= 1 {
        return Ok(None);
    }
    let common =
        |left: &[u64], right: &[u64]| left.iter().zip(right).take_while(|(a, b)| a == b).count();
    let scores: Vec<_> = input_paths
        .iter()
        .map(|path| common(path, focus_path))
        .collect();
    let maximum = scores.iter().copied().max().unwrap_or(0);
    let selected: Vec<_> = scores
        .iter()
        .enumerate()
        .filter(|(_, score)| **score == maximum)
        .collect();
    let [(selected, _)] = selected.as_slice() else {
        return Err(blocked("ambiguous_or_missing_focused_pane"));
    };
    let path = &input_paths[*selected];
    let boundary = input_paths
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != *selected)
        .map(|(_, other)| common(path, other))
        .max()
        .unwrap_or(0);
    if maximum <= boundary || boundary >= path.len().saturating_sub(1) {
        return Err(blocked("ambiguous_or_missing_focused_pane"));
    }
    Ok(Some(path[boundary]))
}

fn live_voice_control(window: &ManagedWindow) -> Result<(bool, u64), String> {
    let controls: Vec<_> = window
        .controls
        .iter()
        .filter_map(|control| {
            let active = if ag::is_live_voice_start(&control.label) {
                false
            } else if ag::is_live_voice_end(&control.label) {
                true
            } else {
                return None;
            };
            Some((active, control))
        })
        .collect();
    let [(active, control)] = controls.as_slice() else {
        return Err(blocked("ambiguous_or_missing_live_voice_control"));
    };
    if !control.enabled || !control.pressable {
        return Err(blocked("live_voice_control_unavailable"));
    }
    Ok((*active, control.id))
}

fn grokbot_live_voice_control(window: &ManagedWindow) -> Result<(bool, u64), String> {
    let end_controls: Vec<_> = window
        .controls
        .iter()
        .filter(|control| is_grokbot_voice_chat_end(&control.label))
        .collect();
    if !end_controls.is_empty() {
        let [control] = end_controls.as_slice() else {
            return Err(blocked("ambiguous_or_missing_live_voice_control"));
        };
        if !control.enabled || !control.pressable {
            return Err(blocked("live_voice_control_unavailable"));
        }
        return Ok((true, control.id));
    }
    let start_controls: Vec<_> = window
        .controls
        .iter()
        .filter(|control| is_grokbot_voice_chat_start(&control.label))
        .collect();
    let [control] = start_controls.as_slice() else {
        return Err(blocked("ambiguous_or_missing_live_voice_control"));
    };
    if !control.enabled || !control.pressable {
        return Err(blocked("live_voice_control_unavailable"));
    }
    Ok((false, control.id))
}

fn unique_grokbot_send_button(window: &ManagedWindow) -> Option<u64> {
    let buttons: Vec<_> = window
        .controls
        .iter()
        .filter(|control| {
            control.enabled && control.pressable && ag::is_send_message(&control.label)
        })
        .collect();
    match buttons.as_slice() {
        [button] => Some(button.id),
        _ => None,
    }
}

fn unique_submit_button(window: &ManagedWindow) -> Option<u64> {
    let buttons: Vec<_> = window
        .controls
        .iter()
        .filter(|control| {
            control.enabled && control.pressable && ag::is_submit_message(&control.label)
        })
        .collect();
    match buttons.as_slice() {
        [button] => Some(button.id),
        _ => None,
    }
}

fn dictation_control(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> Result<(ObservedDictationState, u64), String> {
    if window
        .controls
        .iter()
        .any(|control| adapter.matches_finishing_label(&control.label))
    {
        return Err(blocked("dictation_finishing"));
    }
    let controls: Vec<_> = window
        .controls
        .iter()
        .filter_map(|control| {
            let state = if adapter.matches_start_label(&control.label) {
                ObservedDictationState::Idle
            } else if adapter.matches_stop_label(&control.label) {
                ObservedDictationState::Recording
            } else {
                return None;
            };
            Some((state, control))
        })
        .collect();
    let [(state, control)] = controls.as_slice() else {
        return Err(blocked("ambiguous_or_missing_dictation_control"));
    };
    if !control.enabled || !control.pressable {
        return Err(blocked("dictation_control_unavailable"));
    }
    Ok((*state, control.id))
}

pub(crate) fn validate_codex_submit(window: &ManagedWindow) -> Result<(), String> {
    let Some(adapter @ (ManagedAdapter::Codex | ManagedAdapter::GrokBot)) =
        ManagedAdapter::from_bundle_id(&window.identity.bundle_id)
    else {
        return Ok(());
    };
    if !window
        .controls
        .iter()
        .any(|control| adapter.matches_dictation_label(&control.label))
    {
        return Ok(());
    }
    match dictation_control(window, adapter)? {
        (ObservedDictationState::Idle, _) => Ok(()),
        _ => Err(blocked("dictation_still_recording")),
    }
}

fn press_and_confirm<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    adapter: ManagedAdapter,
    control: u64,
    desired: ObservedDictationState,
    timeout: Duration,
) -> Result<(), String> {
    let before = read_composer(provider, target)?;
    let (state, current_control) = dictation_control(&before, adapter)?;
    if current_control != control || state == desired {
        return Err(blocked("dictation_changed_before_press"));
    }
    provider.press(target, control)?;
    confirm_dictation_state(provider, target, adapter, desired, timeout)
}

fn confirm_dictation_state<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    adapter: ManagedAdapter,
    desired: ObservedDictationState,
    timeout: Duration,
) -> Result<(), String> {
    let start = Instant::now();
    let mut deadline = start + timeout;
    let finishing_deadline = if timeout >= Duration::from_millis(100) {
        start + timeout.max(Duration::from_millis(3500))
    } else {
        deadline
    };
    let mut backoff_ms = 2u64;
    loop {
        let current =
            read_composer(provider, target).map_err(|error| format!("unconfirmed:{error}"))?;
        if let Ok((state, _)) = dictation_control(&current, adapter) {
            if state == desired {
                return Ok(());
            }
        } else if desired == ObservedDictationState::Idle
            && current.controls.iter().any(|control| {
                adapter.matches_finishing_label(&control.label)
                    || (adapter.matches_start_label(&control.label)
                        && (!control.enabled || !control.pressable))
            })
        {
            deadline = finishing_deadline;
        }
        let now = Instant::now();
        if now >= deadline {
            return Err("unconfirmed:dictation_readback".into());
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
        backoff_ms = next_readback_backoff_ms(backoff_ms);
    }
}

fn stop_in_window<P: provider::ManagedAxProvider>(
    provider: &mut P,
    window: &ManagedWindow,
    adapter: ManagedAdapter,
    timeout: Duration,
    allow_absent: bool,
) -> Result<bool, String> {
    stop_in_window_with_snapshot(provider, window, adapter, timeout, allow_absent, false)
        .map(|(stopped, _)| stopped)
}

fn stop_in_window_with_snapshot<P: provider::ManagedAxProvider>(
    provider: &mut P,
    window: &ManagedWindow,
    adapter: ManagedAdapter,
    timeout: Duration,
    allow_absent: bool,
    reuse_captured_snapshot: bool,
) -> Result<(bool, ManagedWindow), String> {
    let current = if reuse_captured_snapshot {
        window.clone()
    } else {
        read_composer(provider, &window.identity)?
    };
    let has_dictation = current.controls.iter().any(|control| {
        adapter.matches_start_label(&control.label)
            || adapter.matches_stop_label(&control.label)
            || adapter.matches_finishing_label(&control.label)
    });
    if matches!(adapter, ManagedAdapter::Codex | ManagedAdapter::GrokBot)
        && !has_dictation
        && !allow_absent
    {
        return Err("unconfirmed:dictation_readback".into());
    }
    let has_stop = current
        .controls
        .iter()
        .any(|control| adapter.matches_stop_label(&control.label));
    let has_finishing = current
        .controls
        .iter()
        .any(|control| adapter.matches_finishing_label(&control.label));
    let has_enabled_start = current.controls.iter().any(|control| {
        adapter.matches_start_label(&control.label) && control.enabled && control.pressable
    });
    let has_disabled_start = current.controls.iter().any(|control| {
        adapter.matches_start_label(&control.label) && (!control.enabled || !control.pressable)
    });
    if has_finishing
        || (adapter == ManagedAdapter::Antigravity
            && !allow_absent
            && !has_stop
            && has_disabled_start)
    {
        confirm_dictation_state(
            provider,
            &window.identity,
            adapter,
            ObservedDictationState::Idle,
            timeout,
        )?;
        return Ok((true, current));
    }
    if allow_absent
        && (!has_dictation
            || (adapter == ManagedAdapter::Antigravity
                && !has_stop
                && !has_finishing
                && has_disabled_start
                && !has_enabled_start))
    {
        return Ok((false, current));
    }
    let (state, control) = dictation_control(&current, adapter)?;
    if state == ObservedDictationState::Idle {
        return Ok((false, current));
    }
    press_and_confirm(
        provider,
        &window.identity,
        adapter,
        control,
        ObservedDictationState::Idle,
        timeout,
    )?;
    Ok((true, current))
}

pub(crate) fn is_side_question_input(control: &ManagedControl) -> bool {
    control.label == ag::SIDE_QUESTION_INPUT_SYNTHETIC_LABEL
}

fn is_antigravity_browser_open(window: &ManagedWindow) -> bool {
    window.controls.iter().any(|c| {
        (matches!(c.role.as_str(), "AXComboBox" | "AXTextField") && ag::is_address_bar(&c.label))
            || (c.role == "AXButton" && ag::is_open_in_external_browser(&c.label))
    })
}

fn find_customize_sidebar_trigger(window: &ManagedWindow) -> Option<&ManagedControl> {
    window
        .controls
        .iter()
        .find(|c| c.role == "AXPopUpButton" && ag::is_customize_sidebar(&c.label))
}

fn find_collapsed_sidebar_toggle(window: &ManagedWindow) -> Option<&ManagedControl> {
    window.controls.iter().find(|c| {
        c.role == "AXButton"
            && (ag::is_open_sidebar(&c.label)
                || (ag::is_toggle_sidebar(&c.label) && c.expanded == Some(false)))
    })
}

fn find_group_by_menu_item(window: &ManagedWindow) -> Option<&ManagedControl> {
    window
        .controls
        .iter()
        .find(|c| c.role == "AXMenuItem" && ag::is_group_by_menu_item(&c.label))
}

fn group_by_menu_item_matches_grouping(label: &str, grouping: AntigravitySidebarGrouping) -> bool {
    match grouping {
        AntigravitySidebarGrouping::Status => ag::group_by_menu_item_matches_status(label),
        AntigravitySidebarGrouping::Project => ag::group_by_menu_item_matches_project(label),
    }
}

fn matching_sidebar_grouping_options(
    window: &ManagedWindow,
    grouping: AntigravitySidebarGrouping,
) -> Vec<&ManagedControl> {
    window
        .controls
        .iter()
        .filter(|c| {
            c.role == "AXMenuItem"
                && match grouping {
                    AntigravitySidebarGrouping::Status => ag::is_group_by_status(&c.label),
                    AntigravitySidebarGrouping::Project => ag::is_group_by_project(&c.label),
                }
        })
        .collect()
}

fn has_sidebar_grouping_submenu_items(window: &ManagedWindow) -> bool {
    window.controls.iter().any(|c| {
        c.role == "AXMenuItem"
            && (ag::is_group_by_status(&c.label) || ag::is_group_by_project(&c.label))
    })
}

fn is_sidebar_customize_menu_closed(window: &ManagedWindow) -> bool {
    let trigger_expanded =
        find_customize_sidebar_trigger(window).is_some_and(|c| c.expanded == Some(true));
    !trigger_expanded
        && find_group_by_menu_item(window).is_none()
        && !has_sidebar_grouping_submenu_items(window)
}

fn unconfirmed_error(error: String) -> String {
    if error.starts_with("unconfirmed:") {
        error
    } else {
        format!("unconfirmed:{error}")
    }
}

fn dismiss_sidebar_menus_with_escape<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    settle: Duration,
) {
    let _ = provider.send_window_key(target, 0x35, &[]);
    if !settle.is_zero() {
        std::thread::sleep(settle);
    }
    let _ = provider.send_window_key(target, 0x35, &[]);
}

fn select_input_control(window: &ManagedWindow) -> Result<u64, String> {
    let candidates: Vec<_> = window
        .controls
        .iter()
        .filter(|control| control.enabled && control.editable && control.role == "AXTextArea")
        .collect();
    let focused: Vec<_> = candidates
        .iter()
        .copied()
        .filter(|control| control.focused)
        .collect();
    let control = match (focused.as_slice(), candidates.as_slice()) {
        ([control], _) => *control,
        ([], [control]) => *control,
        ([], _) if candidates.len() > 1 => {
            let primary: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|control| !is_side_question_input(control))
                .collect();
            if let [control] = primary.as_slice() {
                *control
            } else {
                return Err(blocked("ambiguous_or_missing_input"));
            }
        }
        _ => return Err(blocked("ambiguous_or_missing_input")),
    };
    Ok(control.id)
}

fn confirm_focused_input<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    id: u64,
    timeout: Duration,
) -> Result<u64, String> {
    provider.focus(target, id)?;
    let deadline = Instant::now() + timeout;
    let mut backoff_ms = 2u64;
    loop {
        let control = provider
            .read_control(target, id)
            .map_err(|error| format!("unconfirmed:{error}"))?;
        if control.id == id && control.editable && control.focused {
            return Ok(id);
        }
        let now = Instant::now();
        if now >= deadline {
            return Err("unconfirmed:input_focus".into());
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
        backoff_ms = next_readback_backoff_ms(backoff_ms);
    }
}

fn focus_in_window<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    timeout: Duration,
) -> Result<u64, String> {
    let id = if let Some(control) = provider.read_focused_input(target)? {
        if control.role == "AXTextArea" && control.enabled && control.editable && control.focused {
            control.id
        } else {
            select_input_control(&read_composer(provider, target)?)?
        }
    } else {
        select_input_control(&read_composer(provider, target)?)?
    };
    confirm_focused_input(provider, target, id, timeout)
}

pub(crate) fn insert_at_utf16_selection(
    original: &str,
    location: isize,
    length: isize,
    text: &str,
) -> Result<String, String> {
    let start = usize::try_from(location).map_err(|_| blocked("input_selection_invalid"))?;
    let length = usize::try_from(length).map_err(|_| blocked("input_selection_invalid"))?;
    let end = start
        .checked_add(length)
        .ok_or_else(|| blocked("input_selection_invalid"))?;
    let utf16: Vec<_> = original.encode_utf16().collect();
    if end > utf16.len() {
        return Err(blocked("input_selection_invalid"));
    }
    let before =
        String::from_utf16(&utf16[..start]).map_err(|_| blocked("input_selection_invalid"))?;
    let after =
        String::from_utf16(&utf16[end..]).map_err(|_| blocked("input_selection_invalid"))?;
    Ok(format!("{before}{text}{after}"))
}

pub(crate) fn observe_container_dictation(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> ObservedContainerDictation {
    if window
        .controls
        .iter()
        .any(|control| adapter.matches_finishing_label(&control.label))
    {
        return ObservedContainerDictation::Finishing;
    }
    match dictation_control(window, adapter) {
        Ok((ObservedDictationState::Idle, _)) => ObservedContainerDictation::Idle,
        Ok((ObservedDictationState::Recording, _)) => ObservedContainerDictation::Recording,
        Err(_) => ObservedContainerDictation::Indeterminate,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DictationLease {
    container: ContainerIdentity,
    captured_title: String,
}

impl DictationLease {
    fn from_identity(identity: &ManagedWindowIdentity) -> Self {
        Self {
            container: identity.container(),
            captured_title: identity.title.clone(),
        }
    }

    fn as_window_identity(&self) -> ManagedWindowIdentity {
        ManagedWindowIdentity {
            bundle_id: self.container.bundle_id.clone(),
            pid: self.container.pid,
            window_id: self.container.window_id,
            scope_id: self.container.scope_id,
            title: self.captured_title.clone(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct DictationLeaseRegistry {
    claims: BTreeMap<String, DictationLease>,
}

impl DictationLeaseRegistry {
    pub(crate) fn reconcile_for_captured_window<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        captured: &ManagedWindow,
        adapter: ManagedAdapter,
    ) -> Result<(), String> {
        let Some(owned) = self.claims.get(&captured.identity.bundle_id).cloned() else {
            return Ok(());
        };
        let captured_container = captured.identity.container();
        if owned.container == captured_container && owned.captured_title == captured.identity.title
        {
            return Ok(());
        }
        if provider.process_has_exited(owned.container.pid) {
            self.release_claim(provider, &owned.container.bundle_id);
            return Ok(());
        }
        if owned.container == captured_container
            && observe_container_dictation(captured, adapter) == ObservedContainerDictation::Idle
        {
            self.release_claim(provider, &owned.container.bundle_id);
            return Ok(());
        }
        Err(blocked("uncleared_dictation_target_changed"))
    }

    pub(crate) fn retain_claim<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        identity: &ManagedWindowIdentity,
    ) -> Result<(), String> {
        provider.retain_target(identity)?;
        let lease = DictationLease::from_identity(identity);
        if let Some(prev) = self
            .claims
            .insert(lease.container.bundle_id.clone(), lease.clone())
        {
            if prev.container != lease.container || prev.captured_title != lease.captured_title {
                provider.release_target(&prev.as_window_identity());
            }
        }
        Ok(())
    }

    pub(crate) fn release_claim<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        bundle_id: &str,
    ) {
        if let Some(prev) = self.claims.remove(bundle_id) {
            provider.release_target(&prev.as_window_identity());
        }
    }

    pub(crate) fn has_claim(&self, bundle_id: &str) -> bool {
        self.claims.contains_key(bundle_id)
    }

    pub(crate) fn stop_all_owned<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        readback_timeout: Duration,
    ) -> Result<(), String> {
        let mut failures = Vec::new();
        for owned in self.claims.values().cloned().collect::<Vec<_>>() {
            if provider.process_has_exited(owned.container.pid) {
                self.release_claim(provider, &owned.container.bundle_id);
                continue;
            }
            let Some(adapter) = ManagedAdapter::from_bundle_id(&owned.container.bundle_id) else {
                failures.push(blocked("unsupported_dictation_target"));
                continue;
            };
            let owned_identity = owned.as_window_identity();
            let result = provider.read_container(&owned_identity).and_then(|live| {
                if live.identity.container() != owned.container {
                    return Err("unconfirmed:dictation_target_changed".into());
                }
                if live.identity.title != owned.captured_title {
                    if observe_container_dictation(&live, adapter)
                        == ObservedContainerDictation::Idle
                    {
                        Ok(false)
                    } else {
                        Err("unconfirmed:dictation_target_changed".into())
                    }
                } else {
                    stop_in_window(provider, &live, adapter, readback_timeout, false)
                }
            });
            match result {
                Ok(_) => self.release_claim(provider, &owned.container.bundle_id),
                Err(error) => failures.push(error),
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("; "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{insert_at_utf16_selection, select_input_scope};

    #[test]
    fn split_panes_resolve_only_the_focused_branch() {
        let inputs = vec![vec![1, 2, 3, 4], vec![1, 2, 5, 6]];
        assert_eq!(select_input_scope(&inputs, &[1, 2, 5, 6]).unwrap(), Some(5));
        assert_eq!(select_input_scope(&inputs, &[1, 2, 3, 9]).unwrap(), Some(3));
        for focus in [vec![], vec![1], vec![1, 2], vec![10, 11]] {
            assert!(select_input_scope(&inputs, &focus).is_err());
        }
        assert_eq!(select_input_scope(&[vec![1, 2, 3]], &[]).unwrap(), None);
        assert!(select_input_scope(&[vec![1, 2], vec![1, 3]], &[1, 2]).is_err());
    }

    #[test]
    fn prompt_insertion_preserves_utf16_selection_and_existing_text() {
        assert_eq!(
            insert_at_utf16_selection("a😀bc", 1, 2, "new").unwrap(),
            "anewbc"
        );
        assert_eq!(
            insert_at_utf16_selection("a😀bc", 3, 0, "new").unwrap(),
            "a😀newbc"
        );
        for (start, length) in [(-1, 0), (1, -1), (2, 0), (0, 99)] {
            assert!(insert_at_utf16_selection("a😀bc", start, length, "new").is_err());
        }
    }

    #[test]
    fn container_identity_ignores_mutable_title_and_distinguishes_containers() {
        let base = super::ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 42,
            window_id: 7,
            scope_id: 3,
            title: "Conversation A".into(),
        };
        let renamed = super::ManagedWindowIdentity {
            title: "Conversation B".into(),
            ..base.clone()
        };
        assert_ne!(base, renamed);
        assert_eq!(base.container(), renamed.container());

        let other_scope = super::ManagedWindowIdentity {
            scope_id: 4,
            ..base.clone()
        };
        assert_ne!(base.container(), other_scope.container());
    }
}
