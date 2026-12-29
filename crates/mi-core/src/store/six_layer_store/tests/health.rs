use super::*;

#[test]
fn six_layer_steady_state_and_invalidation() {
    // Isolate process-wide perf counters from parallel libtest workers.
    if std::env::var_os("MI_SIX_LAYER_COUNTER_CHILD").is_none() {
        assert!(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env("MI_SIX_LAYER_COUNTER_CHILD", "1")
            .status()
            .unwrap()
            .success());
        return;
    }
    use mi_macos::perf::snapshot_counters;
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    store
        .document_store
        .set_unified_profile_mode(false)
        .unwrap();
    let session = mock_session(&store.tokio_runtime);
    let mut running = six_layer_runtime::RunningSixLayer::isolated(session.clone(), dir.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_running = Some(running);
    let tick = |store: &mut WorkbenchStore, time| {
        store.ingest_four_app_candidates(vec![FourAppLiveCandidate {
            place: NavigationPlace::antigravity("test", "/workspace"),
            title: format!("session {time}"),
            phase: FourAppSessionKind::BlueDotCompleted,
            watermark: "done".into(),
            last_modified_ms: 5000,
            last_user_view_ms: 0,
            updated_at_ms: 5000,
            status_detail: None,
        }]);
        store.poll_at(store.update_now + Duration::from_millis(10));
        store.compiled_six_layer_plan().unwrap();
    };
    tick(&mut store, 0);
    assert!(store.device_session_connected());
    let before = snapshot_counters();
    for i in 1..5 {
        tick(&mut store, i);
    }
    let delta = snapshot_counters().saturating_delta_since(&before);
    assert_eq!(
        (
            delta.six_layer_plan_compiles,
            delta.lighting_reconcile_hashes
        ),
        (0, 0)
    );

    let mut previous = snapshot_counters();
    let mut check = |store: &WorkbenchStore| {
        store.projection_inputs().compiled_six_layer_plan().unwrap();
        store.build_six_layer_routing_mode();
        let current = snapshot_counters();
        assert!(current.six_layer_plan_compiles >= previous.six_layer_plan_compiles + 2);
        previous = current;
    };
    store.six_layer_user_pinned = true;
    check(&store);
    let dsh = store
        .find_canonical_profile_id(CanonicalAgent::DeepseekHarness)
        .unwrap();
    store
        .document_store
        .set_host_active_profile(Some(dsh))
        .unwrap();
    check(&store);
    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(true))
        .unwrap();
    check(&store);
    store.document_store.draft.revision += 1;
    check(&store);
    store.device_session = Some(make_mock_firmware_session(&store.tokio_runtime, "0.6.3"));
    check(&store);
    assert!(store.compiled_six_layer_plan().is_err());

    let arbiter = &mut store.lighting_arbiter;
    arbiter.manual_preview_phase = Some(FourAppAgentPhase::Error);
    let mut lit = String::new();
    arbiter.sync_six_layer_hardware(|digest, _| {
        lit = digest.to_owned();
        Ok(None)
    });
    let mut hashes = snapshot_counters().lighting_reconcile_hashes;
    for (enabled, brightness, result) in [
        (false, 1., LightingUpdateResult::Applied),
        (true, 1., LightingUpdateResult::SuspendedByProtectedLayer),
        (true, 0., LightingUpdateResult::Applied),
        (true, 1., LightingUpdateResult::Applied),
        (true, 1., LightingUpdateResult::Released),
    ] {
        arbiter.lighting_enabled = enabled;
        arbiter.brightness_scale = brightness;
        arbiter.last_update_result = result;
        if result == LightingUpdateResult::Released {
            arbiter.release();
        }
        arbiter.reconcile_six_layer_confirmed(Some(&lit));
        assert_eq!(
            arbiter.hardware_synced,
            enabled && brightness > 0. && result == LightingUpdateResult::Applied
        );
        arbiter.reconcile_six_layer_confirmed(None);
        hashes += 1;
        assert_eq!(snapshot_counters().lighting_reconcile_hashes, hashes);
    }
}

#[test]
fn six_layer_health_probe_waits_thirty_seconds_and_resets_on_reconnect_and_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let runtime = store.tokio_runtime.clone();
    let connect = || {
        six_layer_runtime::RunningSixLayer::isolated(
            make_mock_firmware_session(&runtime, "0.7.0"),
            dir.path(),
        )
    };
    store.six_layer_running = Some(connect());
    store.poll_six_layer_runtime();
    assert!(store.last_validated_six_layer_health.is_some());
    let backup = dir.path().join("backup");
    std::fs::create_dir_all(&backup).unwrap();
    std::fs::write(backup.join("planned-keymap.json"), b"invalid").unwrap();
    store.update_now += Duration::from_secs(29);
    store.poll_six_layer_runtime();
    assert!(store.last_validated_six_layer_health.is_some());
    store.update_now += Duration::from_secs(1);
    store.poll_six_layer_runtime();
    assert!(store.last_validated_six_layer_health.is_none());
    assert!(store
        .six_layer_running
        .as_ref()
        .unwrap()
        .receiver
        .failure()
        .is_some());
    std::fs::remove_file(backup.join("planned-keymap.json")).unwrap();
    store.six_layer_running = Some(connect());
    store.poll_six_layer_runtime();
    assert!(store.last_validated_six_layer_health.is_some());
    std::fs::write(backup.join("planned-keymap.json"), b"invalid").unwrap();
    store.six_layer_running = Some(connect());
    store.poll_six_layer_runtime();
    assert!(store.last_validated_six_layer_health.is_none());
}
