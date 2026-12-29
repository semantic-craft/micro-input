use crate::managed_controls::{
    blocked, ManagedWindow, ManagedWindowIdentity, SidebarStepDirection,
};
use crate::platform::DialScrollRequest;
use crate::{CaptureScope, ManagedAxProvider, WindowActivationPolicy};

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn select_target_window_index(
    visible_count: usize,
    focused_index: Option<usize>,
    main_index: Option<usize>,
    prefer_focused: bool,
) -> Option<usize> {
    if visible_count == 0 {
        return None;
    }
    if prefer_focused {
        focused_index
            .filter(|&index| index < visible_count)
            .or_else(|| main_index.filter(|&index| index < visible_count))
            .or_else(|| (visible_count == 1).then_some(0))
    } else {
        (visible_count == 1).then_some(0)
    }
}

pub(crate) fn extract_antigravity_conversation_id(url: &str) -> Option<&str> {
    let parsed = crate::navigation::parse_antigravity_loopback_url(url)?;
    let after_c = parsed.path?.strip_prefix("c/")?;
    let cid = after_c.split(['?', '#', '/']).next()?;
    (!cid.is_empty()).then_some(cid)
}

pub(crate) fn select_adjacent_sidebar_conversation<'a>(
    cids: &'a [String],
    active_cid: Option<&str>,
    direction: SidebarStepDirection,
) -> Option<&'a str> {
    if cids.is_empty() {
        return None;
    }
    let Some(idx) = active_cid.and_then(|active| cids.iter().position(|cid| cid == active)) else {
        return Some(cids[0].as_str());
    };
    match direction {
        SidebarStepDirection::Previous => idx.checked_sub(1).map(|prev| cids[prev].as_str()),
        SidebarStepDirection::Next => cids.get(idx + 1).map(String::as_str),
    }
}

pub(crate) fn select_post_archive_conversation<'a>(
    before_cids: &'a [String],
    archived_cid: &str,
) -> Option<&'a str> {
    let idx = before_cids.iter().position(|cid| cid == archived_cid)?;
    before_cids
        .get(idx + 1)
        .or_else(|| idx.checked_sub(1).and_then(|prev| before_cids.get(prev)))
        .map(String::as_str)
}

#[cfg(not(target_os = "macos"))]
#[derive(Debug, Default)]
pub struct NativeAxProvider;

#[cfg(not(target_os = "macos"))]
impl ManagedAxProvider for NativeAxProvider {
    fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn capture(
        &mut self,
        _: &str,
        _: CaptureScope,
        _: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        Err(blocked("macos_required"))
    }
    fn capture_window_identity(
        &mut self,
        _: &str,
        _: WindowActivationPolicy,
    ) -> Result<ManagedWindowIdentity, String> {
        Err(blocked("macos_required"))
    }
    fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        Err(blocked("macos_required"))
    }
    fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn focus_control(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn scroll(&mut self, _: &ManagedWindowIdentity, _: &DialScrollRequest) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn insert_text(&mut self, _: &ManagedWindowIdentity, _: u64, _: &str) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn shortcut(
        &mut self,
        _: &ManagedWindowIdentity,
        _: u64,
        _: u16,
        _: &[String],
    ) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn send_window_key(
        &mut self,
        _: &ManagedWindowIdentity,
        _: u16,
        _: &[String],
    ) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn step_sidebar_conversation(
        &mut self,
        _: &ManagedWindowIdentity,
        _: SidebarStepDirection,
    ) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn archive_conversation(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
        Err(blocked("macos_required"))
    }
    fn active_conversation_id(&mut self, _: &ManagedWindowIdentity) -> Result<String, String> {
        Err(blocked("macos_required"))
    }
    fn active_codex_deeplink(&mut self, _: &ManagedWindowIdentity) -> Result<String, String> {
        Err(blocked("macos_required"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) struct PidFocusedWindow {
    pub role: Option<String>,
    pub subrole: Option<String>,
    pub title: Option<String>,
    pub has_sheet: bool,
}

#[cfg(not(target_os = "macos"))]
#[allow(dead_code)]
pub(crate) fn observe_pid_focused_window(_pid: i32) -> Option<PidFocusedWindow> {
    None
}

#[cfg(not(target_os = "macos"))]
pub fn observe_codex_window_state() -> Result<crate::codex_sessions::CodexWindowSnapshot, String> {
    Err(blocked("macos_required"))
}

#[cfg(not(target_os = "macos"))]
pub fn observe_codex_live_window_signals() -> Option<crate::codex_sessions::CodexLiveWindowSignals>
{
    None
}

#[cfg(not(target_os = "macos"))]
#[derive(Debug, Default)]
pub struct AntigravityFocus;

#[cfg(not(target_os = "macos"))]
impl AntigravityFocus {
    pub fn window_changed(&mut self, _: i32) -> Option<bool> {
        None
    }
}

#[cfg(target_os = "macos")]
pub(crate) use macos::{activate_focused_codex_window, observe_pid_focused_window, CursorControls};
#[cfg(target_os = "macos")]
pub use macos::{
    frontmost_selected_antigravity_conversation,
    frontmost_selected_antigravity_conversation_for_ports,
    observe_antigravity_sidebar_conversations, observe_antigravity_sidebar_conversations_for_ports,
    observe_codex_live_window_signals, observe_codex_window_state, AntigravityFocus,
    NativeAxProvider, NativeSessionNavigation,
};

#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(target_os = "macos"))]
#[derive(Default)]
pub struct NativeSessionNavigation;
#[cfg(not(target_os = "macos"))]
impl NativeSessionNavigation {
    pub fn new(_port: u16, _workspace_path: impl Into<String>, _project_id: Option<&str>) -> Self {
        Self
    }

    pub fn new_for_ports(
        _ports: crate::navigation::AntigravityUiPorts,
        _workspace_path: impl Into<String>,
        _project_id: Option<&str>,
    ) -> Self {
        Self
    }
}
#[cfg(not(target_os = "macos"))]
impl crate::navigation::SessionNavigationProvider for NativeSessionNavigation {
    fn capture(&mut self, _: i32) -> Result<crate::navigation::SessionNavigationWindow, String> {
        Err("blocked:macos_required".into())
    }
    fn read(
        &mut self,
        _: &crate::navigation::SessionNavigationWindow,
    ) -> Result<crate::navigation::SessionNavigationWindow, String> {
        Err("blocked:macos_required".into())
    }
    fn select_conversation(
        &mut self,
        _: &crate::navigation::SessionNavigationWindow,
        _: &str,
        _: &mut dyn FnMut() -> Result<(), String>,
        _: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        Err("blocked:macos_required".into())
    }
}
