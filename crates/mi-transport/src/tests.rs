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
async fn vendor_rotation_discards_queued_responses_and_partial_reports_without_releasing_owner() {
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
        lease.retained_or_unique_vendor(&[cand_a.clone(), cand_b.clone()]),
        None
    );

    let initial_path = lease.retained_or_unique_vendor(std::slice::from_ref(&cand_a));
    assert_eq!(initial_path, Some("unit-a"));
    lease
        .stage(initial_path, |_| Ok(test_vendor_owner(dev_a.clone())))
        .unwrap();
    let link_a = lease
        .handoff("unit-a", |_| panic!("must reuse staged unit-a"))
        .unwrap();

    let both = vec![cand_a.clone(), cand_b.clone()];
    let retained_path = lease.retained_or_unique_vendor(&both);
    assert_eq!(retained_path, Some("unit-a"));
    lease
        .stage(retained_path, |_| panic!("must keep existing unit-a owner"))
        .unwrap();
    assert_eq!(dev_a.drops.load(Ordering::Acquire), 0);
    link_a.write(b"still-alive").await.unwrap();

    lease.retain_stage(lease.retained_or_unique_vendor(&both));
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

    let remaining_path = lease.retained_or_unique_vendor(std::slice::from_ref(&cand_a));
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
