use super::*;
#[test]
fn upgrades_only_unchanged_legacy_agents_atomically() {
    for customized in [false, true] {
        let mut draft = Draft::default();
        let mut old_ids = Vec::new();
        for (name, assignments) in legacy_agent_specs() {
            let pid = draft.create_profile(name).unwrap();
            let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
            draft
                .set_control_settings(
                    &pid,
                    &lid,
                    crate::control_settings::ControlSettings {
                        joystick_mode: "logical_sectors".into(),
                        active_sectors: 4,
                        encoder_hold_action_id: None,
                    },
                )
                .unwrap();
            for (slot, id, name, category, detail, kind) in assignments {
                draft
                    .assign(
                        &json!(pid),
                        &json!(lid),
                        slot,
                        crate::draft::Action {
                            id: id.into(),
                            name: name.into(),
                            category: category.into(),
                            detail: detail.into(),
                            payload: serde_json::to_value(kind).unwrap(),
                        },
                    )
                    .unwrap();
            }
            old_ids.push(pid);
        }
        let ag = old_ids[0].clone();
        let lid = draft.document.editable.graph.profiles[&ag].layer_order[0].clone();
        if customized {
            let id = draft.document.editable.graph.layers[&lid]
                .controls
                .values()
                .find_map(|b| b.action_id.clone())
                .unwrap();
            draft
                .document
                .editable
                .graph
                .actions
                .get_mut(&id)
                .unwrap()
                .name = "My action".into();
        }
        let before = draft.document.editable.clone();
        let revision = draft.revision;
        let ids = install_agent_starter_profiles(&mut draft).unwrap();
        assert_eq!(&ids[..2], &old_ids);
        assert_eq!(draft.revision, revision + 1);
        let count = draft.document.editable.graph.layers[&lid]
            .controls
            .values()
            .filter(|b| b.action_id.is_some())
            .count();
        assert_eq!(
            count,
            if customized {
                legacy_agent_specs()[0].1.len()
            } else {
                20
            }
        );
        if customized {
            assert!(draft.document.editable.graph.layers[&lid] == before.graph.layers[&lid]);
        }
        let after = serde_json::to_value(&draft.document.editable).unwrap();
        install_agent_starter_profiles(&mut draft).unwrap();
        assert_eq!(
            serde_json::to_value(&draft.document.editable).unwrap(),
            after
        );
        draft.undo(false).unwrap();
        assert_eq!(
            serde_json::to_value(&draft.document.editable).unwrap(),
            serde_json::to_value(before).unwrap()
        );
    }
}

#[test]
fn upgrades_pre_dial_conversational_presets_while_preserving_customized_profiles() {
    let mut draft = Draft::default();
    let ids = install_agent_starter_profiles(&mut draft).unwrap();
    assert_eq!(ids.len(), 7);

    let native_name = "Codex";
    let pid = draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == native_name)
        .unwrap()
        .0
        .clone();
    let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
    assert!(
        draft.document.is_protected_oai_layer(&lid),
        "{native_name} default layer must be a protected KV_OAI_* layer"
    );

    let (_, legacy_specs) = agent_starter_specs();
    let pre_dial_dsh = legacy_specs
        .iter()
        .find(|(name, assignments)| {
            *name == "DeepSeek Coder (DSH)"
                && assignments.len() == 9
                && assignments.iter().any(|(slot, _, _, _, _, k)| {
                    *slot == 6
                        && matches!(
                            k,
                            ActionKind::AgentCommand { command, .. } if command == "push-to-talk"
                        )
                })
        })
        .expect("pre-dial 9-slot DSH legacy spec")
        .1
        .clone();
    for profile_name in ["DeepSeek Coder (DSH)"] {
        let pid = draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == profile_name)
            .unwrap()
            .0
            .clone();
        let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
        for slot in 0..20u32 {
            draft.unassign(&json!(pid), &json!(lid), slot).unwrap();
        }
        draft
            .set_control_settings(
                &pid,
                &lid,
                crate::control_settings::ControlSettings {
                    joystick_mode: "logical_sectors".into(),
                    active_sectors: 4,
                    encoder_hold_action_id: None,
                },
            )
            .unwrap();
        for (slot, id, name, category, detail, kind) in &pre_dial_dsh {
            draft
                .assign(
                    &json!(pid),
                    &json!(lid),
                    *slot,
                    crate::draft::Action {
                        id: (*id).into(),
                        name: (*name).into(),
                        category: (*category).into(),
                        detail: (*detail).into(),
                        payload: serde_json::to_value(kind).unwrap(),
                    },
                )
                .unwrap();
        }
    }

    let rex_pid = draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Rex")
        .unwrap()
        .0
        .clone();
    let rex_lid = draft.document.editable.graph.profiles[&rex_pid].layer_order[0].clone();
    let prompt_continue = crate::draft::actions()
        .into_iter()
        .find(|a| a.id == "prompt-continue")
        .unwrap();
    draft
        .assign(&json!(rex_pid), &json!(rex_lid), 16, prompt_continue)
        .unwrap();
    let rex_before = draft.document.editable.graph.layers[&rex_lid].clone();

    let upgraded_ids = install_agent_starter_profiles(&mut draft).unwrap();
    assert_eq!(
        upgraded_ids, ids,
        "Profile UUIDs must be preserved on upgrade"
    );

    for profile_name in ["Antigravity", "DeepSeek Coder (DSH)"] {
        let pid = draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == profile_name)
            .unwrap()
            .0
            .clone();
        assert!(
            crate::host_router::resolve_host_action(&draft.document, Some(&pid), "AG13", true)
                .is_some(),
            "{profile_name} AG13 dial action must be present after lossless upgrade"
        );
        assert!(
            crate::host_router::resolve_host_action(&draft.document, Some(&pid), "ENC_CLK", true)
                .is_some(),
            "{profile_name} ENC_CLK action must be present after lossless upgrade"
        );
    }

    assert!(
        draft.document.editable.graph.layers[&rex_lid] == rex_before,
        "User-customized Rex profile (with joystick prompt) must remain untouched"
    );
}

#[test]
fn shipped_rex_profile_routes_navigation_and_preserves_cursor() {
    let mut draft = Draft::default();
    let ids = install_agent_starter_profiles(&mut draft).unwrap();
    let profiles = &draft.document.editable.graph.profiles;
    let rex = ids.iter().find(|id| profiles[*id].name == "Rex").unwrap();
    assert_eq!(rex_starter_profile_id(&draft.document), Some(rex.as_str()));
    assert_eq!(
        draft.document.editable.source_refs.get(rex),
        Some(&json!({"kind": "starter-profile", "preset": "rex", "version": 1}))
    );
    assert!(ids.iter().all(|id| profiles[id].name != "Grok Bot"));
    assert!(ids.iter().all(|id| profiles[id].name != "Herdr"));
    assert!(ids.iter().any(|id| profiles[id].name == "Cursor"));
    for (binding, command) in [
        ("AG00", "history-back"),
        ("AG01", "history-forward"),
        ("AG02", "session-prev"),
        ("AG03", "tab-prev"),
        ("AG04", "tab-next"),
        ("AG05", "session-next"),
        ("AG06", "next-attention"),
        ("AG07", "approve-reserved"),
        ("AG08", "deny-reserved"),
        ("AG09", "new-agent"),
        ("AG11", "dictation-reserved"),
        ("AG12", "submit"),
        ("AG13", "scroll-up"),
        ("AG14", "scroll-down"),
        ("ENC_CLK", "scroll-to-bottom"),
        ("AG15", "history-back"),
        ("AG17", "history-forward"),
        ("AG18", "prompt:Continue"),
    ] {
        assert_eq!(
            crate::host_router::resolve_host_action(&draft.document, Some(rex), binding, true)
                .unwrap(),
            crate::host_router::ResolvedHostAction::AgentCommand {
                adapter: "rex".into(),
                command: command.into(),
            }
        );
    }
    assert!(crate::host_router::resolve_host_action_with_layout(
        &draft.document,
        Some(rex),
        "AG10",
        true,
        false,
        crate::host_router::BottomRowLayout::Split
    )
    .is_none());
}

fn install_shipped_herdr_starter(draft: &mut Draft, version: Option<u32>) -> (String, String) {
    let pid = draft.create_profile("Herdr").unwrap();
    let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
    draft
        .set_control_settings(
            &pid,
            &lid,
            crate::control_settings::ControlSettings {
                joystick_mode: "logical_sectors".into(),
                active_sectors: 4,
                encoder_hold_action_id: None,
            },
        )
        .unwrap();
    let include_joystick = version == Some(2);
    for (slot, id, name, category, detail, kind) in retired_herdr_starter_assignments() {
        if !include_joystick && slot >= 16 {
            continue;
        }
        draft
            .assign(
                &json!(pid),
                &json!(lid),
                slot,
                crate::draft::Action {
                    id: id.into(),
                    name: name.into(),
                    category: category.into(),
                    detail: detail.into(),
                    payload: serde_json::to_value(kind).unwrap(),
                },
            )
            .unwrap();
    }
    let source_ref = match version {
        Some(v) => json!({"kind": "starter-profile", "preset": "herdr", "version": v}),
        None => json!({"kind": "starter-profile", "preset": "herdr"}),
    };
    draft
        .mutate(|doc| {
            doc.editable.source_refs.insert(pid.clone(), source_ref);
            Ok(())
        })
        .unwrap();
    (pid, lid)
}

#[test]
fn unmodified_herdr_v2_migrates_in_place_to_rex_preserving_id_and_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let doc_path = dir.path().join("workbench.json");
    let mut store = crate::storage::DocumentStore::default();
    store.open(doc_path.clone()).unwrap();
    let mut herdr_pid = String::new();
    let mut herdr_lid = String::new();
    store
        .update(|draft| {
            let (pid, lid) = install_shipped_herdr_starter(draft, Some(2));
            herdr_pid = pid;
            herdr_lid = lid;
            Ok(())
        })
        .unwrap();
    store
        .set_host_active_profile(Some(herdr_pid.clone()))
        .unwrap();
    store
        .apply_routing_operation(crate::storage::routing::RoutingOperation::LockProfile {
            profile_id: Some(herdr_pid.clone()),
        })
        .unwrap();

    let mut ids = Vec::new();
    store
        .update(|draft| {
            ids = install_agent_starter_profiles(draft)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(ids.len(), 7);
    assert_eq!(
        rex_starter_profile_id(&store.draft.document),
        Some(herdr_pid.as_str())
    );
    assert_eq!(
        store.draft.document.editable.graph.profiles[&herdr_pid].name,
        "Rex"
    );
    assert_eq!(
        store.draft.document.editable.graph.profiles[&herdr_pid].layer_order,
        vec![herdr_lid]
    );
    assert_eq!(
        store.draft.document.editable.source_refs.get(&herdr_pid),
        Some(&json!({"kind": "starter-profile", "preset": "rex", "version": 1}))
    );
    assert_eq!(store.host_active_profile_id(), Some(herdr_pid.clone()));
    assert_eq!(store.locked_profile_id(), Some(herdr_pid.clone()));
    assert_eq!(
        crate::host_router::resolve_host_action(
            &store.draft.document,
            Some(&herdr_pid),
            "AG02",
            true
        ),
        Some(crate::host_router::ResolvedHostAction::AgentCommand {
            adapter: "rex".into(),
            command: "session-prev".into(),
        })
    );
    assert_eq!(
        crate::host_router::resolve_host_action(
            &store.draft.document,
            Some(&herdr_pid),
            "AG18",
            true
        ),
        Some(crate::host_router::ResolvedHostAction::AgentCommand {
            adapter: "rex".into(),
            command: "prompt:Continue".into(),
        })
    );

    let before = serde_json::to_value(&store.draft.document.editable).unwrap();
    let rev = store.draft.revision;
    let ids_again = install_agent_starter_profiles(&mut store.draft).unwrap();
    assert_eq!(ids_again, ids);
    assert_eq!(store.draft.revision, rev);
    assert_eq!(
        serde_json::to_value(&store.draft.document.editable).unwrap(),
        before
    );
}

#[test]
fn unmodified_herdr_v1_migrates_in_place_to_rex_with_joystick_slots() {
    let mut draft = Draft::default();
    let (herdr_pid, herdr_lid) = install_shipped_herdr_starter(&mut draft, None);

    let ids = install_agent_starter_profiles(&mut draft).unwrap();
    assert_eq!(ids.len(), 7);
    assert_eq!(
        rex_starter_profile_id(&draft.document),
        Some(herdr_pid.as_str())
    );
    assert_eq!(
        draft.document.editable.graph.profiles[&herdr_pid].name,
        "Rex"
    );
    assert_eq!(
        draft.document.editable.graph.profiles[&herdr_pid].layer_order,
        vec![herdr_lid]
    );
    assert_eq!(
        draft.document.editable.source_refs.get(&herdr_pid),
        Some(&json!({"kind": "starter-profile", "preset": "rex", "version": 1}))
    );
    for (binding, command) in [
        ("AG00", "history-back"),
        ("AG02", "session-prev"),
        ("AG05", "session-next"),
        ("AG15", "history-back"),
        ("AG17", "history-forward"),
        ("AG18", "prompt:Continue"),
    ] {
        assert_eq!(
            crate::host_router::resolve_host_action(
                &draft.document,
                Some(&herdr_pid),
                binding,
                true
            ),
            Some(crate::host_router::ResolvedHostAction::AgentCommand {
                adapter: "rex".into(),
                command: command.into(),
            })
        );
    }
}

#[test]
fn customized_herdr_starter_is_preserved_and_rex_is_installed_alongside() {
    for remove_joystick_on_v2 in [false, true] {
        let mut draft = Draft::default();
        let (herdr_pid, herdr_lid) = install_shipped_herdr_starter(&mut draft, Some(2));
        if remove_joystick_on_v2 {
            for slot in [16, 18, 19] {
                draft
                    .unassign(&json!(herdr_pid), &json!(herdr_lid), slot)
                    .unwrap();
            }
        } else {
            draft
                .assign(
                    &json!(herdr_pid),
                    &json!(herdr_lid),
                    0,
                    crate::draft::Action {
                        id: "custom-herdr-slot0".into(),
                        name: "自定义 Herdr 动作".into(),
                        category: "文本".into(),
                        detail: "保留".into(),
                        payload: json!({"type": "text", "text": "keep-custom-herdr"}),
                    },
                )
                .unwrap();
        }
        let herdr_layer_before = draft.document.editable.graph.layers[&herdr_lid].clone();

        let ids = install_agent_starter_profiles(&mut draft).unwrap();
        let rex_pid = rex_starter_profile_id(&draft.document)
            .expect("built-in Rex installed alongside customized Herdr")
            .to_owned();
        assert_ne!(rex_pid, herdr_pid);
        assert!(ids.contains(&rex_pid));
        assert_eq!(
            draft.document.editable.graph.profiles[&herdr_pid].name,
            "Herdr"
        );
        assert!(draft.document.editable.graph.layers[&herdr_lid] == herdr_layer_before);
        let before_second = serde_json::to_value(&draft.document.editable).unwrap();
        let ids_second = install_agent_starter_profiles(&mut draft).unwrap();
        assert_eq!(ids_second, ids);
        assert_eq!(
            serde_json::to_value(&draft.document.editable).unwrap(),
            before_second
        );
    }
}

fn install_canonical_legacy_herdr(draft: &mut Draft) -> (String, String) {
    let pid = draft.create_profile("Herdr").unwrap();
    let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
    draft
        .set_control_settings(
            &pid,
            &lid,
            crate::control_settings::ControlSettings {
                joystick_mode: "logical_sectors".into(),
                active_sectors: 4,
                encoder_hold_action_id: None,
            },
        )
        .unwrap();
    let (_, assignments) = retired_starter_specs()
        .into_iter()
        .find(|(name, _)| *name == "Herdr")
        .unwrap();
    for (slot, id, name, category, detail, kind) in assignments {
        draft
            .assign(
                &json!(pid),
                &json!(lid),
                slot,
                crate::draft::Action {
                    id: id.into(),
                    name: name.into(),
                    category: category.into(),
                    detail: detail.into(),
                    payload: serde_json::to_value(kind).unwrap(),
                },
            )
            .unwrap();
    }
    (pid, lid)
}

#[test]
fn rex_migrates_only_the_grokbot_default_in_place() {
    let mut draft = Draft::default();
    let (old_herdr, _) = install_canonical_legacy_herdr(&mut draft);
    let customized_herdr = draft.create_profile("Herdr").unwrap();
    let customized_layer =
        draft.document.editable.graph.profiles[&customized_herdr].layer_order[0].clone();
    draft
        .rename_layer(&customized_layer, "Custom layer")
        .unwrap();
    let install_grok = |draft: &mut Draft| {
        let profile = draft.create_profile("Grok Bot").unwrap();
        let layer = draft.document.editable.graph.profiles[&profile].layer_order[0].clone();
        draft
            .set_control_settings(
                &profile,
                &layer,
                crate::control_settings::ControlSettings {
                    joystick_mode: "mouse".into(),
                    active_sectors: 0,
                    encoder_hold_action_id: None,
                },
            )
            .unwrap();
        for (slot, id, name, category, detail, kind) in grokbot_starter_assignments() {
            draft
                .assign(
                    &json!(profile),
                    &json!(layer),
                    slot,
                    crate::draft::Action {
                        id: id.into(),
                        name: name.into(),
                        category: category.into(),
                        detail: detail.into(),
                        payload: serde_json::to_value(kind).unwrap(),
                    },
                )
                .unwrap();
        }
        (profile, layer)
    };
    let (default_id, layer_id) = install_grok(&mut draft);
    let (custom_id, custom_layer) = install_grok(&mut draft);
    draft.rename_layer(&custom_layer, "Custom").unwrap();
    let ids = install_agent_starter_profiles(&mut draft).unwrap();
    let doc = &draft.document;
    assert_eq!(ids.len(), 7);
    assert_eq!(rex_starter_profile_id(doc), Some(default_id.as_str()));
    assert_eq!(doc.editable.graph.profiles[&default_id].name, "Rex");
    assert_eq!(
        doc.editable.graph.profiles[&default_id].layer_order,
        [layer_id]
    );
    assert!(!doc.editable.graph.profiles.contains_key(&old_herdr));
    assert_eq!(
        doc.editable.graph.layers[&customized_layer].name,
        "Custom layer"
    );
    assert_eq!(doc.editable.graph.layers[&custom_layer].name, "Custom");
    assert_eq!(doc.editable.graph.profiles[&custom_id].name, "Grok Bot");
    assert_eq!(install_agent_starter_profiles(&mut draft).unwrap(), ids);

    let custom_herdr_pid = draft.create_profile("Herdr").unwrap();
    let custom_herdr_lid =
        draft.document.editable.graph.profiles[&custom_herdr_pid].layer_order[0].clone();
    draft
        .assign(
            &json!(custom_herdr_pid),
            &json!(custom_herdr_lid),
            0,
            crate::draft::Action {
                id: "custom-note".into(),
                name: "自定义文本".into(),
                category: "文本".into(),
                detail: "保留".into(),
                payload: json!({"type":"text","text":"keep-customized-herdr"}),
            },
        )
        .unwrap();
    assert!(!has_retired_unmodified_starter_profiles(&draft.document));
    install_agent_starter_profiles(&mut draft).unwrap();
    assert!(
        draft
            .document
            .editable
            .graph
            .profiles
            .contains_key(&custom_herdr_pid),
        "customized Herdr profile must be preserved"
    );
}

#[test]
fn customized_herdr_shortcut_or_layer_settings_is_preserved_not_retired() {
    let mut modified_key = Draft::default();
    let (pid, lid) = install_canonical_legacy_herdr(&mut modified_key);
    modified_key
        .assign(
            &json!(pid),
            &json!(lid),
            1,
            crate::draft::Action {
                id: "herdr-desktop".into(),
                name: "选择 Space / Tab".into(),
                category: "快捷键".into(),
                detail: "dev.herdr.app".into(),
                payload: json!({"type":"shortcut","key":"k","modifiers":["command"],"target":"dev.herdr.app"}),
            },
        )
        .unwrap();
    assert!(
        !has_retired_unmodified_starter_profiles(&modified_key.document),
        "Herdr profile with modified shortcut key targeting dev.herdr.app must not be retired"
    );
    install_agent_starter_profiles(&mut modified_key).unwrap();
    assert!(
        modified_key
            .document
            .editable
            .graph
            .profiles
            .contains_key(&pid),
        "Herdr profile with modified shortcut key must be preserved"
    );

    let mut swapped = Draft::default();
    let (swapped_pid, swapped_lid) = install_canonical_legacy_herdr(&mut swapped);
    swapped
        .assign(
            &json!(swapped_pid),
            &json!(swapped_lid),
            1,
            crate::draft::Action {
                id: "herdr-desktop".into(),
                name: "搜索命令".into(),
                category: "快捷键".into(),
                detail: "dev.herdr.app".into(),
                payload: json!({"type":"shortcut","key":"p","modifiers":["command","shift"],"target":"dev.herdr.app"}),
            },
        )
        .unwrap();
    swapped
        .assign(
            &json!(swapped_pid),
            &json!(swapped_lid),
            2,
            crate::draft::Action {
                id: "herdr-desktop".into(),
                name: "选择 Space / Tab".into(),
                category: "快捷键".into(),
                detail: "dev.herdr.app".into(),
                payload: json!({"type":"shortcut","key":"p","modifiers":["command"],"target":"dev.herdr.app"}),
            },
        )
        .unwrap();
    assert!(
        !has_retired_unmodified_starter_profiles(&swapped.document),
        "Herdr profile with rearranged bindings must not be retired"
    );
    install_agent_starter_profiles(&mut swapped).unwrap();
    assert!(
        swapped
            .document
            .editable
            .graph
            .profiles
            .contains_key(&swapped_pid),
        "Herdr profile with rearranged bindings must be preserved"
    );

    let mut custom_settings = Draft::default();
    let (settings_pid, settings_lid) = install_canonical_legacy_herdr(&mut custom_settings);
    custom_settings
        .set_control_settings(
            &settings_pid,
            &settings_lid,
            crate::control_settings::ControlSettings {
                joystick_mode: "scroll".into(),
                active_sectors: 0,
                encoder_hold_action_id: None,
            },
        )
        .unwrap();
    assert!(
        !has_retired_unmodified_starter_profiles(&custom_settings.document),
        "Herdr profile with customized control settings must not be retired"
    );
    install_agent_starter_profiles(&mut custom_settings).unwrap();
    assert!(
        custom_settings
            .document
            .editable
            .graph
            .profiles
            .contains_key(&settings_pid),
        "Herdr profile with customized control settings must be preserved"
    );
}

#[test]
fn antigravity_slot8_terminal_migrates_to_browser_losslessly_and_idempotently() {
    for customize_other_slot in [false, true] {
        let mut d = Draft::default();
        let ids = install_agent_starter_profiles(&mut d).unwrap();
        let ag_pid = ids
            .iter()
            .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
            .unwrap()
            .clone();
        let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

        d.assign(
            &json!(ag_pid),
            &json!(ag_lid),
            8,
            crate::draft::Action {
                id: "desktop-terminal".into(),
                name: "打开终端面板".into(),
                category: "Agent".into(),
                detail: "切换底部终端面板（Cmd+J 或原生控件）".into(),
                payload: json!({"type":"agent_command","adapter":"antigravity","command":"terminal"}),
            },
        )
        .unwrap();
        if customize_other_slot {
            d.assign(
                &json!(ag_pid),
                &json!(ag_lid),
                9,
                crate::draft::Action {
                    id: "custom-slot-9".into(),
                    name: "自定义键".into(),
                    category: "文本".into(),
                    detail: "保留".into(),
                    payload: json!({"type":"text","text":"keep-slot-9"}),
                },
            )
            .unwrap();
            assert!(antigravity_layer_needs_starter_slot_migration(
                &d.document,
                &ag_lid
            ));
        }

        let before_editable = d.document.editable.clone();
        let rev_before = d.revision;
        let upgraded_ids = install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(upgraded_ids, ids);
        assert_eq!(
            d.document.editable.graph.profiles[&ag_pid].layer_order,
            vec![ag_lid.clone()]
        );
        assert_eq!(d.revision, rev_before + 1);
        assert!(!antigravity_layer_needs_starter_slot_migration(
            &d.document,
            &ag_lid
        ));

        let layer = &d.document.editable.graph.layers[&ag_lid];
        let aid8 = layer
            .controls
            .values()
            .find(|b| b.logical_control == "logical-8")
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        let a8 = &d.document.editable.graph.actions[aid8];
        assert_eq!(a8.id, "desktop-browser");
        assert_eq!(a8.name, "打开内置浏览器");
        assert_eq!(a8.category, "Agent");
        assert_eq!(
            a8.detail,
            "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）"
        );
        assert_eq!(a8.payload["adapter"], "antigravity");
        assert_eq!(a8.payload["command"], "browser");

        if customize_other_slot {
            let aid9 = layer
                .controls
                .values()
                .find(|b| b.logical_control == "logical-9")
                .and_then(|b| b.action_id.as_ref())
                .unwrap();
            assert_eq!(d.document.editable.graph.actions[aid9].id, "custom-slot-9");
        }

        let after_editable = serde_json::to_value(&d.document.editable).unwrap();
        let rev_after = d.revision;
        install_agent_starter_profiles(&mut d).unwrap();
        assert_eq!(d.revision, rev_after);
        assert_eq!(
            serde_json::to_value(&d.document.editable).unwrap(),
            after_editable
        );

        d.undo(false).unwrap();
        assert_eq!(
            serde_json::to_value(&d.document.editable).unwrap(),
            serde_json::to_value(&before_editable).unwrap()
        );
    }
}

#[test]
fn antigravity_customized_slot8_is_preserved_untouched() {
    let mut d = Draft::default();
    let ids = install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        8,
        crate::draft::Action {
            id: "desktop-terminal".into(),
            name: "我的终端".into(),
            category: "Agent".into(),
            detail: "保留重命名".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"terminal"}),
        },
    )
    .unwrap();
    assert!(!antigravity_layer_needs_starter_slot_migration(
        &d.document,
        &ag_lid
    ));
    let before = serde_json::to_value(&d.document.editable).unwrap();
    install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(serde_json::to_value(&d.document.editable).unwrap(), before);

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        8,
        crate::draft::Action {
            id: "desktop-terminal".into(),
            name: "打开终端面板".into(),
            category: "Agent".into(),
            detail: "Codex 终端动作".into(),
            payload: json!({"type":"agent_command","adapter":"codex","command":"terminal"}),
        },
    )
    .unwrap();
    assert!(!antigravity_layer_needs_starter_slot_migration(
        &d.document,
        &ag_lid
    ));
    let before_codex = serde_json::to_value(&d.document.editable).unwrap();
    install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(
        serde_json::to_value(&d.document.editable).unwrap(),
        before_codex
    );

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        7,
        crate::draft::Action {
            id: "desktop-browser".into(),
            name: "打开内置浏览器".into(),
            category: "Agent".into(),
            detail: "旧槽位 7".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"browser"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        8,
        crate::draft::Action {
            id: "user-rebound-8".into(),
            name: "自定义槽位 8".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type":"text","text":"custom-8"}),
        },
    )
    .unwrap();
    assert!(antigravity_layer_needs_starter_slot_migration(
        &d.document,
        &ag_lid
    ));
    install_agent_starter_profiles(&mut d).unwrap();
    let layer = &d.document.editable.graph.layers[&ag_lid];
    let aid7 = layer
        .controls
        .values()
        .find(|b| b.logical_control == "logical-7")
        .and_then(|b| b.action_id.as_ref())
        .unwrap();
    let aid8 = layer
        .controls
        .values()
        .find(|b| b.logical_control == "logical-8")
        .and_then(|b| b.action_id.as_ref())
        .unwrap();
    assert_eq!(
        d.document.editable.graph.actions[aid7].id,
        "ag-copy-conversation-id"
    );
    assert_eq!(d.document.editable.graph.actions[aid8].id, "user-rebound-8");
    assert_eq!(d.document.editable.graph.actions[aid8].name, "自定义槽位 8");
}

#[test]
fn antigravity_shared_slot8_action_migrates_only_slot8_and_preserves_other_binding() {
    let mut d = Draft::default();
    let ids = install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        8,
        crate::draft::Action {
            id: "desktop-terminal".into(),
            name: "打开终端面板".into(),
            category: "Agent".into(),
            detail: "切换底部终端面板（Cmd+J 或原生控件）".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"terminal"}),
        },
    )
    .unwrap();
    let layer = &d.document.editable.graph.layers[&ag_lid];
    let aid8 = layer
        .controls
        .values()
        .find(|b| b.logical_control == "logical-8")
        .and_then(|b| b.action_id.as_ref())
        .unwrap()
        .clone();
    let bid9 = layer
        .controls
        .iter()
        .find(|(_, b)| b.logical_control == "logical-9")
        .map(|(bid, _)| bid.clone())
        .unwrap();
    d.bind_existing_action(&ag_pid, &ag_lid, &bid9, Some(&aid8))
        .unwrap();

    install_agent_starter_profiles(&mut d).unwrap();

    let layer = &d.document.editable.graph.layers[&ag_lid];
    let new_aid8 = layer
        .controls
        .values()
        .find(|b| b.logical_control == "logical-8")
        .and_then(|b| b.action_id.as_ref())
        .unwrap();
    let aid9 = layer
        .controls
        .values()
        .find(|b| b.logical_control == "logical-9")
        .and_then(|b| b.action_id.as_ref())
        .unwrap();
    assert_ne!(new_aid8, &aid8);
    assert_eq!(aid9, &aid8);
    assert_eq!(
        d.document.editable.graph.actions[new_aid8].id,
        "desktop-browser"
    );
    assert_eq!(
        d.document.editable.graph.actions[aid9].id,
        "desktop-terminal"
    );
}
