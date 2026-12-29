use super::*;

#[test]
fn antigravity_v160_migrates_back_to_session_top_six_and_side_panel_joystick_while_preserving_custom(
) {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    for slot in 0..6u32 {
        assert_eq!(
            mi_model::host_router::resolve_host_action(
                &d.document,
                Some(&ag_pid),
                &format!("AG{slot:02}"),
                true
            ),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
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
            mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), binding, true),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: cmd.into(),
            })
        );
    }
    let cs = d.document.editable.graph.layers[&ag_lid]
        .control_settings
        .as_ref()
        .unwrap();
    assert_eq!(cs.joystick_mode, "logical_sectors");
    assert_eq!(cs.active_sectors, 4);

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        0,
        mi_model::draft::Action {
            id: "agent-subagent".into(),
            name: "选择 Subagent".into(),
            category: "Agent".into(),
            detail: "legacy #160".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"subagent"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        1,
        mi_model::draft::Action {
            id: "host-mouse-click-left".into(),
            name: "鼠标左键点击".into(),
            category: "Agent".into(),
            detail: "legacy #160".into(),
            payload: json!({"type":"agent_command","adapter":"host","command":"mouse-click:left"}),
        },
    )
    .unwrap();
    for slot in 2..6u32 {
        d.unassign(&json!(ag_pid), &json!(ag_lid), slot).unwrap();
    }
    for slot in 16..20u32 {
        d.unassign(&json!(ag_pid), &json!(ag_lid), slot).unwrap();
    }
    d.set_control_settings(
        &ag_pid,
        &ag_lid,
        mi_model::control_settings::ControlSettings {
            joystick_mode: "mouse".into(),
            active_sectors: 0,
            encoder_hold_action_id: Some(
                d.document.editable.graph.layers[&ag_lid]
                    .control_settings
                    .as_ref()
                    .and_then(|c| c.encoder_hold_action_id.clone())
                    .unwrap(),
            ),
        },
    )
    .unwrap();

    preset::install_agent_starter_profiles(&mut d).unwrap();
    for slot in 0..6u32 {
        assert_eq!(
            mi_model::host_router::resolve_host_action(
                &d.document,
                Some(&ag_pid),
                &format!("AG{slot:02}"),
                true
            ),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG16", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "open-side-panel".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG18", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "close-side-panel".into(),
        })
    );

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        0,
        mi_model::draft::Action {
            id: "user-custom-ag00".into(),
            name: "我的槽位0".into(),
            category: "Agent".into(),
            detail: "保留".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"submit"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        17,
        mi_model::draft::Action {
            id: "user-custom-ag16".into(),
            name: "我的左推".into(),
            category: "Agent".into(),
            detail: "保留".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"scroll-up"}),
        },
    )
    .unwrap();

    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG00", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "submit".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG16", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "scroll-up".into(),
        })
    );

    let mut legacy_nav = Draft::default();
    preset::install_agent_starter_profiles(&mut legacy_nav).unwrap();
    let legacy_ag_pid = legacy_nav
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Antigravity")
        .unwrap()
        .0
        .clone();
    let legacy_ag_lid =
        legacy_nav.document.editable.graph.profiles[&legacy_ag_pid].layer_order[0].clone();
    legacy_nav
        .assign(
            &json!(legacy_ag_pid),
            &json!(legacy_ag_lid),
            12,
            mi_model::draft::Action {
                id: "user-custom-ag12".into(),
                name: "我的提交".into(),
                category: "Agent".into(),
                detail: "保留".into(),
                payload: json!({"type":"agent_command","adapter":"antigravity","command":"continue"}),
            },
        )
        .unwrap();
    legacy_nav
        .assign(
            &json!(legacy_ag_pid),
            &json!(legacy_ag_lid),
            17,
            mi_model::draft::Action {
                id: "desktop-nav-back".into(),
                name: "历史后退".into(),
                category: "快捷键".into(),
                detail: "com.google.antigravity".into(),
                payload: json!({"type":"shortcut","key":"[","modifiers":["command"],"target":"com.google.antigravity"}),
            },
        )
        .unwrap();
    legacy_nav
        .assign(
            &json!(legacy_ag_pid),
            &json!(legacy_ag_lid),
            19,
            mi_model::draft::Action {
                id: "desktop-nav-forward".into(),
                name: "历史前进".into(),
                category: "快捷键".into(),
                detail: "com.google.antigravity".into(),
                payload: json!({"type":"shortcut","key":"]","modifiers":["command"],"target":"com.google.antigravity"}),
            },
        )
        .unwrap();
    assert!(!preset::starter_profiles_up_to_date(&legacy_nav.document));
    preset::install_agent_starter_profiles(&mut legacy_nav).unwrap();
    assert_eq!(
        mi_model::host_router::resolve_host_action(
            &legacy_nav.document,
            Some(&legacy_ag_pid),
            "AG16",
            true
        ),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "open-side-panel".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(
            &legacy_nav.document,
            Some(&legacy_ag_pid),
            "AG18",
            true
        ),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "close-side-panel".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(
            &legacy_nav.document,
            Some(&legacy_ag_pid),
            "AG12",
            true
        ),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "continue".into(),
        })
    );

    let mut mouse_leftover = Draft::default();
    let ml_ids = preset::install_agent_starter_profiles(&mut mouse_leftover).unwrap();
    let ml_pid = ml_ids
        .iter()
        .find(|pid| mouse_leftover.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ml_lid = mouse_leftover.document.editable.graph.profiles[&ml_pid].layer_order[0].clone();
    mouse_leftover
        .set_control_settings(
            &ml_pid,
            &ml_lid,
            mi_model::control_settings::ControlSettings {
                joystick_mode: "mouse".into(),
                active_sectors: 0,
                encoder_hold_action_id: None,
            },
        )
        .unwrap();
    for (slot, id, cmd) in [
        (16, "agent-model-picker-prev", "model-picker-prev"),
        (17, "agent-model-picker-next", "model-picker-next"),
        (
            18,
            "agent-model-picker-effort-left",
            "model-picker-effort-left",
        ),
        (
            19,
            "agent-model-picker-effort-right",
            "model-picker-effort-right",
        ),
    ] {
        mouse_leftover
            .assign(
                &json!(ml_pid),
                &json!(ml_lid),
                slot,
                mi_model::draft::Action {
                    id: id.into(),
                    name: id.into(),
                    category: "Agent".into(),
                    detail: id.into(),
                    payload: json!({"type":"agent_command","adapter":"host","command":cmd}),
                },
            )
            .unwrap();
    }
    assert!(!preset::starter_profiles_up_to_date(
        &mouse_leftover.document
    ));
    preset::install_agent_starter_profiles(&mut mouse_leftover).unwrap();
    let ml_cs = mouse_leftover.document.editable.graph.layers[&ml_lid]
        .control_settings
        .as_ref()
        .unwrap();
    assert_eq!(ml_cs.joystick_mode, "logical_sectors");
    assert_eq!(ml_cs.active_sectors, 4);
    assert_eq!(
        mi_model::host_router::resolve_host_action(
            &mouse_leftover.document,
            Some(&ml_pid),
            "AG16",
            true
        ),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "open-side-panel".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(
            &mouse_leftover.document,
            Some(&ml_pid),
            "AG18",
            true
        ),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "close-side-panel".into(),
        })
    );

    mouse_leftover
        .set_control_settings(
            &ml_pid,
            &ml_lid,
            mi_model::control_settings::ControlSettings {
                joystick_mode: "mouse".into(),
                active_sectors: 0,
                encoder_hold_action_id: None,
            },
        )
        .unwrap();
    mouse_leftover
        .assign(
            &json!(ml_pid),
            &json!(ml_lid),
            17,
            mi_model::draft::Action {
                id: "host-mouse-move-left".into(),
                name: "鼠标左移".into(),
                category: "鼠标".into(),
                detail: "左移".into(),
                payload: json!({"type":"agent_command","adapter":"host","command":"mouse-move:left"}),
            },
        )
        .unwrap();
    assert!(preset::starter_profiles_up_to_date(
        &mouse_leftover.document
    ));
    let before = mouse_leftover.document.editable.clone();
    preset::install_agent_starter_profiles(&mut mouse_leftover).unwrap();
    assert!(mouse_leftover.document.editable == before);
}

#[test]
fn antigravity_archive_slot7_and_sidebar_scroll_joystick_migrate_in_place_preserving_custom_and_other_agents(
) {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG07", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "copy-conversation-id".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );

    let codex_pid = ids
        .iter()
        .find(|pid| {
            d.document.editable.graph.profiles[*pid].name == preset::LOCAL_CODEX_PROFILE_NAME
        })
        .unwrap()
        .clone();
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&codex_pid), "AG07", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "copy-deeplink".into(),
        })
    );
    let dsh_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "DeepSeek Coder (DSH)")
        .unwrap()
        .clone();
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&dsh_pid), "AG07", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "browser".into(),
        })
    );

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        7,
        mi_model::draft::Action {
            id: "desktop-input".into(),
            name: "聚焦当前输入框".into(),
            category: "Agent".into(),
            detail: "com.google.antigravity".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"focus-input"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        16,
        mi_model::draft::Action {
            id: "desktop-scroll-up".into(),
            name: "向上滚动对话".into(),
            category: "Agent".into(),
            detail: "legacy".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"scroll-up"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        18,
        mi_model::draft::Action {
            id: "desktop-scroll-down".into(),
            name: "向下滚动对话".into(),
            category: "Agent".into(),
            detail: "legacy".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"scroll-down"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        17,
        mi_model::draft::Action {
            id: "custom-stick-left".into(),
            name: "自定义左摇杆".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type":"text","text":"keep-left"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG07", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "copy-conversation-id".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert!(matches!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG16", true),
        Some(mi_model::host_router::ResolvedHostAction::PasteText { text, .. })
            if text == "keep-left"
    ));
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        7,
        mi_model::draft::Action {
            id: "custom-slot7".into(),
            name: "我的槽位7".into(),
            category: "Agent".into(),
            detail: "保留".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"focus-input"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        16,
        mi_model::draft::Action {
            id: "custom-slot16".into(),
            name: "我的上推".into(),
            category: "Agent".into(),
            detail: "保留".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"scroll-up"}),
        },
    )
    .unwrap();
    let rev_before = d.revision;
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(d.revision, rev_before);
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG07", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "focus-input".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "scroll-up".into(),
        })
    );
}

#[test]
fn antigravity_copy_conversation_id_and_archive_are_verified_catalog_actions() {
    let catalog = mi_model::draft::actions();
    for (id, expected_cmd, expected_en_name) in [
        (
            "ag-copy-conversation-id",
            "copy-conversation-id",
            "Copy Conversation ID",
        ),
        (
            "ag-archive-conversation",
            "archive-conversation",
            "Archive Current Conversation",
        ),
    ] {
        let action = catalog
            .iter()
            .find(|a| a.id == id)
            .unwrap_or_else(|| panic!("missing built-in action {id}"));
        action.validate().unwrap();
        assert_eq!(action.payload["adapter"], "antigravity");
        assert_eq!(action.payload["command"], expected_cmd);
        let cap = mi_model::action_library::capability(action, false);
        assert!(cap.host_required, "{id} must require host");
        assert!(
            cap.execution_available,
            "{id} must be verified desktop action"
        );
        let en = mi_model::i18n::localize_action(action, mi_model::ResolvedLocale::En);
        assert_eq!(en.name, expected_en_name);
        assert!(!en.summary.is_empty());
    }
}

#[test]
fn antigravity_pre_v2_archive_slot7_migrates_once_and_post_v2_manual_archive_is_preserved() {
    let archive_action = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "ag-archive-conversation")
        .expect("archive action in catalog");

    for customize_other_slot in [false, true] {
        let mut d = Draft::default();
        let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
        let ag_pid = ids
            .iter()
            .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
            .unwrap()
            .clone();
        let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

        assert_eq!(
            d.document.editable.source_refs.get(&ag_pid),
            Some(&json!({
                "kind": "starter-profile",
                "preset": "antigravity",
                "version": preset::ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK,
            }))
        );

        d.assign(&json!(ag_pid), &json!(ag_lid), 7, archive_action.clone())
            .unwrap();
        if customize_other_slot {
            d.assign(
                &json!(ag_pid),
                &json!(ag_lid),
                9,
                mi_model::draft::Action {
                    id: "custom-slot9".into(),
                    name: "自定义槽位9".into(),
                    category: "文本".into(),
                    detail: "保留".into(),
                    payload: json!({"type":"text","text":"keep-slot9"}),
                },
            )
            .unwrap();
        }
        d.mutate(|doc| {
            doc.editable.source_refs.remove(&ag_pid);
            Ok(())
        })
        .unwrap();

        assert!(!preset::starter_profiles_up_to_date(&d.document));

        let rev_before = d.revision;
        preset::install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(d.revision, rev_before + 1);
        assert!(preset::starter_profiles_up_to_date(&d.document));
        assert_eq!(
            mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG07", true),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "copy-conversation-id".into(),
            })
        );
        assert_eq!(
            d.document.editable.source_refs.get(&ag_pid),
            Some(&json!({
                "kind": "starter-profile",
                "preset": "antigravity",
                "version": preset::ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK,
            }))
        );
        if customize_other_slot {
            assert!(matches!(
                mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG09", true),
                Some(mi_model::host_router::ResolvedHostAction::PasteText { text, .. })
                    if text == "keep-slot9"
            ));
        }

        let rev_after_migrate = d.revision;
        preset::install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(d.revision, rev_after_migrate);

        d.assign(&json!(ag_pid), &json!(ag_lid), 7, archive_action.clone())
            .unwrap();
        assert!(preset::starter_profiles_up_to_date(&d.document));
        let rev_after_rebind = d.revision;
        preset::install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(d.revision, rev_after_rebind);
        assert_eq!(
            mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG07", true),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "archive-conversation".into(),
            })
        );
    }
}

#[test]
fn antigravity_sidebar_grouping_and_sidebar_scroll_are_verified_catalog_actions() {
    let catalog = mi_model::draft::actions();
    for (id, expected_cmd, expected_en_name, expected_en_short) in [
        (
            "ag-sidebar-group-by-status",
            "sidebar-group-by-status",
            "Antigravity · Group Sidebar by Status",
            "By Status",
        ),
        (
            "ag-sidebar-group-by-project",
            "sidebar-group-by-project",
            "Antigravity · Group Sidebar by Project",
            "By Project",
        ),
        (
            "ag-sidebar-scroll-up",
            "sidebar-scroll-up",
            "Previous Sidebar Conversation",
            "Prev Sidebar",
        ),
        (
            "ag-sidebar-scroll-down",
            "sidebar-scroll-down",
            "Next Sidebar Conversation",
            "Next Sidebar",
        ),
    ] {
        let action = catalog
            .iter()
            .find(|a| a.id == id)
            .unwrap_or_else(|| panic!("missing built-in action {id}"));
        action.validate().unwrap();
        assert_eq!(action.payload["adapter"], "antigravity");
        assert_eq!(action.payload["command"], expected_cmd);
        let cap = mi_model::action_library::capability(action, false);
        assert!(cap.host_required, "{id} must require host");
        assert!(
            cap.execution_available,
            "{id} must be verified desktop action"
        );
        let en = mi_model::i18n::localize_action(action, mi_model::ResolvedLocale::En);
        assert_eq!(en.name, expected_en_name);
        assert_eq!(en.short_label, expected_en_short);
        assert!(!en.summary.is_empty());
    }
}

#[test]
fn antigravity_v2_sidebar_scroll_joystick_migrates_once_and_preserves_v3_rebinds_and_custom_slots()
{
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
    let archive_action = catalog
        .iter()
        .find(|a| a.id == "ag-archive-conversation")
        .unwrap()
        .clone();

    let v2_source = json!({
        "kind": "starter-profile",
        "preset": "antigravity",
        "version": preset::ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7,
    });
    let v3_source = json!({
        "kind": "starter-profile",
        "preset": "antigravity",
        "version": preset::ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK,
    });

    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    d.assign(&json!(ag_pid), &json!(ag_lid), 16, scroll_up.clone())
        .unwrap();
    d.assign(&json!(ag_pid), &json!(ag_lid), 18, scroll_down.clone())
        .unwrap();
    d.mutate(|doc| {
        doc.editable
            .source_refs
            .insert(ag_pid.clone(), v2_source.clone());
        Ok(())
    })
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    let rev_before = d.revision;
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(d.revision, rev_before + 1);
    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        d.document.editable.source_refs.get(&ag_pid),
        Some(&v3_source)
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );

    let rev_after_migrate = d.revision;
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(d.revision, rev_after_migrate);

    d.assign(&json!(ag_pid), &json!(ag_lid), 16, scroll_up.clone())
        .unwrap();
    d.assign(&json!(ag_pid), &json!(ag_lid), 18, scroll_down.clone())
        .unwrap();
    assert!(preset::starter_profiles_up_to_date(&d.document));
    let rev_after_rebind = d.revision;
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(d.revision, rev_after_rebind);
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-scroll-up".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-scroll-down".into(),
        })
    );

    let custom_shortcut = Action {
        id: "custom-slot-16-shortcut".into(),
        name: "自定义上推快捷键".into(),
        category: "快捷键".into(),
        detail: "保留".into(),
        payload: json!({
            "type": "shortcut",
            "key": "k",
            "modifiers": ["command"],
            "target": "com.google.antigravity"
        }),
    };
    d.assign(&json!(ag_pid), &json!(ag_lid), 16, custom_shortcut.clone())
        .unwrap();
    d.assign(&json!(ag_pid), &json!(ag_lid), 18, scroll_down.clone())
        .unwrap();
    d.mutate(|doc| {
        doc.editable
            .source_refs
            .insert(ag_pid.clone(), v2_source.clone());
        Ok(())
    })
    .unwrap();
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(
        d.document.editable.source_refs.get(&ag_pid),
        Some(&v3_source)
    );
    assert!(matches!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::Shortcut { key, .. }) if key == "k"
    ));
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );

    let custom_down = Action {
        id: "custom-slot-18-text".into(),
        name: "自定义下推文本".into(),
        category: "文本".into(),
        detail: "保留".into(),
        payload: json!({"type": "text", "text": "keep-slot18"}),
    };
    d.assign(&json!(ag_pid), &json!(ag_lid), 16, custom_shortcut)
        .unwrap();
    d.assign(&json!(ag_pid), &json!(ag_lid), 18, custom_down)
        .unwrap();
    d.mutate(|doc| {
        doc.editable.source_refs.insert(ag_pid.clone(), v2_source);
        Ok(())
    })
    .unwrap();
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(
        d.document.editable.source_refs.get(&ag_pid),
        Some(&v3_source)
    );
    assert!(matches!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::Shortcut { key, .. }) if key == "k"
    ));
    assert!(matches!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::PasteText { text, .. })
            if text == "keep-slot18"
    ));

    d.assign(&json!(ag_pid), &json!(ag_lid), 7, archive_action)
        .unwrap();
    d.assign(&json!(ag_pid), &json!(ag_lid), 16, scroll_up)
        .unwrap();
    d.assign(&json!(ag_pid), &json!(ag_lid), 18, scroll_down)
        .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        9,
        Action {
            id: "custom-slot9".into(),
            name: "自定义槽位9".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type": "text", "text": "keep-slot9"}),
        },
    )
    .unwrap();
    d.mutate(|doc| {
        doc.editable.source_refs.remove(&ag_pid);
        Ok(())
    })
    .unwrap();
    let rev_before_combined = d.revision;
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(d.revision, rev_before_combined + 1);
    assert_eq!(
        d.document.editable.source_refs.get(&ag_pid),
        Some(&v3_source)
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG07", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "copy-conversation-id".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-status".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "sidebar-group-by-project".into(),
        })
    );
    assert!(matches!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG09", true),
        Some(mi_model::host_router::ResolvedHostAction::PasteText { text, .. })
            if text == "keep-slot9"
    ));
}
