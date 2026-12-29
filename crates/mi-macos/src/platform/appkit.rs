use super::{ClipboardItemSnapshot, ClipboardSnapshot};
use std::ffi::{c_char, c_void, CStr};

pub type Id = *mut c_void;
type Sel = *mut c_void;

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "AppKit", kind = "framework")]
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

struct AutoreleasePool(*mut c_void);

impl AutoreleasePool {
    unsafe fn push() -> Self {
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { objc_autoreleasePoolPop(self.0) };
        }
    }
}

unsafe fn cls(name: &[u8]) -> Id {
    unsafe { objc_getClass(name.as_ptr().cast::<c_char>()) }
}

unsafe fn sel(name: &[u8]) -> Sel {
    unsafe { sel_registerName(name.as_ptr().cast::<c_char>()) }
}

unsafe fn msg_0(obj: Id, s: Sel) -> Id {
    let f: unsafe extern "C" fn(Id, Sel) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

unsafe fn msg_0_void(obj: Id, s: Sel) {
    let f: unsafe extern "C" fn(Id, Sel) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

unsafe fn msg_0_isize(obj: Id, s: Sel) -> isize {
    let f: unsafe extern "C" fn(Id, Sel) -> isize =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

unsafe fn msg_0_usize(obj: Id, s: Sel) -> usize {
    let f: unsafe extern "C" fn(Id, Sel) -> usize =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

unsafe fn msg_0_cstr(obj: Id, s: Sel) -> *const c_char {
    let f: unsafe extern "C" fn(Id, Sel) -> *const c_char =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

unsafe fn msg_0_bytes(obj: Id, s: Sel) -> *const u8 {
    let f: unsafe extern "C" fn(Id, Sel) -> *const u8 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

unsafe fn msg_1_usize(obj: Id, s: Sel, arg: usize) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, usize) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s, arg) }
}

unsafe fn msg_1_id(obj: Id, s: Sel, arg: Id) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, Id) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s, arg) }
}

unsafe fn msg_1_id_void(obj: Id, s: Sel, arg: Id) {
    let f: unsafe extern "C" fn(Id, Sel, Id) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s, arg) }
}

unsafe fn msg_1_id_bool(obj: Id, s: Sel, arg: Id) -> i8 {
    let f: unsafe extern "C" fn(Id, Sel, Id) -> i8 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s, arg) }
}

unsafe fn msg_2_id_id_bool(obj: Id, s: Sel, a: Id, b: Id) -> i8 {
    let f: unsafe extern "C" fn(Id, Sel, Id, Id) -> i8 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s, a, b) }
}

unsafe fn msg_2_ptr_usize(obj: Id, s: Sel, p: *const u8, n: usize) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, *const u8, usize) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s, p, n) }
}

unsafe fn msg_3_ptr_usize_usize(obj: Id, s: Sel, p: *const u8, n: usize, enc: usize) -> Id {
    let f: unsafe extern "C" fn(Id, Sel, *const u8, usize, usize) -> Id =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s, p, n, enc) }
}

unsafe fn msg_0_i32(obj: Id, s: Sel) -> i32 {
    let f: unsafe extern "C" fn(Id, Sel) -> i32 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

unsafe fn msg_0_bool(obj: Id, s: Sel) -> i8 {
    let f: unsafe extern "C" fn(Id, Sel) -> i8 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    unsafe { f(obj, s) }
}

pub(crate) fn running_application_pid_for_bundle_id(bundle_id: &str) -> Option<i32> {
    unsafe {
        let _pool = AutoreleasePool::push();
        let ns_string_cls = cls(b"NSString\0");
        let ns_app_cls = cls(b"NSRunningApplication\0");
        if ns_string_cls.is_null() || ns_app_cls.is_null() {
            return None;
        }
        let alloc = msg_0(ns_string_cls, sel(b"alloc\0"));
        if alloc.is_null() {
            return None;
        }
        let ns_bundle = msg_3_ptr_usize_usize(
            alloc,
            sel(b"initWithBytes:length:encoding:\0"),
            bundle_id.as_ptr(),
            bundle_id.len(),
            4,
        );
        if ns_bundle.is_null() {
            return None;
        }
        let apps = msg_1_id(
            ns_app_cls,
            sel(b"runningApplicationsWithBundleIdentifier:\0"),
            ns_bundle,
        );
        msg_0_void(ns_bundle, sel(b"release\0"));
        if apps.is_null() {
            return None;
        }
        let count = msg_0_usize(apps, sel(b"count\0"));
        let obj_at_idx = sel(b"objectAtIndex:\0");
        let process_id = sel(b"processIdentifier\0");
        let is_active = sel(b"isActive\0");
        let mut first_pid = None;
        for idx in 0..count {
            let app = msg_1_usize(apps, obj_at_idx, idx);
            if app.is_null() {
                continue;
            }
            let pid = msg_0_i32(app, process_id);
            if !crate::is_process_alive(pid) {
                continue;
            }
            if count == 1 {
                return Some(pid);
            }
            if msg_0_bool(app, is_active) != 0 {
                return Some(pid);
            }
            first_pid.get_or_insert(pid);
        }
        first_pid
    }
}

pub(crate) fn frontmost_application_pid() -> Option<i32> {
    unsafe {
        let _pool = AutoreleasePool::push();
        let ws_cls = cls(b"NSWorkspace\0");
        if ws_cls.is_null() {
            return None;
        }
        let ws = msg_0(ws_cls, sel(b"sharedWorkspace\0"));
        if ws.is_null() {
            return None;
        }
        let app = msg_0(ws, sel(b"frontmostApplication\0"));
        if app.is_null() {
            return None;
        }
        let pid = msg_0_i32(app, sel(b"processIdentifier\0"));
        (pid > 0).then_some(pid)
    }
}

pub(crate) fn frontmost_application_bundle_id() -> Option<String> {
    unsafe {
        let _pool = AutoreleasePool::push();
        let ws_cls = cls(b"NSWorkspace\0");
        if ws_cls.is_null() {
            return None;
        }
        let ws = msg_0(ws_cls, sel(b"sharedWorkspace\0"));
        if ws.is_null() {
            return None;
        }
        let app = msg_0(ws, sel(b"frontmostApplication\0"));
        if app.is_null() {
            return None;
        }
        let ns_bundle = msg_0(app, sel(b"bundleIdentifier\0"));
        if ns_bundle.is_null() {
            return None;
        }
        let utf8_ptr = msg_0(ns_bundle, sel(b"UTF8String\0")) as *const std::ffi::c_char;
        if utf8_ptr.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr(utf8_ptr)
            .to_str()
            .ok()
            .map(str::to_owned)
    }
}

static PASTEBOARD_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug)]
pub struct PasteboardRef {
    unique_pb: Option<Id>,
}

unsafe impl Send for PasteboardRef {}
unsafe impl Sync for PasteboardRef {}

impl Drop for PasteboardRef {
    fn drop(&mut self) {
        if let Some(pb) = self.unique_pb.take() {
            let _guard = PASTEBOARD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
            unsafe {
                let _pool = AutoreleasePool::push();
                msg_0_void(pb, sel(b"releaseGlobally\0"));
            }
        }
    }
}

impl PasteboardRef {
    pub fn general() -> Self {
        Self { unique_pb: None }
    }

    #[cfg(test)]
    pub fn unique_for_test() -> Option<Self> {
        let _guard = PASTEBOARD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _pool = AutoreleasePool::push();
            let pb = msg_0(cls(b"NSPasteboard\0"), sel(b"pasteboardWithUniqueName\0"));
            if pb.is_null() {
                return None;
            }
            let retained = msg_0(pb, sel(b"retain\0"));
            Some(Self {
                unique_pb: Some(retained),
            })
        }
    }

    pub fn is_general(&self) -> bool {
        self.unique_pb.is_none()
    }

    unsafe fn target(&self) -> Id {
        match self.unique_pb {
            Some(pb) => pb,
            None => unsafe { msg_0(cls(b"NSPasteboard\0"), sel(b"generalPasteboard\0")) },
        }
    }

    pub fn change_count(&self) -> u64 {
        let _guard = PASTEBOARD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _pool = AutoreleasePool::push();
            let pb = self.target();
            if pb.is_null() {
                return 0;
            }
            msg_0_isize(pb, sel(b"changeCount\0")).max(0) as u64
        }
    }

    pub fn snapshot(&self, max_bytes: usize) -> (ClipboardSnapshot, bool) {
        let _guard = PASTEBOARD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _pool = AutoreleasePool::push();
            let pb = self.target();
            if pb.is_null() {
                return (
                    ClipboardSnapshot {
                        change_count: 0,
                        items: Vec::new(),
                    },
                    true,
                );
            }
            let cc = msg_0_isize(pb, sel(b"changeCount\0")).max(0) as u64;
            let items_arr = msg_0(pb, sel(b"pasteboardItems\0"));
            if items_arr.is_null() {
                return (
                    ClipboardSnapshot {
                        change_count: cc,
                        items: Vec::new(),
                    },
                    true,
                );
            }
            let item_count = msg_0_usize(items_arr, sel(b"count\0"));
            let was_empty = item_count == 0;
            let mut total = 0usize;
            let mut items = Vec::new();
            let sel_obj_at = sel(b"objectAtIndex:\0");
            let sel_types = sel(b"types\0");
            let sel_count = sel(b"count\0");
            let sel_utf8 = sel(b"UTF8String\0");
            let sel_data_for_type = sel(b"dataForType:\0");
            let sel_length = sel(b"length\0");
            let sel_bytes = sel(b"bytes\0");

            for i in 0..item_count {
                let item = msg_1_usize(items_arr, sel_obj_at, i);
                if item.is_null() {
                    continue;
                }
                let types_arr = msg_0(item, sel_types);
                if types_arr.is_null() {
                    continue;
                }
                let type_count = msg_0_usize(types_arr, sel_count);
                for j in 0..type_count {
                    let ns_type = msg_1_usize(types_arr, sel_obj_at, j);
                    if ns_type.is_null() {
                        continue;
                    }
                    let cstr = msg_0_cstr(ns_type, sel_utf8);
                    if cstr.is_null() {
                        continue;
                    }
                    let uti = CStr::from_ptr(cstr).to_string_lossy();
                    if super::is_sensitive_pasteboard_type(&uti) {
                        return (
                            ClipboardSnapshot {
                                change_count: cc,
                                items: Vec::new(),
                            },
                            true,
                        );
                    }
                }
            }

            for i in 0..item_count {
                let item = msg_1_usize(items_arr, sel_obj_at, i);
                if item.is_null() {
                    continue;
                }
                let types_arr = msg_0(item, sel_types);
                if types_arr.is_null() {
                    continue;
                }
                let type_count = msg_0_usize(types_arr, sel_count);
                let mut item_bytes = 0usize;
                let mut types_and_bytes = Vec::new();
                let mut exceeded = false;
                for j in 0..type_count {
                    let ns_type = msg_1_usize(types_arr, sel_obj_at, j);
                    if ns_type.is_null() {
                        continue;
                    }
                    let cstr = msg_0_cstr(ns_type, sel_utf8);
                    if cstr.is_null() {
                        continue;
                    }
                    let uti = CStr::from_ptr(cstr).to_string_lossy().into_owned();
                    let ns_data = msg_1_id(item, sel_data_for_type, ns_type);
                    if ns_data.is_null() {
                        continue;
                    }
                    let len = msg_0_usize(ns_data, sel_length);
                    if total.saturating_add(item_bytes).saturating_add(len) > max_bytes {
                        exceeded = true;
                        break;
                    }
                    let ptr = msg_0_bytes(ns_data, sel_bytes);
                    let bytes = if len == 0 || ptr.is_null() {
                        Vec::new()
                    } else {
                        std::slice::from_raw_parts(ptr, len).to_vec()
                    };
                    item_bytes += len;
                    types_and_bytes.push((uti, bytes));
                }
                if exceeded {
                    break;
                }
                if !types_and_bytes.is_empty() {
                    total += item_bytes;
                    items.push(ClipboardItemSnapshot { types_and_bytes });
                }
            }
            (
                ClipboardSnapshot {
                    change_count: cc,
                    items,
                },
                was_empty,
            )
        }
    }

    pub(crate) fn require_objc_object(
        ptr: *mut std::ffi::c_void,
        what: &str,
    ) -> Result<*mut std::ffi::c_void, String> {
        if ptr.is_null() {
            Err(format!("{what} allocation failed"))
        } else {
            Ok(ptr)
        }
    }

    pub fn clear_contents(&self) -> Result<(), String> {
        let _guard = PASTEBOARD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _pool = AutoreleasePool::push();
            let pb = self.target();
            if pb.is_null() {
                return Err("NSPasteboard unavailable".into());
            }
            let _ = msg_0_isize(pb, sel(b"clearContents\0"));
            Ok(())
        }
    }

    pub fn write_items(&self, items: &[ClipboardItemSnapshot]) -> Result<u64, String> {
        let _guard = PASTEBOARD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _pool = AutoreleasePool::push();
            let pb = self.target();
            if pb.is_null() {
                return Err("NSPasteboard unavailable".into());
            }
            let _ = msg_0_isize(pb, sel(b"clearContents\0"));
            if items.is_empty() {
                return Ok(msg_0_isize(pb, sel(b"changeCount\0")).max(0) as u64);
            }
            let arr = Self::require_objc_object(
                msg_1_usize(
                    cls(b"NSMutableArray\0"),
                    sel(b"arrayWithCapacity:\0"),
                    items.len(),
                ),
                "NSMutableArray",
            )?;
            let sel_alloc = sel(b"alloc\0");
            let sel_new = sel(b"new\0");
            let sel_autorelease = sel(b"autorelease\0");
            let sel_init_utf8 = sel(b"initWithBytes:length:encoding:\0");
            let sel_data_bytes = sel(b"dataWithBytes:length:\0");
            let sel_set_data = sel(b"setData:forType:\0");
            let sel_add_object = sel(b"addObject:\0");
            let cls_pb_item = cls(b"NSPasteboardItem\0");
            let cls_nsstring = cls(b"NSString\0");
            let cls_nsdata = cls(b"NSData\0");

            for snap_item in items {
                let pb_item =
                    Self::require_objc_object(msg_0(cls_pb_item, sel_new), "NSPasteboardItem")?;
                let _ = msg_0(pb_item, sel_autorelease);
                for (uti, bytes) in &snap_item.types_and_bytes {
                    let ns_type_alloc = msg_0(cls_nsstring, sel_alloc);
                    let ns_type = msg_3_ptr_usize_usize(
                        ns_type_alloc,
                        sel_init_utf8,
                        if uti.is_empty() {
                            std::ptr::null()
                        } else {
                            uti.as_ptr()
                        },
                        uti.len(),
                        4,
                    );
                    if ns_type.is_null() {
                        continue;
                    }
                    let _ = msg_0(ns_type, sel_autorelease);
                    let ns_data = msg_2_ptr_usize(
                        cls_nsdata,
                        sel_data_bytes,
                        if bytes.is_empty() {
                            std::ptr::null()
                        } else {
                            bytes.as_ptr()
                        },
                        bytes.len(),
                    );
                    if ns_data.is_null() {
                        continue;
                    }
                    let _ = msg_2_id_id_bool(pb_item, sel_set_data, ns_data, ns_type);
                }
                msg_1_id_void(arr, sel_add_object, pb_item);
            }
            let wrote = msg_1_id_bool(pb, sel(b"writeObjects:\0"), arr);
            if wrote == 0 {
                return Err("NSPasteboard writeObjects failed".into());
            }
            Ok(msg_0_isize(pb, sel(b"changeCount\0")).max(0) as u64)
        }
    }
}
