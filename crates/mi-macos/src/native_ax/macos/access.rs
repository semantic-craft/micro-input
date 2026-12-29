use super::*;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Point {
    pub(super) x: f64,
    pub(super) y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Size {
    pub(super) width: f64,
    pub(super) height: f64,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Rect {
    pub(super) origin: Point,
    pub(super) size: Size,
}
impl Rect {
    fn intersection(self, other: Self) -> Option<Self> {
        let x = self.origin.x.max(other.origin.x);
        let y = self.origin.y.max(other.origin.y);
        let width = (self.origin.x + self.size.width).min(other.origin.x + other.size.width) - x;
        let height = (self.origin.y + self.size.height).min(other.origin.y + other.size.height) - y;
        (width > 0.0 && height > 0.0).then_some(Self {
            origin: Point { x, y },
            size: Size { width, height },
        })
    }
    pub(super) fn approx_eq(self, other: Self) -> bool {
        (self.origin.x - other.origin.x).abs() <= 1.0
            && (self.origin.y - other.origin.y).abs() <= 1.0
            && (self.size.width - other.size.width).abs() <= 1.0
            && (self.size.height - other.size.height).abs() <= 1.0
    }
}

pub(super) fn scroll_candidate_points(
    window: Rect,
    input: Rect,
    preferred: Option<Rect>,
) -> Vec<Point> {
    if window.intersection(input).is_none() {
        return Vec::new();
    }
    let above_input = Rect {
        origin: Point {
            x: input.origin.x,
            y: window.origin.y,
        },
        size: Size {
            width: input.size.width,
            height: input.origin.y - window.origin.y,
        },
    };
    let Some(area) = window.intersection(above_input) else {
        return Vec::new();
    };
    let area = preferred
        .and_then(|preferred| area.intersection(preferred))
        .unwrap_or(area);
    [0.75, 0.5, 0.25]
        .into_iter()
        .flat_map(|y| {
            [0.5, 0.25, 0.75].into_iter().map(move |x| Point {
                x: area.origin.x + area.size.width * x,
                y: area.origin.y + area.size.height * y,
            })
        })
        .collect()
}
#[repr(C)]
#[derive(Default)]
pub(super) struct Range {
    pub(super) location: isize,
    pub(super) length: isize,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CGEventCreateKeyboardEvent(
        source: *mut c_void,
        key: u16,
        down: bool,
    ) -> *mut c_void;
    pub(super) fn CGEventSetFlags(event: *mut c_void, flags: u64);
    pub(super) fn CGEventSetLocation(event: *mut c_void, point: Point);
    pub(super) fn CGEventCreateScrollWheelEvent2(
        source: *mut c_void,
        units: u32,
        wheels: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> *mut c_void;
    pub(super) fn CGEventPostToPid(pid: i32, event: *mut c_void);
    pub(super) fn AXUIElementCreateApplication(pid: i32) -> Ref;
    pub(super) fn AXUIElementGetPid(element: Ref, pid: *mut i32) -> i32;
    pub(super) fn AXUIElementCopyElementAtPosition(
        element: Ref,
        x: f32,
        y: f32,
        result: *mut Ref,
    ) -> i32;
    pub(super) fn AXUIElementSetMessagingTimeout(element: Ref, timeout: f32) -> i32;
    pub(super) fn AXUIElementCopyMultipleAttributeValues(
        element: Ref,
        attributes: Ref,
        options: u32,
        values: *mut Ref,
    ) -> i32;
    pub(super) fn AXUIElementCopyActionNames(element: Ref, value: *mut Ref) -> i32;
    pub(super) fn AXUIElementIsAttributeSettable(
        element: Ref,
        attribute: Ref,
        value: *mut u8,
    ) -> i32;
    pub(super) fn AXUIElementSetAttributeValue(element: Ref, attribute: Ref, value: Ref) -> i32;
    pub(super) fn AXUIElementPerformAction(element: Ref, action: Ref) -> i32;
    pub(super) fn AXValueGetValue(value: Ref, kind: u32, output: *mut c_void) -> bool;
    pub(super) fn AXValueGetTypeID() -> usize;
    pub(super) fn AXValueGetType(value: Ref) -> u32;
    #[cfg(test)]
    pub(super) fn AXValueCreate(kind: u32, value: *const c_void) -> Ref;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CFStringCreateWithBytes(
        allocator: Ref,
        bytes: *const u8,
        count: isize,
        encoding: u32,
        external: u8,
    ) -> Ref;
    pub(super) fn CFStringGetLength(value: Ref) -> isize;
    pub(super) fn CFStringCreateWithSubstring(allocator: Ref, string: Ref, range: Range) -> Ref;
    pub(super) fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
    pub(super) fn CFStringGetCString(
        value: Ref,
        buffer: *mut std::ffi::c_char,
        size: isize,
        encoding: u32,
    ) -> u8;
    pub(super) fn CFStringGetTypeID() -> usize;
    pub(super) fn CFURLGetTypeID() -> usize;
    pub(super) fn CFURLGetString(value: Ref) -> Ref;
    pub(super) fn CFArrayGetTypeID() -> usize;
    pub(super) fn CFArrayCreate(
        allocator: Ref,
        values: *const Ref,
        count: isize,
        callbacks: Ref,
    ) -> Ref;
    pub(super) fn CFNullGetTypeID() -> usize;
    pub(super) fn CFArrayGetCount(value: Ref) -> isize;
    pub(super) fn CFArrayGetValueAtIndex(value: Ref, index: isize) -> Ref;
    pub(super) fn CFBooleanGetTypeID() -> usize;
    pub(super) fn CFBooleanGetValue(value: Ref) -> u8;
    pub(super) fn CFNumberGetTypeID() -> usize;
    pub(super) fn CFNumberGetValue(value: Ref, kind: i32, output: *mut c_void) -> u8;
    pub(super) fn CFNumberCreate(allocator: Ref, kind: i32, value: *const c_void) -> Ref;
    pub(super) fn CFGetTypeID(value: Ref) -> usize;
    pub(super) fn CFEqual(left: Ref, right: Ref) -> u8;
    pub(super) fn CFRetain(value: Ref) -> Ref;
    pub(super) fn CFRelease(value: Ref);
    pub(super) static kCFBooleanTrue: Ref;
    #[cfg(test)]
    pub(super) static kCFBooleanFalse: Ref;
    #[cfg(test)]
    pub(super) static kCFTypeArrayCallBacks: u8;
}

#[derive(Debug)]
pub(super) struct Owned(pub(super) Ref);
unsafe impl Send for Owned {}
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
impl Clone for Owned {
    fn clone(&self) -> Self {
        unsafe { Self(CFRetain(self.0)) }
    }
}
impl Owned {
    pub(super) unsafe fn from_create(value: Ref) -> Option<Self> {
        if value.is_null() {
            None
        } else {
            Some(Self(value))
        }
    }
    pub(super) fn text_with(
        value: &str,
        create: unsafe extern "C" fn(Ref, *const u8, isize, u32, u8) -> Ref,
    ) -> Option<Self> {
        let cf_str = unsafe {
            create(
                std::ptr::null(),
                value.as_ptr(),
                value.len() as isize,
                UTF8,
                0,
            )
        };
        if cf_str.is_null() {
            None
        } else {
            unsafe { Self::from_create(cf_str) }
        }
    }
    pub(super) fn text(value: &str) -> Option<Self> {
        Self::text_with(value, CFStringCreateWithBytes)
    }
    pub(super) fn attributes(
        &self,
        names: &[&str],
        deadline: Instant,
    ) -> Result<Vec<Option<Self>>, String> {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(|| blocked("ax_snapshot_timeout"))?;
        let timeout = remaining.as_secs_f32().min(0.2);
        if unsafe { AXUIElementSetMessagingTimeout(self.0, timeout) } != 0 {
            return Err(blocked("ax_timeout_unavailable"));
        }
        let names: Vec<_> = names
            .iter()
            .map(|name| Self::text(name))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| blocked("ax_attribute_names_unavailable"))?;
        let refs: Vec<_> = names.iter().map(|name| name.0).collect();
        let attributes = unsafe {
            Self::from_create(CFArrayCreate(
                std::ptr::null(),
                refs.as_ptr(),
                refs.len() as isize,
                std::ptr::null(),
            ))
        }
        .ok_or_else(|| blocked("ax_attribute_names_unavailable"))?;
        let mut result = std::ptr::null();
        let status =
            unsafe { AXUIElementCopyMultipleAttributeValues(self.0, attributes.0, 0, &mut result) };
        let result = unsafe { Self::from_create(result) };
        if status != 0 {
            invalidate_on_ax_error(status);
            return Err(format!("blocked:ax_batch_{status}"));
        }
        let values = result.ok_or_else(|| blocked("ax_batch_missing"))?.array()?;
        if values.len() != names.len() {
            return Err(blocked("ax_batch_length"));
        }
        values.into_iter().map(decode_attribute_slot).collect()
    }
    pub(super) fn attr(&self, name: &str) -> Result<Option<Self>, String> {
        Ok(self
            .attributes(&[name], Instant::now() + Duration::from_millis(200))?
            .pop()
            .flatten())
    }
    pub(super) fn string(&self) -> Option<String> {
        if unsafe { CFGetTypeID(self.0) != CFStringGetTypeID() } {
            return None;
        }
        let mut buffer = [0u8; 4096];
        if unsafe {
            CFStringGetCString(
                self.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as isize,
                UTF8,
            )
        } != 0
        {
            let end = buffer.iter().position(|byte| *byte == 0)?;
            return std::str::from_utf8(&buffer[..end]).ok().map(str::to_owned);
        }
        let len = unsafe { CFStringGetLength(self.0) };
        if len < 0 {
            return None;
        }
        let max_bytes = unsafe { CFStringGetMaximumSizeForEncoding(len, UTF8) }.checked_add(1)?;
        if max_bytes <= 0 || max_bytes > 65536 {
            return None;
        }
        let mut heap = vec![0u8; max_bytes as usize];
        if unsafe { CFStringGetCString(self.0, heap.as_mut_ptr().cast(), max_bytes, UTF8) } == 0 {
            return None;
        }
        let end = heap.iter().position(|byte| *byte == 0)?;
        std::str::from_utf8(&heap[..end]).ok().map(str::to_owned)
    }
    pub(super) fn string_attr(&self, name: &str) -> Result<Option<String>, String> {
        self.attr(name)?
            .map(|value| {
                value
                    .string()
                    .ok_or_else(|| blocked("ax_string_type_or_limit"))
            })
            .transpose()
    }
    fn boolean(&self) -> Result<bool, String> {
        if unsafe { CFGetTypeID(self.0) == CFBooleanGetTypeID() } {
            return Ok(unsafe { CFBooleanGetValue(self.0) } != 0);
        }
        self.number()
            .map(|value| value != 0.0)
            .ok_or_else(|| blocked("ax_boolean_type"))
    }
    pub(super) fn number(&self) -> Option<f64> {
        if unsafe { CFGetTypeID(self.0) != CFNumberGetTypeID() } {
            return None;
        }
        let mut value = 0f64;
        (unsafe { CFNumberGetValue(self.0, 13, (&mut value as *mut f64).cast()) } != 0
            && value.is_finite())
        .then_some(value)
    }
    pub(super) fn bool_attr(&self, name: &str) -> Result<Option<bool>, String> {
        self.attr(name)?.map(|value| value.boolean()).transpose()
    }
    pub(super) fn array(&self) -> Result<Vec<Self>, String> {
        if unsafe { CFGetTypeID(self.0) != CFArrayGetTypeID() } {
            return Err(blocked("ax_array_type"));
        }
        let count = unsafe { CFArrayGetCount(self.0) };
        if count < 0 || count as usize > MAX_NODES {
            return Err(blocked("ax_tree_limit"));
        }
        let mut items = Vec::new();
        for index in 0..count {
            let value = unsafe { CFArrayGetValueAtIndex(self.0, index) };
            if value.is_null() {
                return Err(blocked("ax_array_null_element"));
            }
            items.push(unsafe { Self(CFRetain(value)) });
        }
        Ok(items)
    }
    pub(super) fn actions(&self) -> Result<Vec<String>, String> {
        let mut value = std::ptr::null();
        let status = unsafe { AXUIElementCopyActionNames(self.0, &mut value) };
        let value = unsafe { Self::from_create(value) };
        if attribute_error(status)?.is_none() {
            return Ok(Vec::new());
        }
        value
            .ok_or_else(|| blocked("ax_actions_missing"))?
            .array()?
            .iter()
            .map(|item| item.string().ok_or_else(|| blocked("ax_action_type")))
            .collect()
    }
    pub(super) fn settable(&self, name: &str) -> Result<bool, String> {
        let name = Self::text(name).ok_or_else(|| blocked("ax_attribute_name_unavailable"))?;
        let mut value = 0u8;
        let status = unsafe { AXUIElementIsAttributeSettable(self.0, name.0, &mut value) };
        Ok(attribute_error(status)?.is_some() && value != 0)
    }
    pub(super) fn set(&self, name: &str, value: Ref) -> Result<(), String> {
        let name =
            Self::text(name).ok_or_else(|| "unconfirmed:ax_set_attr_unavailable".to_string())?;
        let code = unsafe { AXUIElementSetAttributeValue(self.0, name.0, value) };
        if code == 0 {
            Ok(())
        } else {
            Err(format!("unconfirmed:ax_set_{code}"))
        }
    }
    pub(super) fn action(&self, action: &str) -> Result<(), String> {
        let action = Self::text(action)
            .ok_or_else(|| "unconfirmed:ax_action_name_unavailable".to_string())?;
        let code = unsafe { AXUIElementPerformAction(self.0, action.0) };
        if code == 0 {
            Ok(())
        } else {
            Err(format!("unconfirmed:ax_action_{code}"))
        }
    }
    pub(super) fn pid(&self) -> Option<i32> {
        let mut pid = 0;
        (unsafe { AXUIElementGetPid(self.0, &mut pid) } == 0 && pid > 0).then_some(pid)
    }
    pub(super) fn rect(&self) -> Result<Option<Rect>, String> {
        let mut attrs = self
            .attributes(
                &["AXPosition", "AXSize"],
                Instant::now() + Duration::from_millis(200),
            )?
            .into_iter();
        let (Some(origin), Some(size)) = (attrs.next().flatten(), attrs.next().flatten()) else {
            return Ok(None);
        };
        if unsafe {
            CFGetTypeID(origin.0) != AXValueGetTypeID() || CFGetTypeID(size.0) != AXValueGetTypeID()
        } {
            return Err(blocked("ax_geometry_type"));
        }
        let mut point = Point::default();
        let mut dimensions = Size::default();
        if !unsafe {
            AXValueGetValue(origin.0, 1, (&mut point as *mut Point).cast())
                && AXValueGetValue(size.0, 2, (&mut dimensions as *mut Size).cast())
        } {
            return Err(blocked("ax_geometry_type"));
        }
        Ok((point.x.is_finite()
            && point.y.is_finite()
            && dimensions.width.is_finite()
            && dimensions.height.is_finite()
            && dimensions.width > 0.0
            && dimensions.height > 0.0)
            .then_some(Rect {
                origin: point,
                size: dimensions,
            }))
    }
}

fn attribute_error(code: i32) -> Result<Option<()>, String> {
    invalidate_on_ax_error(code);
    match code {
        0 => Ok(Some(())),
        -25205 | -25212 => Ok(None),
        _ => Err(format!("blocked:ax_attribute_{code}")),
    }
}

pub(super) fn decode_attribute_slot(value: Owned) -> Result<Option<Owned>, String> {
    if unsafe { CFGetTypeID(value.0) == CFNullGetTypeID() } {
        return Ok(None);
    }
    if unsafe { CFGetTypeID(value.0) == AXValueGetTypeID() && AXValueGetType(value.0) == 5 } {
        let mut code = 0i32;
        if !unsafe { AXValueGetValue(value.0, 5, (&mut code as *mut i32).cast()) } {
            return Err(blocked("ax_slot_error_unavailable"));
        }
        return attribute_error(code).map(|_| None);
    }
    Ok(Some(value))
}

pub(super) fn text_attribute(value: Option<Owned>) -> Result<Option<String>, String> {
    value
        .map(|value| {
            value
                .string()
                .ok_or_else(|| blocked("ax_string_type_or_limit"))
        })
        .transpose()
}
pub(super) fn lenient_text_attribute(value: Option<Owned>) -> Result<Option<String>, String> {
    value
        .map(|value| {
            if unsafe { CFGetTypeID(value.0) == CFStringGetTypeID() } {
                Ok(value.string().unwrap_or_default())
            } else {
                Err(blocked("ax_string_type_or_limit"))
            }
        })
        .transpose()
}
pub(super) fn optional_codex_text_attribute(value: Option<Owned>) -> Option<String> {
    let value = value?;
    if unsafe { CFGetTypeID(value.0) != CFStringGetTypeID() } {
        return None;
    }
    let len = unsafe { CFStringGetLength(value.0) };
    if len <= 0 {
        return Some(String::new());
    }
    if len > 2048 {
        let sub = unsafe {
            Owned::from_create(CFStringCreateWithSubstring(
                std::ptr::null(),
                value.0,
                Range {
                    location: 0,
                    length: 2048,
                },
            ))
        };
        return sub.and_then(|s| s.string());
    }
    value.string()
}
pub(super) fn lenient_url_attribute(value: Owned) -> Result<String, String> {
    if unsafe { CFGetTypeID(value.0) == CFURLGetTypeID() } {
        let text = unsafe { CFURLGetString(value.0) };
        if text.is_null() {
            return Err(blocked("ax_url_unavailable"));
        }
        Ok(unsafe { Owned(CFRetain(text)) }
            .string()
            .unwrap_or_default())
    } else if unsafe { CFGetTypeID(value.0) == CFStringGetTypeID() } {
        Ok(value.string().unwrap_or_default())
    } else {
        Err(blocked("ax_url_type_or_limit"))
    }
}
pub(super) fn bool_attribute(value: Option<Owned>) -> Result<Option<bool>, String> {
    value.map(|value| value.boolean()).transpose()
}

#[derive(Default)]
pub(super) struct AccessibilityCache(pub(super) std::sync::Mutex<Vec<(i32, u64)>>);

static ACCESSIBILITY: AccessibilityCache = AccessibilityCache(std::sync::Mutex::new(Vec::new()));

impl AccessibilityCache {
    pub(super) fn enable(
        &self,
        pid: i32,
        start: u64,
        activate: impl FnOnce() -> Result<bool, String>,
    ) -> Result<(), String> {
        let key = (pid, start);
        if self.0.lock().unwrap().contains(&key) {
            return Ok(());
        }
        // Never hold the lock across AX calls, including error invalidation.
        if activate()? {
            let mut entries = self.0.lock().unwrap();
            entries.retain(|entry| entry.0 != pid);
            if entries.len() >= 16 {
                entries.remove(0);
            }
            entries.push(key);
        }
        Ok(())
    }
}

pub(super) fn accessibility_trusted() -> bool {
    let trusted = crate::accessibility_trust::is_process_accessibility_trusted();
    if !trusted {
        ACCESSIBILITY.0.lock().unwrap().clear();
    }
    trusted
}

fn invalidate_on_ax_error(code: i32) {
    // InvalidUIElement, CannotComplete, APIDisabled. A failed child
    // attribute read may no longer have a resolvable owner PID.
    if matches!(code, -25202 | -25204 | -25211) {
        ACCESSIBILITY.0.lock().unwrap().clear();
    }
}

fn process_start_micros(pid: i32) -> Option<u64> {
    let mut raw = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: PROC_PIDTBSDINFO writes proc_bsdinfo. Require the full record.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            raw.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    let info = unsafe { raw.assume_init() };
    Some(info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
}

pub(super) fn enable_application_accessibility_with(
    settable: impl Fn(&str) -> Result<bool, String>,
    read_bool: impl Fn(&str) -> Result<Option<bool>, String>,
    mut set_true: impl FnMut(&str) -> i32,
) -> Result<bool, String> {
    if !settable("AXManualAccessibility")? {
        return Ok(false);
    }
    let manual_code = set_true("AXManualAccessibility");
    if manual_code != 0 {
        return Err(format!("unconfirmed:ax_set_{manual_code}"));
    }
    if read_bool("AXManualAccessibility")?.unwrap_or(false) {
        return Ok(true);
    }
    if !read_bool("AXEnhancedUserInterface")?.unwrap_or(false) {
        let enhanced_code = set_true("AXEnhancedUserInterface");
        if enhanced_code == -25208 {
            return Ok(false);
        }
        if enhanced_code != 0 {
            return Err(format!("unconfirmed:ax_set_{enhanced_code}"));
        }
        // A successful write alone does not prove the setting stuck.
        return Ok(matches!(
            read_bool("AXEnhancedUserInterface"),
            Ok(Some(true))
        ));
    }
    Ok(true)
}

pub(super) fn enable_application_accessibility(
    pid: i32,
    application: &Owned,
) -> Result<(), String> {
    let activate = || {
        enable_application_accessibility_with(
            |name| application.settable(name),
            |name| application.bool_attr(name),
            |name| {
                let Some(attr) = Owned::text(name) else {
                    return -25200;
                };
                unsafe { AXUIElementSetAttributeValue(application.0, attr.0, kCFBooleanTrue) }
            },
        )
    };
    match process_start_micros(pid) {
        Some(start) => ACCESSIBILITY.enable(pid, start, activate),
        None => activate().map(|_| ()),
    }
}
