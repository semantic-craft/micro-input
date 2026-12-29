use mi_core::{
    ActiveHudContent, CanvasAction, CodexKeycapId, ControlSurfaceId, EditorAction,
    FourAppLiveCandidate, FourAppSessionKind, HeaderAction, HostOverlayAction, InspectorAction,
    StatusMenuAction, WorkbenchCommand, WorkbenchStore, WorkbenchStoreConfig,
};
use mi_ipc::agent_protocol::{
    agent_client_transport, call_agent_rpc, AgentActRequest, AgentQuery, AgentQueryTarget,
    AgentRpcOp, AgentRpcRequest, AgentSection, AGENT_API_VERSION,
};
use mi_model::navigation_history::NavigationPlace;
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};
use std::time::Duration;

fn make_closed_isolated_store(dir: &std::path::Path) -> WorkbenchStore {
    let mut cfg = WorkbenchStoreConfig::isolated(dir);
    cfg.workbench_window_visible = false;
    WorkbenchStore::open(cfg).expect("open closed isolated store")
}

fn send_agent_rpc(store: &mut WorkbenchStore, op: AgentRpcOp) -> serde_json::Value {
    let resp = store.handle_agent_rpc(AgentRpcRequest {
        api_version: AGENT_API_VERSION,
        op,
    });
    assert!(resp.ok, "agent rpc failed: {:?}", resp.error);
    resp.result.expect("agent rpc result")
}

#[test]
fn production_config_defaults_hidden_and_closed_window_skips_heavy_editor_slices() {
    let prod_cfg = WorkbenchStoreConfig::production();
    assert!(
        !prod_cfg.workbench_window_visible,
        "production launch must default workbench_window_visible=false for silent menu-bar boot"
    );

    let dir = tempfile::tempdir().unwrap();
    let iso_cfg = WorkbenchStoreConfig::isolated(dir.path());
    assert!(
        iso_cfg.workbench_window_visible,
        "isolated config defaults workbench_window_visible=true for existing workbench tests"
    );

    let mut store = make_closed_isolated_store(dir.path());
    assert!(!store.workbench_window_visible());

    let light = store.projection().clone();
    // Editor-only slices must be lightweight placeholders while closed.
    assert!(light.canvas.keycap_cells.is_empty());
    assert!(light.canvas.layer_tabs.is_empty());
    assert!(light.canvas.joystick.sectors.is_empty());
    assert!(light.sidebar.rows.is_empty());
    assert!(light.sidebar.board_layers.profile_choices.is_empty());
    assert!(light.active_modal.is_none());
    let light_editable = light
        .inspector
        .editable()
        .expect("lightweight inspector placeholder");
    assert!(light_editable.filtered_keycaps.is_empty());
    assert!(light_editable.filtered_actions.is_empty());
    assert!(light_editable.available_categories.is_empty());
    assert!(light_editable.macros.is_empty());
    assert!(light_editable.multis.is_empty());

    // Hot slices must stay 100% live while closed.
    assert!(!light.header.engine_version.is_empty());
    assert_eq!(light.status_menu.active_profile_name, "Antigravity");
    assert!(light.status_menu.cheat_sheet_preview.is_some());
    assert_eq!(light.session_strip.slots.len(), 6);

    // Live session strip, header, status_menu, and overlays continue updating while closed.
    let before_gen = store.projection_generation();
    store.ingest_four_app_candidates(vec![FourAppLiveCandidate {
        place: NavigationPlace::Antigravity {
            conversation_id: "conv-closed-1".into(),
            workspace_path: "/Users/example/repo".into(),
        },
        title: "Closed-window live task".into(),
        phase: FourAppSessionKind::NeedsAttention,
        watermark: "wm-closed-1".into(),
        last_modified_ms: 5_000,
        last_user_view_ms: 1_000,
        updated_at_ms: 5_000,
        status_detail: Some("waiting for approval".into()),
    }]);
    assert!(store.projection_generation() > before_gen);
    assert_eq!(store.projection().session_strip.attention_count, 1);
    assert_eq!(
        store.projection().session_strip.slots[0].title,
        "Closed-window live task"
    );
    assert!(
        store.projection().canvas.keycap_cells.is_empty(),
        "live session updates must not rebuild canvas while window is closed"
    );

    store
        .dispatch_command(WorkbenchCommand::Overlay(
            HostOverlayAction::ToggleCheatSheet,
        ))
        .unwrap();
    assert!(store.projection().status_menu.cheat_sheet_visible);
    assert!(matches!(
        store.projection().overlay.content,
        ActiveHudContent::InteractiveCheatSheet(_)
    ));
    store
        .dispatch_command(WorkbenchCommand::Overlay(
            HostOverlayAction::CloseCheatSheet,
        ))
        .unwrap();
    assert!(!store.projection().status_menu.cheat_sheet_visible);

    store
        .dispatch_command(WorkbenchCommand::Header(HeaderAction::SetExecutionEnabled(
            false,
        )))
        .unwrap();
    assert!(!store.projection().header.host_execution_enabled);
    assert!(!store.projection().status_menu.host_execution_enabled);

    // Closed-window idle poll interval is 0ms (zero timer polling; wake-callback driven).
    let now = mi_test_support::epoch();
    assert_eq!(
        store.next_poll_interval_ms_at(now),
        0,
        "idle closed-window store must return 0ms poll interval"
    );
    assert!(
        !store.poll_at(now + Duration::from_secs(1)),
        "idle closed-window poll must not spuriously rebuild projection"
    );

    // Verify closed-window JSON payload is substantially smaller than full payload.
    let closed_json_len = serde_json::to_string(store.projection()).unwrap().len();
    let gen_before_open = store.projection_generation();
    store
        .dispatch_command(WorkbenchCommand::SetWorkbenchWindowVisible { visible: true })
        .unwrap();
    assert!(store.workbench_window_visible());
    assert!(
        store.projection_generation() > gen_before_open,
        "false -> true transition must bump projection_generation immediately"
    );
    let full = store.projection();
    assert_eq!(full.canvas.keycap_cells.len(), 13);
    assert_eq!(full.sidebar.rows.len(), 6);
    assert!(!full.sidebar.board_layers.profile_choices.is_empty());
    let full_editable = full.inspector.editable().expect("full editable inspector");
    assert_eq!(
        full_editable.filtered_keycaps.len(),
        CodexKeycapId::ALL_34.len()
    );
    assert!(!full_editable.filtered_actions.is_empty());
    assert!(!full_editable.available_categories.is_empty());
    assert_eq!(full.session_strip.attention_count, 1);

    let full_json_len = serde_json::to_string(full).unwrap().len();
    assert!(
        closed_json_len * 2 < full_json_len,
        "closed-window projection JSON ({closed_json_len} B) must be less than half of full JSON ({full_json_len} B)"
    );

    // Repeating identical visibility is a pure no-op.
    let gen_after_open = store.projection_generation();
    store
        .dispatch_command(WorkbenchCommand::SetWorkbenchWindowVisible { visible: true })
        .unwrap();
    assert_eq!(store.projection_generation(), gen_after_open);

    // Closing drops heavy editor slices again and returns idle poll interval to 0ms.
    store
        .dispatch_command(WorkbenchCommand::SetWorkbenchWindowVisible { visible: false })
        .unwrap();
    assert!(!store.workbench_window_visible());
    assert!(store.projection_generation() > gen_after_open);
    assert!(store.projection().canvas.keycap_cells.is_empty());
    assert!(store
        .projection()
        .inspector
        .editable()
        .unwrap()
        .filtered_keycaps
        .is_empty());
    assert_eq!(store.next_poll_interval_ms_at(mi_test_support::epoch()), 0);

    // Repeating false is a no-op.
    let gen_after_close = store.projection_generation();
    store
        .dispatch_command(WorkbenchCommand::SetWorkbenchWindowVisible { visible: false })
        .unwrap();
    assert_eq!(store.projection_generation(), gen_after_close);

    // OpenMainWorkbenchWindow from status menu also rehydrates visibility.
    store
        .dispatch_command(WorkbenchCommand::StatusMenu(
            StatusMenuAction::OpenMainWorkbenchWindow,
        ))
        .unwrap();
    assert!(store.workbench_window_visible());
    assert_eq!(store.projection().canvas.keycap_cells.len(), 13);
}

#[test]
fn closed_window_keeps_fast_poll_for_expiring_notice_then_returns_to_zero() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = make_closed_isolated_store(dir.path());
    store
        .dispatch_command(WorkbenchCommand::MainWindowActiveChanged { active: false })
        .unwrap();

    let now = mi_test_support::epoch();
    assert_eq!(store.next_poll_interval_ms_at(now), 0);

    let ag_pid = store.selected_profile_id().unwrap().to_owned();
    store
        .select_and_activate_profile_at(&ag_pid, now, true)
        .unwrap();
    assert_eq!(
        store.next_poll_interval_ms_at(now),
        120,
        "expiring passive notice must keep fast 120ms cadence even when window is closed"
    );

    let _ = store.poll_at(now + mi_core::PASSIVE_NOTICE_DURATION);
    assert_eq!(
        store.next_poll_interval_ms_at(now + mi_core::PASSIVE_NOTICE_DURATION),
        0,
        "after notice expires, closed-window store must return to 0ms idle polling"
    );
}

#[test]
fn agent_gateway_returns_full_live_truth_while_workbench_window_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = make_closed_isolated_store(dir.path());
    assert!(!store.workbench_window_visible());
    assert!(store.projection().canvas.keycap_cells.is_empty());
    assert!(store.projection().sidebar.rows.is_empty());

    // Open a macro modal while visible, then close window to ensure modal conflict checks stay truthful.
    store.set_workbench_window_visible(true);
    store
        .dispatch_command(WorkbenchCommand::Editor(EditorAction::OpenMacroEditor {
            macro_id: None,
        }))
        .unwrap();
    assert!(store.active_modal().is_some());
    store.set_workbench_window_visible(false);
    assert!(store.projection().active_modal.is_none());

    let gen_before_readonly = store.projection_generation();

    // 1. Full snapshot while closed must return live board/profiles/sessions/lighting/device truth.
    let snap = send_agent_rpc(
        &mut store,
        AgentRpcOp::Snapshot {
            sections: Some(AgentSection::ALL.to_vec()),
        },
    );
    let board = &snap["board"];
    assert_eq!(
        board["slots"].as_array().map(|a| a.len()),
        Some(13),
        "mi snapshot board.slots must contain all 13 live keycap slots even while window is closed"
    );
    assert_eq!(
        board["board_layers"].as_array().map(|a| a.len()),
        Some(6),
        "mi snapshot board.board_layers must contain all 6 live board layers while closed"
    );
    assert!(
        !board["layer_tabs"].as_array().unwrap().is_empty(),
        "mi snapshot board.layer_tabs must be populated while closed"
    );
    let profiles = &snap["profiles"];
    assert!(
        profiles["profiles"].as_array().unwrap().len() >= 6,
        "mi snapshot profiles must include all desktop profiles while closed"
    );
    assert_eq!(
        profiles["quick_switch_profile_ids"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "mi snapshot quick_switch_profile_ids must be live while closed"
    );
    assert_eq!(snap["status"]["mode"], "live");
    assert_eq!(snap["sessions"]["slots"].as_array().unwrap().len(), 6);
    assert!(snap["device"]["summary"]["text"].as_str().is_some());

    // 2. Queries while closed must return full live truth.
    let slot_query = send_agent_rpc(
        &mut store,
        AgentRpcOp::Query(AgentQuery {
            target: AgentQueryTarget::Slot,
            profile_id: None,
            layer_id: None,
            slot: Some(11),
            filter: None,
            limit: None,
        }),
    );
    assert_eq!(slot_query["binding_id"], "AG11");

    let actions_query = send_agent_rpc(
        &mut store,
        AgentRpcOp::Query(AgentQuery {
            target: AgentQueryTarget::Actions,
            profile_id: None,
            layer_id: None,
            slot: None,
            filter: None,
            limit: Some(10),
        }),
    );
    assert!(!actions_query["items"].as_array().unwrap().is_empty());

    // Read-only agent snapshot & queries must NOT bump projection_generation or leave editor slices pinned.
    assert_eq!(
        store.projection_generation(),
        gen_before_readonly,
        "read-only agent RPCs while window closed must not bump projection_generation"
    );
    assert!(
        store.projection().canvas.keycap_cells.is_empty(),
        "projection must collapse back to lightweight form after agent RPC"
    );
    assert!(store.projection().sidebar.rows.is_empty());

    // 3. Mutating agent acts while closed return full live truth and stay collapsed until reopen.
    let select_res = send_agent_rpc(
        &mut store,
        AgentRpcOp::Act(AgentActRequest {
            intent: "select_slot".into(),
            args: json!({ "surface": "EncoderPress" }),
            dry_run: false,
            confirm_token: None,
            expected_revision: None,
        }),
    );
    assert_eq!(select_res["outcome"]["selected_surface"], "EncoderPress");
    assert_eq!(select_res["outcome"]["selected_slot"], 15);
    assert!(store.projection().canvas.keycap_cells.is_empty());

    let layout_res = send_agent_rpc(
        &mut store,
        AgentRpcOp::Act(AgentActRequest {
            intent: "set_bottom_row_layout".into(),
            args: json!({ "layout": "merged" }),
            dry_run: false,
            confirm_token: None,
            expected_revision: None,
        }),
    );
    assert_eq!(layout_res["outcome"]["bottom_row_layout"], "merged");

    // Verify slot query reflects merged bottom row layout immediately while still closed!
    let merged_snap = send_agent_rpc(
        &mut store,
        AgentRpcOp::Snapshot {
            sections: Some(vec![AgentSection::Board]),
        },
    );
    assert_eq!(merged_snap["board"]["bottom_row_layout"], "merged");
    assert_eq!(
        merged_snap["board"]["slots"].as_array().map(|a| a.len()),
        Some(12),
        "merged bottom row must expose 12 live slots in mi snapshot while closed"
    );

    // Toggle host execution via agent act: hot slices must update immediately while closed!
    let gen_before_exec = store.projection_generation();
    let exec_res = send_agent_rpc(
        &mut store,
        AgentRpcOp::Act(AgentActRequest {
            intent: "toggle_execution".into(),
            args: json!({ "enabled": false }),
            dry_run: false,
            confirm_token: None,
            expected_revision: None,
        }),
    );
    assert_eq!(exec_res["outcome"]["host_execution_enabled"], false);
    assert!(!store.projection().header.host_execution_enabled);
    assert!(!store.projection().status_menu.host_execution_enabled);
    assert!(
        store.projection_generation() > gen_before_exec,
        "hot-slice mutation via agent act must bump projection_generation while closed"
    );

    // Reopen workbench window: frame 1 must show all mutations made while closed!
    store.set_workbench_window_visible(true);
    assert_eq!(
        store.projection().canvas.selected_surface,
        ControlSurfaceId::EncoderPress
    );
    assert_eq!(store.projection().canvas.keycap_cells.len(), 12);
    assert!(!store.projection().header.host_execution_enabled);
    assert!(store.projection().active_modal.is_some());

    // Sanity check direct canvas/inspector commands still work once visible.
    store
        .dispatch_command(WorkbenchCommand::Canvas(CanvasAction::SelectLogicalSlot(3)))
        .unwrap();
    store
        .dispatch_command(WorkbenchCommand::Inspector(
            InspectorAction::SetActionSearchQuery("终端".into()),
        ))
        .unwrap();
    assert_eq!(store.projection().canvas.selected_logical_slot, 3);
    assert_eq!(
        store
            .projection()
            .inspector
            .editable()
            .unwrap()
            .action_search_query,
        "终端"
    );
}

#[test]
fn agent_unix_socket_wakes_and_serves_full_snapshot_while_window_closed_without_polling() {
    let dir = tempfile::tempdir().unwrap();
    let doc_dir = dir.path().to_path_buf();
    let wake = Arc::new((Mutex::new(false), Condvar::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let ready = Arc::new((Mutex::new(false), Condvar::new()));

    let wake_worker = Arc::clone(&wake);
    let stop_worker = Arc::clone(&stop);
    let ready_worker = Arc::clone(&ready);
    let dir_worker = doc_dir.clone();

    let worker = std::thread::spawn(move || {
        let mut store = make_closed_isolated_store(&dir_worker);
        assert!(!store.workbench_window_visible());
        assert_eq!(store.next_poll_interval_ms(), 0);
        let wake_cb = Arc::clone(&wake_worker);
        store.set_wake_callback(Some(Arc::new(move || {
            let (lock, cvar) = &*wake_cb;
            *lock.lock().unwrap() = true;
            cvar.notify_one();
        })));
        {
            let (lock, cvar) = &*ready_worker;
            *lock.lock().unwrap() = true;
            cvar.notify_one();
        }

        let mut poll_changed_count = 0usize;
        while !stop_worker.load(Ordering::Acquire) {
            let (lock, cvar) = &*wake_worker;
            let mut flag = lock.lock().unwrap();
            while !*flag && !stop_worker.load(Ordering::Acquire) {
                let (next, _) = cvar.wait_timeout(flag, Duration::from_secs(2)).unwrap();
                flag = next;
            }
            *flag = false;
            drop(flag);
            if stop_worker.load(Ordering::Acquire) {
                break;
            }
            if store.poll_hardware_events() {
                poll_changed_count += 1;
            }
        }
        (store, poll_changed_count)
    });

    {
        let (lock, cvar) = &*ready;
        let mut flag = lock.lock().unwrap();
        while !*flag {
            flag = cvar.wait(flag).unwrap();
        }
    }

    let transport = agent_client_transport(&doc_dir);
    let resp = call_agent_rpc(
        &transport,
        &AgentRpcRequest {
            api_version: AGENT_API_VERSION,
            op: AgentRpcOp::Snapshot {
                sections: Some(vec![
                    AgentSection::Status,
                    AgentSection::Board,
                    AgentSection::Profiles,
                ]),
            },
        },
    )
    .expect("unix socket snapshot");
    assert!(resp.ok, "snapshot error: {:?}", resp.error);
    let val = resp.result.unwrap();
    assert_eq!(val["board"]["slots"].as_array().map(|a| a.len()), Some(13));
    assert_eq!(
        val["board"]["board_layers"].as_array().map(|a| a.len()),
        Some(6)
    );
    assert!(val["profiles"]["profiles"].as_array().unwrap().len() >= 6);

    stop.store(true, Ordering::Release);
    {
        let (lock, cvar) = &*wake;
        *lock.lock().unwrap() = true;
        cvar.notify_one();
    }
    let (mut store, poll_changed_count) = worker.join().unwrap();
    assert_eq!(
        poll_changed_count, 0,
        "read-only unix socket snapshot while closed must not dirty projection or trigger Swift FFI serialize"
    );
    assert!(store.projection().canvas.keycap_cells.is_empty());
    assert_eq!(store.next_poll_interval_ms(), 0);
    store.system_will_terminate();
}
