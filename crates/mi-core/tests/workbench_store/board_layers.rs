use super::*;

#[test]
fn six_layer_defaults_and_edits_preserve_running_target_and_empty_slots() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    let legacy = store.document_store.legacy_three_bindings().cloned();
    let usb = store
        .document_store
        .usb_startup_profile_id()
        .map(str::to_owned);
    let active = store.active_host_profile_id();
    let host_revision = store.document_store.host_revision();
    store.reset_board_layer_plan().unwrap();
    let board = &store.projection().sidebar.board_layers;
    assert_eq!(
        board
            .layers
            .iter()
            .map(|r| r.display_name.as_str())
            .collect::<Vec<_>>(),
        [
            "Codex",
            "Antigravity",
            "DeepSeek Coder (DSH)",
            "Cursor",
            "未分配",
            "未分配"
        ]
    );
    assert_eq!(board.layers[0].owner, "Codex");
    for layer in BoardLayer::ALL {
        store.preview_board_layer(layer).unwrap();
        assert_eq!(store.projection().canvas.touch_led_states, layer.leds());
        assert_eq!(store.active_host_profile_id(), active);
        assert_eq!(store.document_store.host_revision(), host_revision);
        assert_eq!(
            store.document_store.legacy_three_bindings(),
            legacy.as_ref()
        );
        assert_eq!(
            store.document_store.usb_startup_profile_id(),
            usb.as_deref()
        );
        assert_eq!(store.projection().sidebar.board_layers.observed_layer, None);
    }
    let native = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();
    store
        .assign_board_layer(BoardLayer::ALL[4], Some(native))
        .unwrap();
    assert_eq!(
        store.projection().sidebar.board_layers.layers[4].owner,
        "Codex"
    );
    store.assign_board_layer(BoardLayer::ALL[4], None).unwrap();
    let before = std::fs::read(temp.path().join("workbench.preferences.json")).unwrap();
    drop(store);
    let store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert_eq!(
        std::fs::read(temp.path().join("workbench.preferences.json")).unwrap(),
        before
    );
    assert_eq!(
        store.document_store.board_preview_selection(),
        BoardPreviewSelection::Layer(BoardLayer::ALL[5])
    );
    assert_eq!(
        store
            .document_store
            .board_layer_plan()
            .unwrap()
            .route(BoardLayer::ALL[4]),
        &BoardLayerRoute::Unassigned
    );
    assert_eq!(
        store.document_store.legacy_three_bindings(),
        legacy.as_ref()
    );
}

#[test]
fn failed_board_edits_leave_projection_preferences_and_host_state_unchanged() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    let before = store.projection().clone();
    let plan = store.document_store.board_layer_plan().cloned();
    let path = temp.path().join("workbench.preferences.json");
    std::fs::write(path.with_extension("pending"), b"occupied").unwrap();
    assert!(store.preview_board_layer(BoardLayer::ALL[5]).is_err());
    assert!(store.reset_board_layer_plan().is_err());
    assert_eq!(store.projection(), &before);
    assert_eq!(store.document_store.board_layer_plan(), plan.as_ref());
}

#[test]
fn six_layer_preview_cannot_activate_an_unassigned_or_missing_host() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    store.document_store.set_host_active_profile(None).unwrap();
    store.config.isolated = false;
    store.radial_state.set_enabled(true);
    for layer in [BoardLayer::ALL[0], BoardLayer::ALL[3], BoardLayer::ALL[5]] {
        store.preview_board_layer(layer).unwrap();
        let event = mi_session::InputEvent {
            session_id: 1,
            board_layer: None,
            sequence: 1,
            ingress_sequence: 1,
            radial_center: None,
            radial_position: None,
            timestamp_ms: 0,
            kind: mi_session::InputEventKind::Pressed,
            logical_switch: None,
            binding_id: Some("AG00".into()),
            physical_control: None,
            keycap_group: None,
            action_role: None,
            lost_count: 0,
            action_eligible: true,
        };
        assert!(store
            .consume_physical_input_event(event, Instant::now())
            .is_none());
        let mut radial = board_test_event("AG00", mi_session::InputEventKind::UnknownNotification);
        radial.binding_id = None;
        radial.radial_position = Some(mi_session::RadialPosition {
            angle_turns: 0.2,
            distance: 0.8,
        });
        assert!(store
            .consume_physical_input_event(radial, Instant::now())
            .is_none());
        assert!(!store.live_executor.dictation_active());
        assert!(store.dispatched_receipts().is_empty());
    }
    let profile_id = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    store
        .document_store
        .set_host_active_profile(Some(profile_id))
        .unwrap();
    assert_eq!(store.selected_profile_id(), None);
    store.set_status_message("normal reconciliation positive control with an empty editor");
}

#[test]
fn desired_board_edits_leave_held_ptt_for_the_original_release() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    let active = store.active_host_profile_id();
    store.consume_physical_input_event(
        board_test_event("AG11", mi_session::InputEventKind::Pressed),
        Instant::now(),
    );
    assert!(store.live_executor.dictation_active());
    let receipts = store.dispatched_receipts().len();
    store.reset_board_layer_plan().unwrap();
    let native = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();
    store
        .assign_board_layer(BoardLayer::ALL[0], Some(native))
        .unwrap();
    store.preview_board_layer(BoardLayer::ALL[0]).unwrap();
    assert!(store.live_executor.dictation_active());
    assert_eq!(store.active_host_profile_id(), active);
    assert_eq!(store.dispatched_receipts().len(), receipts);
    store.consume_physical_input_event(
        board_test_event("AG11", mi_session::InputEventKind::Released),
        Instant::now(),
    );
    assert!(!store.live_executor.dictation_active());
}

#[test]
fn a_forged_host_route_does_not_grant_execution_to_unknown_protected_owners() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    let id = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();
    store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .get_mut(&id)
        .unwrap()
        .name = "Unknown protected owner".into();
    let mut plan = store.document_store.board_layer_plan().unwrap().clone();
    plan.replace(
        BoardLayer::ALL[0],
        BoardLayerRoute::HostProfile {
            profile_id: id.clone(),
        },
    );
    store
        .document_store
        .save_board_configuration(plan, BoardPreviewSelection::Layer(BoardLayer::ALL[0]), None)
        .unwrap();
    store
        .document_store
        .set_host_active_profile(Some(id))
        .unwrap();
    store.preview_board_layer(BoardLayer::ALL[0]).unwrap();
    assert!(store.projection().sidebar.board_layers.layers[0]
        .assignment_issue
        .is_some());
    assert!(store
        .consume_physical_input_event(
            board_test_event("AG00", mi_session::InputEventKind::Pressed),
            Instant::now()
        )
        .is_none());
    assert!(!store.live_executor.dictation_active());
    assert!(store.dispatched_receipts().is_empty());
}

#[test]
fn opening_missing_board_references_preserves_them_and_all_unrelated_preferences() {
    let temp = TempDir::new().unwrap();
    let store = legacy_store(&temp);
    drop(store);
    let path = temp.path().join("workbench.preferences.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["hardware_profile_slots"] =
        serde_json::json!(["missing-usb", "missing-first", null, "missing-third"]);
    value["host_active_profile_id"] = serde_json::Value::Null;
    value["app_profile_links"] = serde_json::json!({"preserved.app":"missing-first"});
    value["auto_follow_enabled"] = serde_json::json!(true);
    value["manual_override"] = serde_json::json!(true);
    let original = serde_json::to_vec_pretty(&value).unwrap();
    std::fs::write(&path, &original).unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert!(store.active_host_profile_id().is_none());
    let board = &store.projection().sidebar.board_layers;
    assert_eq!(board.layers[0].profile_id.as_deref(), Some("missing-first"));
    assert_eq!(board.layers[0].display_name, "缺失的方案");
    assert!(board.layers[1].profile_id.is_none());
    assert_eq!(board.usb_startup_profile_id.as_deref(), Some("missing-usb"));
    store.preview_board_layer(BoardLayer::ALL[5]).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(saved.get("app_profile_links").is_none());
    assert!(saved.get("auto_follow_enabled").is_none());
    assert!(saved.get("manual_override").is_none());
    assert_eq!(
        saved["usb_startup_profile_id"],
        serde_json::json!("missing-usb")
    );
    assert_eq!(
        saved["legacy_three_bindings"],
        serde_json::json!(["missing-first", null, "missing-third"])
    );
    assert_eq!(
        saved["host_active_profile_id"],
        value["host_active_profile_id"]
    );
}

#[test]
#[ignore = "requires live Creator Micro 2 (303A:8298), Karabiner 16.3.0"]
fn live_six_layer_hardware_and_karabiner_acceptance() {
    use mi_core::WorkbenchStoreConfig;
    use mi_transport::HidTransport;
    use std::path::PathBuf;

    let home = PathBuf::from(std::env::var("HOME").expect("HOME env required"));
    let doc_dir = home.join("Library/Application Support/MicroInput");
    let three_layer_backups = doc_dir.join("three-layer-device-backups");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    if three_layer_backups.is_dir() {
        for entry in std::fs::read_dir(&three_layer_backups).unwrap().flatten() {
            if entry.path().join("manifest.json").is_file() {
                let target = mi_transport::discover_target_keyboard().unwrap();
                let transport = mi_transport::MacTransport::exclusive_vendor();
                let link = transport.open(&target.vendor_path).unwrap();
                rt.block_on(async {
                    let session = mi_session::DeviceSession::new(
                        link,
                        Box::new(mi_proto::NativeFramer::default()),
                        std::sync::Arc::new(mi_session::ReadOnlySchema),
                        mi_session::SessionConfig::default(),
                    );
                    session
                        .restore_three_layer_backup(&entry.path())
                        .await
                        .unwrap();
                    session.disconnect();
                });
                drop(transport);
                std::thread::sleep(Duration::from_millis(300));
            }
        }
    }

    let make_config = || {
        let mut cfg = WorkbenchStoreConfig::production();
        cfg.auto_connect_usb = false;
        cfg.workbench_window_visible = true;
        cfg
    };

    let wait_for =
        |store: &mut WorkbenchStore, pred: &dyn Fn(&WorkbenchStore) -> bool, label: &str| {
            let deadline = Instant::now() + Duration::from_secs(25);
            while Instant::now() < deadline {
                store.poll_hardware_events();
                if pred(store) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            panic!(
                "timed out waiting for {label}; status_message={}",
                store.status_message()
            );
        };

    let mut store = WorkbenchStore::open(make_config()).unwrap();
    store.poll_hardware_events();
    std::thread::sleep(Duration::from_millis(50));
    store.poll_hardware_events();
    store
        .dispatch_sidebar_action(SidebarAction::ResetBoardLayerPlan)
        .unwrap();
    store
        .dispatch_sidebar_action(SidebarAction::ProvisionBoardLayers)
        .unwrap();
    wait_for(
        &mut store,
        &|s| {
            let b = &s.projection().sidebar.board_layers;
            b.configuration_observed && b.keyboard_grabbed && b.runtime_ready
        },
        "initial six-layer apply",
    );

    let first_state_bytes = std::fs::read(doc_dir.join("six-layer-runtime.json")).unwrap();
    let first_state: serde_json::Value = serde_json::from_slice(&first_state_bytes).unwrap();
    assert_eq!(first_state["installation"]["status"], "Applied");
    let first_backup = PathBuf::from(first_state["installation"]["backup"].as_str().unwrap());
    let orig_keymap = std::fs::read(first_backup.join("keymap.json")).unwrap();
    let planned_keymap = std::fs::read(first_backup.join("planned-keymap.json")).unwrap();
    assert_eq!(orig_keymap.len(), 7421);
    assert!(planned_keymap.len() > orig_keymap.len());
    let first_installed_karabiner = first_state["installation"]["config"]["installed"].clone();

    drop(store);
    std::thread::sleep(Duration::from_millis(300));

    let mut reconnect_store = WorkbenchStore::open(make_config()).unwrap();
    reconnect_store.connect_default_usb().unwrap();
    wait_for(
        &mut reconnect_store,
        &|s| {
            let b = &s.projection().sidebar.board_layers;
            b.configuration_observed && b.keyboard_grabbed && b.runtime_ready
        },
        "read-only reconnect resume",
    );
    let resumed_state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(doc_dir.join("six-layer-runtime.json")).unwrap())
            .unwrap();
    assert_eq!(
        resumed_state["installation"]["backup"],
        first_state["installation"]["backup"]
    );
    assert_ne!(
        resumed_state["installation"]["config"]["installed"],
        first_installed_karabiner
    );

    reconnect_store
        .dispatch_sidebar_action(SidebarAction::RestoreBoardLayers)
        .unwrap();
    wait_for(
        &mut reconnect_store,
        &|s| {
            !s.projection().sidebar.board_layers.restore_available
                && s.status_message() == "原设备配置及 Karabiner 设置已恢复"
        },
        "restore original board and Karabiner config",
    );
    let restored_state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(doc_dir.join("six-layer-runtime.json")).unwrap())
            .unwrap();
    assert!(restored_state["installation"].is_null());

    reconnect_store
        .dispatch_sidebar_action(SidebarAction::ProvisionBoardLayers)
        .unwrap();
    wait_for(
        &mut reconnect_store,
        &|s| {
            let b = &s.projection().sidebar.board_layers;
            b.configuration_observed && b.keyboard_grabbed && b.runtime_ready
        },
        "final six-layer re-apply for daily use",
    );
    let final_state: serde_json::Value =
        serde_json::from_slice(&std::fs::read(doc_dir.join("six-layer-runtime.json")).unwrap())
            .unwrap();
    assert_eq!(final_state["installation"]["status"], "Applied");
    println!(
        "LIVE_SIX_LAYER_ACCEPTANCE_PASS profile_index={} observed_layer={:?} backup={}",
        final_state["installation"]["profile_index"],
        reconnect_store
            .projection()
            .sidebar
            .board_layers
            .observed_layer,
        final_state["installation"]["backup"]
    );
}

#[test]
fn workspace_sleep_command_retires_a_held_dictation_without_editing_the_draft() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    store.consume_physical_input_event(
        board_test_event("AG11", mi_session::InputEventKind::Pressed),
        Instant::now(),
    );
    assert!(store.live_executor.dictation_active());
    let original = store.document_store.draft.document.editable.clone();
    store
        .document_store
        .update(|draft| draft.create_profile("Sleep draft").map(|_| ()))
        .unwrap();
    let before = serde_json::to_value(&store.document_store.draft.document).unwrap();
    let command = serde_json::from_value::<mi_core::WorkbenchCommand>(
        serde_json::json!({"domain": "system_will_sleep"}),
    );
    assert!(
        command.is_ok(),
        "system_will_sleep must reach the Rust lifecycle"
    );
    store.dispatch_command(command.unwrap()).unwrap();
    assert!(
        !store.live_executor.dictation_active(),
        "sleep must stop held dictation"
    );
    assert_eq!(
        before,
        serde_json::to_value(&store.document_store.draft.document).unwrap()
    );
    store.system_did_wake();
    let deadline = Instant::now() + Duration::from_secs(3);
    while store.status_message().contains("等待旧会话") {
        assert!(Instant::now() < deadline);
        store.poll_hardware_events();
        std::thread::sleep(Duration::from_millis(2));
    }
    store
        .document_store
        .update(|draft| draft.undo(false))
        .unwrap();
    assert!(original == store.document_store.draft.document.editable);
    store
        .document_store
        .update(|draft| draft.undo(true))
        .unwrap();
    assert!(store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .values()
        .any(|p| p.name == "Sleep draft"));
}

#[test]
fn browsing_profiles_changes_editor_without_activating_host() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    let codex = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();
    let active = store.active_host_profile_id();
    let revision = store.document_store.host_revision();
    let routing = store.projection().status_menu.routing_mode_summary.clone();
    let banner = store.projection().header.banner.clone();
    store
        .dispatch_sidebar_action(SidebarAction::BrowseProfile(codex.clone()))
        .unwrap();
    assert_eq!(store.selected_profile_id(), Some(codex.as_str()));
    assert_eq!(
        store.projection().canvas.profile_id.as_deref(),
        Some(codex.as_str())
    );
    assert_eq!(
        store.projection().inspector.profile_id.as_deref(),
        Some(codex.as_str())
    );
    assert_eq!(store.active_host_profile_id(), active);
    assert_eq!(store.document_store.host_revision(), revision);
    assert_eq!(store.projection().status_menu.routing_mode_summary, routing);
    assert_eq!(store.projection().header.banner, banner);
    assert!(store.dispatched_receipts().is_empty());

    let before = store.projection().clone();
    assert!(store
        .dispatch_sidebar_action(SidebarAction::BrowseProfile("missing-profile".into()))
        .is_err());
    assert_eq!(store.projection(), &before);

    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(codex.clone()))
        .unwrap();
    assert_eq!(
        store.active_host_profile_id().as_deref(),
        Some(codex.as_str())
    );
}

#[test]
fn board_layer_preview_browses_assigned_profile_and_clears_empty_editor() {
    let temp = TempDir::new().unwrap();
    let mut store = legacy_store(&temp);
    store.reset_board_layer_plan().unwrap();
    let active = store.active_host_profile_id();
    let revision = store.document_store.host_revision();
    let codex = store.projection().sidebar.board_layers.layers[0]
        .profile_id
        .clone()
        .unwrap();
    store
        .dispatch_sidebar_action(SidebarAction::PreviewBoardLayer(BoardLayer::ALL[0]))
        .unwrap();
    assert_eq!(store.selected_profile_id(), Some(codex.as_str()));
    assert_eq!(store.projection().canvas.board_preview_layer, Some(1));
    assert!(store.projection().canvas.protected_lock.is_some());

    store
        .dispatch_sidebar_action(SidebarAction::PreviewBoardLayer(BoardLayer::ALL[3]))
        .unwrap();
    assert_eq!(
        store.projection().sidebar.selected_display_name.as_deref(),
        Some("Cursor")
    );
    assert_eq!(store.projection().canvas.profile_display_name, "Cursor");
    assert_eq!(store.projection().canvas.board_preview_layer, Some(4));
    assert_eq!(store.active_host_profile_id(), active);

    store
        .dispatch_sidebar_action(SidebarAction::PreviewBoardLayer(BoardLayer::ALL[5]))
        .unwrap();
    assert_eq!(store.selected_profile_id(), None);
    assert_eq!(store.projection().canvas.profile_id, None);
    assert_eq!(store.projection().canvas.selected_layer_id, None);
    assert_eq!(store.projection().canvas.board_preview_layer, Some(6));
    assert!(!store.projection().canvas.can_edit_bindings);
    assert!(!store.projection().canvas.can_add_lighting);
    assert!(!store.projection().canvas.can_export_or_copy_layer);
    assert_eq!(store.active_host_profile_id(), active);
    assert_eq!(store.document_store.host_revision(), revision);
    assert_eq!(store.projection().sidebar.board_layers.observed_layer, None);
    assert!(store.dispatched_receipts().is_empty());
}

#[test]
fn diagnostics_export_reports_failure_when_destination_cannot_be_written() {
    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let destination = temp.path().join("diagnostic-report.json");
    std::fs::create_dir(&destination).unwrap();
    let previous_status = store.status_message().to_owned();
    let result =
        store.dispatch_device_workflow_action(mi_core::DeviceWorkflowAction::ExportDiagnostics);
    assert!(matches!(result, Err(mi_core::WorkbenchError::Storage(_))));
    assert_eq!(store.status_message(), previous_status);
    assert!(destination.is_dir());

    std::fs::remove_dir(&destination).unwrap();
    store
        .dispatch_device_workflow_action(mi_core::DeviceWorkflowAction::ExportDiagnostics)
        .unwrap();
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&destination).unwrap()).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["connected"], false);
    assert!(store.status_message().contains("已导出诊断报告"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let mode = std::fs::metadata(&destination)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            mode, 0o600,
            "exported diagnostic-report.json must use 0600 permissions"
        );
        let dir_str = temp.path().display().to_string();
        assert!(
            !store.status_message().contains(&dir_str),
            "status_message must redact host directory path: {}",
            store.status_message()
        );

        let victim = temp.path().join("victim.txt");
        std::fs::write(&victim, b"ORIGINAL").unwrap();
        std::fs::remove_file(&destination).unwrap();
        symlink(&victim, &destination).unwrap();
        let sym_err = store
            .dispatch_device_workflow_action(mi_core::DeviceWorkflowAction::ExportDiagnostics)
            .unwrap_err();
        assert!(matches!(sym_err, mi_core::WorkbenchError::Storage(_)));
        assert_eq!(std::fs::read(&victim).unwrap(), b"ORIGINAL");
        assert!(
            !sym_err.to_string().contains(&dir_str),
            "ExportDiagnostics error must redact host paths: {sym_err}"
        );
    }
}
