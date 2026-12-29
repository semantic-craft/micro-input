use super::*;

#[test]
fn unified_mode_auto_sync_side_button_cycling_skip_if_equal_fifo_echo_busy_coalescing_and_ignore_restore(
) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    store.set_host_execution_enabled(true).unwrap();

    let ag_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Antigravity)
        .unwrap();
    let local_codex_id = store.local_codex_profile_id().unwrap();
    let native_codex_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Codex)
        .unwrap();
    let dsh_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::DeepseekHarness)
        .unwrap();

    assert!(store.projection().sidebar.unified_profile_mode);
    assert!(store.projection().status_menu.unified_profile_mode);
    assert_eq!(
        store.projection().sidebar.side_button_behavior,
        "cycle_quick_profiles"
    );
    assert_eq!(
        store.projection().sidebar.quick_switch_profile_ids,
        vec![ag_id.clone(), local_codex_id.clone()]
    );

    let desired = mi_model::board_layers::BoardLayerPlan::recommended(
        native_codex_id,
        ag_id.clone(),
        dsh_id.clone(),
    );
    let compiled = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &store.document_store.draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();

    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.7.0-rc.16", sent_methods.clone());

    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.installation.plan = compiled;
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.set_v070_inbox(store.hardware_event_tx.clone());
    running.attach_test_vendor_session(&store.tokio_runtime, session.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);

    poll_until(&mut store, |s| {
        s.projection().v070_hardware.synced
            && !s.projection().v070_hardware.busy
            && s.projection().v070_hardware.active_layer == Some(2)
    });
    assert!(
        !sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "fs.writebin"),
        "unified auto sync must be RAM-only with zero Flash writes"
    );
    assert!(
        !store.projection().sidebar.scroll_channel_available,
        "standard board without SCROLL layer must report scroll_channel_available=false"
    );

    let pl_set_count = || {
        sent_methods
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.as_str() == "kb.pl.set")
            .count()
    };

    // Codex · Micro Input also uses 4-way logical_sectors (transport layer L2), so selecting it
    // from Antigravity keeps active_layer=2 with zero extra kb.pl.set; side-button stepping
    // L2->L3 pulls the board back to L2 so Codex's 4-way joystick tokens remain active.
    let before_codex_select = pl_set_count();
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SelectProfile(local_codex_id.clone()),
        ))
        .unwrap();
    assert_eq!(store.projection().v070_hardware.active_layer, Some(2));
    assert_eq!(pl_set_count(), before_codex_select);
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SelectProfile(ag_id.clone()),
        ))
        .unwrap();

    // Exercise L2 (logical_sectors) <-> L3 (MOUSE) skip-if-equal, FIFO echo, and coalescing
    // across Antigravity and DeepSeek Coder (DSH).
    store
        .document_store
        .set_quick_switch_profile_ids(vec![ag_id.clone(), dsh_id.clone()])
        .unwrap();
    store.commit_runtime_update();

    let before_step = pl_set_count();
    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 3}}));
    poll_until(&mut store, |s| {
        s.projection().sidebar.active_host_profile_id.as_deref() == Some(dsh_id.as_str())
    });
    assert_eq!(store.projection().v070_hardware.active_layer, Some(3));
    assert_eq!(
        pl_set_count(),
        before_step,
        "stepping L2->L3 when switching Antigravity->DSH must emit zero extra kb.pl.set"
    );
    assert_eq!(
        store.projection().sidebar.active_profile_display_name,
        "Deepseek Harness"
    );
    assert_eq!(store.status_message, "已切换方案 · Deepseek Harness");

    let before_back = pl_set_count();
    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 4}}));
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && s.projection().sidebar.active_host_profile_id.as_deref() == Some(ag_id.as_str())
            && s.projection().v070_hardware.active_layer == Some(2)
    });
    assert_eq!(pl_set_count(), before_back + 1);

    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 2}}));
    store
        .six_layer_running
        .as_ref()
        .unwrap()
        .bridge_observer()
        .received(3);
    store.poll_hardware_events();
    assert_eq!(
        store.projection().sidebar.active_host_profile_id.as_deref(),
        Some(ag_id.as_str()),
        "matching kb.pl echo must not double-cycle profile"
    );

    let before_select = pl_set_count();
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SelectProfile(dsh_id.clone()),
        ))
        .unwrap();
    assert!(store.v070_hardware.expected_layer_echo.is_some());
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(3)
    });
    assert_eq!(pl_set_count(), before_select + 1);

    let tx = store.hardware_event_tx.clone();
    tx.send(crate::store::HardwareLoopEvent::V070ProfileLayerChanged {
        session_id: session.id,
        profile_index: 3,
        layer_index: 3,
    })
    .unwrap();
    tx.send(crate::store::HardwareLoopEvent::V070ProfileLayerChanged {
        session_id: session.id,
        profile_index: 3,
        layer_index: 4,
    })
    .unwrap();
    store.poll_hardware_events();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy
            && s.projection().sidebar.active_host_profile_id.as_deref() == Some(ag_id.as_str())
            && s.projection().v070_hardware.active_layer == Some(2)
    });

    store
        .apply_profile_command(crate::ProfileCommand::Create {
            name: "Custom 7th Mouse".into(),
        })
        .unwrap();
    let custom_id = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Custom 7th Mouse")
        .unwrap()
        .0
        .clone();
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SelectProfile(custom_id.clone()),
        ))
        .unwrap();
    store
        .dispatch_command(WorkbenchCommand::Inspector(
            crate::inspector::InspectorAction::SetJoystickMode(
                crate::inspector::JoystickControlMode::Mouse,
            ),
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(3)
    });
    assert!(matches!(
        store.build_six_layer_routing_mode(),
        crate::six_layer_runtime::SixLayerRoutingMode::Locked(plan) if plan.profile_id == custom_id
    ));

    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SelectProfile(ag_id.clone()),
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(2)
    });

    store.v070_hardware.projection.busy = true;
    store.v070_hardware.in_flight_seq = Some(999);
    tx.send(crate::store::HardwareLoopEvent::V070ProfileLayerChanged {
        session_id: session.id,
        profile_index: 3,
        layer_index: 5,
    })
    .unwrap();
    store.poll_hardware_events();
    assert_eq!(store.v070_hardware.pending_auto_layer_sync, Some(3));
    assert!(
        store.projection().status_menu.host_caution_notice.is_none(),
        "transient L5 caution HUD must be suppressed while pending auto layer sync is active"
    );
    store.handle_v070_capability_outcome(
        session.id,
        999,
        Ok(V070BridgeOutcome::ProfileLayer {
            profile_index: Some(3),
            layer_index: 5,
        }),
    );
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(3)
    });

    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SetSideButtonBehavior("ignore".into()),
        ))
        .unwrap();
    assert_eq!(store.projection().sidebar.side_button_behavior, "ignore");
    let active_before_ignore = store.projection().sidebar.active_host_profile_id.clone();
    link.push_wire(json!({"m": "kb.pl", "p": {"p": 3, "l": 5}}));
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(3)
    });
    assert_eq!(
        store.projection().sidebar.active_host_profile_id,
        active_before_ignore,
        "ignore mode must keep active software profile unchanged and restore RAM layer"
    );
    assert!(store.projection().status_menu.host_caution_notice.is_none());

    store.v070_hardware.expected_layer_echo = None;
    store.v070_hardware.pending_auto_layer_sync = None;
    store.v070_hardware.projection.active_layer = Some(5);
    store.commit_runtime_update();
    assert!(
        store.projection().status_menu.host_caution_notice.is_some(),
        "caution HUD must surface if board stays stuck on L5 with no sync in flight"
    );

    assert!(
        !sent_methods
            .lock()
            .unwrap()
            .iter()
            .any(|m| m == "fs.writebin"),
        "no Flash writes may occur during unified profile or side-button switching"
    );

    drop(link);
    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
    responder.abort();
}

#[test]
fn unified_mode_set_joystick_mode_syncs_routing_ram_layer_and_scroll_availability() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    store.set_host_execution_enabled(true).unwrap();

    let ag_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Antigravity)
        .unwrap();
    let native_codex_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Codex)
        .unwrap();
    let dsh_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::DeepseekHarness)
        .unwrap();

    let desired =
        mi_model::board_layers::BoardLayerPlan::recommended(native_codex_id, ag_id.clone(), dsh_id);
    let compiled = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &store.document_store.draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();

    let sent_methods = Arc::new(Mutex::new(Vec::new()));
    let (session, link, responder) =
        spawn_mock_v070_session(&store.tokio_runtime, "0.7.0-rc.16", sent_methods.clone());

    const SIX_SOURCE: &[u8] =
        include_bytes!("../../../../../mi-model/fixtures/device/synthetic-six-layer-source.json");
    const SMART: &[u8] = include_bytes!(
        "../../../../../mi-model/fixtures/device/synthetic-smart-actions-object.json"
    );
    let compiled_scroll = mi_model::apply::compile_six_layer_profile_for_firmware_layers(
        SIX_SOURCE,
        Some(SMART),
        Some("0.7.0-rc.16"),
        [
            Some("MOUSE"),
            None,
            Some("MOUSE"),
            Some("SCROLL"),
            Some("MOUSE"),
            Some("MOUSE"),
        ],
    )
    .unwrap();

    let backup_dir = dir.path().join("scroll-backup");
    std::fs::create_dir_all(&backup_dir).unwrap();
    std::fs::write(
        backup_dir.join("planned-keymap.json"),
        &compiled_scroll.keymap,
    )
    .unwrap();
    std::fs::write(backup_dir.join("smart_actions.json"), SMART).unwrap();

    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.installation.plan = compiled;
    running.installation.backup = backup_dir;
    running.installation.profile_index = compiled_scroll.profile_index;
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    running.set_v070_inbox(store.hardware_event_tx.clone());
    running.attach_test_vendor_session(&store.tokio_runtime, session.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);

    poll_until(&mut store, |s| {
        s.projection().v070_hardware.synced
            && !s.projection().v070_hardware.busy
            && s.projection().v070_hardware.active_layer == Some(2)
    });
    assert!(store.projection().sidebar.scroll_channel_available);

    store
        .dispatch_command(WorkbenchCommand::Inspector(
            crate::inspector::InspectorAction::SetJoystickMode(
                crate::inspector::JoystickControlMode::Mouse,
            ),
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(3)
    });

    store
        .dispatch_command(WorkbenchCommand::Inspector(
            crate::inspector::InspectorAction::SetJoystickMode(
                crate::inspector::JoystickControlMode::Scroll,
            ),
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(4)
    });

    store
        .dispatch_command(WorkbenchCommand::Inspector(
            crate::inspector::InspectorAction::SetJoystickMode(
                crate::inspector::JoystickControlMode::LogicalSectors,
            ),
        ))
        .unwrap();
    poll_until(&mut store, |s| {
        !s.projection().v070_hardware.busy && s.projection().v070_hardware.active_layer == Some(2)
    });

    assert!(!sent_methods
        .lock()
        .unwrap()
        .iter()
        .any(|m| m == "fs.writebin"));

    drop(link);
    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
    responder.abort();
}

#[test]
fn unified_mode_l3_top_row_session_leds_and_quick_switch_actions_and_bilingual_copy() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    store.set_host_execution_enabled(true).unwrap();

    let ag_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Antigravity)
        .unwrap();
    let local_codex_id = store.local_codex_profile_id().unwrap();
    let native_codex_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Codex)
        .unwrap();
    let rex_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::Rex)
        .unwrap();
    let dsh_id = store
        .find_canonical_profile_id(crate::CanonicalAgent::DeepseekHarness)
        .unwrap();

    let desired = mi_model::board_layers::BoardLayerPlan::recommended(
        native_codex_id.clone(),
        ag_id.clone(),
        dsh_id,
    );
    let compiled = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &store.document_store.draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();

    let session = {
        let _entered = store.tokio_runtime.enter();
        let (link, _) = mi_transport::MockLink::new();
        DeviceSession::new(
            link,
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig::default(),
        )
    };
    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.installation.plan = compiled;
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);

    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SelectProfile(local_codex_id.clone()),
        ))
        .unwrap();
    store.ingest_four_app_candidates(vec![crate::FourAppLiveCandidate {
        place: mi_model::navigation_history::NavigationPlace::codex(
            "thread-1",
            "local",
            "/ws/codex",
        ),
        title: "Codex Session".into(),
        phase: crate::FourAppSessionKind::NeedsAttention,
        watermark: "wm-1".into(),
        last_modified_ms: 5_000,
        last_user_view_ms: 1_000,
        updated_at_ms: 5_000,
        status_detail: None,
    }]);
    let acks = store.lighting_arbiter.acknowledged_watermarks.clone();
    let (l1, l2, l3, preferred) = store.six_layer_slot_snapshots(&acks);
    let entries = store
        .lighting_arbiter
        .six_layer_thstatus_entries_for_layers(&l1, &l2, &l3, preferred);
    assert_eq!(entries[0].k, "AG00");
    assert_eq!(entries[0].c, 0xFFAA00);
    assert_eq!(entries[6].k, "AG06");
    assert_eq!(entries[6].c, 0xFFAA00);
    assert_eq!(entries[12].k, "AG12");
    assert_eq!(
        entries[12].c, 0xFFAA00,
        "Layer 3 top-row LEDs (AG12..17) must light up for Codex in unified mode"
    );

    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::ToggleQuickSwitchProfile(rex_id.clone()),
        ))
        .unwrap();
    assert_eq!(
        store.projection().sidebar.quick_switch_profile_ids,
        vec![ag_id.clone(), local_codex_id.clone(), rex_id.clone()]
    );
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::ToggleQuickSwitchProfile(local_codex_id.clone()),
        ))
        .unwrap();
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::ToggleQuickSwitchProfile(rex_id.clone()),
        ))
        .unwrap();
    assert_eq!(
        store.projection().sidebar.quick_switch_profile_ids,
        vec![ag_id.clone()]
    );
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::ToggleQuickSwitchProfile(ag_id.clone()),
        ))
        .unwrap();
    assert_eq!(
        store.projection().sidebar.quick_switch_profile_ids,
        vec![ag_id.clone()],
        "toggling off the last quick-switch profile must keep at least 1 entry"
    );

    assert!(store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::ToggleQuickSwitchProfile(native_codex_id),
        ))
        .is_err());
    assert!(store
        .dispatch_command(WorkbenchCommand::Sidebar(
            crate::sidebar::SidebarAction::SetSideButtonBehavior("invalid_mode".into()),
        ))
        .is_err());

    store.set_competing_input_app_running_for_test(true);
    assert_eq!(
        store.projection().status_menu.routing_mode_summary,
        "按键映射已启用"
    );
    assert_eq!(
        store
            .projection()
            .status_menu
            .competing_host_notice
            .as_deref(),
        Some("检测到原版 Input 正在后台运行，已由单方案模式隔离干扰")
    );

    store
        .dispatch_command(WorkbenchCommand::Header(
            crate::HeaderAction::SetUiLanguage {
                language: mi_model::UiLanguagePreference::En,
            },
        ))
        .unwrap();
    assert_eq!(
        store.projection().status_menu.routing_mode_summary,
        "Key Mapping Active"
    );
    assert_eq!(
        store
            .projection()
            .status_menu
            .competing_host_notice
            .as_deref(),
        Some("Work Louder Input detected in background; interference isolated by unified profile mode")
    );

    if let Some(running) = store.six_layer_running.take() {
        running.shutdown(&store.tokio_runtime).unwrap();
    }
    store.tokio_runtime.block_on(session.shutdown());
}
