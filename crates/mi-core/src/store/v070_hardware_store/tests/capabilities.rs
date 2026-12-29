use super::*;

#[test]
fn v070_initial_snapshot_and_action_dispatch_over_vendor_bridge() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.7.0-rc.16", sent_methods.clone());

    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.set_v070_inbox(store.hardware_event_tx.clone());
    running.attach_test_vendor_session(&store.tokio_runtime, session.clone());
    store.six_layer_running = Some(running);

    poll_until(&mut store, |s| s.projection().v070_hardware.synced);
    let p = store.projection();
    assert!(p.v070_hardware.supported);
    assert_eq!(p.v070_hardware.battery_percent, Some(91));
    assert_eq!(p.v070_hardware.is_charging, Some(false));
    assert_eq!(p.v070_hardware.active_profile, Some(3));
    assert_eq!(p.v070_hardware.active_layer, Some(1));
    assert_eq!(p.v070_hardware.device_name.max_length, 15);
    assert!(p.v070_hardware.pm_state.usb_host_hold);
    assert_eq!(p.v070_hardware.mouse.move_delta, 14);
    assert_eq!(p.v070_hardware.mouse.stick_speed, 24);
    assert_eq!(p.v070_hardware.mouse.stick_regulator, 10);
    assert_eq!(p.v070_hardware.mouse.deadzone, 0.15);

    let before_invalid = store.projection().v070_hardware.clone();
    assert!(store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyPmConfig {
                auto_sleep: true,
                host_sleep: true,
                sleep_after_min: 0,
            }
        ))
        .is_err());
    assert!(!store.projection().v070_hardware.busy);
    assert_eq!(
        store.projection().v070_hardware.pm_config,
        before_invalid.pm_config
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
        store.projection().sidebar.board_layers.observed_layer,
        Some(2)
    );
    assert_eq!(
        store
            .six_layer_running
            .as_ref()
            .and_then(|r| r.observed_v070_profile_layer()),
        Some((3, 2))
    );
    assert!(
        !sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "fs.writebin"),
        "kb.pl.set must stay flashless"
    );

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyMousePreset {
                preset: "fast".into(),
            },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.mouse.preset == "fast"
    });
    assert_eq!(store.projection().v070_hardware.mouse.move_delta, 18);

    let before_custom_mouse_idx = sent_methods.lock().unwrap().len();
    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyMouseConfig {
                move_delta: 12,
                max_speed: 20,
                wheel_delta: 2,
                wheel_max_speed: 12,
                stick_speed: 3,
                stick_scroll: 30,
            },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.mouse.move_delta == 12
    });
    {
        let guard = sent_methods.lock().unwrap();
        let slice = &guard[before_custom_mouse_idx..];
        assert!(slice.iter().any(|m| m == "mouse.config"));
        assert!(!slice.iter().any(|m| m == "joystick.deadzone"));
    }
    assert_eq!(store.projection().v070_hardware.mouse.preset, "custom");
    assert!((store.projection().v070_hardware.mouse.deadzone - 0.15).abs() < 1e-9);

    let before_deadzone_idx = sent_methods.lock().unwrap().len();
    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplyJoystickDeadzone { deadzone: 0.25 },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && (s.projection().v070_hardware.mouse.deadzone - 0.25).abs() < 1e-9
    });
    {
        let guard = sent_methods.lock().unwrap();
        let slice = &guard[before_deadzone_idx..];
        assert!(slice.iter().any(|m| m == "joystick.deadzone"));
        assert!(!slice.iter().any(|m| m == "mouse.config"));
    }
    assert_eq!(store.projection().v070_hardware.mouse.preset, "custom");
    assert_eq!(store.projection().v070_hardware.mouse.move_delta, 12);

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::RenameDevice {
                name: "MicroStudio".into(),
            },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && s.projection().v070_hardware.device_name.name == "MicroStudio"
    });

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ApplySaRgb {
                sa: 7057,
                color_hex: "#33AAFF".into(),
                brightness: 0.75,
                speed: 0.5,
                effect: 4,
            },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && s.projection().v070_hardware.sa_rgb.sa == Some(7057)
            && s.projection().v070_hardware.sa_rgb.effect == 4
    });

    store
        .dispatch_command(WorkbenchCommand::V070Hardware(
            V070HardwareAction::ResetSaRgb { sa: 7057 },
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.sa_rgb.effect == 0
    });

    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 5}}));
    poll_until(&mut store, |s| {
        s.projection().v070_hardware.active_layer == Some(5)
            && s.projection().sidebar.board_layers.observed_layer == Some(5)
    });

    store.system_will_sleep();
    assert_eq!(
        store.projection().v070_hardware.host_sleep_status,
        "sleeping"
    );
    assert!(!store.projection().v070_hardware.supported);
    store.system_did_wake();
    assert!(matches!(
        store.projection().v070_hardware.host_sleep_status.as_str(),
        "waking" | "awake"
    ));
    poll_until(&mut store, |s| {
        s.projection().v070_hardware.host_sleep_status == "awake"
    });

    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
    responder.abort();
}

#[test]
fn v063_device_never_triggers_snapshot_and_rejects_v070_actions() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, _link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.6.3", sent_methods.clone());

    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.set_v070_inbox(store.hardware_event_tx.clone());
    running.attach_test_vendor_session(&store.tokio_runtime, session.clone());
    store.six_layer_running = Some(running);

    store.six_layer_running.as_ref().unwrap().wait_bridge_idle();
    store.poll_at(mi_test_support::epoch());
    assert!(!store.projection().v070_hardware.supported);
    assert!(!store.projection().v070_hardware.synced);
    assert!(store
        .dispatch_command(WorkbenchCommand::V070Hardware(V070HardwareAction::Refresh,))
        .is_err());
    assert_eq!(
        *sent_methods.lock().unwrap(),
        vec!["device.status".to_string()]
    );

    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
    responder.abort();
}

#[test]
fn system_wake_triggers_lightweight_refresh_when_v070_device_active() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, _link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.7.0", sent_methods.clone());

    store.device_session = Some(session.clone());
    store.system_lifecycle = crate::store::SystemLifecycle::Sleeping;
    store.v070_hardware.set_host_sleep_status("sleeping");
    store.system_did_wake();
    assert!(matches!(
        store.projection().v070_hardware.host_sleep_status.as_str(),
        "waking" | "awake"
    ));
    poll_until(&mut store, |s| {
        s.projection().v070_hardware.host_sleep_status == "awake"
    });

    poll_until(&mut store, |s| s.projection().v070_hardware.synced);
    assert!(
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "device.status")
            .count()
            >= 2
    );

    if let Some(session) = store.device_session.take() {
        store.tokio_runtime.block_on(session.shutdown());
    }
    responder.abort();
}

#[test]
fn select_layer_validation_rejects_out_of_range_before_sending_wire_command() {
    let base_mouse = MouseConfig::default();
    for layer in [0, 7] {
        let err = parse_v070_action(V070HardwareAction::SelectLayer { layer }, &base_mouse, 15)
            .unwrap_err();
        assert_eq!(
            err,
            format!("板载层索引 {layer} 超出有效范围（仅支持第 1–6 层）")
        );
    }
    for layer in 1..=6 {
        assert!(
            parse_v070_action(V070HardwareAction::SelectLayer { layer }, &base_mouse, 15).is_ok()
        );
    }

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, _link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.7.0-rc.16", sent_methods.clone());
    store.device_session = Some(session);

    let before_wire_count = sent_methods.lock().unwrap().len();
    for layer in [0, 7] {
        assert!(store
            .dispatch_command(WorkbenchCommand::V070Hardware(
                V070HardwareAction::SelectLayer { layer },
            ))
            .is_err());
        assert!(!store.projection().v070_hardware.busy);
        assert_eq!(sent_methods.lock().unwrap().len(), before_wire_count);
    }

    if let Some(session) = store.device_session.take() {
        store.tokio_runtime.block_on(session.shutdown());
    }
    responder.abort();
}

#[test]
fn apply_outcome_preserves_in_flight_command_against_stale_snapshot() {
    let make_snapshot = |layer: u8, name: &str| {
        V070BridgeOutcome::Snapshot(Box::new(V070SnapshotPayload {
            session_id: 1,
            version: "0.7.0-rc.16".into(),
            active_profile: Some(3),
            active_layer: Some(layer),
            active_joystick_mode: None,
            battery_percent: Some(80),
            is_charging: Some(false),
            mouse: MouseConfig::default(),
            deadzone: 0.15,
            pm_config: PmConfig::default(),
            pm_state: mi_proto::v070_capabilities::PmState {
                state: "active".into(),
                floor: "usb".into(),
                base_floor: "idle".into(),
                line_powered: true,
                auto_sleep: true,
                sleep_after_s: 900,
                idle_s: 1,
                standby_s: 0,
                credit_s: 0,
                holds: Vec::new(),
            },
            device_name: mi_proto::v070_capabilities::DeviceNameInfo {
                name: name.into(),
                factory_name: "Creator Micro 2".into(),
                max_length: 15,
            },
        }))
    };

    let mut controller = V070HardwareController::default();
    let seq = controller.allocate_seq();
    assert_eq!(seq, 1);
    controller.projection.busy = true;
    controller.in_flight_seq = Some(seq);

    controller.apply_outcome(0, Ok(make_snapshot(1, "Initial")));
    assert!(controller.projection.busy);
    assert_eq!(controller.in_flight_seq, Some(1));
    assert!(controller.projection.synced);
    assert_eq!(controller.projection.active_layer, Some(1));
    assert_eq!(controller.projection.device_name.name, "Initial");

    controller.projection.active_layer = Some(2);
    controller.projection.device_name.name = "Current".into();
    controller.apply_outcome(0, Ok(make_snapshot(4, "Stale")));
    assert!(controller.projection.busy);
    assert_eq!(controller.in_flight_seq, Some(1));
    assert_eq!(controller.projection.active_layer, Some(2));
    assert_eq!(controller.projection.device_name.name, "Current");

    controller.apply_outcome(
        1,
        Ok(V070BridgeOutcome::ProfileLayer {
            profile_index: Some(3),
            layer_index: 5,
        }),
    );
    assert!(!controller.projection.busy);
    assert_eq!(controller.in_flight_seq, None);
    assert_eq!(controller.projection.active_layer, Some(5));
}

#[test]
fn six_layer_vendor_bridge_forwards_kb_cs_notifications_on_v063_and_v070_with_dedup() {
    for version in ["0.6.3", "0.7.0-rc.16"] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let sent_methods = Arc::new(Mutex::new(Vec::new()));
        let (session, link, responder) =
            spawn_mock_v070_session(&store.tokio_runtime, version, sent_methods);

        let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
        if version == "0.6.3" {
            running.installation.plan.codex_joystick_mode = None;
            for host in &mut running.installation.plan.hosts {
                host.joystick_mode = None;
            }
        }
        running.set_v070_inbox(store.hardware_event_tx.clone());
        running.attach_test_vendor_session(&store.tokio_runtime, session.clone());
        store.six_layer_running = Some(running);

        store.overlay_controller.request_profile_switch_notice(
            "Antigravity".to_string(),
            "手动选择方案".to_string(),
            &crate::CheatSheetProjection::default(),
            &store.screen_geometry,
            store.last_cursor_position,
            mi_test_support::epoch(),
        );
        assert!(matches!(
            store.overlay_controller.visibility(),
            &crate::HudVisibilityState::PassiveToast { .. }
        ));

        link.push_wire(json!({ "method": "kb.cs.hide", "params": {} }));
        store
            .six_layer_running
            .as_ref()
            .unwrap()
            .bridge_observer()
            .received(1);
        store.poll_at(mi_test_support::epoch());
        assert!(
            matches!(
                store.overlay_controller.visibility(),
                &crate::HudVisibilityState::PassiveToast { .. }
            ),
            "kb.cs.hide must never clobber an active PassiveToast on firmware {version}"
        );

        let is_cs_visible = |s: &WorkbenchStore| {
            matches!(
                s.projection().overlay.content,
                crate::ActiveHudContent::InteractiveCheatSheet(_)
            )
        };

        link.push_wire(json!({ "method": "kb.cs.show", "params": {} }));
        poll_until(&mut store, is_cs_visible);

        link.push_wire(json!({ "method": "kb.cs.hide", "params": {} }));
        poll_until(&mut store, |s| !is_cs_visible(s));

        link.push_wire(json!({ "method": "kb.cs.toggle", "params": {} }));
        poll_until(&mut store, is_cs_visible);

        link.push_wire(json!({ "method": "kb.cs.toggle", "params": {} }));
        poll_until(&mut store, |s| !is_cs_visible(s));

        let dup_event = crate::store::HardwareLoopEvent::CheatSheetNotification {
            session_id: session.id,
            ingress_sequence: 9001,
            kind: crate::CheatSheetNotificationKind::Show,
        };
        store.hardware_event_tx.send(dup_event).unwrap();
        poll_until(&mut store, is_cs_visible);

        let duplicate_toggle = crate::store::HardwareLoopEvent::CheatSheetNotification {
            session_id: session.id,
            ingress_sequence: 9001,
            kind: crate::CheatSheetNotificationKind::Toggle,
        };
        store.hardware_event_tx.send(duplicate_toggle).unwrap();
        store.poll_at(mi_test_support::epoch());
        assert!(
            is_cs_visible(&store),
            "duplicate (session_id, ingress_sequence) must be ignored on firmware {version}"
        );

        if version == "0.6.3" {
            let edit = store
                .projection()
                .inspector
                .editable()
                .expect("editable inspector");
            assert!(!edit.v070_hardware_mouse_supported);
            store
                .dispatch_inspector_action(crate::InspectorAction::SetJoystickMode(
                    crate::JoystickControlMode::Mouse,
                ))
                .unwrap();
            let updated = store
                .projection()
                .inspector
                .editable()
                .expect("editable inspector after SetJoystickMode");
            assert!(!updated.v070_hardware_mouse_supported);
            assert!(updated.joystick_mode_summary.contains("0.7.0-rc.16+"));
        }

        if let Some(running) = store.six_layer_running.take() {
            running.shutdown(&store.tokio_runtime).unwrap();
        }
        responder.abort();
    }
}

#[test]
fn v070_power_status_badge_formats_and_gates_by_support_and_connection() {
    let mut proj = V070HardwareProjection::default();
    assert!(crate::PowerStatusBadgeProjection::from_v070(&proj, false).is_none());
    assert!(crate::PowerStatusBadgeProjection::from_v070(&proj, true).is_none());

    proj.supported = true;
    let unsynced = crate::PowerStatusBadgeProjection::from_v070(&proj, true)
        .expect("supported connected device produces badge");
    assert_eq!(unsynced.summary_label, "电量读取中");
    assert_eq!(unsynced.usb_mode, "");

    proj.synced = true;
    proj.battery_percent = Some(88);
    proj.is_charging = Some(true);
    proj.pm_state.usb_host_hold = true;
    proj.pm_state.state = "idle".into();
    let charging_hold = crate::PowerStatusBadgeProjection::from_v070(&proj, true).unwrap();
    assert_eq!(charging_hold.usb_mode, "usb.host 保持");
    assert_eq!(
        charging_hold.summary_label,
        "88% 充电中 · usb.host 保持 · 待机"
    );

    proj.battery_percent = None;
    proj.is_charging = None;
    proj.pm_state.line_powered = true;
    proj.pm_state.usb_host_hold = false;
    proj.pm_config.host_sleep = true;
    proj.pm_state.state = "active".into();
    let line_follow = crate::PowerStatusBadgeProjection::from_v070(&proj, true).unwrap();
    assert_eq!(line_follow.usb_mode, "跟随宿主");
    assert_eq!(line_follow.summary_label, "USB 供电 · 跟随宿主");

    proj.battery_percent = Some(50);
    proj.is_charging = Some(false);
    proj.pm_config.host_sleep = false;
    proj.pm_config.auto_sleep = false;
    proj.pm_state.state = "sleep".into();
    let awake_sleep = crate::PowerStatusBadgeProjection::from_v070(&proj, true).unwrap();
    assert_eq!(awake_sleep.summary_label, "50% · 常醒 · 休眠");
}
