use super::*;

mod connection;
fn make_mock_firmware_session(rt: &tokio::runtime::Runtime, version: &str) -> Arc<DeviceSession> {
    rt.block_on(async {
        use mi_proto::Framer;
        let (link, mut requests) = mi_transport::MockLink::new();
        let inject = link.inject.clone();
        let session = DeviceSession::new(
            Arc::new(MacMockLink {
                inner: link,
                exclusive: true,
            }),
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig {
                timeout: Duration::from_secs(1),
                interval: Duration::ZERO,
            },
        );
        let v = version.to_string();
        let worker = tokio::spawn(async move {
            let mut incoming = mi_proto::NativeFramer::default();
            let outbound = mi_proto::NativeFramer::default();
            while let Some(frame) = requests.recv().await {
                for bytes in incoming.feed(&frame).unwrap() {
                    let req: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                    let result = match req["method"].as_str().unwrap() {
                        "device.status" => serde_json::json!({
                            "version": v,
                            "profile_index": 1,
                            "layer_index": 2
                        }),
                        _ => serde_json::json!({}),
                    };
                    let reply = serde_json::json!({"id": req["id"], "result": result});
                    let mut wire = reply.to_string();
                    wire.push('\n');
                    for out in outbound.encode(wire.as_bytes()).unwrap() {
                        let _ = inject.send(out);
                    }
                }
            }
        });
        session.read_identity_info().await.unwrap();
        worker.abort();
        session
    })
}

mod health;
fn mock_session(runtime: &tokio::runtime::Runtime) -> Arc<DeviceSession> {
    let _entered = runtime.enter();
    let (link, _) = mi_transport::MockLink::new();
    DeviceSession::new(
        link,
        Box::new(mi_proto::NativeFramer::default()),
        Arc::new(mi_session::ReadOnlySchema),
        mi_session::SessionConfig::default(),
    )
}

#[test]
fn disconnected_six_layer_session_is_not_projected_as_connected() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let (link, _) = mi_transport::MockLink::new();
    let session = {
        let _entered = store.tokio_runtime.enter();
        DeviceSession::new(
            link,
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig::default(),
        )
    };
    let running = six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    store.connected_candidate = Some(running.candidate.clone());
    store.device_session = Some(session.clone());
    drop(running);
    store.commit_runtime_update();
    session.disconnect();
    store.commit_runtime_update();
    assert!(!store.projection.device_connected);
    assert!(!format!("{:?}", store.projection.header).contains("小键盘已连接"));
    store.six_layer_running = None;
    store.tokio_runtime.block_on(session.shutdown());
}

#[test]
fn six_layer_board_layer_keeps_physical_layer_across_foreground_changes() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    store
        .document_store
        .set_unified_profile_mode(false)
        .unwrap();
    let (link, _writes) = mi_transport::MockLink::new();
    let session = {
        let _entered = store.tokio_runtime.enter();
        DeviceSession::new(
            link.clone(),
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig::default(),
        )
    };
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.installation.plan = store.compiled_six_layer_plan().unwrap();
    let dsh = running.installation.plan.hosts[1].profile_id.clone();
    running.observed_layer.store(3, Ordering::Release);
    store.six_layer_running = Some(running);
    store.sync_six_layer_routing_context();
    let saved_profile = store.document_store.host_active_profile_id();
    assert!(store.foreground_changed(Some("com.google.antigravity")));
    assert_eq!(store.resolved_active_profile_id(), Some(dsh.clone()));
    assert_eq!(
        store.projection.sidebar.board_layers.observed_layer,
        Some(3)
    );
    assert!(!store
        .projection
        .sidebar
        .board_layers
        .observed_status
        .contains("前台优先"));
    assert!(!store.foreground_changed(Some("com.google.antigravity")));
    assert!(store.foreground_changed(Some("com.openai.codex")));
    assert_eq!(store.resolved_active_profile_id(), Some(dsh));
    assert_eq!(store.document_store.host_active_profile_id(), saved_profile);
    assert!(link.writes.lock().unwrap().is_empty());
    store.six_layer_running = None;
    store.tokio_runtime.block_on(session.shutdown());
}
#[test]
fn retired_installation_remains_loadable_recoverable_and_never_starts() {
    let directory = tempfile::tempdir().unwrap();
    let store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let session = mock_session(&store.tokio_runtime);
    let running = six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    let mut record = serde_json::json!({
        "version": 1,
        "cindy_native_paused_confirmed": true,
        "installation": running.installation
    });
    let mut old_host = record["installation"]["plan"]["hosts"][1].clone();
    old_host["adapter"] = serde_json::json!("cindy");
    old_host["profile_id"] = serde_json::json!("saved-cindy");
    record["installation"]["plan"]["hosts"]
        .as_array_mut()
        .unwrap()
        .push(old_host);
    record["installation"]["plan"]["desired"]["layers"][3] =
        serde_json::json!({"kind":"HostProfile","profile_id":"saved-cindy"});
    let original = serde_json::to_vec_pretty(&record).unwrap();
    let path = directory.path().join("six-layer-runtime.json");
    fs::write(&path, &original).unwrap();
    drop(running);
    store.tokio_runtime.block_on(session.shutdown());
    drop(store);
    let mut reopened = WorkbenchStore::open_isolated(directory.path()).unwrap();
    assert!(reopened.projection.sidebar.board_layers.restore_available);
    assert!(!reopened.projection.sidebar.board_layers.runtime_ready);
    assert!(reopened.six_layer_running.is_none());
    let plan = reopened
        .six_layer_state
        .installation
        .as_ref()
        .unwrap()
        .plan
        .clone();
    assert_eq!(plan.hosts[2].adapter, "cindy");
    assert!(reopened.start_six_layer_apply(Some(plan)).is_err());
    let result = reopened.tokio_runtime.block_on(six_layer_runtime::resume(
        directory.path(),
        reopened.six_layer_state.clone(),
        Arc::new(mi_transport::MacTransport::exclusive_vendor()),
        Arc::clone(&reopened.budget_registry),
    ));
    assert!(matches!(result, Err(error) if error.contains("旧六层安装已暂停")));
    assert_eq!(fs::read(&path).unwrap(), original);
    let mut invalid = record;
    invalid["unrecognized"] = serde_json::json!(true);
    fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
    assert!(six_layer_runtime::load(&path).is_err());
}

struct MacMockLink {
    inner: Arc<mi_transport::MockLink>,
    exclusive: bool,
}

impl mi_transport::HidLink for MacMockLink {
    fn backend(&self) -> mi_transport::LinkBackend {
        mi_transport::LinkBackend::MacHidapi267Numbered
    }
    fn is_exclusive_vendor(&self) -> bool {
        self.exclusive
    }
    fn write<'life0, 'life1, 'async_trait>(
        &'life0 self,
        report: &'life1 [u8],
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<(), mi_transport::TransportError>>
                + Send
                + 'async_trait,
        >,
    >
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        self.inner.write(report)
    }
    fn read<'life0, 'async_trait>(
        &'life0 self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<u8>, mi_transport::TransportError>>
                + Send
                + 'async_trait,
        >,
    >
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        self.inner.read()
    }
    fn close(&self) {
        self.inner.close()
    }
}

fn spawn_thstatus_mock_session_with_fault(
    runtime: &tokio::runtime::Runtime,
    fail_next_rpc: Arc<AtomicBool>,
) -> (
    Arc<mi_transport::MockLink>,
    Arc<DeviceSession>,
    std::sync::mpsc::Receiver<serde_json::Value>,
) {
    let (link, mut writes) = mi_transport::MockLink::new();
    let inject = link.inject.clone();
    let (rpc_tx, rpc_rx) = std::sync::mpsc::channel();
    let session = {
        let _entered = runtime.enter();
        DeviceSession::new(
            Arc::new(MacMockLink {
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
    runtime.spawn(async move {
        use mi_proto::Framer;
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
                let _ = rpc_tx.send(req.clone());
                let reply = if fail_next_rpc.swap(false, Ordering::AcqRel) {
                    serde_json::json!({
                        "id": req["id"],
                        "error": {"code": -32000, "message": "busy"}
                    })
                } else {
                    serde_json::json!({
                        "id": req["id"],
                        "result": {}
                    })
                };
                let mut wire = reply.to_string();
                wire.push('\n');
                for frame in out_framer.encode(wire.as_bytes()).unwrap() {
                    let _ = inject.send(frame);
                }
            }
        }
    });
    (link, session, rpc_rx)
}

fn spawn_thstatus_mock_session(
    runtime: &tokio::runtime::Runtime,
) -> (
    Arc<mi_transport::MockLink>,
    Arc<DeviceSession>,
    std::sync::mpsc::Receiver<serde_json::Value>,
) {
    spawn_thstatus_mock_session_with_fault(runtime, Arc::new(AtomicBool::new(false)))
}

fn wait_lighting_synced(store: &mut WorkbenchStore, expected: bool) {
    let observer = store.six_layer_running.as_ref().unwrap().bridge_observer();
    observer.until(|| {
        store.poll_six_layer_runtime();
        store.lighting_arbiter.hardware_synced == expected
    });
    assert_eq!(store.lighting_arbiter.hardware_synced, expected);
}

fn wait_lighting_synced_after_backoff(store: &mut WorkbenchStore) {
    // Expiring the retry deadline does not wake the bridge. Drive the store until it retries.
    let started = mi_test_support::Latency::start();
    loop {
        store.poll_six_layer_runtime();
        if store.lighting_arbiter.hardware_synced {
            return;
        }
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "lighting did not recover"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

mod lighting;
use crate::six_layer_runtime::{test_b64_decode, test_b64_encode};

mod recovery;
mod routing;
mod upgrade;
