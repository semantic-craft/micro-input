use super::*;

#[test]
fn vendor_bridge_preview_lease_suppresses_thstatus_and_rotation_while_keeping_hid_notifications_and_resumes_on_drop(
) {
    use mi_proto::Framer;

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let make_exclusive_rpc_session = |rt: &tokio::runtime::Runtime| {
        let (link, mut writes) = mi_transport::MockLink::new();
        let inject = link.inject.clone();
        let sent_methods = Arc::new(Mutex::new(Vec::<String>::new()));
        let recorded = Arc::clone(&sent_methods);
        let session = {
            let _entered = rt.enter();
            DeviceSession::new(
                Arc::new(MockVendorLink {
                    inner: link.clone(),
                    exclusive: true,
                }),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig {
                    timeout: Duration::from_secs(2),
                    interval: Duration::ZERO,
                },
            )
        };
        let responder = rt.spawn(async move {
            let mut in_framer = mi_proto::NativeFramer::default();
            let out_framer = mi_proto::NativeFramer::default();
            while let Some(report) = writes.recv().await {
                let Ok(messages) = in_framer.feed(&report) else {
                    break;
                };
                for msg in messages {
                    let Ok(req) = serde_json::from_slice::<serde_json::Value>(&msg) else {
                        continue;
                    };
                    if let Some(m) = req["method"].as_str() {
                        recorded.lock().unwrap().push(m.to_string());
                    }
                    let result_val = if req["method"].as_str() == Some("v.oai.thstatus") {
                        serde_json::Value::Null
                    } else {
                        serde_json::json!({"version": "0.6.3", "profile_index": 1, "layer_index": 1})
                    };
                    let reply = serde_json::json!({
                        "id": req["id"],
                        "result": result_val
                    });
                    let mut wire = reply.to_string();
                    wire.push('\n');
                    for frame in out_framer.encode(wire.as_bytes()).unwrap() {
                        let _ = inject.send(frame);
                    }
                }
            }
        });
        (link, session, sent_methods, responder)
    };

    let (link1, session1, methods1, responder1) = make_exclusive_rpc_session(&runtime);
    runtime.block_on(async {
        for _ in 0..899 {
            session1
                .request(mi_proto::Method::DeviceStatus, serde_json::Value::Null)
                .await
                .unwrap();
        }
    });
    assert_eq!(session1.request_count(), 899);

    let (link2, session2, methods2, responder2) = make_exclusive_rpc_session(&runtime);
    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    receiver.arm().unwrap();
    let routing = Arc::new(Mutex::new(RoutingContext::default()));
    let reopened_flag = Arc::new(AtomicBool::new(false));
    let reopened_inner = Arc::clone(&reopened_flag);
    let session2_reopen = Arc::clone(&session2);

    let mut bridge = VendorBridge::new(Some(Arc::clone(&session1)));
    bridge.spawn_with_reopen(
        &runtime,
        Some(Arc::clone(&session1)),
        Arc::clone(&receiver),
        Arc::clone(&routing),
        true,
        move || {
            reopened_inner.store(true, Ordering::Release);
            let next = Arc::clone(&session2_reopen);
            async move { Some(next) }
        },
    );

    let (leased_session, lease) = bridge
        .acquire_preview_lease()
        .expect("acquire exclusive preview lease below 900 requests");
    assert_eq!(leased_session.id, session1.id);
    assert!(
        bridge.acquire_preview_lease().is_err(),
        "second concurrent preview lease must be rejected"
    );

    let thstatus_before = methods1
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.as_str() == "v.oai.thstatus")
        .count();
    let entries = vec![OaiKeyStatusEntry::new("AG06", 0x22c55e)];
    bridge.queue_session_lighting("digest-during-lease", &entries);
    assert!(!bridge.needs_lighting_sync());

    runtime.block_on(async {
        leased_session
            .request(mi_proto::Method::DeviceStatus, serde_json::Value::Null)
            .await
            .unwrap();
    });
    assert_eq!(session1.request_count(), 900);

    thread::sleep(Duration::from_millis(80));
    assert!(
        !reopened_flag.load(Ordering::Acquire),
        "900-request rotation must stay deferred while preview lease is held"
    );
    assert!(!session1.is_disconnected());
    assert_eq!(
        methods1
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "v.oai.thstatus")
            .count(),
        thstatus_before,
        "v.oai.thstatus must stay suppressed while preview lease is held"
    );

    let framer = mi_proto::NativeFramer::default();
    let press_line = "{\"m\":\"v.oai.hid\",\"p\":{\"k\":\"AG06\",\"act\":1}}\n";
    for frame in framer.encode(press_line.as_bytes()).unwrap() {
        link1.inject.send(frame).unwrap();
    }
    let wait_hid = Instant::now();
    let mut hid_controls = Vec::new();
    while hid_controls.is_empty() && wait_hid.elapsed() < Duration::from_secs(1) {
        while let Some(ev) = receiver.next().unwrap() {
            hid_controls.push(ev.control);
        }
        if hid_controls.is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
    }
    assert_eq!(
        hid_controls,
        vec![0],
        "HID notifications must continue flowing while preview lease is held"
    );

    drop(lease);

    let wait_resume = Instant::now();
    while (!reopened_flag.load(Ordering::Acquire)
        || bridge.confirmed_digest().as_deref() != Some("digest-during-lease"))
        && wait_resume.elapsed() < Duration::from_secs(2)
    {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(reopened_flag.load(Ordering::Acquire));
    assert!(session1.is_disconnected());
    assert_eq!(
        bridge.confirmed_digest().as_deref(),
        Some("digest-during-lease")
    );
    assert!(methods2
        .lock()
        .unwrap()
        .iter()
        .any(|m| m == "v.oai.thstatus"));

    let (_leased2, lease2) = bridge
        .acquire_preview_lease()
        .expect("reacquire lease on rotated session");
    let count_on_s2 = methods2
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.as_str() == "v.oai.thstatus")
        .count();
    bridge.queue_session_lighting("digest-after-lease2", &entries);
    thread::sleep(Duration::from_millis(60));
    assert_eq!(
        methods2
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "v.oai.thstatus")
            .count(),
        count_on_s2
    );
    drop(lease2);
    let wait_flush2 = Instant::now();
    while bridge.confirmed_digest().as_deref() != Some("digest-after-lease2")
        && wait_flush2.elapsed() < Duration::from_secs(2)
    {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        bridge.confirmed_digest().as_deref(),
        Some("digest-after-lease2")
    );

    let _ = link2;
    bridge.shutdown(&runtime);
    responder1.abort();
    responder2.abort();
}

#[test]
fn preview_lease_invalidates_overlapping_in_flight_thstatus_and_defers_v070_commands() {
    use mi_proto::Framer;
    use std::sync::atomic::AtomicUsize;

    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (link, mut writes) = mi_transport::MockLink::new();
    let inject = link.inject.clone();
    let sent_methods = Arc::new(Mutex::new(Vec::<String>::new()));
    let recorded = Arc::clone(&sent_methods);
    let thstatus_seen = Arc::new(AtomicUsize::new(0));
    let thstatus_seen_resp = Arc::clone(&thstatus_seen);
    let thstatus_release = Arc::new(tokio::sync::Notify::new());
    let thstatus_release_resp = Arc::clone(&thstatus_release);

    let session = {
        let _entered = runtime.enter();
        DeviceSession::new(
            Arc::new(MockVendorLink {
                inner: link.clone(),
                exclusive: true,
            }),
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig {
                timeout: Duration::from_secs(2),
                interval: Duration::ZERO,
            },
        )
    };
    let responder = runtime.spawn(async move {
        let mut in_framer = mi_proto::NativeFramer::default();
        let out_framer = mi_proto::NativeFramer::default();
        while let Some(report) = writes.recv().await {
            let Ok(messages) = in_framer.feed(&report) else {
                break;
            };
            for msg in messages {
                let Ok(req) = serde_json::from_slice::<serde_json::Value>(&msg) else {
                    continue;
                };
                let method = req["method"].as_str().unwrap_or("");
                recorded.lock().unwrap().push(method.to_string());
                let reply = match method {
                    "device.status" => serde_json::json!({
                        "id": req["id"],
                        "result": {"version": "0.7.0-rc.16", "profile_index": 1, "layer_index": 1}
                    }),
                    "v.oai.thstatus" => {
                        let count = thstatus_seen_resp.fetch_add(1, Ordering::AcqRel) + 1;
                        if count == 1 {
                            thstatus_release_resp.notified().await;
                        }
                        serde_json::json!({"id": req["id"], "result": null})
                    }
                    "kb.pl.set" => serde_json::json!({
                        "id": req["id"],
                        "method": "kb.pl.set",
                        "result": {"p": 1, "l": 2}
                    }),
                    _ => serde_json::json!({
                        "id": req["id"],
                        "error": {"code": 400, "message": "unused in test"}
                    }),
                };
                let mut wire = reply.to_string();
                wire.push('\n');
                for frame in out_framer.encode(wire.as_bytes()).unwrap() {
                    let _ = inject.send(frame);
                }
            }
        }
    });

    runtime.block_on(session.read_identity_info()).unwrap();

    let mut running = RunningSixLayer::isolated(Arc::clone(&session), dir.path());
    running.attach_test_vendor_session(&runtime, Arc::clone(&session));

    let entries = vec![OaiKeyStatusEntry::new("AG06", 0x22c55e)];
    let _ = running.queue_session_lighting("digest-overlap", &entries);

    let wait_start = Instant::now();
    while thstatus_seen.load(Ordering::Acquire) < 1 && wait_start.elapsed() < Duration::from_secs(2)
    {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(thstatus_seen.load(Ordering::Acquire), 1);

    let (_leased, lease) = running
        .acquire_preview_session()
        .expect("acquire preview lease while thstatus is in flight");
    thstatus_release.notify_one();

    running
        .send_v070_command(crate::store::v070_hardware_store::V070BridgeCommand {
            seq: 1,
            command: crate::v070_hardware::ValidatedV070DeviceCommand::SelectLayer { layer: 2 },
            document_dir: dir.path().to_path_buf(),
            active_six_layer_backup: None,
        })
        .expect("queue v070 command during preview lease");

    thread::sleep(Duration::from_millis(80));
    assert_eq!(
        running.confirmed_lighting_digest(),
        None,
        "in-flight thstatus finishing after lease acquire must never confirm digest"
    );
    assert!(running.vendor_bridge.is_unsynced());
    assert!(
        !sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "kb.pl.set"),
        "queued v070 commands must remain gated while preview lease is held"
    );

    drop(lease);

    let wait_v070 = Instant::now();
    while !sent_methods
        .lock()
        .unwrap()
        .iter()
        .any(|m| m == "kb.pl.set")
        && wait_v070.elapsed() < Duration::from_secs(2)
    {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "kb.pl.set"),
        "queued v070 command must resume once preview lease drops"
    );

    let _ = running.queue_session_lighting("digest-overlap", &entries);
    let wait_reflush = Instant::now();
    while running.confirmed_lighting_digest().as_deref() != Some("digest-overlap")
        && wait_reflush.elapsed() < Duration::from_secs(2)
    {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        running.confirmed_lighting_digest().as_deref(),
        Some("digest-overlap")
    );
    assert!(
        thstatus_seen.load(Ordering::Acquire) >= 2,
        "unchanged-digest queue_session_lighting must re-flush v.oai.thstatus after lease drop"
    );

    running.shutdown(&runtime).unwrap();
    responder.abort();
}

#[test]
fn vendor_bridge_900_request_rotation_preserves_shared_device_write_budget_across_sessions() {
    use mi_proto::Framer;
    use mi_transport::budget::{
        DeviceBudgetKey, DeviceBudgetRegistry, WriteBudgetPolicy, WritePriority,
    };

    struct ExclusiveNativeMockLink(Arc<mi_transport::MockLink>);

    impl mi_transport::HidLink for ExclusiveNativeMockLink {
        fn backend(&self) -> mi_transport::LinkBackend {
            mi_transport::LinkBackend::MacHidapi267Numbered
        }
        fn is_exclusive_vendor(&self) -> bool {
            true
        }
        fn write<'a, 'c, 'b>(
            &'a self,
            report: &'c [u8],
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<(), mi_transport::TransportError>>
                    + Send
                    + 'b,
            >,
        >
        where
            'a: 'b,
            'c: 'b,
            Self: 'b,
        {
            self.0.write(report)
        }
        fn read<'a, 'b>(
            &'a self,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<Vec<u8>, mi_transport::TransportError>>
                    + Send
                    + 'b,
            >,
        >
        where
            'a: 'b,
            Self: 'b,
        {
            self.0.read()
        }
        fn close(&self) {
            self.0.close();
        }
    }

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let registry = Arc::new(DeviceBudgetRegistry::new());
    let key = DeviceBudgetKey::from_identity(Some("MICRO-ROTATE-1"), Some(0x1420), "DevSrvsID:77");
    let policy = WriteBudgetPolicy {
        window: Duration::from_secs(10),
        max_writes: 60,
        min_spacing: Duration::ZERO,
        enabled: true,
    };

    let make_session = |rt: &tokio::runtime::Runtime,
                        reg: &Arc<DeviceBudgetRegistry>,
                        key: DeviceBudgetKey| {
        let (raw, mut writes) = mi_transport::MockLink::new();
        let inject = raw.inject.clone();
        let budget = reg.budget_for(key, policy);
        let session = {
            let _entered = rt.enter();
            DeviceSession::new_with_budget(
                Arc::new(ExclusiveNativeMockLink(Arc::clone(&raw))),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig {
                    timeout: Duration::from_secs(2),
                    interval: Duration::ZERO,
                },
                budget,
            )
        };
        rt.spawn(async move {
            let mut in_framer = mi_proto::NativeFramer::default();
            let out_framer = mi_proto::NativeFramer::default();
            while let Some(report) = writes.recv().await {
                let Ok(messages) = in_framer.feed(&report) else {
                    break;
                };
                for msg in messages {
                    let Ok(req) = serde_json::from_slice::<serde_json::Value>(&msg) else {
                        continue;
                    };
                    let method = req["method"].as_str().unwrap_or("");
                    let result_val = if method == "v.oai.thstatus" {
                        serde_json::Value::Null
                    } else {
                        serde_json::json!({"version": "0.6.3", "profile_index": 1, "layer_index": 1})
                    };
                    let reply = serde_json::json!({
                        "id": req["id"],
                        "result": result_val
                    });
                    let mut wire = reply.to_string();
                    wire.push('\n');
                    for frame in out_framer.encode(wire.as_bytes()).unwrap() {
                        let _ = inject.send(frame);
                    }
                }
            }
        });
        (raw, session)
    };

    let (_raw1, session1) = make_session(&runtime, &registry, key.clone());
    let entry = mi_proto::lighting_candidate::OaiKeyStatusEntry::new("AG00", 0x0088FF);
    runtime.block_on(async {
        for _ in 0..5 {
            session1
                .send_oai_thstatus(std::slice::from_ref(&entry))
                .await
                .unwrap();
        }
        for _ in 5..900 {
            session1
                .request(mi_proto::Method::DeviceStatus, serde_json::Value::Null)
                .await
                .unwrap();
        }
    });
    assert_eq!(session1.request_count(), 900);
    assert_eq!(
        session1
            .write_budget()
            .snapshot(Instant::now())
            .used_in_window,
        5
    );

    let (_raw2, session2) = make_session(&runtime, &registry, key.clone());
    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    receiver.arm().unwrap();
    let routing = Arc::new(Mutex::new(RoutingContext::default()));
    let mut bridge = VendorBridge::new(Some(Arc::clone(&session1)));

    let rotated_session = Arc::clone(&session2);
    let reopened_flag = Arc::new(AtomicBool::new(false));
    let reopened_flag_inner = Arc::clone(&reopened_flag);
    bridge.spawn_with_reopen(
        &runtime,
        Some(Arc::clone(&session1)),
        Arc::clone(&receiver),
        routing,
        true,
        move || {
            reopened_flag_inner.store(true, Ordering::Release);
            let next = Arc::clone(&rotated_session);
            async move { Some(next) }
        },
    );

    let wait = Instant::now();
    while !reopened_flag.load(Ordering::Acquire) && wait.elapsed() < Duration::from_secs(2) {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(reopened_flag.load(Ordering::Acquire));

    let active_after = {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let current = bridge.session_snapshot();
            if current.as_ref().is_some_and(|s| s.id == session2.id) {
                break current.unwrap();
            }
            assert!(
                Instant::now() < deadline,
                "rotated session must become active"
            );
            thread::sleep(Duration::from_millis(5));
        }
    };

    assert!(
        Arc::ptr_eq(session1.write_budget(), active_after.write_budget()),
        "900-request VendorBridge rotation must preserve the exact same DeviceWriteBudget Arc"
    );
    assert_eq!(
        active_after
            .write_budget()
            .snapshot(Instant::now())
            .used_in_window,
        5,
        "rolling 10s write count must survive VendorBridge 900-request rotation"
    );

    active_after
        .write_budget()
        .try_acquire(Instant::now(), WritePriority::Normal)
        .unwrap();
    assert_eq!(
        session1
            .write_budget()
            .snapshot(Instant::now())
            .used_in_window,
        6
    );

    bridge.shutdown(&runtime);
}

#[test]
fn serial_less_usb_keyboard_shares_single_budget_key_across_sync_firmware_and_six_layer_paths() {
    use mi_transport::budget::{DeviceBudgetKey, DeviceBudgetRegistry, WritePriority};
    use tokio::sync::broadcast;

    struct ExclusiveStaticTransport {
        candidate: HidCandidate,
        events: broadcast::Sender<()>,
    }

    struct ExclusiveMockLink(Arc<mi_transport::MockLink>);

    impl mi_transport::HidLink for ExclusiveMockLink {
        fn backend(&self) -> mi_transport::LinkBackend {
            mi_transport::LinkBackend::MacHidapi267Numbered
        }
        fn is_exclusive_vendor(&self) -> bool {
            true
        }
        fn write<'a, 'c, 'b>(
            &'a self,
            report: &'c [u8],
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<(), mi_transport::TransportError>>
                    + Send
                    + 'b,
            >,
        >
        where
            'a: 'b,
            'c: 'b,
            Self: 'b,
        {
            self.0.write(report)
        }
        fn read<'a, 'b>(
            &'a self,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<Vec<u8>, mi_transport::TransportError>>
                    + Send
                    + 'b,
            >,
        >
        where
            'a: 'b,
            Self: 'b,
        {
            self.0.read()
        }
        fn close(&self) {
            self.0.close();
        }
    }

    impl mi_transport::HidTransport for ExclusiveStaticTransport {
        fn enumerate(&self) -> Result<Vec<HidCandidate>, mi_transport::TransportError> {
            Ok(vec![self.candidate.clone()])
        }
        fn subscribe(&self) -> broadcast::Receiver<()> {
            self.events.subscribe()
        }
        fn open(
            &self,
            _id: &str,
        ) -> Result<Arc<dyn mi_transport::HidLink>, mi_transport::TransportError> {
            let (raw, _writes) = mi_transport::MockLink::new();
            Ok(Arc::new(ExclusiveMockLink(raw)))
        }
    }

    let candidate = HidCandidate {
        vid: 0x303a,
        pid: 0x8298,
        usage_page: 0xff00,
        usage: 1,
        usage_pairs: vec![mi_transport::UsagePair {
            page: 0xff00,
            usage: 1,
        }],
        transport_hint: mi_transport::TransportHint::Usb,
        product: "Creator Micro 2".into(),
        path: "DevSrvsID:77".into(),
        serial_number: None,
        location_id: Some(0x1420),
    };
    let target = TargetKeyboard {
        vendor_id: 0x303a,
        product_id: 0x8298,
        location_id: 0x1420,
        usb_parent: 99,
        vendor_path: "DevSrvsID:77".into(),
    };
    let (events, _) = broadcast::channel(4);
    let transport = ExclusiveStaticTransport {
        candidate: candidate.clone(),
        events,
    };

    let registry = DeviceBudgetRegistry::new();
    let device_sync_budget = registry.budget_for_candidate(&candidate);
    let firmware_store_budget = registry.budget_for_candidate(&candidate);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (six_layer_session, _) = {
        let _guard = runtime.enter();
        connect(&transport, &target, &registry).expect("six-layer connect must succeed")
    };

    assert_eq!(
        DeviceBudgetKey::from_candidate(&candidate),
        DeviceBudgetKey::UsbLocation(0x1420)
    );
    assert!(Arc::ptr_eq(&device_sync_budget, &firmware_store_budget));
    assert!(Arc::ptr_eq(
        &device_sync_budget,
        six_layer_session.write_budget()
    ));

    let t0 = Instant::now();
    device_sync_budget
        .try_acquire(t0, WritePriority::Normal)
        .unwrap();
    firmware_store_budget
        .try_acquire(t0 + Duration::from_millis(5), WritePriority::Normal)
        .unwrap();
    six_layer_session
        .write_budget()
        .try_acquire(t0 + Duration::from_millis(10), WritePriority::Normal)
        .unwrap();
    assert_eq!(
        six_layer_session
            .write_budget()
            .snapshot(t0 + Duration::from_millis(20))
            .used_in_window,
        3
    );
    runtime.block_on(six_layer_session.shutdown());
}
