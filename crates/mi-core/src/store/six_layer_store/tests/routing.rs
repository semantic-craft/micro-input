use super::*;

#[test]
fn six_layer_runtime_projections_use_keypad_slot_copy_in_zh_and_en() {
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
    store.set_host_execution_enabled(true).unwrap();

    assert_eq!(
        store.projection.sidebar.board_layers.observed_status,
        "档位配置已核验 · 最近确认档位 1 · 等待首次实体输入"
    );
    assert_eq!(
        store.projection.status_menu.routing_mode_summary,
        "小键盘档位路由 · 按键映射已启用"
    );

    store
        .dispatch_command(WorkbenchCommand::Header(HeaderAction::SetUiLanguage {
            language: mi_model::UiLanguagePreference::En,
        }))
        .unwrap();
    assert_eq!(
        store.projection.sidebar.board_layers.observed_status,
        "Slot config verified · Last confirmed Slot 1 · Waiting for first physical input"
    );
    assert_eq!(
        store.projection.status_menu.routing_mode_summary,
        "Keypad Slot Routing · Key Mapping Active"
    );
}

#[test]
fn manual_switch_locked_routing_matrix_across_layers_foregrounds_and_antigravity_codex_transfers() {
    let directory = tempfile::tempdir().unwrap();
    let wb_path = directory.path().join("workbench.json");
    {
        let seed = WorkbenchStore::open_isolated(directory.path()).unwrap();
        let wb_bytes = serde_json::to_vec(&seed.document_store.draft.document).unwrap();
        fs::write(&wb_path, wb_bytes).unwrap();
    }
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    let session = mock_session(&store.tokio_runtime);
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.installation.plan = store.compiled_six_layer_plan().unwrap();
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);
    store.set_host_execution_enabled(true).unwrap();

    let ag_id = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    let codex_id = store.local_codex_profile_id().unwrap();

    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(ag_id.clone()))
        .unwrap();
    store
        .dispatch_sidebar_action(SidebarAction::SetProfileLocked(true))
        .unwrap();
    assert_eq!(
        store.projection().sidebar.locked_profile_id.as_deref(),
        Some(ag_id.as_str())
    );

    let verify_locked_layers = |store: &mut WorkbenchStore,
                                expected_pid: &str,
                                expected_adapter: &str| {
        for bundle in [
            "com.google.antigravity",
            "com.openai.codex",
            "com.google.Chrome",
        ] {
            assert!(!store.foreground_changed(Some(bundle)));
            assert_eq!(
                store.resolved_active_profile_id().as_deref(),
                Some(expected_pid)
            );
            for layer in 1..=4u8 {
                {
                    let running = store.six_layer_running.as_ref().unwrap();
                    running.observed_layer.store(layer, Ordering::Release);
                }
                store.commit_runtime_update();
                let running = store.six_layer_running.as_ref().unwrap();
                assert_eq!(
                    running.effective_profile_id().as_deref(),
                    Some(expected_pid)
                );
                assert_eq!(
                    store.resolved_active_profile_id().as_deref(),
                    Some(expected_pid)
                );
                let ctx = six_layer_runtime::RoutingContext {
                    mode: running.routing_mode(),
                    bundle_id: Some(bundle.to_string()),
                };
                let resolved = ctx.resolve_control(&running.installation.plan, layer, 11);
                assert!(
                        matches!(
                            resolved,
                            Some((pid, ResolvedHostAction::AgentCommand { adapter, .. }))
                                if pid == expected_pid && adapter == expected_adapter
                        ),
                        "layer {layer} under foreground {bundle} must resolve to {expected_adapter}, got {resolved:?}"
                    );
            }
            let running = store.six_layer_running.as_ref().unwrap();
            let ctx = six_layer_runtime::RoutingContext {
                mode: running.routing_mode(),
                bundle_id: Some(bundle.to_string()),
            };
            for unassigned in [5u8, 6u8] {
                assert!(
                    ctx.resolve_control(&running.installation.plan, unassigned, 11)
                        .is_none(),
                    "unassigned layer {unassigned} must not resolve controls"
                );
            }
        }
    };

    verify_locked_layers(&mut store, &ag_id, "antigravity");

    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(codex_id.clone()))
        .unwrap();
    assert!(store.projection().sidebar.is_profile_locked);
    assert_eq!(
        store.projection().sidebar.locked_profile_id.as_deref(),
        Some(codex_id.as_str())
    );
    verify_locked_layers(&mut store, &codex_id, "codex");

    store
        .dispatch_status_menu_action(StatusMenuAction::SelectProfile(ag_id.clone()))
        .unwrap();
    assert!(store.projection().status_menu.is_profile_locked);
    assert_eq!(
        store.projection().status_menu.locked_profile_id.as_deref(),
        Some(ag_id.as_str())
    );
    verify_locked_layers(&mut store, &ag_id, "antigravity");

    store.six_layer_user_pinned = false;
    store.sync_six_layer_routing_context();
    assert!(matches!(
        store.build_six_layer_routing_mode(),
        six_layer_runtime::SixLayerRoutingMode::Locked(plan) if plan.profile_id == ag_id
    ));

    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
    store.tokio_runtime.block_on(session.shutdown());
    drop(store);

    let reopened = WorkbenchStore::open_isolated(directory.path()).unwrap();
    assert_eq!(
        reopened.projection().sidebar.locked_profile_id.as_deref(),
        Some(ag_id.as_str())
    );
    assert!(matches!(
        reopened.build_six_layer_routing_mode(),
        six_layer_runtime::SixLayerRoutingMode::Locked(plan) if plan.profile_id == ag_id
    ));
}

#[test]
fn unassigned_hardware_layer_surfaces_localized_caution_with_priority_and_clean_clearing() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(directory.path()).unwrap();
    store
        .document_store
        .set_unified_profile_mode(false)
        .unwrap();
    let session = mock_session(&store.tokio_runtime);
    let mut running =
        six_layer_runtime::RunningSixLayer::isolated(session.clone(), directory.path());
    running.installation.plan = store.compiled_six_layer_plan().unwrap();
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    store.connected_candidate = Some(running.candidate.clone());
    store.six_layer_state.installation = Some(running.installation.clone());
    store.six_layer_running = Some(running);
    store.set_host_execution_enabled(true).unwrap();

    for assigned_layer in 1..=4u8 {
        store
            .six_layer_running
            .as_ref()
            .unwrap()
            .observed_layer
            .store(assigned_layer, Ordering::Release);
        store.commit_runtime_update();
        assert!(
            store.projection().status_menu.host_caution_notice.is_none(),
            "assigned layer {assigned_layer} must not raise unassigned-slot caution"
        );
    }

    store
        .six_layer_running
        .as_ref()
        .unwrap()
        .observed_layer
        .store(5, Ordering::Release);
    store.commit_runtime_update();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some(
            "小键盘当前位于未分配档位 5（无按键输出），请切回档位 1–4 或开启「同步切换小键盘档位」"
        )
    );
    assert!(
        !store.projection().header.banner.is_caution(),
        "unassigned slot caution must stay in status_menu without overriding connected banner"
    );

    store
        .dispatch_header_action(HeaderAction::SetUiLanguage {
            language: mi_model::UiLanguagePreference::En,
        })
        .unwrap();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("Keypad is on unassigned Slot 5 (no key output); switch to Slots 1–4 or enable Sync Keypad Slot on Switch")
    );

    store
        .document_store
        .set_v070_auto_layer_sync_enabled(true)
        .unwrap();
    store.commit_runtime_update();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("Keypad is on unassigned Slot 5 (no key output); switch back to Slots 1–4")
    );

    store
        .six_layer_running
        .as_ref()
        .unwrap()
        .observed_layer
        .store(6, Ordering::Release);
    store.commit_runtime_update();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("Keypad is on unassigned Slot 6 (no key output); switch back to Slots 1–4")
    );

    store
        .dispatch_header_action(HeaderAction::SetUiLanguage {
            language: mi_model::UiLanguagePreference::ZhHans,
        })
        .unwrap();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("小键盘当前位于未分配档位 6（无按键输出），请切回档位 1–4")
    );

    let now = store.update_now;
    let blocked_receipt = mi_macos::HostActionReceipt {
        action_type: "agent_command".into(),
        binding_id: "AG11".into(),
        profile_id: store.active_host_profile_id().unwrap(),
        target: "com.google.antigravity".into(),
        outcome: "blocked".into(),
        detail: "blocked:ambiguous_or_missing_target_window".into(),
        text_byte_len: None,
        timestamp_ms: 100,
    };
    store.apply_host_action_receipt(blocked_receipt, Some("AG11"), now);
    store.commit_runtime_update();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("未找到明确的目标窗口，请先打开或取消最小化目标窗口"),
        "active receipt caution must take precedence over unassigned-slot notice"
    );

    store.host_caution = None;
    store.commit_runtime_update();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("小键盘当前位于未分配档位 6（无按键输出），请切回档位 1–4")
    );

    assert!(store
        .finish_host_cleanup(Err("unconfirmed:dictation_readback".into()))
        .is_err());
    store.commit_runtime_update();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("听写状态回读未确认，请检查原窗口是否仍在录音"),
        "sticky cleanup caution must take precedence over unassigned-slot notice"
    );
    store.retry_host_cleanup();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("小键盘当前位于未分配档位 6（无按键输出），请切回档位 1–4"),
        "after sticky cleanup resolves, unassigned-slot notice must resurface while still on Slot 6"
    );

    store
        .six_layer_running
        .as_ref()
        .unwrap()
        .receiver
        .invalidate("USB removed");
    store.commit_runtime_update();
    assert!(
        store.projection().status_menu.host_caution_notice.is_none(),
        "disconnected/failed six-layer runtime must not emit unassigned-slot notice"
    );
    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
    store.commit_runtime_update();
    assert!(store.projection().status_menu.host_caution_notice.is_none());

    store
        .v070_hardware
        .mark_supported("0.7.0-rc.16", Some(1), Some(5), None, None);
    store.commit_runtime_update();
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("小键盘当前位于未分配档位 5（无按键输出），请切回档位 1–4")
    );

    store.set_host_execution_enabled(false).unwrap();
    assert!(store.projection().status_menu.host_caution_notice.is_none());
    store.set_host_execution_enabled(true).unwrap();
    assert!(store.projection().status_menu.host_caution_notice.is_some());

    store.v070_hardware.apply_profile_layer_notification(1, 2);
    store.commit_runtime_update();
    assert!(store.projection().status_menu.host_caution_notice.is_none());

    store.v070_hardware.apply_profile_layer_notification(1, 5);
    store.commit_runtime_update();
    assert!(store.projection().status_menu.host_caution_notice.is_some());

    store.v070_hardware.on_disconnected();
    store.commit_runtime_update();
    assert!(store.projection().status_menu.host_caution_notice.is_none());

    store.tokio_runtime.block_on(session.shutdown());
}
