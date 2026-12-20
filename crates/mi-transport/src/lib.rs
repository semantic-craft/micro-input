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
            self.vendor_lease.as_ref().is_some_and(|lease| {
                lease
                    .lock()
                    .unwrap()
                    .owner
                    .as_ref()
                    .is_some_and(|(_, owner)| owner.has_device())
            })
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
                                            let path = retained_or_unique_vendor(&lease, &devices);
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
fn retained_or_unique_vendor<'a>(
    lease: &VendorLease,
    devices: &'a [HidCandidate],
) -> Option<&'a str> {
    if let Some((held_id, _)) = &lease.owner {
        if let Some(retained) = devices
            .iter()
            .find(|d| d.path == *held_id && is_exclusive_vendor_candidate(d))
        {
            return Some(retained.path.as_str());
        }
    }
    unique_vendor(devices).map(|d| d.path.as_str())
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
                let retained = retained_or_unique_vendor(&lease, &devices);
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
        loop {
            let report_notified = self.owner.queue.notify.notified();
            let close_notified = self.close_notify.notified();
            tokio::pin!(report_notified);
            tokio::pin!(close_notified);
            report_notified.as_mut().enable();
            close_notified.as_mut().enable();

            if self.closed.load(Ordering::Acquire) {
                return Err(TransportError::Disconnected);
            }
            if let Some(report) = self.owner.queue.try_pop()? {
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
        self.link.close();
        self.link.owner.release();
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
            .push((std::time::Instant::now(), r.to_vec()));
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
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn hid_open_owner_survives_short_lived_callers_and_failed_opens() {
        let owner = Arc::new(
            HidOpenOwner::start(|path, exclusive| {
                if path.to_bytes() == b"reject" {
                    return Err(TransportError::Unavailable("open rejected".into()));
                }
                Ok((std::thread::current().id(), path.to_owned(), exclusive))
            })
            .unwrap(),
        );
        let mut worker = None;
        for (path, exclusive) in [("restore", true), ("reject", false), ("apply", true)] {
            let owner = owner.clone();
            let (caller, opened) = std::thread::spawn(move || {
                (
                    std::thread::current().id(),
                    owner.open(std::ffi::CString::new(path).unwrap(), exclusive),
                )
            })
            .join()
            .unwrap();
            if path == "reject" {
                assert!(
                    matches!(opened, Err(TransportError::Unavailable(reason)) if reason == "open rejected")
                );
                continue;
            }
            let (actual_worker, actual_path, actual_exclusive) = opened.unwrap();
            assert_ne!(actual_worker, caller);
            assert_eq!(*worker.get_or_insert(actual_worker), actual_worker);
            assert_eq!(actual_path.to_bytes(), path.as_bytes());
            assert_eq!(actual_exclusive, exclusive);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn abandoned_hid_open_reply_releases_handle_and_keeps_owner_available() {
        struct Opened(std::sync::mpsc::Sender<()>);
        impl Drop for Opened {
            fn drop(&mut self) {
                let _ = self.0.send(());
            }
        }
        let (closed, observed) = std::sync::mpsc::channel();
        let owner = HidOpenOwner::start(move |_, _| Ok(Opened(closed.clone()))).unwrap();
        let (reply, result) = std::sync::mpsc::sync_channel(1);
        drop(result);
        owner
            .requests
            .send(HidOpenRequest {
                path: std::ffi::CString::new("abandoned").unwrap(),
                exclusive: true,
                reply,
            })
            .unwrap();
        observed
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        drop(
            owner
                .open(std::ffi::CString::new("next").unwrap(), true)
                .unwrap(),
        );
        observed
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
    }

    #[cfg(target_os = "macos")]
    struct QueuedHidDevice {
        queue: Arc<MacReportQueue>,
        writes: Mutex<Vec<Vec<u8>>>,
        drops: std::sync::atomic::AtomicUsize,
    }

    #[cfg(target_os = "macos")]
    impl Default for QueuedHidDevice {
        fn default() -> Self {
            Self {
                queue: Arc::new(MacReportQueue::new()),
                writes: Mutex::new(Vec::new()),
                drops: std::sync::atomic::AtomicUsize::new(0),
            }
        }
    }

    #[cfg(target_os = "macos")]
    impl QueuedHidDevice {
        fn push_report(&self, report: Vec<u8>) {
            self.queue.push(report);
        }

        fn is_queue_empty(&self) -> bool {
            self.queue.state.lock().unwrap().reports.is_empty()
        }
    }

    #[cfg(target_os = "macos")]
    struct TestHidDevice(Arc<QueuedHidDevice>);

    #[cfg(target_os = "macos")]
    impl Drop for TestHidDevice {
        fn drop(&mut self) {
            self.0.drops.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[cfg(target_os = "macos")]
    impl HidDeviceIo for TestHidDevice {
        fn write(&self, report: &[u8]) -> Result<usize, TransportError> {
            self.0.writes.lock().unwrap().push(report.to_vec());
            Ok(report.len())
        }
    }

    #[cfg(target_os = "macos")]
    fn test_vendor_link(_: &str) -> Result<Arc<MacDeviceOwner>, TransportError> {
        Ok(test_vendor_owner(Arc::new(QueuedHidDevice::default())))
    }

    #[cfg(target_os = "macos")]
    fn test_vendor_owner(device: Arc<QueuedHidDevice>) -> Arc<MacDeviceOwner> {
        let queue = Arc::clone(&device.queue);
        Arc::new(MacDeviceOwner::from_boxed(
            Box::new(TestHidDevice(device)),
            queue,
            true,
        ))
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn staged_vendor_is_handed_off_once_without_reopening() {
        let mut lease = VendorLease::default();
        let first = test_vendor_link("device-a").unwrap();
        lease
            .stage(Some("device-a"), |_| Ok(first.clone()))
            .unwrap();
        let handed_off = lease
            .handoff("device-a", |_| panic!("must reuse the staged link"))
            .unwrap();
        assert!(Arc::ptr_eq(&first, &handed_off.owner));
        lease
            .stage(Some("device-a"), |_| {
                panic!("must leave the session link held")
            })
            .unwrap();
        assert!(lease
            .handoff("device-a", |_| panic!("must not seize a second time"))
            .is_err());
        handed_off.close();
        let replacement = lease
            .handoff("device-a", |_| panic!("must retain the seized handle"))
            .unwrap();
        assert!(Arc::ptr_eq(&first, &replacement.owner));
        handed_off.close();
        assert!(!replacement.closed.load(Ordering::Acquire));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn missing_or_ambiguous_vendor_invalidates_the_staged_link() {
        let mut lease = VendorLease::default();
        lease.stage(Some("device-a"), test_vendor_link).unwrap();
        let old = Arc::downgrade(&lease.owner.as_ref().unwrap().1);
        lease
            .stage(None, |_| panic!("must not open an unverified device"))
            .unwrap();
        assert!(old.upgrade().is_none());
        lease.stage(Some("device-b"), test_vendor_link).unwrap();
        assert!(lease
            .handoff("device-b", |_| panic!("must use only the new USB instance"))
            .unwrap()
            .is_exclusive_vendor());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn vendor_rotation_discards_queued_responses_and_partial_reports_without_releasing_owner()
    {
        let device = Arc::new(QueuedHidDevice::default());
        let owner = test_vendor_owner(device.clone());
        let mut lease = VendorLease::default();
        let old = lease.handoff("a", |_| Ok(owner.clone())).unwrap();
        old.close();
        device.push_report(b"{\"id\":0,\"result\":\"old\"}\n".to_vec());
        device.push_report(b"{\"id\":0,\"result\":".to_vec());
        let next = lease
            .handoff("a", |_| panic!("must retain USB ownership"))
            .unwrap();
        assert!(device.is_queue_empty());
        assert_eq!(device.drops.load(Ordering::Acquire), 0);
        assert!(old.write(b"old request").await.is_err());
        assert!(old.read().await.is_err());
        old.close();
        device.push_report(b"new report".to_vec());
        assert_eq!(next.read().await.unwrap(), b"new report");
        next.write(b"new request").await.unwrap();
        assert_eq!(
            *device.writes.lock().unwrap(),
            vec![b"new request".to_vec()]
        );
        drop(lease);
        assert_eq!(device.drops.load(Ordering::Acquire), 1);
        assert!(next.write(b"released").await.is_err());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn removing_a_vendor_generation_cannot_release_its_replacement() {
        let first = Arc::new(QueuedHidDevice::default());
        let second = Arc::new(QueuedHidDevice::default());
        let mut lease = VendorLease::default();
        let old = lease
            .handoff("a", |_| Ok(test_vendor_owner(first.clone())))
            .unwrap();
        let replacement = lease
            .handoff("b", |_| Ok(test_vendor_owner(second.clone())))
            .unwrap();
        assert_eq!(first.drops.load(Ordering::Acquire), 1);
        assert_eq!(second.drops.load(Ordering::Acquire), 0);
        old.close();
        drop(old);
        replacement.write(b"new generation").await.unwrap();
        assert_eq!(second.drops.load(Ordering::Acquire), 0);
        lease
            .stage(None, |_| panic!("missing device must not open"))
            .unwrap();
        assert_eq!(second.drops.load(Ordering::Acquire), 1);
        assert!(replacement.read().await.is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn queued_old_io_cannot_consume_reports_after_logical_close() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        let device = Arc::new(QueuedHidDevice::default());
        let mut lease = VendorLease::default();
        let old = lease
            .handoff("a", |_| Ok(test_vendor_owner(device.clone())))
            .unwrap();
        let (occupied, wait_occupied) = std::sync::mpsc::channel();
        let (release, wait_release) = std::sync::mpsc::channel();
        let blocker = runtime.spawn_blocking(move || {
            occupied.send(()).unwrap();
            wait_release.recv().unwrap();
        });
        wait_occupied.recv().unwrap();
        let (polled, wait_polled) = std::sync::mpsc::channel();
        let read = old.clone();
        let reader = runtime.spawn(async move {
            let mut future = read.read();
            std::future::poll_fn(|context| {
                let result = future.as_mut().poll(context);
                let _ = polled.send(());
                result
            })
            .await
        });
        wait_polled.recv().unwrap();
        old.close();
        let next = lease.handoff("a", |_| panic!("must not reopen")).unwrap();
        device.push_report(b"new generation".to_vec());
        release.send(()).unwrap();
        runtime.block_on(blocker).unwrap();
        assert!(matches!(
            runtime.block_on(reader).unwrap(),
            Err(TransportError::Disconnected)
        ));
        assert_eq!(runtime.block_on(next.read()).unwrap(), b"new generation");
    }

    #[test]
    fn vendor_collection_is_found_when_primary_usage_is_keyboard() {
        let d = HidCandidate {
            vid: 0x303a,
            pid: 0x8298,
            usage_page: 1,
            usage: 6,
            usage_pairs: vec![
                UsagePair { page: 1, usage: 6 },
                UsagePair {
                    page: 0xff00,
                    usage: 1,
                },
            ],
            transport_hint: TransportHint::Usb,
            product: "Synthetic".into(),
            path: "interface-a".into(),
            serial_number: None,
            location_id: None,
        };
        assert!(is_candidate(&d));
        assert!(!is_exclusive_vendor_candidate(&d));
    }

    #[test]
    fn exclusive_access_only_accepts_the_verified_usb_vendor_interface() {
        let mut d = HidCandidate {
            vid: 0x303a,
            pid: 0x8298,
            usage_page: 0xff00,
            usage: 1,
            usage_pairs: vec![UsagePair {
                page: 0xff00,
                usage: 1,
            }],
            transport_hint: TransportHint::Usb,
            product: "Synthetic".into(),
            path: "interface-a".into(),
            serial_number: None,
            location_id: None,
        };
        assert!(is_exclusive_vendor_candidate(&d));
        d.usage_pairs.push(UsagePair { page: 1, usage: 6 });
        assert!(is_candidate(&d));
        assert!(!is_exclusive_vendor_candidate(&d));
        d.usage_pairs.clear();
        assert!(is_exclusive_vendor_candidate(&d));
        d.pid = 0x8297;
        assert!(is_candidate(&d));
        assert!(!is_exclusive_vendor_candidate(&d));
        d.pid = 0x8298;
        d.transport_hint = TransportHint::Bluetooth;
        assert!(!is_exclusive_vendor_candidate(&d));
    }

    #[test]
    fn filtering() {
        let mut d = HidCandidate {
            vid: 0x303a,
            pid: 0x8297,
            usage_page: 0xff00,
            usage: 1,
            usage_pairs: vec![],
            transport_hint: TransportHint::Usb,
            product: "synthetic".into(),
            path: "mock".into(),
            serial_number: None,
            location_id: None,
        };
        assert!(is_candidate(&d));
        d.usage = 2;
        assert!(!is_candidate(&d));
        d.usage = 1;
        d.transport_hint = TransportHint::Bluetooth;
        assert!(!is_candidate(&d));
        d.transport_hint = TransportHint::Usb;
        d.pid = 0x8360;
        assert!(!is_candidate(&d));
        d.pid = 0x8298;
        d.usage_page = 1;
        assert!(!is_candidate(&d));
    }

    #[cfg(target_os = "macos")]
    fn vendor_candidate(path: &str, serial: Option<&str>) -> HidCandidate {
        HidCandidate {
            vid: 0x303a,
            pid: 0x8298,
            usage_page: 0xff00,
            usage: 1,
            usage_pairs: vec![UsagePair {
                page: 0xff00,
                usage: 1,
            }],
            transport_hint: TransportHint::Usb,
            product: "Creator Micro 2".into(),
            path: path.into(),
            serial_number: serial.map(str::to_owned),
            location_id: None,
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn vendor_lease_retains_active_device_and_allows_explicit_handoff_across_two_units() {
        let dev_a = Arc::new(QueuedHidDevice::default());
        let dev_b = Arc::new(QueuedHidDevice::default());
        let cand_a = vendor_candidate("unit-a", Some("SER-A"));
        let cand_b = vendor_candidate("unit-b", Some("SER-B"));

        let mut lease = VendorLease::default();
        assert_eq!(
            retained_or_unique_vendor(&lease, &[cand_a.clone(), cand_b.clone()]),
            None
        );

        let initial_path = retained_or_unique_vendor(&lease, std::slice::from_ref(&cand_a));
        assert_eq!(initial_path, Some("unit-a"));
        lease
            .stage(initial_path, |_| Ok(test_vendor_owner(dev_a.clone())))
            .unwrap();
        let link_a = lease
            .handoff("unit-a", |_| panic!("must reuse staged unit-a"))
            .unwrap();

        let both = vec![cand_a.clone(), cand_b.clone()];
        let retained_path = retained_or_unique_vendor(&lease, &both);
        assert_eq!(retained_path, Some("unit-a"));
        lease
            .stage(retained_path, |_| panic!("must keep existing unit-a owner"))
            .unwrap();
        assert_eq!(dev_a.drops.load(Ordering::Acquire), 0);
        link_a.write(b"still-alive").await.unwrap();

        lease.retain_stage(retained_or_unique_vendor(&lease, &both));
        assert_eq!(dev_a.drops.load(Ordering::Acquire), 0);

        let requested_b = both
            .iter()
            .find(|d| d.path == "unit-b" && is_exclusive_vendor_candidate(d))
            .map(|d| d.path.as_str());
        assert_eq!(requested_b, Some("unit-b"));
        let link_b = lease
            .handoff(requested_b.unwrap(), |_| {
                Ok(test_vendor_owner(dev_b.clone()))
            })
            .unwrap();
        assert_eq!(dev_a.drops.load(Ordering::Acquire), 1);
        assert_eq!(dev_b.drops.load(Ordering::Acquire), 0);
        assert!(link_a.write(b"stale-a").await.is_err());
        link_b.write(b"active-b").await.unwrap();

        let remaining_path = retained_or_unique_vendor(&lease, std::slice::from_ref(&cand_a));
        assert_eq!(remaining_path, Some("unit-a"));
        lease
            .stage(remaining_path, |_| Ok(test_vendor_owner(dev_a.clone())))
            .unwrap();
        assert_eq!(dev_b.drops.load(Ordering::Acquire), 1);
    }

    #[test]
    fn hid_candidate_deserializes_with_and_without_serial_number() {
        let legacy_json = r#"{
            "vid": 12346,
            "pid": 33432,
            "usage_page": 65280,
            "usage": 1,
            "usage_pairs": [{"page": 65280, "usage": 1}],
            "transport_hint": "Usb",
            "product": "Creator Micro 2",
            "path": "DevSrvsID:10"
        }"#;
        let legacy: HidCandidate = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(legacy.serial_number, None);

        let with_serial = r#"{
            "vid": 12346,
            "pid": 33432,
            "usage_page": 65280,
            "usage": 1,
            "usage_pairs": [],
            "transport_hint": "Usb",
            "product": "Creator Micro 2",
            "path": "DevSrvsID:11",
            "serial_number": "SN-001"
        }"#;
        let modern: HidCandidate = serde_json::from_str(with_serial).unwrap();
        assert_eq!(modern.serial_number.as_deref(), Some("SN-001"));
    }

    #[test]
    #[ignore = "live USB candidate enumeration"]
    fn dump_usb_candidates_json() {
        let transport = MacTransport::new();
        let candidates = transport.enumerate().unwrap_or_default();
        println!(
            "MI_USB_CANDIDATES_JSON={}",
            serde_json::to_string(&candidates).unwrap()
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires idle Creator Micro 2 on USB; opens/closes only, no report I/O"]
    fn native_usb_reopens_after_request_threads_exit() {
        let devices = MacTransport::new().enumerate().unwrap();
        let path = unique_vendor(&devices)
            .expect("expected exactly one Creator Micro 2 USB vendor interface")
            .path
            .clone();
        for _ in 0..3 {
            let path = path.clone();
            std::thread::spawn(move || {
                let transport = MacTransport::exclusive_vendor();
                let link = transport.open(&path).unwrap();
                assert!(link.is_exclusive_vendor());
                link.close();
            })
            .join()
            .unwrap();
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "requires one Creator Micro 2 on USB and Input Monitoring"]
    async fn native_usb_exclusive_rejects_old_and_new_competitors() {
        let shared = MacTransport::new();
        let eligible: Vec<_> = shared
            .enumerate()
            .unwrap()
            .into_iter()
            .filter(is_exclusive_vendor_candidate)
            .collect();
        let [device] = eligible.as_slice() else {
            panic!("expected exactly one Creator Micro 2 USB vendor interface");
        };
        let contender = shared.open(&device.path).unwrap();
        let request = |id: u16| {
            let json = format!(r#"{{"id":{id},"method":"sys.version","params":null}}"#);
            let mut frame = [0_u8; 64];
            frame[..3].copy_from_slice(&[6, 2, json.len() as u8]);
            frame[3..3 + json.len()].copy_from_slice(json.as_bytes());
            frame
        };
        contender.write(&request(8401)).await.unwrap();
        let exclusive = MacTransport::exclusive_vendor();
        let owner = exclusive.open(&device.path).unwrap();
        assert!(owner.is_exclusive_vendor());
        assert!(contender.write(&request(8402)).await.is_err());
        assert!(shared.open(&device.path).is_err());
        owner.write(&request(8403)).await.unwrap();
        owner.close();
        assert!(contender.write(&request(8404)).await.is_err());
        assert!(shared.open(&device.path).is_err());
        let replacement = exclusive.open(&device.path).unwrap();
        assert!(owner.write(&request(8405)).await.is_err());
        owner.close();
        replacement.write(&request(8406)).await.unwrap();
        exclusive.stop_discovery();
        assert!(replacement.write(&request(8407)).await.is_err());
        contender.write(&request(8408)).await.unwrap();
        contender.close();
    }
}

#[cfg(feature = "synthetic-backend")]
pub struct SyntheticDiscovery {
    files: Arc<Mutex<Option<SyntheticFiles>>>,
    state: Mutex<u8>,
    identity: std::sync::atomic::AtomicU8,
    configuration: Arc<std::sync::atomic::AtomicU8>,
    input_inject: Mutex<Option<tokio::sync::mpsc::UnboundedSender<Vec<u8>>>>,
    requests: Arc<Mutex<Vec<String>>>,
    events: broadcast::Sender<()>,
}
#[cfg(feature = "synthetic-backend")]
impl Default for SyntheticDiscovery {
    fn default() -> Self {
        let (events, _) = broadcast::channel(16);
        Self {
            state: Mutex::new(0),
            files: Arc::new(Mutex::new(None)),
            identity: std::sync::atomic::AtomicU8::new(0),
            configuration: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            input_inject: Mutex::new(None),
            requests: Arc::new(Mutex::new(vec![])),
            events,
        }
    }
}
#[cfg(feature = "synthetic-backend")]
impl HidTransport for SyntheticDiscovery {
    fn enumerate(&self) -> Result<Vec<HidCandidate>, TransportError> {
        let state = *self.state.lock().unwrap();
        match state {
            0 => Ok(vec![]),
            1 | 3 => Ok((0..if state == 3 { 1 } else { 2 })
                .map(|i| HidCandidate {
                    vid: 0x303a,
                    pid: if i == 0 { 0x8298 } else { 0x8297 },
                    usage_page: 1,
                    usage: 6,
                    usage_pairs: vec![
                        UsagePair { page: 1, usage: 6 },
                        UsagePair {
                            page: 0xff00,
                            usage: 1,
                        },
                    ],
                    transport_hint: TransportHint::Usb,
                    product: "合成 Creator Micro".into(),
                    path: if state == 3 {
                        "synthetic-reconnected-interface-0".into()
                    } else {
                        format!("synthetic-interface-{i}")
                    },
                    serial_number: None,
                    location_id: None,
                })
                .collect()),
            _ => Err(TransportError::Unavailable("合成枚举失败".into())),
        }
    }
    fn subscribe(&self) -> broadcast::Receiver<()> {
        self.events.subscribe()
    }
    fn open(&self, id: &str) -> Result<Arc<dyn HidLink>, TransportError> {
        let state = *self.state.lock().unwrap();
        if !((state == 1 && id == "synthetic-interface-0")
            || (state == 3 && id == "synthetic-reconnected-interface-0"))
        {
            return Err(TransportError::Unsupported);
        }
        let (link, mut incoming) = MockLink::new();
        let scenario = self.identity.load(Ordering::SeqCst);
        let configuration = self.configuration.clone();
        let files = self.files.clone();
        let requests = self.requests.clone();
        let inject = link.inject.clone();
        *self.input_inject.lock().unwrap() = Some(inject.clone());
        tokio::spawn(async move {
            let mut bytes = vec![];
            let mut lists = 0;
            while let Some(report) = incoming.recv().await {
                if report.len() != 64 || report[0] != 6 || report[1] != 2 || report[2] > 61 {
                    break;
                }
                bytes.extend_from_slice(&report[3..3 + report[2] as usize]);
                let Ok(request) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                bytes.clear();
                let method = request["method"].as_str().unwrap_or("");
                requests.lock().unwrap().push(method.to_owned());
                let config = configuration.load(Ordering::SeqCst);
                let mutable_reply = if [
                    "fs.list",
                    "fs.readbin",
                    "fs.writebin",
                    "synthetic.lights.read",
                    "synthetic.lights.set",
                ]
                .contains(&method)
                {
                    files.lock().unwrap().as_mut().map(|f| f.respond(&request))
                } else {
                    None
                };
                let response = if let Some(reply) = mutable_reply {
                    let Some(reply) = reply else { continue };
                    reply
                } else if method == "fs.writebin" {
                    serde_json::json!({"id":request["id"],"error":{"code":403,"message":"synthetic writes not enabled"}})
                } else if method == "fs.list" || method == "fs.readbin" {
                    use base64::Engine;
                    let keymap: &[u8] = if config == 4 {
                        include_bytes!(
                            "../../mi-model/fixtures/device/synthetic-keymap-reconnected.json"
                        )
                    } else {
                        include_bytes!(
                            "../../mi-model/fixtures/device/synthetic-keymap-multichunk.json"
                        )
                    };
                    let smart = include_bytes!(
                        "../../mi-model/fixtures/device/synthetic-smart-actions-object.json"
                    );
                    let result = if method == "fs.list" {
                        lists += 1;
                        serde_json::json!([
                            {"name":"keymap.json","size":if config==2 && lists%2==0 {1} else {12466},"checksum":if config==4 {"8629249fa26f62ab5cbe37dbbacf8b6813e6560a"}else{"29982c129d7250b624d483d1bf2a29544271507e"}},
                            {"name":"smart_actions.json","size":738,"checksum":"e60e82aba8a5f71ba7726febac9310e4007ed2ab"}
                        ])
                    } else {
                        let file: &[u8] = if request["params"]["file"] == "keymap.json" {
                            keymap
                        } else {
                            smart
                        };
                        let offset = request["params"]["offset"].as_u64().unwrap_or(0) as usize;
                        let len = request["params"]["len"].as_u64().unwrap_or(0) as usize;
                        let chunk = file
                            .get(offset..offset.saturating_add(len))
                            .unwrap_or_default();
                        serde_json::json!({"total_size":file.len(),"data":if config==3 {"!invalid".into()} else {base64::engine::general_purpose::STANDARD.encode(chunk)}})
                    };
                    if config == 0 {
                        serde_json::json!({"id":request["id"],"error":{"code":503,"message":"synthetic configuration unavailable"}})
                    } else {
                        serde_json::json!({"id":request["id"],"result":result})
                    }
                } else if scenario == 3 {
                    serde_json::json!({"id":request["id"],"result":{"version":"synthetic-0.6.3","profile_index":0,"layer_index":0}})
                } else if scenario == 2 {
                    serde_json::json!({"id":request["id"],"error":{"code":500,"message":"synthetic identity failure"}})
                } else if method == "device.status" && scenario == 1 {
                    serde_json::json!({"id":request["id"],"result":{"profile_index":-1,"layer_index":1.5}})
                } else {
                    serde_json::json!({"id":request["id"],"result":{"version":"synthetic-0.6.3","profile_index":2,"layer_index":1}})
                };
                for part in response.to_string().as_bytes().chunks(61) {
                    let mut r = vec![0; 64];
                    r[0] = 6;
                    r[1] = 2;
                    r[2] = part.len() as u8;
                    r[3..3 + part.len()].copy_from_slice(part);
                    if inject.send(r).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Arc::new(SyntheticLink(link)))
    }
    fn emit_synthetic_input(&self, count: u16) -> Result<(), TransportError> {
        if count > 1024 {
            return Err(TransportError::Unsupported);
        }
        let inject = self.input_inject.lock().unwrap();
        let inject = inject.as_ref().ok_or(TransportError::Disconnected)?;
        let bytes = br#"{"m":"test.synthetic","p":"private payload must not cross FFI"}"#;
        for _ in 0..count {
            for part in bytes.chunks(61) {
                let mut report = vec![0; 64];
                report[0] = 6;
                report[1] = 2;
                report[2] = part.len() as u8;
                report[3..3 + part.len()].copy_from_slice(part);
                inject
                    .send(report)
                    .map_err(|_| TransportError::Disconnected)?;
            }
        }
        Ok(())
    }
    fn emit_synthetic_input_case(&self, input_case: u8) -> Result<(), TransportError> {
        let messages = match input_case {
            0 => vec![
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":0}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG13","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG13","act":0}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG11","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG10","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG10","act":0}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG11","act":0}}),
            ],
            1 => vec![
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":2}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG19","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"ENC_CW","act":2}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":true}}),
                serde_json::json!({"m":"test.synthetic","p":"private payload must not cross FFI"}),
            ],
            2 => vec![serde_json::json!({"m":"v.oai.rad","p":{"a":0.0,"d":0.0}})],
            3..=10 => vec![
                serde_json::json!({"m":"v.oai.rad","p":{"a":f64::from(input_case - 3) / 8.0,"d":0.9}}),
            ],
            11 => vec![serde_json::json!({"m":"v.oai.rad","p":{"a":0.125,"d":0.4}})],
            12 => vec![
                serde_json::json!({"m":"v.oai.hid","p":{"k":"ENC_CLK","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"ENC_CLK","act":0}}),
            ],
            _ => return Err(TransportError::Unsupported),
        };
        let inject = self.input_inject.lock().unwrap();
        let inject = inject.as_ref().ok_or(TransportError::Disconnected)?;
        for message in messages {
            for part in message.to_string().as_bytes().chunks(61) {
                let mut report = vec![0; 64];
                report[0] = 6;
                report[1] = 2;
                report[2] = part.len() as u8;
                report[3..3 + part.len()].copy_from_slice(part);
                inject
                    .send(report)
                    .map_err(|_| TransportError::Disconnected)?;
            }
        }
        Ok(())
    }
    fn emit_synthetic_binding(
        &self,
        binding_id: &str,
        pressed: bool,
    ) -> Result<(), TransportError> {
        let valid_ag = binding_id.strip_prefix("AG").is_some_and(|digits| {
            digits.len() == 2
                && digits.bytes().all(|b| b.is_ascii_digit())
                && digits.parse::<u8>().is_ok_and(|n| n <= 18)
        });
        let valid_enc = matches!(binding_id, "ENC_CLK" | "ENC_CW" | "ENC_CC");
        if !valid_ag && !valid_enc {
            return Err(TransportError::Unsupported);
        }
        let message = serde_json::json!({"m":"v.oai.hid","p":{"k":binding_id,"act":if pressed { 1 } else { 0 }}});
        let inject = self.input_inject.lock().unwrap();
        let inject = inject.as_ref().ok_or(TransportError::Disconnected)?;
        for part in message.to_string().as_bytes().chunks(61) {
            let mut report = vec![0; 64];
            report[0] = 6;
            report[1] = 2;
            report[2] = part.len() as u8;
            report[3..3 + part.len()].copy_from_slice(part);
            inject
                .send(report)
                .map_err(|_| TransportError::Disconnected)?;
        }
        Ok(())
    }
    fn set_synthetic_identity(&self, scenario: u8) -> Result<(), TransportError> {
        self.identity.store(scenario, Ordering::SeqCst);
        Ok(())
    }
    fn set_synthetic_config(&self, scenario: u8) -> Result<(), TransportError> {
        self.configuration.store(scenario, Ordering::SeqCst);
        Ok(())
    }
    fn synthetic_requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
    fn set_synthetic_discovery(&self, state: u8) -> Result<(), TransportError> {
        *self.state.lock().unwrap() = state;
        let _ = self.events.send(());
        Ok(())
    }
}

#[cfg(feature = "synthetic-backend")]
struct SyntheticLink(Arc<MockLink>);
#[cfg(feature = "synthetic-backend")]
#[async_trait::async_trait]
impl HidLink for SyntheticLink {
    fn backend(&self) -> LinkBackend {
        LinkBackend::SyntheticNumbered
    }
    async fn write(&self, r: &[u8]) -> Result<(), TransportError> {
        self.0.write(r).await
    }
    async fn read(&self) -> Result<Vec<u8>, TransportError> {
        self.0.read().await
    }
    fn close(&self) {
        self.0.close();
    }
}

#[cfg(feature = "synthetic-backend")]
#[derive(Clone, Debug)]
pub enum SyntheticWriteResponse {
    Result(serde_json::Value),
    MissingResult,
    ResultAndError,
    WrongId,
    Error,
}

#[cfg(feature = "synthetic-backend")]
#[derive(Clone)]
pub struct SyntheticFiles {
    pub keymap: Vec<u8>,
    pub smart_actions: Option<Vec<u8>>,
    pub reject_offset: Option<usize>,
    pub lose_ack_offset: Option<usize>,
    pub ignore_writes: bool,
    pub write_response: SyntheticWriteResponse,
    pub corrupt_completed: bool,
    pub missing_keymap: bool,
    pub bad_checksum: bool,
    pub fail_read: bool,
    pub preview_target: u64,
    pub preview_lights: serde_json::Value,
    pub fail_preview: bool,
    next_offset: usize,
}
#[cfg(feature = "synthetic-backend")]
impl SyntheticFiles {
    pub fn new(keymap: Vec<u8>, smart_actions: Option<Vec<u8>>) -> Self {
        Self {
            keymap,
            smart_actions,
            reject_offset: None,
            lose_ack_offset: None,
            ignore_writes: false,
            write_response: SyntheticWriteResponse::Result(serde_json::Value::Null),
            corrupt_completed: false,
            missing_keymap: false,
            bad_checksum: false,
            fail_read: false,
            preview_target: 0,
            preview_lights: serde_json::Value::Null,
            fail_preview: false,
            next_offset: 0,
        }
    }
    fn respond(&mut self, request: &serde_json::Value) -> Option<serde_json::Value> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use serde_json::json;
        use sha1::{Digest, Sha1};
        let params = &request["params"];
        let result: Result<serde_json::Value, ()> = (|| match request["method"].as_str() {
            Some("synthetic.lights.read" | "synthetic.lights.set") => {
                if self.fail_preview {
                    return Err(());
                }
                if self.preview_lights.is_null() {
                    let source: serde_json::Value =
                        serde_json::from_slice(&self.keymap).map_err(|_| ())?;
                    self.preview_lights = source["profiles"][0]["layers"][0]["lights"].clone();
                }
                if request["method"] == "synthetic.lights.set" {
                    if params["target"].as_u64() != Some(self.preview_target)
                        || params.get("expected") != Some(&self.preview_lights)
                    {
                        return Err(());
                    }
                    self.preview_lights = params["lights"].clone();
                }
                Ok(json!({"target":self.preview_target,"lights":self.preview_lights}))
            }

            Some("fs.list") => {
                let mut files = vec![
                    json!({"name":"keymap.json","size":self.keymap.len(),"checksum":format!("{:x}",Sha1::digest(&self.keymap))}),
                ];
                if self.missing_keymap {
                    files.clear();
                } else if self.bad_checksum {
                    files[0]["checksum"] = json!("0000000000000000000000000000000000000000");
                }
                if let Some(smart) = &self.smart_actions {
                    files.push(json!({"name":"smart_actions.json","size":smart.len(),"checksum":format!("{:x}",Sha1::digest(smart))}));
                }
                Ok(json!(files))
            }
            Some("fs.readbin") => {
                if self.fail_read {
                    return Err(());
                }
                let bytes = match params["file"].as_str() {
                    Some("keymap.json") => &self.keymap,
                    Some("smart_actions.json") => self.smart_actions.as_ref().ok_or(())?,
                    _ => return Err(()),
                };
                let offset =
                    usize::try_from(params["offset"].as_u64().ok_or(())?).map_err(|_| ())?;
                let len = usize::try_from(params["len"].as_u64().ok_or(())?).map_err(|_| ())?;
                if len == 0 || len > 3072 || offset > bytes.len() {
                    return Err(());
                }
                Ok(
                    json!({"total_size":bytes.len(),"data":STANDARD.encode(&bytes[offset..offset.saturating_add(len).min(bytes.len())])}),
                )
            }
            Some("fs.writebin") => {
                if params.as_object().is_none_or(|p| p.len() != 5)
                    || params["file"] != "keymap.json"
                    || params["append"] != true
                {
                    return Err(());
                }
                let offset =
                    usize::try_from(params["offset"].as_u64().ok_or(())?).map_err(|_| ())?;
                let complete = params["completed"].as_bool().ok_or(())?;
                let data = STANDARD
                    .decode(params["data"].as_str().ok_or(())?)
                    .map_err(|_| ())?;
                if self.reject_offset == Some(offset)
                    || data.is_empty()
                    || data.len() > 3072
                    || offset.saturating_add(data.len()) > 4 * 1024 * 1024
                    || (offset != 0 && offset != self.next_offset)
                {
                    return Err(());
                }
                if offset == 0 {
                    if !self.ignore_writes {
                        self.keymap.clear();
                    }
                    self.next_offset = 0;
                }
                if !self.ignore_writes {
                    self.keymap.extend_from_slice(&data);
                }
                self.next_offset = offset + data.len();
                if complete {
                    self.next_offset = 0;
                    if self.corrupt_completed && !self.ignore_writes {
                        self.keymap.push(b'!');
                    }
                }
                Ok(serde_json::Value::Null)
            }
            _ => Err(()),
        })();
        if request["method"] == "fs.writebin"
            && result.is_ok()
            && self.lose_ack_offset == params["offset"].as_u64().map(|n| n as usize)
        {
            return None;
        }
        if request["method"] == "fs.writebin" && result.is_ok() {
            return Some(match &self.write_response {
                SyntheticWriteResponse::Result(result) => {
                    json!({"id":request["id"],"result":result})
                }
                SyntheticWriteResponse::MissingResult => json!({"id":request["id"]}),
                SyntheticWriteResponse::ResultAndError => {
                    json!({"id":request["id"],"result":null,"error":{"code":500,"message":"synthetic response fault"}})
                }
                SyntheticWriteResponse::WrongId => {
                    json!({"id":(request["id"].as_u64().unwrap() + 1) % 999,"result":null})
                }
                SyntheticWriteResponse::Error => {
                    json!({"id":request["id"],"error":{"code":500,"message":"synthetic response fault"}})
                }
            });
        }
        Some(match result {
            Ok(result) => json!({"id":request["id"],"result":result}),
            Err(()) => {
                json!({"id":request["id"],"error":{"code":500,"message":"synthetic file fault"}})
            }
        })
    }
}
#[cfg(feature = "synthetic-backend")]
impl SyntheticDiscovery {
    pub fn set_files(&self, files: SyntheticFiles) {
        *self.files.lock().unwrap() = Some(files);
    }
    pub fn files(&self) -> Option<SyntheticFiles> {
        self.files.lock().unwrap().clone()
    }
}
