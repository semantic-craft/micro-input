mod cursor_controls;
use super::*;
use crate::ax_catalog::{classify_ax_control, AxControlClass, ManagedAdapter};
use crate::managed_controls::ManagedControl;
pub(crate) use cursor_controls::CursorControls;
use std::ffi::c_void;
use std::time::{Duration, Instant};

type Ref = *const c_void;
const MAX_NODES: usize = 16384;
const MAX_DEPTH: usize = 48;
const UTF8: u32 = 0x0800_0100;

struct FilteredObservation {
    controls: Vec<ManagedControl>,
    control_paths: Vec<(u64, Vec<u64>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetValidationMode {
    StrictWithTitle,
    ContainerOnly,
}

#[derive(Debug, Clone)]
struct Target {
    identity: ManagedWindowIdentity,
    window: CapturedWindow,
    scope: Owned,
}

#[derive(Debug, Clone)]
struct ComposerScope {
    identity: ManagedWindowIdentity,
    element: Owned,
    prefix_path: Vec<u64>,
}

#[derive(Debug, Clone)]
enum ScrollFastBackend {
    ScrollBar(Owned),
    TargetedEvent { point: Point, window_bounds: Rect },
}

#[derive(Debug, Clone)]
struct ScrollFastTarget {
    identity: ManagedWindowIdentity,
    sidebar: bool,
    backend: ScrollFastBackend,
    updated_at: Instant,
}

#[derive(Debug, Default)]
pub struct NativeAxProvider {
    project_sidebar: Option<ManagedWindowIdentity>,
    picker_menu: Option<ManagedWindowIdentity>,
    target: Option<Target>,
    retained_targets: Vec<Target>,
    elements: Vec<Owned>,
    windows: Vec<(String, Owned, u64)>,
    next_window_id: u64,
    control_paths: Vec<(u64, Vec<u64>)>,
    next_scope_id: u64,
    composer_scope: Option<ComposerScope>,
    last_web_area_ids: Vec<u64>,
    last_composer_snapshot: Option<(Instant, ManagedWindow)>,
    last_capture_snapshot: Option<(Instant, ManagedWindow)>,
    scroll_fast_target: Option<ScrollFastTarget>,
}

impl NativeAxProvider {
    fn register(&mut self, element: &Owned) -> Result<u64, String> {
        if let Some(index) = self
            .elements
            .iter()
            .position(|old| unsafe { CFEqual(old.0, element.0) } != 0)
        {
            return Ok(index as u64 + 1);
        }
        if self.elements.len() >= MAX_NODES * 2 {
            return Err(blocked("ax_identity_limit"));
        }
        self.elements.push(element.clone());
        Ok(self.elements.len() as u64)
    }
    fn element(&self, id: u64) -> Result<Owned, String> {
        id.checked_sub(1)
            .and_then(|index| self.elements.get(index as usize))
            .cloned()
            .ok_or_else(|| blocked("ax_control_identity_lost"))
    }
    fn target_for(&self, identity: &ManagedWindowIdentity) -> Option<&Target> {
        self.retained_targets
            .iter()
            .find(|target| target.identity == *identity)
            .or_else(|| {
                self.target
                    .as_ref()
                    .filter(|target| target.identity == *identity)
            })
    }
    fn validate_with_mode(
        &self,
        identity: &ManagedWindowIdentity,
        mode: TargetValidationMode,
    ) -> Result<(Owned, Owned, String), String> {
        let target = self
            .target_for(identity)
            .ok_or_else(|| blocked("ax_target_missing"))?;
        if target.identity != *identity || target.window.pid != identity.pid {
            return Err(blocked("target_pid_mismatch"));
        }
        let live_title = target.window.validate_container()?;
        if mode == TargetValidationMode::StrictWithTitle && live_title != identity.title {
            return Err(blocked("target_window_changed"));
        }
        if !self.is_descendant(&target.scope, &target.window.element) {
            return Err(blocked("target_scope_changed"));
        }
        Ok((
            target.window.application.clone(),
            target.window.element.clone(),
            live_title,
        ))
    }
    fn validate(&self, identity: &ManagedWindowIdentity) -> Result<(Owned, Owned), String> {
        let (application, window, _) =
            self.validate_with_mode(identity, TargetValidationMode::StrictWithTitle)?;
        Ok((application, window))
    }
    fn is_descendant(&self, element: &Owned, ancestor: &Owned) -> bool {
        let deadline = Instant::now() + Duration::from_millis(300);
        let mut current = element.clone();
        for _ in 0..MAX_DEPTH {
            if unsafe { CFEqual(current.0, ancestor.0) } != 0 {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            let Ok(Some(parent)) = current.attr("AXParent") else {
                return false;
            };
            current = parent;
        }
        false
    }
}
fn activate_window_with<T>(
    validate_container: impl FnMut() -> Result<T, String>,
    is_focused: impl FnMut(&T) -> Result<bool, String>,
    request_activation: impl FnOnce(&T) -> Result<(), String>,
    timeout: Duration,
    poll_interval: Duration,
) -> Result<T, String> {
    activate_window_on_clock(
        validate_container,
        is_focused,
        request_activation,
        timeout,
        poll_interval,
        Instant::now,
        std::thread::sleep,
    )
}

fn activate_window_on_clock<T>(
    mut validate_container: impl FnMut() -> Result<T, String>,
    mut is_focused: impl FnMut(&T) -> Result<bool, String>,
    request_activation: impl FnOnce(&T) -> Result<(), String>,
    timeout: Duration,
    poll_interval: Duration,
    now: impl Fn() -> Instant,
    wait: impl Fn(Duration),
) -> Result<T, String> {
    let container = validate_container()?;
    if is_focused(&container)? {
        return Ok(container);
    }
    request_activation(&container)?;
    let deadline = now() + timeout;
    loop {
        let container = validate_container()?;
        if is_focused(&container)? {
            return Ok(container);
        }
        if now() >= deadline {
            return Err(blocked("target_window_not_focused"));
        }
        wait(poll_interval);
    }
}

impl NativeAxProvider {
    fn activate_window_inner(&self, target: &ManagedWindowIdentity) -> Result<String, String> {
        let (_, _, live_title) = activate_window_with(
            || self.validate_with_mode(target, TargetValidationMode::ContainerOnly),
            |(application, window, _)| {
                let mut attrs = application
                    .attributes(
                        &["AXFrontmost", "AXFocusedWindow"],
                        Instant::now() + Duration::from_millis(200),
                    )?
                    .into_iter();
                let frontmost = bool_attribute(attrs.next().flatten())? == Some(true);
                let focused = attrs.next().flatten();
                Ok(frontmost
                    && focused
                        .as_ref()
                        .is_some_and(|focused| unsafe { CFEqual(focused.0, window.0) != 0 }))
            },
            |(application, window, _)| {
                application.set("AXFrontmost", unsafe { kCFBooleanTrue })?;
                let _ = window.action("AXRaise");
                Ok(())
            },
            Duration::from_millis(350),
            Duration::from_millis(5),
        )?;
        Ok(live_title)
    }

    fn scope_identity(
        &mut self,
        pid: i32,
        window_id: u64,
        scope: &Owned,
        previous: Option<&Target>,
    ) -> Result<u64, String> {
        if let Some(target) = self.retained_targets.iter().chain(previous).find(|target| {
            target.identity.pid == pid
                && target.identity.window_id == window_id
                && unsafe { CFEqual(target.scope.0, scope.0) } != 0
        }) {
            return Ok(target.identity.scope_id);
        }
        self.next_scope_id = self
            .next_scope_id
            .checked_add(1)
            .ok_or_else(|| blocked("ax_scope_identity_exhausted"))?;
        Ok(self.next_scope_id)
    }

    fn register_captured_window(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<(ManagedWindowIdentity, Owned), String> {
        let captured = CapturedWindow::capture(bundle_id, true)?;
        self.project_sidebar = None;
        self.picker_menu = None;
        let pid = captured.pid;
        let window = captured.element.clone();
        self.elements.clear();
        self.control_paths.clear();
        self.composer_scope = None;
        self.last_web_area_ids.clear();
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        self.scroll_fast_target = None;
        let window_id = if let Some((_, _, id)) = self.windows.iter().find(|(bundle, old, _)| {
            bundle == bundle_id && unsafe { CFEqual(old.0, window.0) } != 0
        }) {
            *id
        } else {
            self.next_window_id += 1;
            self.windows.retain(|(bundle, _, _)| bundle != bundle_id);
            self.windows
                .push((bundle_id.to_owned(), window.clone(), self.next_window_id));
            self.next_window_id
        };
        let mut identity = ManagedWindowIdentity {
            bundle_id: bundle_id.to_owned(),
            pid,
            window_id,
            scope_id: 0,
            title: captured.title.clone(),
        };
        self.target = Some(Target {
            identity: identity.clone(),
            window: captured,
            scope: window.clone(),
        });
        if activation == WindowActivationPolicy::InteractiveBringToFront {
            let live_title = self.activate_window_inner(&identity)?;
            if live_title != identity.title {
                identity.title = live_title.clone();
                if let Some(target) = self.target.as_mut() {
                    target.identity.title = live_title.clone();
                    target.window.title = live_title;
                }
            }
        }
        Ok((identity, window))
    }

    fn hit_is_passive_target(
        &self,
        app: &Owned,
        window: &Owned,
        pid: i32,
        point: Point,
        deadline: Instant,
    ) -> bool {
        let mut hit = std::ptr::null();
        if unsafe {
            AXUIElementCopyElementAtPosition(app.0, point.x as f32, point.y as f32, &mut hit)
        } != 0
        {
            return false;
        }
        let Some(mut hit) = (unsafe { Owned::from_create(hit) }) else {
            return false;
        };
        for depth in 0..MAX_DEPTH {
            if Instant::now() >= deadline || hit.pid() != Some(pid) {
                return false;
            }
            if unsafe { CFEqual(hit.0, window.0) } != 0 {
                return depth > 0;
            }
            let Ok(attrs) = hit.attributes(&["AXRole", "AXParent"], deadline) else {
                return false;
            };
            let mut iter = attrs.into_iter();
            let Ok(Some(role)) = text_attribute(iter.next().flatten()) else {
                return false;
            };
            if matches!(
                role.as_str(),
                "AXButton"
                    | "AXCheckBox"
                    | "AXRadioButton"
                    | "AXSwitch"
                    | "AXToggleButton"
                    | "AXPopUpButton"
                    | "AXMenuButton"
                    | "AXMenuItem"
                    | "AXMenuBar"
                    | "AXMenu"
                    | "AXToolbar"
                    | "AXTextField"
                    | "AXTextArea"
                    | "AXComboBox"
                    | "AXLink"
                    | "AXSlider"
                    | "AXTabGroup"
                    | "AXApplication"
            ) {
                return false;
            }
            let Some(parent) = iter.next().flatten() else {
                return false;
            };
            hit = parent;
        }
        false
    }

    fn scroll_with_targeted_event(
        &mut self,
        target: &ManagedWindowIdentity,
        input: Rect,
        controls: &[ManagedControl],
        request: &DialScrollRequest,
    ) -> Result<(), String> {
        if request.sidebar || request.jump_to_bottom {
            return Err(blocked("target_scrollbar_or_bottom_control_unavailable"));
        }
        let (app, window) = self.validate(target)?;
        let bounds = window
            .rect()?
            .ok_or_else(|| blocked("window_geometry_unavailable"))?;
        let headings: Vec<_> = controls
            .iter()
            .filter(|control| {
                control.role == "AXHeading"
                    && crate::antigravity_ax_labels::is_conversation_log_heading(&control.label)
            })
            .collect();
        let preferred = if let [heading] = headings.as_slice() {
            self.element(heading.id)?
                .attr("AXParent")?
                .map(|parent| parent.rect())
                .transpose()?
                .flatten()
        } else {
            None
        };
        let deadline = Instant::now() + Duration::from_millis(400);
        let point = scroll_candidate_points(bounds, input, preferred)
            .into_iter()
            .find(|point| self.hit_is_passive_target(&app, &window, target.pid, *point, deadline))
            .ok_or_else(|| blocked("passive_chat_region_unavailable"))?;
        let delta = request.clamped_delta_lines();
        if delta == 0 {
            return Ok(());
        }
        let event = unsafe {
            Owned::from_create(CGEventCreateScrollWheelEvent2(
                std::ptr::null_mut(),
                1,
                1,
                -delta,
                0,
                0,
            ))
        }
        .ok_or_else(|| blocked("scroll_event_unavailable"))?;
        unsafe {
            CGEventSetLocation(event.0.cast_mut(), point);
            CGEventSetFlags(event.0.cast_mut(), 0);
        }
        self.validate(target)?;
        if !self.hit_is_passive_target(
            &app,
            &window,
            target.pid,
            point,
            Instant::now() + Duration::from_millis(200),
        ) {
            return Err(blocked("scroll_target_changed"));
        }
        unsafe { CGEventPostToPid(target.pid, event.0.cast_mut()) };
        self.scroll_fast_target = Some(ScrollFastTarget {
            identity: target.clone(),
            sidebar: request.sidebar,
            backend: ScrollFastBackend::TargetedEvent {
                point,
                window_bounds: bounds,
            },
            updated_at: Instant::now(),
        });
        Err("unconfirmed:scroll_dispatched".into())
    }
    fn observe_antigravity_sidebar(&self, window: &Owned) -> Result<WindowObservation, String> {
        let mut observation = observe_window(window.clone(), ObservationPurpose::Sessions)?;
        if !collect_ordered_sidebar_conversation_links(&observation).is_empty() {
            return Ok(observation);
        }
        if let Some(toggle_idx) = find_collapsed_toggle_sidebar_button(&observation) {
            observation.nodes[toggle_idx].element.action("AXPress")?;
            let deadline = Instant::now() + Duration::from_millis(500);
            let mut backoff_ms = 2u64;
            loop {
                if let Ok(refreshed) =
                    observe_window_until(window.clone(), ObservationPurpose::Sessions, deadline)
                {
                    let has_links =
                        !collect_ordered_sidebar_conversation_links(&refreshed).is_empty();
                    observation = refreshed;
                    if has_links {
                        break;
                    }
                }
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                let remaining = deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_poll_backoff_ms(backoff_ms);
            }
        }
        Ok(observation)
    }
}

#[cfg(test)]
mod tests;
fn unconfirmed(error: String) -> String {
    if error.starts_with("unconfirmed:") {
        error
    } else {
        format!("unconfirmed:{error}")
    }
}

fn next_poll_backoff_ms(backoff_ms: u64) -> u64 {
    match backoff_ms {
        2 => 5,
        5 => 10,
        _ => 25,
    }
}

fn write_with_readback(
    write: impl FnOnce() -> Result<(), String>,
    mut read: impl FnMut() -> Result<bool, String>,
    timeout_reason: &str,
) -> Result<(), String> {
    write()?;
    let deadline = Instant::now() + Duration::from_millis(400);
    let mut backoff_ms = 2u64;
    loop {
        if read().map_err(unconfirmed)? {
            return Ok(());
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(format!("unconfirmed:{timeout_reason}"));
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
        backoff_ms = next_poll_backoff_ms(backoff_ms);
    }
}

mod ancestry;
use ancestry::*;

mod access;
use access::*;

mod tree;
use tree::*;

mod window;
pub(crate) use window::*;

mod conversations;
pub use conversations::*;

mod codex;
pub use codex::*;

mod sidebar;
pub use sidebar::*;

mod controls;

mod composer;

mod provider;
