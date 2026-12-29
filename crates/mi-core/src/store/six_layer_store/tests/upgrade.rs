use super::*;

#[test]
fn six_layer_breaking_upgrade_preserves_original_backup_chain_for_exact_restore() {
    const SIX_SOURCE: &[u8] =
        include_bytes!("../../../../../mi-model/fixtures/device/synthetic-six-layer-source.json");
    const SMART: &[u8] = include_bytes!(
        "../../../../../mi-model/fixtures/device/synthetic-smart-actions-object.json"
    );
    const STALE_V1_SMART: &[u8] = br#"{"smart_actions":[]}"#;

    let v2_template = mi_model::apply::compile_six_layer_profile(SIX_SOURCE, Some(SMART)).unwrap();
    let mut v1_value: serde_json::Value = serde_json::from_slice(&v2_template.keymap).unwrap();
    for layer_idx in 1..6 {
        let tokens: Vec<&str> = if (1..=2).contains(&layer_idx) {
            mi_model::direct_controls::DIRECT_CONTROLS[(layer_idx - 1) * 20..layer_idx * 20]
                .iter()
                .map(|c| c.token)
                .collect()
        } else {
            vec!["KC_NONE"; 20]
        };
        let rows = serde_json::json!([
            &tokens[0..2],
            &tokens[2..6],
            &tokens[6..10],
            &tokens[10..13]
        ]);
        let layer_obj = v1_value["profiles"][1]["layers"][layer_idx]
            .as_object_mut()
            .unwrap();
        layer_obj.remove("lights");
        layer_obj["layout"]["base"] = rows.clone();
        layer_obj["layout"]["keymap"] = rows;
        layer_obj["layout"]["encoders"] = serde_json::json!([&tokens[13..16]]);
        for slot in 0..4 {
            layer_obj["layout"]["joystick"]["sectors"][slot]["k"] =
                serde_json::json!(tokens[16 + slot]);
        }
    }
    let raw_doc: std::collections::BTreeMap<&str, &serde_json::value::RawValue> =
        serde_json::from_slice(SIX_SOURCE).unwrap();
    let raw_profiles: Vec<std::collections::BTreeMap<&str, &serde_json::value::RawValue>> =
        serde_json::from_str(raw_doc["profiles"].get()).unwrap();
    let raw_layers: Vec<&serde_json::value::RawValue> =
        serde_json::from_str(raw_profiles[0]["layers"].get()).unwrap();
    let raw_layer0 = raw_layers[0].get();
    let v1_managed_strings: Vec<String> = (1..6)
        .map(|i| serde_json::to_string(&v1_value["profiles"][1]["layers"][i]).unwrap())
        .collect();
    let v1_profile = format!(
        "{{\"id\":1,\"name\":\"{}\",\"layers\":[{},{}]}}",
        mi_model::apply::SIX_LAYER_PROFILE_NAME,
        raw_layer0,
        v1_managed_strings.join(",")
    );
    let v1_bytes = std::str::from_utf8(SIX_SOURCE)
        .unwrap()
        .replacen("\"activeProfileId\": 0", "\"activeProfileId\": 1", 1)
        .replacen(
            "  }] }],\n  \"macros\"",
            &format!("  }}] }},{v1_profile}],\n  \"macros\""),
            1,
        )
        .into_bytes();

    let dir = tempfile::tempdir().unwrap();
    let v1_backup = dir.path().join("six-layer-backup-v1");
    fs::create_dir_all(&v1_backup).unwrap();
    fs::write(v1_backup.join("keymap.json"), SIX_SOURCE).unwrap();
    fs::write(v1_backup.join("planned-keymap.json"), &v1_bytes).unwrap();
    fs::write(v1_backup.join("smart_actions.json"), STALE_V1_SMART).unwrap();
    fs::write(
        v1_backup.join("manifest.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "format": "micro-input-three-layer-recovery-v1",
            "previous_profile_index": 0,
            "previous_layer_index": 1,
            "planned_profile_index": 1,
            "keymap_sha256": crate::lighting_arbiter::sha256_hex(SIX_SOURCE),
            "planned_keymap_sha256": crate::lighting_arbiter::sha256_hex(&v1_bytes),
        }))
        .unwrap(),
    )
    .unwrap();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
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
                timeout: Duration::from_secs(2),
                interval: Duration::ZERO,
            },
        );
        let initial_v1 = v1_bytes.clone();
        let worker = tokio::spawn(async move {
            let mut incoming = mi_proto::NativeFramer::default();
            let outbound = mi_proto::NativeFramer::default();
            let mut active = 1u64;
            let mut keymap = initial_v1;
            let mut staged = Vec::new();
            while let Some(frame) = requests.recv().await {
                for bytes in incoming.feed(&frame).unwrap() {
                    let req: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                    let params = &req["params"];
                    let meta = |name: &str, data: &[u8]| {
                        let sha1 = mi_model::operation_record::file_value(data)["sha1"]
                            .as_str()
                            .unwrap()
                            .to_owned();
                        serde_json::json!({"name": name, "size": data.len(), "checksum": sha1})
                    };
                    let result = match req["method"].as_str().unwrap() {
                        "device.status" => serde_json::json!({
                            "version": "0.6.3",
                            "profile_index": active,
                            "layer_index": 2
                        }),
                        "fs.list" => serde_json::json!([
                            meta("keymap.json", &keymap),
                            meta("smart_actions.json", SMART)
                        ]),
                        "fs.readbin" => {
                            let file_bytes = match params["file"].as_str().unwrap() {
                                "keymap.json" => keymap.as_slice(),
                                "smart_actions.json" => SMART,
                                other => panic!("unexpected file {other}"),
                            };
                            let offset = params["offset"].as_u64().unwrap() as usize;
                            let len = params["len"].as_u64().unwrap() as usize;
                            let end = (offset + len).min(file_bytes.len());
                            serde_json::json!({
                                "total_size": file_bytes.len(),
                                "data": test_b64_encode(&file_bytes[offset..end])
                            })
                        }
                        "fs.txbegin" => serde_json::json!({"tx": 77}),
                        "fs.writebin" => {
                            staged.extend(test_b64_decode(params["data"].as_str().unwrap()));
                            serde_json::Value::Null
                        }
                        "fs.txcommit" => {
                            keymap = std::mem::take(&mut staged);
                            let parsed: serde_json::Value =
                                serde_json::from_slice(&keymap).unwrap();
                            active = parsed["activeProfileId"].as_u64().unwrap();
                            serde_json::Value::Null
                        }
                        other => panic!("unexpected method {other}"),
                    };
                    let reply = serde_json::json!({"id": req["id"], "result": result});
                    let mut wire = reply.to_string();
                    wire.push('\n');
                    for out in outbound.encode(wire.as_bytes()).unwrap() {
                        let _ = inject.send(out);
                    }
                }
            }
            keymap
        });

        let prepared = session.prepare_six_layer_write(dir.path()).await.unwrap();
        six_layer_runtime::merge_previous_original_into_backup(&v1_backup, &prepared.backup)
            .unwrap();
        let v2_candidate = prepared.candidate.clone();
        let receipt = session.apply_six_layer_write(prepared).await.unwrap();
        fs::remove_dir_all(&v1_backup).unwrap();

        assert_eq!(
            fs::read(receipt.backup.join("keymap.json")).unwrap(),
            SIX_SOURCE
        );
        assert_eq!(
            fs::read(receipt.backup.join("previous-planned-keymap.json")).unwrap(),
            v1_bytes
        );
        assert_eq!(
            fs::read(receipt.backup.join("smart_actions.json")).unwrap(),
            SMART
        );
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(receipt.backup.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(
            manifest["keymap_sha256"].as_str(),
            Some(crate::lighting_arbiter::sha256_hex(SIX_SOURCE).as_str())
        );
        assert_eq!(manifest["previous_profile_index"].as_u64(), Some(0));
        assert_eq!(manifest["previous_layer_index"].as_u64(), Some(1));
        assert_eq!(
            fs::read(receipt.backup.join("planned-keymap.json")).unwrap(),
            v2_candidate
        );
        assert_eq!(
            session
                .verify_six_layer_files(&v2_candidate, Some(SMART), 1)
                .await
                .unwrap(),
            2
        );

        session
            .restore_six_layer_backup(&receipt.backup)
            .await
            .unwrap();
        session.shutdown().await;
        drop(session);

        let restored = worker.await.unwrap();
        assert_eq!(restored, SIX_SOURCE);
    });

    let proj_dir = tempfile::tempdir().unwrap();
    let mut config = WorkbenchStoreConfig::isolated(proj_dir.path());
    config.isolated = false;
    config.auto_connect_usb = false;
    let mut store = WorkbenchStore::open(config).unwrap();
    let dummy_session = mock_session(&store.tokio_runtime);
    let mut dummy_running =
        six_layer_runtime::RunningSixLayer::isolated(dummy_session.clone(), proj_dir.path());
    store.tokio_runtime.block_on(dummy_session.shutdown());
    dummy_running.installation.plan = store.compiled_six_layer_plan().unwrap();
    dummy_running.installation.status = InstallationStatus::RecoveryRequired;
    store.six_layer_state.installation = Some(dummy_running.installation.clone());
    drop(dummy_running);
    store.commit_runtime_update();
    assert!(!store.projection.sidebar.board_layers.can_apply);
    assert_eq!(
        store
            .projection
            .sidebar
            .board_layers
            .apply_block_reason
            .as_str(),
        "档位恢复记录尚未处理，请先恢复原键盘配置"
    );
}

#[test]
fn one_shot_unconfirmed_receipt_preserves_six_layer_while_unconfirmed_cleanup_fences_receiver() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let session = mock_session(&store.tokio_runtime);
    let mut running = six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    let (tx, rx) = std::sync::mpsc::sync_channel(4);
    running.receipts = Some(rx);
    store.six_layer_running = Some(running);

    tx.send(mi_macos::HostActionReceipt {
        action_type: "voice_start".into(),
        binding_id: "AG10".into(),
        profile_id: "ag".into(),
        target: "com.google.antigravity".into(),
        outcome: "unconfirmed".into(),
        detail: "live_voice_readback_timeout".into(),
        text_byte_len: None,
        timestamp_ms: 1,
    })
    .unwrap();

    store.poll_six_layer_runtime();
    assert!(store
        .six_layer_running
        .as_ref()
        .unwrap()
        .receiver
        .failure()
        .is_none());
    assert_eq!(
        store.status_message,
        "动作读回未确认 · 实时语音状态回读超时，请检查目标窗口"
    );
    assert_eq!(
        store
            .last_host_action_receipt()
            .map(|receipt| receipt.detail.as_str()),
        Some("live_voice_readback_timeout")
    );

    store
        .live_executor
        .finish_retirement(&Err("cleanup failed".into()));
    store.poll_six_layer_runtime();
    assert!(store.six_layer_running.as_ref().unwrap().is_retired());
    assert_eq!(store.status_message, "宿主动作清理未确认，输入已暂停");
}

#[test]
fn profile_lock_accessibility_caution_and_competing_host_notice_work_end_to_end() {
    let driver = mi_macos::RecordingOsDriver::new(true);
    let executor = mi_macos::LiveHostActionExecutor::new(driver.clone());
    assert!(executor.is_accessibility_trusted());
    driver.set_accessibility_trusted(false);
    assert!(!executor.is_accessibility_trusted());
    executor.open_accessibility_settings().unwrap();
    assert!(driver.events().iter().any(|ev| matches!(
        ev,
        mi_macos::RecordedOsEvent::OpenApplication(target)
            if target == "com.apple.systempreferences.accessibility"
    )));

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    store
        .document_store
        .set_unified_profile_mode(false)
        .unwrap();
    store.set_host_execution_enabled(true).unwrap();
    store.set_accessibility_trusted_for_test(Some(false));
    assert!(!store.projection.header.accessibility_trusted);
    assert!(!store.projection.status_menu.accessibility_trusted);
    assert_eq!(
        store.projection.header.ready_state,
        crate::header::HeaderReadyState::Caution {
            text: "待授权辅助功能".to_string()
        }
    );
    assert_eq!(
        store.projection.header.banner,
        crate::OwnershipBannerState::Caution {
            reason: "缺少 macOS 辅助功能权限，按键动作已被系统拦截，请打开辅助功能设置授权"
                .to_string()
        }
    );
    store
        .dispatch_status_menu_action(
            crate::status_menu::StatusMenuAction::OpenAccessibilitySettings,
        )
        .unwrap();
    assert_eq!(
        store
            .last_host_action_receipt
            .as_ref()
            .map(|r| r.action_type.as_str()),
        Some("open_accessibility_settings")
    );

    store.set_accessibility_trusted_for_test(Some(true));
    store.set_competing_input_app_running_for_test(true);
    assert_eq!(
        store
            .projection
            .status_menu
            .competing_host_notice
            .as_deref(),
        Some("检测到原版 Input 正在后台抢占层切换，建议开启「锁定当前方案」")
    );

    let ag_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Antigravity)
        .unwrap();
    let dsh_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::DeepseekHarness)
        .unwrap();
    store.browse_profile(&ag_id).unwrap();
    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(true))
        .unwrap();
    assert!(store.projection.sidebar.is_profile_locked);
    assert_eq!(
        store.projection.sidebar.locked_profile_id.as_deref(),
        Some(ag_id.as_str())
    );
    assert_eq!(
        store.projection.status_menu.routing_mode_summary,
        "已锁定 · 忽略前台切换与外部干扰"
    );
    assert_eq!(
        store
            .projection
            .status_menu
            .competing_host_notice
            .as_deref(),
        Some("检测到原版 Input 正在后台运行，已由方案锁定隔离干扰")
    );

    assert!(!store.foreground_changed(Some("com.deepseek.dsh")));
    assert_eq!(
        store.resolved_active_profile_id().as_deref(),
        Some(ag_id.as_str())
    );

    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::SelectProfile(dsh_id.clone()))
        .unwrap();
    assert_eq!(
        store.projection.sidebar.locked_profile_id.as_deref(),
        Some(dsh_id.as_str())
    );

    store
        .dispatch_status_menu_action(crate::status_menu::StatusMenuAction::SetProfileLocked(
            false,
        ))
        .unwrap();
    assert!(!store.projection.status_menu.is_profile_locked);
    assert!(store.projection.status_menu.locked_profile_id.is_none());
}

#[test]
fn compile_profile_twenty_slots_excludes_joystick_slots_when_mode_is_mouse_scroll_or_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let mut custom_pid = String::new();
    store
        .document_store
        .update(|draft| {
            custom_pid = draft.create_profile("Joystick Routing Test")?;
            Ok(())
        })
        .unwrap();
    store.commit_runtime_update();
    store.browse_profile(&custom_pid).unwrap();
    let lid = store.selected_layer_id().unwrap().to_string();

    let catalog = mi_model::draft::actions();
    let search_action = catalog.iter().find(|a| a.id == "search").unwrap().clone();
    store
        .document_store
        .update(|draft| {
            draft.set_control_settings(
                &custom_pid,
                &lid,
                mi_model::control_settings::ControlSettings {
                    joystick_mode: "logical_sectors".into(),
                    active_sectors: 4,
                    encoder_hold_action_id: None,
                },
            )?;
            draft.assign(&json!(custom_pid), &json!(lid), 0, search_action.clone())?;
            for slot in 16..=19 {
                draft.assign(&json!(custom_pid), &json!(lid), slot, search_action.clone())?;
            }
            Ok(())
        })
        .unwrap();

    let logical_plan = store.compile_profile_twenty_slots(&custom_pid).unwrap();
    assert!(logical_plan.actions[0].is_some());
    assert!(logical_plan.actions[16..20].iter().all(|a| a.is_some()));

    for mode in [
        crate::JoystickControlMode::Mouse,
        crate::JoystickControlMode::Scroll,
        crate::JoystickControlMode::Source,
    ] {
        store
            .dispatch_inspector_action(crate::InspectorAction::SetJoystickMode(mode))
            .unwrap();
        let plan = store.compile_profile_twenty_slots(&custom_pid).unwrap();
        assert!(
            plan.actions[0].is_some(),
            "key slot 0 stays active in {mode:?}"
        );
        assert!(
            plan.actions[16..20].iter().all(|a| a.is_none()),
            "joystick slots 16..=19 must be excluded in {mode:?}"
        );
    }

    store
        .dispatch_inspector_action(crate::InspectorAction::SetJoystickMode(
            crate::JoystickControlMode::LogicalSectors,
        ))
        .unwrap();
    let restored = store.compile_profile_twenty_slots(&custom_pid).unwrap();
    assert!(restored.actions[16..20].iter().all(|a| a.is_some()));
}
