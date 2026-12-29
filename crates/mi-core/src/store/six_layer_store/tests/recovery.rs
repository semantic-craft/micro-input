use super::*;

#[test]
fn six_layer_store_health_startup_and_resume_accept_v070_mouse_and_scroll_and_reject_on_v063() {
    const SIX_SOURCE: &[u8] =
        include_bytes!("../../../../../mi-model/fixtures/device/synthetic-six-layer-source.json");
    const SMART: &[u8] = include_bytes!(
        "../../../../../mi-model/fixtures/device/synthetic-smart-actions-object.json"
    );

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();

    let ag_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Antigravity)
        .unwrap();
    store.browse_profile(&ag_id).unwrap();
    store
        .dispatch_inspector_action(crate::InspectorAction::SetJoystickMode(
            crate::JoystickControlMode::Mouse,
        ))
        .unwrap();

    let plan = store.compiled_six_layer_plan().unwrap();
    assert!(plan
        .hosts
        .iter()
        .any(|h| h.joystick_mode.as_deref() == Some("MOUSE")));
    assert!(plan.validate_current().is_ok());
    assert!(plan.validate_for_firmware(None).is_ok());
    assert!(plan.validate_for_firmware(Some("0.7.0-rc.16")).is_ok());
    assert!(plan.validate_for_firmware(Some("0.7.0")).is_ok());
    assert!(plan.validate_for_firmware(Some("0.6.3")).is_err());

    for (hw_mode, cli_mode) in [("MOUSE", "mouse"), ("SCROLL", "scroll")] {
        let compiled = mi_model::apply::compile_six_layer_profile_for_firmware(
            SIX_SOURCE,
            Some(SMART),
            Some("0.7.0-rc.16"),
            Some(hw_mode),
        )
        .unwrap();

        let backup = dir.path().join(format!("backup-{cli_mode}"));
        fs::create_dir_all(&backup).unwrap();
        fs::write(backup.join("keymap.json"), SIX_SOURCE).unwrap();
        fs::write(backup.join("planned-keymap.json"), &compiled.keymap).unwrap();
        fs::write(backup.join("smart_actions.json"), SMART).unwrap();

        let base_session = mock_session(&store.tokio_runtime);
        let mut template_running =
            six_layer_runtime::RunningSixLayer::isolated(base_session.clone(), dir.path());
        template_running.installation.profile_index = compiled.profile_index;
        template_running.installation.backup = backup.clone();
        template_running.installation.plan = plan.clone();
        template_running.installation.plan.codex_joystick_mode = Some(hw_mode.to_string());
        for host in &mut template_running.installation.plan.hosts {
            host.joystick_mode = Some(hw_mode.to_string());
        }
        let inst = template_running.installation.clone();
        drop(template_running);
        store.tokio_runtime.block_on(base_session.shutdown());

        assert!(
            validate_six_layer_installation_health(&inst, None).is_ok(),
            "{hw_mode} installation must pass pre-connect startup health check"
        );
        assert!(validate_six_layer_installation_health(&inst, Some("0.7.0-rc.16")).is_ok());
        let err_v063 = validate_six_layer_installation_health(&inst, Some("0.6.3")).unwrap_err();
        assert!(err_v063.contains("0.7.0-rc.16"));

        let mut tampered_inst = inst.clone();
        let tampered_backup = dir.path().join(format!("backup-tampered-{cli_mode}"));
        fs::create_dir_all(&tampered_backup).unwrap();
        let tampered_keymap = String::from_utf8(compiled.keymap.clone())
            .unwrap()
            .replacen("KV_OAI_AG06", "KC_A", 1)
            .into_bytes();
        fs::write(tampered_backup.join("planned-keymap.json"), tampered_keymap).unwrap();
        fs::write(tampered_backup.join("smart_actions.json"), SMART).unwrap();
        tampered_inst.backup = tampered_backup;
        assert!(
            validate_six_layer_installation_health(&tampered_inst, Some("0.7.0-rc.16")).is_err(),
            "manual key edits must still be strictly rejected on 0.7.0-rc.16"
        );

        store.tokio_runtime.block_on(async {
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
            let expected_km = compiled.keymap.clone();
            let worker = tokio::spawn(async move {
                let mut incoming = mi_proto::NativeFramer::default();
                let outbound = mi_proto::NativeFramer::default();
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
                                "version": "0.7.0-rc.16",
                                "profile_index": 1,
                                "layer_index": 2
                            }),
                            "fs.list" => serde_json::json!([
                                meta("keymap.json", &expected_km),
                                meta("smart_actions.json", SMART)
                            ]),
                            "fs.readbin" => {
                                let file_bytes = match params["file"].as_str().unwrap() {
                                    "keymap.json" => expected_km.as_slice(),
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
            });

            let resume_action = six_layer_runtime::inspect_resume_snapshot(
                &session,
                &compiled.keymap,
                Some(SMART),
                compiled.profile_index,
            )
            .await
            .unwrap();
            assert_eq!(
                resume_action,
                six_layer_runtime::ResumeSnapshotAction::VerifyReady { layer: 2 }
            );
            session.shutdown().await;
            worker.abort();
        });
    }

    let compiled_mouse = mi_model::apply::compile_six_layer_profile_for_firmware(
        SIX_SOURCE,
        Some(SMART),
        Some("0.7.0-rc.16"),
        Some("MOUSE"),
    )
    .unwrap();
    let backup_poll = dir.path().join("backup-poll-mouse");
    fs::create_dir_all(&backup_poll).unwrap();
    fs::write(backup_poll.join("keymap.json"), SIX_SOURCE).unwrap();
    fs::write(
        backup_poll.join("planned-keymap.json"),
        &compiled_mouse.keymap,
    )
    .unwrap();
    fs::write(backup_poll.join("smart_actions.json"), SMART).unwrap();

    let s_v063 = make_mock_firmware_session(&store.tokio_runtime, "0.6.3");
    let mut r_v063 = six_layer_runtime::RunningSixLayer::isolated(s_v063.clone(), dir.path());
    r_v063.installation.profile_index = 1;
    r_v063.installation.backup = backup_poll.clone();
    r_v063.installation.plan = plan.clone();
    store.tokio_runtime.block_on(s_v063.shutdown());
    let (tx_bad, rx_bad) = std::sync::mpsc::channel();
    tx_bad.send(Ok(Some(r_v063))).unwrap();
    store.six_layer_job = Some(rx_bad);
    store.poll_six_layer_runtime();
    assert!(
        store.six_layer_running.is_none(),
        "poll_six_layer_runtime must reject MOUSE installation when connected firmware is 0.6.3"
    );
    assert!(store.status_message.contains("0.7.0-rc.16"));

    let s_v070 = make_mock_firmware_session(&store.tokio_runtime, "0.7.0-rc.16");
    let mut r_v070 = six_layer_runtime::RunningSixLayer::isolated(s_v070.clone(), dir.path());
    r_v070.installation.profile_index = 1;
    r_v070.installation.backup = backup_poll;
    r_v070.installation.plan = plan;
    store.tokio_runtime.block_on(s_v070.shutdown());
    let (tx_ok, rx_ok) = std::sync::mpsc::channel();
    tx_ok.send(Ok(Some(r_v070))).unwrap();
    store.six_layer_job = Some(rx_ok);
    store.poll_six_layer_runtime();
    assert!(store.six_layer_running.is_some());
    assert_eq!(
        store
            .projection()
            .v070_hardware
            .active_joystick_mode
            .as_deref(),
        Some("mouse")
    );
    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
}

#[test]
fn retry_host_cleanup_after_six_layer_fence_clears_caution_banner_and_status() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let session = mock_session(&store.tokio_runtime);
    let mut running = six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.set_executor_handle_for_test(std::thread::spawn(|| {
        Err("unconfirmed:dictation_readback".to_string())
    }));
    store.six_layer_running = Some(running);

    store
        .live_executor
        .finish_retirement(&Err("cleanup failed".into()));
    store.poll_six_layer_runtime();

    assert!(store.six_layer_running.as_ref().unwrap().is_retired());
    assert_eq!(
        store.status_message,
        "宿主动作清理未确认 · 听写状态回读未确认，请检查原窗口是否仍在录音"
    );
    assert!(store.projection().status_menu.can_retry_host_cleanup);
    assert!(store.projection().header.can_retry_host_cleanup);
    assert!(matches!(
        &store.projection().header.banner,
        OwnershipBannerState::Caution { reason }
            if reason == "听写状态回读未确认，请检查原窗口是否仍在录音"
    ));

    store.poll_six_layer_runtime();
    assert_eq!(
        store.status_message,
        "宿主动作清理未确认 · 听写状态回读未确认，请检查原窗口是否仍在录音"
    );

    store.retry_host_cleanup();
    assert!(store.six_layer_running.is_none());
    assert!(store.six_layer_view.is_none());
    assert_eq!(store.status_message, "已完成宿主动作清理");
    assert!(!store.projection().status_menu.can_retry_host_cleanup);
    assert!(!store.projection().header.can_retry_host_cleanup);
    assert!(store.projection().status_menu.host_caution_notice.is_none());
    assert!(!store.projection().header.banner.is_caution());

    store.poll_six_layer_runtime();
    assert_eq!(store.status_message, "已完成宿主动作清理");
    assert!(!store.projection().header.banner.is_caution());

    let session2 = mock_session(&store.tokio_runtime);
    let mut running2 = six_layer_runtime::RunningSixLayer::isolated(session2, dir.path());
    running2.readiness.configuration_observed = true;
    running2.readiness.keyboard_grabbed = true;
    running2.set_executor_handle_for_test(std::thread::spawn(|| {
        Err("apple_fn_cleanup_unconfirmed".to_string())
    }));
    store.six_layer_running = Some(running2);
    assert!(store.suspend_for_six_layer_operation().is_err());
    assert!(matches!(
        store.system_lifecycle,
        SystemLifecycle::CleanupFailed(_)
    ));
    assert!(store.live_executor.has_unconfirmed_cleanup());
    assert!(store.projection().status_menu.can_retry_host_cleanup);
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("苹果 Fn 听写键释放未确认，请点击「重试清理」")
    );

    store.set_host_execution_enabled(true).unwrap();
    assert_eq!(store.system_lifecycle, SystemLifecycle::Awake);
    assert!(!store.live_executor.has_unconfirmed_cleanup());
    assert!(!store.projection().status_menu.can_retry_host_cleanup);
    assert!(store.projection().status_menu.host_caution_notice.is_none());
    assert!(!store.projection().header.banner.is_caution());
    assert_eq!(store.status_message, "已启用软件按键映射");
}

#[test]
fn six_layer_auto_resume_backoff_schedule_caps_at_thirty_seconds() {
    assert_eq!(six_layer_auto_resume_backoff(0), Duration::from_secs(3));
    assert_eq!(six_layer_auto_resume_backoff(1), Duration::from_secs(5));
    assert_eq!(six_layer_auto_resume_backoff(2), Duration::from_secs(10));
    assert_eq!(six_layer_auto_resume_backoff(3), Duration::from_secs(20));
    assert_eq!(six_layer_auto_resume_backoff(4), Duration::from_secs(30));
    assert_eq!(six_layer_auto_resume_backoff(12), Duration::from_secs(30));
    assert_eq!(
        six_layer_auto_resume_backoff(u8::MAX),
        Duration::from_secs(30)
    );
}

#[test]
fn auto_resume_retries_past_three_attempts_respects_cleanup_and_spaces_after_errors() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = WorkbenchStoreConfig::isolated(dir.path());
    config.isolated = false;
    config.auto_connect_usb = false;
    let mut store = WorkbenchStore::open(config).unwrap();
    store.config.auto_connect_usb = true;

    let dummy_session = mock_session(&store.tokio_runtime);
    let mut dummy_running =
        six_layer_runtime::RunningSixLayer::isolated(dummy_session.clone(), dir.path());
    store.tokio_runtime.block_on(dummy_session.shutdown());
    dummy_running.installation.plan = store.compiled_six_layer_plan().unwrap();
    dummy_running.installation.status = InstallationStatus::Applied;
    store.six_layer_state.installation = Some(dummy_running.installation.clone());
    drop(dummy_running);

    let mut now = mi_test_support::epoch();
    store
        .live_executor
        .finish_retirement(&Err("cleanup failed".into()));
    let mut probe_called = false;
    assert!(store
        .take_auto_resume_six_layer_attempt(now, || {
            probe_called = true;
            true
        })
        .is_none());
    assert!(!probe_called);
    assert_eq!(store.six_layer_auto_resume_attempts, 0);

    store.live_executor.stop_owned_actions().unwrap();
    let expected_backoffs = [3_u64, 5, 10, 20, 30, 30];
    for (idx, expected_secs) in expected_backoffs.iter().enumerate() {
        assert!(
            store
                .take_auto_resume_six_layer_attempt(now, || true)
                .is_some(),
            "attempt {idx} must remain eligible"
        );
        assert_eq!(store.six_layer_auto_resume_attempts, (idx + 1) as u8);
        assert_eq!(
            store.six_layer_next_auto_resume_at,
            Some(now + Duration::from_secs(*expected_secs))
        );
        assert!(store
            .take_auto_resume_six_layer_attempt(
                now + Duration::from_secs(*expected_secs - 1),
                || true,
            )
            .is_none());
        now += Duration::from_secs(*expected_secs);
    }

    store.six_layer_auto_resume_attempts = u8::MAX;
    store.six_layer_next_auto_resume_at = None;
    assert!(store
        .take_auto_resume_six_layer_attempt(now, || true)
        .is_some());
    assert_eq!(store.six_layer_auto_resume_attempts, u8::MAX);
    assert_eq!(
        store.six_layer_next_auto_resume_at,
        Some(now + Duration::from_secs(30))
    );

    store.six_layer_auto_resume_attempts = 2;
    store.six_layer_next_auto_resume_at = Some(now);
    let failure_time = now + Duration::from_secs(8);
    store.update_now = failure_time;
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(Err("wait_ready timeout".into())).unwrap();
    store.six_layer_job = Some(rx);
    store.config.auto_connect_usb = false;
    store.poll_six_layer_runtime();
    assert_eq!(store.status_message, "wait_ready timeout");
    assert_eq!(
        store.six_layer_next_auto_resume_at,
        Some(failure_time + Duration::from_secs(5))
    );
}
