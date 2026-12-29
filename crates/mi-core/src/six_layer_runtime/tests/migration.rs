use super::*;

#[test]
fn saved_state_roundtrips_and_rejects_unsupported_versions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("six-layer-runtime.json");
    assert!(!load(&path)
        .unwrap()
        .legacy_native_paused_confirmation
        .is_some());
    let state = SavedSixLayerState {
        legacy_native_paused_confirmation: Some(true),
        ..Default::default()
    };
    save(&path, &state).unwrap();
    assert!(load(&path)
        .unwrap()
        .legacy_native_paused_confirmation
        .is_some());
    fs::write(
        &path,
        br#"{"version":2,"cindy_native_paused_confirmed":true,"installation":null}"#,
    )
    .unwrap();
    assert!(load(&path).is_err());
}

#[test]
fn saved_state_migrates_antigravity_v160_top_six_and_mouse_joystick_to_session_and_side_panel() {
    let mut draft = mi_model::draft::Draft::default();
    mi_model::preset::install_agent_starter_profiles(&mut draft).unwrap();
    let ag_pid = draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Antigravity")
        .unwrap()
        .0
        .clone();
    let desired = BoardLayerPlan::recommended(
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == "Codex")
            .unwrap()
            .0
            .clone(),
        ag_pid.clone(),
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == "DeepSeek Coder (DSH)")
            .unwrap()
            .0
            .clone(),
    );
    let mut plan = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();
    let ag_host = plan
        .hosts
        .iter_mut()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    ag_host.actions[0] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "subagent".into(),
    });
    ag_host.actions[1] = Some(ResolvedHostAction::AgentCommand {
        adapter: "host".into(),
        command: "mouse-click:left".into(),
    });
    ag_host.actions[2..6].fill(None);
    ag_host.joystick_mode = Some("MOUSE".into());
    ag_host.actions[16..20].fill(None);

    let local_codex_pid = draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
        .unwrap()
        .0
        .clone();
    let mut codex_actions: [Option<ResolvedHostAction>; 20] = std::array::from_fn(|_| None);
    codex_actions[0] = Some(ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "subagent".into(),
    });
    codex_actions[1] = Some(ResolvedHostAction::AgentCommand {
        adapter: "host".into(),
        command: "mouse-click:left".into(),
    });
    plan.hosts.push(mi_model::apply::AppliedHostLayer {
        profile_id: local_codex_pid.clone(),
        adapter: "codex".into(),
        actions: codex_actions,
        encoder_hold_action: Some(ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "search".into(),
        }),
        joystick_mode: Some("MOUSE".into()),
    });

    let dir = tempfile::tempdir().unwrap();
    let mut saved = SavedSixLayerState {
        version: 3,
        legacy_native_paused_confirmation: None,
        installation: Some(Installation {
            status: InstallationStatus::Applied,
            target: TargetKeyboard {
                vendor_id: 0x303a,
                product_id: 0x8298,
                location_id: 1,
                usb_parent: 1,
                vendor_path: "synthetic".into(),
            },
            profile_index: 0,
            backup: dir.path().join("backup"),
            config: ConfigPatch {
                path: dir.path().join("karabiner.json"),
                original: vec![],
                installed: vec![],
                profile_name: "synthetic".into(),
                original_device: None,
                installed_device: serde_json::Value::Null,
            },
            plan,
        }),
    };

    assert!(saved.migrate_saved_encoder_defaults(&draft.document));
    assert!(!saved.migrate_saved_encoder_defaults(&draft.document));

    let migrated_ag = saved
        .installation
        .as_ref()
        .unwrap()
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    for (slot, action) in migrated_ag.actions.iter().enumerate().take(6) {
        assert_eq!(
            *action,
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }
    assert_eq!(migrated_ag.joystick_mode, None);
    assert_eq!(
        migrated_ag.actions[16],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        migrated_ag.actions[17],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "open-side-panel".into(),
        })
    );
    assert_eq!(
        migrated_ag.actions[18],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );
    assert_eq!(
        migrated_ag.actions[19],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "close-side-panel".into(),
        })
    );

    let migrated_codex = saved
        .installation
        .as_ref()
        .unwrap()
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == local_codex_pid)
        .unwrap();
    for (slot, action) in migrated_codex.actions.iter().enumerate().take(6) {
        assert_eq!(
            *action,
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }
    assert_eq!(migrated_codex.joystick_mode, None);
    for (slot, command) in [
        (16, "sidebar-activity-view"),
        (17, "open-side-panel"),
        (18, "sidebar-project-view"),
        (19, "close-side-panel"),
    ] {
        assert_eq!(
            migrated_codex.actions[slot],
            Some(ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: command.into(),
            })
        );
    }

    const SIX_SOURCE: &[u8] =
        include_bytes!("../../../../mi-model/fixtures/device/synthetic-six-layer-source.json");
    const SMART: &[u8] =
        include_bytes!("../../../../mi-model/fixtures/device/synthetic-smart-actions-object.json");
    let migrated_plan = &saved.installation.as_ref().unwrap().plan;
    let old_all_mouse = mi_model::apply::compile_six_layer_profile_for_firmware(
        SIX_SOURCE,
        Some(SMART),
        Some("0.7.0-rc.16"),
        Some("mouse"),
    )
    .unwrap();
    assert!(
        !mi_model::apply::planned_keymap_matches_plan_joystick_modes(
            &old_all_mouse.keymap,
            old_all_mouse.profile_index,
            migrated_plan,
            Some("0.7.0-rc.16"),
        ),
        "old all-MOUSE keymap must fail plan mode match so resume requires explicit apply"
    );
    let recompiled = mi_model::apply::compile_six_layer_profile_for_firmware_layers(
        &old_all_mouse.keymap,
        Some(SMART),
        Some("0.7.0-rc.16"),
        migrated_plan.board_layer_joystick_modes(),
    )
    .unwrap();
    assert!(mi_model::apply::planned_keymap_matches_plan_joystick_modes(
        &recompiled.keymap,
        recompiled.profile_index,
        migrated_plan,
        Some("0.7.0-rc.16"),
    ));
}

#[test]
fn saved_state_migrates_antigravity_slot7_archive_and_sidebar_scroll_joystick_preserving_custom() {
    let mut draft = mi_model::draft::Draft::default();
    mi_model::preset::install_agent_starter_profiles(&mut draft).unwrap();
    let ag_pid = draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Antigravity")
        .unwrap()
        .0
        .clone();
    let desired = BoardLayerPlan::recommended(
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == "Codex")
            .unwrap()
            .0
            .clone(),
        ag_pid.clone(),
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == "DeepSeek Coder (DSH)")
            .unwrap()
            .0
            .clone(),
    );
    let mut legacy_plan = mi_model::apply::AppliedSixLayerPlan::compile(
        &desired,
        &draft.document,
        mi_model::host_router::BottomRowLayout::Split,
        true,
    )
    .unwrap();
    let ag_host = legacy_plan
        .hosts
        .iter_mut()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    ag_host.actions[7] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "focus-input".into(),
    });
    ag_host.actions[16] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "scroll-up".into(),
    });
    ag_host.actions[17] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "browser".into(),
    });
    ag_host.actions[18] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "scroll-down".into(),
    });

    let dir = tempfile::tempdir().unwrap();
    let mut saved = SavedSixLayerState {
        version: 3,
        legacy_native_paused_confirmation: None,
        installation: Some(Installation {
            status: InstallationStatus::Applied,
            target: TargetKeyboard {
                vendor_id: 0x303a,
                product_id: 0x8298,
                location_id: 1,
                usb_parent: 1,
                vendor_path: "synthetic".into(),
            },
            profile_index: 0,
            backup: dir.path().join("backup"),
            config: ConfigPatch {
                path: dir.path().join("karabiner.json"),
                original: vec![],
                installed: vec![],
                profile_name: "synthetic".into(),
                original_device: None,
                installed_device: serde_json::Value::Null,
            },
            plan: legacy_plan,
        }),
    };

    assert!(saved.migrate_saved_encoder_defaults(&draft.document));
    assert!(!saved.migrate_saved_encoder_defaults(&draft.document));

    let migrated_ag = saved
        .installation
        .as_ref()
        .unwrap()
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    assert_eq!(
        migrated_ag.actions[7],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "copy-conversation-id".into(),
        })
    );
    assert_eq!(
        migrated_ag.actions[16],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        migrated_ag.actions[17],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "browser".into(),
        })
    );
    assert_eq!(
        migrated_ag.actions[18],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );

    saved
        .installation
        .as_mut()
        .unwrap()
        .plan
        .hosts
        .iter_mut()
        .find(|h| h.profile_id == ag_pid)
        .unwrap()
        .actions[7] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "archive-conversation".into(),
    });
    assert!(saved.migrate_saved_encoder_defaults(&draft.document));
    assert!(!saved.migrate_saved_encoder_defaults(&draft.document));
    let migrated_from_archive = saved
        .installation
        .as_ref()
        .unwrap()
        .plan
        .hosts
        .iter()
        .find(|h| h.profile_id == ag_pid)
        .unwrap();
    assert_eq!(
        migrated_from_archive.actions[7],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "copy-conversation-id".into(),
        })
    );

    let ag_lid = draft.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();
    let archive_action = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "ag-archive-conversation")
        .unwrap();
    draft
        .assign(
            &serde_json::json!(ag_pid),
            &serde_json::json!(ag_lid),
            7,
            archive_action,
        )
        .unwrap();
    saved
        .installation
        .as_mut()
        .unwrap()
        .plan
        .hosts
        .iter_mut()
        .find(|h| h.profile_id == ag_pid)
        .unwrap()
        .actions[7] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "archive-conversation".into(),
    });
    assert!(!saved.migrate_saved_encoder_defaults(&draft.document));
    assert_eq!(
        saved
            .installation
            .as_ref()
            .unwrap()
            .plan
            .hosts
            .iter()
            .find(|h| h.profile_id == ag_pid)
            .unwrap()
            .actions[7],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "archive-conversation".into(),
        })
    );

    saved
        .installation
        .as_mut()
        .unwrap()
        .plan
        .hosts
        .iter_mut()
        .find(|h| h.profile_id == ag_pid)
        .unwrap()
        .actions[7] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "focus-input".into(),
    });
    assert!(saved.migrate_saved_encoder_defaults(&draft.document));
    assert_eq!(
        saved
            .installation
            .as_ref()
            .unwrap()
            .plan
            .hosts
            .iter()
            .find(|h| h.profile_id == ag_pid)
            .unwrap()
            .actions[7],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "archive-conversation".into(),
        })
    );

    {
        let ag_host = saved
            .installation
            .as_mut()
            .unwrap()
            .plan
            .hosts
            .iter_mut()
            .find(|h| h.profile_id == ag_pid)
            .unwrap();
        ag_host.actions[16] = Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-scroll-up".into(),
        });
        ag_host.actions[18] = Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-scroll-down".into(),
        });
    }
    assert!(saved.migrate_saved_encoder_defaults(&draft.document));
    assert!(!saved.migrate_saved_encoder_defaults(&draft.document));
    {
        let ag_host = saved
            .installation
            .as_ref()
            .unwrap()
            .plan
            .hosts
            .iter()
            .find(|h| h.profile_id == ag_pid)
            .unwrap();
        assert_eq!(
            ag_host.actions[16],
            Some(ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "sidebar-group-by-status".into(),
            })
        );
        assert_eq!(
            ag_host.actions[18],
            Some(ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "sidebar-group-by-project".into(),
            })
        );
    }

    let scroll_up_action = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "ag-sidebar-scroll-up")
        .unwrap();
    draft
        .assign(
            &serde_json::json!(ag_pid),
            &serde_json::json!(ag_lid),
            16,
            scroll_up_action,
        )
        .unwrap();
    saved
        .installation
        .as_mut()
        .unwrap()
        .plan
        .hosts
        .iter_mut()
        .find(|h| h.profile_id == ag_pid)
        .unwrap()
        .actions[16] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-scroll-up".into(),
    });
    assert!(!saved.migrate_saved_encoder_defaults(&draft.document));
    assert_eq!(
        saved
            .installation
            .as_ref()
            .unwrap()
            .plan
            .hosts
            .iter()
            .find(|h| h.profile_id == ag_pid)
            .unwrap()
            .actions[16],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-scroll-up".into(),
        })
    );
}
