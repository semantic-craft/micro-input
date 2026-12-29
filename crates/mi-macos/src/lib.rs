mod system {
    pub mod accessibility_trust;
    pub mod app_cache;
    pub mod diagnostics;
    pub mod instance_lock;
    pub mod private_fs;
}
pub use system::{accessibility_trust, app_cache, diagnostics, instance_lock, private_fs};
mod ui {
    pub mod passive_panel;
    pub mod status_item;
}
pub use ui::{passive_panel, status_item};
pub mod antigravity_ax_labels;
pub mod ax_catalog;
pub mod codex_sessions;
pub mod executor;
pub mod managed_controls;
pub mod native_ax;
mod navigation;
pub mod perf;
mod platform;
#[cfg(target_os = "macos")]
pub(crate) mod rex;
#[cfg(feature = "qa-runner")]
pub mod scenarios;
pub mod session_navigation;

pub use accessibility_trust::{
    collect_macos_perm_probe_report, current_accessibility_trust_state,
    current_macos_is_27_3_or_newer, current_macos_product_version,
    evaluate_accessibility_trust_state, is_macos_27_3_or_newer, is_process_accessibility_trusted,
    maybe_handle_macos_perm_probe_cli, open_accessibility_settings_with_runner,
    parse_macos_perm_probe_args, parse_macos_product_version, preflight_input_monitoring_access,
    preflight_post_event_access, preflight_screen_capture_access,
    query_accessibility_trust_snapshot, register_accessibility_in_recently_requested,
    write_macos_perm_probe_report_atomic, AccessibilityTrustSnapshot, AccessibilityTrustState,
    MacOsProductVersion, MacosPermProbeReport, ACCESSIBILITY_SETTINGS_EXTENSION_URL,
    ACCESSIBILITY_SETTINGS_LEGACY_URL, MACOS_PERM_PROBE_SCHEMA_V1,
};
pub use app_cache::{AppBundleCache, AppBundleInfo, OTHER_APPS_WILDCARD_BUNDLE_ID};
pub use ax_catalog::ManagedAdapter;
pub use codex_sessions::{
    apply_codex_window_signals, build_codex_thread_deeplink, extract_codex_thread_from_url,
    observe_codex_threads, read_codex_thread_fingerprint, resolve_active_codex_thread_deeplink,
    verify_codex_window_readback, CodexLiveWindowSignals, CodexObservationCache,
    CodexObservedStatus, CodexThreadFingerprint, CodexThreadObservation, CodexWalEvent,
    CodexWalWaker, CodexWalWatcher, CodexWindowSnapshot,
};
pub use diagnostics::{write_private_json, DiagnosticRedactor};
pub use executor::{
    is_bundle_frontmost, is_bundle_running, redact_home_path, submit_modifiers_for_adapter,
    ClipboardItemSnapshot, ClipboardSnapshot, DialScrollRequest, DictationOrigin, DictationSource,
    EventMaskError, HeldInputId, HostActionReceipt, HostLease, HostOsDriver,
    LiveHostActionExecutor, MacOsSystemDriver, MouseButtonKind, RecordedOsEvent, RecordingOsDriver,
    SafeEventMask, SimulatedHostActionExecutor, CG_EVENT_MASK_FOR_ALL_EVENTS,
    CG_EVENT_TYPE_MOUSE_MOVED,
};
pub use instance_lock::DocumentInstanceLock;
pub use managed_controls::provider::ManagedAxProvider;
pub use managed_controls::{
    AntigravitySidebarGrouping, CaptureScope, CodexReasoningAction, CodexSidebarView,
    ContainerIdentity, ModelPickerConfirmResult, SidebarStepDirection, SubagentOpenResult,
    WindowActivationPolicy,
};
pub use native_ax::{observe_codex_live_window_signals, observe_codex_window_state};
pub use passive_panel::{
    PassivePanelFrameSpec, PassivePanelRole, PassivePanelStyleSpec, ScreenGeometry, ScreenPoint,
    ScreenRect, ScreenSize,
};
pub use private_fs::{
    ensure_private_dir, open_private_file, open_verified_readonly_file,
    verify_existing_private_dir, PrivateDirError, PrivateOpenMode,
};
#[cfg(feature = "qa-runner")]
pub use scenarios::{
    run_config_write_scenario, run_diagnostic_export_scenario, run_host_execution_scenario,
    run_lighting_control_scenario, ScenarioResultSummary,
};
pub use session_navigation::{
    codex_process_id, default_codex_home, navigate_codex_session,
    observe_antigravity_sidebar_conversations, observe_codex_threads_live,
    SidebarConversationObservation, SidebarRowVisualState,
};
pub use status_item::{
    PresetFileEnvelope, StatusIconPrimitive, StatusItemIconSpec, StatusItemSnapshot,
    MAX_PRESET_FILE_BYTES,
};

#[cfg(unix)]
pub fn regular_file_nofollow_open_flags() -> i32 {
    libc::O_NOFOLLOW | libc::O_NONBLOCK
}

#[cfg(not(unix))]
pub fn regular_file_nofollow_open_flags() -> i32 {
    0
}

#[cfg(unix)]
pub fn is_process_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(unix))]
pub fn is_process_alive(pid: i32) -> bool {
    pid > 0
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

#[cfg(unix)]
pub fn local_year_for_epoch_secs(epoch_secs: i64) -> Option<i32> {
    let t = epoch_secs as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ptr = unsafe { libc::localtime_r(&t, &mut tm) };
    if ptr.is_null() {
        return None;
    }
    Some(tm.tm_year + 1900)
}

#[cfg(not(unix))]
pub fn local_year_for_epoch_secs(epoch_secs: i64) -> Option<i32> {
    let z = epoch_secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    Some((y + i64::from(m <= 2)) as i32)
}

#[cfg(unix)]
pub fn local_civil_to_epoch_ms(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    min: u32,
    sec: u32,
    millis: u32,
) -> Option<u64> {
    if !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || min > 59
        || sec > 59
        || millis > 999
    {
        return None;
    }
    static MKTIME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = MKTIME_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = year.checked_sub(1900)?;
    tm.tm_mon = (month as i32) - 1;
    tm.tm_mday = day as i32;
    tm.tm_hour = hour as i32;
    tm.tm_min = min as i32;
    tm.tm_sec = sec as i32;
    tm.tm_isdst = -1;
    let epoch_secs = unsafe { libc::mktime(&mut tm) };
    if epoch_secs < 0 {
        return None;
    }
    (epoch_secs as u64)
        .checked_mul(1000)?
        .checked_add(u64::from(millis))
}

#[cfg(not(unix))]
pub fn local_civil_to_epoch_ms(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    min: u32,
    sec: u32,
    millis: u32,
) -> Option<u64> {
    if !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || min > 59
        || sec > 59
        || millis > 999
    {
        return None;
    }
    let mut y = i64::from(year);
    let m = i64::from(month);
    let d = i64::from(day);
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = (if m > 2 { m - 3 } else { m + 9 }) as u64;
    let doy = (153 * mp + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    let secs = days * 86_400 + i64::from(hour) * 3600 + i64::from(min) * 60 + i64::from(sec);
    if secs < 0 {
        return None;
    }
    (secs as u64)
        .checked_mul(1000)?
        .checked_add(u64::from(millis))
}

#[cfg(test)]
mod local_time_tests {
    use super::*;

    #[test]
    fn local_civil_to_epoch_ms_rejects_invalid_dates_and_roundtrips_year() {
        assert!(local_civil_to_epoch_ms(2025, 2, 29, 12, 0, 0, 0).is_none());
        assert!(local_civil_to_epoch_ms(2026, 13, 1, 0, 0, 0, 0).is_none());
        let ms = local_civil_to_epoch_ms(2026, 6, 15, 12, 30, 45, 123).expect("valid date");
        assert_eq!(ms % 1000, 123);
        assert_eq!(local_year_for_epoch_secs((ms / 1000) as i64), Some(2026));
    }
}

// The formal lease replay implements the original single-window contract.
// Keep its old import path isolated until that fixture can migrate.
mod replay_compat {
    use super::{CaptureScope, DialScrollRequest, ManagedAxProvider, WindowActivationPolicy};
    use crate::managed_controls::{ManagedWindow, ManagedWindowIdentity};

    macro_rules! replay_provider {
        ($(fn $method:ident(&mut self $(, $arg:ident: $ty:ty)*) -> $result:ty;)*) => {
            pub trait ReplayProvider: Send {
                fn capture(&mut self, bundle_id: &str) -> Result<ManagedWindow, String>;
                fn process_has_exited(&self, pid: i32) -> bool;
                $(fn $method(&mut self $(, $arg: $ty)*) -> $result;)*
            }

            impl<T: ReplayProvider> ManagedAxProvider for T {
                fn capture(&mut self, bundle_id: &str, _: CaptureScope, _: WindowActivationPolicy) -> Result<ManagedWindow, String> {
                    ReplayProvider::capture(self, bundle_id)
                }

                fn process_has_exited(&self, pid: i32) -> bool {
                    ReplayProvider::process_has_exited(self, pid)
                }

                $(fn $method(&mut self $(, $arg: $ty)*) -> $result {
                    ReplayProvider::$method(self $(, $arg)*)
                })*
            }
        }
    }

    replay_provider! {
        fn retain_target(&mut self, target: &ManagedWindowIdentity) -> Result<(), String>;
        fn release_target(&mut self, target: &ManagedWindowIdentity) -> ();
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String>;
        fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
        fn focus(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
        fn scroll(&mut self, target: &ManagedWindowIdentity, request: &DialScrollRequest) -> Result<(), String>;
        fn shortcut(&mut self, target: &ManagedWindowIdentity, control: u64, key: u16, modifiers: &[String]) -> Result<(), String>;
        fn insert_text(&mut self, target: &ManagedWindowIdentity, control: u64, text: &str) -> Result<(), String>;
        fn submit(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
        fn send_window_key(&mut self, target: &ManagedWindowIdentity, key: u16, modifiers: &[String]) -> Result<(), String>;
    }
}
