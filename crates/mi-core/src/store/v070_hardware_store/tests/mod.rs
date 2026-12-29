use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mi_proto::v070_capabilities::{MouseConfig, PmConfig};
use mi_session::test_support::{send_frames, NativeRequests};
use mi_session::{DeviceSession, ReadOnlySchema, SessionConfig};
use mi_transport::{HidLink, LinkBackend, TransportError};
use serde_json::{json, Value};

use super::*;
use crate::six_layer_runtime::RunningSixLayer;
use crate::store::WorkbenchCommand;
use crate::v070_hardware::V070SnapshotPayload;

// sa_rgb_tests constructs this by value. Initialize its native reader
// lazily so each session has independent fragment state.
pub(super) struct LazyNativeFramer(Option<mi_proto::NativeFramer>);
#[allow(non_upper_case_globals)]
pub(super) const TestFramer: LazyNativeFramer = LazyNativeFramer(None);

impl mi_proto::Framer for LazyNativeFramer {
    fn encode(&self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, mi_proto::ProtoError> {
        mi_proto::NativeFramer::default().encode(bytes)
    }
    fn feed(&mut self, report: &[u8]) -> Result<Vec<Vec<u8>>, mi_proto::ProtoError> {
        self.0.get_or_insert_default().feed(report)
    }
    fn clear(&mut self) {
        self.0 = None;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum MockWireEvent {
    SaRgb(Value),
    LinkClosed,
}

pub(super) struct MockV070Link {
    in_tx: std::sync::Mutex<Option<tokio::sync::mpsc::UnboundedSender<Vec<u8>>>>,
    in_rx: tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>>,
    requests: NativeRequests,
    out_tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
    closed: std::sync::atomic::AtomicBool,
    pub(super) wire_events: Arc<Mutex<Vec<MockWireEvent>>>,
}

impl MockV070Link {
    pub(super) fn new() -> (Arc<Self>, tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>) {
        let (in_tx, in_rx) = tokio::sync::mpsc::unbounded_channel();
        let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
        (
            Arc::new(Self {
                in_tx: std::sync::Mutex::new(Some(in_tx)),
                in_rx: tokio::sync::Mutex::new(in_rx),
                requests: NativeRequests::default(),
                out_tx,
                closed: std::sync::atomic::AtomicBool::new(false),
                wire_events: Arc::new(Mutex::new(Vec::new())),
            }),
            out_rx,
        )
    }

    pub(super) fn push_wire(&self, value: Value) {
        if let Some(tx) = self.in_tx.lock().unwrap().as_ref() {
            let _ = send_frames(tx, value.to_string());
        }
    }

    pub(super) fn sa_rgb_params(&self) -> Vec<Value> {
        self.wire_events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|ev| match ev {
                MockWireEvent::SaRgb(params) => Some(params.clone()),
                MockWireEvent::LinkClosed => None,
            })
            .collect()
    }

    pub(super) fn clear_wire_events(&self) {
        self.wire_events.lock().unwrap().clear();
    }
}

impl HidLink for MockV070Link {
    fn is_exclusive_vendor(&self) -> bool {
        true
    }
    fn backend(&self) -> LinkBackend {
        LinkBackend::MacHidapi267Numbered
    }
    fn write<'a, 'c, 'b>(
        &'a self,
        report: &'c [u8],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), TransportError>> + Send + 'b>>
    where
        'a: 'b,
        'c: 'b,
        Self: 'b,
    {
        Box::pin(async move {
            if self.closed.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(TransportError::Disconnected);
            }
            for line in self.requests.feed(report) {
                let req: Value = serde_json::from_slice(&line).unwrap();
                if req.get("method").and_then(Value::as_str) == Some("kb.sa.rgb") {
                    self.wire_events
                        .lock()
                        .unwrap()
                        .push(MockWireEvent::SaRgb(req["params"].clone()));
                }
                let _ = self.out_tx.send(line);
            }
            Ok(())
        })
    }
    fn read<'a, 'b>(
        &'a self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Vec<u8>, TransportError>> + Send + 'b>,
    >
    where
        'a: 'b,
        Self: 'b,
    {
        Box::pin(async move {
            let mut rx = self.in_rx.lock().await;
            rx.recv().await.ok_or(TransportError::Disconnected)
        })
    }
    fn close(&self) {
        if !self.closed.swap(true, std::sync::atomic::Ordering::SeqCst) {
            self.wire_events
                .lock()
                .unwrap()
                .push(MockWireEvent::LinkClosed);
        }
        self.in_tx.lock().unwrap().take();
    }
}

pub(super) fn spawn_mock_v070_session(
    runtime: &tokio::runtime::Runtime,
    version: &str,
    sent_methods: Arc<Mutex<Vec<String>>>,
) -> (
    Arc<DeviceSession>,
    Arc<MockV070Link>,
    tokio::task::JoinHandle<()>,
) {
    let (link, mut out_rx) = MockV070Link::new();
    let session = runtime.block_on(async {
        DeviceSession::new(
            link.clone(),
            Box::<mi_proto::NativeFramer>::default(),
            Arc::new(ReadOnlySchema),
            SessionConfig {
                timeout: Duration::from_millis(500),
                interval: Duration::ZERO,
            },
        )
    });
    let version_s = version.to_string();
    let link_responder = link.clone();
    let responder = runtime.spawn(async move {
        let mut mouse = MouseConfig::default();
        let mut deadzone = 0.15_f64;
        let mut pm_cfg = PmConfig::default();
        let mut name = "Creator Micro 2".to_string();
        let mut layer = 1_u8;
        while let Some(raw) = out_rx.recv().await {
            let req: Value = serde_json::from_slice(&raw).unwrap();
            let id = req["id"].clone();
            let method = req["method"].as_str().unwrap().to_string();
            sent_methods.lock().unwrap().push(method.clone());
            let result = match method.as_str() {
                "device.status" => json!({
                    "version": version_s,
                    "profile_index": 3,
                    "layer_index": layer,
                    "battery": 91,
                    "is_charging": false
                }),
                "device.name" if req["params"].is_null() => json!({
                    "name": name,
                    "factory_name": "Creator Micro 2",
                    "max_length": 15
                }),
                "device.name" => {
                    name = req["params"]["name"].as_str().unwrap().to_string();
                    json!({
                        "name": name,
                        "factory_name": "Creator Micro 2",
                        "max_length": 15
                    })
                }
                "pm.config" if req["params"].is_null() => serde_json::to_value(pm_cfg).unwrap(),
                "pm.config" => {
                    pm_cfg = serde_json::from_value(req["params"].clone()).unwrap();
                    serde_json::to_value(pm_cfg).unwrap()
                }
                "pm.state" => json!({
                    "state": "active",
                    "floor": "usb",
                    "base_floor": "host_sleep",
                    "line_powered": true,
                    "auto_sleep": pm_cfg.auto_sleep,
                    "sleep_after_s": u32::from(pm_cfg.sleep_after_min) * 60,
                    "idle_s": 5,
                    "standby_s": 3600,
                    "credit_s": 0,
                    "holds": [{"owner": "usb.host", "floor": "usb", "age_ms": 1500}]
                }),
                "mouse.config" if req["params"].is_null() => serde_json::to_value(mouse).unwrap(),
                "mouse.config" => {
                    mouse = serde_json::from_value(req["params"].clone()).unwrap();
                    serde_json::to_value(mouse).unwrap()
                }
                "joystick.deadzone" if req["params"].is_null() => json!({"v": deadzone}),
                "joystick.deadzone" => {
                    deadzone = req["params"]["v"].as_f64().unwrap();
                    json!({"v": deadzone})
                }
                "kb.pl.set" => {
                    if let Some(l) = req["params"].get("l").and_then(Value::as_u64) {
                        layer = l as u8;
                    }
                    json!({})
                }
                "kb.sa.rgb" => json!({}),
                _ => json!({}),
            };
            link_responder.push_wire(json!({
                "id": id,
                "method": method,
                "result": result
            }));
        }
    });
    runtime.block_on(async {
        session.read_identity_info().await.unwrap();
    });
    (session, link, responder)
}

pub(super) fn poll_until(store: &mut WorkbenchStore, pred: impl Fn(&WorkbenchStore) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !pred(store) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for store condition; v070={:?}",
            store.projection().v070_hardware
        );
        store.poll_at(Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
}

mod capabilities;
mod layer_sync;
mod unified_mode;
