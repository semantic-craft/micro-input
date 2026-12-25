use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ACCESSIBILITY_SETTINGS_EXTENSION_URL: &str =
    "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_Accessibility";
pub const ACCESSIBILITY_SETTINGS_LEGACY_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

pub const AX_TRUSTED_CHECK_OPTION_PROMPT_FALLBACK: &str = "AXTrustedCheckOptionPrompt";
pub const AX_TRUSTED_CHECK_OPTION_TARGET_BUNDLE_ID_FALLBACK: &str =
    "AXTrustedCheckOptionTargetBundleIdentifier";
pub const AX_TRUSTED_CHECK_TARGET_ALL_APPLICATIONS_FALLBACK: &str = "*";

pub const MACOS_PERM_PROBE_SCHEMA_V1: &str = "macos-perm-probe-v1";

/// Four-state Accessibility / `System & App Protection Override` evaluation for global AX
/// and event-posting applications on macOS 27.3+.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessibilityTrustState {
    Granted,
    NeedsRestart,
    Limited,
    Denied,
}

impl AccessibilityTrustState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::NeedsRestart => "needs_restart",
            Self::Limited => "limited",
            Self::Denied => "denied",
        }
    }

    pub const fn is_granted(self) -> bool {
        matches!(self, Self::Granted)
    }
}

impl std::fmt::Display for AccessibilityTrustState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MacOsProductVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl MacOsProductVersion {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub const fn is_27_3_or_newer(self) -> bool {
        is_macos_27_3_or_newer(self.major, self.minor)
    }
}

pub const fn is_macos_27_3_or_newer(os_major: u32, os_minor: u32) -> bool {
    os_major > 27 || (os_major == 27 && os_minor >= 3)
}

/// Parses a `kern.osproductversion` string such as `"26.4"`, `"27.0"`, or `"27.3.1"`.
pub fn parse_macos_product_version(raw: &str) -> Option<MacOsProductVersion> {
    let trimmed = raw.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = match parts.next() {
        Some(part) => part.parse::<u32>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(MacOsProductVersion {
        major,
        minor,
        patch,
    })
}

/// Evaluates the canonical four-state Accessibility / `System & App Protection Override`
/// trust state across macOS releases:
///
/// - `!process_trusted` -> `Denied`
/// - `os >= 27.3`:
///   - `all_apps_trusted != Some(true)` -> `Limited` (partial `Choose Apps` scope or unverified)
///   - `!post_event_trusted` -> `NeedsRestart` (full override granted in TCC; process must restart
///     for `CGPreflightPostEventAccess()` cache to refresh)
///   - otherwise -> `Granted`
/// - `os < 27.3` -> `Granted`
pub const fn evaluate_accessibility_trust_state(
    os_major: u32,
    os_minor: u32,
    process_trusted: bool,
    all_apps_trusted: Option<bool>,
    post_event_trusted: bool,
) -> AccessibilityTrustState {
    if !process_trusted {
        return AccessibilityTrustState::Denied;
    }
    if is_macos_27_3_or_newer(os_major, os_minor) {
        match all_apps_trusted {
            Some(true) => {
                if post_event_trusted {
                    AccessibilityTrustState::Granted
                } else {
                    AccessibilityTrustState::NeedsRestart
                }
            }
            Some(false) | None => AccessibilityTrustState::Limited,
        }
    } else {
        AccessibilityTrustState::Granted
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessibilityTrustSnapshot {
    pub os_version: Option<MacOsProductVersion>,
    pub state: AccessibilityTrustState,
    pub process_trusted: bool,
    pub all_apps_trusted: Option<bool>,
    pub post_event_trusted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacosPermProbeReport {
    pub schema: String,
    pub bundle_id: Option<String>,
    pub ax_state: AccessibilityTrustState,
    pub process_trusted: bool,
    pub all_apps_trusted: bool,
    pub post_event_trusted: bool,
    pub screen_recording: bool,
    pub input_monitoring: bool,
}

pub fn open_accessibility_settings_with_runner(
    mut run_open: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    match run_open(ACCESSIBILITY_SETTINGS_EXTENSION_URL) {
        Ok(()) => Ok(()),
        Err(_primary_err) => run_open(ACCESSIBILITY_SETTINGS_LEGACY_URL),
    }
}

pub fn parse_macos_perm_probe_args(args: &[String]) -> Result<Option<(PathBuf, bool)>, String> {
    let mut probe_path: Option<PathBuf> = None;
    let mut prompt = false;
    let mut idx = 0usize;
    while idx < args.len() {
        let arg = args[idx].as_str();
        if arg == "--macos-perm-probe" {
            idx += 1;
            let val = args
                .get(idx)
                .ok_or_else(|| "missing value for --macos-perm-probe".to_string())?;
            if val.trim().is_empty() {
                return Err("value for --macos-perm-probe must not be empty".to_string());
            }
            probe_path = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--macos-perm-probe=") {
            if val.trim().is_empty() {
                return Err("value for --macos-perm-probe must not be empty".to_string());
            }
            probe_path = Some(PathBuf::from(val));
        } else if arg == "--prompt" {
            prompt = true;
        }
        idx += 1;
    }
    Ok(probe_path.map(|path| (path, prompt)))
}

pub fn write_macos_perm_probe_report_atomic(
    path: &Path,
    report: &MacosPermProbeReport,
) -> io::Result<()> {
    let mut payload = serde_json::to_vec(report)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    payload.push(b'\n');

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("probe.json");
    let tmp_path = parent.join(format!(".{file_name}.{pid}.{nanos}.tmp"));

    let write_res = (|| -> io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_path)?;
        file.write_all(&payload)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp_path, path)
    })();

    if write_res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    write_res
}

pub fn maybe_handle_macos_perm_probe_cli(
    args: &[String],
    fallback_bundle_id: Option<&str>,
) -> Option<i32> {
    match parse_macos_perm_probe_args(args) {
        Ok(None) => None,
        Ok(Some((output_path, prompt))) => {
            let report =
                collect_macos_perm_probe_report(fallback_bundle_id.map(ToOwned::to_owned), prompt);
            match write_macos_perm_probe_report_atomic(&output_path, &report) {
                Ok(()) => Some(0),
                Err(err) => {
                    eprintln!(
                        "macos-perm-probe failed to write {}: {err}",
                        output_path.display()
                    );
                    Some(1)
                }
            }
        }
        Err(err) => {
            eprintln!("macos-perm-probe argument error: {err}");
            Some(2)
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) type CFTypeRef = *const std::ffi::c_void;
#[cfg(target_os = "macos")]
pub(crate) type CFStringRef = *const std::ffi::c_void;
#[cfg(target_os = "macos")]
pub(crate) type CFDictionaryRef = *const std::ffi::c_void;
#[cfg(target_os = "macos")]
pub(crate) type CFIndex = isize;

#[cfg(target_os = "macos")]
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
#[cfg(target_os = "macos")]
const K_IOHID_REQUEST_TYPE_LISTEN_EVENT: u32 = 1;
#[cfg(target_os = "macos")]
const K_IOHID_ACCESS_TYPE_GRANTED: u32 = 0;

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    static kCFBooleanFalse: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        num_bytes: CFIndex,
        encoding: u32,
        is_external_representation: u8,
    ) -> CFStringRef;
    fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: u32) -> CFIndex;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut std::ffi::c_char,
        buffer_size: CFIndex,
        encoding: u32,
    ) -> u8;
    fn CFStringGetTypeID() -> usize;
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        num_values: CFIndex,
        key_call_backs: CFTypeRef,
        value_call_backs: CFTypeRef,
    ) -> CFDictionaryRef;
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFBundleGetMainBundle() -> CFTypeRef;
    fn CFBundleGetIdentifier(bundle: CFTypeRef) -> CFStringRef;
}

#[cfg(target_os = "macos")]
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
}

#[cfg(target_os = "macos")]
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request_type: u32) -> u32;
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn cf_string_from_str(s: &str) -> CFStringRef {
    CFStringCreateWithBytes(
        std::ptr::null(),
        s.as_ptr(),
        s.len() as CFIndex,
        K_CF_STRING_ENCODING_UTF8,
        0,
    )
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn cf_string_to_rust_string(cf_str: CFStringRef) -> Option<String> {
    if cf_str.is_null() || CFGetTypeID(cf_str) != CFStringGetTypeID() {
        return None;
    }
    let mut stack_buf = [0u8; 512];
    if CFStringGetCString(
        cf_str,
        stack_buf.as_mut_ptr().cast(),
        stack_buf.len() as CFIndex,
        K_CF_STRING_ENCODING_UTF8,
    ) != 0
    {
        let end = stack_buf.iter().position(|&b| b == 0)?;
        return std::str::from_utf8(&stack_buf[..end])
            .ok()
            .map(str::to_owned);
    }
    let len = CFStringGetLength(cf_str);
    if len < 0 {
        return None;
    }
    let max_bytes =
        CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8).checked_add(1)?;
    if max_bytes <= 0 || max_bytes > 65_536 {
        return None;
    }
    let mut heap_buf = vec![0u8; max_bytes as usize];
    if CFStringGetCString(
        cf_str,
        heap_buf.as_mut_ptr().cast(),
        max_bytes,
        K_CF_STRING_ENCODING_UTF8,
    ) == 0
    {
        return None;
    }
    let end = heap_buf.iter().position(|&b| b == 0)?;
    std::str::from_utf8(&heap_buf[..end])
        .ok()
        .map(str::to_owned)
}

/// Resolves an `ApplicationServices` `CFStringRef` global symbol via `libc::dlsym(RTLD_DEFAULT, ...)`
/// and returns a +1 retained `CFStringRef`, falling back to `cf_string_from_str(fallback)` when
/// the symbol is absent on older macOS versions.
#[cfg(target_os = "macos")]
pub(crate) unsafe fn resolve_cf_string_symbol_or_fallback(
    symbol: &std::ffi::CStr,
    fallback: &str,
) -> CFStringRef {
    let mut sym_ptr = libc::dlsym(libc::RTLD_DEFAULT, symbol.as_ptr());
    if sym_ptr.is_null() {
        let handle = libc::dlopen(
            c"/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices"
                .as_ptr(),
            libc::RTLD_LAZY | libc::RTLD_LOCAL,
        );
        if !handle.is_null() {
            sym_ptr = libc::dlsym(handle, symbol.as_ptr());
        }
    }
    if !sym_ptr.is_null() {
        let cf_ref = *(sym_ptr as *const CFStringRef);
        if !cf_ref.is_null() && CFGetTypeID(cf_ref) == CFStringGetTypeID() {
            return CFRetain(cf_ref) as CFStringRef;
        }
    }
    cf_string_from_str(fallback)
}

#[cfg(target_os = "macos")]
struct ResolvedAxOptionSymbols {
    prompt_key: usize,
    target_bundle_id_key: usize,
    target_all_apps_value: usize,
}

#[cfg(target_os = "macos")]
fn resolved_ax_option_symbols() -> Option<&'static ResolvedAxOptionSymbols> {
    static SYMBOLS: std::sync::OnceLock<Option<ResolvedAxOptionSymbols>> =
        std::sync::OnceLock::new();
    SYMBOLS
        .get_or_init(|| unsafe {
            let prompt_key = resolve_cf_string_symbol_or_fallback(
                c"kAXTrustedCheckOptionPrompt",
                AX_TRUSTED_CHECK_OPTION_PROMPT_FALLBACK,
            );
            let target_bundle_id_key = resolve_cf_string_symbol_or_fallback(
                c"kAXTrustedCheckOptionTargetBundleIdentifier",
                AX_TRUSTED_CHECK_OPTION_TARGET_BUNDLE_ID_FALLBACK,
            );
            let target_all_apps_value = resolve_cf_string_symbol_or_fallback(
                c"kAXTrustedCheckTargetAllApplications",
                AX_TRUSTED_CHECK_TARGET_ALL_APPLICATIONS_FALLBACK,
            );
            if prompt_key.is_null()
                || target_bundle_id_key.is_null()
                || target_all_apps_value.is_null()
            {
                if !prompt_key.is_null() {
                    CFRelease(prompt_key);
                }
                if !target_bundle_id_key.is_null() {
                    CFRelease(target_bundle_id_key);
                }
                if !target_all_apps_value.is_null() {
                    CFRelease(target_all_apps_value);
                }
                None
            } else {
                Some(ResolvedAxOptionSymbols {
                    prompt_key: prompt_key as usize,
                    target_bundle_id_key: target_bundle_id_key as usize,
                    target_all_apps_value: target_all_apps_value as usize,
                })
            }
        })
        .as_ref()
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn with_accessibility_trust_options<R>(
    prompt: bool,
    include_all_apps_target: bool,
    f: impl FnOnce(CFDictionaryRef) -> R,
) -> Option<R> {
    let symbols = resolved_ax_option_symbols()?;
    let prompt_val = if prompt {
        kCFBooleanTrue
    } else {
        kCFBooleanFalse
    };
    let (keys, values, count): ([CFTypeRef; 2], [CFTypeRef; 2], CFIndex) =
        if include_all_apps_target {
            (
                [
                    symbols.prompt_key as CFTypeRef,
                    symbols.target_bundle_id_key as CFTypeRef,
                ],
                [prompt_val, symbols.target_all_apps_value as CFTypeRef],
                2,
            )
        } else {
            (
                [symbols.prompt_key as CFTypeRef, std::ptr::null()],
                [prompt_val, std::ptr::null()],
                1,
            )
        };
    let dict = CFDictionaryCreate(
        std::ptr::null(),
        keys.as_ptr(),
        values.as_ptr(),
        count,
        (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
        (&raw const kCFTypeDictionaryValueCallBacks).cast(),
    );
    if dict.is_null() {
        return None;
    }
    let out = f(dict);
    CFRelease(dict);
    Some(out)
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn with_accessibility_prompt_options_for_os<R>(
    os_major: u32,
    os_minor: u32,
    prompt: bool,
    f: impl FnOnce(CFDictionaryRef) -> R,
) -> Option<R> {
    with_accessibility_trust_options(prompt, is_macos_27_3_or_newer(os_major, os_minor), f)
}

#[cfg(target_os = "macos")]
pub(crate) unsafe fn with_accessibility_prompt_options<R>(
    prompt: bool,
    f: impl FnOnce(CFDictionaryRef) -> R,
) -> Option<R> {
    let (major, minor) = current_macos_product_version().map_or((0, 0), |v| (v.major, v.minor));
    with_accessibility_prompt_options_for_os(major, minor, prompt, f)
}

#[cfg(target_os = "macos")]
fn query_kern_osproductversion() -> Option<MacOsProductVersion> {
    let mut buf = [0u8; 64];
    let mut len = buf.len();
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || len == 0 {
        return None;
    }
    let slice = &buf[..len.min(buf.len())];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let raw = std::str::from_utf8(&slice[..end]).ok()?;
    parse_macos_product_version(raw)
}

pub fn current_macos_product_version() -> Option<MacOsProductVersion> {
    #[cfg(target_os = "macos")]
    {
        static VERSION: std::sync::OnceLock<Option<MacOsProductVersion>> =
            std::sync::OnceLock::new();
        *VERSION.get_or_init(query_kern_osproductversion)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub fn current_macos_is_27_3_or_newer() -> bool {
    current_macos_product_version().is_some_and(MacOsProductVersion::is_27_3_or_newer)
}

pub fn preflight_post_event_access() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { CGPreflightPostEventAccess() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn preflight_screen_capture_access() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { CGPreflightScreenCaptureAccess() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn preflight_input_monitoring_access() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe {
            IOHIDCheckAccess(K_IOHID_REQUEST_TYPE_LISTEN_EVENT) == K_IOHID_ACCESS_TYPE_GRANTED
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn current_main_bundle_identifier() -> Option<String> {
    #[cfg(target_os = "macos")]
    unsafe {
        let bundle = CFBundleGetMainBundle();
        if bundle.is_null() {
            return None;
        }
        let ident = CFBundleGetIdentifier(bundle);
        cf_string_to_rust_string(ident)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Pre-warms `System & App Protection Override -> + -> Recently Requested` on macOS 27.3+
/// (or triggers the classic Accessibility prompt on macOS < 27.3).
pub fn register_accessibility_in_recently_requested() -> bool {
    #[cfg(target_os = "macos")]
    unsafe {
        with_accessibility_prompt_options(true, |options| AXIsProcessTrustedWithOptions(options))
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn query_accessibility_trust_snapshot() -> AccessibilityTrustSnapshot {
    #[cfg(target_os = "macos")]
    unsafe {
        let os_version = current_macos_product_version();
        let (os_major, os_minor) = os_version.map_or((0, 0), |v| (v.major, v.minor));
        let process_trusted = AXIsProcessTrusted();
        let all_apps_trusted = if is_macos_27_3_or_newer(os_major, os_minor) {
            if process_trusted {
                with_accessibility_trust_options(false, true, |options| {
                    AXIsProcessTrustedWithOptions(options)
                })
            } else {
                Some(false)
            }
        } else {
            None
        };
        let post_event_trusted = CGPreflightPostEventAccess();
        let state = evaluate_accessibility_trust_state(
            os_major,
            os_minor,
            process_trusted,
            all_apps_trusted,
            post_event_trusted,
        );
        AccessibilityTrustSnapshot {
            os_version,
            state,
            process_trusted,
            all_apps_trusted,
            post_event_trusted,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        AccessibilityTrustSnapshot {
            os_version: None,
            state: AccessibilityTrustState::Denied,
            process_trusted: false,
            all_apps_trusted: None,
            post_event_trusted: false,
        }
    }
}

pub fn current_accessibility_trust_state() -> AccessibilityTrustState {
    query_accessibility_trust_snapshot().state
}

pub fn is_process_accessibility_trusted() -> bool {
    current_accessibility_trust_state().is_granted()
}

pub fn collect_macos_perm_probe_report(
    bundle_id: Option<String>,
    prompt: bool,
) -> MacosPermProbeReport {
    if prompt {
        let _ = register_accessibility_in_recently_requested();
    }
    let snapshot = query_accessibility_trust_snapshot();
    let resolved_bundle_id = bundle_id.or_else(current_main_bundle_identifier);
    MacosPermProbeReport {
        schema: MACOS_PERM_PROBE_SCHEMA_V1.to_string(),
        bundle_id: resolved_bundle_id,
        ax_state: snapshot.state,
        process_trusted: snapshot.process_trusted,
        all_apps_trusted: snapshot
            .all_apps_trusted
            .unwrap_or(snapshot.process_trusted),
        post_event_trusted: snapshot.post_event_trusted,
        screen_recording: preflight_screen_capture_access(),
        input_monitoring: preflight_input_monitoring_access(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_state_strings_and_json_match_canonical_contract() {
        assert_eq!(AccessibilityTrustState::Granted.as_str(), "granted");
        assert_eq!(
            AccessibilityTrustState::NeedsRestart.as_str(),
            "needs_restart"
        );
        assert_eq!(AccessibilityTrustState::Limited.as_str(), "limited");
        assert_eq!(AccessibilityTrustState::Denied.as_str(), "denied");

        assert!(AccessibilityTrustState::Granted.is_granted());
        assert!(!AccessibilityTrustState::NeedsRestart.is_granted());
        assert!(!AccessibilityTrustState::Limited.is_granted());
        assert!(!AccessibilityTrustState::Denied.is_granted());

        assert_eq!(
            serde_json::to_string(&AccessibilityTrustState::NeedsRestart).unwrap(),
            "\"needs_restart\""
        );
        assert_eq!(
            serde_json::from_str::<AccessibilityTrustState>("\"limited\"").unwrap(),
            AccessibilityTrustState::Limited
        );
    }

    #[test]
    fn parse_macos_product_version_handles_two_and_three_part_versions_and_rejects_invalid() {
        assert_eq!(
            parse_macos_product_version("26.4"),
            Some(MacOsProductVersion::new(26, 4, 0))
        );
        assert_eq!(
            parse_macos_product_version("27.0"),
            Some(MacOsProductVersion::new(27, 0, 0))
        );
        assert_eq!(
            parse_macos_product_version("27.2.9"),
            Some(MacOsProductVersion::new(27, 2, 9))
        );
        assert_eq!(
            parse_macos_product_version("27.3.1\0"),
            Some(MacOsProductVersion::new(27, 3, 1))
        );
        assert_eq!(
            parse_macos_product_version("  27.3  \n"),
            Some(MacOsProductVersion::new(27, 3, 0))
        );

        assert!(!MacOsProductVersion::new(26, 9, 0).is_27_3_or_newer());
        assert!(!MacOsProductVersion::new(27, 0, 0).is_27_3_or_newer());
        assert!(!MacOsProductVersion::new(27, 2, 5).is_27_3_or_newer());
        assert!(MacOsProductVersion::new(27, 3, 0).is_27_3_or_newer());
        assert!(MacOsProductVersion::new(27, 3, 1).is_27_3_or_newer());
        assert!(MacOsProductVersion::new(28, 0, 0).is_27_3_or_newer());

        for invalid in ["", "27", "27.3.1.4", "27.x", "abc.def", "-1.0", "27..3"] {
            assert_eq!(
                parse_macos_product_version(invalid),
                None,
                "expected None for {invalid:?}"
            );
        }
    }

    #[test]
    fn evaluate_accessibility_trust_state_across_macos_26_x_and_27_0_to_27_2() {
        for (major, minor) in [(15, 5), (26, 0), (26, 4), (27, 0), (27, 1), (27, 2)] {
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, false, None, false),
                AccessibilityTrustState::Denied
            );
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, false, Some(true), true),
                AccessibilityTrustState::Denied
            );
            // Pre-27.3 only gates on process_trusted.
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, None, false),
                AccessibilityTrustState::Granted
            );
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, Some(false), false),
                AccessibilityTrustState::Granted
            );
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, Some(true), true),
                AccessibilityTrustState::Granted
            );
        }
    }

    #[test]
    fn evaluate_accessibility_trust_state_enforces_four_state_contract_on_macos_27_3_plus() {
        for (major, minor) in [(27, 3), (27, 4), (28, 0), (28, 2)] {
            // 1. Not trusted at all -> Denied
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, false, None, false),
                AccessibilityTrustState::Denied
            );
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, false, Some(true), true),
                AccessibilityTrustState::Denied
            );

            // 2. Partial per-app "Choose Apps" grant (or missing all-apps confirmation) -> Limited
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, Some(false), false),
                AccessibilityTrustState::Limited
            );
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, Some(false), true),
                AccessibilityTrustState::Limited
            );
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, None, true),
                AccessibilityTrustState::Limited
            );

            // 3. Full "Override System Protections" granted while PID was already running
            //    (CGPreflightPostEventAccess still cached false) -> NeedsRestart
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, Some(true), false),
                AccessibilityTrustState::NeedsRestart
            );

            // 4. Full override granted AND post-event preflight active -> Granted
            assert_eq!(
                evaluate_accessibility_trust_state(major, minor, true, Some(true), true),
                AccessibilityTrustState::Granted
            );
        }
    }

    #[test]
    fn open_accessibility_settings_tries_extension_url_then_falls_back_to_legacy_url() {
        let mut seen = Vec::new();
        let ok_res = open_accessibility_settings_with_runner(|url| {
            seen.push(url.to_string());
            Ok(())
        });
        assert!(ok_res.is_ok());
        assert_eq!(seen, vec![ACCESSIBILITY_SETTINGS_EXTENSION_URL]);

        let mut fallback_seen = Vec::new();
        let fallback_res = open_accessibility_settings_with_runner(|url| {
            fallback_seen.push(url.to_string());
            if url == ACCESSIBILITY_SETTINGS_EXTENSION_URL {
                Err("extension deep link unavailable".to_string())
            } else {
                Ok(())
            }
        });
        assert!(fallback_res.is_ok());
        assert_eq!(
            fallback_seen,
            vec![
                ACCESSIBILITY_SETTINGS_EXTENSION_URL,
                ACCESSIBILITY_SETTINGS_LEGACY_URL,
            ]
        );

        let both_fail =
            open_accessibility_settings_with_runner(|url| Err(format!("failed: {url}")));
        assert!(both_fail.is_err());
        assert!(both_fail
            .unwrap_err()
            .contains(ACCESSIBILITY_SETTINGS_LEGACY_URL));
    }

    #[test]
    fn parse_and_write_macos_perm_probe_report_roundtrips_v1_schema() {
        assert_eq!(parse_macos_perm_probe_args(&[]).unwrap(), None);
        assert_eq!(
            parse_macos_perm_probe_args(&["--macos-perm-probe".into(), "/var/tmp/out.json".into()])
                .unwrap(),
            Some((PathBuf::from("/var/tmp/out.json"), false))
        );
        assert_eq!(
            parse_macos_perm_probe_args(&[
                "--prompt".into(),
                "--macos-perm-probe=/var/tmp/out2.json".into(),
            ])
            .unwrap(),
            Some((PathBuf::from("/var/tmp/out2.json"), true))
        );
        assert!(parse_macos_perm_probe_args(&["--macos-perm-probe".into()]).is_err());
        assert!(parse_macos_perm_probe_args(&["--macos-perm-probe=".into()]).is_err());

        let dir = tempfile::tempdir().unwrap();
        let out_path = dir.path().join("probe.json");
        let report = MacosPermProbeReport {
            schema: MACOS_PERM_PROBE_SCHEMA_V1.to_string(),
            bundle_id: Some("craft.semantic.micro-input.dev".to_string()),
            ax_state: AccessibilityTrustState::NeedsRestart,
            process_trusted: true,
            all_apps_trusted: true,
            post_event_trusted: false,
            screen_recording: false,
            input_monitoring: true,
        };
        write_macos_perm_probe_report_atomic(&out_path, &report).unwrap();
        let raw = std::fs::read_to_string(&out_path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["schema"], "macos-perm-probe-v1");
        assert_eq!(value["bundle_id"], "craft.semantic.micro-input.dev");
        assert_eq!(value["ax_state"], "needs_restart");
        assert_eq!(value["process_trusted"], true);
        assert_eq!(value["all_apps_trusted"], true);
        assert_eq!(value["post_event_trusted"], false);
        assert_eq!(value["screen_recording"], false);
        assert_eq!(value["input_monitoring"], true);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_runtime_sysctl_version_and_dlsym_symbols_resolve_cleanly() {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFDictionaryGetCount(the_dict: CFDictionaryRef) -> CFIndex;
            fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
        }

        let ver = current_macos_product_version().expect("kern.osproductversion must parse");
        assert!(ver.major >= 14, "unexpected macOS major version: {ver:?}");

        unsafe {
            let prompt_cf = resolve_cf_string_symbol_or_fallback(
                c"kAXTrustedCheckOptionPrompt",
                AX_TRUSTED_CHECK_OPTION_PROMPT_FALLBACK,
            );
            assert_eq!(
                cf_string_to_rust_string(prompt_cf).as_deref(),
                Some("AXTrustedCheckOptionPrompt")
            );
            CFRelease(prompt_cf);

            let target_cf = resolve_cf_string_symbol_or_fallback(
                c"kAXTrustedCheckOptionTargetBundleIdentifier",
                AX_TRUSTED_CHECK_OPTION_TARGET_BUNDLE_ID_FALLBACK,
            );
            assert_eq!(
                cf_string_to_rust_string(target_cf).as_deref(),
                Some("AXTrustedCheckOptionTargetBundleIdentifier")
            );
            CFRelease(target_cf);

            let all_apps_cf = resolve_cf_string_symbol_or_fallback(
                c"kAXTrustedCheckTargetAllApplications",
                AX_TRUSTED_CHECK_TARGET_ALL_APPLICATIONS_FALLBACK,
            );
            assert_eq!(cf_string_to_rust_string(all_apps_cf).as_deref(), Some("*"));
            CFRelease(all_apps_cf);

            let fallback_cf = resolve_cf_string_symbol_or_fallback(
                c"kAXTrustedCheckMissingSymbolForUnitTest",
                "custom-fallback-value",
            );
            assert_eq!(
                cf_string_to_rust_string(fallback_cf).as_deref(),
                Some("custom-fallback-value")
            );
            CFRelease(fallback_cf);

            // Pre-27.3 options dictionary has 1 entry (prompt only).
            let pre_27_3 = with_accessibility_prompt_options_for_os(26, 4, false, |dict| {
                let count = CFDictionaryGetCount(dict);
                let key = cf_string_from_str("AXTrustedCheckOptionPrompt");
                let val = CFDictionaryGetValue(dict, key);
                CFRelease(key);
                (count, val == kCFBooleanFalse)
            });
            assert_eq!(pre_27_3, Some((1, true)));

            // macOS 27.3+ options dictionary has 2 entries (prompt + target all apps "*").
            let post_27_3 = with_accessibility_prompt_options_for_os(27, 3, true, |dict| {
                let count = CFDictionaryGetCount(dict);
                let prompt_key = cf_string_from_str("AXTrustedCheckOptionPrompt");
                let target_key = cf_string_from_str("AXTrustedCheckOptionTargetBundleIdentifier");
                let prompt_val = CFDictionaryGetValue(dict, prompt_key);
                let target_val = CFDictionaryGetValue(dict, target_key);
                let target_str = cf_string_to_rust_string(target_val);
                CFRelease(prompt_key);
                CFRelease(target_key);
                (count, prompt_val == kCFBooleanTrue, target_str)
            });
            assert_eq!(post_27_3, Some((2, true, Some("*".to_string()))));
        }

        // Non-prompting live snapshot must be internally consistent with 4-state evaluator.
        let snap = query_accessibility_trust_snapshot();
        assert_eq!(
            snap.state,
            evaluate_accessibility_trust_state(
                ver.major,
                ver.minor,
                snap.process_trusted,
                snap.all_apps_trusted,
                snap.post_event_trusted,
            )
        );
    }
}
