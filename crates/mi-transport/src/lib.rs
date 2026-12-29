pub mod budget;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use tokio::sync::{broadcast, mpsc};
#[cfg(unix)]
mod user_command;
#[cfg(unix)]
pub use user_command::{Activation, ActivationPayload, UserCommandReceiver};
#[derive(Debug, Clone, thiserror::Error)]
pub enum TransportError {
    #[error("设备已断开")]
    Disconnected,
    #[error("设备 I/O 失败（原因未确认）：{0}")]
    Unavailable(String),
    #[error("仅支持 USB；连接类型待确认")]
    Unsupported,
    #[error("只能独占 Creator Micro 2 的 USB 专用接口")]
    ExclusiveVendorInterfaceRequired,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TransportHint {
    Usb,
    Bluetooth,
    Unknown,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsagePair {
    pub page: u16,
    pub usage: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetKeyboard {
    pub vendor_id: u16,
    pub product_id: u16,
    pub location_id: u32,
    pub usb_parent: u64,
    pub vendor_path: String,
}

pub fn discover_target_keyboard() -> Result<TargetKeyboard, TransportError> {
    discover_target_keyboard_preferred(None)
}

pub fn discover_target_keyboard_preferred(
    preferred_serial: Option<&str>,
) -> Result<TargetKeyboard, TransportError> {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn mi_keyboard_identity(
                preferred_serial: *const std::ffi::c_char,
                callback: extern "C" fn(*mut std::ffi::c_void, u32, u64, u64),
                context: *mut std::ffi::c_void,
            ) -> i32;
        }
        extern "C" fn found(
            context: *mut std::ffi::c_void,
            location: u32,
            parent: u64,
            vendor: u64,
        ) {
            let result = unsafe { &mut *(context as *mut Option<TargetKeyboard>) };
            *result = Some(TargetKeyboard {
                vendor_id: 0x303a,
                product_id: 0x8298,
                location_id: location,
                usb_parent: parent,
                vendor_path: format!("DevSrvsID:{vendor}"),
            });
        }
        let preferred_cstr = preferred_serial
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| std::ffi::CString::new(s).ok());
        let preferred_ptr = preferred_cstr
            .as_ref()
            .map_or(std::ptr::null(), |s| s.as_ptr());
        let mut result = None;
        let status = unsafe {
            mi_keyboard_identity(
                preferred_ptr,
                found,
                &mut result as *mut _ as *mut std::ffi::c_void,
            )
        };
        if status == 0 {
            if let Some(result) = result {
                return Ok(result);
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = preferred_serial;
    Err(TransportError::Unavailable(
        "未确认唯一 Creator Micro 2 的标准键盘描述符、USB 位置及专用接口".into(),
    ))
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HidCandidate {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub usage_pairs: Vec<UsagePair>,
    pub transport_hint: TransportHint,
    pub product: String,
    pub path: String,
    #[serde(default)]
    pub serial_number: Option<String>,
    #[serde(default)]
    pub location_id: Option<u32>,
}
pub fn is_candidate(d: &HidCandidate) -> bool {
    d.vid == 0x303a
        && matches!(d.pid, 0x8297 | 0x8298)
        && d.transport_hint == TransportHint::Usb
        && (d
            .usage_pairs
            .iter()
            .any(|p| p.page == 0xff00 && p.usage == 1)
            || (d.usage_pairs.is_empty() && d.usage_page == 0xff00 && d.usage == 1))
}
pub fn is_exclusive_vendor_candidate(d: &HidCandidate) -> bool {
    d.vid == 0x303a
        && d.pid == 0x8298
        && d.transport_hint == TransportHint::Usb
        && d.usage_page == 0xff00
        && d.usage == 1
        && d.usage_pairs
            .iter()
            .all(|p| p.page == 0xff00 && p.usage == 1)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkBackend {
    Unverified,
    MacHidapi267Numbered,
    #[cfg(feature = "synthetic-backend")]
    SyntheticNumbered,
}
#[async_trait::async_trait]
pub trait HidLink: Send + Sync {
    fn backend(&self) -> LinkBackend {
        LinkBackend::Unverified
    }
    fn is_exclusive_vendor(&self) -> bool {
        false
    }
    async fn write(&self, report: &[u8]) -> Result<(), TransportError>;
    async fn write_batch(&self, reports: &[Vec<u8>]) -> Result<(), TransportError> {
        for report in reports {
            self.write(report).await?;
        }
        Ok(())
    }

    async fn read(&self) -> Result<Vec<u8>, TransportError>;
    fn close(&self);
}
pub trait HidTransport: Send + Sync {
    fn enumerate(&self) -> Result<Vec<HidCandidate>, TransportError>;
    #[cfg(feature = "synthetic-backend")]
    fn set_synthetic_discovery(&self, _state: u8) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    #[cfg(feature = "synthetic-backend")]
    fn set_synthetic_identity(&self, _scenario: u8) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    #[cfg(feature = "synthetic-backend")]
    fn set_synthetic_config(&self, _scenario: u8) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    #[cfg(feature = "synthetic-backend")]
    fn synthetic_requests(&self) -> Vec<String> {
        vec![]
    }
    #[cfg(feature = "synthetic-backend")]
    fn emit_synthetic_input(&self, _count: u16) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    #[cfg(feature = "synthetic-backend")]
    fn emit_synthetic_input_case(&self, _input_case: u8) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    #[cfg(feature = "synthetic-backend")]
    fn emit_synthetic_binding(
        &self,
        _binding_id: &str,
        _pressed: bool,
    ) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    fn subscribe(&self) -> broadcast::Receiver<()>;
    fn stop_discovery(&self) {}
    fn open(&self, id: &str) -> Result<Arc<dyn HidLink>, TransportError>;
}
#[cfg(target_os = "macos")]
#[repr(C)]
struct MiWatchState {
    _private: [u8; 0],
}

#[cfg(target_os = "macos")]
struct WatchHandle {
    raw: *mut MiWatchState,
}

#[cfg(target_os = "macos")]
unsafe impl Send for WatchHandle {}
#[cfg(target_os = "macos")]
unsafe impl Sync for WatchHandle {}

#[cfg(target_os = "macos")]
impl WatchHandle {
    fn new() -> Option<Self> {
        let raw = unsafe { mi_watch_state_new() };
        (!raw.is_null()).then_some(Self { raw })
    }

    fn stop(&self) {
        unsafe { mi_watch_stop(self.raw) };
    }
}

#[cfg(target_os = "macos")]
impl Drop for WatchHandle {
    fn drop(&mut self) {
        unsafe { mi_watch_state_free(self.raw) };
    }
}

#[cfg(target_os = "macos")]
extern "C" {
    fn mi_enumerate(
        callback: extern "C" fn(
            *mut std::ffi::c_void,
            u16,
            u16,
            u16,
            u16,
            *const u16,
            usize,
            *const std::ffi::c_char,
            *const std::ffi::c_char,
            *const std::ffi::c_char,
            *const std::ffi::c_char,
            u32,
        ),
        context: *mut std::ffi::c_void,
    ) -> i32;
    fn mi_watch_state_new() -> *mut MiWatchState;
    fn mi_watch_stop(state: *mut MiWatchState);
    fn mi_watch_state_free(state: *mut MiWatchState);
    fn mi_watch(
        state: *mut MiWatchState,
        changed: extern "C" fn(*mut std::ffi::c_void),
        context: *mut std::ffi::c_void,
    );
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum MacHidAccess {
    Shared,
    ExclusiveVendor,
}

#[cfg(target_os = "macos")]
#[derive(Default)]
struct VendorLease {
    owner: Option<(String, Arc<MacDeviceOwner>)>,
    active: Option<std::sync::Weak<MacLink>>,
}

#[cfg(target_os = "macos")]
impl VendorLease {
    fn retain_stage(&mut self, path: Option<&str>) {
        if self
            .owner
            .as_ref()
            .is_some_and(|(id, _)| Some(id.as_str()) != path)
        {
            self.release();
        }
    }

    fn release(&mut self) {
        if let Some((_, owner)) = self.owner.take() {
            owner.release();
        }
        if let Some(link) = self.active.take().and_then(|link| link.upgrade()) {
            link.close();
        }
    }

    fn stage(
        &mut self,
        path: Option<&str>,
        open: impl FnOnce(&str) -> Result<Arc<MacDeviceOwner>, TransportError>,
    ) -> Result<(), TransportError> {
        self.retain_stage(path);
        let Some(path) = path else { return Ok(()) };
        if self.owner.is_none() {
            self.owner = Some((path.to_owned(), open(path)?));
        }
        Ok(())
    }

    fn handoff(
        &mut self,
        path: &str,
        open: impl FnOnce(&str) -> Result<Arc<MacDeviceOwner>, TransportError>,
    ) -> Result<Arc<MacLink>, TransportError> {
        self.stage(Some(path), open)?;
        if self
            .active
            .as_ref()
            .and_then(|link| link.upgrade())
            .is_some_and(|link| !link.closed.load(Ordering::Acquire))
        {
            return Err(TransportError::Unavailable(
                "USB 专用接口已由当前会话持有".into(),
            ));
        }
        let owner = self.owner.as_ref().unwrap().1.clone();
        owner.drain_queued_reports()?;
        let link = Arc::new(MacLink::new(owner));
        self.active = Some(Arc::downgrade(&link));
        Ok(link)
    }
}

#[cfg(target_os = "macos")]
impl Drop for VendorLease {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(target_os = "macos")]
type WatcherEntry = (
    Arc<AtomicBool>,
    Arc<WatchHandle>,
    std::thread::JoinHandle<()>,
);
#[cfg(not(target_os = "macos"))]
type WatcherEntry = (Arc<AtomicBool>, std::thread::JoinHandle<()>);

type HotplugWakerList = Arc<Mutex<Vec<(u64, Arc<dyn Fn() + Send + Sync>)>>>;

pub struct MacTransport {
    access: MacHidAccess,
    events: broadcast::Sender<()>,
    watcher: Mutex<Option<WatcherEntry>>,
    hotplug_generation: Arc<AtomicU64>,
    hotplug_wakers: HotplugWakerList,
    next_waker_id: AtomicU64,
    #[cfg(target_os = "macos")]
    vendor_lease: Option<Arc<Mutex<VendorLease>>>,
}
impl Default for MacTransport {
    fn default() -> Self {
        Self::new()
    }
}
impl MacTransport {
    pub fn new() -> Self {
        Self::with_access(MacHidAccess::Shared)
    }

    pub fn exclusive_vendor() -> Self {
        Self::with_access(MacHidAccess::ExclusiveVendor)
    }

    pub fn is_exclusive_vendor(&self) -> bool {
        self.access == MacHidAccess::ExclusiveVendor
    }

    pub fn hotplug_generation(&self) -> u64 {
        self.hotplug_generation.load(Ordering::Acquire)
    }

    pub fn register_hotplug_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) -> u64 {
        self.start_watching();
        let id = self.next_waker_id.fetch_add(1, Ordering::AcqRel);
        self.hotplug_wakers.lock().unwrap().push((id, waker));
        id
    }

    pub fn unregister_hotplug_waker(&self, id: u64) {
        self.hotplug_wakers
            .lock()
            .unwrap()
            .retain(|(entry_id, _)| *entry_id != id);
    }

    fn notify_hotplug(generation: &AtomicU64, wakers: &HotplugWakerList) {
        generation.fetch_add(1, Ordering::AcqRel);
        let callbacks: Vec<Arc<dyn Fn() + Send + Sync>> = wakers
            .lock()
            .unwrap()
            .iter()
            .map(|(_, cb)| Arc::clone(cb))
            .collect();
        for cb in callbacks {
            cb();
        }
    }

    pub fn has_vendor_lease(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.vendor_lease
                .as_ref()
                .is_some_and(|lease| lease.lock().unwrap().is_open())
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    fn with_access(access: MacHidAccess) -> Self {
        let (events, _) = broadcast::channel(16);
        Self {
            access,
            events,
            watcher: Mutex::new(None),
            hotplug_generation: Arc::new(AtomicU64::new(0)),
            hotplug_wakers: Arc::new(Mutex::new(Vec::new())),
            next_waker_id: AtomicU64::new(1),
            #[cfg(target_os = "macos")]
            vendor_lease: (access == MacHidAccess::ExclusiveVendor)
                .then(|| Arc::new(Mutex::new(VendorLease::default()))),
        }
    }
    fn start_watching(&self) {
        let mut watcher = self.watcher.lock().unwrap();
        if watcher.is_some() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            let Some(watch_handle) = WatchHandle::new().map(Arc::new) else {
                return;
            };
            let stop = Arc::new(AtomicBool::new(false));
            let thread_stop = stop.clone();
            let thread_watch = watch_handle.clone();
            let events = self.events.clone();
            let vendor_lease = self.vendor_lease.clone();
            let hotplug_generation = Arc::clone(&self.hotplug_generation);
            let hotplug_wakers = Arc::clone(&self.hotplug_wakers);
            let thread = std::thread::spawn(move || {
                if let Some(lease) = vendor_lease {
                    let (changes, pending) = std::sync::mpsc::sync_channel::<()>(1);
                    std::thread::scope(|scope| {
                        let stop = &thread_stop;
                        let hotplug_generation = &hotplug_generation;
                        let hotplug_wakers = &hotplug_wakers;
                        scope.spawn(move || {
                            while pending.recv().is_ok() && !stop.load(Ordering::Acquire) {
                                for attempt in 0..4 {
                                    let result = {
                                        let mut lease = lease.lock().unwrap();
                                        enumerate_mac().and_then(|devices| {
                                            let path = lease.retained_or_unique_vendor(&devices);
                                            lease.stage(path, open_vendor)
                                        })
                                    };
                                    if result.is_ok() || stop.load(Ordering::Acquire) {
                                        break;
                                    }
                                    std::thread::sleep(std::time::Duration::from_millis(
                                        15 * (attempt + 1),
                                    ));
                                }
                                let _ = events.send(());
                                MacTransport::notify_hotplug(hotplug_generation, hotplug_wakers);
                            }
                        });
                        unsafe {
                            mi_watch(
                                thread_watch.raw,
                                vendor_discovery_changed,
                                &changes as *const _ as *mut std::ffi::c_void,
                            );
                        }
                        drop(changes);
                    });
                } else {
                    struct SharedWatchCtx {
                        events: broadcast::Sender<()>,
                        hotplug_generation: Arc<AtomicU64>,
                        hotplug_wakers: HotplugWakerList,
                    }
                    extern "C" fn shared_discovery_changed(context: *mut std::ffi::c_void) {
                        let ctx = unsafe { &*(context as *const SharedWatchCtx) };
                        let _ = ctx.events.send(());
                        MacTransport::notify_hotplug(&ctx.hotplug_generation, &ctx.hotplug_wakers);
                    }
                    let ctx = SharedWatchCtx {
                        events,
                        hotplug_generation,
                        hotplug_wakers,
                    };
                    unsafe {
                        mi_watch(
                            thread_watch.raw,
                            shared_discovery_changed,
                            &ctx as *const _ as *mut std::ffi::c_void,
                        );
                    }
                }
            });
            *watcher = Some((stop, watch_handle, thread));
        }
    }
    fn stop_watching(&self) {
        let mut watcher = self.watcher.lock().unwrap();
        #[cfg(target_os = "macos")]
        if let Some((stop, watch_handle, thread)) = watcher.take() {
            stop.store(true, Ordering::SeqCst);
            watch_handle.stop();
            let _ = thread.join();
        }
        #[cfg(not(target_os = "macos"))]
        if let Some((stop, thread)) = watcher.take() {
            stop.store(true, Ordering::SeqCst);
            let _ = thread.join();
        }
        #[cfg(target_os = "macos")]
        if let Some(lease) = &self.vendor_lease {
            lease.lock().unwrap().release();
        }
    }
}
impl Drop for MacTransport {
    fn drop(&mut self) {
        self.stop_watching();
    }
}
#[cfg(target_os = "macos")]
extern "C" fn vendor_discovery_changed(context: *mut std::ffi::c_void) {
    let changes = unsafe { &*(context as *const std::sync::mpsc::SyncSender<()>) };
    let _ = changes.try_send(());
}

#[cfg(target_os = "macos")]
fn unique_vendor(devices: &[HidCandidate]) -> Option<&HidCandidate> {
    let mut candidates = devices.iter().filter(|d| is_exclusive_vendor_candidate(d));
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

#[cfg(target_os = "macos")]
impl VendorLease {
    fn retained_or_unique_vendor<'a>(&self, devices: &'a [HidCandidate]) -> Option<&'a str> {
        if let Some((held_id, _)) = &self.owner {
            if let Some(retained) = devices
                .iter()
                .find(|d| d.path == *held_id && is_exclusive_vendor_candidate(d))
            {
                return Some(retained.path.as_str());
            }
        }
        unique_vendor(devices).map(|d| d.path.as_str())
    }

    fn is_open(&self) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|(_, owner)| owner.has_device())
    }
}

#[cfg(target_os = "macos")]
fn open_vendor(path: &str) -> Result<Arc<MacDeviceOwner>, TransportError> {
    MacDeviceOwner::open(path, true).map(Arc::new)
}

#[cfg(target_os = "macos")]
extern "C" fn discovered(
    context: *mut std::ffi::c_void,
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    pairs: *const u16,
    count: usize,
    transport: *const std::ffi::c_char,
    product: *const std::ffi::c_char,
    path: *const std::ffi::c_char,
    serial: *const std::ffi::c_char,
    location_id: u32,
) {
    unsafe {
        let string = |p| std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned();
        let serial_raw = if serial.is_null() {
            String::new()
        } else {
            string(serial)
        };
        let serial_trimmed = serial_raw.trim();
        let serial_number = (!serial_trimmed.is_empty()).then(|| serial_trimmed.to_owned());
        let candidate = HidCandidate {
            vid,
            pid,
            usage_page,
            usage,
            usage_pairs: std::slice::from_raw_parts(pairs, count * 2)
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| UsagePair {
                    page: p[0],
                    usage: p[1],
                })
                .collect(),
            transport_hint: match string(transport).as_str() {
                "USB" => TransportHint::Usb,
                "Bluetooth" | "Bluetooth Low Energy" => TransportHint::Bluetooth,
                _ => TransportHint::Unknown,
            },
            product: string(product),
            path: string(path),
            serial_number,
            location_id: (location_id != 0).then_some(location_id),
        };
        if is_candidate(&candidate) {
            (*(context as *mut Vec<HidCandidate>)).push(candidate);
        }
    }
}

#[cfg(target_os = "macos")]
fn enumerate_mac() -> Result<Vec<HidCandidate>, TransportError> {
    let mut devices: Vec<HidCandidate> = Vec::new();
    let result =
        unsafe { mi_enumerate(discovered, &mut devices as *mut _ as *mut std::ffi::c_void) };
    if result != 0 {
        return Err(TransportError::Unavailable("系统 HID 枚举失败".into()));
    }
    devices.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(devices)
}

impl HidTransport for MacTransport {
    fn enumerate(&self) -> Result<Vec<HidCandidate>, TransportError> {
        #[cfg(target_os = "macos")]
        {
            enumerate_mac()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(TransportError::Unsupported)
        }
    }

    fn subscribe(&self) -> broadcast::Receiver<()> {
        let receiver = self.events.subscribe();
        self.start_watching();
        receiver
    }
    fn stop_discovery(&self) {
        self.stop_watching();
    }
    fn open(&self, id: &str) -> Result<Arc<dyn HidLink>, TransportError> {
        #[cfg(target_os = "macos")]
        if let Some(lease) = &self.vendor_lease {
            let mut lease = lease.lock().unwrap();
            let devices = self.enumerate()?;
            let requested = devices
                .iter()
                .find(|d| d.path == id && is_exclusive_vendor_candidate(d))
                .map(|d| d.path.as_str());
            if requested != Some(id) {
                let retained = lease.retained_or_unique_vendor(&devices);
                lease.retain_stage(retained);
                return Err(TransportError::ExclusiveVendorInterfaceRequired);
            }
            return Ok(lease.handoff(id, open_vendor)?);
        }
        let d = self
            .enumerate()?
            .into_iter()
            .find(|d| d.path == id)
            .ok_or(TransportError::Disconnected)?;
        let exclusive = self.access == MacHidAccess::ExclusiveVendor;
        if exclusive && !is_exclusive_vendor_candidate(&d) {
            return Err(TransportError::ExclusiveVendorInterfaceRequired);
        }
        if d.transport_hint != TransportHint::Usb || d.pid != 0x8298 {
            return Err(TransportError::Unsupported);
        }
        #[cfg(target_os = "macos")]
        {
            Ok(Arc::new(MacLink::open(id, exclusive)?))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(TransportError::Unsupported)
        }
    }
}

#[cfg(all(target_os = "macos", test))]
struct HidOpenRequest<D> {
    path: std::ffi::CString,
    exclusive: bool,
    reply: std::sync::mpsc::SyncSender<Result<D, TransportError>>,
}

#[cfg(all(target_os = "macos", test))]
struct HidOpenOwner<D> {
    requests: std::sync::mpsc::SyncSender<HidOpenRequest<D>>,
}

#[cfg(all(target_os = "macos", test))]
impl<D: Send + 'static> HidOpenOwner<D> {
    fn start(
        mut open: impl FnMut(&std::ffi::CStr, bool) -> Result<D, TransportError> + Send + 'static,
    ) -> Result<Self, TransportError> {
        let (requests, pending) = std::sync::mpsc::sync_channel::<HidOpenRequest<D>>(1);
        std::thread::Builder::new()
            .name("mi-hid-open".into())
            .spawn(move || {
                while let Ok(request) = pending.recv() {
                    let _ = request.reply.send(open(&request.path, request.exclusive));
                }
            })
            .map_err(|e| TransportError::Unavailable(e.to_string()))?;
        Ok(Self { requests })
    }

    fn open(&self, path: std::ffi::CString, exclusive: bool) -> Result<D, TransportError> {
        let (reply, result) = std::sync::mpsc::sync_channel(1);
        self.requests
            .send(HidOpenRequest {
                path,
                exclusive,
                reply,
            })
            .map_err(|_| TransportError::Unavailable("HID 打开线程已退出".into()))?;
        result
            .recv()
            .map_err(|_| TransportError::Unavailable("HID 打开结果未返回".into()))?
    }
}

#[cfg(target_os = "macos")]
const MAX_QUEUED_HID_REPORTS: usize = 64;

#[cfg(target_os = "macos")]
#[derive(Default)]
struct ReportQueueState {
    reports: VecDeque<Vec<u8>>,
    disconnected: bool,
}

#[cfg(target_os = "macos")]
pub(crate) struct MacReportQueue {
    state: Mutex<ReportQueueState>,
    notify: tokio::sync::Notify,
}

#[cfg(target_os = "macos")]
impl MacReportQueue {
    async fn read_until_closed(
        &self,
        closed: &AtomicBool,
        close_notify: &tokio::sync::Notify,
    ) -> Result<Vec<u8>, TransportError> {
        loop {
            let report_notified = self.notify.notified();
            let close_notified = close_notify.notified();
            tokio::pin!(report_notified);
            tokio::pin!(close_notified);
            report_notified.as_mut().enable();
            close_notified.as_mut().enable();

            if closed.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            if let Some(report) = self.try_pop()? {
                return Ok(report);
            }
            tokio::select! {
                _ = close_notified => {
                    return Err(TransportError::Disconnected);
                }
                _ = report_notified => {}
            }
        }
    }

    fn new() -> Self {
        Self {
            state: Mutex::new(ReportQueueState::default()),
            notify: tokio::sync::Notify::new(),
        }
    }

    pub(crate) fn push(&self, report: Vec<u8>) {
        let mut state = self.state.lock().unwrap();
        if state.disconnected {
            return;
        }
        if state.reports.len() >= MAX_QUEUED_HID_REPORTS {
            state.reports.pop_front();
        }
        state.reports.push_back(report);
        drop(state);
        self.notify.notify_one();
    }

    pub(crate) fn mark_disconnected(&self) {
        let mut state = self.state.lock().unwrap();
        state.disconnected = true;
        drop(state);
        self.notify.notify_waiters();
    }

    fn clear(&self) {
        self.state.lock().unwrap().reports.clear();
    }

    fn try_pop(&self) -> Result<Option<Vec<u8>>, TransportError> {
        let mut state = self.state.lock().unwrap();
        if let Some(report) = state.reports.pop_front() {
            return Ok(Some(report));
        }
        if state.disconnected {
            return Err(TransportError::Disconnected);
        }
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
#[repr(C)]
struct MiHidDevice {
    _private: [u8; 0],
}

#[cfg(target_os = "macos")]
extern "C" {
    fn mi_hid_open(
        path: *const std::ffi::c_char,
        exclusive: bool,
        on_report: extern "C" fn(*mut std::ffi::c_void, *const u8, usize),
        on_disconnect: extern "C" fn(*mut std::ffi::c_void),
        cb_context: *mut std::ffi::c_void,
        out_ioreturn: *mut i32,
    ) -> *mut MiHidDevice;
    fn mi_hid_write(
        dev: *mut MiHidDevice,
        data: *const u8,
        len: usize,
        out_ioreturn: *mut i32,
    ) -> isize;
    fn mi_hid_close(dev: *mut MiHidDevice);
}

#[cfg(target_os = "macos")]
struct NativeCallbackContext {
    queue: Arc<MacReportQueue>,
}

#[cfg(target_os = "macos")]
extern "C" fn native_hid_on_report(context: *mut std::ffi::c_void, data: *const u8, len: usize) {
    if context.is_null() || data.is_null() || len == 0 {
        return;
    }
    let ctx = unsafe { &*(context as *const NativeCallbackContext) };
    let bytes = unsafe { std::slice::from_raw_parts(data, len) }.to_vec();
    ctx.queue.push(bytes);
}

#[cfg(target_os = "macos")]
extern "C" fn native_hid_on_disconnect(context: *mut std::ffi::c_void) {
    if context.is_null() {
        return;
    }
    let ctx = unsafe { &*(context as *const NativeCallbackContext) };
    ctx.queue.mark_disconnected();
}

#[cfg(target_os = "macos")]
struct NativeMacHidDevice {
    raw: *mut MiHidDevice,
    cb_ctx: *mut NativeCallbackContext,
}

#[cfg(target_os = "macos")]
unsafe impl Send for NativeMacHidDevice {}

#[cfg(target_os = "macos")]
impl Drop for NativeMacHidDevice {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // `mi_hid_close` joins the CFRunLoop I/O thread before returning, so no
            // callbacks can access `cb_ctx` after this call completes.
            unsafe { mi_hid_close(self.raw) };
            self.raw = std::ptr::null_mut();
        }
        if !self.cb_ctx.is_null() {
            unsafe { drop(Box::from_raw(self.cb_ctx)) };
            self.cb_ctx = std::ptr::null_mut();
        }
    }
}

#[cfg(target_os = "macos")]
struct NativeHidOpenRequest {
    path: std::ffi::CString,
    exclusive: bool,
    queue: Arc<MacReportQueue>,
    reply: std::sync::mpsc::SyncSender<Result<NativeMacHidDevice, TransportError>>,
}

#[cfg(target_os = "macos")]
struct NativeHidOpenOwner {
    requests: std::sync::mpsc::SyncSender<NativeHidOpenRequest>,
}

#[cfg(target_os = "macos")]
impl NativeHidOpenOwner {
    fn start() -> Result<Self, TransportError> {
        let (requests, pending) = std::sync::mpsc::sync_channel::<NativeHidOpenRequest>(1);
        std::thread::Builder::new()
            .name("mi-hid-open".into())
            .spawn(move || {
                while let Ok(request) = pending.recv() {
                    let cb_ctx = Box::into_raw(Box::new(NativeCallbackContext {
                        queue: request.queue,
                    }));
                    let mut io_ret: i32 = 0;
                    let raw = unsafe {
                        mi_hid_open(
                            request.path.as_ptr(),
                            request.exclusive,
                            native_hid_on_report,
                            native_hid_on_disconnect,
                            cb_ctx as *mut std::ffi::c_void,
                            &mut io_ret,
                        )
                    };
                    let outcome = if raw.is_null() {
                        unsafe { drop(Box::from_raw(cb_ctx)) };
                        Err(TransportError::Unavailable(format!(
                            "IOHIDDeviceOpen 失败 (IOReturn=0x{:08X})",
                            io_ret as u32
                        )))
                    } else {
                        Ok(NativeMacHidDevice { raw, cb_ctx })
                    };
                    let _ = request.reply.send(outcome);
                }
            })
            .map_err(|e| TransportError::Unavailable(e.to_string()))?;
        Ok(Self { requests })
    }

    fn open(
        &self,
        path: std::ffi::CString,
        exclusive: bool,
        queue: Arc<MacReportQueue>,
    ) -> Result<NativeMacHidDevice, TransportError> {
        let (reply, result) = std::sync::mpsc::sync_channel(1);
        self.requests
            .send(NativeHidOpenRequest {
                path,
                exclusive,
                queue,
                reply,
            })
            .map_err(|_| TransportError::Unavailable("HID 打开线程已退出".into()))?;
        result
            .recv()
            .map_err(|_| TransportError::Unavailable("HID 打开结果未返回".into()))?
    }
}

#[cfg(target_os = "macos")]
fn open_hid_device(
    path: std::ffi::CString,
    exclusive: bool,
    queue: Arc<MacReportQueue>,
) -> Result<NativeMacHidDevice, TransportError> {
    static OWNER: std::sync::OnceLock<Result<NativeHidOpenOwner, TransportError>> =
        std::sync::OnceLock::new();
    OWNER
        .get_or_init(NativeHidOpenOwner::start)
        .as_ref()
        .map_err(Clone::clone)?
        .open(path, exclusive, queue)
}

#[cfg(target_os = "macos")]
trait HidDeviceIo: Send {
    fn write(&self, report: &[u8]) -> Result<usize, TransportError>;
}

#[cfg(target_os = "macos")]
impl HidDeviceIo for NativeMacHidDevice {
    fn write(&self, report: &[u8]) -> Result<usize, TransportError> {
        let mut io_ret: i32 = 0;
        let written = unsafe { mi_hid_write(self.raw, report.as_ptr(), report.len(), &mut io_ret) };
        if written == -2 {
            return Err(TransportError::Disconnected);
        }
        if written < 0 {
            return Err(TransportError::Unavailable(format!(
                "IOHIDDeviceSetReport 失败 (IOReturn=0x{:08X})",
                io_ret as u32
            )));
        }
        Ok(written as usize)
    }
}

#[cfg(target_os = "macos")]
struct MacDeviceOwner {
    device: Mutex<Option<Box<dyn HidDeviceIo>>>,
    queue: Arc<MacReportQueue>,
    has_device: AtomicBool,
    exclusive: bool,
}

#[cfg(target_os = "macos")]
impl MacDeviceOwner {
    fn from_boxed(
        device: Box<dyn HidDeviceIo>,
        queue: Arc<MacReportQueue>,
        exclusive: bool,
    ) -> Self {
        Self {
            device: Mutex::new(Some(device)),
            queue,
            has_device: AtomicBool::new(true),
            exclusive,
        }
    }

    fn open(id: &str, exclusive: bool) -> Result<Self, TransportError> {
        let path =
            std::ffi::CString::new(id).map_err(|e| TransportError::Unavailable(e.to_string()))?;
        let queue = Arc::new(MacReportQueue::new());
        let device = open_hid_device(path, exclusive, Arc::clone(&queue))?;
        Ok(Self::from_boxed(Box::new(device), queue, exclusive))
    }

    fn has_device(&self) -> bool {
        self.has_device.load(Ordering::Acquire)
    }

    fn release(&self) {
        self.has_device.store(false, Ordering::Release);
        self.queue.mark_disconnected();
        self.device.lock().unwrap().take();
    }

    fn drain_queued_reports(&self) -> Result<(), TransportError> {
        let device = self.device.lock().unwrap();
        if device.is_none() {
            return Err(TransportError::Disconnected);
        }
        self.queue.clear();
        Ok(())
    }
}

#[cfg(target_os = "macos")]
struct MacLink {
    owner: Arc<MacDeviceOwner>,
    closed: Arc<AtomicBool>,
    close_notify: Arc<tokio::sync::Notify>,
}

#[cfg(target_os = "macos")]
impl MacLink {
    fn disconnect_device(&self) {
        self.close();
        self.owner.release();
    }

    fn new(owner: Arc<MacDeviceOwner>) -> Self {
        Self {
            owner,
            closed: Arc::new(AtomicBool::new(false)),
            close_notify: Arc::new(tokio::sync::Notify::new()),
        }
    }

    fn open(id: &str, exclusive: bool) -> Result<Self, TransportError> {
        Ok(Self::new(Arc::new(MacDeviceOwner::open(id, exclusive)?)))
    }
}

#[cfg(target_os = "macos")]
#[async_trait::async_trait]
impl HidLink for MacLink {
    fn backend(&self) -> LinkBackend {
        LinkBackend::MacHidapi267Numbered
    }

    fn is_exclusive_vendor(&self) -> bool {
        self.owner.exclusive
    }

    async fn write(&self, report: &[u8]) -> Result<(), TransportError> {
        self.write_batch(&[report.to_vec()]).await
    }
    async fn write_batch(&self, reports: &[Vec<u8>]) -> Result<(), TransportError> {
        let owner = Arc::clone(&self.owner);
        let closed = Arc::clone(&self.closed);
        let reports = reports.to_vec();
        tokio::task::spawn_blocking(move || {
            let guard = owner.device.lock().unwrap();
            if closed.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            let dev = guard.as_ref().ok_or(TransportError::Disconnected)?;
            for bytes in reports {
                let sent = dev.write(&bytes)?;
                if sent != bytes.len() {
                    return Err(TransportError::Unavailable(
                        "short numbered report send".into(),
                    ));
                }
            }
            Ok(())
        })
        .await
        .map_err(|e| TransportError::Unavailable(e.to_string()))?
    }
    async fn read(&self) -> Result<Vec<u8>, TransportError> {
        self.owner
            .queue
            .read_until_closed(&self.closed, &self.close_notify)
            .await
    }
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.close_notify.notify_waiters();
        let mut device = self.owner.device.lock().unwrap();
        if !self.owner.exclusive {
            self.owner.has_device.store(false, Ordering::Release);
            self.owner.queue.mark_disconnected();
            device.take();
        }
    }
}

#[cfg(target_os = "macos")]
#[doc(hidden)]
pub struct EventDrivenMacLinkHarness {
    link: Arc<MacLink>,
    queue: Arc<MacReportQueue>,
}

#[cfg(target_os = "macos")]
impl EventDrivenMacLinkHarness {
    pub fn new() -> Self {
        struct NoopDevice;
        impl HidDeviceIo for NoopDevice {
            fn write(&self, report: &[u8]) -> Result<usize, TransportError> {
                Ok(report.len())
            }
        }
        let queue = Arc::new(MacReportQueue::new());
        let owner = Arc::new(MacDeviceOwner::from_boxed(
            Box::new(NoopDevice),
            Arc::clone(&queue),
            true,
        ));
        Self {
            link: Arc::new(MacLink::new(owner)),
            queue,
        }
    }

    pub fn link(&self) -> Arc<dyn HidLink> {
        self.link.clone()
    }

    pub fn inject_report(&self, report: Vec<u8>) {
        self.queue.push(report);
    }

    pub fn close(&self) {
        self.link.disconnect_device();
    }
}

#[cfg(target_os = "macos")]
impl Default for EventDrivenMacLinkHarness {
    fn default() -> Self {
        Self::new()
    }
}
pub struct MockLink {
    incoming: tokio::sync::Mutex<mpsc::UnboundedReceiver<Vec<u8>>>,
    pub inject: mpsc::UnboundedSender<Vec<u8>>,
    pub outgoing: mpsc::UnboundedSender<Vec<u8>>,
    closed: AtomicBool,
    changed: tokio::sync::Notify,
    pub writes: Mutex<Vec<(std::time::Instant, Vec<u8>)>>,
}
impl MockLink {
    pub fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<Vec<u8>>) {
        let (inject, incoming) = mpsc::unbounded_channel();
        let (outgoing, rx) = mpsc::unbounded_channel();
        (
            Arc::new(Self {
                incoming: tokio::sync::Mutex::new(incoming),
                inject,
                outgoing,
                closed: AtomicBool::new(false),
                changed: tokio::sync::Notify::new(),
                writes: Mutex::new(Vec::new()),
            }),
            rx,
        )
    }
}
#[async_trait::async_trait]
impl HidLink for MockLink {
    async fn write(&self, r: &[u8]) -> Result<(), TransportError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(TransportError::Disconnected);
        }
        self.writes
            .lock()
            .unwrap()
            .push((tokio::time::Instant::now().into_std(), r.to_vec()));
        self.outgoing
            .send(r.to_vec())
            .map_err(|_| TransportError::Disconnected)
    }
    async fn read(&self) -> Result<Vec<u8>, TransportError> {
        let notified = self.changed.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.closed.load(Ordering::SeqCst) {
            return Err(TransportError::Disconnected);
        }
        tokio::select! {_=notified=>Err(TransportError::Disconnected),v=async{self.incoming.lock().await.recv().await}=>v.ok_or(TransportError::Disconnected)}
    }
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.changed.notify_waiters();
    }
}
pub struct MockTransport {
    pub devices: Mutex<Vec<HidCandidate>>,
    pub files: Mutex<BTreeMap<String, Vec<u8>>>,
    pub link: Arc<MockLink>,
    events: broadcast::Sender<()>,
}
impl MockTransport {
    pub fn new(link: Arc<MockLink>) -> Self {
        let (events, _) = broadcast::channel(16);
        Self {
            devices: Mutex::new(Vec::new()),
            files: Mutex::new(BTreeMap::new()),
            link,
            events,
        }
    }
    pub fn set_devices(&self, ds: Vec<HidCandidate>) {
        *self.devices.lock().unwrap() = ds;
        let _ = self.events.send(());
    }
}
impl HidTransport for MockTransport {
    fn enumerate(&self) -> Result<Vec<HidCandidate>, TransportError> {
        Ok(self
            .devices
            .lock()
            .unwrap()
            .iter()
            .filter(|d| is_candidate(d))
            .cloned()
            .collect())
    }
    fn subscribe(&self) -> broadcast::Receiver<()> {
        self.events.subscribe()
    }
    fn open(&self, _: &str) -> Result<Arc<dyn HidLink>, TransportError> {
        Ok(self.link.clone())
    }
}
#[cfg(feature = "synthetic-backend")]
mod synthetic;
#[cfg(test)]
mod tests;
#[cfg(feature = "synthetic-backend")]
pub use synthetic::{SyntheticDiscovery, SyntheticFiles, SyntheticWriteResponse};
