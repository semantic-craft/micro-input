use super::*;

#[test]
fn v070_auto_layer_sync_default_off_oai_exclusion_echo_suppression_and_busy_coalescing() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = crate::store::WorkbenchStoreConfig::isolated(dir.path());
    cfg.isolated = false;
    let mut store = WorkbenchStore::open(cfg.clone()).unwrap();
    assert!(!store.projection().v070_hardware.auto_layer_sync_enabled);
    assert!(!store.document_store.v070_auto_layer_sync_enabled());

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::SetAutoLayerSync { enabled: true },
        ))
        .unwrap();
    assert!(store.projection().v070_hardware.auto_layer_sync_enabled);
    assert!(store.document_store.v070_auto_layer_sync_enabled());
    drop(store);

    let mut reopened = WorkbenchStore::open(cfg).unwrap();
    assert!(reopened.projection().v070_hardware.auto_layer_sync_enabled);
    reopened
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::SetAutoLayerSync { enabled: false },
        ))
        .unwrap();
    assert!(!reopened.projection().v070_hardware.auto_layer_sync_enabled);
    reopened
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SetUnifiedProfileMode(false),
        ))
        .unwrap();

    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, link, mut responder) =
        spawn_mock_v070_session(&reopened.tokio_runtime, "0.7.0-rc.16", sent_methods.clone());
    let profile_id = |name: &str| {
        reopened
            .document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
            .clone()
    };
    let codex_id = profile_id("Codex");
    let ag_id = profile_id("Antigravity");
    let dsh_id = profile_id("DeepSeek Coder (DSH)");
    let desired = mi_model::board_layers::BoardLayerPlan::recommended(
        codex_id.clone(),
        ag_id.clone(),
        dsh_id.clone(),
    );
    let compiled = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &reopened.document_store.draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();

    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.installation.plan = compiled;
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.set_v070_inbox(reopened.hardware_event_tx.clone());
    running.attach_test_vendor_session(&reopened.tokio_runtime, session.clone());
    reopened.six_layer_running = Some(running);

    poll_until(&mut reopened, |s| s.projection().v070_hardware.synced);
    let badge = reopened
        .projection()
        .header
        .power_status
        .clone()
        .expect("0.7.0 power status badge must be shown in header");
    assert_eq!(badge.battery_percent, Some(91));
    assert_eq!(reopened.projection().status_menu.power_status, Some(badge));

    reopened.set_host_execution_enabled(true).unwrap();
    reopened.select_and_activate_profile(&dsh_id).unwrap();
    let _ = reopened.foreground_changed(Some("com.deepseek.dsh"));
    assert!(
        !sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "kb.pl.set"),
        "auto_layer_sync disabled by default must never emit kb.pl.set"
    );
    reopened
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SetProfileLocked(true),
        ))
        .unwrap();
    reopened
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SetProfileLocked(false),
        ))
        .unwrap();
    assert!(matches!(
        reopened.build_six_layer_routing_mode(),
        crate::six_layer_runtime::SixLayerRoutingMode::BoardLayers { .. }
    ));

    reopened
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::SetAutoLayerSync { enabled: true },
        ))
        .unwrap();
    assert!(!reopened.projection().v070_hardware.busy);
    let _ = reopened.foreground_changed(Some("com.deepseek.dsh"));
    assert!(
        !sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "kb.pl.set"),
        "foreground_changed must never emit kb.pl.set even when auto_layer_sync is enabled"
    );

    reopened.select_and_activate_profile(&dsh_id).unwrap();
    assert!(matches!(
        reopened.build_six_layer_routing_mode(),
        crate::six_layer_runtime::SixLayerRoutingMode::ManualPinned(_)
    ));
    poll_until(&mut reopened, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(3)
    });
    assert!(
        reopened.v070_hardware.expected_layer_echo.is_some(),
        "kb.pl.set completion should arm expected_layer_echo"
    );

    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 3}}));
    poll_until(&mut reopened, |s| {
        s.v070_hardware.expected_layer_echo.is_none()
    });
    assert!(matches!(
        reopened.build_six_layer_routing_mode(),
        crate::six_layer_runtime::SixLayerRoutingMode::ManualPinned(_)
    ));
    assert!(reopened
        .projection()
        .v070_hardware
        .status_message
        .contains("方案切层联动已切至 P3 · 第 3 层"));

    let kb_pl_set_before_codex = sent_methods
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.as_str() == "kb.pl.set")
        .count();
    reopened.select_and_activate_profile(&codex_id).unwrap();
    assert!(!reopened.projection().v070_hardware.busy);
    assert_eq!(
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "kb.pl.set")
            .count(),
        kb_pl_set_before_codex,
        "OAI-protected profile (Codex on L1) must never emit kb.pl.set"
    );

    reopened
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyMousePreset {
                preset: "fast".into(),
            },
        ))
        .unwrap();
    assert!(reopened.projection().v070_hardware.busy);
    reopened.select_and_activate_profile(&ag_id).unwrap();
    assert_eq!(
        reopened.v070_hardware.pending_auto_layer_sync,
        Some(2),
        "layer sync while busy must coalesce to pending_auto_layer_sync"
    );
    poll_until(&mut reopened, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(2)
    });
    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 2}}));
    poll_until(&mut reopened, |s| {
        s.v070_hardware.expected_layer_echo.is_none()
    });

    reopened.set_host_execution_enabled(false).unwrap();
    let kb_pl_set_while_disabled = sent_methods
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.as_str() == "kb.pl.set")
        .count();
    reopened.select_and_activate_profile(&dsh_id).unwrap();
    assert!(!reopened.projection().v070_hardware.busy);
    assert_eq!(
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "kb.pl.set")
            .count(),
        kb_pl_set_while_disabled,
        "host_execution_enabled == false must block kb.pl.set on profile activation"
    );

    reopened.set_host_execution_enabled(true).unwrap();
    poll_until(&mut reopened, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(3)
    });
    assert_eq!(
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "kb.pl.set")
            .count(),
        kb_pl_set_while_disabled + 1,
        "re-enabling host_execution_enabled must immediately sync to active profile layer"
    );
    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 3}}));
    poll_until(&mut reopened, |s| {
        s.v070_hardware.expected_layer_echo.is_none()
    });

    let kb_pl_set_before_physical_unpin = sent_methods
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.as_str() == "kb.pl.set")
        .count();
    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 1}}));
    poll_until(&mut reopened, |s| {
        s.projection().v070_hardware.active_layer == Some(1)
            && matches!(
                s.build_six_layer_routing_mode(),
                crate::six_layer_runtime::SixLayerRoutingMode::BoardLayers { .. }
            )
    });
    assert!(!reopened.projection().v070_hardware.busy);
    assert_eq!(
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "kb.pl.set")
            .count(),
        kb_pl_set_before_physical_unpin,
        "unexpected physical layer change must unpin to BoardLayers without emitting counter-kb.pl.set"
    );

    reopened.browse_profile(&ag_id).unwrap();
    reopened
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SetProfileLocked(true),
        ))
        .unwrap();
    assert!(matches!(
        reopened.build_six_layer_routing_mode(),
        crate::six_layer_runtime::SixLayerRoutingMode::Locked(_)
    ));
    poll_until(&mut reopened, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(2)
    });
    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 2}}));
    poll_until(&mut reopened, |s| {
        s.v070_hardware.expected_layer_echo.is_none()
    });

    let kb_pl_set_before_unlock = sent_methods
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.as_str() == "kb.pl.set")
        .count();
    reopened
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SetProfileLocked(false),
        ))
        .unwrap();
    assert!(matches!(
        reopened.build_six_layer_routing_mode(),
        crate::six_layer_runtime::SixLayerRoutingMode::BoardLayers { .. }
    ));
    assert!(!reopened.projection().v070_hardware.busy);
    assert_eq!(
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "kb.pl.set")
            .count(),
        kb_pl_set_before_unlock,
        "SetProfileLocked(false) must restore BoardLayers without emitting kb.pl.set"
    );

    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 1}}));
    poll_until(&mut reopened, |s| {
        s.projection().v070_hardware.active_layer == Some(1)
    });
    responder.abort();
    let _ = reopened.tokio_runtime.block_on(&mut responder);
    reopened.select_and_activate_profile(&ag_id).unwrap();
    assert!(reopened.projection().v070_hardware.busy);
    assert!(reopened.v070_hardware.expected_layer_echo.is_some());
    reopened.select_and_activate_profile(&dsh_id).unwrap();
    assert_eq!(reopened.v070_hardware.pending_auto_layer_sync, Some(3));
    let in_flight_seq = reopened
        .v070_hardware
        .in_flight_seq
        .expect("in-flight SelectLayer seq");
    reopened
        .hardware_event_tx
        .send(HardwareLoopEvent::V070CapabilityOutcome {
            session_id: session.id,
            seq: in_flight_seq,
            result: Err("timeout".into()),
        })
        .unwrap();
    poll_until(&mut reopened, |s| !s.projection().v070_hardware.busy);
    assert!(
        reopened.v070_hardware.expected_layer_echo.is_none(),
        "failed V070CapabilityOutcome must clear expected_layer_echo"
    );
    assert!(reopened.v070_hardware.pending_auto_layer_sync.is_none());

    assert!(
        !sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "fs.writebin"),
        "auto layer sync must stay completely flashless"
    );

    if let Some(running) = reopened.six_layer_running.take() {
        running.shutdown(&reopened.tokio_runtime).unwrap();
    }
}

#[test]
fn command_domain_target_predicate_and_disconnect_cleanup_stay_unified() {
    let cmd: WorkbenchCommand = serde_json::from_value(json!({
        "domain": "v070_hardware",
        "action": { "SetAutoLayerSync": { "enabled": true } }
    }))
    .unwrap();
    assert!(matches!(
        cmd,
        WorkbenchCommand::V070Hardware(V070HardwareAction::SetAutoLayerSync { enabled: true })
    ));

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.7.0-rc.16", sent_methods);
    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    // Exercise a late result while retire() still owns the session ID.
    // Drive bridge teardown only after checking the synchronous outcome.
    let bridge_runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    running.attach_test_vendor_session(&bridge_runtime, session.clone());
    store.six_layer_running = Some(running);

    assert!(store.has_active_v070_device());
    assert_eq!(store.live_v070_session().map(|s| s.id), Some(session.id));
    assert!(store.resolve_v070_command_target().is_ok());

    store.firmware_update.test_projection().busy = true;
    assert!(store
        .dispatch_command(WorkbenchCommand::V070Hardware(V070HardwareAction::Refresh,))
        .is_err());
    assert!(store
        .projection()
        .v070_hardware
        .last_error
        .as_deref()
        .is_some_and(|e| e.contains("固件操作正在进行")));
    store.firmware_update.test_projection().busy = false;

    let seq = store.v070_hardware.allocate_seq();
    store.v070_hardware.projection.busy = true;
    store.v070_hardware.in_flight_seq = Some(seq);
    store.commit_runtime_update();
    assert!(store.projection().v070_hardware.busy);
    store.six_layer_running.as_ref().unwrap().retire();

    assert!(!store.has_active_v070_device());
    assert!(store.live_v070_session().is_none());
    assert!(store.resolve_v070_command_target().is_err());

    store.handle_v070_capability_outcome(session.id, seq, Err("USB 会话已断开".into()));
    assert!(!store.projection().v070_hardware.busy);
    assert_eq!(store.v070_hardware.in_flight_seq, None);

    drop(link);
    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&bridge_runtime).unwrap();
    }
    responder.abort();
}

#[test]
fn v070_minimal_mock_degrades_active_joystick_mode_to_none_and_v063_rejects_apply() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, _link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.7.0-rc.16", sent_methods.clone());
    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.set_v070_inbox(store.hardware_event_tx.clone());
    running.attach_test_vendor_session(&store.tokio_runtime, session);
    store.six_layer_running = Some(running);

    poll_until(&mut store, |s| s.projection().v070_hardware.synced);
    assert_eq!(store.projection().v070_hardware.active_joystick_mode, None);

    assert!(store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyJoystickHardwareMode {
                mode: "bogus".into(),
            }
        ))
        .is_err());
    assert!(!store.projection().v070_hardware.busy);

    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
    responder.abort();

    let dir_v063 = tempfile::tempdir().unwrap();
    let mut store_v063 = WorkbenchStore::open_isolated(dir_v063.path()).unwrap();
    let sent_v063 = Arc::new(Mutex::new(Vec::new()));
    let (session_v063, _link_v063, responder_v063) =
        spawn_mock_v070_session(&store_v063.tokio_runtime, "0.6.3", sent_v063.clone());
    let mut running_v063 = RunningSixLayer::isolated(session_v063.clone(), dir_v063.path());
    running_v063.set_v070_inbox(store_v063.hardware_event_tx.clone());
    running_v063.attach_test_vendor_session(&store_v063.tokio_runtime, session_v063);
    store_v063.six_layer_running = Some(running_v063);

    let err = store_v063
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyJoystickHardwareMode {
                mode: "mouse".into(),
            },
        ))
        .unwrap_err();
    assert!(err.to_string().contains("0.7.0-rc.16"));
    assert!(!dir_v063.path().join("v070-keymap-backups").exists());
    assert!(!sent_v063.lock().unwrap().iter().any(|m| m == "fs.writebin"));

    if let Some(running) = store_v063.six_layer_running.take() {
        running.shutdown(&store_v063.tokio_runtime).unwrap();
    }
    responder_v063.abort();
}

#[test]
fn v070_joystick_hardware_mode_snapshot_apply_backup_six_layer_sync_and_reload() {
    use crate::six_layer_runtime::{test_b64_decode, test_b64_encode};
    use std::os::unix::fs::PermissionsExt;

    const SIX_SOURCE: &[u8] =
        include_bytes!("../../../../../mi-model/fixtures/device/synthetic-six-layer-source.json");
    const SMART: &[u8] = include_bytes!(
        "../../../../../mi-model/fixtures/device/synthetic-smart-actions-object.json"
    );

    let compiled_six = mi_model::apply::compile_six_layer_profile(SIX_SOURCE, Some(SMART)).unwrap();
    assert_eq!(compiled_six.profile_index, 1);
    let initial_planned_bytes = compiled_six.keymap.clone();

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();

    let six_backup_dir = dir.path().join("six-layer-backup");
    std::fs::create_dir_all(&six_backup_dir).unwrap();
    std::fs::write(six_backup_dir.join("keymap.json"), SIX_SOURCE).unwrap();
    std::fs::write(
        six_backup_dir.join("planned-keymap.json"),
        &initial_planned_bytes,
    )
    .unwrap();
    std::fs::write(six_backup_dir.join("smart_actions.json"), SMART).unwrap();
    std::fs::write(
        six_backup_dir.join("manifest.json"),
        serde_json::to_vec_pretty(&json!({
            "format": "micro-input-three-layer-recovery-v1",
            "previous_profile_index": 0,
            "previous_layer_index": 1,
            "planned_profile_index": 1,
            "keymap_sha256": crate::lighting_arbiter::sha256_hex(SIX_SOURCE),
            "planned_keymap_sha256": crate::lighting_arbiter::sha256_hex(&initial_planned_bytes),
        }))
        .unwrap(),
    )
    .unwrap();

    let sent_methods = Arc::new(Mutex::new(Vec::<String>::new()));
    let kb_pl_set_calls = Arc::new(Mutex::new(Vec::<Value>::new()));
    let board_keymap = Arc::new(Mutex::new(initial_planned_bytes.clone()));

    let (link, mut out_rx) = MockV070Link::new();
    let session = store.tokio_runtime.block_on(async {
        DeviceSession::new(
            link.clone(),
            Box::<mi_proto::NativeFramer>::default(),
            Arc::new(ReadOnlySchema),
            SessionConfig {
                timeout: Duration::from_millis(800),
                interval: Duration::ZERO,
            },
        )
    });
    let sent_clone = sent_methods.clone();
    let pl_clone = kb_pl_set_calls.clone();
    let board_keymap_clone = board_keymap.clone();
    let link_responder = link.clone();
    let responder = store.tokio_runtime.spawn(async move {
        let mouse = MouseConfig::default();
        let deadzone = 0.15_f64;
        let pm_cfg = PmConfig::default();
        let mut active_profile = 1_u8;
        let mut active_layer = 2_u8;
        let mut staged = Vec::<u8>::new();
        while let Some(raw) = out_rx.recv().await {
            let req: Value = serde_json::from_slice(&raw).unwrap();
            let id = req["id"].clone();
            let method = req["method"].as_str().unwrap().to_string();
            let params = &req["params"];
            sent_clone.lock().unwrap().push(method.clone());
            let meta = |name: &str, data: &[u8]| {
                let sha1 = mi_model::operation_record::file_value(data)["sha1"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                json!({"name": name, "size": data.len(), "checksum": sha1})
            };
            let result = match method.as_str() {
                "device.status" => json!({
                    "version": "0.7.0-rc.16",
                    "profile_index": active_profile,
                    "layer_index": active_layer,
                    "battery": 88,
                    "is_charging": false
                }),
                "device.name" => json!({
                    "name": "Creator Micro 2",
                    "factory_name": "Creator Micro 2",
                    "max_length": 15
                }),
                "pm.config" => serde_json::to_value(pm_cfg).unwrap(),
                "pm.state" => json!({
                    "state": "active",
                    "floor": "usb",
                    "base_floor": "host_sleep",
                    "line_powered": true,
                    "auto_sleep": true,
                    "sleep_after_s": 900,
                    "idle_s": 2,
                    "standby_s": 100,
                    "credit_s": 0,
                    "holds": [{"owner": "usb.host", "floor": "usb", "age_ms": 100}]
                }),
                "mouse.config" => serde_json::to_value(mouse).unwrap(),
                "joystick.deadzone" => json!({"v": deadzone}),
                "fs.list" => {
                    let km = board_keymap_clone.lock().unwrap();
                    json!([meta("keymap.json", &km), meta("smart_actions.json", SMART)])
                }
                "fs.readbin" => {
                    let km = board_keymap_clone.lock().unwrap().clone();
                    let file_bytes: &[u8] = match params["file"].as_str().unwrap() {
                        "keymap.json" => km.as_slice(),
                        "smart_actions.json" => SMART,
                        other => panic!("unexpected file {other}"),
                    };
                    let offset = params["offset"].as_u64().unwrap() as usize;
                    let len = params["len"].as_u64().unwrap() as usize;
                    let end = (offset + len).min(file_bytes.len());
                    json!({
                        "total_size": file_bytes.len(),
                        "data": test_b64_encode(&file_bytes[offset..end])
                    })
                }
                "fs.txbegin" => {
                    staged.clear();
                    json!({"tx": 42})
                }
                "fs.writebin" => {
                    assert_eq!(params["file"].as_str(), Some("keymap.json"));
                    assert_eq!(params["tx"].as_u64(), Some(42));
                    staged.extend(test_b64_decode(params["data"].as_str().unwrap()));
                    Value::Null
                }
                "fs.txcommit" => {
                    assert_eq!(params["tx"].as_u64(), Some(42));
                    *board_keymap_clone.lock().unwrap() = std::mem::take(&mut staged);
                    Value::Null
                }
                "kb.pl.set" => {
                    pl_clone.lock().unwrap().push(params.clone());
                    if let Some(p) = params.get("p").and_then(Value::as_u64) {
                        active_profile = p as u8;
                    }
                    if let Some(l) = params.get("l").and_then(Value::as_u64) {
                        active_layer = l as u8;
                    }
                    json!({})
                }
                "kb.sa.rgb" | "v.oai.thstatus" => json!({}),
                other => panic!("unexpected method {other}"),
            };
            link_responder.push_wire(json!({
                "id": id,
                "method": method,
                "result": result
            }));
        }
    });
    store.tokio_runtime.block_on(async {
        session.read_identity_info().await.unwrap();
    });

    let profile_id = |store: &WorkbenchStore, name: &str| {
        store
            .document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired = mi_model::board_layers::BoardLayerPlan::recommended(
        profile_id(&store, "Codex"),
        profile_id(&store, "Antigravity"),
        profile_id(&store, "DeepSeek Coder (DSH)"),
    );
    let compiled_plan = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &store.document_store.draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();

    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.installation.profile_index = 1;
    running.installation.backup = six_backup_dir.clone();
    running.installation.plan = compiled_plan;
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.set_v070_inbox(store.hardware_event_tx.clone());
    running.attach_test_vendor_session(&store.tokio_runtime, session.clone());
    store.six_layer_running = Some(running);

    poll_until(&mut store, |s| s.projection().v070_hardware.synced);
    assert_eq!(
        store
            .projection()
            .v070_hardware
            .active_joystick_mode
            .as_deref(),
        Some("radial"),
        "initial snapshot on six-layer L2 must populate active_joystick_mode = radial"
    );

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::SelectLayer { layer: 1 },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(1)
    });
    assert_eq!(
        store
            .projection()
            .v070_hardware
            .active_joystick_mode
            .as_deref(),
        Some("vendor"),
        "switching to six-layer L1 must reflect cached vendor joystick mode"
    );

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::SelectLayer { layer: 2 },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(2)
    });
    assert_eq!(
        store
            .projection()
            .v070_hardware
            .active_joystick_mode
            .as_deref(),
        Some("radial")
    );
    let pl_calls_before_apply = kb_pl_set_calls.lock().unwrap().len();

    let cmd_json: WorkbenchCommand = serde_json::from_value(json!({
        "domain": "v070_hardware",
        "action": { "ApplyJoystickHardwareMode": { "mode": "mouse" } }
    }))
    .unwrap();
    store.dispatch_command(cmd_json).unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && s.projection().v070_hardware.active_joystick_mode.as_deref() == Some("mouse")
    });

    let backup_root = dir.path().join("v070-keymap-backups");
    let orig_backup = backup_root.join("original-keymap.json");
    assert!(orig_backup.is_file());
    assert_eq!(
        std::fs::metadata(&orig_backup)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(&backup_root)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(std::fs::read(&orig_backup).unwrap(), initial_planned_bytes);

    let pl_calls = kb_pl_set_calls.lock().unwrap().clone();
    assert_eq!(pl_calls.len(), pl_calls_before_apply + 1);
    assert_eq!(pl_calls.last(), Some(&json!({"p": 1, "l": 2})));

    let live_mouse_bytes = board_keymap.lock().unwrap().clone();
    assert_eq!(
        mi_model::apply::recognize_six_layer_profile_for_firmware(
            &live_mouse_bytes,
            Some(SMART),
            Some("0.7.0-rc.16"),
        ),
        Ok(Some(1))
    );
    for l in 1..=6 {
        assert_eq!(
            mi_model::apply::extract_keymap_joystick_hardware_mode(
                &live_mouse_bytes,
                Some(1),
                Some(l),
            )
            .as_deref(),
            Some("mouse"),
            "six-layer profile must apply MOUSE across all 6 layers so layer-switching preserves hardware mouse"
        );
    }

    assert_eq!(
        std::fs::read(six_backup_dir.join("keymap.json")).unwrap(),
        SIX_SOURCE,
        "original pre-six-layer keymap.json backup must never be mutated"
    );
    assert_eq!(
        std::fs::read(six_backup_dir.join("previous-planned-keymap.json")).unwrap(),
        initial_planned_bytes
    );
    assert_eq!(
        std::fs::read(six_backup_dir.join("planned-keymap.json")).unwrap(),
        live_mouse_bytes
    );
    assert_eq!(
        store
            .six_layer_running
            .as_ref()
            .unwrap()
            .installation
            .plan
            .codex_joystick_mode
            .as_deref(),
        Some("MOUSE")
    );
    assert!(store
        .six_layer_running
        .as_ref()
        .unwrap()
        .installation
        .plan
        .hosts
        .iter()
        .all(|h| h.joystick_mode.as_deref() == Some("MOUSE")));

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyJoystickHardwareMode {
                mode: "scroll".into(),
            },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && s.projection().v070_hardware.active_joystick_mode.as_deref() == Some("scroll")
    });
    assert_eq!(
        std::fs::read(&orig_backup).unwrap(),
        initial_planned_bytes,
        "original-keymap.json in v070-keymap-backups must stay immutable across subsequent writes"
    );
    let mouse_sha1 = mi_model::operation_record::file_value(&live_mouse_bytes)["sha1"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        std::fs::read(backup_root.join(format!("keymap-{mouse_sha1}.json"))).unwrap(),
        live_mouse_bytes
    );

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyJoystickHardwareMode {
                mode: "logical_sectors".into(),
            },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && s.projection().v070_hardware.active_joystick_mode.as_deref() == Some("radial")
    });
    let restored_bytes = board_keymap.lock().unwrap().clone();
    assert_eq!(
        mi_model::apply::extract_keymap_joystick_hardware_mode(&restored_bytes, Some(1), Some(1))
            .as_deref(),
        Some("vendor")
    );
    assert_eq!(
        mi_model::apply::extract_keymap_joystick_hardware_mode(&restored_bytes, Some(1), Some(2))
            .as_deref(),
        Some("radial")
    );

    link.push_wire(json!({"m": "kb.pl", "p": {"p": 1, "l": 1}}));
    poll_until(&mut store, |s| {
        s.projection().v070_hardware.active_layer == Some(1)
            && s.projection().v070_hardware.active_joystick_mode.as_deref() == Some("vendor")
    });

    drop(link);
    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
    responder.abort();
}

#[test]
fn resolve_transport_layer_for_joystick_mode_covers_all_modes_and_fallbacks() {
    let standard: [Option<String>; 6] = [
        Some("mouse".into()),
        Some("radial".into()),
        Some("mouse".into()),
        Some("radial".into()),
        Some("mouse".into()),
        Some("mouse".into()),
    ];
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("logical_sectors", &standard, Some(1)),
        Some(2)
    );
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("mouse", &standard, Some(2)),
        Some(3)
    );
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("scroll", &standard, Some(2)),
        None
    );
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("source", &standard, Some(2)),
        None
    );
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("source", &standard, Some(5)),
        Some(2)
    );
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("source", &standard, Some(6)),
        Some(2)
    );

    let with_scroll: [Option<String>; 6] = [
        Some("mouse".into()),
        Some("radial".into()),
        Some("mouse".into()),
        Some("scroll".into()),
        None,
        None,
    ];
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("scroll", &with_scroll, Some(2)),
        Some(4)
    );

    let fallback_only: [Option<String>; 6] = [
        Some("mouse".into()),
        Some("scroll".into()),
        Some("radial".into()),
        Some("radial".into()),
        None,
        None,
    ];
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("logical_sectors", &fallback_only, Some(1)),
        Some(4)
    );
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("mouse", &fallback_only, Some(2)),
        Some(1)
    );
    assert_eq!(
        resolve_transport_layer_for_joystick_mode("scroll", &fallback_only, Some(1)),
        Some(2)
    );
}
