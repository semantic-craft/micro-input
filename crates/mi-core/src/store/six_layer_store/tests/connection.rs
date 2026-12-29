use super::*;

#[test]
fn six_layer_connection_outlives_the_verification_rpc_session() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let session = mock_session(&store.tokio_runtime);
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    store.tokio_runtime.block_on(session.shutdown());
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_running = Some(running);
    store.commit_runtime_update();
    assert!(store.projection.device_connected);
    assert!(store.device_session.is_none());
    store.handle_hardware_loop_event(
        HardwareLoopEvent::Disconnected {
            session_id: session.id,
        },
        mi_test_support::epoch(),
    );
    assert!(store
        .six_layer_running
        .as_ref()
        .unwrap()
        .receiver
        .failure()
        .is_none());
    store
        .six_layer_running
        .as_ref()
        .unwrap()
        .receiver
        .invalidate("USB removed");
    store.commit_runtime_update();
    assert!(!store.projection.device_connected);
    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
}

#[test]
fn custom_codex_is_available_to_six_layer_board_layers() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    store
        .document_store
        .set_unified_profile_mode(false)
        .unwrap();
    let selected_id = store
        .document_store
        .host_active_profile_id()
        .expect("default active profile");
    let six_layer_runtime::SixLayerRoutingMode::BoardLayers {
        layer_one,
        layer_two,
        layer_three,
        ..
    } = store.build_six_layer_routing_mode()
    else {
        panic!("expected fresh store to start in board-layers mode");
    };
    let custom = layer_one.expect("local Codex populates layer_one");
    assert_eq!(custom.bundle_id.as_deref(), Some("com.openai.codex"));
    assert!(custom.actions.iter().any(Option::is_some));
    assert_eq!(
        custom.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "search".into(),
        })
    );
    let live_l2 = layer_two.expect("Antigravity populates live layer_two");
    assert_eq!(
        live_l2.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    let live_l3 = layer_three.expect("DSH populates live layer_three");
    assert_eq!(
        live_l3.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "search".into(),
        })
    );

    store.select_and_activate_profile(&selected_id).unwrap();
    let six_layer_runtime::SixLayerRoutingMode::ManualPinned(manual) =
        store.build_six_layer_routing_mode()
    else {
        panic!("expected manual pinned after explicit profile selection");
    };
    assert_eq!(manual.profile_id, selected_id);
    assert_eq!(
        manual.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );

    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(true))
        .unwrap();
    let six_layer_runtime::SixLayerRoutingMode::Locked(locked) =
        store.build_six_layer_routing_mode()
    else {
        panic!("expected locked mode");
    };
    assert_eq!(locked.profile_id, selected_id);

    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(false))
        .unwrap();
    assert!(matches!(
        store.build_six_layer_routing_mode(),
        six_layer_runtime::SixLayerRoutingMode::BoardLayers {
            layer_one: Some(_),
            layer_two: Some(_),
            layer_three: Some(_),
            ..
        }
    ));

    store
        .dispatch_canvas_action(crate::canvas::CanvasAction::SelectSurface(
            crate::canvas::ControlSurfaceId::EncoderHold,
        ))
        .unwrap();
    store
        .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
        .unwrap();
    if let six_layer_runtime::SixLayerRoutingMode::BoardLayers {
        layer_two: Some(updated_l2),
        ..
    } = store.build_six_layer_routing_mode()
    {
        assert_eq!(updated_l2.encoder_hold_action, None);
    } else {
        panic!("expected live layer_two after unassigning EncoderHold");
    }
}

#[test]
fn resuming_promotes_descriptor_discovery_and_reuses_the_exclusive_owner() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let descriptor = Arc::new(mi_transport::MacTransport::new());
    store.mac_watcher_transport = Some(descriptor.clone());
    store.resume_requires_explicit_connect = true;
    let exclusive = store.exclusive_usb_transport();
    assert!(exclusive.is_exclusive_vendor());
    assert!(!Arc::ptr_eq(&descriptor, &exclusive));
    assert!(!store.resume_requires_explicit_connect);
    let repeated = store.exclusive_usb_transport();
    assert!(Arc::ptr_eq(&exclusive, &repeated));
}

#[test]
fn installed_six_layer_keeps_exclusive_discovery_until_sleep() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let session = mock_session(&store.tokio_runtime);
    let running = six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    store.six_layer_state.installation = Some(running.installation.clone());
    let (link, _writes) = mi_transport::MockLink::new();
    let transport = mi_transport::MockTransport::new(link.clone());
    assert!(store.connect_with_transport(&transport, true).is_err());
    assert!(link.writes.lock().unwrap().is_empty());
    assert!(!store.discovery_is_descriptor_only());
    store.resume_requires_explicit_connect = true;
    assert!(store.discovery_is_descriptor_only());
    drop(running);
    store.tokio_runtime.block_on(session.shutdown());
}

#[test]
fn six_layer_banner_tracks_input_connection_and_user_pause_preserves_receiver() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let session = mock_session(&store.tokio_runtime);
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.receiver.arm().unwrap();
    running.armed = true;
    store.tokio_runtime.block_on(session.shutdown());
    assert!(session.is_disconnected());
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);
    store.set_host_execution_enabled(true).unwrap();
    store.poll_six_layer_runtime();
    assert!(store.projection.sidebar.board_layers.runtime_ready);
    assert_eq!(
        store.projection.header.banner,
        OwnershipBannerState::Ready {
            summary: "小键盘档位输入已连接".into(),
        }
    );
    store.set_host_execution_enabled(false).unwrap();
    store.poll_six_layer_runtime();
    assert!(!store.projection.sidebar.board_layers.runtime_ready);
    assert!(!store
        .six_layer_running
        .as_ref()
        .unwrap()
        .is_execution_enabled());
    assert!(store
        .six_layer_running
        .as_ref()
        .unwrap()
        .receiver
        .failure()
        .is_none());
    assert!(matches!(
        store.projection.header.banner,
        OwnershipBannerState::Ready { .. }
    ));
    store
        .six_layer_running
        .as_ref()
        .unwrap()
        .receiver
        .invalidate("USB removed");
    store.commit_runtime_update();
    assert_eq!(
        store.projection.header.banner,
        OwnershipBannerState::Caution {
            reason: "USB removed".into(),
        }
    );
    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
}
