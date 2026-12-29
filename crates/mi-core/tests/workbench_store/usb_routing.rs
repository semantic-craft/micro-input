use super::*;

#[test]
fn usb_connect_and_verified_input_pump_dispatches_host_actions_and_handles_disconnect() {
    use mi_core::{ControlSurfaceId, HeaderReadyState};
    use mi_proto::{Framer, NativeFramer};
    use mi_transport::{
        HidCandidate, HidLink, HidTransport, LinkBackend, TransportError, TransportHint, UsagePair,
    };
    use std::{
        future::Future,
        pin::Pin,
        sync::{Arc, Mutex},
    };
    use tokio::sync::{broadcast, mpsc};

    struct ChannelHidLink {
        rx: tokio::sync::Mutex<mpsc::UnboundedReceiver<Result<Vec<u8>, TransportError>>>,
        closed_tx: mpsc::UnboundedSender<Result<Vec<u8>, TransportError>>,
    }

    impl HidLink for ChannelHidLink {
        fn backend(&self) -> LinkBackend {
            LinkBackend::MacHidapi267Numbered
        }

        fn write<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _report: &'life1 [u8],
        ) -> Pin<Box<dyn Future<Output = Result<(), TransportError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async { Ok(()) })
        }

        fn read<'life0, 'async_trait>(
            &'life0 self,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, TransportError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async move {
                let mut guard = self.rx.lock().await;
                guard
                    .recv()
                    .await
                    .unwrap_or(Err(TransportError::Disconnected))
            })
        }

        fn close(&self) {
            let _ = self.closed_tx.send(Err(TransportError::Disconnected));
        }
    }

    struct FakeUsbTransport {
        candidate: HidCandidate,
        link: Mutex<Option<Arc<dyn HidLink>>>,
        events: broadcast::Sender<()>,
    }

    impl HidTransport for FakeUsbTransport {
        fn enumerate(&self) -> Result<Vec<HidCandidate>, TransportError> {
            Ok(vec![self.candidate.clone()])
        }

        fn subscribe(&self) -> broadcast::Receiver<()> {
            self.events.subscribe()
        }

        fn open(&self, id: &str) -> Result<Arc<dyn HidLink>, TransportError> {
            assert_eq!(id, self.candidate.path);
            self.link
                .lock()
                .unwrap()
                .take()
                .ok_or_else(|| TransportError::Unavailable("already opened".to_string()))
        }
    }

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(store.device_session.is_none());
    assert!(store.projection().header.show_connect_button);

    let (report_tx, report_rx) = mpsc::unbounded_channel();
    let link: Arc<dyn HidLink> = Arc::new(ChannelHidLink {
        rx: tokio::sync::Mutex::new(report_rx),
        closed_tx: report_tx.clone(),
    });
    let (events, _) = broadcast::channel(8);
    let transport = FakeUsbTransport {
        candidate: HidCandidate {
            vid: 0x303A,
            pid: 0x8298,
            usage_page: 0xFF00,
            usage: 1,
            usage_pairs: vec![UsagePair {
                page: 0xFF00,
                usage: 1,
            }],
            transport_hint: TransportHint::Usb,
            product: "Creator Micro 2".to_string(),
            path: "IOService:/Synthetic/CreatorMicro2".to_string(),
            serial_number: None,
            location_id: None,
        },
        link: Mutex::new(Some(link)),
        events,
    };

    let connected = store.connect_with_transport(&transport, true).unwrap();
    assert!(
        connected,
        "single verified USB 303A:8298 candidate must connect"
    );
    assert!(store.device_session.is_some());
    assert!(!store.projection().header.show_connect_button);
    assert!(store.projection().header.host_execution_enabled);
    assert_eq!(
        store.projection().header.ready_state,
        HeaderReadyState::Ready {
            text: "小键盘已连接".to_string()
        }
    );

    let framer = NativeFramer::default();
    let press_ag12 = framer
        .encode(br#"{"m":"v.oai.hid","p":{"k":"AG12","act":1}}"#)
        .unwrap();
    for report in press_ag12 {
        report_tx.send(Ok(report)).unwrap();
    }
    let release_ag12 = framer
        .encode(br#"{"m":"v.oai.hid","p":{"k":"AG12","act":0}}"#)
        .unwrap();
    for report in release_ag12 {
        report_tx.send(Ok(report)).unwrap();
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let press_receipt = rt
        .block_on(async {
            tokio::time::timeout(
                Duration::from_secs(2),
                store.recv_next_hardware_event(mi_test_support::epoch()),
            )
            .await
            .expect("timed out waiting for AG12 press")
        })
        .expect("channel open")
        .expect("AG12 press must produce a host action receipt");

    assert_eq!(press_receipt.binding_id, "AG12");
    assert_eq!(press_receipt.outcome, "simulated");
    assert_eq!(
        store.projection().canvas.selected_surface,
        ControlSurfaceId::Key12
    );

    let release_receipt = rt
        .block_on(async {
            tokio::time::timeout(
                Duration::from_secs(2),
                store.recv_next_hardware_event(mi_test_support::epoch()),
            )
            .await
            .expect("timed out waiting for AG12 release")
        })
        .expect("channel open");
    assert!(release_receipt.is_none());

    report_tx.send(Err(TransportError::Disconnected)).unwrap();
    let disconnect_outcome = rt
        .block_on(async {
            tokio::time::timeout(
                Duration::from_secs(2),
                store.recv_next_hardware_event(mi_test_support::epoch()),
            )
            .await
            .expect("timed out waiting for disconnect event")
        })
        .expect("channel open");
    assert!(disconnect_outcome.is_none());
    assert!(store.device_session.is_none());
    assert!(store.projection().header.show_connect_button);
}

#[test]
fn usb_connect_automatically_verifies_identity_snapshot_lighting_and_writes_acceptance_receipt() {
    check_usb_host_routing(false, 1, UsbRoutingCase::Normal);
}

#[test]
fn verified_board_layers_dispatch_only_to_their_own_host_profile() {
    check_usb_host_routing(true, 1, UsbRoutingCase::Normal);
}

#[test]
fn managed_usb_reconnect_blocks_other_layers_until_a_first_layer_report() {
    check_usb_host_routing(true, 2, UsbRoutingCase::Normal);
}

#[test]
fn recognizing_old_firmware_without_old_bindings_does_not_use_desired_layers() {
    check_usb_host_routing(true, 1, UsbRoutingCase::MissingBindings);
}

#[test]
fn unavailable_legacy_layer_updates_observation_and_recovers_on_a_valid_layer() {
    for profile in [None, Some("missing-profile"), Some("Codex"), Some("Cindy")] {
        check_usb_host_routing(true, 1, UsbRoutingCase::UnavailableSecondLayer(profile));
    }
}

#[test]
fn automatic_usb_acceptance_preserves_saved_host_state_without_migrating() {
    for managed in [false, true] {
        for profile in [None, Some("DeepSeek Coder (DSH)")] {
            check_usb_host_routing(managed, 1, UsbRoutingCase::SavedHost(profile));
        }
    }
}

#[derive(Clone, Copy)]
enum UsbRoutingCase {
    Normal,
    MissingBindings,
    UnavailableSecondLayer(Option<&'static str>),
    SavedHost(Option<&'static str>),
}

fn check_usb_host_routing(managed: bool, initial_layer: u32, case: UsbRoutingCase) {
    use mi_core::HardwareAutoAcceptanceReceipt;
    use mi_proto::{Framer, NativeFramer};
    use mi_transport::{
        HidCandidate, HidLink, HidTransport, LinkBackend, TransportError, TransportHint, UsagePair,
    };
    use serde_json::{json, Value};
    use std::{
        future::Future,
        pin::Pin,
        sync::{Arc, Mutex},
    };
    use tokio::sync::{broadcast, mpsc};

    fn b64_encode(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
            if chunk.len() > 1 {
                out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(TABLE[(triple & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    struct AutoAcceptHidLink {
        rx: tokio::sync::Mutex<mpsc::UnboundedReceiver<Result<Vec<u8>, TransportError>>>,
        tx: mpsc::UnboundedSender<Result<Vec<u8>, TransportError>>,
        in_framer: Mutex<NativeFramer>,
        keymap_bytes: Vec<u8>,
        keymap_sha1: String,
        profile_index: u32,
        initial_layer: u32,
        methods_seen: Arc<Mutex<Vec<String>>>,
    }

    impl HidLink for AutoAcceptHidLink {
        fn backend(&self) -> LinkBackend {
            LinkBackend::MacHidapi267Numbered
        }

        fn is_exclusive_vendor(&self) -> bool {
            true
        }

        fn write<'life0, 'life1, 'async_trait>(
            &'life0 self,
            report: &'life1 [u8],
        ) -> Pin<Box<dyn Future<Output = Result<(), TransportError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            let lines = self
                .in_framer
                .lock()
                .unwrap()
                .feed(report)
                .unwrap_or_default();
            for line in lines {
                let req: Value = serde_json::from_slice(&line).unwrap();
                let id = req["id"].clone();
                let method = req["method"].as_str().unwrap_or("").to_string();
                self.methods_seen.lock().unwrap().push(method.clone());
                let reply = match method.as_str() {
                    "device.status" => json!({
                        "id": id,
                        "result": {
                            "version": "0.6.3",
                            "profile_index": self.profile_index,
                            "layer_index": self.initial_layer
                        }
                    }),
                    "fs.list" => json!({
                        "id": id,
                        "result": [
                            {
                                "name": "keymap.json",
                                "size": self.keymap_bytes.len(),
                                "checksum": self.keymap_sha1
                            }
                        ]
                    }),
                    "fs.readbin" => {
                        let offset = req["params"]["offset"].as_u64().unwrap_or(0) as usize;
                        let len = req["params"]["len"].as_u64().unwrap_or(3072) as usize;
                        let end = (offset + len).min(self.keymap_bytes.len());
                        let slice = &self.keymap_bytes[offset..end];
                        json!({
                            "id": id,
                            "result": {
                                "total_size": self.keymap_bytes.len(),
                                "data": b64_encode(slice)
                            }
                        })
                    }
                    "v.oai.rgbcfg" | "lights.preview" | "v.oai.thstatus" => json!({
                        "id": id,
                        "result": {}
                    }),
                    other => panic!("unexpected RPC method: {other}"),
                };
                for out_report in NativeFramer::default()
                    .encode(reply.to_string().as_bytes())
                    .unwrap()
                {
                    let _ = self.tx.send(Ok(out_report));
                }
            }
            Box::pin(async { Ok(()) })
        }

        fn read<'life0, 'async_trait>(
            &'life0 self,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, TransportError>> + Send + 'async_trait>>
        where
            'life0: 'async_trait,
            Self: 'async_trait,
        {
            Box::pin(async move {
                let mut guard = self.rx.lock().await;
                guard
                    .recv()
                    .await
                    .unwrap_or(Err(TransportError::Disconnected))
            })
        }

        fn close(&self) {
            let _ = self.tx.send(Err(TransportError::Disconnected));
        }
    }

    struct AutoAcceptTransport {
        candidate: HidCandidate,
        link: Mutex<Option<Arc<dyn HidLink>>>,
        events: broadcast::Sender<()>,
    }

    impl HidTransport for AutoAcceptTransport {
        fn enumerate(&self) -> Result<Vec<HidCandidate>, TransportError> {
            Ok(vec![self.candidate.clone()])
        }

        fn subscribe(&self) -> broadcast::Receiver<()> {
            self.events.subscribe()
        }

        fn open(&self, id: &str) -> Result<Arc<dyn HidLink>, TransportError> {
            assert_eq!(id, self.candidate.path);
            self.link
                .lock()
                .unwrap()
                .take()
                .ok_or_else(|| TransportError::Unavailable("already opened".to_string()))
        }
    }

    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    let missing_bindings = matches!(case, UsbRoutingCase::MissingBindings);
    let preserve_saved_host = matches!(case, UsbRoutingCase::SavedHost(_));
    let path = temp.path().join("workbench.preferences.json");
    if !matches!(case, UsbRoutingCase::Normal) {
        let mut preferences: Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let profile_id = |name: &str| {
            store
                .document_store
                .draft
                .document
                .editable
                .graph
                .profiles
                .iter()
                .find(|(_, profile)| profile.name == name)
                .map(|(id, _)| id.clone())
                .unwrap_or_else(|| name.to_string())
        };
        match case {
            UsbRoutingCase::MissingBindings => {
                preferences
                    .as_object_mut()
                    .unwrap()
                    .remove("hardware_profile_slots");
            }
            UsbRoutingCase::UnavailableSecondLayer(profile) => {
                preferences["hardware_profile_slots"][2] = json!(profile.map(profile_id));
            }
            UsbRoutingCase::SavedHost(profile) => {
                preferences["host_active_profile_id"] = json!(profile.map(profile_id));
                preferences["host_execution_enabled"] = json!(false);
            }
            UsbRoutingCase::Normal => unreachable!(),
        }
        drop(store);
        std::fs::write(&path, serde_json::to_vec_pretty(&preferences).unwrap()).unwrap();
        store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    }
    let original_bindings = store.document_store.legacy_three_bindings().cloned();
    if !preserve_saved_host {
        store.reset_board_layer_plan().unwrap();
        store.assign_board_layer(BoardLayer::ALL[1], None).unwrap();
    }
    drop(store);
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let original_preferences = std::fs::read(&path).unwrap();
    let original_routing = store.document_store.routing_state();
    assert_eq!(
        store.document_store.legacy_three_bindings(),
        original_bindings.as_ref()
    );

    let mut raw_demo = mi_model::demo().unwrap().raw;
    raw_demo["version"] = json!(1);
    raw_demo["activeProfileId"] = json!(0);
    let raw_keymap = serde_json::to_vec(&raw_demo).unwrap();
    let (keymap_bytes, profile_index) = if managed {
        match mi_model::apply::compile_three_layer_profile(&raw_keymap, None).unwrap() {
            mi_model::apply::ThreeLayerProvision::Write {
                keymap,
                profile_index,
            } => (keymap, profile_index),
            _ => panic!("fixture did not add a board profile"),
        }
    } else {
        (raw_keymap, 0)
    };
    let keymap_file = mi_model::operation_record::file_value(&keymap_bytes);
    let keymap_sha1 = keymap_file["sha1"].as_str().unwrap().to_string();

    let (report_tx, report_rx) = mpsc::unbounded_channel();
    let methods_seen = Arc::new(Mutex::new(Vec::new()));
    let link: Arc<dyn HidLink> = Arc::new(AutoAcceptHidLink {
        rx: tokio::sync::Mutex::new(report_rx),
        tx: report_tx.clone(),
        in_framer: Mutex::new(NativeFramer::default()),
        keymap_bytes: keymap_bytes.clone(),
        keymap_sha1: keymap_sha1.clone(),
        profile_index,
        initial_layer,
        methods_seen: Arc::clone(&methods_seen),
    });
    let (events, _) = broadcast::channel(8);
    let transport = AutoAcceptTransport {
        candidate: HidCandidate {
            vid: 0x303A,
            pid: 0x8298,
            usage_page: 0xFF00,
            usage: 1,
            usage_pairs: vec![UsagePair {
                page: 0xFF00,
                usage: 1,
            }],
            transport_hint: TransportHint::Usb,
            product: "Creator Micro 2".to_string(),
            path: "IOService:/Synthetic/AutoAcceptCreatorMicro2".to_string(),
            serial_number: None,
            location_id: None,
        },
        link: Mutex::new(Some(link)),
        events,
    };

    assert!(store
        .connect_with_transport(&transport, !preserve_saved_host)
        .unwrap());

    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(5), || {
        store.poll_hardware_events();
        store.hardware_rpc_verified
    });
    assert!(
        store.hardware_rpc_verified,
        "connecting a responsive USB 303A:8298 device must automatically complete hardware acceptance"
    );
    assert!(
        store.status_message().contains(if missing_bindings {
            "未确认"
        } else if initial_layer != 1 {
            "等待键盘返回第 1 层"
        } else if managed {
            "板载三层已就绪"
        } else {
            "固件 0.6.3 自动验收通过"
        }),
        "unexpected status_message: {}",
        store.status_message()
    );

    let receipt_path = temp.path().join("hardware-auto-acceptance.json");
    assert!(
        receipt_path.is_file(),
        "hardware-auto-acceptance.json must be written automatically on connect"
    );
    let receipt: HardwareAutoAcceptanceReceipt =
        serde_json::from_slice(&std::fs::read(&receipt_path).unwrap()).unwrap();
    assert_eq!(receipt.status, "PASS");
    assert!(receipt.exclusive_vendor);
    assert_eq!(receipt.firmware_version, "0.6.3");
    assert_eq!(receipt.profile_index, Some(profile_index));
    assert_eq!(receipt.layer_index, Some(initial_layer));
    assert_eq!(receipt.keymap_size, keymap_bytes.len() as u64);
    assert_eq!(receipt.keymap_sha1, keymap_sha1);
    assert_eq!(receipt.keymap_sha256, mi_core::sha256_hex(&keymap_bytes));
    assert!(receipt.lighting_rgbcfg_synced);
    assert!(receipt.lighting_preview_synced);
    assert!(receipt.lighting_thstatus_synced);

    let seen = methods_seen.lock().unwrap().clone();
    assert!(seen.contains(&"device.status".to_string()));
    assert!(seen.contains(&"fs.list".to_string()));
    assert!(seen.contains(&"fs.readbin".to_string()));
    assert!(seen.contains(&"v.oai.rgbcfg".to_string()));
    assert!(seen.contains(&"lights.preview".to_string()));
    assert!(seen.contains(&"v.oai.thstatus".to_string()));
    // Advance past the lighting coalescing window and fence any queued exchanges.
    store.poll_at(mi_test_support::epoch() + Duration::from_millis(120));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(store.device_session.as_ref().unwrap().read_identity_info())
        .unwrap();
    let seen_after_settle = methods_seen.lock().unwrap().clone();
    for lighting_rpc in ["v.oai.rgbcfg", "lights.preview", "v.oai.thstatus"] {
        assert_eq!(
            seen_after_settle
                .iter()
                .filter(|m| m.as_str() == lighting_rpc)
                .count(),
            1,
            "auto-acceptance must not re-send duplicate {lighting_rpc} RPCs: {seen_after_settle:?}"
        );
    }

    assert_eq!(
        store.projection().sidebar.board_layers.observed_layer,
        if managed && initial_layer == 1 && !missing_bindings {
            Some(1)
        } else {
            None
        }
    );
    if preserve_saved_host {
        assert_eq!(store.document_store.routing_state(), original_routing);
        assert!(!store.document_store.host_execution_enabled());
        assert_eq!(std::fs::read(&path).unwrap(), original_preferences);
        assert!(!temp
            .path()
            .join("workbench.preferences.v1.backup.json")
            .exists());
        return;
    }
    let directory_entries = || {
        let mut names: Vec<_> = std::fs::read_dir(temp.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        names
    };
    let before_files = directory_entries();
    let before = methods_seen.lock().unwrap().len();
    let generation = store.projection_generation();
    assert!(store
        .provision_board_layers()
        .unwrap_err()
        .to_string()
        .contains("六层"));
    assert_eq!(methods_seen.lock().unwrap().len(), before);
    assert_eq!(store.projection_generation(), generation);
    assert_eq!(directory_entries(), before_files);
    if missing_bindings {
        let mut event = board_test_event("AG00", mi_session::InputEventKind::Pressed);
        event.session_id = store.device_session.as_ref().unwrap().id;
        event.board_layer = Some(1);
        let active = store.active_host_profile_id();
        assert!(store
            .handle_hardware_loop_event(
                mi_core::HardwareLoopEvent::Input(event),
                mi_test_support::epoch()
            )
            .is_none());
        assert_eq!(store.active_host_profile_id(), active);
        assert!(store.dispatched_receipts().is_empty());
        return;
    }

    if matches!(case, UsbRoutingCase::UnavailableSecondLayer(_)) {
        let session = store.device_session.as_ref().unwrap();
        let session_id = session.id;
        let ingress_sequence = session.input_watermark() + 1;
        let active = store.active_host_profile_id();
        let mut event = board_test_event("AG00", mi_session::InputEventKind::Pressed);
        event.session_id = session_id;
        event.ingress_sequence = ingress_sequence;
        event.board_layer = Some(2);
        assert!(store
            .handle_hardware_loop_event(
                mi_core::HardwareLoopEvent::Input(event),
                mi_test_support::epoch()
            )
            .is_none());
        assert_eq!(store.active_host_profile_id(), active);
        assert!(store.dispatched_receipts().is_empty());
        assert_eq!(
            store.projection().sidebar.board_layers.observed_layer,
            Some(2)
        );
        assert!(store
            .projection()
            .sidebar
            .board_layers
            .observed_status
            .contains("按键已暂停"));
        store.preview_board_layer(BoardLayer::ALL[5]).unwrap();
        assert_eq!(
            store.projection().sidebar.board_layers.observed_layer,
            Some(2)
        );

        let mut event = board_test_event("AG07", mi_session::InputEventKind::Pressed);
        event.session_id = session_id;
        event.ingress_sequence = ingress_sequence + 1;
        event.board_layer = Some(1);
        let receipt = store
            .handle_hardware_loop_event(
                mi_core::HardwareLoopEvent::Input(event),
                mi_test_support::epoch(),
            )
            .unwrap();
        assert!(receipt.succeeded());
        assert_eq!(receipt.target, "antigravity");
        assert_eq!(store.dispatched_receipts().len(), 1);
        assert_eq!(
            store.projection().sidebar.board_layers.observed_layer,
            Some(1)
        );
        assert!(!store
            .projection()
            .sidebar
            .board_layers
            .observed_status
            .contains("按键已暂停"));
        assert!(!store.status_message().contains("按键已暂停"));
        return;
    }

    let send = |token| {
        for act in [1, 0] {
            let event = json!({"m":"v.oai.hid","p":{"k":token,"act":act}});
            for report in NativeFramer::default()
                .encode(event.to_string().as_bytes())
                .unwrap()
            {
                report_tx.send(Ok(report)).unwrap();
            }
        }
    };
    if initial_layer != 1 {
        send("ACT00");
    }
    for (step, (slot, managed_token, unmanaged_token, target)) in [
        (1, "AG07", "AG07", "antigravity"),
        (2, "ACT07", "AG07", "codex"),
        (3, "AG13", "AG00", "dsh-desktop"),
        (1, "AG07", "AG07", "antigravity"),
    ]
    .into_iter()
    .enumerate()
    {
        if step != 0 && !managed {
            let pid = original_bindings.as_ref().unwrap().0[slot - 1]
                .as_ref()
                .unwrap();
            store.select_and_activate_profile(pid).unwrap();
        }
        assert!(!store.is_selected_layer_protected());
        let count = store.dispatched_receipts().len();
        send(if managed {
            managed_token
        } else {
            unmanaged_token
        });
        wake.until(Duration::from_secs(2), || {
            store.poll_hardware_events();
            store.dispatched_receipts().len() != count
        });
        assert_eq!(store.dispatched_receipts().len(), count + 1);
        let routed = store.last_host_action_receipt().unwrap().clone();
        assert_eq!(routed.target, target);
        assert!(routed.succeeded());
        assert_eq!(
            store.active_host_profile_id().as_deref(),
            Some(routed.profile_id.as_str())
        );
        assert!(store.connect_with_transport(&transport, true).unwrap());
        assert_eq!(
            store.projection().sidebar.board_layers.observed_layer,
            if managed { Some(slot as u8) } else { None }
        );
        store.preview_board_layer(BoardLayer::ALL[5]).unwrap();
        store.reset_board_layer_plan().unwrap();
        assert_eq!(
            store.active_host_profile_id().as_deref(),
            Some(routed.profile_id.as_str())
        );
    }
    let session_id = store.device_session.as_ref().unwrap().id;
    store.handle_hardware_loop_event(
        mi_core::HardwareLoopEvent::Disconnected { session_id },
        mi_test_support::epoch(),
    );
    assert_eq!(store.projection().sidebar.board_layers.observed_layer, None);
    assert_eq!(
        store.document_store.legacy_three_bindings(),
        original_bindings.as_ref()
    );
}
