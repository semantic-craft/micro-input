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

mod local_codex;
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
mod agent_defaults;
mod antigravity;
mod codex_migration;
mod interchange;
