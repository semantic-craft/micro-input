use super::*;

#[test]
fn observed_firmware_version_survives_vendor_bridge_clear_and_rotation() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();

    let session1 = make_firmware_rpc_session(&runtime, "0.7.0-rc.16");
    runtime.block_on(async {
        let info = session1.read_identity_info().await.unwrap();
        assert_eq!(info.version.as_deref(), Some("0.7.0-rc.16"));
        for _ in 0..899 {
            session1
                .request(mi_proto::Method::DeviceStatus, serde_json::Value::Null)
                .await
                .unwrap();
        }
    });
    assert_eq!(session1.request_count(), 900);
    assert_eq!(
        session1.observed_firmware_version().as_deref(),
        Some("0.7.0-rc.16")
    );

    let mut running = RunningSixLayer::isolated(session1.clone(), dir.path());
    assert_eq!(
        running.observed_firmware_version().as_deref(),
        Some("0.7.0-rc.16")
    );

    let _cleared = running.vendor_bridge.take_initial_session();
    assert_eq!(
        running.observed_firmware_version().as_deref(),
        Some("0.7.0-rc.16")
    );

    let session2 = make_firmware_rpc_session(&runtime, "0.7.0-rc.16");
    assert_eq!(session2.observed_firmware_version(), None);
    let reopened = Arc::new(AtomicBool::new(false));
    let reopened_flag = Arc::clone(&reopened);
    let next_session = session2.clone();
    running.vendor_bridge.spawn_with_reopen(
        &runtime,
        Some(session1.clone()),
        Arc::clone(&running.receiver),
        Arc::clone(&running.routing),
        true,
        move || {
            reopened_flag.store(true, Ordering::Release);
            let rotated = next_session.clone();
            async move { Some(rotated) }
        },
    );

    let deadline = Instant::now() + Duration::from_secs(2);
    while (!reopened.load(Ordering::Acquire)
        || !running
            .vendor_bridge
            .session_snapshot()
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(s, &session2)))
        && Instant::now() < deadline
    {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(reopened.load(Ordering::Acquire));
    assert!(session1.is_disconnected());
    assert_eq!(session2.observed_firmware_version(), None);
    assert_eq!(
        running.observed_firmware_version().as_deref(),
        Some("0.7.0-rc.16")
    );
    running.shutdown(&runtime).unwrap();

    let blank_session = make_firmware_rpc_session(&runtime, "0.6.3");
    let observed_session = make_firmware_rpc_session(&runtime, "0.6.3");
    runtime.block_on(async {
        observed_session.read_identity_info().await.unwrap();
    });
    let mut attached = RunningSixLayer::isolated(blank_session, dir.path());
    assert_eq!(attached.observed_firmware_version(), None);
    attached.attach_test_vendor_session(&runtime, observed_session);
    assert_eq!(
        attached.observed_firmware_version().as_deref(),
        Some("0.6.3")
    );
    let _ = attached.vendor_bridge.take_initial_session();
    assert_eq!(
        attached.observed_firmware_version().as_deref(),
        Some("0.6.3")
    );
    attached.shutdown(&runtime).unwrap();
}

#[test]
fn observed_firmware_version_clears_immediately_on_retire_or_invalidation() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();

    let session_retire = make_firmware_rpc_session(&runtime, "0.7.0-rc.16");
    runtime.block_on(async {
        session_retire.read_identity_info().await.unwrap();
    });
    let running_retire = RunningSixLayer::isolated(session_retire, dir.path());
    assert_eq!(
        running_retire.observed_firmware_version().as_deref(),
        Some("0.7.0-rc.16")
    );
    running_retire.retire();
    assert!(running_retire.is_retired());
    assert_eq!(running_retire.observed_firmware_version(), None);
    running_retire.shutdown(&runtime).unwrap();

    let session_invalidate = make_firmware_rpc_session(&runtime, "0.6.3");
    runtime.block_on(async {
        session_invalidate.read_identity_info().await.unwrap();
    });
    let running_invalidate = RunningSixLayer::isolated(session_invalidate, dir.path());
    assert_eq!(
        running_invalidate.observed_firmware_version().as_deref(),
        Some("0.6.3")
    );
    running_invalidate.receiver.invalidate("USB removed");
    assert!(!running_invalidate.is_retired());
    assert_eq!(running_invalidate.observed_firmware_version(), None);
    running_invalidate.shutdown(&runtime).unwrap();
}

#[test]
fn v070_profile_layer_outcome_retains_existing_profile_when_omitted() {
    let observed_layer = AtomicU8::new(1);
    let observed_pl = Mutex::new(Some((3_u8, 1_u8)));

    record_v070_bridge_observation(
        &crate::v070_hardware::V070BridgeOutcome::ProfileLayer {
            profile_index: None,
            layer_index: 4,
        },
        &observed_layer,
        &observed_pl,
    );
    assert_eq!(observed_layer.load(Ordering::Acquire), 4);
    assert_eq!(*observed_pl.lock().unwrap(), Some((3, 4)));

    record_v070_bridge_observation(
        &crate::v070_hardware::V070BridgeOutcome::ProfileLayer {
            profile_index: Some(2),
            layer_index: 5,
        },
        &observed_layer,
        &observed_pl,
    );
    assert_eq!(observed_layer.load(Ordering::Acquire), 5);
    assert_eq!(*observed_pl.lock().unwrap(), Some((2, 5)));
}
