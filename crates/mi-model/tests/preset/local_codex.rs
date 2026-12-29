use super::*;

#[test]
fn local_codex_top_six_route_to_session_open_slots_and_migrate_v2_subagent_starter() {
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    let mut draft = Draft::default();
    preset::install_agent_starter_profiles(&mut draft).unwrap();
    let (pid, lid) = local_codex_ids(&draft);
    let layer = &draft.document.editable.graph.layers[&lid];
    let cs = layer.control_settings.as_ref().unwrap();
    assert_eq!(cs.joystick_mode, "logical_sectors");
    assert_eq!(cs.active_sectors, 4);
    for slot in 0..6u32 {
        assert_eq!(
            resolve_host_action(&draft.document, Some(&pid), &format!("AG{slot:02}"), true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
        let binding = layer
            .controls
            .values()
            .find(|b| b.logical_control == format!("logical-{slot}"))
            .unwrap();
        let action = &draft.document.editable.graph.actions[binding.action_id.as_ref().unwrap()];
        assert_eq!(action.id, format!("slot-open-{slot}"));
        assert_eq!(action.name, format!("会话 {}", slot + 1));
        assert_eq!(action.category, "Codex 会话");
        assert_eq!(action.detail, "切换并回读对应状态的 Codex 会话");
    }
    for (slot, expected_id) in [
        (16u32, "codex-sidebar-activity-view"),
        (17u32, "codex-open-side-panel"),
        (18u32, "codex-sidebar-project-view"),
        (19u32, "codex-close-side-panel"),
    ] {
        let binding = layer
            .controls
            .values()
            .find(|b| b.logical_control == format!("logical-{slot}"))
            .unwrap();
        let action = &draft.document.editable.graph.actions[binding.action_id.as_ref().unwrap()];
        assert_eq!(action.id, expected_id);
    }
    assert!(preset::starter_profiles_up_to_date(&draft.document));

    let mut legacy_v2 = v2_subagent_local_codex_starter();
    let (v2_pid, _) = local_codex_ids(&legacy_v2);
    let dsh_pid = legacy_v2
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, profile)| profile.name == "DeepSeek Coder (DSH)")
        .unwrap()
        .0
        .clone();
    assert!(!preset::starter_profiles_up_to_date(&legacy_v2.document));
    preset::install_agent_starter_profiles(&mut legacy_v2).unwrap();
    assert!(preset::starter_profiles_up_to_date(&legacy_v2.document));
    for slot in 0..6u32 {
        assert_eq!(
            resolve_host_action(
                &legacy_v2.document,
                Some(&v2_pid),
                &format!("AG{slot:02}"),
                true
            ),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }
    assert_eq!(
        resolve_host_action(&legacy_v2.document, Some(&dsh_pid), "AG00", true),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "subagent".into(),
        })
    );
    assert_eq!(
        resolve_host_action(&legacy_v2.document, Some(&dsh_pid), "AG01", true),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "mouse-click:left".into(),
        })
    );
    for slot in 2..6u32 {
        assert_eq!(
            resolve_host_action(
                &legacy_v2.document,
                Some(&dsh_pid),
                &format!("AG{slot:02}"),
                true
            ),
            None
        );
    }
}

#[test]
fn local_codex_bottom_seven_route_to_distinct_commands() {
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    let mut draft = Draft::default();
    preset::install_agent_starter_profiles(&mut draft).unwrap();
    let (pid, lid) = local_codex_ids(&draft);
    for (slot, command) in [
        (6, "live-voice"),
        (7, "copy-deeplink"),
        (8, "side-chat"),
        (9, "cycle-workspace-layout"),
        (10, "new-chat"),
        (11, "toggle-dictation"),
        (12, "submit"),
    ] {
        assert_eq!(
            resolve_host_action(&draft.document, Some(&pid), &format!("AG{slot:02}"), true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: command.into(),
            })
        );
        let layer = &draft.document.editable.graph.layers[&lid];
        let binding = layer
            .controls
            .values()
            .find(|binding| binding.logical_control == format!("logical-{slot}"))
            .unwrap();
        let action = &draft.document.editable.graph.actions[binding.action_id.as_ref().unwrap()];
        assert!(
            mi_model::action_library::capability(action, false).execution_available,
            "{command}"
        );
        if slot == 8 {
            assert_eq!(action.id, "desktop-side-chat");
            assert_eq!(action.name, "打开 Side Chat");
            assert_eq!(action.detail, "打开 Codex Side Chat 侧栏（Option+Cmd+S）");
        }
        if slot == 9 {
            assert_eq!(action.id, "desktop-workspace-layout");
            assert_eq!(action.name, "内置浏览器 · 布局");
            assert_eq!(action.detail, "切换内置浏览器与工作区布局（Cmd+Shift+B）");
        }
        if slot == 10 {
            assert_eq!(action.id, "desktop-new");
            assert_eq!(action.name, "新建聊天");
            assert_eq!(action.detail, "在当前项目中新建对话（Cmd+N）");
        }
        if slot == 11 {
            assert_eq!(action.name, "点击听写");
            assert_eq!(action.detail, "按一次开始听写，再按一次停止");
        }
    }
}

#[test]
fn unchanged_local_codex_starters_migrate_top_six_and_bottom_seven_preserving_native_profile() {
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    for mut draft in [
        r27_new_tab_local_codex_starter(),
        v2_subagent_local_codex_starter(),
        r26_local_codex_starter(),
        r25_local_codex_starter(),
        previous_local_codex_starter(),
    ] {
        let (pid, _) = local_codex_ids(&draft);
        assert!(!preset::starter_profiles_up_to_date(&draft.document));
        let native_pid = draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == "Codex")
            .unwrap()
            .0
            .clone();
        let native_lid = draft.document.editable.graph.profiles[&native_pid].layer_order[0].clone();
        let native_before =
            serde_json::to_value(&draft.document.editable.graph.layers[&native_lid]).unwrap();
        let before = draft.document.editable.clone();
        preset::install_agent_starter_profiles(&mut draft).unwrap();
        assert!(draft.document.editable != before);
        for slot in 0..6u32 {
            assert_eq!(
                resolve_host_action(&draft.document, Some(&pid), &format!("AG{slot:02}"), true),
                Some(ResolvedHostAction::AgentCommand {
                    adapter: "four-app".into(),
                    command: format!("slot-open:{slot}"),
                })
            );
        }
        assert_eq!(
            serde_json::to_value(&draft.document.editable.graph.layers[&native_lid]).unwrap(),
            native_before
        );
        for (slot, command) in [
            (6, "live-voice"),
            (7, "copy-deeplink"),
            (8, "side-chat"),
            (9, "cycle-workspace-layout"),
            (10, "new-chat"),
            (11, "toggle-dictation"),
            (12, "submit"),
        ] {
            assert_eq!(
                resolve_host_action(&draft.document, Some(&pid), &format!("AG{slot:02}"), true),
                Some(ResolvedHostAction::AgentCommand {
                    adapter: "codex".into(),
                    command: command.into()
                })
            );
        }
        assert!(preset::starter_profiles_up_to_date(&draft.document));
        let migrated = draft.document.editable.clone();
        preset::install_agent_starter_profiles(&mut draft).unwrap();
        assert!(draft.document.editable == migrated);
        draft.undo(false).unwrap();
        assert!(draft.document.editable == before);
    }
}

#[test]
fn customized_local_codex_assignments_are_never_migrated() {
    for mut draft in [
        r27_new_tab_local_codex_starter(),
        v2_subagent_local_codex_starter(),
        r26_local_codex_starter(),
        r25_local_codex_starter(),
        previous_local_codex_starter(),
    ] {
        for slot in [0, 3, 6, 7, 8, 9] {
            let mut copy = draft.clone();
            let (pid, lid) = local_codex_ids(&copy);
            copy.assign(&json!(pid), &json!(lid), slot, Action {
                id: "my-shortcut".into(), name: "我的动作".into(), category: "快捷键".into(), detail: "custom".into(),
                payload: json!({"type": "shortcut", "key": "X", "modifiers": ["command"], "target": "com.openai.codex"}),
            }).unwrap();
            let before = copy.document.editable.clone();
            assert!(preset::starter_profiles_up_to_date(&copy.document));
            preset::install_agent_starter_profiles(&mut copy).unwrap();
            assert!(copy.document.editable == before, "customized slot {slot}");
        }
        let _ = &mut draft;
    }
}

#[test]
fn local_codex_migration_preserves_customized_profile_structure_and_action_metadata() {
    for customization in [
        "layer-name",
        "extra-layer",
        "joystick-mode",
        "sector-count",
        "lighting",
        "action-id",
        "action-name",
        "action-category",
        "action-detail",
    ] {
        let mut draft = previous_local_codex_starter();
        let (pid, lid) = local_codex_ids(&draft);
        match customization {
            "layer-name" => draft.rename_layer(&lid, "我的层").unwrap(),
            "extra-layer" => {
                draft.create_layer(&pid, "第二层").unwrap();
            }
            "joystick-mode" | "sector-count" => draft
                .set_control_settings(
                    &pid,
                    &lid,
                    mi_model::control_settings::ControlSettings {
                        joystick_mode: if customization == "joystick-mode" {
                            "source"
                        } else {
                            "logical_sectors"
                        }
                        .into(),
                        active_sectors: if customization == "sector-count" {
                            8
                        } else {
                            4
                        },
                        encoder_hold_action_id: None,
                    },
                )
                .unwrap(),
            _ => draft
                .mutate(|doc| {
                    let layer = doc.editable.graph.layers.get_mut(&lid).unwrap();
                    if customization == "lighting" {
                        layer.lighting = Some(mi_model::lighting::Lighting {
                            backlight: json!({"mode":"off"}),
                            underglow: json!({"mode":"off"}),
                        });
                    } else {
                        let aid = layer
                            .controls
                            .values()
                            .find(|b| b.logical_control == "logical-6")
                            .unwrap()
                            .action_id
                            .clone()
                            .unwrap();
                        let action = doc.editable.graph.actions.get_mut(&aid).unwrap();
                        match customization {
                            "action-id" => action.id = "my-dictation".into(),
                            "action-name" => action.name = "我的听写".into(),
                            "action-category" => action.category = "我的分类".into(),
                            "action-detail" => action.detail = "我的说明".into(),
                            _ => unreachable!(),
                        }
                    }
                    Ok(())
                })
                .unwrap(),
        }
        assert!(
            preset::starter_profiles_up_to_date(&draft.document),
            "{customization}"
        );
        let before = draft.document.editable.clone();
        preset::install_agent_starter_profiles(&mut draft).unwrap();
        assert!(draft.document.editable == before, "{customization}");
    }
}
