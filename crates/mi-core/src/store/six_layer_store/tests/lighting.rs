use super::*;

#[test]
fn six_layer_v2_green_and_blue_per_key_sync_without_preview_or_rgbcfg_and_extinguishes_on_disable()
{
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    store
        .document_store
        .set_unified_profile_mode(false)
        .unwrap();
    let (_link, session, rpc_rx) = spawn_thstatus_mock_session(&store.tokio_runtime);
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.attach_test_vendor_session(&store.tokio_runtime, session);
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);

    store
        .dispatch_session_strip_action(SessionStripAction::SetGlowOnWorking(true))
        .unwrap();
    let initial_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(initial_rpc["method"], "v.oai.thstatus");
    wait_lighting_synced(&mut store, true);
    store.ingest_four_app_candidates(vec![
        FourAppLiveCandidate {
            place: mi_model::navigation_history::NavigationPlace::antigravity(
                "conv-running",
                "/ws/run",
            ),
            title: "Running Task".into(),
            phase: FourAppSessionKind::Working,
            watermark: "wm-run".into(),
            last_modified_ms: 9_000,
            last_user_view_ms: 9_000,
            updated_at_ms: 9_000,
            status_detail: None,
        },
        FourAppLiveCandidate {
            place: mi_model::navigation_history::NavigationPlace::antigravity(
                "conv-completed",
                "/ws/done",
            ),
            title: "Completed Task".into(),
            phase: FourAppSessionKind::BlueDotCompleted,
            watermark: "wm-done".into(),
            last_modified_ms: 8_000,
            last_user_view_ms: 1_000,
            updated_at_ms: 8_000,
            status_detail: None,
        },
    ]);

    let first_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(first_rpc["method"], "v.oai.thstatus");
    wait_lighting_synced(&mut store, true);
    let keys = first_rpc["params"].as_array().unwrap();
    let key_names: Vec<&str> = keys.iter().map(|k| k["k"].as_str().unwrap()).collect();
    assert_eq!(
        key_names,
        vec![
            "AG00", "AG01", "AG02", "AG03", "AG04", "AG05", "AG06", "AG07", "AG08", "AG09", "AG10",
            "AG11", "AG12", "AG13", "AG14", "AG15", "AG16", "AG17"
        ]
    );
    assert_eq!(keys[6]["c"], 0x0088FF);
    assert_eq!(keys[6]["e"], 1);
    assert_eq!(keys[7]["c"], 0x00FF66);
    assert_eq!(keys[7]["e"], 4);
    for empty_idx in (0..6).chain(8..18) {
        assert_eq!(keys[empty_idx]["c"], 0);
        assert_eq!(keys[empty_idx]["b"], 0.0);
    }

    store
        .dispatch_session_strip_action(SessionStripAction::TriggerTestLighting(Some(
            FourAppAgentPhase::Error,
        )))
        .unwrap();
    let preview_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(preview_rpc["method"], "v.oai.thstatus");
    wait_lighting_synced(&mut store, true);
    let preview_keys = preview_rpc["params"].as_array().unwrap();
    assert!(preview_keys.iter().all(|entry| entry["c"] == 0xFF2200));
    assert_eq!(preview_keys[0]["sa"], true);
    assert!(preview_keys[1..].iter().all(|entry| entry["sa"] == false));

    store
        .dispatch_session_strip_action(SessionStripAction::SetLightingEnabled(false))
        .unwrap();
    let extinguish_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(extinguish_rpc["method"], "v.oai.thstatus");
    assert!(!store.lighting_arbiter.hardware_synced);
    let off_keys = extinguish_rpc["params"].as_array().unwrap();
    assert_eq!(off_keys.len(), 18);
    assert!(off_keys
        .iter()
        .all(|entry| entry["c"] == 0 && entry["b"] == 0.0 && entry["e"] == 0));
    store.six_layer_running.as_ref().unwrap().wait_bridge_idle();
    assert!(rpc_rx.try_recv().is_err());

    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
}

#[test]
fn six_layer_v2_vendor_hid_slot_press_routes_through_executor_and_preserves_r21_on_vendor_disconnect(
) {
    use mi_proto::Framer;
    let directory = tempfile::tempdir().unwrap();
    let store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let (link, session, _rpc_rx) = spawn_thstatus_mock_session(&store.tokio_runtime);
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.installation.plan = store.compiled_six_layer_plan().unwrap();
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.receiver.arm().unwrap();
    running.armed = true;
    running.set_execution_policy(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(1),
    );
    running.navigation = Some(store.session_navigation.dispatch.clone());
    running.set_v070_inbox(store.hardware_event_tx.clone());
    let wake =
        mi_test_support::Wake::register(|cb| store.hardware_event_tx.set_wake_callback(Some(cb)));
    running.start_executor(Arc::clone(&store.live_executor));
    running.attach_test_vendor_session(&store.tokio_runtime, session.clone());

    let framer = mi_proto::NativeFramer::default();
    for packet in [
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":1}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":1}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":0}}"#,
    ] {
        let mut line = packet.to_string();
        line.push('\n');
        for frame in framer.encode(line.as_bytes()).unwrap() {
            link.inject.send(frame).unwrap();
        }
    }

    wake.until(Duration::from_secs(2), || {
        running.first_event_verified.load(Ordering::Acquire)
    });
    assert!(running.first_event_verified.load(Ordering::Acquire));
    assert_eq!(running.observed_layer.load(Ordering::Acquire), 2);
    assert!(running.receiver.failure().is_none());

    store.tokio_runtime.block_on(session.shutdown());
    running
        .bridge_observer()
        .until(|| !running.vendor_bridge_connected());
    assert!(!running.vendor_bridge_connected());
    assert!(running.receiver.failure().is_none());

    running.shutdown(&store.tokio_runtime).unwrap();
}

#[test]
fn six_layer_disconnected_and_faulty_bridge_report_truthful_unsynced_lighting_until_confirmed() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    store
        .document_store
        .set_unified_profile_mode(false)
        .unwrap();
    let closed_session = mock_session(&store.tokio_runtime);
    store.tokio_runtime.block_on(closed_session.shutdown());
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(closed_session, directory.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);

    store
        .dispatch_session_strip_action(SessionStripAction::SetGlowOnWorking(true))
        .unwrap();
    store.ingest_four_app_candidates(vec![FourAppLiveCandidate {
        place: mi_model::navigation_history::NavigationPlace::antigravity("conv-run", "/ws/run"),
        title: "Running Task".into(),
        phase: FourAppSessionKind::Working,
        watermark: "wm-1".into(),
        last_modified_ms: 5_000,
        last_user_view_ms: 5_000,
        updated_at_ms: 5_000,
        status_detail: None,
    }]);
    assert!(!store.lighting_arbiter.hardware_synced);
    assert_eq!(
        store.projection.sidebar.board_layers.observed_status,
        "档位配置已核验 · 最近确认档位 1 · 等待首次实体输入"
    );

    let fail_first = Arc::new(AtomicBool::new(true));
    let (_link, vendor_session, rpc_rx) =
        spawn_thstatus_mock_session_with_fault(&store.tokio_runtime, Arc::clone(&fail_first));
    store
        .six_layer_running
        .as_mut()
        .unwrap()
        .attach_test_vendor_session(&store.tokio_runtime, vendor_session.clone());
    let failed_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let failed_at = mi_test_support::Latency::start();
    assert_eq!(failed_rpc["method"], "v.oai.thstatus");
    assert!(!store.lighting_arbiter.hardware_synced);
    store.poll_six_layer_runtime();
    store.six_layer_running.as_ref().unwrap().wait_bridge_idle();
    let gen_after_failure = store.projection_generation();
    for _ in 0..5 {
        store.poll_six_layer_runtime();
        assert!(matches!(
            rpc_rx.recv_timeout(Duration::from_millis(30)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
    }
    assert_eq!(store.projection_generation(), gen_after_failure);

    wait_lighting_synced_after_backoff(&mut store);
    let synced_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let elapsed = failed_at.elapsed();
    assert!(
        elapsed >= Duration::from_millis(1500),
        "early lighting retry after {elapsed:?}"
    );
    assert_eq!(synced_rpc["method"], "v.oai.thstatus");
    assert_eq!(synced_rpc["params"][0]["c"], 0);
    assert_eq!(synced_rpc["params"][6]["c"], 0x00FF66);
    assert_eq!(synced_rpc["params"][12]["c"], 0);

    store.tokio_runtime.block_on(vendor_session.shutdown());
    wait_lighting_synced(&mut store, false);
    store
        .dispatch_session_strip_action(SessionStripAction::SetLightingEnabled(false))
        .unwrap();
    let (_link2, vendor_reconnected, rpc_rx2) = spawn_thstatus_mock_session(&store.tokio_runtime);
    store
        .six_layer_running
        .as_mut()
        .unwrap()
        .attach_test_vendor_session(&store.tokio_runtime, vendor_reconnected);
    let reconnect_rpc = rpc_rx2.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(reconnect_rpc["method"], "v.oai.thstatus");
    assert!(reconnect_rpc["params"]
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| entry["c"] == 0 && entry["b"] == 0.0));

    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
}

#[test]
fn browsing_native_codex_keeps_editor_locked_without_suspending_active_antigravity_lighting() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let (_link, session, rpc_rx) = spawn_thstatus_mock_session(&store.tokio_runtime);
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.installation.plan = store.compiled_six_layer_plan().unwrap();
    let active = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    running.set_routing_context(
        six_layer_runtime::SixLayerRoutingMode::Locked(Box::new(
            store.compile_profile_twenty_slots(&active).unwrap(),
        )),
        Some("com.google.antigravity"),
    );
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.attach_test_vendor_session(&store.tokio_runtime, session);
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);

    store
        .dispatch_session_strip_action(SessionStripAction::SetGlowOnWorking(true))
        .unwrap();
    let initial_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(initial_rpc["method"], "v.oai.thstatus");
    wait_lighting_synced(&mut store, true);
    store.ingest_four_app_candidates(vec![
        FourAppLiveCandidate {
            place: mi_model::navigation_history::NavigationPlace::antigravity(
                "conv-green",
                "/ws/green",
            ),
            title: "Running Green".into(),
            phase: FourAppSessionKind::Working,
            watermark: "wm-green".into(),
            last_modified_ms: 9_000,
            last_user_view_ms: 9_000,
            updated_at_ms: 9_000,
            status_detail: None,
        },
        FourAppLiveCandidate {
            place: mi_model::navigation_history::NavigationPlace::antigravity(
                "conv-blue",
                "/ws/blue",
            ),
            title: "Completed Blue".into(),
            phase: FourAppSessionKind::BlueDotCompleted,
            watermark: "wm-blue".into(),
            last_modified_ms: 8_000,
            last_user_view_ms: 1_000,
            updated_at_ms: 8_000,
            status_detail: None,
        },
    ]);
    let synced_rpc = rpc_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(synced_rpc["method"], "v.oai.thstatus");
    wait_lighting_synced(&mut store, true);

    let codex_pid = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();
    store
        .dispatch_sidebar_action(SidebarAction::BrowseProfile(codex_pid))
        .unwrap();

    assert!(store.is_selected_layer_protected());
    assert!(!store.is_active_lighting_protected());
    assert!(store.projection().canvas.protected_lock.is_some());
    assert!(!store.projection().session_strip.can_mutate_layout);
    assert!(
        !store
            .projection()
            .session_strip
            .lighting_popover
            .suspended_by_protected_layer
    );
    assert!(store.lighting_arbiter.hardware_synced);
    assert_eq!(
        store.projection().session_strip.slots[0].led_color_hex,
        "#0088FF"
    );
    assert_eq!(
        store.projection().session_strip.slots[1].led_color_hex,
        "#00FF66"
    );
    assert_eq!(
        store.projection().session_strip.working_pills[0].color_hex,
        "#00FF66"
    );
    assert_eq!(
        store.projection().session_strip.completed_blue_dot_pills[0].color_hex,
        "#0088FF"
    );

    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
}
