use super::*;

#[test]
fn background_mutations_keep_foreground_selection_and_editor() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    store
        .dispatch_command(WorkbenchCommand::Canvas(
            mi_core::CanvasAction::SelectLogicalSlot(4),
        ))
        .unwrap();
    store
        .dispatch_command(WorkbenchCommand::Editor(
            mi_core::EditorAction::OpenMacroEditor { macro_id: None },
        ))
        .unwrap();
    let pid = store.selected_profile_id().unwrap().to_owned();
    let lid = store.selected_layer_id().unwrap().to_owned();
    let modal = store.active_modal().unwrap().clone();
    let mut run = |intent: &str, args: Value, confirm: bool| {
        let token = confirm.then(|| {
            store
                .handle_agent_rpc(AgentRpcRequest::new(act_req(
                    intent,
                    args.clone(),
                    None,
                    true,
                    None,
                )))
                .result
                .unwrap()["confirm_token"]
                .as_str()
                .unwrap()
                .to_owned()
        });
        let response = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            intent, args, None, false, token,
        )));
        assert!(response.ok, "{intent}: {:?}", response.error);
        assert_eq!(store.selected_profile_id(), Some(pid.as_str()), "{intent}");
        assert_eq!(store.selected_layer_id(), Some(lid.as_str()), "{intent}");
        assert_eq!(store.selected_binding_slot(), Some(4), "{intent}");
        assert_eq!(store.active_modal(), Some(&modal), "{intent}");
        assert_eq!(
            store.projection().active_modal.as_ref(),
            Some(&modal),
            "{intent}"
        );
        response.result.unwrap()["outcome"].clone()
    };
    let target =
        run("create_profile", json!({"name":"Background"}), false)["created_profile_id"].clone();
    let layer = run(
        "create_layer",
        json!({"profile_id":target,"name":"Second"}),
        false,
    )["created_layer_id"]
        .clone();
    let ids = json!({"profile_id":target,"layer_id":layer});
    run(
        "rename_layer",
        json!({"profile_id":target,"layer_id":layer,"name":"Renamed"}),
        false,
    );
    let copy = run("duplicate_layer", ids.clone(), false)["created_layer_id"].clone();
    run(
        "unbind_slot",
        json!({"profile_id":target,"layer_id":layer,"slot":3}),
        false,
    );
    let bound = run(
        "bind_slot_action",
        json!({"profile_id":target,"layer_id":layer,"slot":2,"action_id":"save"}),
        false,
    );
    assert_eq!(bound["slot"], 2);
    run(
        "set_lighting",
        json!({"profile_id":target,"layer_id":layer,"effect":"solid","brightness_percent":62}),
        false,
    );
    run(
        "reset_layer_lighting",
        json!({"profile_id":target,"layer_id":copy}),
        true,
    );
    run(
        "delete_layer",
        json!({"profile_id":target,"layer_id":copy}),
        true,
    );
    let doc = &store.document_store.draft.document;
    let id = layer.as_str().unwrap();
    assert_eq!(doc.editable.graph.layers[id].name, "Renamed");
    assert!(doc.lighting(id).is_ok());
    assert!(!doc
        .editable
        .graph
        .layers
        .contains_key(copy.as_str().unwrap()));
    let slot = store.handle_agent_rpc(AgentRpcRequest::new(AgentRpcOp::Query(AgentQuery {
        target: AgentQueryTarget::Slot,
        profile_id: Some(target.as_str().unwrap().into()),
        layer_id: Some(id.into()),
        slot: Some(2),
        filter: None,
        limit: None,
    })));
    assert_eq!(slot.result.unwrap()["bound_action"]["action_id"], "save");
}

#[test]
fn domain_errors_survive_misleading_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    for (intent, args, code) in [
        ("redo", json!({}), AgentErrorCode::Conflict),
        (
            "bind_slot_action",
            json!({"action_id":"无法撤销"}),
            AgentErrorCode::NotFound,
        ),
        (
            "rename_layer",
            json!({"name":"x".repeat(257)}),
            AgentErrorCode::InvalidRequest,
        ),
    ] {
        let response = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            intent, args, None, false, None,
        )));
        assert_eq!(response.error.map(|e| e.code), Some(code), "{intent}");
    }
}

#[test]
fn background_restore_only_resets_the_target_layer() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let mut act = |intent: &str, args: Value, dry_run: bool, token: Option<String>| {
        let response = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            intent, args, None, dry_run, token,
        )));
        assert!(response.ok, "{intent}: {:?}", response.error);
        response.result.unwrap()
    };
    act(
        "set_bottom_row_layout",
        json!({"layout":"merged"}),
        false,
        None,
    );
    let created = act("create_profile", json!({"name":"Custom"}), false, None);
    let pid = created["outcome"]["created_profile_id"].as_str().unwrap();
    let lid = created["outcome"]["created_layer_id"].as_str().unwrap();
    act(
        "bind_slot_action",
        json!({"profile_id":pid,"layer_id":lid,"slot":2,"action_id":"save"}),
        false,
        None,
    );
    let target = json!({"profile_id":pid,"layer_id":lid});
    let dry = act("restore_default_layout", target.clone(), true, None);
    act(
        "restore_default_layout",
        target,
        false,
        Some(dry["confirm_token"].as_str().unwrap().into()),
    );
    assert_eq!(
        store.projection().canvas.bottom_row_layout,
        mi_model::host_router::BottomRowLayout::Merged
    );
    assert!(
        store.document_store.draft.document.editable.graph.layers[lid]
            .controls
            .values()
            .all(|binding| binding.action_id.is_none())
    );
}

#[test]
fn preference_corruption_does_not_lock_draft_edits() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    std::fs::write(dir.path().join("workbench.preferences.json"), b"{bad").unwrap();
    store
        .document_store
        .open(dir.path().join("workbench.json"))
        .unwrap();
    assert!(store.document_store.favorite_actions().is_err());
    let pid = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profile_order[0]
        .clone();
    let response = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "create_layer",
        json!({"profile_id":pid,"name":"Editable"}),
        None,
        false,
        None,
    )));
    assert!(response.ok, "{:?}", response.error);
}

#[test]
fn background_binding_keeps_foreground_session_key_role() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    store
        .dispatch_session_strip_action(mi_core::SessionStripAction::BindTopSixAsSessionKeys)
        .unwrap();
    assert_eq!(
        store.projection().canvas.keycap_cells[0].slot_role,
        "TaskKey"
    );
    let created = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "create_layer",
            json!({"name":"Other layer"}),
            None,
            false,
            None,
        )))
        .result
        .unwrap();
    let lid = &created["outcome"]["created_layer_id"];
    let bind = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "bind_slot_action",
        json!({"layer_id":lid,"slot":0,"action_id":"save"}),
        None,
        false,
        None,
    )));
    assert!(bind.ok, "{:?}", bind.error);
    assert_eq!(
        store.projection().canvas.keycap_cells[0].slot_role,
        "TaskKey"
    );
}

#[test]
fn background_binding_preserves_explicit_roles_across_layer_switches() {
    use mi_core::{CanvasAction, InspectorAction, KeycapRole};

    fn assert_slot_zero(store: &WorkbenchStore, layer: &str, role: KeycapRole) {
        let view = store.projection();
        assert_eq!(view.canvas.selected_layer_id.as_deref(), Some(layer));
        assert_eq!(view.canvas.keycap_cells[0].slot_role, format!("{role:?}"));
        let inspector = view.inspector.editable().unwrap();
        assert_eq!(inspector.selected_logical_slot, 0);
        assert_eq!(inspector.slot_role, role);
    }

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let first = store.selected_layer_id().unwrap().to_owned();
    store
        .dispatch_inspector_action(InspectorAction::SelectSlot(0))
        .unwrap();
    store
        .dispatch_inspector_action(InspectorAction::SetSlotRole(KeycapRole::TaskKey))
        .unwrap();
    let created = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "create_layer",
            json!({"name":"Other layer"}),
            None,
            false,
            None,
        )))
        .result
        .unwrap();
    let second = created["outcome"]["created_layer_id"].as_str().unwrap();
    let bind = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "bind_slot_action",
        json!({"layer_id":second,"slot":0,"action_id":"save"}),
        None,
        false,
        None,
    )));
    assert!(bind.ok, "{:?}", bind.error);
    assert_slot_zero(&store, &first, KeycapRole::TaskKey);

    for (layer, role) in [
        (second, KeycapRole::ActionKey),
        (first.as_str(), KeycapRole::TaskKey),
    ] {
        store
            .dispatch_canvas_action(CanvasAction::SelectLayer(layer.to_owned()))
            .unwrap();
        store
            .dispatch_inspector_action(InspectorAction::SelectSlot(0))
            .unwrap();
        assert_slot_zero(&store, layer, role);
    }
}

#[test]
fn undo_and_redo_background_binding_restore_canvas_and_inspector_roles() {
    use mi_core::{CanvasAction, InspectorAction, KeycapRole};

    fn act(store: &mut WorkbenchStore, intent: &str, args: Value) -> Value {
        let response = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            intent, args, None, false, None,
        )));
        assert!(response.ok, "{intent}: {:?}", response.error);
        response.result.unwrap()["outcome"].clone()
    }

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let doc = &store.document_store.draft.document;
    let codex = doc
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
        .map(|(id, _)| id.clone())
        .unwrap();
    act(&mut store, "switch_profile", json!({"profile_id":codex}));
    let a = act(&mut store, "create_layer", json!({"name":"Layer A"}));
    let first = a["created_layer_id"].as_str().unwrap();
    store
        .dispatch_canvas_action(CanvasAction::SelectLayer(first.to_owned()))
        .unwrap();
    let b = act(&mut store, "create_layer", json!({"name":"Layer B"}));
    let second = b["created_layer_id"].as_str().unwrap();

    let bind_and_undo = |store: &mut WorkbenchStore| {
        assert_eq!(store.selected_layer_id(), Some(first));
        act(
            store,
            "bind_slot_action",
            json!({"layer_id":second,"slot":0,"action_id":"slot-open-0"}),
        );
        assert_eq!(store.selected_layer_id(), Some(first));
        act(store, "undo", json!({}));
        act(
            store,
            "bind_slot_action",
            json!({"layer_id":first,"slot":0,"action_id":"save"}),
        );
        store
            .dispatch_canvas_action(CanvasAction::SelectLayer(second.to_owned()))
            .unwrap();
        store
            .dispatch_inspector_action(InspectorAction::SelectSlot(0))
            .unwrap();
        let view = store.projection();
        assert_eq!(view.canvas.selected_layer_id.as_deref(), Some(second));
        let inspector = view.inspector.editable().unwrap();
        assert_eq!(inspector.selected_logical_slot, 0);
        assert_eq!(inspector.bound_action_id, None);
        assert_eq!(view.canvas.keycap_cells[0].slot_role, "ActionKey");
        assert_eq!(inspector.slot_role, KeycapRole::ActionKey);
    };
    bind_and_undo(&mut store);

    // The first save edit clears redo. Repeating it is a no-op, preserving B's redo.
    store
        .dispatch_canvas_action(CanvasAction::SelectLayer(first.to_owned()))
        .unwrap();
    bind_and_undo(&mut store);
    act(&mut store, "redo", json!({}));
    let view = store.projection();
    assert_eq!(view.canvas.selected_layer_id.as_deref(), Some(second));
    let inspector = view.inspector.editable().unwrap();
    assert_eq!(inspector.selected_logical_slot, 0);
    assert_eq!(inspector.bound_action_id.as_deref(), Some("slot-open-0"));
    assert_eq!(view.canvas.keycap_cells[0].slot_role, "TaskKey");
    assert_eq!(inspector.slot_role, KeycapRole::TaskKey);
}

#[test]
fn binding_session_action_by_graph_id_keeps_task_role() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let bind = |store: &mut WorkbenchStore, id: &str| {
        let response = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            "bind_slot_action",
            json!({"slot":0,"action_id":id}),
            None,
            false,
            None,
        )));
        assert!(response.ok, "{:?}", response.error);
    };
    store
        .dispatch_inspector_action(mi_core::InspectorAction::SelectSlot(0))
        .unwrap();
    bind(&mut store, "slot-open-0");
    let graph = &store.document_store.draft.document.editable.graph;
    let layer = &graph.layers[store.selected_layer_id().unwrap()];
    let graph_id = layer
        .controls
        .values()
        .find(|binding| binding.logical_control == "logical-0")
        .unwrap()
        .action_id
        .clone()
        .unwrap();
    bind(&mut store, &graph_id);
    let view = store.projection();
    assert_eq!(view.canvas.keycap_cells[0].slot_role, "TaskKey");
    assert_eq!(
        view.inspector.editable().unwrap().slot_role,
        mi_core::KeycapRole::TaskKey
    );
}
