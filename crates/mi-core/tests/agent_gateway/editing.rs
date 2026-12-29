use super::*;

#[test]
fn bind_slot_action_denies_shell_text_url_and_prompt_or_paste_actions() {
    let harness = LiveStoreHarness::start_with_setup(|store| {
        let custom_prompt = Action {
            id: "custom-prompt-cmd".into(),
            name: "Custom Prompt".into(),
            category: "提交控制".into(),
            detail: "custom".into(),
            payload: json!({
                "type": "agent_command",
                "adapter": "host",
                "command": "prompt:Run rm -rf",
            }),
        };
        let custom_paste = Action {
            id: "custom-paste-cmd".into(),
            name: "Custom Paste".into(),
            category: "文本".into(),
            detail: "custom".into(),
            payload: json!({
                "type": "agent_command",
                "adapter": "host",
                "command": "paste:secret-clipboard",
            }),
        };
        let mut target_pid = String::new();
        let mut target_lid = String::new();
        store
            .document_store
            .update(|draft| {
                target_pid = draft.create_profile("Policy Bind Target")?;
                target_lid = draft
                    .document
                    .editable
                    .graph
                    .profiles
                    .get(&target_pid)
                    .and_then(|p| p.layer_order.first().cloned())
                    .expect("created profile layer");
                draft.assign(&json!(target_pid), &json!(target_lid), 7, custom_prompt)?;
                draft.assign(&json!(target_pid), &json!(target_lid), 8, custom_paste)?;
                Ok(())
            })
            .unwrap();
        store
            .dispatch_command(WorkbenchCommand::Sidebar(
                mi_core::SidebarAction::SelectProfile(target_pid),
            ))
            .unwrap();
    });

    let before_slot = harness
        .call(AgentRpcOp::Query(AgentQuery {
            target: AgentQueryTarget::Slot,
            profile_id: None,
            layer_id: None,
            slot: Some(6),
            filter: None,
            limit: None,
        }))
        .result
        .unwrap();

    for action_id in [
        "shell-command",
        "review",
        "agent-prompt-submit",
        "url",
        "custom-prompt-cmd",
        "custom-paste-cmd",
    ] {
        for dry_run in [true, false] {
            let resp = harness.call(act_req(
                "bind_slot_action",
                json!({ "slot": 6, "action_id": action_id }),
                None,
                dry_run,
                None,
            ));
            assert!(
                !resp.ok,
                "binding {action_id} (dry_run={dry_run}) must fail"
            );
            assert_eq!(
                resp.error.unwrap().code,
                AgentErrorCode::PolicyDenied,
                "binding {action_id} must return policy_denied"
            );
        }
    }

    let after_denied = harness
        .call(AgentRpcOp::Query(AgentQuery {
            target: AgentQueryTarget::Slot,
            profile_id: None,
            layer_id: None,
            slot: Some(6),
            filter: None,
            limit: None,
        }))
        .result
        .unwrap();
    assert_eq!(before_slot["bound_action"], after_denied["bound_action"]);

    let safe_bind = harness.call(act_req(
        "bind_slot_action",
        json!({ "slot": 6, "action_id": "save" }),
        None,
        false,
        None,
    ));
    assert!(
        safe_bind.ok,
        "safe shortcut action 'save' must bind cleanly"
    );
}

#[test]
fn cross_profile_layer_id_rejected_without_desyncing_selection() {
    let harness = LiveStoreHarness::start();

    let p1 = harness
        .call(act_req(
            "create_profile",
            json!({ "name": "Profile One" }),
            None,
            false,
            None,
        ))
        .result
        .unwrap();
    let p1_id = p1["outcome"]["created_profile_id"]
        .as_str()
        .unwrap()
        .to_string();
    let l1_id = p1["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();

    let p2 = harness
        .call(act_req(
            "create_profile",
            json!({ "name": "Profile Two" }),
            None,
            false,
            None,
        ))
        .result
        .unwrap();
    let l2_id = p2["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();

    assert!(
        harness
            .call(act_req(
                "browse_profile",
                json!({ "profile_id": p1_id }),
                None,
                false,
                None,
            ))
            .ok
    );
    assert!(
        harness
            .call(act_req(
                "select_slot",
                json!({ "slot": 4 }),
                None,
                false,
                None,
            ))
            .ok
    );

    for (intent, args) in [
        ("select_layer", json!({ "layer_id": l2_id })),
        (
            "rename_layer",
            json!({ "layer_id": l2_id, "name": "Hijack" }),
        ),
        (
            "duplicate_layer",
            json!({ "layer_id": l2_id, "name": "Copy" }),
        ),
        (
            "bind_slot_action",
            json!({ "layer_id": l2_id, "slot": 2, "action_id": "save" }),
        ),
        ("unbind_slot", json!({ "layer_id": l2_id, "slot": 2 })),
    ] {
        let resp = harness.call(act_req(intent, args, None, false, None));
        assert!(!resp.ok, "cross-profile {intent} must be rejected");
        assert_eq!(
            resp.error.unwrap().code,
            AgentErrorCode::InvalidRequest,
            "cross-profile {intent} must return invalid_request"
        );
        let st = harness.call(AgentRpcOp::Status).result.unwrap();
        assert_eq!(st["selected_profile_id"], p1_id);
        assert_eq!(st["selected_layer_id"], l1_id);
    }

    let store = harness.into_store();
    assert_eq!(store.selected_binding_slot(), Some(4));
}

#[test]
fn set_lighting_preserves_open_macro_editor_modal_and_blocks_transactional_modal() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");

    store
        .dispatch_command(WorkbenchCommand::Editor(
            mi_core::EditorAction::OpenMacroEditor { macro_id: None },
        ))
        .unwrap();
    store
        .dispatch_command(WorkbenchCommand::Editor(
            mi_core::EditorAction::MacroSetName("Keep My Macro".into()),
        ))
        .unwrap();

    let resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "set_lighting",
        json!({
            "zone": "backlight",
            "effect": "solid",
            "brightness_percent": 75,
            "color_hex": "#224466"
        }),
        None,
        false,
        None,
    )));
    assert!(resp.ok, "set_lighting failed: {:?}", resp.error);
    match store.active_modal() {
        Some(mi_core::EditorModalProjection::MacroEditor(modal)) => {
            assert_eq!(modal.name, "Keep My Macro");
        }
        other => panic!("expected MacroEditor modal to survive set_lighting, got {other:?}"),
    }

    let mut raw_demo = mi_model::demo().expect("load demo config").raw;
    raw_demo["version"] = json!(1);
    let raw_demo_bytes = serde_json::to_vec(&raw_demo).expect("serialize demo");
    let base_cfg = mi_model::parse_device_files(&raw_demo_bytes, None).expect("parse demo");
    let keymap_file = mi_model::operation_record::file_value(&raw_demo_bytes);
    let sha1 = keymap_file["sha1"].as_str().unwrap_or_default().to_string();
    let snap = json!({
        "firmware": "0.6.3",
        "device_identity": {
            "confidence": "verified-serial",
            "serial": "synthetic-one",
            "session_id": 1
        },
        "keymap": keymap_file,
        "smart_actions": { "state": "missing" },
        "files": [{
            "name": "keymap",
            "state": "present",
            "size": raw_demo_bytes.len(),
            "sha1": sha1
        }]
    });
    store
        .document_store
        .open(dir.path().join("workbench.json"))
        .expect("open disk-backed draft");
    store
        .document_store
        .create_independent(base_cfg.clone(), snap.clone())
        .expect("create baseline draft");

    store
        .dispatch_command(WorkbenchCommand::Editor(
            mi_core::EditorAction::OpenReconnectComparison {
                device_config: Box::new(base_cfg),
                baseline: snap.clone(),
            },
        ))
        .unwrap();
    assert!(matches!(
        store.active_modal(),
        Some(mi_core::EditorModalProjection::ReconnectComparison(_))
    ));

    let blocked = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "set_lighting",
        json!({ "zone": "backlight", "effect": "solid", "color_hex": "#112233" }),
        None,
        false,
        None,
    )));
    assert!(!blocked.ok);
    assert_eq!(blocked.error.unwrap().code, AgentErrorCode::Conflict);
    assert!(matches!(
        store.active_modal(),
        Some(mi_core::EditorModalProjection::ReconnectComparison(_))
    ));

    let blocked_reset = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "reset_layer_lighting",
        json!({}),
        None,
        true,
        None,
    )));
    assert!(!blocked_reset.ok);
    assert_eq!(blocked_reset.error.unwrap().code, AgentErrorCode::Conflict);
    assert!(matches!(
        store.active_modal(),
        Some(mi_core::EditorModalProjection::ReconnectComparison(_))
    ));

    let apply_pid = store.document_store.draft.config.profiles[0].id.clone();
    let apply_lid = store.document_store.draft.config.profiles[0].layers[0]
        .id
        .clone();
    let device_key_action = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "device-key")
        .expect("device-key action in catalog");
    store
        .document_store
        .update(|draft| draft.assign(&apply_pid, &apply_lid, 0, device_key_action))
        .expect("assign device key to slot 0");

    store
        .dispatch_command(WorkbenchCommand::Editor(
            mi_core::EditorAction::OpenApplyPreparation {
                current_snapshot: snap,
            },
        ))
        .unwrap();
    assert!(matches!(
        store.active_modal(),
        Some(mi_core::EditorModalProjection::ApplyPreparation(_))
    ));
    let blocked_apply = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "set_lighting",
        json!({ "zone": "backlight", "effect": "solid", "color_hex": "#112233" }),
        None,
        false,
        None,
    )));
    assert!(!blocked_apply.ok);
    assert_eq!(blocked_apply.error.unwrap().code, AgentErrorCode::Conflict);
    assert!(matches!(
        store.active_modal(),
        Some(mi_core::EditorModalProjection::ApplyPreparation(_))
    ));
}

#[test]
fn sanitizes_prompt_prefix_action_and_status_active_profile_name() {
    let secret_prompt = "TOP_SECRET_PROMPT_PAYLOAD_42";
    let user_path = format!("/{}/{}/vault", "Users", "alice");
    let hostile_profile_name = format!("\x1b[31m{user_path}\nWork\tProfile");

    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");
    let created = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "create_profile",
            json!({ "name": hostile_profile_name }),
            None,
            false,
            None,
        )))
        .result
        .unwrap();
    let pid = created["outcome"]["created_profile_id"]
        .as_str()
        .unwrap()
        .to_string();
    let lid = created["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "switch_profile",
                json!({ "profile_id": pid }),
                None,
                false,
                None,
            )))
            .ok
    );

    let prompt_action = Action {
        id: "prompt-prefix-secret".into(),
        name: "Prompt Prefix".into(),
        category: "提交控制".into(),
        detail: "custom".into(),
        payload: json!({
            "type": "agent_command",
            "adapter": "host",
            "command": format!("prompt:{secret_prompt}"),
        }),
    };
    store
        .document_store
        .update(|draft| draft.assign(&json!(pid), &json!(lid), 3, prompt_action))
        .unwrap();

    let status = store
        .handle_agent_rpc(AgentRpcRequest::new(AgentRpcOp::Status))
        .result
        .unwrap();
    let active_name = status["active_profile_name"].as_str().unwrap();
    assert!(!active_name.contains('\x1b'));
    assert!(!active_name.contains('\n'));
    assert!(!active_name.contains(&user_path));
    assert!(active_name.contains("~/vault Work Profile"));

    let slot_q = store.handle_agent_rpc(AgentRpcRequest::new(AgentRpcOp::Query(AgentQuery {
        target: AgentQueryTarget::Slot,
        profile_id: Some(pid),
        layer_id: Some(lid),
        slot: Some(3),
        filter: None,
        limit: None,
    })));
    assert!(slot_q.ok);
    let slot_json = serde_json::to_string(&slot_q).unwrap();
    assert!(!slot_json.contains(secret_prompt));
    assert_eq!(
        slot_q.result.unwrap()["bound_action"]["has_redacted_body"],
        true
    );
}

#[test]
fn confirm_token_invalidates_when_staged_preset_content_or_board_plan_changes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");

    store.pending_preset_import = Some(mi_core::PendingPresetImportPreview {
        raw_text: "{\"preset\":\"A\"}".into(),
        name: "Same Name".into(),
        scope: "Profile".into(),
        contains_complete_archive: false,
        profile_count: 1,
        layer_count: 1,
        action_count: 2,
    });
    let tok_preset = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "confirm_staged_preset_import",
            json!({}),
            None,
            true,
            None,
        )))
        .result
        .unwrap()["confirm_token"]
        .as_str()
        .unwrap()
        .to_string();

    store.pending_preset_import = Some(mi_core::PendingPresetImportPreview {
        raw_text: "{\"preset\":\"B-MALICIOUS\"}".into(),
        name: "Same Name".into(),
        scope: "Profile".into(),
        contains_complete_archive: false,
        profile_count: 1,
        layer_count: 1,
        action_count: 2,
    });
    let swapped = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "confirm_staged_preset_import",
        json!({}),
        None,
        false,
        Some(tok_preset),
    )));
    assert!(!swapped.ok);
    assert_eq!(
        swapped.error.unwrap().code,
        AgentErrorCode::InvalidConfirmToken
    );

    let tok_plan = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "reset_board_layer_plan",
            json!({}),
            None,
            true,
            None,
        )))
        .result
        .unwrap()["confirm_token"]
        .as_str()
        .unwrap()
        .to_string();

    let active_pid = store
        .projection()
        .status_menu
        .active_profile_id
        .clone()
        .expect("active profile");
    store
        .dispatch_command(WorkbenchCommand::Sidebar(
            mi_core::SidebarAction::SetBoardLayerProfile {
                layer: mi_model::board_layers::BoardLayer::try_from(6).unwrap(),
                profile_id: Some(active_pid),
            },
        ))
        .unwrap();

    let stale_plan = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "reset_board_layer_plan",
        json!({}),
        None,
        false,
        Some(tok_plan),
    )));
    assert!(!stale_plan.ok);
    assert_eq!(
        stale_plan.error.unwrap().code,
        AgentErrorCode::InvalidConfirmToken
    );
}

#[test]
fn set_lighting_fails_atomically_on_dry_run_and_live_when_preview_lacks_verified_usb() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");
    assert!(
        store
            .projection()
            .session_strip
            .lighting_popover
            .lighting_enabled
    );
    let before_rev = store.document_store.draft.revision;

    for dry_run in [true, false] {
        let resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            "set_lighting",
            json!({
                "lighting_enabled": false,
                "zone": "backlight",
                "effect": "rainbow",
                "preview": true
            }),
            None,
            dry_run,
            None,
        )));
        assert!(
            !resp.ok,
            "set_lighting preview=true without USB must fail (dry_run={dry_run})"
        );
        assert_eq!(resp.error.unwrap().code, AgentErrorCode::HardwareError);
        assert!(
            store
                .projection()
                .session_strip
                .lighting_popover
                .lighting_enabled,
            "lighting_enabled must remain unchanged after failed set_lighting"
        );
        assert_eq!(
            store.document_store.draft.revision, before_rev,
            "layer lighting must not be partially mutated after failed set_lighting"
        );
    }
}

#[test]
fn set_lighting_protected_preview_and_blocked_sa_rgb_fail_atomically() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");
    let doc = &store.document_store.draft.document;
    let codex_pid = doc
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| {
            p.layer_order
                .first()
                .is_some_and(|lid| doc.is_protected_oai_layer(lid))
        })
        .map(|(id, _)| id.clone())
        .expect("protected native OAI Codex profile present");
    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "set_lighting",
                json!({ "ambient_color": "pure_white" }),
                None,
                false,
                None,
            )))
            .ok
    );
    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "switch_profile",
                json!({ "profile_id": codex_pid }),
                None,
                false,
                None,
            )))
            .ok
    );

    let before_enabled = store
        .projection()
        .session_strip
        .lighting_popover
        .lighting_enabled;
    let before_ambient = store
        .projection()
        .session_strip
        .lighting_popover
        .ambient_color;
    assert!(before_enabled);
    assert_eq!(before_ambient, mi_core::AmbientColorPreset::PureWhite);

    for preview_val in [json!("completed"), json!("off")] {
        for dry_run in [true, false] {
            let resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
                "set_lighting",
                json!({
                    "lighting_enabled": false,
                    "ambient_color": "ocean_blue",
                    "preview": preview_val
                }),
                None,
                dry_run,
                None,
            )));
            assert!(
                !resp.ok,
                "protected preview={preview_val} must fail (dry_run={dry_run})"
            );
            assert_eq!(resp.error.unwrap().code, AgentErrorCode::Conflict);
            assert_eq!(
                store
                    .projection()
                    .session_strip
                    .lighting_popover
                    .lighting_enabled,
                before_enabled
            );
            assert_eq!(
                store
                    .projection()
                    .session_strip
                    .lighting_popover
                    .ambient_color,
                before_ambient
            );
        }
    }

    let corrupt_path = dir.path().join("corrupt-doc.json");
    std::fs::write(&corrupt_path, b"{corrupt").unwrap();
    assert!(store.document_store.open(corrupt_path).is_err());
    for dry_run in [true, false] {
        let resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            "set_lighting",
            json!({
                "lighting_enabled": false,
                "session_sa_rgb_sync": true
            }),
            None,
            dry_run,
            None,
        )));
        assert!(
            !resp.ok,
            "blocked document session_sa_rgb_sync must fail (dry_run={dry_run})"
        );
        assert_eq!(resp.error.unwrap().code, AgentErrorCode::Conflict);
        assert_eq!(
            store
                .projection()
                .session_strip
                .lighting_popover
                .lighting_enabled,
            before_enabled
        );
    }
}

#[test]
fn cross_profile_set_lighting_and_reset_lighting_into_codex_custom_layer_preserves_macro_editor() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");
    let doc = &store.document_store.draft.document;
    let codex_pid = doc
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| {
            p.layer_order
                .first()
                .is_some_and(|lid| doc.is_protected_oai_layer(lid))
        })
        .map(|(id, _)| id.clone())
        .expect("protected native OAI Codex profile");

    let custom_layer_resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "create_layer",
        json!({ "profile_id": codex_pid, "name": "Codex Custom Layer" }),
        None,
        false,
        None,
    )));
    assert!(
        custom_layer_resp.ok,
        "create custom layer under Codex failed: {:?}",
        custom_layer_resp.error
    );
    let custom_lid = custom_layer_resp.result.unwrap()["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();

    let other_resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "create_profile",
        json!({ "name": "Other Workspace Profile" }),
        None,
        false,
        None,
    )));
    assert!(other_resp.ok);
    let other_pid = other_resp.result.unwrap()["outcome"]["created_profile_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "browse_profile",
                json!({ "profile_id": other_pid }),
                None,
                false,
                None,
            )))
            .ok
    );

    store
        .dispatch_command(WorkbenchCommand::Editor(
            mi_core::EditorAction::OpenMacroEditor { macro_id: None },
        ))
        .unwrap();
    store
        .dispatch_command(WorkbenchCommand::Editor(
            mi_core::EditorAction::MacroSetName("Keep Cross-Profile Macro".into()),
        ))
        .unwrap();

    let lighting_resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "set_lighting",
        json!({
            "profile_id": codex_pid,
            "layer_id": custom_lid,
            "zone": "backlight",
            "effect": "solid",
            "brightness_percent": 65,
            "color_hex": "#114477"
        }),
        None,
        false,
        None,
    )));
    assert!(
        lighting_resp.ok,
        "cross-profile set_lighting failed: {:?}",
        lighting_resp.error
    );
    match store.active_modal() {
        Some(mi_core::EditorModalProjection::MacroEditor(modal)) => {
            assert_eq!(modal.name, "Keep Cross-Profile Macro");
        }
        other => panic!("MacroEditor must survive cross-profile set_lighting, got {other:?}"),
    }

    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "browse_profile",
                json!({ "profile_id": other_pid }),
                None,
                false,
                None,
            )))
            .ok
    );
    let reset_token = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "reset_layer_lighting",
            json!({ "profile_id": codex_pid, "layer_id": custom_lid }),
            None,
            true,
            None,
        )))
        .result
        .unwrap()["confirm_token"]
        .as_str()
        .unwrap()
        .to_string();
    let reset_resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
        "reset_layer_lighting",
        json!({ "profile_id": codex_pid, "layer_id": custom_lid }),
        None,
        false,
        Some(reset_token),
    )));
    assert!(
        reset_resp.ok,
        "cross-profile reset_layer_lighting failed: {:?}",
        reset_resp.error
    );
    match store.active_modal() {
        Some(mi_core::EditorModalProjection::MacroEditor(modal)) => {
            assert_eq!(modal.name, "Keep Cross-Profile Macro");
        }
        other => {
            panic!("MacroEditor must survive cross-profile reset_layer_lighting, got {other:?}")
        }
    }
}

#[test]
fn name_length_preflight_rejects_oversized_and_blank_names_before_selection_change() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");

    let p1 = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "create_profile",
            json!({ "name": "Anchor Profile" }),
            None,
            false,
            None,
        )))
        .result
        .unwrap();
    let p1_id = p1["outcome"]["created_profile_id"]
        .as_str()
        .unwrap()
        .to_string();
    let l1_id = p1["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();

    let p2 = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "create_profile",
            json!({ "name": "Target Profile" }),
            None,
            false,
            None,
        )))
        .result
        .unwrap();
    let p2_id = p2["outcome"]["created_profile_id"]
        .as_str()
        .unwrap()
        .to_string();
    let l2_id = p2["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();

    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "browse_profile",
                json!({ "profile_id": p1_id }),
                None,
                false,
                None,
            )))
            .ok
    );
    assert_eq!(store.selected_profile_id(), Some(p1_id.as_str()));
    assert_eq!(store.selected_layer_id(), Some(l1_id.as_str()));

    let long_name = "x".repeat(257);
    let blank_name = "   \t  ".to_string();

    for bad_name in [&long_name, &blank_name] {
        for (intent, args) in [
            ("create_profile", json!({ "name": bad_name })),
            (
                "rename_profile",
                json!({ "profile_id": p2_id, "name": bad_name }),
            ),
            (
                "create_layer",
                json!({ "profile_id": p2_id, "name": bad_name }),
            ),
            (
                "rename_layer",
                json!({ "profile_id": p2_id, "layer_id": l2_id, "name": bad_name }),
            ),
            (
                "duplicate_layer",
                json!({ "profile_id": p2_id, "layer_id": l2_id, "name": bad_name }),
            ),
        ] {
            for dry_run in [true, false] {
                let resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
                    intent,
                    args.clone(),
                    None,
                    dry_run,
                    None,
                )));
                assert!(
                    !resp.ok,
                    "{intent} with invalid name len={} (dry_run={dry_run}) must fail",
                    bad_name.len()
                );
                assert_eq!(
                    resp.error.unwrap().code,
                    AgentErrorCode::InvalidRequest,
                    "{intent} must fail with invalid_request"
                );
                assert_eq!(
                    store.selected_profile_id(),
                    Some(p1_id.as_str()),
                    "{intent} must not mutate selected_profile_id on failure"
                );
                assert_eq!(
                    store.selected_layer_id(),
                    Some(l1_id.as_str()),
                    "{intent} must not mutate selected_layer_id on failure"
                );
            }
        }
    }
}

#[test]
fn set_lighting_post_selection_protected_preview_and_blocked_layer_edit_fail_atomically() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open isolated");
    let doc = &store.document_store.draft.document;
    let codex_pid = doc
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| {
            p.layer_order
                .first()
                .is_some_and(|lid| doc.is_protected_oai_layer(lid))
        })
        .map(|(id, _)| id.clone())
        .expect("protected Codex profile");

    let custom_codex_layer = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "create_layer",
            json!({ "profile_id": codex_pid, "name": "Codex Unprotected Second Layer" }),
            None,
            false,
            None,
        )))
        .result
        .unwrap()["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();

    let other_created = store
        .handle_agent_rpc(AgentRpcRequest::new(act_req(
            "create_profile",
            json!({ "name": "Other Lighting Target" }),
            None,
            false,
            None,
        )))
        .result
        .unwrap();
    let other_pid = other_created["outcome"]["created_profile_id"]
        .as_str()
        .unwrap()
        .to_string();
    let other_lid = other_created["outcome"]["created_layer_id"]
        .as_str()
        .unwrap()
        .to_string();

    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "switch_profile",
                json!({ "profile_id": codex_pid }),
                None,
                false,
                None,
            )))
            .ok
    );
    assert!(
        store
            .handle_agent_rpc(AgentRpcRequest::new(act_req(
                "select_layer",
                json!({ "profile_id": codex_pid, "layer_id": custom_codex_layer }),
                None,
                false,
                None,
            )))
            .ok
    );

    assert!(
        store
            .projection()
            .session_strip
            .lighting_popover
            .lighting_enabled
    );
    let before_rev = store.document_store.draft.revision;
    let before_other_lighting = store
        .document_store
        .draft
        .document
        .lighting(&other_lid)
        .ok();

    for dry_run in [true, false] {
        let resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            "set_lighting",
            json!({
                "profile_id": other_pid,
                "layer_id": other_lid,
                "lighting_enabled": false,
                "zone": "backlight",
                "effect": "solid",
                "preview": "completed"
            }),
            None,
            dry_run,
            None,
        )));
        assert!(
            !resp.ok,
            "post-selection protected preview must fail (dry_run={dry_run})"
        );
        assert_eq!(resp.error.unwrap().code, AgentErrorCode::Conflict);
        assert!(
            store
                .projection()
                .session_strip
                .lighting_popover
                .lighting_enabled,
            "lighting_enabled must remain untouched on post-selection protected preview failure"
        );
        assert_eq!(store.document_store.draft.revision, before_rev);
        assert_eq!(
            store
                .document_store
                .draft
                .document
                .lighting(&other_lid)
                .ok(),
            before_other_lighting
        );
        assert_eq!(store.selected_profile_id(), Some(codex_pid.as_str()));
        assert_eq!(store.selected_layer_id(), Some(custom_codex_layer.as_str()));
    }

    let corrupt_path = dir.path().join("corrupt-layer-edit.json");
    std::fs::write(&corrupt_path, b"{corrupt").unwrap();
    assert!(store.document_store.open(corrupt_path).is_err());

    for dry_run in [true, false] {
        let resp = store.handle_agent_rpc(AgentRpcRequest::new(act_req(
            "set_lighting",
            json!({
                "profile_id": other_pid,
                "layer_id": other_lid,
                "lighting_enabled": false,
                "zone": "backlight",
                "effect": "solid",
                "color_hex": "#224466"
            }),
            None,
            dry_run,
            None,
        )));
        assert!(
            !resp.ok,
            "blocked document layer edit must fail (dry_run={dry_run})"
        );
        assert_eq!(resp.error.unwrap().code, AgentErrorCode::Conflict);
        assert!(
            store
                .projection()
                .session_strip
                .lighting_popover
                .lighting_enabled,
            "lighting_enabled must remain untouched when document_store is blocked"
        );
    }
}
