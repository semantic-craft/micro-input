use mi_model::{
    document::new_id,
    draft::{Action, Draft},
    preset,
    storage::DocumentStore,
    Source,
};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs};

fn local_codex_ids(draft: &Draft) -> (String, String) {
    let (pid, profile) = draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, profile)| profile.name == preset::LOCAL_CODEX_PROFILE_NAME)
        .unwrap();
    (pid.clone(), profile.layer_order[0].clone())
}

fn r26_local_codex_starter() -> Draft {
    let mut draft = Draft::default();
    preset::install_agent_starter_profiles(&mut draft).unwrap();
    let (pid, lid) = local_codex_ids(&draft);
    for slot in 0..=5 {
        draft.unassign(&json!(pid), &json!(lid), slot).unwrap();
    }
    for slot in 0..=5 {
        draft
            .assign(
                &json!(pid),
                &json!(lid),
                slot,
                Action {
                    id: format!("slot-open-{slot}"),
                    name: format!("会话 {}", slot + 1),
                    category: "Codex 会话".into(),
                    detail: "切换并回读对应状态的 Codex 会话".into(),
                    payload: json!({
                        "type": "agent_command",
                        "adapter": "four-app",
                        "command": format!("slot-open:{slot}")
                    }),
                },
            )
            .unwrap();
    }
    for slot in [7, 8, 9, 10] {
        draft.unassign(&json!(pid), &json!(lid), slot).unwrap();
    }
    for (slot, id, name, detail, command) in [
        (
            7,
            "desktop-input",
            "聚焦当前输入框",
            "com.openai.codex",
            "focus-input",
        ),
        (
            8,
            "desktop-terminal",
            "显示 / 隐藏终端",
            "显示或隐藏终端（Ctrl+`）",
            "terminal",
        ),
        (
            9,
            "desktop-workspace-layout",
            "轮换工作区布局",
            "轮换完整视图、分屏与隐藏标签页（Cmd+Shift+B）",
            "cycle-workspace-layout",
        ),
        (
            10,
            "desktop-new",
            "新建聊天",
            "新建聊天（Cmd+N）",
            "new-chat",
        ),
    ] {
        draft
            .assign(
                &json!(pid),
                &json!(lid),
                slot,
                Action {
                    id: id.into(),
                    name: name.into(),
                    category: "Agent".into(),
                    detail: detail.into(),
                    payload: json!({"type": "agent_command", "adapter": "codex", "command": command}),
                },
            )
            .unwrap();
    }
    draft
}

fn r25_local_codex_starter() -> Draft {
    let mut draft = r26_local_codex_starter();
    let (pid, lid) = local_codex_ids(&draft);
    for slot in 0..=5 {
        draft.unassign(&json!(pid), &json!(lid), slot).unwrap();
    }
    for (slot, id, name, detail, payload) in [
        (
            0,
            "desktop-open",
            "打开 / 聚焦应用",
            "com.openai.codex",
            json!({"type": "open_app", "bundle_id": "com.openai.codex"}),
        ),
        (
            1,
            "desktop-input",
            "聚焦当前输入框",
            "com.openai.codex",
            json!({"type": "agent_command", "adapter": "codex", "command": "focus-input"}),
        ),
        (
            2,
            "desktop-search",
            "搜索任务",
            "com.openai.codex",
            json!({"type": "agent_command", "adapter": "codex", "command": "search"}),
        ),
        (
            4,
            "desktop-model",
            "选择模型",
            "目标应用的原生控件；未提供时明确提示",
            json!({"type": "shortcut", "key": "M", "modifiers": ["control", "shift"], "target": "com.openai.codex"}),
        ),
        (
            5,
            "desktop-effort",
            "调整思考力度",
            "目标应用的原生控件；未提供时明确提示",
            json!({"type": "shortcut", "key": "M", "modifiers": ["control", "shift"], "target": "com.openai.codex"}),
        ),
    ] {
        let category = if slot == 0 { "应用" } else { "Agent" };
        draft
            .assign(
                &json!(pid),
                &json!(lid),
                slot,
                Action {
                    id: id.into(),
                    name: name.into(),
                    category: category.into(),
                    detail: detail.into(),
                    payload,
                },
            )
            .unwrap();
    }
    draft
}

fn previous_local_codex_starter() -> Draft {
    let mut draft = r25_local_codex_starter();
    let (pid, lid) = local_codex_ids(&draft);
    for slot in 6..=12 {
        draft.unassign(&json!(pid), &json!(lid), slot).unwrap();
    }
    for (slot, id, name, payload) in [
        (
            6,
            "desktop-dictation",
            "按住说话 · 松开停止",
            json!({
                "type": "agent_command", "adapter": "codex", "command": "push-to-talk"
            }),
        ),
        (
            7,
            "desktop-browser",
            "打开内置浏览器",
            json!({
                "type": "shortcut", "key": "T", "modifiers": ["command"], "target": "com.openai.codex"
            }),
        ),
        (
            8,
            "desktop-terminal",
            "打开终端面板",
            json!({
                "type": "shortcut", "key": "`", "modifiers": ["control"], "target": "com.openai.codex"
            }),
        ),
    ] {
        draft
            .assign(
                &json!(pid),
                &json!(lid),
                slot,
                Action {
                    id: id.into(),
                    name: name.into(),
                    category: "Agent".into(),
                    detail: "目标应用的原生控件；未提供时明确提示".into(),
                    payload,
                },
            )
            .unwrap();
    }
    draft
}

fn r27_new_tab_local_codex_starter() -> Draft {
    let mut draft = Draft::default();
    preset::install_agent_starter_profiles(&mut draft).unwrap();
    let (pid, lid) = local_codex_ids(&draft);
    draft.unassign(&json!(pid), &json!(lid), 7).unwrap();
    draft
        .assign(
            &json!(pid),
            &json!(lid),
            7,
            Action {
                id: "desktop-input".into(),
                name: "聚焦当前输入框".into(),
                category: "Agent".into(),
                detail: "com.openai.codex".into(),
                payload: json!({"type": "agent_command", "adapter": "codex", "command": "focus-input"}),
            },
        )
        .unwrap();
    draft.unassign(&json!(pid), &json!(lid), 8).unwrap();
    draft
        .assign(
            &json!(pid),
            &json!(lid),
            8,
            Action {
                id: "desktop-new-tab".into(),
                name: "新建标签页".into(),
                category: "Agent".into(),
                detail: "在当前窗口新建标签页（Cmd+T）".into(),
                payload: json!({"type": "agent_command", "adapter": "codex", "command": "new-tab"}),
            },
        )
        .unwrap();
    draft
}

fn v2_subagent_local_codex_starter() -> Draft {
    let mut draft = r27_new_tab_local_codex_starter();
    let (pid, lid) = local_codex_ids(&draft);
    for slot in 0..=5u32 {
        draft.unassign(&json!(pid), &json!(lid), slot).unwrap();
    }
    draft
        .assign(
            &json!(pid),
            &json!(lid),
            0,
            Action {
                id: "agent-subagent".into(),
                name: "选择 Subagent".into(),
                category: "Agent".into(),
                detail:
                    "打开当前目标 Agent 的子智能体（Subagent）选择弹层，支持旋钮上下选择并短按打开"
                        .into(),
                payload: json!({"type": "agent_command", "adapter": "host", "command": "subagent"}),
            },
        )
        .unwrap();
    draft
        .assign(
            &json!(pid),
            &json!(lid),
            1,
            Action {
                id: "host-mouse-click-left".into(),
                name: "鼠标左键点击".into(),
                category: "鼠标控制".into(),
                detail: "在当前光标位置发送左键按下与抬起（CGEvent）".into(),
                payload: json!({"type": "agent_command", "adapter": "host", "command": "mouse-click:left"}),
            },
        )
        .unwrap();
    draft
}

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

fn fixture() -> Draft {
    let mut d = Draft::default();
    let p = d.config.profiles[0].id.clone();
    let l = d.config.profiles[0].layers[0].id.clone();
    let macro_id = new_id();
    let multi_id = new_id();
    let tool_id = new_id();
    let g = &mut d.document.editable.graph;
    let macro_action = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "local-macro")
        .unwrap();
    let tool = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "session")
        .unwrap();
    g.actions.insert(macro_id.clone(), macro_action);
    g.actions.insert(tool_id.clone(), tool);
    g.actions.insert(multi_id.clone(),Action {id:"local-multi".into(), name:"共享四分支".into(),category:"Multi".into(),detail:"本地".into(), payload:json!({"type":"local_multi","multi":{"format_version":1,"term_ms":250,"tap":{"type":"macro","action_id":macro_id},"hold":{"type":"action","action_id":tool_id},"double_tap":{"type":"macro","action_id":macro_id},"tap_hold":null}})});
    let layer = g.layers.get_mut(l.as_str().unwrap()).unwrap();
    for slot in [0, 1] {
        layer
            .controls
            .get_mut(&layer.control_order[slot])
            .unwrap()
            .action_id = Some(multi_id.clone());
    }
    d.document.origin["config"]["raw"]["future_metadata"] =
        json!({"counter":u64::MAX,"color":"未知"});
    d.document.baseline = Some(json!({"private_device_fact":"historical-only"}));
    d.document.validate().unwrap();
    let mut d = Draft::from_document(d.document, 2, false).unwrap();
    d.assign(&p, &l, 2, mi_model::draft::actions()[0].clone())
        .unwrap();
    d
}
fn ids(d: &Draft) -> BTreeSet<String> {
    let g = &d.document.editable.graph;
    g.profiles
        .keys()
        .chain(g.layers.keys())
        .chain(g.actions.keys())
        .cloned()
        .chain(g.layers.values().flat_map(|l| l.controls.keys().cloned()))
        .collect()
}
#[test]
fn round_trip_remaps_shared_multi_macro_and_tool_references_preserving_raw_and_metadata() {
    let d = fixture();
    let exported = preset::export(&d, None, None).unwrap();
    let imported = preset::import(&exported).unwrap();
    imported.document.validate().unwrap();
    assert!(ids(&d).is_disjoint(&ids(&imported)));
    assert_ne!(d.document_id, imported.document_id);
    assert!(imported.document.baseline.is_none());
    assert!(matches!(imported.config.source, Source::LocalDraft));
    assert_eq!(
        imported.document.origin["imported_baseline"],
        d.document.baseline.clone().unwrap()
    );
    assert_eq!(
        imported.document.origin["config"],
        d.document.origin["config"]
    );
    let p = &imported.document.editable.graph.profile_order[0];
    let g = &imported.document.editable.graph;
    let l = &g.layers[&g.profiles[p].layer_order[0]];
    let first = l.controls[&l.control_order[0]].action_id.as_ref().unwrap();
    assert_eq!(
        Some(first),
        l.controls[&l.control_order[1]].action_id.as_ref()
    );
    let m = mi_model::multi::local_multi(&g.actions[first]).unwrap();
    assert_eq!(
        m.tap.as_ref().unwrap().id(),
        m.double_tap.as_ref().unwrap().id()
    );
    assert_eq!(
        g.actions[m.tap.unwrap().id()].payload["type"],
        "local_macro"
    );
    assert_eq!(g.actions[m.hold.unwrap().id()].payload["adapter"], "dsh");
    assert_eq!(imported.revision, 0);
    assert!(!imported.can_undo);
    let twice = preset::import(&preset::export(&imported, None, None).unwrap()).unwrap();
    assert_eq!(twice.config.raw, imported.config.raw);
}
#[test]
fn scoped_exports_keep_transitive_dependencies_and_only_selected_editable_nodes() {
    let mut d = fixture();
    let unused = new_id();
    d.document
        .editable
        .graph
        .actions
        .insert(unused.clone(), mi_model::draft::actions()[3].clone());
    let p = d.document.editable.graph.profile_order[0].clone();
    let l = d.document.editable.graph.profiles[&p].layer_order[0].clone();
    for layer in [None, Some(l.as_str())] {
        let text = preset::export(&d, Some(&p), layer).unwrap();
        let parsed = preset::parse(&text).unwrap();
        assert!(parsed.document["graph"]["actions"].get(&unused).is_none());
        let i = preset::import(&text).unwrap();
        assert_eq!(i.document.editable.graph.profiles.len(), 1);
        assert_eq!(
            i.document.editable.graph.layers.len(),
            if layer.is_some() { 1 } else { 2 }
        );
        assert_eq!(i.document.editable.graph.actions.len(), 4);
        assert_eq!(i.document.origin["config"], d.document.origin["config"]);
    }
    assert!(preset::export(&d, None, Some(&l)).is_err());
}
#[test]
fn invalid_versions_unknown_fields_and_dangling_references_are_rejected() {
    let text = preset::export(&fixture(), None, None).unwrap();
    let raw: Value = serde_json::from_str(&text).unwrap();
    let mut bad = raw.clone();
    bad["version"] = json!(2);
    assert!(preset::import(&bad.to_string()).is_err());
    let mut bad = raw.clone();
    bad["document"]["future"] = json!("keep me");
    assert!(preset::import(&bad.to_string()).is_err());
    let mut bad = raw.clone();
    bad["document"]["graph"]["actions"] = json!({});
    assert!(preset::import(&bad.to_string()).is_err());
    assert!(preset::import(&" ".repeat(preset::LIMIT + 1)).is_err());
    assert!(preset::import("{broken").is_err());
}
#[test]
fn import_is_independent_persistent_and_conflicts_preserve_existing_selection() {
    let dir = std::env::temp_dir().join(format!("mi-preset-{}", new_id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("workbench.json");
    fs::write(&path, serde_json::to_vec(&fixture().document).unwrap()).unwrap();
    let original = fs::read(&path).unwrap();
    let mut store = DocumentStore::default();
    store.open(path.clone()).unwrap();
    let mut stale = DocumentStore::default();
    stale.open(path.clone()).unwrap();
    let text = preset::starter().unwrap();
    assert_eq!(preset::parse(&text).unwrap().name, "Coding 起步");
    store.import_preset(&text).unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    let current = store.draft.document_id.clone();
    let mut reopened = DocumentStore::default();
    reopened.open(path.clone()).unwrap();
    assert_eq!(reopened.draft.document_id, current);
    assert_eq!(reopened.draft.config.profiles[0].name, "Coding 起步");
    let selection = fs::read(path.with_extension("active.json")).unwrap();
    assert!(stale.import_preset(&text).is_err());
    assert!(store.import_preset("{}").is_err());
    assert_eq!(
        fs::read(path.with_extension("active.json")).unwrap(),
        selection
    );
    assert_eq!(store.draft.document_id, current);
    store.import_preset(&text).unwrap();
    assert_ne!(store.draft.document_id, current);
    assert_eq!(store.draft.config.profiles[0].name, "Coding 起步");
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn source_archive_is_not_duplicated_on_import() {
    let mut d = Draft::default();
    d.document.origin["config"]["raw"]["large_unknown"] = json!("x".repeat(2_200_000));
    let text = preset::export(&d, None, None).unwrap();
    let imported = preset::import(&text).unwrap();
    let saved = serde_json::to_vec_pretty(&imported.document).unwrap();
    assert!(saved.len() <= preset::LIMIT);
    assert_eq!(
        imported.document.origin["config"],
        d.document.origin["config"]
    );
    assert!(imported.document.origin["imported_origin"]
        .get("config")
        .is_none());
}

#[test]
fn starter_contains_only_original_local_content() {
    let d = preset::import(&preset::starter().unwrap()).unwrap();
    assert_eq!(d.document.editable.graph.actions.len(), 2);
    let config = &d.document.origin["config"];
    assert_eq!(config["macros"], json!([]));
    assert_eq!(config["multi_actions"], json!([]));
    assert_eq!(config["warnings"], json!([]));
    assert_eq!(config["read_at"], 0);
    assert!(config["firmware"].is_null());
    assert!(config["smart_actions"].is_null());
}

#[test]
fn agent_presets_and_paseo_actions_round_trip_across_all_export_scopes() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(ids.len(), 7);

    let ag_pid = ids[0].clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();
    d.set_control_settings(
        &ag_pid,
        &ag_lid,
        mi_model::control_settings::ControlSettings {
            joystick_mode: "logical_sectors".into(),
            active_sectors: 4,
            encoder_hold_action_id: None,
        },
    )
    .unwrap();
    let catalog = mi_model::draft::actions();
    let find_cat = |id: &str| catalog.iter().find(|a| a.id == id).unwrap().clone();
    for (slot, action_id) in [
        (9, "navigate-back"),
        (10, "navigate-forward"),
        (12, "agent-submit"),
        (16, "prompt-continue"),
        (17, "prompt-test"),
        (18, "prompt-review"),
        (19, "prompt-summary"),
    ] {
        d.assign(&json!(ag_pid), &json!(ag_lid), slot, find_cat(action_id))
            .unwrap();
    }

    let doc_text = preset::export(&d, None, None).unwrap();
    let doc_imported = preset::import(&doc_text).unwrap();
    assert_eq!(doc_imported.config.profiles.len(), 7);
    let imported_ag_pid = doc_imported
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Antigravity")
        .unwrap()
        .0
        .clone();
    for (binding, expected) in [
        (
            "AG13",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "model-picker-prev".into(),
            },
        ),
        (
            "AG14",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "model-picker-next".into(),
            },
        ),
        (
            "ENC_CLK",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "search".into(),
            },
        ),
        (
            "AG09",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "navigation".into(),
                command: "back".into(),
            },
        ),
        (
            "AG10",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "navigation".into(),
                command: "forward".into(),
            },
        ),
        (
            "AG12",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "submit".into(),
            },
        ),
        (
            "AG15",
            mi_model::host_router::ResolvedHostAction::PasteText {
                text: "Continue".into(),
                target_bundle_id: Some("com.google.antigravity".into()),
                adapter: Some("antigravity".into()),
                no_newline: true,
                submit: false,
            },
        ),
    ] {
        assert_eq!(
            mi_model::host_router::resolve_host_action(
                &doc_imported.document,
                Some(&imported_ag_pid),
                binding,
                true
            ),
            Some(expected),
            "Imported {binding} must preserve exact Paseo/Agent routing semantics"
        );
    }

    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(
            &doc_imported.document,
            Some(&imported_ag_pid),
            true,
        ),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );

    for scope_layer in [None, Some(ag_lid.as_str())] {
        let scoped_text = preset::export(&d, Some(&ag_pid), scope_layer).unwrap();
        let scoped_imported = preset::import(&scoped_text).unwrap();
        assert_eq!(scoped_imported.config.profiles.len(), 1);
        assert_eq!(scoped_imported.config.profiles[0].name, "Antigravity");
        let pid = &scoped_imported.document.editable.graph.profile_order[0];
        assert!(mi_model::host_router::resolve_host_action(
            &scoped_imported.document,
            Some(pid),
            "AG15",
            true
        )
        .is_some());
        assert_eq!(
            mi_model::host_router::resolve_encoder_hold_action(
                &scoped_imported.document,
                Some(pid),
                true,
            ),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "search".into(),
            })
        );
    }
}

#[test]
fn antigravity_legacy_bottom_row_dictation_upgrades_to_focus_input_and_push_to_talk() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        7,
        mi_model::draft::Action {
            id: "desktop-browser".into(),
            name: "打开内置浏览器".into(),
            category: "Agent".into(),
            detail: "呼出 Antigravity 内置预览浏览器".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"browser"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        10,
        mi_model::draft::Action {
            id: "desktop-dictation".into(),
            name: "按住说话 · 松开停止".into(),
            category: "Agent".into(),
            detail: "2U 宽键按住启动听写".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"push-to-talk"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        11,
        mi_model::draft::Action {
            id: "desktop-dictation-r".into(),
            name: "按住说话 · 松开停止".into(),
            category: "Agent".into(),
            detail: "2U 宽键按住启动听写".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"push-to-talk"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        9,
        mi_model::draft::Action {
            id: "custom-user-key".into(),
            name: "用户自定义键".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type":"text","text":"keep-me"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));

    let layer = &d.document.editable.graph.layers[&ag_lid];
    let action_for = |slot: &str| {
        let aid = layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        &d.document.editable.graph.actions[aid]
    };
    let a7 = action_for("logical-7");
    assert_eq!(a7.id, "ag-copy-conversation-id");
    assert_eq!(a7.name, "复制当前会话 ID");
    assert_eq!(a7.payload["command"], "copy-conversation-id");

    let a10 = action_for("logical-10");
    assert_eq!(a10.id, "desktop-new-project-chat");
    assert_eq!(a10.name, "在项目中新建会话");
    assert_eq!(a10.payload["command"], "new-conversation-in-project");

    let a11 = action_for("logical-11");
    assert_eq!(a11.id, "desktop-dictation");
    assert_eq!(a11.name, "按住说话 · 松开停止");
    assert_eq!(a11.payload["command"], "push-to-talk");

    let a12 = action_for("logical-12");
    assert_eq!(a12.id, "desktop-submit");
    assert_eq!(a12.name, "发送消息（先停听写）");
    assert_eq!(a12.payload["command"], "submit");

    let a9 = action_for("logical-9");
    assert_eq!(a9.id, "custom-user-key");
}

#[test]
fn antigravity_slot_9_unmodified_split_right_migrates_to_side_question_and_is_idempotent() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        9,
        mi_model::draft::Action {
            id: "desktop-split".into(),
            name: "快速向右分栏".into(),
            category: "Agent".into(),
            detail: "将当前会话向右分栏（Cmd+D）".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"split-right"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        0,
        mi_model::draft::Action {
            id: "custom-slot-0".into(),
            name: "自定义槽位0".into(),
            category: "自定义".into(),
            detail: "保持不变".into(),
            payload: json!({"type":"text","text":"custom-0"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));

    let action_for = |draft: &Draft, slot: &str| {
        let layer = &draft.document.editable.graph.layers[&ag_lid];
        let aid = layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        draft.document.editable.graph.actions[aid].clone()
    };

    let a9 = action_for(&d, "logical-9");
    assert_eq!(a9.id, "desktop-side-question");
    assert_eq!(a9.name, "打开 Side Question");
    assert_eq!(a9.payload["command"], "side-question");

    let a0 = action_for(&d, "logical-0");
    assert_eq!(a0.id, "custom-slot-0");

    preset::install_agent_starter_profiles(&mut d).unwrap();
    let a9_again = action_for(&d, "logical-9");
    assert_eq!(a9_again.id, "desktop-side-question");
    assert_eq!(a9_again.name, "打开 Side Question");
    let a0_again = action_for(&d, "logical-0");
    assert_eq!(a0_again.id, "custom-slot-0");

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        9,
        mi_model::draft::Action {
            id: "user-assigned-slot-9".into(),
            name: "用户按键9".into(),
            category: "自定义".into(),
            detail: "用户自定义".into(),
            payload: json!({"type":"text","text":"custom-9"}),
        },
    )
    .unwrap();
    preset::install_agent_starter_profiles(&mut d).unwrap();
    let a9_custom = action_for(&d, "logical-9");
    assert_eq!(a9_custom.id, "user-assigned-slot-9");
}

#[test]
fn saved_plan_upgrades_only_unmodified_encoder_defaults_once() {
    use mi_model::{
        apply::AppliedSixLayerPlan,
        board_layers::BoardLayerPlan,
        host_router::{BottomRowLayout, ResolvedHostAction},
    };

    let mut draft = Draft::default();
    assert!(!preset::starter_profiles_up_to_date(&draft.document));
    preset::install_agent_starter_profiles(&mut draft).unwrap();
    assert!(preset::starter_profiles_up_to_date(&draft.document));
    let profile_id = |name: &str| {
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired = BoardLayerPlan::recommended(
        profile_id("Codex"),
        profile_id("Antigravity"),
        profile_id("DeepSeek Coder (DSH)"),
    );
    let mut plan =
        AppliedSixLayerPlan::compile(&desired, &draft.document, BottomRowLayout::Split, true)
            .unwrap();
    let command = |adapter: &str, command: &str| {
        Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.into(),
            command: command.into(),
        })
    };
    for host in &mut plan.hosts {
        host.actions[13] = command(&host.adapter, "model-picker-prev");
        host.actions[14] = command(&host.adapter, "model-picker-next");
        host.actions[15] = command(&host.adapter, "model-picker-confirm");
        host.encoder_hold_action = command(
            &host.adapter,
            if host.adapter == "antigravity" {
                "model-picker-open"
            } else {
                "submit"
            },
        );
    }
    let mut expected = plan.clone();
    let ag = expected
        .hosts
        .iter_mut()
        .find(|host| host.adapter == "antigravity")
        .unwrap();
    ag.actions[15] = command("antigravity", "search");
    ag.encoder_hold_action = command("antigravity", "search");
    assert!(plan.migrate_starter_defaults(&draft.document));
    assert_eq!(plan, expected);
    assert!(!plan.migrate_starter_defaults(&draft.document));
    assert_eq!(plan, expected);
}

#[test]
fn coding_agent_legacy_encoder_upgrades_losslessly_and_preserves_custom_encoder_bindings() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();
    let codex_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Codex · Micro Input")
        .unwrap()
        .clone();
    let codex_lid = d.document.editable.graph.profiles[&codex_pid].layer_order[0].clone();

    d.unassign_encoder_hold(&json!(ag_pid), &json!(ag_lid))
        .unwrap();
    for (slot, id, cmd) in [
        (13, "desktop-prev-chat", "prev-conversation"),
        (14, "desktop-next-chat", "next-conversation"),
        (15, "desktop-search", "search"),
    ] {
        d.assign(
            &json!(ag_pid),
            &json!(ag_lid),
            slot,
            mi_model::draft::Action {
                id: id.into(),
                name: id.into(),
                category: "Agent".into(),
                detail: id.into(),
                payload: json!({"type":"agent_command","adapter":"antigravity","command":cmd}),
            },
        )
        .unwrap();
    }

    d.unassign_encoder_hold(&json!(codex_pid), &json!(codex_lid))
        .unwrap();
    d.assign(
        &json!(codex_pid),
        &json!(codex_lid),
        13,
        mi_model::draft::Action {
            id: "user-custom-knob".into(),
            name: "自定义左旋".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type":"text","text":"keep-knob"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(&d.document, Some(&ag_pid), true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG13", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-prev".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    let codex_slot13_aid = d.document.editable.graph.layers[&codex_lid]
        .controls
        .values()
        .find(|b| b.logical_control == "logical-13")
        .and_then(|b| b.action_id.as_ref())
        .unwrap();
    assert_eq!(
        d.document.editable.graph.actions[codex_slot13_aid].id,
        "user-custom-knob"
    );
}

#[test]
fn coding_agent_v080_encoder_defaults_upgrade_to_v090_and_preserve_custom_hold() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    let dsh_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "DeepSeek Coder (DSH)")
        .unwrap()
        .clone();
    let dsh_lid = d.document.editable.graph.profiles[&dsh_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        15,
        mi_model::draft::Action {
            id: "agent-model-picker-confirm".into(),
            name: "确认所选模型".into(),
            category: "Agent".into(),
            detail: "在已打开的模型选择弹层中回车确认当前高亮项".into(),
            payload: json!({"type":"agent_command","adapter":"host","command":"model-picker-confirm"}),
        },
    )
    .unwrap();
    d.assign_encoder_hold(
        &json!(ag_pid),
        &json!(ag_lid),
        mi_model::draft::Action {
            id: "agent-model-picker-open".into(),
            name: "弹出模型选择页".into(),
            category: "Agent".into(),
            detail: "打开当前目标 Agent 的模型选择弹层".into(),
            payload: json!({"type":"agent_command","adapter":"host","command":"model-picker-open"}),
        },
    )
    .unwrap();

    d.assign_encoder_hold(
        &json!(dsh_pid),
        &json!(dsh_lid),
        mi_model::draft::Action {
            id: "custom-user-hold".into(),
            name: "我的专属长按".into(),
            category: "命令".into(),
            detail: "不应被升级覆盖".into(),
            payload: json!({"type":"shell_command","command":"echo hold","working_directory":"/tmp"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(&d.document, Some(&ag_pid), true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );

    let dsh_hold_aid = d.document.editable.graph.layers[&dsh_lid]
        .control_settings
        .as_ref()
        .and_then(|cs| cs.encoder_hold_action_id.as_ref())
        .unwrap();
    assert_eq!(
        d.document.editable.graph.actions[dsh_hold_aid].id,
        "custom-user-hold"
    );
}

#[test]
fn coding_agent_v090_encoder_defaults_upgrade_to_v0100_and_preserve_custom_slots() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    let dsh_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "DeepSeek Coder (DSH)")
        .unwrap()
        .clone();
    let dsh_lid = d.document.editable.graph.profiles[&dsh_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        1,
        mi_model::draft::Action {
            id: "user-custom-slot-1".into(),
            name: "我的自定义键".into(),
            category: "Agent".into(),
            detail: "保留用户键位".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"submit"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        15,
        mi_model::draft::Action {
            id: "agent-model-picker-open".into(),
            name: "弹出模型选择页".into(),
            category: "Agent".into(),
            detail: "打开当前目标 Agent 的模型选择弹层并进入旋钮选模型与推理力度会话".into(),
            payload: json!({"type":"agent_command","adapter":"host","command":"model-picker-open"}),
        },
    )
    .unwrap();

    d.assign(
        &json!(dsh_pid),
        &json!(dsh_lid),
        15,
        mi_model::draft::Action {
            id: "user-custom-enc-press".into(),
            name: "自定义旋钮按压".into(),
            category: "Agent".into(),
            detail: "不应被迁移覆盖".into(),
            payload: json!({"type":"agent_command","adapter":"dsh-desktop","command":"submit"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(&d.document, Some(&ag_pid), true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG01", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "submit".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&dsh_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "submit".into(),
        })
    );
}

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
