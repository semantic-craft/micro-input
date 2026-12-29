use super::*;

#[test]
fn open_migrates_on_disk_six_layer_runtime_in_memory_and_persisted() {
    use mi_model::host_router::ResolvedHostAction;

    let temp = TempDir::new().unwrap();
    let initial_store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let doc = initial_store.document_store.draft.document.clone();
    let ag_pid = initial_store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    let dsh_pid = initial_store
        .find_canonical_profile_id(CanonicalAgent::DeepseekHarness)
        .unwrap();
    let dsh_lid = doc.editable.graph.profiles[&dsh_pid].layer_order[0].clone();
    let mut v090_draft = initial_store.document_store.draft.clone();
    v090_draft
        .assign(
            &serde_json::json!(dsh_pid),
            &serde_json::json!(dsh_lid),
            15,
            mi_model::draft::Action {
                id: "agent-model-picker-open".into(),
                name: "弹出模型选择页".into(),
                category: "Agent".into(),
                detail: "打开当前目标 Agent 的模型选择弹层并进入旋钮选模型与推理力度会话".into(),
                payload: serde_json::json!({
                    "type": "agent_command",
                    "adapter": "host",
                    "command": "model-picker-open"
                }),
            },
        )
        .unwrap();
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&v090_draft.document).unwrap(),
    )
    .unwrap();
    drop(initial_store);

    let mk_cmd = |adapter: &str, command: &str| {
        serde_json::to_value(ResolvedHostAction::AgentCommand {
            adapter: adapter.into(),
            command: command.into(),
        })
        .unwrap()
    };
    let desired_json =
        serde_json::to_value(mi_model::board_layers::BoardLayerPlan::default()).unwrap();
    let v080_and_v090_json = serde_json::json!({
        "version": 1,
        "installation": {
            "status": "Applied",
            "plan": {
                "desired": desired_json,
                "bottom_row_layout": "split",
                "hosts": [
                    {
                        "profile_id": ag_pid,
                        "adapter": "antigravity",
                        "actions": [
                            null, null, null, null, null, null, null, null, null, null,
                            null, null, null,
                            mk_cmd("antigravity", "model-picker-prev"),
                            mk_cmd("antigravity", "model-picker-next"),
                            mk_cmd("antigravity", "model-picker-confirm"),
                            null, null, null, null
                        ],
                        "encoder_hold_action": mk_cmd("antigravity", "model-picker-open")
                    },
                    {
                        "profile_id": dsh_pid,
                        "adapter": "dsh-desktop",
                        "actions": [
                            null, null, null, null, null, null, null, null, null, null,
                            null, null, null,
                            mk_cmd("dsh-desktop", "model-picker-prev"),
                            mk_cmd("dsh-desktop", "model-picker-next"),
                            mk_cmd("dsh-desktop", "model-picker-open"),
                            null, null, null, null
                        ],
                        "encoder_hold_action": mk_cmd("dsh-desktop", "search")
                    },
                    {
                        "profile_id": "custom-profile",
                        "adapter": "custom-adapter",
                        "actions": [
                            null, null, null, null, null, null, null, null, null, null,
                            null, null, null, null, null,
                            mk_cmd("custom-adapter", "custom-command"),
                            null, null, null, null
                        ],
                        "encoder_hold_action": mk_cmd("custom-adapter", "custom-hold")
                    }
                ]
            },
            "target": {
                "vendor_id": 0x303A,
                "product_id": 0x8298,
                "location_id": 0,
                "usb_parent": 0,
                "vendor_path": ""
            },
            "profile_index": 0,
            "backup": temp.path().join("backup.json"),
            "config": {
                "path": temp.path().join("karabiner.json"),
                "original": [],
                "installed": [],
                "profile_name": "Default profile",
                "installed_device": {}
            }
        }
    });

    let runtime_path = temp.path().join("six-layer-runtime.json");
    std::fs::write(
        &runtime_path,
        serde_json::to_vec_pretty(&v080_and_v090_json).unwrap(),
    )
    .unwrap();

    let mut cfg = mi_core::WorkbenchStoreConfig::isolated(temp.path());
    cfg.isolated = false;
    cfg.auto_connect_usb = false;
    let mut store = WorkbenchStore::open(cfg).unwrap();
    assert!(store.has_all_desktop_agent_presets());
    let rev_before = store.document_store.draft.revision;
    store.prepare_desktop_profiles().unwrap();
    assert_eq!(store.document_store.draft.revision, rev_before);

    let inst = store.six_layer_state().installation.as_ref().unwrap();
    let migrated_ag = inst
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    assert_eq!(
        migrated_ag.actions[15],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        migrated_ag.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );

    let migrated_dsh = inst
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == dsh_pid)
        .unwrap();
    assert_eq!(
        migrated_dsh.actions[15],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        migrated_dsh.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "search".into(),
        })
    );

    let preserved_custom = inst
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == "custom-profile")
        .unwrap();
    assert_eq!(
        preserved_custom.actions[15],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "custom-adapter".into(),
            command: "custom-command".into(),
        })
    );
    assert_eq!(
        preserved_custom.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "custom-adapter".into(),
            command: "custom-hold".into(),
        })
    );

    let on_disk = mi_core::six_layer_runtime::load(&runtime_path).unwrap();
    let disk_inst = on_disk.installation.as_ref().unwrap();
    let disk_ag = disk_inst
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    assert_eq!(
        disk_ag.actions[15],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        disk_ag.encoder_hold_action,
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    let disk_dsh = disk_inst
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == dsh_pid)
        .unwrap();
    assert_eq!(
        disk_dsh.actions[15],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "search".into(),
        })
    );
}

#[test]
fn command_execution_enabled_defaults_fail_closed_across_store_and_inspector() {
    let temp = TempDir::new().unwrap();
    let store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    match &store.projection().inspector.body {
        mi_core::InspectorBodyProjection::Editable(edit) => {
            assert!(
                !edit.command_execution_enabled,
                "command_execution_enabled must default to false"
            );
        }
        other => panic!("expected Editable inspector, got {other:?}"),
    }
    assert!(
        !mi_core::EditableSlotInspectorProjection::default().command_execution_enabled,
        "EditableSlotInspectorProjection::default() must fail closed"
    );
}

#[test]
fn set_command_execution_enabled_persists_across_return_to_host_and_reopen() {
    let temp = TempDir::new().unwrap();
    let seed = WorkbenchStore::open_isolated(temp.path()).unwrap();
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&seed.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(seed);

    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(!store.document_store.command_execution_enabled());

    store
        .dispatch_inspector_action(mi_core::InspectorAction::SetCommandExecutionEnabled(true))
        .expect("enable command execution");
    assert!(store.document_store.command_execution_enabled());

    store
        .apply_backup_command(BackupCommand::ReturnToHostDocument)
        .expect("return to host document");
    assert!(
        store.document_store.command_execution_enabled(),
        "command_execution_enabled must survive ReturnToHostDocument"
    );
    match &store.projection().inspector.body {
        mi_core::InspectorBodyProjection::Editable(edit) => {
            assert!(edit.command_execution_enabled);
        }
        other => panic!("expected Editable inspector, got {other:?}"),
    }

    drop(store);
    let reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(
        reopened.document_store.command_execution_enabled(),
        "command_execution_enabled must survive store reopen"
    );
    match &reopened.projection().inspector.body {
        mi_core::InspectorBodyProjection::Editable(edit) => {
            assert!(edit.command_execution_enabled);
        }
        other => panic!("expected Editable inspector, got {other:?}"),
    }
}

#[test]
fn coding_agent_top_six_defaults_migrate_cockpit_slots_and_preserve_explicit_session_keys() {
    use mi_model::draft::Action;
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let find_pid = |s: &WorkbenchStore, name: &str| {
        s.document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
            .clone()
    };

    let ag_pid = find_pid(&store, "Antigravity");
    let ag_lid =
        store.document_store.draft.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();
    store.select_and_activate_profile(&ag_pid).unwrap();
    {
        let doc = &store.document_store.draft.document;
        for slot in 0..6u32 {
            assert_eq!(
                resolve_host_action(doc, Some(&ag_pid), &format!("AG{slot:02}"), true),
                Some(ResolvedHostAction::AgentCommand {
                    adapter: "four-app".into(),
                    command: format!("slot-open:{slot}"),
                })
            );
        }
        for (binding, cmd) in [
            ("AG15", "sidebar-group-by-status"),
            ("AG16", "open-side-panel"),
            ("AG17", "sidebar-group-by-project"),
            ("AG18", "close-side-panel"),
        ] {
            assert_eq!(
                resolve_host_action(doc, Some(&ag_pid), binding, true),
                Some(ResolvedHostAction::AgentCommand {
                    adapter: "antigravity".into(),
                    command: cmd.into(),
                })
            );
        }
        let ag_cs = doc.editable.graph.layers[&ag_lid]
            .control_settings
            .as_ref()
            .unwrap();
        assert_eq!(ag_cs.joystick_mode, "logical_sectors");
        assert_eq!(ag_cs.active_sectors, 4);
    }
    for (slot, cell) in store.projection().canvas.keycap_cells[..6]
        .iter()
        .enumerate()
    {
        assert_eq!(cell.slot_role, "TaskKey");
        assert_eq!(cell.is_session_slot, Some(slot));
    }

    let codex_pid = find_pid(&store, mi_model::preset::LOCAL_CODEX_PROFILE_NAME);
    let codex_lid = store.document_store.draft.document.editable.graph.profiles[&codex_pid]
        .layer_order[0]
        .clone();
    store.select_and_activate_profile(&codex_pid).unwrap();
    {
        let doc = &store.document_store.draft.document;
        for slot in 0..6u32 {
            assert_eq!(
                resolve_host_action(doc, Some(&codex_pid), &format!("AG{slot:02}"), true),
                Some(ResolvedHostAction::AgentCommand {
                    adapter: "four-app".into(),
                    command: format!("slot-open:{slot}"),
                })
            );
        }
        for (binding, command) in [
            ("AG15", "sidebar-activity-view"),
            ("AG16", "open-side-panel"),
            ("AG17", "sidebar-project-view"),
            ("AG18", "close-side-panel"),
        ] {
            assert_eq!(
                resolve_host_action(doc, Some(&codex_pid), binding, true),
                Some(ResolvedHostAction::AgentCommand {
                    adapter: "codex".into(),
                    command: command.into(),
                })
            );
        }
        let codex_cs = doc.editable.graph.layers[&codex_lid]
            .control_settings
            .as_ref()
            .unwrap();
        assert_eq!(codex_cs.joystick_mode, "logical_sectors");
        assert_eq!(codex_cs.active_sectors, 4);
    }
    for (slot, cell) in store.projection().canvas.keycap_cells[..6]
        .iter()
        .enumerate()
    {
        assert_eq!(cell.slot_role, "TaskKey");
        assert_eq!(cell.is_session_slot, Some(slot));
    }

    for (name, expected_adapter) in [("DeepSeek Coder (DSH)", "dsh-desktop")] {
        let pid = find_pid(&store, name);
        store.select_and_activate_profile(&pid).unwrap();
        let doc = &store.document_store.draft.document;
        assert_eq!(
            resolve_host_action(doc, Some(&pid), "AG00", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: expected_adapter.into(),
                command: "subagent".into(),
            })
        );
        assert_eq!(
            resolve_host_action(doc, Some(&pid), "AG01", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "host".into(),
                command: "mouse-click:left".into(),
            })
        );
        for slot in 2..6u32 {
            assert_eq!(
                resolve_host_action(doc, Some(&pid), &format!("AG{slot:02}"), true),
                None,
                "{name} second-row slot {slot} must be unbound"
            );
        }
        let cells = &store.projection().canvas.keycap_cells;
        assert_eq!(cells[0].keycap_id, "Branch");
        assert_eq!(cells[0].slot_role, "ActionKey");
        assert_eq!(cells[1].keycap_id, "Nav");
        assert_eq!(cells[1].slot_role, "ActionKey");
        for cell in &cells[2..6] {
            assert_eq!(cell.keycap_id, "Blank");
            assert_eq!(cell.slot_role, "ActionKey");
            assert!(!cell.is_available);
        }
    }

    let dsh_pid = find_pid(&store, "DeepSeek Coder (DSH)");
    let dsh_lid = store.document_store.draft.document.editable.graph.profiles[&dsh_pid].layer_order
        [0]
    .clone();
    store
        .document_store
        .update(|draft| {
            draft.assign(
                &json!(ag_pid),
                &json!(ag_lid),
                0,
                Action {
                    id: "agent-subagent".into(),
                    name: "选择 Subagent".into(),
                    category: "Agent".into(),
                    detail: "legacy #160".into(),
                    payload: json!({"type":"agent_command","adapter":"antigravity","command":"subagent"}),
                },
            )?;
            draft.assign(
                &json!(ag_pid),
                &json!(ag_lid),
                1,
                Action {
                    id: "host-mouse-click-left".into(),
                    name: "鼠标左键点击".into(),
                    category: "Agent".into(),
                    detail: "legacy #160".into(),
                    payload: json!({"type":"agent_command","adapter":"host","command":"mouse-click:left"}),
                },
            )?;
            for slot in 2..6u32 {
                draft.unassign(&json!(ag_pid), &json!(ag_lid), slot)?;
            }
            for slot in 16..20u32 {
                draft.unassign(&json!(ag_pid), &json!(ag_lid), slot)?;
            }
            draft.set_control_settings(
                &ag_pid,
                &ag_lid,
                mi_model::control_settings::ControlSettings {
                    joystick_mode: "mouse".into(),
                    active_sectors: 0,
                    encoder_hold_action_id: None,
                },
            )?;
            draft.assign_encoder_hold(
                &json!(ag_pid),
                &json!(ag_lid),
                mi_model::preset::canonical_encoder_hold_action(),
            )?;

            for slot in 0..6u32 {
                let id = if slot == 0 {
                    "slot-open-0".to_string()
                } else {
                    format!("cockpit-slot-{slot}")
                };
                draft.assign(
                    &json!(dsh_pid),
                    &json!(dsh_lid),
                    slot,
                    Action {
                        id,
                        name: format!("会话 {}", slot + 1),
                        category: "四应用总控".into(),
                        detail: "legacy cockpit".into(),
                        payload: json!({
                            "type": "agent_command",
                            "adapter": "four-app",
                            "command": format!("slot-open:{slot}")
                        }),
                    },
                )?;
            }
            draft.set_control_settings(
                &dsh_pid,
                &dsh_lid,
                mi_model::control_settings::ControlSettings {
                    joystick_mode: "logical_sectors".into(),
                    active_sectors: 4,
                    encoder_hold_action_id: None,
                },
            )?;
            draft.assign_encoder_hold(
                &json!(dsh_pid),
                &json!(dsh_lid),
                mi_model::preset::canonical_encoder_hold_action(),
            )?;
            Ok(())
        })
        .unwrap();
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut migrated = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(migrated.has_all_desktop_agent_presets());
    {
        let doc = &migrated.document_store.draft.document;
        for slot in 0..6u32 {
            assert_eq!(
                resolve_host_action(doc, Some(&ag_pid), &format!("AG{slot:02}"), true),
                Some(ResolvedHostAction::AgentCommand {
                    adapter: "four-app".into(),
                    command: format!("slot-open:{slot}"),
                })
            );
        }
        assert_eq!(
            resolve_host_action(doc, Some(&ag_pid), "AG15", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "sidebar-group-by-status".into(),
            })
        );
        assert_eq!(
            resolve_host_action(doc, Some(&ag_pid), "AG16", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "open-side-panel".into(),
            })
        );
        assert_eq!(
            resolve_host_action(doc, Some(&ag_pid), "AG17", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "sidebar-group-by-project".into(),
            })
        );
        assert_eq!(
            resolve_host_action(doc, Some(&ag_pid), "AG18", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "close-side-panel".into(),
            })
        );
        assert_eq!(
            doc.editable.graph.layers[&ag_lid]
                .control_settings
                .as_ref()
                .unwrap()
                .joystick_mode,
            "logical_sectors"
        );

        assert_eq!(
            resolve_host_action(doc, Some(&dsh_pid), "AG00", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "dsh-desktop".into(),
                command: "subagent".into(),
            })
        );
        assert_eq!(
            resolve_host_action(doc, Some(&dsh_pid), "AG01", true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "host".into(),
                command: "mouse-click:left".into(),
            })
        );
        for slot in 2..6u32 {
            assert_eq!(
                resolve_host_action(doc, Some(&dsh_pid), &format!("AG{slot:02}"), true),
                None
            );
        }
        assert_eq!(
            doc.editable.graph.layers[&dsh_lid]
                .control_settings
                .as_ref()
                .unwrap()
                .joystick_mode,
            "mouse"
        );
    }

    migrated.select_and_activate_profile(&dsh_pid).unwrap();
    migrated
        .dispatch_session_strip_action(mi_core::SessionStripAction::BindTopSixAsSessionKeys)
        .unwrap();
    drop(migrated);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let doc_after = &reopened.document_store.draft.document;
    for slot in 0..6u32 {
        assert_eq!(
            resolve_host_action(doc_after, Some(&dsh_pid), &format!("AG{slot:02}"), true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }

    reopened.select_and_activate_profile(&dsh_pid).unwrap();
    reopened
        .dispatch_inspector_action(mi_core::InspectorAction::SelectSlot(0))
        .unwrap();
    reopened
        .dispatch_inspector_action(mi_core::InspectorAction::SetSlotRole(
            mi_core::KeycapRole::TaskKey,
        ))
        .unwrap();
    assert_eq!(
        reopened.projection().canvas.keycap_cells[0].slot_role,
        "TaskKey"
    );
    reopened
        .dispatch_session_strip_action(mi_core::SessionStripAction::RestoreDefaultLayout)
        .unwrap();
    let restored_cells = &reopened.projection().canvas.keycap_cells;
    assert_eq!(restored_cells[0].slot_role, "ActionKey");
    assert_eq!(restored_cells[0].full_action_title, "选择 Subagent");
    assert_eq!(restored_cells[1].slot_role, "ActionKey");
    assert_eq!(restored_cells[1].full_action_title, "鼠标左键点击");
    for cell in &restored_cells[2..6] {
        assert_eq!(cell.slot_role, "ActionKey");
        assert_eq!(cell.keycap_id, "Blank");
    }

    reopened.select_and_activate_profile(&ag_pid).unwrap();
    reopened
        .dispatch_inspector_action(mi_core::InspectorAction::SelectSlot(0))
        .unwrap();
    reopened
        .dispatch_inspector_action(mi_core::InspectorAction::SetSlotRole(
            mi_core::KeycapRole::ActionKey,
        ))
        .unwrap();
    reopened
        .dispatch_session_strip_action(mi_core::SessionStripAction::RestoreDefaultLayout)
        .unwrap();
    let ag_restored = reopened.projection();
    assert_eq!(ag_restored.canvas.joystick.mode, "logical_sectors");
    for (slot, cell) in ag_restored.canvas.keycap_cells[..6].iter().enumerate() {
        assert_eq!(cell.slot_role, "TaskKey");
        assert_eq!(cell.is_session_slot, Some(slot));
    }
}

#[test]
fn non_isolated_store_refuses_synthetic_device_snapshot_when_baseline_is_absent() {
    let temp = TempDir::new().unwrap();
    let mut cfg = mi_core::WorkbenchStoreConfig::isolated(temp.path());
    cfg.isolated = false;
    cfg.auto_connect_usb = false;
    let mut store = WorkbenchStore::open(cfg).unwrap();
    assert!(store.document_store.draft.document.baseline.is_none());
    let before_rev = store.document_store.draft.revision;

    assert!(store.current_device_snapshot().is_err());
    for action in [
        mi_core::DeviceWorkflowAction::ReadSnapshot,
        mi_core::DeviceWorkflowAction::OpenReconnectComparison,
        mi_core::DeviceWorkflowAction::ConfirmComparisonIdentity,
        mi_core::DeviceWorkflowAction::OpenApplyPreparation,
        mi_core::DeviceWorkflowAction::PrepareApplyBackup,
        mi_core::DeviceWorkflowAction::TakePreparedCandidate,
        mi_core::DeviceWorkflowAction::SimulateKeyPress {
            binding_id: "AG00".to_string(),
        },
    ] {
        assert!(
            store
                .dispatch_device_workflow_action(action.clone())
                .is_err(),
            "production config must reject synthetic fallback for {action:?}"
        );
    }

    assert!(store.document_store.draft.document.baseline.is_none());
    assert_eq!(store.document_store.draft.revision, before_rev);
    assert!(store.projection().active_modal.is_none());
}

#[test]
fn open_isolated_migrates_persisted_v2_local_codex_and_lights_six_layer_session_slots() {
    use mi_core::{FourAppLiveCandidate, FourAppSessionKind};
    use mi_model::draft::Action;
    use mi_model::host_router::{resolve_host_action, BottomRowLayout, ResolvedHostAction};
    use mi_model::navigation_history::NavigationPlace;
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut initial = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let find_pid = |s: &WorkbenchStore, name: &str| {
        s.document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
            .clone()
    };
    let native_codex_pid = find_pid(&initial, "Codex");
    let local_codex_pid = find_pid(&initial, mi_model::preset::LOCAL_CODEX_PROFILE_NAME);
    let local_codex_lid = initial
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles[&local_codex_pid]
        .layer_order[0]
        .clone();
    let ag_pid = find_pid(&initial, "Antigravity");
    let dsh_pid = find_pid(&initial, "DeepSeek Coder (DSH)");

    initial
        .document_store
        .update(|draft| {
            for slot in 0..6u32 {
                draft.unassign(&json!(local_codex_pid), &json!(local_codex_lid), slot)?;
            }
            draft.assign(
                &json!(local_codex_pid),
                &json!(local_codex_lid),
                0,
                Action {
                    id: "agent-subagent".into(),
                    name: "选择 Subagent".into(),
                    category: "Agent".into(),
                    detail: "打开当前目标 Agent 的子智能体（Subagent）选择弹层，支持旋钮上下选择并短按打开".into(),
                    payload: json!({"type": "agent_command", "adapter": "host", "command": "subagent"}),
                },
            )?;
            draft.assign(
                &json!(local_codex_pid),
                &json!(local_codex_lid),
                1,
                Action {
                    id: "host-mouse-click-left".into(),
                    name: "鼠标左键点击".into(),
                    category: "鼠标控制".into(),
                    detail: "在当前光标位置发送左键按下与抬起（CGEvent）".into(),
                    payload: json!({"type": "agent_command", "adapter": "host", "command": "mouse-click:left"}),
                },
            )?;
            draft.assign(
                &json!(local_codex_pid),
                &json!(local_codex_lid),
                7,
                Action {
                    id: "desktop-input".into(),
                    name: "聚焦当前输入框".into(),
                    category: "Agent".into(),
                    detail: "com.openai.codex".into(),
                    payload: json!({"type": "agent_command", "adapter": "codex", "command": "focus-input"}),
                },
            )?;
            draft.assign(
                &json!(local_codex_pid),
                &json!(local_codex_lid),
                8,
                Action {
                    id: "desktop-new-tab".into(),
                    name: "新建标签页".into(),
                    category: "Agent".into(),
                    detail: "在当前窗口新建标签页（Cmd+T）".into(),
                    payload: json!({"type": "agent_command", "adapter": "codex", "command": "new-tab"}),
                },
            )?;
            Ok(())
        })
        .unwrap();
    assert!(!initial.has_all_desktop_agent_presets());

    let desired =
        mi_model::board_layers::BoardLayerPlan::recommended(native_codex_pid, ag_pid, dsh_pid);
    let mut applied_plan = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &initial.document_store.draft.document,
        BottomRowLayout::Split,
        true,
    )
    .unwrap();
    let mut baked_codex_actions: [Option<ResolvedHostAction>; 20] = std::array::from_fn(|_| None);
    baked_codex_actions[0] = Some(ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "subagent".into(),
    });
    baked_codex_actions[1] = Some(ResolvedHostAction::AgentCommand {
        adapter: "host".into(),
        command: "mouse-click:left".into(),
    });
    baked_codex_actions[7] = Some(ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "focus-input".into(),
    });
    baked_codex_actions[8] = Some(ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "new-tab".into(),
    });
    applied_plan.hosts.push(mi_model::apply::AppliedHostLayer {
        profile_id: local_codex_pid.clone(),
        adapter: "codex".into(),
        actions: baked_codex_actions,
        encoder_hold_action: Some(ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "search".into(),
        }),
        joystick_mode: Some("MOUSE".into()),
    });
    let saved_runtime = json!({
        "version": 1,
        "installation": {
            "status": "Applied",
            "plan": applied_plan,
            "target": {
                "vendor_id": 0x303A,
                "product_id": 0x8298,
                "location_id": 0,
                "usb_parent": 0,
                "vendor_path": ""
            },
            "profile_index": 0,
            "backup": temp.path().join("backup"),
            "config": {
                "path": temp.path().join("karabiner.json"),
                "original": [],
                "installed": [],
                "profile_name": "Default profile",
                "installed_device": {}
            }
        }
    });
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&initial.document_store.draft.document).unwrap(),
    )
    .unwrap();
    std::fs::write(
        temp.path().join("six-layer-runtime.json"),
        serde_json::to_vec_pretty(&saved_runtime).unwrap(),
    )
    .unwrap();
    drop(initial);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    reopened
        .dispatch_sidebar_action(SidebarAction::SetUnifiedProfileMode(false))
        .unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    for slot in 0..6u32 {
        assert_eq!(
            resolve_host_action(
                &reopened.document_store.draft.document,
                Some(&local_codex_pid),
                &format!("AG{slot:02}"),
                true
            ),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }
    let migrated_codex_host = reopened
        .six_layer_state()
        .installation
        .as_ref()
        .unwrap()
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == local_codex_pid)
        .unwrap();
    for (slot, action) in migrated_codex_host.actions.iter().enumerate().take(6) {
        assert_eq!(
            *action,
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }
    assert_eq!(
        migrated_codex_host.actions[7],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "copy-deeplink".into(),
        })
    );
    assert_eq!(
        migrated_codex_host.actions[8],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "side-chat".into(),
        })
    );

    let codex_candidates: Vec<FourAppLiveCandidate> = (0..6usize)
        .map(|slot| FourAppLiveCandidate {
            place: NavigationPlace::codex(
                format!("thread-{slot}"),
                "local",
                format!("/ws/codex-{slot}"),
            ),
            title: format!("Codex Session {}", slot + 1),
            phase: if slot == 0 {
                FourAppSessionKind::NeedsAttention
            } else {
                FourAppSessionKind::BlueDotCompleted
            },
            watermark: format!("wm-{slot}"),
            last_modified_ms: (10_000 - slot * 100) as u64,
            last_user_view_ms: 1_000,
            updated_at_ms: (10_000 - slot * 100) as u64,
            status_detail: None,
        })
        .collect();
    reopened.ingest_four_app_candidates(codex_candidates);

    let entries = reopened
        .lighting_arbiter
        .last_six_layer_entries()
        .expect("six-layer entries computed in BoardLayers mode");
    assert_eq!(entries[0].k, "AG00");
    assert_eq!(entries[0].c, 0xFFAA00);
    assert!(entries[0].b > 0.0);
    assert!(entries[0].sa);
    for (slot, entry) in entries.iter().enumerate().take(6).skip(1) {
        assert_eq!(entry.k, format!("AG{slot:02}"));
        assert_eq!(entry.c, 0x0088FF);
        assert!(entry.b > 0.0);
    }
}

#[test]
fn rex_projects_navigation_and_reserved_controls() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let row = store
        .sidebar_rows()
        .iter()
        .find(|row| row.canonical_agent == Some(CanonicalAgent::Rex))
        .unwrap()
        .clone();
    assert_eq!(row.display_name, "Rex");
    assert_eq!(row.badge_monogram, "RX");
    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(row.profile_id))
        .unwrap();
    let projection = store.projection();
    let cell = |binding: &str| {
        projection
            .canvas
            .keycap_cells
            .iter()
            .find(|item| item.binding_id == binding)
            .unwrap()
    };
    for binding in [
        "AG00", "AG01", "AG02", "AG03", "AG04", "AG05", "AG06", "AG09", "AG12",
    ] {
        assert!(cell(binding).is_available, "{binding}");
    }
    for binding in ["AG07", "AG08", "AG11"] {
        assert!(!cell(binding).is_available, "{binding}");
        assert!(
            cell(binding).full_action_title.contains("预留"),
            "{binding}"
        );
    }
}

#[test]
fn prepare_desktop_profiles_migrates_pre_v2_antigravity_slot7_and_preserves_post_v2_manual_archive()
{
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let ag_pid = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Antigravity")
        .unwrap()
        .0
        .clone();
    let ag_lid =
        store.document_store.draft.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();
    let archive_action = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "ag-archive-conversation")
        .unwrap();

    store
        .document_store
        .update(|draft| {
            draft.assign(&json!(ag_pid), &json!(ag_lid), 7, archive_action.clone())?;
            draft.mutate(|doc| {
                doc.editable.source_refs.remove(&ag_pid);
                Ok(())
            })
        })
        .unwrap();
    assert!(!store.has_all_desktop_agent_presets());
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut migrated = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(migrated.has_all_desktop_agent_presets());
    assert_eq!(
        resolve_host_action(
            &migrated.document_store.draft.document,
            Some(&ag_pid),
            "AG07",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "copy-conversation-id".into(),
        })
    );
    assert_eq!(
        migrated
            .document_store
            .draft
            .document
            .editable
            .source_refs
            .get(&ag_pid),
        Some(&json!({
            "kind": "starter-profile",
            "preset": "antigravity",
            "version": mi_model::preset::ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK,
        }))
    );

    migrated
        .document_store
        .update(|draft| draft.assign(&json!(ag_pid), &json!(ag_lid), 7, archive_action.clone()))
        .unwrap();
    assert!(migrated.has_all_desktop_agent_presets());
    let rev_before = migrated.document_store.draft.revision;
    migrated.prepare_desktop_profiles().unwrap();
    assert_eq!(migrated.document_store.draft.revision, rev_before);
    let saved_bytes = serde_json::to_vec(&migrated.document_store.draft.document).unwrap();
    std::fs::write(temp.path().join("workbench.json"), &saved_bytes).unwrap();
    drop(migrated);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.document_store.draft.revision, rev_before);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        saved_bytes
    );
    assert_eq!(
        resolve_host_action(
            &reopened.document_store.draft.document,
            Some(&ag_pid),
            "AG07",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "archive-conversation".into(),
        })
    );
}

#[test]
fn prepare_desktop_profiles_migrates_v2_antigravity_sidebar_scroll_joystick_and_runtime_plan_preserving_v3_rebind(
) {
    use mi_model::host_router::{resolve_host_action, BottomRowLayout, ResolvedHostAction};
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let find_pid = |s: &WorkbenchStore, name: &str| {
        s.document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
            .clone()
    };
    let native_codex_pid = find_pid(&store, "Codex");
    let ag_pid = find_pid(&store, "Antigravity");
    let dsh_pid = find_pid(&store, "DeepSeek Coder (DSH)");
    let ag_lid =
        store.document_store.draft.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    let catalog = mi_model::draft::actions();
    let scroll_up = catalog
        .iter()
        .find(|a| a.id == "ag-sidebar-scroll-up")
        .unwrap()
        .clone();
    let scroll_down = catalog
        .iter()
        .find(|a| a.id == "ag-sidebar-scroll-down")
        .unwrap()
        .clone();

    store
        .document_store
        .update(|draft| {
            draft.assign(&json!(ag_pid), &json!(ag_lid), 16, scroll_up.clone())?;
            draft.assign(&json!(ag_pid), &json!(ag_lid), 18, scroll_down.clone())?;
            draft.mutate(|doc| {
                doc.editable.source_refs.insert(
                    ag_pid.clone(),
                    json!({
                        "kind": "starter-profile",
                        "preset": "antigravity",
                        "version": mi_model::preset::ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7,
                    }),
                );
                Ok(())
            })
        })
        .unwrap();
    assert!(!store.has_all_desktop_agent_presets());

    let desired = mi_model::board_layers::BoardLayerPlan::recommended(
        native_codex_pid,
        ag_pid.clone(),
        dsh_pid,
    );
    let applied_plan = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &store.document_store.draft.document,
        BottomRowLayout::Split,
        true,
    )
    .unwrap();
    let saved_runtime = json!({
        "version": 1,
        "installation": {
            "status": "Applied",
            "plan": applied_plan,
            "target": {
                "vendor_id": 0x303A,
                "product_id": 0x8298,
                "location_id": 0,
                "usb_parent": 0,
                "vendor_path": ""
            },
            "profile_index": 0,
            "backup": temp.path().join("backup"),
            "config": {
                "path": temp.path().join("karabiner.json"),
                "original": [],
                "installed": [],
                "profile_name": "Default profile",
                "installed_device": {}
            }
        }
    });
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    std::fs::write(
        temp.path().join("six-layer-runtime.json"),
        serde_json::to_vec_pretty(&saved_runtime).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut migrated = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(migrated.has_all_desktop_agent_presets());
    assert_eq!(
        resolve_host_action(
            &migrated.document_store.draft.document,
            Some(&ag_pid),
            "AG15",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        resolve_host_action(
            &migrated.document_store.draft.document,
            Some(&ag_pid),
            "AG17",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );
    assert_eq!(
        migrated
            .document_store
            .draft
            .document
            .editable
            .source_refs
            .get(&ag_pid),
        Some(&json!({
            "kind": "starter-profile",
            "preset": "antigravity",
            "version": mi_model::preset::ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK,
        }))
    );
    let migrated_ag_host = migrated
        .six_layer_state()
        .installation
        .as_ref()
        .unwrap()
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    assert_eq!(
        migrated_ag_host.actions[16],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        migrated_ag_host.actions[18],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );

    migrated
        .document_store
        .update(|draft| draft.assign(&json!(ag_pid), &json!(ag_lid), 16, scroll_up.clone()))
        .unwrap();
    assert!(migrated.has_all_desktop_agent_presets());
    let rev_before = migrated.document_store.draft.revision;
    migrated.prepare_desktop_profiles().unwrap();
    assert_eq!(migrated.document_store.draft.revision, rev_before);
    let saved_bytes = serde_json::to_vec(&migrated.document_store.draft.document).unwrap();
    std::fs::write(temp.path().join("workbench.json"), &saved_bytes).unwrap();
    drop(migrated);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.document_store.draft.revision, rev_before);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        saved_bytes
    );
    assert_eq!(
        resolve_host_action(
            &reopened.document_store.draft.document,
            Some(&ag_pid),
            "AG15",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-scroll-up".into(),
        })
    );
}
