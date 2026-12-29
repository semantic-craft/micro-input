use super::*;

#[test]
fn codex_copy_deeplink_focus_input_and_host_insert_are_verified_catalog_actions() {
    let catalog = mi_model::draft::actions();
    for (id, expected_adapter, expected_cmd, expected_en_name) in [
        (
            "codex-copy-deeplink",
            "codex",
            "copy-deeplink",
            "Copy Thread Deeplink",
        ),
        (
            "codex-focus-input",
            "codex",
            "focus-input",
            "Codex · Focus Current Input",
        ),
        (
            "host-insert-codex-deeplink",
            "host",
            "insert-codex-deeplink",
            "Insert Codex Thread Deeplink",
        ),
    ] {
        let action = catalog
            .iter()
            .find(|a| a.id == id)
            .unwrap_or_else(|| panic!("missing built-in action {id}"));
        action.validate().unwrap();
        assert_eq!(action.payload["adapter"], expected_adapter);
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
fn codex_pre_v1_focus_input_slot7_migrates_once_and_preserves_custom_and_rebind() {
    let focus_input_catalog = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "codex-focus-input")
        .expect("codex-focus-input in catalog");
    let legacy_focus_input = Action {
        id: "desktop-input".into(),
        name: "聚焦当前输入框".into(),
        category: "Agent".into(),
        detail: "com.openai.codex".into(),
        payload: json!({"type":"agent_command","adapter":"codex","command":"focus-input"}),
    };
    let v1_source = json!({
        "kind": "starter-profile",
        "preset": "codex",
        "version": preset::CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7,
        "joystick_version": 1,
    });

    for customize_other_slot in [false, true] {
        let mut d = Draft::default();
        let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
        let (codex_pid, codex_lid) = local_codex_ids(&d);
        let native_pid = ids
            .iter()
            .find(|pid| d.document.editable.graph.profiles[*pid].name == "Codex")
            .unwrap()
            .clone();
        let native_lid = d.document.editable.graph.profiles[&native_pid].layer_order[0].clone();
        let native_before =
            serde_json::to_value(&d.document.editable.graph.layers[&native_lid]).unwrap();

        assert_eq!(
            d.document.editable.source_refs.get(&codex_pid),
            Some(&v1_source)
        );

        d.assign(
            &json!(codex_pid),
            &json!(codex_lid),
            7,
            legacy_focus_input.clone(),
        )
        .unwrap();
        if customize_other_slot {
            d.assign(
                &json!(codex_pid),
                &json!(codex_lid),
                8,
                Action {
                    id: "custom-codex-slot8".into(),
                    name: "自定义槽位8".into(),
                    category: "文本".into(),
                    detail: "保留".into(),
                    payload: json!({"type":"text","text":"keep-codex-slot8"}),
                },
            )
            .unwrap();
        }
        d.mutate(|doc| {
            doc.editable.source_refs.remove(&codex_pid);
            Ok(())
        })
        .unwrap();

        assert!(!preset::starter_profiles_up_to_date(&d.document));
        let rev_before = d.revision;
        preset::install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(d.revision, rev_before + 1);
        assert!(preset::starter_profiles_up_to_date(&d.document));
        assert_eq!(
            d.document.editable.source_refs.get(&codex_pid),
            Some(&v1_source)
        );
        assert_eq!(
            mi_model::host_router::resolve_host_action(&d.document, Some(&codex_pid), "AG07", true),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: "copy-deeplink".into(),
            })
        );
        if customize_other_slot {
            assert!(matches!(
                mi_model::host_router::resolve_host_action(
                    &d.document,
                    Some(&codex_pid),
                    "AG08",
                    true
                ),
                Some(mi_model::host_router::ResolvedHostAction::PasteText { text, .. })
                    if text == "keep-codex-slot8"
            ));
        }
        assert_eq!(
            serde_json::to_value(&d.document.editable.graph.layers[&native_lid]).unwrap(),
            native_before
        );

        // Idempotency on second pass
        let rev_after_migrate = d.revision;
        preset::install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(d.revision, rev_after_migrate);

        // Post-migration manual rebind back to codex-focus-input is preserved
        d.assign(
            &json!(codex_pid),
            &json!(codex_lid),
            7,
            focus_input_catalog.clone(),
        )
        .unwrap();
        assert!(preset::starter_profiles_up_to_date(&d.document));
        let rev_after_rebind = d.revision;
        preset::install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(d.revision, rev_after_rebind);
        assert_eq!(
            mi_model::host_router::resolve_host_action(&d.document, Some(&codex_pid), "AG07", true),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: "focus-input".into(),
            })
        );
    }

    // Customized AG07 on pre-v1 profile is never overwritten
    let mut custom_slot7 = Draft::default();
    preset::install_agent_starter_profiles(&mut custom_slot7).unwrap();
    let (codex_pid, codex_lid) = local_codex_ids(&custom_slot7);
    custom_slot7
        .assign(
            &json!(codex_pid),
            &json!(codex_lid),
            7,
            Action {
                id: "my-slot7".into(),
                name: "我的槽位7".into(),
                category: "文本".into(),
                detail: "保留".into(),
                payload: json!({"type":"text","text":"custom-slot7"}),
            },
        )
        .unwrap();
    custom_slot7
        .mutate(|doc| {
            doc.editable.source_refs.remove(&codex_pid);
            Ok(())
        })
        .unwrap();
    assert!(preset::starter_profiles_up_to_date(&custom_slot7.document));
    let before = custom_slot7.document.editable.clone();
    preset::install_agent_starter_profiles(&mut custom_slot7).unwrap();
    assert!(custom_slot7.document.editable == before);

    // AppliedSixLayerPlan::migrate_starter_defaults mirrors Codex slot 7 update
    let mut fresh = Draft::default();
    preset::install_agent_starter_profiles(&mut fresh).unwrap();
    let (codex_pid, _) = local_codex_ids(&fresh);
    let mut plan = mi_model::apply::AppliedSixLayerPlan {
        desired: mi_model::board_layers::BoardLayerPlan::default(),
        bottom_row_layout: mi_model::host_router::BottomRowLayout::Split,
        hosts: vec![mi_model::apply::AppliedHostLayer {
            profile_id: codex_pid.clone(),
            adapter: "codex".into(),
            actions: std::array::from_fn(|slot| {
                if slot == 7 {
                    Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                        adapter: "codex".into(),
                        command: "focus-input".into(),
                    })
                } else {
                    None
                }
            }),
            encoder_hold_action: None,
            joystick_mode: Some("MOUSE".into()),
        }],
        codex_joystick_mode: Some("MOUSE".into()),
    };
    assert!(plan.migrate_starter_defaults(&fresh.document));
    assert_eq!(
        plan.hosts[0].actions[7],
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "copy-deeplink".into(),
        })
    );
    assert!(!plan.migrate_starter_defaults(&fresh.document));
}

#[test]
fn host_insert_codex_deeplink_preserves_host_adapter_across_all_profiles() {
    use mi_model::host_router::{
        compile_profile_slots, BottomRowLayout, CanonicalAgent, ResolvedHostAction,
        UnsupportedActionPolicy,
    };

    let insert_action = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "host-insert-codex-deeplink")
        .expect("host-insert-codex-deeplink in catalog");
    let mut draft = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut draft).unwrap();

    for (profile_name, target) in [
        ("Antigravity", Some(CanonicalAgent::Antigravity)),
        ("Cursor", Some(CanonicalAgent::Cursor)),
        (
            preset::LOCAL_CODEX_PROFILE_NAME,
            Some(CanonicalAgent::Codex),
        ),
        (
            "DeepSeek Coder (DSH)",
            Some(CanonicalAgent::DeepseekHarness),
        ),
        ("其他软件", Some(CanonicalAgent::OtherApps)),
        ("其他软件", None),
    ] {
        let pid = ids
            .iter()
            .find(|id| draft.document.editable.graph.profiles[*id].name == profile_name)
            .unwrap_or_else(|| panic!("missing profile {profile_name}"))
            .clone();
        let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
        draft
            .assign(&json!(pid), &json!(lid), 7, insert_action.clone())
            .unwrap();

        let compiled = compile_profile_slots(
            &draft.document,
            Some(&pid),
            target,
            false,
            BottomRowLayout::Split,
            UnsupportedActionPolicy::BestEffort,
        )
        .unwrap();
        assert_eq!(
            compiled.actions[7],
            Some(ResolvedHostAction::AgentCommand {
                adapter: "host".into(),
                command: "insert-codex-deeplink".into(),
            }),
            "profile={profile_name} target={target:?} must keep adapter == host"
        );
    }
}

#[test]
fn local_codex_starter_installs_four_way_joystick_and_migrates_legacy_mouse_preserving_customizations(
) {
    let mut d = Draft::default();
    preset::install_agent_starter_profiles(&mut d).unwrap();
    let (codex_pid, codex_lid) = local_codex_ids(&d);
    let cs = d.document.editable.graph.layers[&codex_lid]
        .control_settings
        .as_ref()
        .expect("Codex · Micro Input control_settings");
    assert_eq!(cs.joystick_mode, "logical_sectors");
    assert_eq!(cs.active_sectors, 4);

    for (binding, expected_cmd) in [
        ("AG15", "sidebar-activity-view"),
        ("AG16", "open-side-panel"),
        ("AG17", "sidebar-project-view"),
        ("AG18", "close-side-panel"),
    ] {
        assert_eq!(
            mi_model::host_router::resolve_host_action(
                &d.document,
                Some(&codex_pid),
                binding,
                true
            ),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: expected_cmd.into(),
            }),
            "binding {binding}"
        );
    }
    assert!(preset::starter_profiles_up_to_date(&d.document));

    // Simulate pre-v1 Codex · Micro Input with mouse joystick and a user-customized slot 7:
    // joystick slots 16..=19 must upgrade once while preserving custom slot 7.
    let existing_hold = d.document.editable.graph.layers[&codex_lid]
        .control_settings
        .as_ref()
        .and_then(|c| c.encoder_hold_action_id.as_ref())
        .and_then(|aid| d.document.editable.graph.actions.get(aid))
        .cloned();
    for slot in 16..=19u32 {
        d.unassign(&json!(codex_pid), &json!(codex_lid), slot)
            .unwrap();
    }
    d.set_control_settings(
        &codex_pid,
        &codex_lid,
        mi_model::control_settings::ControlSettings {
            joystick_mode: "mouse".into(),
            active_sectors: 0,
            encoder_hold_action_id: None,
        },
    )
    .unwrap();
    if let Some(hold) = existing_hold.clone() {
        d.assign_encoder_hold(&json!(codex_pid), &json!(codex_lid), hold)
            .unwrap();
    }
    d.assign(
        &json!(codex_pid),
        &json!(codex_lid),
        7,
        Action {
            id: "custom-codex-slot7".into(),
            name: "自定义槽位7".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type": "text", "text": "keep-codex-7"}),
        },
    )
    .unwrap();
    d.mutate(|doc| {
        doc.editable.source_refs.insert(
            codex_pid.clone(),
            json!({
                "kind": "starter-profile",
                "preset": "codex",
                "version": 1,
            }),
        );
        Ok(())
    })
    .unwrap();
    assert!(!preset::starter_profiles_up_to_date(&d.document));

    let rev_before = d.revision;
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert!(d.revision > rev_before);
    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        d.document.editable.source_refs.get(&codex_pid),
        Some(&json!({
            "kind": "starter-profile",
            "preset": "codex",
            "version": 1,
            "joystick_version": 1,
        }))
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&codex_pid), "AG15", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "sidebar-activity-view".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&codex_pid), "AG17", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "sidebar-project-view".into(),
        })
    );
    assert!(matches!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&codex_pid), "AG07", true),
        Some(mi_model::host_router::ResolvedHostAction::PasteText { text, .. })
            if text == "keep-codex-7"
    ));

    // If the user subsequently switches Codex · Micro Input back to mouse mode after v1 stamp,
    // their explicit choice must be preserved untouched.
    for slot in 16..=19u32 {
        d.unassign(&json!(codex_pid), &json!(codex_lid), slot)
            .unwrap();
    }
    d.set_control_settings(
        &codex_pid,
        &codex_lid,
        mi_model::control_settings::ControlSettings {
            joystick_mode: "mouse".into(),
            active_sectors: 0,
            encoder_hold_action_id: None,
        },
    )
    .unwrap();
    if let Some(hold) = existing_hold {
        d.assign_encoder_hold(&json!(codex_pid), &json!(codex_lid), hold)
            .unwrap();
    }
    assert!(preset::starter_profiles_up_to_date(&d.document));
    let rev_user_mouse = d.revision;
    preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(d.revision, rev_user_mouse);
    assert_eq!(
        d.document.editable.graph.layers[&codex_lid]
            .control_settings
            .as_ref()
            .unwrap()
            .joystick_mode,
        "mouse"
    );
}
