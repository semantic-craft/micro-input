use crate::managed_controls::{
    AntigravitySidebarGrouping, CodexReasoningAction, ManagedAxControls, ManagedControl,
    ManagedWindow, ManagedWindowIdentity, ModelPickerConfirmResult, ObservedDictationState,
    SubagentOpenResult,
};
use crate::native_ax::NativeAxProvider;
use crate::{CaptureScope, ManagedAxProvider, WindowActivationPolicy};
use mi_model::host_router::{ResolvedHostAction, ResolvedMacroEvent};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::platform::is_sensitive_pasteboard_type;
#[cfg(target_os = "macos")]
use crate::platform::{appkit as macos_pasteboard, find_pid_for_bundle_id};
pub use crate::platform::{
    is_bundle_frontmost, is_bundle_running, modifiers_to_cg_flags, ClipboardItemSnapshot,
    ClipboardSnapshot, DialScrollRequest, APPLE_FN_KEY_CODE, CG_EVENT_FLAG_MASK_SECONDARY_FN,
    CG_EVENT_TYPE_FLAGS_CHANGED, KEY_CODE_N, KEY_CODE_RETURN, KEY_CODE_V,
};
pub const MAX_CLIPBOARD_STASH_BYTES: usize = 4 * 1024 * 1024;
pub const DEFAULT_SHELL_COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
pub trait HostOsDriver: Send + Sync {
    const USES_NATIVE_PIDS: bool = false;

    fn simulates_board_dictation(&self) -> bool {
        false
    }

    fn is_accessibility_trusted(&self) -> bool {
        true
    }
    fn is_secure_input_enabled(&self) -> bool {
        false
    }
    fn frontmost_bundle_id(&self) -> Option<String> {
        None
    }
    fn open_accessibility_settings(&self) -> Result<(), String> {
        Ok(())
    }
    fn open_application(&self, bundle_id: &str) -> Result<(), String>;
    fn post_key_shortcut(
        &self,
        key_code: u16,
        modifiers: &[String],
        key_down: bool,
    ) -> Result<(), String>;
    fn post_apple_fn_flags(&self, key_down: bool) -> Result<(), String>;
    fn snapshot_clipboard(&self, max_bytes: usize) -> ClipboardSnapshot;
    fn write_clipboard_plain_text_checked(&self, text: &str) -> Result<u64, String>;
    fn restore_clipboard(&self, snapshot: &ClipboardSnapshot, expected_change_count: u64) -> bool;
    fn open_url(&self, url: &str) -> Result<(), String>;
    fn scroll_window(&self, req: &DialScrollRequest) -> Result<(), String>;
    fn move_cursor_by(&self, dx: f64, dy: f64) -> Result<(), String>;
    fn click_mouse_button(&self, button: MouseButtonKind) -> Result<(), String>;
    fn scroll_cursor_wheel(&self, dx_lines: i32, dy_lines: i32) -> Result<(), String>;
    fn post_shortcut_to_pid(
        &self,
        _pid: i32,
        _key: u16,
        _modifiers: &[String],
    ) -> Result<(), String> {
        Err("blocked:targeted_shortcut_unavailable".into())
    }
}

pub use mi_model::private_fs::redact_home_path;
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HeldInputId {
    pub session_id: u64,
    pub binding_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum FnHoldKey {
    Input(HeldInputId),
    Pulse,
}

struct FnOwner {
    profile_id: String,
    target: String,
    release_failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DictationSource {
    Board(u64),
    SixLayer(String),
    Direct,
}

#[derive(Clone, Debug)]
pub struct DictationOrigin {
    pub source: DictationSource,
    pub binding_id: String,
    pub profile_id: String,
    pub adapter: String,
}

/// Logical ownership lives here. AX backends retain only the concrete targets
/// needed to stop the original recording without refocusing another window.
#[derive(Default)]
pub struct HostLease {
    apple_fn: HashMap<FnHoldKey, FnOwner>,
    dictation: Option<DictationOrigin>,
    dictation_unconfirmed: bool,
    cleanup_failed: bool,
    retiring: bool,
}

impl HostLease {
    pub fn has_unconfirmed_cleanup(&self) -> bool {
        self.cleanup_reason().is_some()
    }

    fn cleanup_reason(&self) -> Option<&'static str> {
        if self.apple_fn.values().any(|owner| owner.release_failed) {
            Some("blocked:unconfirmed_apple_fn_release")
        } else if self.dictation_unconfirmed || self.cleanup_failed || self.retiring {
            Some("宿主动作清理未确认")
        } else {
            None
        }
    }

    pub fn dictation_active(&self) -> bool {
        self.dictation.is_some() && !self.has_unconfirmed_cleanup()
    }

    pub fn board_origin(&self) -> Option<&DictationOrigin> {
        self.dictation
            .as_ref()
            .filter(|d| matches!(d.source, DictationSource::Board(_)))
    }

    // Submit may stop a recording before key-up. A later send failure
    // does not invalidate a confirmed stop of the captured target.
    fn reconcile_target(&mut self, adapter: &str, retained: bool, failed: bool) {
        if self
            .dictation
            .as_ref()
            .is_some_and(|d| bundle_id_for_adapter(&d.adapter) == bundle_id_for_adapter(adapter))
        {
            if !retained {
                self.finish_dictation(&Ok(()));
            } else if failed {
                self.dictation_unconfirmed = true;
            }
        }
    }

    fn finish_dictation(&mut self, result: &Result<(), String>) {
        self.dictation_unconfirmed = result.is_err();
        if result.is_ok() {
            self.dictation = None;
        }
    }
}

pub type MacHostExecutor = LiveHostActionExecutor<MacOsSystemDriver>;

/// Pair each built-in driver with its default AX backend. Explicit injection
/// via with_managed_controls does not require this trait.
pub trait DefaultAxSource: HostOsDriver {
    type Provider: ManagedAxProvider + 'static;
    fn default_ax_provider(&self) -> Self::Provider;
    fn native_host(&self) -> bool {
        false
    }
}

impl DefaultAxSource for RecordingOsDriver {
    type Provider = RecordingOsDriver;
    fn default_ax_provider(&self) -> Self::Provider {
        self.clone()
    }
}

pub struct LiveHostActionExecutor<
    D: HostOsDriver = MacOsSystemDriver,
    P: ManagedAxProvider + 'static = NativeAxProvider,
> {
    driver: D,
    managed_controls: ManagedAxControls<P>,
    isolated: AtomicBool,
    #[cfg(target_os = "macos")]
    cursor_controls: Mutex<crate::native_ax::CursorControls>,
    #[cfg(target_os = "macos")]
    rex_controls: Mutex<crate::rex::RexControls>,
    execution_lock: Mutex<()>,
    #[cfg(test)]
    lock_contentions: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    lock_progress: mi_test_support::Progress,
    lease: Mutex<HostLease>,
    mouse_speed_tier: AtomicU8,
    shell_command_timeout: Duration,
}

impl<D: HostOsDriver, P: ManagedAxProvider + 'static> Drop for LiveHostActionExecutor<D, P> {
    fn drop(&mut self) {
        if let Err(error) = self.stop_owned_actions() {
            eprintln!("host action cleanup unconfirmed: {error}");
        }
    }
}

impl<D: DefaultAxSource> LiveHostActionExecutor<D, D::Provider> {
    pub fn new(driver: D) -> Self {
        let controls = ManagedAxControls::new(driver.default_ax_provider());
        let native = driver.native_host();
        Self::build(driver, controls, native)
    }
}

impl<D: HostOsDriver, P: ManagedAxProvider + 'static> LiveHostActionExecutor<D, P> {
    pub fn with_managed_controls(driver: D, controls: ManagedAxControls<P>) -> Self {
        Self::build(driver, controls, false)
    }

    fn build(driver: D, managed_controls: ManagedAxControls<P>, native: bool) -> Self {
        Self {
            driver,
            managed_controls,
            isolated: AtomicBool::new(!native),
            #[cfg(target_os = "macos")]
            cursor_controls: Mutex::default(),
            #[cfg(target_os = "macos")]
            rex_controls: Mutex::default(),
            execution_lock: Mutex::new(()),
            #[cfg(test)]
            lock_contentions: Default::default(),
            #[cfg(test)]
            lock_progress: Default::default(),
            lease: Mutex::default(),
            mouse_speed_tier: AtomicU8::new(1),
            shell_command_timeout: DEFAULT_SHELL_COMMAND_TIMEOUT,
        }
    }

    pub fn with_shell_command_timeout(mut self, timeout: Duration) -> Self {
        self.shell_command_timeout = timeout;
        self
    }

    fn mouse_step_and_scroll(tier: u8) -> (f64, i32) {
        match tier {
            0 => (8.0, 2),
            2 => (52.0, 9),
            _ => (22.0, 4),
        }
    }

    fn execute_host_mouse_command(
        &self,
        command: &str,
        make_receipt: &impl Fn(&str, String) -> HostActionReceipt,
    ) -> HostActionReceipt {
        match command {
            "mouse-speed:0" => {
                self.mouse_speed_tier.store(0, Ordering::SeqCst);
                return make_receipt("executed", "mouse-speed:0".into());
            }
            "mouse-speed:1" => {
                self.mouse_speed_tier.store(1, Ordering::SeqCst);
                return make_receipt("executed", "mouse-speed:1".into());
            }
            "mouse-speed:2" => {
                self.mouse_speed_tier.store(2, Ordering::SeqCst);
                return make_receipt("executed", "mouse-speed:2".into());
            }
            "mouse-speed:cycle" => {
                let next = self
                    .mouse_speed_tier
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |cur| {
                        Some((cur + 1) % 3)
                    })
                    .map(|prev| (prev + 1) % 3)
                    .unwrap_or(1);
                return make_receipt("executed", format!("mouse-speed:{next}"));
            }
            _ => {}
        }
        if !self.driver.is_accessibility_trusted() {
            return make_receipt("blocked", "accessibility_untrusted".to_string());
        }
        let (move_px, scroll_lines) =
            Self::mouse_step_and_scroll(self.mouse_speed_tier.load(Ordering::SeqCst));
        let result = match command {
            "mouse-move:up" => self.driver.move_cursor_by(0.0, -move_px),
            "mouse-move:down" => self.driver.move_cursor_by(0.0, move_px),
            "mouse-move:left" => self.driver.move_cursor_by(-move_px, 0.0),
            "mouse-move:right" => self.driver.move_cursor_by(move_px, 0.0),
            "mouse-click:left" => self.driver.click_mouse_button(MouseButtonKind::Left),
            "mouse-click:right" => self.driver.click_mouse_button(MouseButtonKind::Right),
            "mouse-click:middle" => self.driver.click_mouse_button(MouseButtonKind::Middle),
            "mouse-scroll:up" => self.driver.scroll_cursor_wheel(0, scroll_lines),
            "mouse-scroll:down" => self.driver.scroll_cursor_wheel(0, -scroll_lines),
            "mouse-scroll:left" => self.driver.scroll_cursor_wheel(-scroll_lines, 0),
            "mouse-scroll:right" => self.driver.scroll_cursor_wheel(scroll_lines, 0),
            _ => Err("unsupported_mouse_command".to_string()),
        };
        match result {
            Ok(()) => make_receipt("executed", format!("host/{command}")),
            Err(err) => make_receipt("failed", err),
        }
    }

    fn execute_insert_codex_deeplink(
        &self,
        profile_id: &str,
        binding_id: &str,
        make_receipt: &impl Fn(&str, String) -> HostActionReceipt,
    ) -> HostActionReceipt {
        if !self.driver.is_accessibility_trusted() {
            return make_receipt("blocked", "accessibility_untrusted".to_string());
        }
        let deeplink = match self.managed_controls.active_codex_deeplink() {
            Ok(deeplink) => deeplink,
            Err(error) => return make_receipt(managed_error_outcome(&error), error),
        };
        let snapshot = self.driver.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
        let written_cc = match self.driver.write_clipboard_plain_text_checked(&deeplink) {
            Ok(cc) => cc,
            Err(err) => return make_receipt("failed", err),
        };
        let cmd_mod = vec!["command".to_string()];
        let paste_res = self
            .driver
            .post_key_shortcut(KEY_CODE_V, &cmd_mod, true)
            .and_then(|()| self.driver.post_key_shortcut(KEY_CODE_V, &cmd_mod, false));
        let _ = self.driver.restore_clipboard(&snapshot, written_cc);
        match paste_res {
            Ok(()) => HostActionReceipt {
                action_type: "agent_command".to_string(),
                binding_id: binding_id.to_string(),
                detail: "host/insert-codex-deeplink".to_string(),
                outcome: "executed".to_string(),
                profile_id: profile_id.to_string(),
                target: "host".to_string(),
                text_byte_len: Some(deeplink.len()),
                timestamp_ms: now_timestamp_ms(),
            },
            Err(err) => make_receipt("failed", err),
        }
    }

    pub fn is_accessibility_trusted(&self) -> bool {
        self.driver.is_accessibility_trusted()
    }

    pub fn open_accessibility_settings(&self) -> Result<(), String> {
        self.driver.open_accessibility_settings()
    }

    pub fn with_host_lease<T>(&self, read: impl FnOnce(&HostLease) -> T) -> T {
        read(&self.lease())
    }

    pub fn dictation_active(&self) -> bool {
        self.with_host_lease(HostLease::dictation_active)
    }

    pub fn board_origin(&self) -> Option<DictationOrigin> {
        self.lease().board_origin().cloned()
    }

    #[cfg(feature = "test-util")]
    pub fn fail_dictation_release_for_test(&self) {
        self.lease()
            .finish_dictation(&Err("unconfirmed:dictation_readback".into()));
    }

    fn lease(&self) -> std::sync::MutexGuard<'_, HostLease> {
        self.lease.lock().unwrap()
    }

    pub fn has_unconfirmed_cleanup(&self) -> bool {
        self.with_host_lease(HostLease::has_unconfirmed_cleanup)
    }

    pub fn cleanup_reason(&self) -> Option<&'static str> {
        self.lease().cleanup_reason()
    }

    pub fn begin_retirement(&self) {
        self.lease().retiring = true;
    }

    pub fn finish_retirement(&self, result: &Result<(), String>) {
        let mut lease = self.lease();
        lease.retiring = false;
        lease.cleanup_failed = result.is_err();
    }
}

impl LiveHostActionExecutor<MacOsSystemDriver> {
    pub fn set_isolated_mode(&self, isolated: bool) {
        self.isolated.store(isolated, Ordering::SeqCst);
    }

    pub fn set_unconfirmed_apple_fn_release_for_test(&self, input: Option<HeldInputId>) {
        if !self.isolated.load(Ordering::Acquire) {
            return;
        }
        let held = &mut self.lease().apple_fn;
        held.clear();
        if let Some(input) = input {
            held.insert(
                FnHoldKey::Input(input),
                FnOwner {
                    profile_id: "test".to_string(),
                    target: "frontmost-editor".to_string(),
                    release_failed: true,
                },
            );
        }
    }
}

impl<D: HostOsDriver, P: ManagedAxProvider + 'static> LiveHostActionExecutor<D, P> {
    fn is_isolated_environment(&self) -> bool {
        self.isolated.load(Ordering::Acquire)
            || std::env::var_os("MI_VERIFY_ISOLATED").is_some()
            || std::env::var_os("MI_HOST_AUDIT_LOG").is_some()
            || std::env::var_os("MI_DISABLE_UPDATER").is_some()
    }

    fn rex_action(&self, command: &str, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        if !self.is_isolated_environment() {
            return self.rex_controls.lock().unwrap().execute(command, admitted);
        }
        let _ = (command, admitted);
        Err("blocked:rex_connection_unavailable".into())
    }

    fn cursor_action(&self, command: &str, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        if !self.is_isolated_environment() {
            let mut controls = self.cursor_controls.lock().unwrap();
            let result = controls.execute(command, admitted);
            if command == "submit" {
                self.lease().reconcile_target(
                    "cursor",
                    controls.retains_dictation_target(),
                    result.is_err(),
                );
            }
            return result;
        }
        let _ = (command, admitted);
        Err("blocked:cursor_controls_unavailable".into())
    }

    fn submit_managed(&self, adapter: &str, prompt: Option<&str>) -> Result<(), String> {
        let result = self.managed_controls.submit(adapter, prompt);
        let retained = self.managed_controls.retains_dictation_target(adapter);
        self.lease()
            .reconcile_target(adapter, retained, result.is_err());
        result
    }

    fn stop_owned_cursor_dictation(&self) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        return self.cursor_controls.lock().unwrap().stop_dictation();
        #[cfg(not(target_os = "macos"))]
        Ok(())
    }

    fn cleanup_dictations(&self) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        self.rex_controls.lock().unwrap().forget_draft();
        let cursor = self.stop_owned_cursor_dictation();
        self.managed_controls.stop_owned_dictations().and(cursor)
    }

    fn resolve_default_managed_adapter(&self, profile_id: &str) -> &'static str {
        if let Some(inferred) = infer_managed_adapter_from_profile_id(profile_id) {
            return inferred;
        }
        if self.is_isolated_environment() {
            return "antigravity";
        }
        for (bundle, adapter) in [
            ("com.google.antigravity", "antigravity"),
            (mi_model::host_router::CURSOR_BUNDLE_ID, "cursor"),
            ("com.openai.codex", "codex"),
            ("com.deepseek.dsh", "dsh-desktop"),
        ] {
            if is_bundle_running(bundle) {
                return adapter;
            }
        }
        "antigravity"
    }

    fn execute_agent_effect(
        &self,
        adapter: &str,
        bundle: &str,
        effect: AgentEffect<'_>,
        profile_id: &str,
        target: &str,
        detail: &mut String,
    ) -> Result<(), String> {
        use AgentEffect::*;
        let controls = &self.managed_controls;
        let managed = is_managed_adapter(adapter);
        match effect {
            PickerKey(_, key) if !managed => self.agent_shortcut(adapter, key, &[]),
            PickerKey("model-picker-prev" | "model-picker-next", key) => {
                controls.step_model_picker(adapter, key)
            }
            PickerKey("subagent-prev" | "subagent-next", key) => {
                controls.step_subagent_picker(adapter, key)
            }
            PickerKey(cmd @ ("model-picker-confirm" | "subagent-confirm"), _) => {
                let (picker, result) = if cmd == "subagent-confirm" {
                    ("subagent", controls.confirm_subagent_picker(adapter)?)
                } else {
                    ("model", controls.confirm_model_picker(adapter)?)
                };
                if result == ModelPickerConfirmResult::PopupAlreadyClosed {
                    *detail = format!("{adapter}/{picker}-picker-already-closed");
                }
                Ok(())
            }
            PickerKey(_, key) => controls.send_model_picker_key(adapter, key),
            Scroll(request) if managed => controls.scroll(&request),
            Scroll(request) => self.driver.scroll_window(&request),
            Submit(prompt) if managed => self.submit_managed(adapter, prompt),
            Submit(prompt) => legacy_submit_agent_input(&self.driver, adapter, prompt),
            Insert(prompt) if managed => controls.insert_prompt(adapter, prompt),
            Insert(prompt) => legacy_insert_agent_prompt(&self.driver, adapter, prompt),
            Model => controls.open_model_picker(adapter),
            Subagent => {
                if !managed {
                    return Err("subagent_picker_unavailable".into());
                }
                if controls.open_subagent_picker(adapter)? == SubagentOpenResult::OpenedDirectly {
                    *detail = format!("{adapter}/subagent-opened-direct");
                }
                Ok(())
            }
            Dictation => {
                if !managed {
                    return Err("unsupported_dictation_adapter".into());
                }
                let toggled = controls.toggle_dictation(adapter);
                let retained = controls.retains_dictation_target(adapter);
                self.lease()
                    .reconcile_target(adapter, retained, toggled.is_err());
                *detail = match toggled? {
                    ObservedDictationState::Idle => "dictation_stopped",
                    ObservedDictationState::Recording => "dictation_started",
                }
                .into();
                Ok(())
            }
            Focus if managed => controls.focus_input(adapter),
            Focus => self.driver.open_application(bundle),
            NewConversation => {
                ensure_frontmost_application(&self.driver, bundle)?;
                controls.new_conversation_in_project(adapter)
            }
            SideQuestion => controls.open_side_question(adapter),
            Browser => controls.open_browser(adapter),
            SidePanel(open) => controls.set_side_panel_open(adapter, open),
            Grouping(grouping) => controls.set_sidebar_grouping(adapter, grouping),
            CodexSidebar(view) => controls.set_codex_sidebar_view(adapter, view),
            Archive => controls.archive_conversation(adapter),
            CopyId => {
                let id = controls.active_conversation_id(adapter)?;
                self.driver
                    .write_clipboard_plain_text_checked(&id)
                    .map(|_| ())
            }
            CopyCodexDeeplink => {
                let deeplink = controls.active_codex_deeplink()?;
                self.driver
                    .write_clipboard_plain_text_checked(&deeplink)
                    .map(|_| ())
            }
            Reasoning(action) => controls.codex_reasoning(action),
            LiveVoice => controls.toggle_live_voice(adapter),
            Shortcut(key, modifiers) => self.agent_shortcut(adapter, key, &modifiers),
            PulseFn => {
                let _ = ensure_frontmost_application(&self.driver, bundle);
                self.pulse_apple_fn(profile_id, target)
            }
        }
    }

    fn agent_shortcut(&self, adapter: &str, key: u16, modifiers: &[String]) -> Result<(), String> {
        if is_composer_shortcut_adapter(adapter) {
            return self.managed_controls.shortcut(adapter, key, modifiers);
        }
        let bundle = bundle_id_for_adapter(adapter)
            .ok_or_else(|| "blocked:unsupported_agent_adapter".to_string())?;
        #[cfg(target_os = "macos")]
        if D::USES_NATIVE_PIDS {
            let pid = if bundle == "com.openai.codex" && find_pid_for_bundle_id(bundle).is_some() {
                crate::native_ax::activate_focused_codex_window()?
            } else {
                ensure_frontmost_application(&self.driver, bundle)?;
                find_pid_for_bundle_id(bundle)
                    .ok_or_else(|| "blocked:agent_process_not_found".to_string())?
            };
            return self.driver.post_shortcut_to_pid(pid, key, modifiers);
        }
        ensure_frontmost_application(&self.driver, bundle)?;
        self.driver.post_key_shortcut(key, modifiers, true)?;
        self.driver.post_key_shortcut(key, modifiers, false)
    }
    pub fn stop_owned_actions(&self) -> Result<(), String> {
        self.stop_owned_actions_with_origin().1
    }

    pub fn stop_owned_actions_with_origin(&self) -> (Option<DictationOrigin>, Result<(), String>) {
        let _execution = self.execution_lock.lock().unwrap();
        let mut lease = self.lease();
        let held = &mut lease.apple_fn;
        let released = if held.is_empty() {
            Ok(())
        } else {
            match self.driver.post_apple_fn_flags(false) {
                Ok(()) => {
                    held.clear();
                    Ok(())
                }
                Err(error) => {
                    for owner in held.values_mut() {
                        owner.release_failed = true;
                    }
                    Err(error)
                }
            }
        };
        drop(lease);
        let stopped = self.cleanup_dictations();
        let mut lease = self.lease();
        let origin = lease.board_origin().cloned();
        lease.finish_dictation(&stopped);
        lease.cleanup_failed = false;
        (origin, released.and(stopped))
    }

    pub fn start_owned_dictation(
        &self,
        origin: DictationOrigin,
        admitted: impl Fn() -> bool,
    ) -> Result<(), String> {
        let _execution = self.execution_lock.lock().unwrap();
        self.start_dictation_locked(origin, &admitted)
    }

    fn start_dictation_locked(
        &self,
        origin: DictationOrigin,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        if !admitted() {
            return Err("blocked:input_retired".into());
        }
        if let Some(reason) = self.cleanup_reason() {
            return Err(reason.into());
        }
        if self.lease().dictation.is_some() {
            return Err("blocked:dictation_already_recording".into());
        }
        let result = if matches!(origin.source, DictationSource::Board(_))
            && self.driver.simulates_board_dictation()
        {
            Ok(())
        } else if origin.adapter == "cursor" {
            self.cursor_action("push-to-talk", admitted)
        } else if !self.is_accessibility_trusted() {
            Err("accessibility_untrusted".into())
        } else {
            self.managed_controls.start_dictation(&origin.adapter)
        };
        let uncertain = result
            .as_ref()
            .is_err_and(|e| e.starts_with("unconfirmed:"));
        if result.is_ok() || uncertain {
            let mut lease = self.lease();
            lease.dictation = Some(origin);
            lease.dictation_unconfirmed = uncertain;
        }
        result
    }

    pub fn release_dictation(
        &self,
        source: &DictationSource,
        binding: Option<&str>,
    ) -> Option<(DictationOrigin, Result<(), String>)> {
        let _execution = self.execution_lock.lock().unwrap();
        let origin = self.lease().dictation.clone()?;
        if &origin.source != source || binding.is_some_and(|id| id != origin.binding_id) {
            return None;
        }
        let result = if origin.adapter == "cursor" {
            self.stop_owned_cursor_dictation()
        } else {
            self.managed_controls.stop_owned_dictations()
        };
        self.lease().finish_dictation(&result);
        Some((origin, result))
    }

    pub fn release_six_layer_dictation(&self, generation: &str) -> Option<HostActionReceipt> {
        let (origin, result) =
            self.release_dictation(&DictationSource::SixLayer(generation.into()), None)?;
        let (outcome, detail) = match result {
            Ok(()) => ("executed", format!("{}/dictation-stopped", origin.adapter)),
            Err(error) => ("unconfirmed", error),
        };
        Some(HostActionReceipt {
            action_type: "agent_command".into(),
            binding_id: origin.binding_id,
            detail,
            outcome: outcome.into(),
            profile_id: origin.profile_id,
            target: origin.adapter,
            text_byte_len: None,
            timestamp_ms: now_timestamp_ms(),
        })
    }

    pub fn handle_apple_fn_press(
        &self,
        input: &HeldInputId,
        profile_id: &str,
        target: &str,
    ) -> Option<HostActionReceipt> {
        let _execution = self.execution_lock.lock().unwrap();
        let mut lease = self.lease();
        let reason = lease.cleanup_reason();
        let held = &mut lease.apple_fn;
        let key = FnHoldKey::Input(input.clone());
        if held.contains_key(&key) {
            return None;
        }
        let binding_id = &input.binding_id;
        let resolved_target = if target.trim().is_empty() {
            "frontmost-editor"
        } else {
            target
        };
        let blocked = if let Some(reason) = reason {
            Some(action_cleanup_detail(reason))
        } else if !self.driver.is_accessibility_trusted() {
            Some("accessibility_untrusted")
        } else {
            None
        };
        if let Some(reason) = blocked {
            return Some(HostActionReceipt {
                action_type: "shortcut".to_string(),
                binding_id: binding_id.to_string(),
                detail: reason.to_string(),
                outcome: "blocked".to_string(),
                profile_id: profile_id.to_string(),
                target: resolved_target.to_string(),
                text_byte_len: None,
                timestamp_ms: now_timestamp_ms(),
            });
        }
        let pressed = if held.is_empty() {
            self.driver.post_apple_fn_flags(true)
        } else {
            Ok(())
        };
        if let Err(err) = pressed {
            return Some(HostActionReceipt {
                action_type: "shortcut".to_string(),
                binding_id: binding_id.to_string(),
                detail: err,
                outcome: "failed".to_string(),
                profile_id: profile_id.to_string(),
                target: resolved_target.to_string(),
                text_byte_len: None,
                timestamp_ms: now_timestamp_ms(),
            });
        }
        held.insert(
            key,
            FnOwner {
                profile_id: profile_id.to_string(),
                target: resolved_target.to_string(),
                release_failed: false,
            },
        );
        Some(HostActionReceipt {
            action_type: "shortcut".to_string(),
            binding_id: binding_id.to_string(),
            detail: "fn (press)".to_string(),
            outcome: "executed".to_string(),
            profile_id: profile_id.to_string(),
            target: resolved_target.to_string(),
            text_byte_len: None,
            timestamp_ms: now_timestamp_ms(),
        })
    }

    pub fn handle_apple_fn_release(&self, input: &HeldInputId) -> Option<HostActionReceipt> {
        let _execution = self.execution_lock.lock().unwrap();
        let held = &mut self.lease().apple_fn;
        let key = FnHoldKey::Input(input.clone());
        let owner = held.get(&key)?;
        let profile_id = owner.profile_id.clone();
        let target = owner.target.clone();
        let released = if held.len() == 1 {
            self.driver.post_apple_fn_flags(false)
        } else {
            Ok(())
        };
        let (outcome, detail) = match released {
            Ok(()) => {
                held.remove(&key);
                ("executed".to_string(), "fn (release)".to_string())
            }
            Err(err) => {
                held.get_mut(&key).unwrap().release_failed = true;
                ("failed".to_string(), err)
            }
        };
        Some(HostActionReceipt {
            action_type: "shortcut".to_string(),
            binding_id: input.binding_id.clone(),
            detail,
            outcome,
            profile_id,
            target,
            text_byte_len: None,
            timestamp_ms: now_timestamp_ms(),
        })
    }

    fn pulse_apple_fn(&self, profile_id: &str, target: &str) -> Result<(), String> {
        let held = &mut self.lease().apple_fn;
        if !held.is_empty() {
            return Err("apple_fn_already_held".into());
        }
        self.driver.post_apple_fn_flags(true)?;
        held.insert(
            FnHoldKey::Pulse,
            FnOwner {
                profile_id: profile_id.to_string(),
                target: target.to_string(),
                release_failed: true,
            },
        );
        self.driver.post_apple_fn_flags(false)?;
        held.remove(&FnHoldKey::Pulse);
        Ok(())
    }

    pub fn execute(
        &self,
        profile_id: &str,
        binding_id: &str,
        action: &ResolvedHostAction,
    ) -> HostActionReceipt {
        self.execute_when(profile_id, binding_id, action, || true)
    }

    fn lock_execution(&self) -> std::sync::MutexGuard<'_, ()> {
        #[cfg(test)]
        match self.execution_lock.try_lock() {
            Ok(guard) => return guard,
            Err(std::sync::TryLockError::WouldBlock) => {
                self.lock_contentions.fetch_add(1, Ordering::Release);
                self.lock_progress.signal();
            }
            Err(std::sync::TryLockError::Poisoned(err)) => panic!("{err}"),
        }
        self.execution_lock.lock().unwrap()
    }

    pub fn with_serialized_host_effect<T>(
        &self,
        admitted: impl FnOnce() -> bool,
        effect: impl FnOnce(&D) -> Result<T, String>,
    ) -> Result<T, String> {
        let _execution = self.lock_execution();
        if !admitted() {
            return Err("blocked:session_navigation_retired".to_string());
        }
        if let Some(reason) = self.cleanup_reason() {
            return Err(reason.to_string());
        }
        effect(&self.driver)
    }

    pub fn capture_rex_stop_target(&self) -> Option<String> {
        let _execution = self.execution_lock.try_lock().ok()?;
        #[cfg(target_os = "macos")]
        if !self.is_isolated_environment() {
            return crate::rex::RexControls::stop_target();
        }
        None
    }

    pub fn execute_when(
        &self,
        profile_id: &str,
        binding_id: &str,
        action: &ResolvedHostAction,
        admitted: impl Fn() -> bool,
    ) -> HostActionReceipt {
        self.execute_from(profile_id, binding_id, action, None, admitted)
    }

    pub fn execute_from(
        &self,
        profile_id: &str,
        binding_id: &str,
        action: &ResolvedHostAction,
        generation: Option<&str>,
        admitted: impl Fn() -> bool,
    ) -> HostActionReceipt {
        let execution = self.lock_execution();
        let desc = describe_resolved_action(action);
        let make_receipt = |outcome: &str, detail: String| HostActionReceipt {
            action_type: desc.action_type.clone(),
            binding_id: binding_id.to_string(),
            detail,
            outcome: outcome.to_string(),
            profile_id: profile_id.to_string(),
            target: desc.target.clone(),
            text_byte_len: desc.text_byte_len,
            timestamp_ms: now_timestamp_ms(),
        };

        if !admitted() {
            return make_receipt("blocked", "input_retired".to_string());
        }
        if let Some(reason) = self.cleanup_reason() {
            return make_receipt("blocked", action_cleanup_detail(reason).to_string());
        }

        match action {
            ResolvedHostAction::Shortcut {
                key_code,
                modifiers,
                target_bundle_id,
                ..
            } => {
                if !self.driver.is_accessibility_trusted() {
                    return make_receipt("blocked", "accessibility_untrusted".to_string());
                }
                if let Some(adapter) = target_bundle_id
                    .as_deref()
                    .and_then(managed_adapter_for_bundle)
                    .filter(|adapter| is_composer_shortcut_adapter(adapter))
                {
                    return match self.agent_shortcut(adapter, *key_code, modifiers) {
                        Ok(()) => make_receipt("executed", desc.detail),
                        Err(error) => make_receipt(managed_error_outcome(&error), error),
                    };
                }
                if let Some(bundle_id) = target_bundle_id {
                    if let Err(err) = ensure_frontmost_application(&self.driver, bundle_id) {
                        return make_receipt("failed", err);
                    }
                }
                let res = if *key_code == APPLE_FN_KEY_CODE && modifiers.is_empty() {
                    self.pulse_apple_fn(profile_id, &desc.target)
                } else {
                    self.driver
                        .post_key_shortcut(*key_code, modifiers, true)
                        .and_then(|()| self.driver.post_key_shortcut(*key_code, modifiers, false))
                };
                match res {
                    Ok(()) => make_receipt("executed", desc.detail),
                    Err(err) => make_receipt("failed", err),
                }
            }
            ResolvedHostAction::PasteText {
                text,
                target_bundle_id,
                adapter,
                no_newline,
                submit,
            } => {
                if adapter
                    .as_deref()
                    .is_some_and(|adapter| adapter.eq_ignore_ascii_case("cindy"))
                {
                    return make_receipt("blocked", "unsupported_agent_adapter".into());
                }
                if !self.driver.is_accessibility_trusted() {
                    return make_receipt("blocked", "accessibility_untrusted".to_string());
                }
                let sanitized = if *no_newline {
                    text.trim_end_matches(['\r', '\n'])
                } else {
                    text.as_str()
                };
                if sanitized.trim().is_empty() {
                    return make_receipt("blocked", "empty_paste_text".to_string());
                }
                let managed = target_bundle_id
                    .as_deref()
                    .and_then(managed_adapter_for_bundle)
                    .or_else(|| {
                        adapter
                            .as_deref()
                            .filter(|adapter| is_managed_adapter(adapter))
                    });
                if let Some(managed) = managed {
                    let expected_bundle = bundle_id_for_adapter(managed);
                    if target_bundle_id
                        .as_deref()
                        .is_some_and(|bundle| Some(bundle) != expected_bundle)
                        || adapter.as_deref().is_some_and(|adapter| {
                            bundle_id_for_adapter(adapter) != expected_bundle
                        })
                    {
                        return make_receipt("blocked", "blocked:managed_target_mismatch".into());
                    }
                    let result = if *submit {
                        self.submit_managed(managed, Some(sanitized))
                    } else {
                        self.managed_controls.insert_prompt(managed, sanitized)
                    };
                    return match result {
                        Ok(()) => make_receipt("executed", desc.detail),
                        Err(error) => make_receipt(managed_error_outcome(&error), error),
                    };
                }
                if let Some(bundle_id) = target_bundle_id {
                    if let Err(err) = ensure_frontmost_application(&self.driver, bundle_id) {
                        return make_receipt("failed", err);
                    }
                }
                let snapshot = self.driver.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
                let written_cc = match self.driver.write_clipboard_plain_text_checked(sanitized) {
                    Ok(cc) => cc,
                    Err(err) => return make_receipt("failed", err),
                };
                let cmd_mod = vec!["command".to_string()];
                let paste_res = self
                    .driver
                    .post_key_shortcut(KEY_CODE_V, &cmd_mod, true)
                    .and_then(|()| self.driver.post_key_shortcut(KEY_CODE_V, &cmd_mod, false));
                let submit_res = if *submit {
                    paste_res.and_then(|()| {
                        self.driver
                            .post_key_shortcut(KEY_CODE_RETURN, &[], true)
                            .and_then(|()| {
                                self.driver.post_key_shortcut(KEY_CODE_RETURN, &[], false)
                            })
                    })
                } else {
                    paste_res
                };
                let _ = self.driver.restore_clipboard(&snapshot, written_cc);
                match submit_res {
                    Ok(()) => make_receipt("executed", desc.detail),
                    Err(err) => make_receipt("failed", err),
                }
            }
            ResolvedHostAction::OpenApp { bundle_id } => {
                match self.driver.open_application(bundle_id) {
                    Ok(()) => make_receipt("executed", desc.detail),
                    Err(err) => make_receipt("failed", err),
                }
            }
            ResolvedHostAction::OpenUrl { url } => {
                if let Err(err) = mi_model::host_router::validate_open_url(url) {
                    return make_receipt("failed", err);
                }
                match self.driver.open_url(url) {
                    Ok(()) => make_receipt("executed", desc.detail),
                    Err(err) => make_receipt("failed", err),
                }
            }
            ResolvedHostAction::ShellCommand {
                command,
                working_directory,
            } => {
                if !command.trim().is_empty()
                    && !working_directory.trim().is_empty()
                    && Path::new(working_directory).is_dir()
                {
                    let mut cmd = Command::new("/bin/sh");
                    cmd.args(["-c", command])
                        .current_dir(working_directory)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    #[cfg(unix)]
                    {
                        use std::os::unix::process::CommandExt;
                        cmd.process_group(0);
                    }
                    let spawn_res = cmd.spawn();
                    drop(execution);
                    match spawn_res {
                        Ok(mut child) => {
                            match wait_child_with_timeout(&mut child, self.shell_command_timeout) {
                                Ok(s) if s.success() => make_receipt("executed", desc.detail),
                                Ok(s) => make_receipt("failed", format!("shell_exit_{s}")),
                                Err(err) => make_receipt("failed", err),
                            }
                        }
                        Err(err) => make_receipt("failed", err.to_string()),
                    }
                } else {
                    make_receipt(
                        "failed",
                        if command.trim().is_empty() {
                            "empty_shell_command".into()
                        } else {
                            "invalid_working_directory".into()
                        },
                    )
                }
            }
            ResolvedHostAction::AgentCommand { adapter, command } => {
                if adapter == "host" && mi_model::is_host_mouse_command(command) {
                    return self.execute_host_mouse_command(command, &make_receipt);
                }
                if adapter == "host" && command == "insert-codex-deeplink" {
                    return self.execute_insert_codex_deeplink(
                        profile_id,
                        binding_id,
                        &make_receipt,
                    );
                }
                if matches!(adapter.as_str(), "four-app" | "unified-inbox")
                    && command.starts_with("slot-open:")
                {
                    return make_receipt("blocked", "session_navigation_unavailable".into());
                }
                let effective_adapter = if matches!(adapter.as_str(), "host" | "active-agent")
                    && (matches!(
                        command.as_str(),
                        "model"
                            | "effort"
                            | "model-picker-open"
                            | "search"
                            | "subagent"
                            | "subagent-open"
                    ) || model_picker_navigation_key_code(command).is_some())
                {
                    self.resolve_default_managed_adapter(profile_id)
                } else {
                    adapter.as_str()
                };
                if effective_adapter == "rex" {
                    return match self.rex_action(command, &admitted) {
                        Ok(()) => make_receipt("executed", desc.detail),
                        Err(error) if error.starts_with("unconfirmed:") => {
                            make_receipt("unconfirmed", error)
                        }
                        Err(error) => make_receipt(managed_error_outcome(&error), error),
                    };
                }
                if effective_adapter == "cursor" {
                    let result = if command == "push-to-talk" {
                        self.start_dictation_locked(
                            DictationOrigin {
                                source: generation.map_or(DictationSource::Direct, |g| {
                                    DictationSource::SixLayer(g.into())
                                }),
                                profile_id: profile_id.into(),
                                binding_id: binding_id.into(),
                                adapter: effective_adapter.into(),
                            },
                            &admitted,
                        )
                    } else {
                        self.cursor_action(command, &admitted)
                    };
                    return match result {
                        Err(error) if error.starts_with("unconfirmed:") => {
                            make_receipt("unconfirmed", error)
                        }
                        Ok(()) => make_receipt("executed", desc.detail),
                        Err(error) => make_receipt(managed_error_outcome(&error), error),
                    };
                }
                let adapter = effective_adapter;
                let Some(bundle) = bundle_id_for_adapter(adapter) else {
                    return make_receipt("blocked", "unsupported_agent_adapter".into());
                };
                let Some(effect) = AgentEffect::resolve(adapter, command) else {
                    return make_receipt("blocked", "unsupported_agent_command".into());
                };
                if !self.is_accessibility_trusted() {
                    return make_receipt("blocked", "accessibility_untrusted".into());
                }
                let mut detail = desc.detail;
                let result = self.execute_agent_effect(
                    adapter,
                    bundle,
                    effect,
                    profile_id,
                    &desc.target,
                    &mut detail,
                );
                match result {
                    Ok(()) => make_receipt("executed", detail),
                    Err(error)
                        if matches!(
                            error.as_str(),
                            "accessibility_untrusted"
                                | "unsupported_dictation_adapter"
                                | "subagent_picker_unavailable"
                        ) =>
                    {
                        make_receipt("blocked", error)
                    }
                    Err(error) => make_receipt(managed_error_outcome(&error), error),
                }
            }
            ResolvedHostAction::FocusSession { .. } => {
                make_receipt("blocked", "session_navigation_unavailable".into())
            }
            ResolvedHostAction::MacroSequence { events } => {
                if !self.driver.is_accessibility_trusted() {
                    return make_receipt("blocked", "accessibility_untrusted".to_string());
                }
                for event in events {
                    let res = match event {
                        ResolvedMacroEvent::Press { key_code, .. } => {
                            self.driver.post_key_shortcut(*key_code, &[], true)
                        }
                        ResolvedMacroEvent::Release { key_code, .. } => {
                            self.driver.post_key_shortcut(*key_code, &[], false)
                        }
                        ResolvedMacroEvent::Delay { .. } => Ok(()),
                    };
                    if let Err(err) = res {
                        return make_receipt("failed", err);
                    }
                }
                make_receipt("executed", desc.detail)
            }
        }
    }
}

fn action_cleanup_detail(reason: &'static str) -> &'static str {
    match reason {
        "blocked:unconfirmed_apple_fn_release" => "apple_fn_cleanup_unconfirmed",
        _ => reason,
    }
}

fn managed_error_outcome(error: &str) -> &'static str {
    if error.starts_with("blocked:") {
        "blocked"
    } else {
        "failed"
    }
}

fn ensure_frontmost_application<D: HostOsDriver + ?Sized>(
    driver: &D,
    bundle_id: &str,
) -> Result<(), String> {
    if !driver
        .frontmost_bundle_id()
        .is_some_and(|front| front.eq_ignore_ascii_case(bundle_id))
    {
        driver.open_application(bundle_id)?;
    }
    Ok(())
}

fn legacy_submit_agent_input<D: HostOsDriver + ?Sized>(
    driver: &D,
    adapter: &str,
    prompt: Option<&str>,
) -> Result<(), String> {
    ensure_frontmost_application(
        driver,
        bundle_id_for_adapter(adapter).ok_or("blocked:unsupported_agent_adapter")?,
    )?;
    let submit_modifiers = submit_modifiers_for_adapter(adapter);
    if let Some(prompt) = prompt {
        let snapshot = driver.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
        let written = driver.write_clipboard_plain_text_checked(prompt)?;
        let command = vec!["command".to_owned()];
        let result = driver
            .post_key_shortcut(KEY_CODE_V, &command, true)
            .and_then(|()| driver.post_key_shortcut(KEY_CODE_V, &command, false))
            .and_then(|()| driver.post_key_shortcut(KEY_CODE_RETURN, &submit_modifiers, true))
            .and_then(|()| driver.post_key_shortcut(KEY_CODE_RETURN, &submit_modifiers, false));
        driver.restore_clipboard(&snapshot, written);
        result
    } else {
        driver.post_key_shortcut(KEY_CODE_RETURN, &submit_modifiers, true)?;
        driver.post_key_shortcut(KEY_CODE_RETURN, &submit_modifiers, false)
    }
}

fn legacy_insert_agent_prompt<D: HostOsDriver + ?Sized>(
    driver: &D,
    adapter: &str,
    prompt: &str,
) -> Result<(), String> {
    ensure_frontmost_application(
        driver,
        bundle_id_for_adapter(adapter).ok_or("blocked:unsupported_agent_adapter")?,
    )?;
    let snapshot = driver.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
    let written = driver.write_clipboard_plain_text_checked(prompt)?;
    let modifiers = vec!["command".to_owned()];
    let result = driver
        .post_key_shortcut(KEY_CODE_V, &modifiers, true)
        .and_then(|()| driver.post_key_shortcut(KEY_CODE_V, &modifiers, false));
    driver.restore_clipboard(&snapshot, written);
    result
}

#[cfg(test)]
mod serialized_effect_tests;

mod commands;
pub use commands::*;

mod receipt;
pub use receipt::*;

mod clipboard;
use clipboard::*;

mod system;
pub use system::*;

mod recording;
pub use recording::*;
