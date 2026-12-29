use super::*;

#[cfg(target_os = "macos")]
type CGEventSourceRef = *mut std::ffi::c_void;
#[cfg(target_os = "macos")]
type CGEventRef = *mut std::ffi::c_void;
#[cfg(target_os = "macos")]
pub(super) type CFTypeRef = *const std::ffi::c_void;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButtonKind {
    Left,
    Right,
    Middle,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct CGRect {
    pub(super) origin: CGPoint,
    size: CGSize,
}

#[cfg(target_os = "macos")]
const K_CG_MOUSE_EVENT_CLICK_STATE: u32 = 1;
#[cfg(target_os = "macos")]
const CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
#[cfg(target_os = "macos")]
const CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
#[cfg(target_os = "macos")]
const CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
#[cfg(target_os = "macos")]
const CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
#[cfg(target_os = "macos")]
const CG_EVENT_MOUSE_MOVED: u32 = 5;
#[cfg(target_os = "macos")]
const CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
#[cfg(target_os = "macos")]
const CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
#[cfg(target_os = "macos")]
const CG_MOUSE_BUTTON_LEFT: u32 = 0;
#[cfg(target_os = "macos")]
const CG_MOUSE_BUTTON_RIGHT: u32 = 1;
#[cfg(target_os = "macos")]
const CG_MOUSE_BUTTON_CENTER: u32 = 2;

#[cfg(target_os = "macos")]
const CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE: i32 = 1;
#[cfg(target_os = "macos")]
const CG_HID_EVENT_TAP: u32 = 0;
#[cfg(target_os = "macos")]
const CG_SCROLL_EVENT_UNIT_LINE: u32 = 1;

/// CoreGraphics wildcard mask (`kCGEventMaskForAllEvents`).
pub const CG_EVENT_MASK_FOR_ALL_EVENTS: u64 = !0u64;
/// CoreGraphics mouse-moved event type (`kCGEventMouseMoved`).
pub const CG_EVENT_TYPE_MOUSE_MOVED: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventMaskError {
    Empty,
    AllEventsForbidden,
    MouseMovedForbidden,
}

impl std::fmt::Display for EventMaskError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "CGEventTap mask must not be empty"),
            Self::AllEventsForbidden => {
                write!(f, "CGEventTap wildcard all-events mask is forbidden")
            }
            Self::MouseMovedForbidden => {
                write!(
                    f,
                    "unconditional CGEventTap MouseMoved subscription is forbidden"
                )
            }
        }
    }
}

impl std::error::Error for EventMaskError {}

/// Type-level guard for `CGEventTapCreate` event masks.
///
/// Public construction statically forbids `kCGEventMaskForAllEvents` and unconditional
/// `kCGEventMouseMoved` subscriptions so background taps cannot trigger high-frequency
/// mouse-move context switch storms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SafeEventMask(u64);

impl SafeEventMask {
    pub const fn new(bits: u64) -> Result<Self, EventMaskError> {
        if bits == 0 {
            return Err(EventMaskError::Empty);
        }
        if bits == CG_EVENT_MASK_FOR_ALL_EVENTS {
            return Err(EventMaskError::AllEventsForbidden);
        }
        if (bits & (1u64 << CG_EVENT_TYPE_MOUSE_MOVED)) != 0 {
            return Err(EventMaskError::MouseMovedForbidden);
        }
        Ok(Self(bits))
    }

    pub const fn bits(self) -> u64 {
        self.0
    }
}

pub fn is_secure_event_input_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        type FnPtr = unsafe extern "C" fn() -> u8;
        static FN_PTR: std::sync::OnceLock<Option<FnPtr>> = std::sync::OnceLock::new();
        let func = *FN_PTR.get_or_init(|| unsafe {
            let sym = c"IsSecureEventInputEnabled";
            let mut ptr = libc::dlsym(libc::RTLD_DEFAULT, sym.as_ptr());
            if ptr.is_null() {
                let handle = libc::dlopen(
                    c"/System/Library/Frameworks/Carbon.framework/Carbon".as_ptr(),
                    libc::RTLD_LAZY | libc::RTLD_LOCAL,
                );
                if !handle.is_null() {
                    ptr = libc::dlsym(handle, sym.as_ptr());
                }
            }
            if ptr.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*mut std::ffi::c_void, FnPtr>(ptr))
            }
        });
        func.is_some_and(|f| unsafe { f() != 0 })
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "macos")]
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: crate::accessibility_trust::CFDictionaryRef) -> bool;
    fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
    fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: u16,
        key_down: bool,
    ) -> CGEventRef;
    fn CGEventCreateScrollWheelEvent2(
        source: CGEventSourceRef,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> CGEventRef;
    fn CGEventSetType(event: CGEventRef, event_type: u32);
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGEventPostToPid(pid: i32, event: CGEventRef);
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    pub(super) fn CFRelease(cf: CFTypeRef);
}

#[cfg(target_os = "macos")]
pub(super) unsafe fn with_accessibility_prompt_options<R>(
    prompt: bool,
    f: impl FnOnce(crate::accessibility_trust::CFDictionaryRef) -> R,
) -> Option<R> {
    crate::accessibility_trust::with_accessibility_prompt_options(prompt, f)
}

pub(super) fn clamp_point_to_rects(
    point: (f64, f64),
    rects: &[(f64, f64, f64, f64)],
) -> (f64, f64) {
    let mut best: Option<((f64, f64), f64)> = None;
    for &(ox, oy, width, height) in rects {
        if !ox.is_finite()
            || !oy.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            continue;
        }
        let max_x = (ox + width - 1.0).max(ox);
        let max_y = (oy + height - 1.0).max(oy);
        let cx = point.0.clamp(ox, max_x);
        let cy = point.1.clamp(oy, max_y);
        let dx = cx - point.0;
        let dy = cy - point.1;
        let dist_sq = dx * dx + dy * dy;
        if dist_sq == 0.0 {
            return (cx, cy);
        }
        if best.is_none_or(|(_, best_dist)| dist_sq < best_dist) {
            best = Some(((cx, cy), dist_sq));
        }
    }
    best.map_or(point, |(clamped, _)| clamped)
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LastMouseClickState {
    button: MouseButtonKind,
    at: Instant,
    x: f64,
    y: f64,
    pub(super) count: i64,
}

pub(super) fn next_mouse_click_state(
    prev: Option<LastMouseClickState>,
    button: MouseButtonKind,
    now: Instant,
    x: f64,
    y: f64,
) -> LastMouseClickState {
    const MAX_INTERVAL: Duration = Duration::from_millis(500);
    const MAX_DISTANCE_PT: f64 = 8.0;
    let count = match prev {
        Some(last)
            if last.button == button
                && now.saturating_duration_since(last.at) <= MAX_INTERVAL
                && (x - last.x).hypot(y - last.y) <= MAX_DISTANCE_PT =>
        {
            (last.count % 3) + 1
        }
        _ => 1,
    };
    LastMouseClickState {
        button,
        at: now,
        x,
        y,
        count,
    }
}

pub struct MacOsSystemDriver {
    clipboard_backend: Arc<dyn ClipboardBackend>,
    snapshot_empty_flags: Mutex<HashMap<u64, bool>>,
    isolated: AtomicBool,
    last_mouse_click: Mutex<Option<LastMouseClickState>>,
}

impl std::fmt::Debug for MacOsSystemDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacOsSystemDriver")
            .field("isolated", &self.isolated.load(Ordering::Relaxed))
            .finish()
    }
}

impl Default for MacOsSystemDriver {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        let clipboard_backend: Arc<dyn ClipboardBackend> =
            Arc::new(LiveMacOsClipboardBackend::general());
        #[cfg(not(target_os = "macos"))]
        let clipboard_backend: Arc<dyn ClipboardBackend> =
            Arc::new(InMemoryClipboardBackend::default());
        Self {
            clipboard_backend,
            snapshot_empty_flags: Mutex::new(HashMap::new()),
            isolated: AtomicBool::new(false),
            last_mouse_click: Mutex::new(None),
        }
    }
}

impl MacOsSystemDriver {
    pub fn new_isolated() -> Self {
        Self {
            clipboard_backend: Arc::new(InMemoryClipboardBackend::default()),
            snapshot_empty_flags: Mutex::new(HashMap::new()),
            isolated: AtomicBool::new(true),
            last_mouse_click: Mutex::new(None),
        }
    }

    #[cfg(test)]
    pub(super) fn with_clipboard_backend(clipboard_backend: Arc<dyn ClipboardBackend>) -> Self {
        Self {
            clipboard_backend,
            snapshot_empty_flags: Mutex::new(HashMap::new()),
            isolated: AtomicBool::new(true),
            last_mouse_click: Mutex::new(None),
        }
    }
}

pub(super) fn open_url_command_args(url: &str) -> Result<[&str; 2], String> {
    mi_model::host_router::validate_open_url(url)?;
    Ok(["--", url])
}

pub(super) fn wait_child_with_timeout(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Result<std::process::ExitStatus, String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                let now = std::time::Instant::now();
                if now >= deadline {
                    #[cfg(unix)]
                    {
                        let pid = child.id() as libc::pid_t;
                        if pid > 0 {
                            unsafe {
                                libc::kill(-pid, libc::SIGKILL);
                            }
                        }
                    }
                    #[cfg(not(unix))]
                    {
                        let _ = child.kill();
                    }
                    let _ = child.wait();
                    return Err(format!("shell_timeout_{}ms", timeout.as_millis()));
                }
                let remaining = deadline.saturating_duration_since(now);
                std::thread::sleep(Duration::from_millis(5).min(remaining));
            }
            Err(err) => return Err(err.to_string()),
        }
    }
}

impl HostOsDriver for MacOsSystemDriver {
    const USES_NATIVE_PIDS: bool = true;

    fn simulates_board_dictation(&self) -> bool {
        self.isolated.load(Ordering::Acquire)
    }

    fn is_accessibility_trusted(&self) -> bool {
        crate::accessibility_trust::is_process_accessibility_trusted()
    }

    fn is_secure_input_enabled(&self) -> bool {
        if self.isolated.load(Ordering::Acquire) {
            return false;
        }
        is_secure_event_input_enabled()
    }

    fn frontmost_bundle_id(&self) -> Option<String> {
        if self.isolated.load(Ordering::Acquire) {
            return None;
        }
        #[cfg(target_os = "macos")]
        {
            macos_pasteboard::frontmost_application_bundle_id()
        }
        #[cfg(not(target_os = "macos"))]
        {
            None
        }
    }

    fn open_accessibility_settings(&self) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        unsafe {
            let _ = with_accessibility_prompt_options(true, |options| {
                AXIsProcessTrustedWithOptions(options)
            });
        }
        crate::accessibility_trust::open_accessibility_settings_with_runner(|url| {
            let status = Command::new("/usr/bin/open")
                .arg(url)
                .status()
                .map_err(|e| e.to_string())?;
            if status.success() {
                Ok(())
            } else {
                Err(format!(
                    "open accessibility settings ({url}) exited with {status}"
                ))
            }
        })
    }

    fn open_application(&self, bundle_id: &str) -> Result<(), String> {
        if !mi_model::host_router::is_valid_bundle_id(bundle_id) {
            return Err("invalid_bundle_id".to_string());
        }
        let status = Command::new("/usr/bin/open")
            .args(["-b", bundle_id])
            .stdin(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("open -b {bundle_id} exited with {status}"))
        }
    }

    fn post_key_shortcut(
        &self,
        key_code: u16,
        modifiers: &[String],
        key_down: bool,
    ) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        unsafe {
            let source = CGEventSourceCreate(CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE);
            if source.is_null() {
                return Err("cg_event_source_null".to_string());
            }
            let event = CGEventCreateKeyboardEvent(source, key_code, key_down);
            if event.is_null() {
                CFRelease(source);
                return Err("cg_keyboard_event_null".to_string());
            }
            let flags = modifiers_to_cg_flags(modifiers);
            CGEventSetFlags(event, flags);
            CGEventPost(CG_HID_EVENT_TAP, event);
            CFRelease(event);
            CFRelease(source);
        }
        Ok(())
    }

    fn post_apple_fn_flags(&self, key_down: bool) -> Result<(), String> {
        // Releases also run from cleanup, outside normal action admission.
        if !key_down && !self.is_accessibility_trusted() {
            return Err("accessibility_untrusted".into());
        }
        #[cfg(target_os = "macos")]
        unsafe {
            let source = CGEventSourceCreate(CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE);
            if source.is_null() {
                return Err("cg_event_source_null".to_string());
            }
            let event = CGEventCreateKeyboardEvent(source, APPLE_FN_KEY_CODE, key_down);
            if event.is_null() {
                CFRelease(source);
                return Err("cg_apple_fn_event_null".to_string());
            }
            CGEventSetType(event, CG_EVENT_TYPE_FLAGS_CHANGED);
            let flags = if key_down {
                CG_EVENT_FLAG_MASK_SECONDARY_FN
            } else {
                0
            };
            CGEventSetFlags(event, flags);
            CGEventPost(CG_HID_EVENT_TAP, event);
            CFRelease(event);
            CFRelease(source);
        }
        Ok(())
    }

    fn snapshot_clipboard(&self, max_bytes: usize) -> ClipboardSnapshot {
        let (snapshot, was_empty) = self.clipboard_backend.snapshot(max_bytes);
        let mut flags = self.snapshot_empty_flags.lock().unwrap();
        if flags.len() > 32 {
            flags.clear();
        }
        flags.insert(snapshot.change_count, was_empty);
        snapshot
    }

    fn write_clipboard_plain_text_checked(&self, text: &str) -> Result<u64, String> {
        self.clipboard_backend.write_plain_text(text)
    }

    fn restore_clipboard(&self, snapshot: &ClipboardSnapshot, expected_change_count: u64) -> bool {
        let delay = self.clipboard_backend.restore_delay();
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
        let was_empty = self
            .snapshot_empty_flags
            .lock()
            .unwrap()
            .remove(&snapshot.change_count)
            .unwrap_or(snapshot.items.is_empty());
        if self.clipboard_backend.change_count() != expected_change_count {
            return false;
        }
        if snapshot.items.is_empty() {
            if was_empty {
                self.clipboard_backend.clear_contents().is_ok()
            } else {
                false
            }
        } else {
            self.clipboard_backend
                .restore_items(snapshot)
                .unwrap_or(false)
        }
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        let args = open_url_command_args(url)?;
        let status = Command::new("/usr/bin/open")
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("open url exited with {status}"))
        }
    }

    fn post_shortcut_to_pid(&self, pid: i32, key: u16, modifiers: &[String]) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, true);
            if down.is_null() {
                return Err("cg_keyboard_event_null".to_string());
            }
            let up = CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, false);
            if up.is_null() {
                CFRelease(down);
                return Err("cg_keyboard_event_null".to_string());
            }
            let flags = modifiers_to_cg_flags(modifiers);
            CGEventSetFlags(down, flags);
            CGEventSetFlags(up, flags);
            CGEventPostToPid(pid, down);
            CGEventPostToPid(pid, up);
            CFRelease(down);
            CFRelease(up);
        }
        Ok(())
    }

    fn scroll_window(&self, req: &DialScrollRequest) -> Result<(), String> {
        let clamped = req.clamped_delta_lines();
        if clamped == 0 {
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        unsafe {
            let source = CGEventSourceCreate(CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE);
            if source.is_null() {
                return Err("cg_event_source_null".to_string());
            }
            if req.jump_to_bottom {
                for step in 0..6 {
                    let event = CGEventCreateScrollWheelEvent2(
                        source,
                        CG_SCROLL_EVENT_UNIT_LINE,
                        1,
                        -20,
                        0,
                        0,
                    );
                    if !event.is_null() {
                        CGEventPost(CG_HID_EVENT_TAP, event);
                        CFRelease(event);
                    }
                    if step < 5 {
                        std::thread::sleep(std::time::Duration::from_millis(8));
                    }
                }
            } else {
                let wheel_delta = -clamped;
                let event = CGEventCreateScrollWheelEvent2(
                    source,
                    CG_SCROLL_EVENT_UNIT_LINE,
                    1,
                    wheel_delta,
                    0,
                    0,
                );
                if event.is_null() {
                    CFRelease(source);
                    return Err("cg_scroll_event_null".to_string());
                }
                CGEventPost(CG_HID_EVENT_TAP, event);
                CFRelease(event);
            }
            CFRelease(source);
        }
        Ok(())
    }

    fn move_cursor_by(&self, dx: f64, dy: f64) -> Result<(), String> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err("invalid_cursor_delta".to_string());
        }
        #[cfg(target_os = "macos")]
        unsafe {
            let source = CGEventSourceCreate(CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE);
            if source.is_null() {
                return Err("cg_event_source_null".to_string());
            }
            let probe = CGEventCreate(std::ptr::null_mut());
            if probe.is_null() {
                CFRelease(source);
                return Err("cg_cursor_probe_null".to_string());
            }
            let current = CGEventGetLocation(probe);
            CFRelease(probe);
            let raw_next = CGPoint {
                x: current.x + dx,
                y: current.y + dy,
            };
            let mut displays = [0u32; 32];
            let mut display_count: u32 = 0;
            let mut rects = Vec::new();
            if CGGetActiveDisplayList(
                displays.len() as u32,
                displays.as_mut_ptr(),
                &mut display_count,
            ) == 0
                && display_count > 0
            {
                let count = (display_count as usize).min(displays.len());
                for &display in &displays[..count] {
                    let bounds = CGDisplayBounds(display);
                    rects.push((
                        bounds.origin.x,
                        bounds.origin.y,
                        bounds.size.width,
                        bounds.size.height,
                    ));
                }
            }
            let (clamped_x, clamped_y) = clamp_point_to_rects((raw_next.x, raw_next.y), &rects);
            let next = CGPoint {
                x: clamped_x,
                y: clamped_y,
            };
            let event =
                CGEventCreateMouseEvent(source, CG_EVENT_MOUSE_MOVED, next, CG_MOUSE_BUTTON_LEFT);
            if event.is_null() {
                CFRelease(source);
                return Err("cg_mouse_move_event_null".to_string());
            }
            CGEventPost(CG_HID_EVENT_TAP, event);
            CFRelease(event);
            CFRelease(source);
        }
        Ok(())
    }

    fn click_mouse_button(&self, button: MouseButtonKind) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        unsafe {
            let source = CGEventSourceCreate(CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE);
            if source.is_null() {
                return Err("cg_event_source_null".to_string());
            }
            let probe = CGEventCreate(std::ptr::null_mut());
            if probe.is_null() {
                CFRelease(source);
                return Err("cg_cursor_probe_null".to_string());
            }
            let loc = CGEventGetLocation(probe);
            CFRelease(probe);
            let (down_type, up_type, cg_button) = match button {
                MouseButtonKind::Left => (
                    CG_EVENT_LEFT_MOUSE_DOWN,
                    CG_EVENT_LEFT_MOUSE_UP,
                    CG_MOUSE_BUTTON_LEFT,
                ),
                MouseButtonKind::Right => (
                    CG_EVENT_RIGHT_MOUSE_DOWN,
                    CG_EVENT_RIGHT_MOUSE_UP,
                    CG_MOUSE_BUTTON_RIGHT,
                ),
                MouseButtonKind::Middle => (
                    CG_EVENT_OTHER_MOUSE_DOWN,
                    CG_EVENT_OTHER_MOUSE_UP,
                    CG_MOUSE_BUTTON_CENTER,
                ),
            };
            let down = CGEventCreateMouseEvent(source, down_type, loc, cg_button);
            let up = CGEventCreateMouseEvent(source, up_type, loc, cg_button);
            if down.is_null() || up.is_null() {
                if !down.is_null() {
                    CFRelease(down);
                }
                if !up.is_null() {
                    CFRelease(up);
                }
                CFRelease(source);
                return Err("cg_mouse_click_event_null".to_string());
            }
            let click_state = if let Ok(mut guard) = self.last_mouse_click.lock() {
                let next = next_mouse_click_state(*guard, button, Instant::now(), loc.x, loc.y);
                *guard = Some(next);
                next.count
            } else {
                1
            };
            CGEventSetIntegerValueField(down, K_CG_MOUSE_EVENT_CLICK_STATE, click_state);
            CGEventSetIntegerValueField(up, K_CG_MOUSE_EVENT_CLICK_STATE, click_state);
            CGEventPost(CG_HID_EVENT_TAP, down);
            CGEventPost(CG_HID_EVENT_TAP, up);
            CFRelease(down);
            CFRelease(up);
            CFRelease(source);
        }
        Ok(())
    }

    fn scroll_cursor_wheel(&self, dx_lines: i32, dy_lines: i32) -> Result<(), String> {
        if dx_lines == 0 && dy_lines == 0 {
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        unsafe {
            let source = CGEventSourceCreate(CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE);
            if source.is_null() {
                return Err("cg_event_source_null".to_string());
            }
            let event = CGEventCreateScrollWheelEvent2(
                source,
                CG_SCROLL_EVENT_UNIT_LINE,
                2,
                dy_lines,
                -dx_lines,
                0,
            );
            if event.is_null() {
                CFRelease(source);
                return Err("cg_mouse_scroll_event_null".to_string());
            }
            CGEventPost(CG_HID_EVENT_TAP, event);
            CFRelease(event);
            CFRelease(source);
        }
        Ok(())
    }
}

impl DefaultAxSource for MacOsSystemDriver {
    type Provider = NativeAxProvider;
    fn default_ax_provider(&self) -> Self::Provider {
        NativeAxProvider::default()
    }
    fn native_host(&self) -> bool {
        !self.isolated.load(Ordering::Acquire)
    }
}
