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
use crate::platform::DialScrollRequest;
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

pub(crate) mod provider;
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

/// A caller-driven timer for environments with a virtual event loop.
/// Advancing past a deadline waits for the actual AX worker to finish the turn.
pub struct ManualDismissTimer(Arc<DismissState>);
impl ManualDismissTimer {
    pub fn advance(&self, by: Duration) {
        let mut state = self.0.lock.lock().unwrap();
        let now = state.manual_time.unwrap() + by;
        state.manual_time = Some(now);
        self.0.cvar.notify_all();
        let (_guard, result) = self
            .0
            .cvar
            .wait_timeout_while(state, Duration::from_secs(2), |s| {
                !s.shutdown && (s.processing || s.deadline.is_some_and(|d| d <= now))
            })
            .unwrap();
        assert!(
            !result.timed_out(),
            "dismiss worker failed to acknowledge timer"
        );
    }
}

struct DismissRequest {
    manual_time: Option<Instant>,
    processing: bool,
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
        Self::with_timer(provider, readback_timeout, auto_dismiss_delay, None)
    }

    pub fn with_manual_dismiss_timer(
        provider: P,
        delay: Duration,
        start: Instant,
    ) -> (Self, ManualDismissTimer) {
        let controls = Self::with_timer(provider, Duration::ZERO, delay, Some(start));
        let timer = ManualDismissTimer(controls.dismiss_state.clone());
        (controls, timer)
    }

    fn with_timer(
        provider: P,
        readback_timeout: Duration,
        auto_dismiss_delay: Duration,
        manual_time: Option<Instant>,
    ) -> Self {
        let provider = Arc::new(Mutex::new(provider));
        let dismiss_state = Arc::new(DismissState {
            lock: Mutex::new(DismissRequest {
                manual_time,
                processing: false,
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
                    let now = state.manual_time.unwrap_or_else(Instant::now);
                    if now < deadline && state.manual_time.is_some() {
                        drop(worker_state.cvar.wait(state).unwrap());
                    } else if now < deadline {
                        let wait_time = deadline - now;
                        let (next_state, _) =
                            worker_state.cvar.wait_timeout(state, wait_time).unwrap();
                        state = next_state;
                    } else {
                        let manual = state.manual_time.is_some();
                        state.processing = manual;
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
                        if manual {
                            worker_state.lock.lock().unwrap().processing = false;
                            worker_state.cvar.notify_all();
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
        state.deadline =
            Some(state.manual_time.unwrap_or_else(Instant::now) + self.auto_dismiss_delay);
        self.dismiss_state.cvar.notify_all();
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

mod dictation;
pub(crate) use dictation::*;

mod sidebar;

mod conversation;
pub(crate) use conversation::*;

mod composer;
pub(crate) use composer::*;

mod popup;
use popup::*;

mod picker;

mod reasoning;
