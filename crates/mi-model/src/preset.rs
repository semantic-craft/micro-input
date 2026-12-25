use crate::{
    document::{new_id, LocalDocumentV2},
    draft::{ActionKind, Draft},
    host_router::{ResolvedHostAction, CANONICAL_DESKTOP_AGENT_PROFILES},
    multi::ActionReference,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const LIMIT: usize = 4 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub scope: String,
    pub metadata: Value,
    pub document: Value,
}
fn checked_document(value: &Value) -> Result<LocalDocumentV2, String> {
    let draft = Draft::from_bytes(&serde_json::to_vec(value).map_err(|e| e.to_string())?)?;
    if draft.loaded_format != 2 || draft.read_only {
        return Err("预设含未知字段或动作格式，未导入；原文件保留".into());
    }
    draft.document.view()?;
    Ok(draft.document)
}
pub fn parse(text: &str) -> Result<Preset, String> {
    if text.len() > LIMIT {
        return Err("预设超过 4 MiB，未导入".into());
    }
    let p: Preset =
        serde_json::from_str(text).map_err(|e| format!("不是有效的 Micro Input 自有预设：{e}"))?;
    if p.format != "micro-input-preset"
        || p.version != 1
        || !["document", "profile", "layer"].contains(&p.scope.as_str())
    {
        return Err("预设格式或版本不支持；不支持厂商格式".into());
    }
    if p.name.trim().is_empty() || p.name.len() > 256 {
        return Err("预设名称无效".into());
    }
    checked_document(&p.document)?;
    Ok(p)
}
pub fn inspect(text: &str) -> Result<String, String> {
    let p = parse(text)?;
    let d = checked_document(&p.document)?;
    serde_json::to_string(&json!({"name":p.name,"scope":p.scope,
        "profiles":d.editable.graph.profiles.len(),"layers":d.editable.graph.layers.len(),
        "actions":d.editable.graph.actions.len()}))
    .map_err(|e| e.to_string())
}
pub fn export(draft: &Draft, pid: Option<&str>, lid: Option<&str>) -> Result<String, String> {
    if draft.read_only {
        return Err("文档含未知字段，不能正规化导出；请保留原文件".into());
    }
    if lid.is_some() && pid.is_none() {
        return Err("导出层必须指定所属配置".into());
    }
    let mut doc = draft.document.clone();
    let mut scope = "document";
    let mut name = "Micro Input 本地配置".to_owned();
    if let Some(pid) = pid {
        let profile = doc.editable.graph.profiles.get(pid).ok_or("配置不存在")?;
        name = profile.name.clone();
        scope = "profile";
        let layers: BTreeSet<_> = if let Some(lid) = lid {
            if !profile.layer_order.iter().any(|id| id == lid) {
                return Err("层不属于所选配置".into());
            }
            if doc.is_protected_oai_layer(lid) {
                return Err("受保护宿主层（原生 OAI）不支持导出".into());
            }
            name = doc.editable.graph.layers[lid].name.clone();
            scope = "layer";
            [lid.to_owned()].into()
        } else {
            let non_protected: BTreeSet<_> = profile
                .layer_order
                .iter()
                .filter(|id| !doc.is_protected_oai_layer(id))
                .cloned()
                .collect();
            if non_protected.is_empty() {
                return Err("仅含受保护宿主层的配置不支持导出".into());
            }
            non_protected
        };
        doc.editable.graph.profile_order.retain(|id| id == pid);
        doc.editable.graph.profiles.retain(|id, _| id == pid);
        doc.editable
            .graph
            .profiles
            .get_mut(pid)
            .unwrap()
            .layer_order
            .retain(|id| layers.contains(id));
        doc.editable
            .graph
            .layers
            .retain(|id, _| layers.contains(id));
        let mut used = BTreeSet::new();
        let mut pending: Vec<_> = doc
            .editable
            .graph
            .layers
            .values()
            .flat_map(|l| {
                l.controls
                    .values()
                    .filter_map(|b| b.action_id.clone())
                    .chain(
                        l.control_settings
                            .as_ref()
                            .and_then(|cs| cs.encoder_hold_action_id.clone()),
                    )
            })
            .collect();
        while let Some(id) = pending.pop() {
            if !used.insert(id.clone()) {
                continue;
            }
            let action = doc
                .editable
                .graph
                .actions
                .get(&id)
                .ok_or("动作引用不存在")?;
            if let Some(m) = crate::multi::local_multi(action) {
                pending.extend(
                    m.branches()
                        .iter()
                        .filter_map(|(_, r)| r.map(|r| r.id().to_owned())),
                );
            }
        }
        doc.editable.graph.actions.retain(|id, _| used.contains(id));
        let ids = object_ids(&doc);
        doc.editable.source_refs.retain(|id, _| ids.contains(id));
    }
    doc.validate()?;
    let p = Preset {
        format: "micro-input-preset".into(),
        version: 1,
        name,
        scope: scope.into(),
        metadata: json!({"source_archive":"complete","device_compatibility":"unverified"}),
        document: serde_json::to_value(doc).map_err(|e| e.to_string())?,
    };
    let text = serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?;
    if text.len() > LIMIT {
        return Err("导出预设超过 4 MiB".into());
    }
    Ok(text)
}
fn object_ids(doc: &LocalDocumentV2) -> BTreeSet<String> {
    let g = &doc.editable.graph;
    g.profiles
        .keys()
        .chain(g.layers.keys())
        .chain(g.actions.keys())
        .cloned()
        .chain(g.layers.values().flat_map(|l| l.controls.keys().cloned()))
        .collect()
}
pub fn import(text: &str) -> Result<Draft, String> {
    let p = parse(text)?;
    let mut doc = checked_document(&p.document)?;
    let map: BTreeMap<_, _> = object_ids(&doc)
        .into_iter()
        .map(|id| (id, new_id()))
        .collect();
    let g = &mut doc.editable.graph;
    g.profile_order = g.profile_order.iter().map(|id| map[id].clone()).collect();
    g.profiles = std::mem::take(&mut g.profiles)
        .into_iter()
        .map(|(id, mut v)| {
            v.layer_order = v.layer_order.iter().map(|id| map[id].clone()).collect();
            (map[&id].clone(), v)
        })
        .collect();
    g.layers = std::mem::take(&mut g.layers)
        .into_iter()
        .map(|(id, mut v)| {
            if let Some(cs) = &mut v.control_settings {
                cs.encoder_hold_action_id =
                    cs.encoder_hold_action_id.take().map(|a| map[&a].clone());
            }
            v.control_order = v.control_order.iter().map(|id| map[id].clone()).collect();
            v.controls = v
                .controls
                .into_iter()
                .map(|(id, mut b)| {
                    b.action_id = b.action_id.map(|a| map[&a].clone());
                    (map[&id].clone(), b)
                })
                .collect();
            (map[&id].clone(), v)
        })
        .collect();
    g.actions = std::mem::take(&mut g.actions)
        .into_iter()
        .map(|(id, mut a)| {
            if let Some(mut m) = crate::multi::local_multi(&a) {
                for r in [&mut m.tap, &mut m.double_tap, &mut m.hold, &mut m.tap_hold]
                    .into_iter()
                    .flatten()
                {
                    let (ActionReference::Macro { action_id }
                    | ActionReference::Action { action_id }) = r;
                    *action_id = map[action_id].clone();
                }
                a.payload = serde_json::to_value(ActionKind::LocalMulti { multi: m })
                    .expect("serializable action");
            }
            (map[&id].clone(), a)
        })
        .collect();
    doc.editable.source_refs = std::mem::take(&mut doc.editable.source_refs)
        .into_iter()
        .map(|(id, v)| (map[&id].clone(), v))
        .collect();
    let mut old_origin = doc.origin.clone();
    let config = old_origin
        .as_object_mut()
        .ok_or("来源记录格式无效")?
        .remove("config")
        .ok_or("来源配置缺失")?;
    doc.origin = json!({"kind":"imported-local","config":config,
        "imported_origin":old_origin,"imported_baseline":doc.baseline,
        "preset_metadata":p.metadata,"preset_name":p.name,"preset_scope":p.scope,
        "imported_document_id":doc.document_id});
    doc.baseline = None;
    doc.document_id = new_id();
    doc.revision = 0;
    doc.validate()?;
    Draft::from_document(doc, 2, false)
}
pub fn starter() -> Result<String, String> {
    let mut d = Draft::default();
    let ids = d.document.editable.graph.profile_order.clone();
    for id in ids {
        d.delete_profile(&id)?;
    }
    let pid = d.create_profile("Coding 起步")?;
    let lid = d.document.editable.graph.profiles[&pid].layer_order[0].clone();
    for (slot, id) in [(0, "search"), (1, "save")] {
        let a = crate::draft::actions()
            .into_iter()
            .find(|a| a.id == id)
            .unwrap();
        d.assign(&json!(pid), &json!(lid), slot, a)?;
    }
    let (mut config, _) = d.document.view()?;
    config.source = crate::Source::LocalDraft;
    config.read_at = 0;
    config.firmware = None;
    config.device_files = None;
    config.active_profile = crate::ActiveProfile::Unknown(Value::Null);
    config.macros.clear();
    config.multi_actions.clear();
    config.smart_actions = Value::Null;
    config.warnings.clear();
    config.raw = json!({"kind":"original-local-preset"});
    d.document.origin = json!({"kind":"original-local-preset","config":config});
    d.document.editable.source_refs.clear();
    let mut preset = parse(&export(&d, None, None)?)?;
    preset.name = "Coding 起步".into();
    preset.metadata["author"] = json!("Micro Input");
    serde_json::to_string_pretty(&preset).map_err(|e| e.to_string())
}

type AgentAssignment = (
    u32,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    ActionKind,
);
type AgentProfileSpec = (&'static str, Vec<AgentAssignment>);

fn legacy_agent_specs() -> Vec<AgentProfileSpec> {
    vec![
        (
            "Antigravity",
            vec![
                (
                    0,
                    "ag-focus",
                    "聚焦 Antigravity",
                    "应用",
                    "com.google.antigravity",
                    ActionKind::OpenApp {
                        bundle_id: "com.google.antigravity".into(),
                    },
                ),
                (
                    1,
                    "ag-panel",
                    "切换 Agent 面板",
                    "Coding",
                    "Cmd+L",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into()],
                        key: "L".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    2,
                    "ag-review",
                    "注入审查提示词",
                    "文本",
                    "请检查边界条件与回归测试",
                    ActionKind::Text {
                        text: "请检查边界条件与回归测试".into(),
                    },
                ),
                (
                    3,
                    "ag-plan",
                    "注入计划提示词",
                    "文本",
                    "请先给出分阶段实施与验证计划",
                    ActionKind::Text {
                        text: "请先给出分阶段实施与验证计划".into(),
                    },
                ),
                (
                    4,
                    "ag-test",
                    "注入验证提示词",
                    "文本",
                    "请运行 check 并验证当前改动",
                    ActionKind::Text {
                        text: "请运行 check 并验证当前改动".into(),
                    },
                ),
                (
                    5,
                    "ag-refactor",
                    "注入重构提示词",
                    "文本",
                    "请在不改变外部行为的前提下简化当前实现",
                    ActionKind::Text {
                        text: "请在不改变外部行为的前提下简化当前实现".into(),
                    },
                ),
                (
                    6,
                    "ag-term",
                    "切换终端",
                    "Coding",
                    "Ctrl+`",
                    ActionKind::Shortcut {
                        modifiers: vec!["control".into()],
                        key: "grave".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    7,
                    "ag-new-chat",
                    "新建对话",
                    "Coding",
                    "Cmd+N",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into()],
                        key: "N".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    8,
                    "ag-open",
                    "快速搜索文件",
                    "Coding",
                    "Cmd+P",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into()],
                        key: "P".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    9,
                    "ag-save",
                    "保存当前文件",
                    "Coding",
                    "Cmd+S",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into()],
                        key: "S".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    10,
                    "ag-accept",
                    "同意继续",
                    "Coding",
                    "Cmd+Return",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into()],
                        key: "Return".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    12,
                    "ag-stop",
                    "取消 / 拒绝",
                    "Coding",
                    "Escape",
                    ActionKind::Shortcut {
                        modifiers: vec![],
                        key: "Escape".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    13,
                    "ag-prev-tab",
                    "上一标签页",
                    "Coding",
                    "Cmd+Shift+[",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into(), "shift".into()],
                        key: "[".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    14,
                    "ag-next-tab",
                    "下一标签页",
                    "Coding",
                    "Cmd+Shift+]",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into(), "shift".into()],
                        key: "]".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    15,
                    "ag-enc-click",
                    "切换侧边栏",
                    "Coding",
                    "Cmd+B",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into()],
                        key: "B".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    16,
                    "ag-north",
                    "向上切分屏焦点",
                    "Coding",
                    "Cmd+Opt+Up",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into(), "option".into()],
                        key: "Up".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    17,
                    "ag-west",
                    "向左切分屏焦点",
                    "Coding",
                    "Cmd+Opt+Left",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into(), "option".into()],
                        key: "Left".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    18,
                    "ag-south",
                    "向下切分屏焦点",
                    "Coding",
                    "Cmd+Opt+Down",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into(), "option".into()],
                        key: "Down".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
                (
                    19,
                    "ag-east",
                    "向右切分屏焦点",
                    "Coding",
                    "Cmd+Opt+Right",
                    ActionKind::Shortcut {
                        modifiers: vec!["command".into(), "option".into()],
                        key: "Right".into(),
                        target: "frontmost-editor".into(),
                    },
                ),
            ],
        ),
        (
            "DeepSeek Coder (DSH)",
            vec![
                (
                    0,
                    "dsh-s1",
                    "聚焦 DSH 会话 1",
                    "Agent",
                    "dsh / session-1",
                    ActionKind::FocusSession {
                        adapter: "dsh".into(),
                        session: "session-1".into(),
                    },
                ),
                (
                    1,
                    "dsh-s2",
                    "聚焦 DSH 会话 2",
                    "Agent",
                    "dsh / session-2",
                    ActionKind::FocusSession {
                        adapter: "dsh".into(),
                        session: "session-2".into(),
                    },
                ),
                (
                    2,
                    "dsh-debug",
                    "注入调试提示词",
                    "文本",
                    "请定位根因并给出最小修复方案",
                    ActionKind::Text {
                        text: "请定位根因并给出最小修复方案".into(),
                    },
                ),
                (
                    3,
                    "dsh-refactor",
                    "注入重构提示词",
                    "文本",
                    "请保持公共接口不变并重构此模块",
                    ActionKind::Text {
                        text: "请保持公共接口不变并重构此模块".into(),
                    },
                ),
                (
                    4,
                    "dsh-test",
                    "注入测试提示词",
                    "文本",
                    "请补充覆盖异常分支的单元测试",
                    ActionKind::Text {
                        text: "请补充覆盖异常分支的单元测试".into(),
                    },
                ),
                (
                    5,
                    "dsh-explain",
                    "注入解释提示词",
                    "文本",
                    "请说明这段代码的状态流转与边界条件",
                    ActionKind::Text {
                        text: "请说明这段代码的状态流转与边界条件".into(),
                    },
                ),
                (
                    6,
                    "dsh-interrupt",
                    "发送中断",
                    "Agent",
                    "dsh / interrupt",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "interrupt".into(),
                    },
                ),
                (
                    7,
                    "dsh-clear",
                    "清屏",
                    "Agent",
                    "dsh / clear",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "clear".into(),
                    },
                ),
                (
                    8,
                    "dsh-context",
                    "注入文件上下文",
                    "Agent",
                    "dsh / inject-context",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "inject-context".into(),
                    },
                ),
                (
                    9,
                    "dsh-history",
                    "历史搜索",
                    "Agent",
                    "dsh / history-search",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "history-search".into(),
                    },
                ),
                (
                    10,
                    "dsh-approve",
                    "同意执行当前工具调用",
                    "Agent",
                    "dsh / approve-current",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "approve-current".into(),
                    },
                ),
                (
                    12,
                    "dsh-deny",
                    "拒绝 / 取消当前操作",
                    "Agent",
                    "dsh / deny-current",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "deny-current".into(),
                    },
                ),
                (
                    13,
                    "dsh-prev-session",
                    "上一会话",
                    "Agent",
                    "dsh / prev-session",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "prev-session".into(),
                    },
                ),
                (
                    14,
                    "dsh-next-session",
                    "下一会话",
                    "Agent",
                    "dsh / next-session",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "next-session".into(),
                    },
                ),
                (
                    15,
                    "dsh-enc-click",
                    "查看会话状态",
                    "Agent",
                    "dsh / status",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "status".into(),
                    },
                ),
                (
                    16,
                    "dsh-pane-north",
                    "北向分屏焦点",
                    "Agent",
                    "dsh / pane-north",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "pane-north".into(),
                    },
                ),
                (
                    17,
                    "dsh-pane-west",
                    "西向分屏焦点",
                    "Agent",
                    "dsh / pane-west",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "pane-west".into(),
                    },
                ),
                (
                    18,
                    "dsh-pane-south",
                    "南向分屏焦点",
                    "Agent",
                    "dsh / pane-south",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "pane-south".into(),
                    },
                ),
                (
                    19,
                    "dsh-pane-east",
                    "东向分屏焦点",
                    "Agent",
                    "dsh / pane-east",
                    ActionKind::AgentCommand {
                        adapter: "dsh".into(),
                        command: "pane-east".into(),
                    },
                ),
            ],
        ),
    ]
}

pub const LOCAL_CODEX_PROFILE_NAME: &str = "Codex · Micro Input";
pub const CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7: u64 = 1;
pub const ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7: u64 = 2;
pub const ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK: u64 = 3;

fn agent_starter_specs() -> (Vec<AgentProfileSpec>, Vec<AgentProfileSpec>) {
    let mut legacy_specs = legacy_agent_specs();
    let mut specs = legacy_specs.clone();
    for (name, adapter, bundle) in [
        ("Antigravity", "antigravity", "com.google.antigravity"),
        ("DeepSeek Coder (DSH)", "dsh-desktop", "com.deepseek.dsh"),
    ] {
        let assignments = &mut specs.iter_mut().find(|(n, _)| *n == name).unwrap().1;
        assignments.clear();
        assignments.push((
            0,
            "desktop-open",
            "打开 / 聚焦应用",
            "应用",
            bundle,
            ActionKind::OpenApp {
                bundle_id: bundle.into(),
            },
        ));
        for (slot, id, label, command) in [
            (1, "desktop-input", "聚焦当前输入框", "focus-input"),
            (2, "desktop-search", "搜索会话", "search"),
            (3, "desktop-new", "新建会话", "new-chat"),
        ] {
            assignments.push((
                slot,
                id,
                label,
                "Agent",
                bundle,
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: command.into(),
                },
            ));
        }
    }

    {
        let (name, adapter, bundle) = ("Codex", "codex", "com.openai.codex");
        let assignments = vec![
            (
                0,
                "desktop-open",
                "打开 / 聚焦应用",
                "应用",
                bundle,
                ActionKind::OpenApp {
                    bundle_id: bundle.into(),
                },
            ),
            (
                1,
                "desktop-input",
                "聚焦当前输入框",
                "Agent",
                bundle,
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "focus-input".into(),
                },
            ),
            (
                2,
                "desktop-search",
                "搜索任务",
                "Agent",
                bundle,
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "search".into(),
                },
            ),
        ];
        specs.push((name, assignments));
    }

    legacy_specs.extend(specs.clone());
    for (name, assignments) in &mut specs {
        let adapter = match *name {
            "Codex" => "codex",
            "Antigravity" => "antigravity",
            "DeepSeek Coder (DSH)" => "dsh-desktop",
            _ => continue,
        };
        for (slot, id, label, command) in [
            (4, "desktop-model", "选择模型", "model"),
            (5, "desktop-effort", "调整思考力度", "effort"),
            (6, "desktop-dictation", "听写 / 语音输入", "dictation"),
            (7, "desktop-browser", "打开内置浏览器", "browser"),
            (8, "desktop-terminal", "打开终端面板", "terminal"),
        ] {
            let kind = if adapter == "codex"
                && matches!(command, "model" | "effort" | "browser" | "terminal")
            {
                let (key, modifiers) = match command {
                    "model" | "effort" => ("M", vec!["control".into(), "shift".into()]),
                    "browser" => ("T", vec!["command".into()]),
                    _ => ("`", vec!["control".into()]),
                };
                ActionKind::Shortcut {
                    key: key.into(),
                    modifiers,
                    target: "com.openai.codex".into(),
                }
            } else if adapter == "dsh-desktop" && command == "terminal" {
                ActionKind::Shortcut {
                    key: "`".into(),
                    modifiers: vec!["control".into()],
                    target: "com.deepseek.dsh".into(),
                }
            } else {
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: command.into(),
                }
            };
            assignments.push((
                slot,
                id,
                label,
                "Agent",
                "目标应用的原生控件；未提供时明确提示",
                kind,
            ));
        }
    }
    legacy_specs.extend(
        specs
            .iter()
            .filter(|(name, _)| matches!(*name, "Codex" | "Antigravity" | "DeepSeek Coder (DSH)"))
            .cloned(),
    );
    for (_, assignments) in &mut specs {
        for (_, _, label, _, _, kind) in assignments {
            if let ActionKind::AgentCommand { adapter, command } = kind {
                if command == "dictation"
                    && matches!(adapter.as_str(), "codex" | "antigravity" | "dsh-desktop")
                {
                    *command = "push-to-talk".into();
                    *label = "按住说话 · 松开停止";
                }
            }
        }
    }
    legacy_specs.extend(
        specs
            .iter()
            .filter(|(name, _)| matches!(*name, "Codex" | "Antigravity" | "DeepSeek Coder (DSH)"))
            .cloned(),
    );
    for (name, assignments) in &mut specs {
        let adapter = match *name {
            "Codex" => "codex",
            "Antigravity" => "antigravity",
            "DeepSeek Coder (DSH)" => "dsh-desktop",
            _ => continue,
        };
        for (slot, id, label, command) in [
            (13, "desktop-scroll-up", "向上滚动对话", "scroll-up"),
            (14, "desktop-scroll-down", "向下滚动对话", "scroll-down"),
            (
                15,
                "desktop-scroll-bottom",
                "跳到底部并聚焦输入",
                "scroll-to-bottom",
            ),
        ] {
            assignments.push((
                slot,
                id,
                label,
                "Agent",
                "目标应用的原生对话滚动与输入框定位；不抢占非目标窗口焦点",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: command.into(),
                },
            ));
        }
    }
    legacy_specs.extend(
        specs
            .iter()
            .filter(|(name, _)| *name == "Antigravity")
            .cloned(),
    );
    let antigravity = &mut specs
        .iter_mut()
        .find(|(name, _)| *name == "Antigravity")
        .unwrap()
        .1;
    antigravity.clear();
    antigravity.extend([
        (
            0,
            "desktop-open",
            "打开 / 聚焦应用",
            "应用",
            "com.google.antigravity",
            ActionKind::OpenApp {
                bundle_id: "com.google.antigravity".into(),
            },
        ),
        (
            1,
            "desktop-input",
            "聚焦当前输入框",
            "Agent",
            "com.google.antigravity",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "focus-input".into(),
            },
        ),
        (
            2,
            "desktop-new",
            "新建会话",
            "Agent",
            "com.google.antigravity",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "new-chat".into(),
            },
        ),
        (
            3,
            "desktop-project",
            "选项目 / 新建项目",
            "Agent",
            "切换侧栏项目或打开新项目目录（Cmd+;）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "project".into(),
            },
        ),
        (
            4,
            "desktop-model",
            "选择模型",
            "Agent",
            "打开模型与思考档位选择器（Cmd+/ 或原生控件）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "model".into(),
            },
        ),
        (
            5,
            "desktop-workspace",
            "项目工作区快切",
            "快捷键",
            "com.google.antigravity",
            ActionKind::Shortcut {
                key: "K".into(),
                modifiers: vec!["command".into(), "shift".into()],
                target: "com.google.antigravity".into(),
            },
        ),
        (
            6,
            "desktop-live-voice",
            "Gemini Live 实时语音",
            "Agent",
            "启动或结束 Antigravity Live 实时语音对话并确认状态",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "live-voice".into(),
            },
        ),
        (
            7,
            "desktop-browser",
            "打开内置浏览器",
            "Agent",
            "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "browser".into(),
            },
        ),
        (
            8,
            "desktop-terminal",
            "打开终端面板",
            "Agent",
            "切换底部终端面板（Cmd+J 或原生控件）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "terminal".into(),
            },
        ),
        (
            9,
            "desktop-split",
            "快速向右分栏",
            "Agent",
            "将当前会话向右分栏（Cmd+D）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "split-right".into(),
            },
        ),
        (
            10,
            "desktop-dictation",
            "按住说话 · 松开停止",
            "Agent",
            "2U 宽键按住启动听写（Record Audio / Ctrl+M），松开自动停止",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "push-to-talk".into(),
            },
        ),
        (
            11,
            "desktop-dictation-r",
            "按住说话 · 松开停止",
            "Agent",
            "2U 宽键按住启动听写（Record Audio / Ctrl+M），松开自动停止",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "push-to-talk".into(),
            },
        ),
        (
            12,
            "desktop-submit",
            "发送消息（先停听写）",
            "提交控制",
            "若听写激活则先停并确认停止，再聚焦输入区回车提交",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "submit".into(),
            },
        ),
        (
            13,
            "desktop-prev-chat",
            "上一会话（侧栏轮转）",
            "Agent",
            "在左侧栏会话列表中向上切换一条会话（Alt+Up）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "prev-conversation".into(),
            },
        ),
        (
            14,
            "desktop-next-chat",
            "下一会话（侧栏轮转）",
            "Agent",
            "在左侧栏会话列表中向下切换一条会话（Alt+Down）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "next-conversation".into(),
            },
        ),
        (
            15,
            "desktop-search",
            "搜索会话",
            "Agent",
            "打开会话搜索面板（Search Conversations / Cmd+K）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "search".into(),
            },
        ),
        (
            16,
            "desktop-scroll-up",
            "向上滚动对话",
            "Agent",
            "目标应用的原生对话滚动与输入框定位；不抢占非目标窗口焦点",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "scroll-up".into(),
            },
        ),
        (
            17,
            "desktop-nav-back",
            "历史后退",
            "快捷键",
            "com.google.antigravity",
            ActionKind::Shortcut {
                key: "[".into(),
                modifiers: vec!["command".into()],
                target: "com.google.antigravity".into(),
            },
        ),
        (
            18,
            "desktop-scroll-down",
            "向下滚动对话",
            "Agent",
            "目标应用的原生对话滚动与输入框定位；不抢占非目标窗口焦点",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "scroll-down".into(),
            },
        ),
        (
            19,
            "desktop-nav-forward",
            "历史前进",
            "快捷键",
            "com.google.antigravity",
            ActionKind::Shortcut {
                key: "]".into(),
                modifiers: vec!["command".into()],
                target: "com.google.antigravity".into(),
            },
        ),
    ]);
    legacy_specs.push(("Antigravity", antigravity.clone()));
    for (slot, id, label, category, detail, kind) in antigravity.iter_mut() {
        if *slot == 10 {
            *id = "desktop-input";
            *label = "聚焦当前输入框";
            *category = "Agent";
            *detail = "com.google.antigravity";
            *kind = ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "focus-input".into(),
            };
        } else if *slot == 11 {
            *id = "desktop-dictation";
            *label = "按住说话 · 松开停止";
            *category = "Agent";
            *detail = "按住启动听写（Record Audio / Ctrl+M），松开自动停止";
            *kind = ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "push-to-talk".into(),
            };
        }
    }
    legacy_specs.push(("Antigravity", antigravity.clone()));
    for (slot, id, label, category, detail, kind) in antigravity.iter_mut() {
        match *slot {
            7 => {
                *id = "desktop-input";
                *label = "聚焦当前输入框";
                *category = "Agent";
                *detail = "com.google.antigravity";
                *kind = ActionKind::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "focus-input".into(),
                };
            }
            10 => {
                *id = "desktop-new-project-chat";
                *label = "在项目中新建会话";
                *category = "Agent";
                *detail = "在当前或最近项目中新建会话（New Conversation in Project）";
                *kind = ActionKind::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "new-conversation-in-project".into(),
                };
            }
            12 => {
                *id = "desktop-submit";
                *label = "发送消息（先停听写）";
                *category = "提交控制";
                *detail = "若听写激活则先停并确认停止，再聚焦输入区按 Cmd+Enter 提交";
                *kind = ActionKind::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "submit".into(),
                };
            }
            _ => {}
        }
    }
    specs.push((
        "其他软件",
        vec![(
            11,
            "apple-fn-key",
            "苹果 Fn 键（语音输入）",
            "快捷键",
            "frontmost-editor",
            ActionKind::Shortcut {
                key: "fn".into(),
                modifiers: vec![],
                target: "frontmost-editor".into(),
            },
        )],
    ));

    let mut codex_assignments = specs
        .iter()
        .find(|(name, _)| *name == "Codex")
        .expect("Codex starter assignments")
        .1
        .clone();
    let codex_pre_slots = codex_assignments.clone();
    legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, codex_pre_slots.clone()));
    codex_assignments.retain(|(slot, ..)| !(6..=12).contains(slot));
    for (slot, id, label, detail, command) in [
        (
            6,
            "desktop-live-voice",
            "实时语音",
            "启动语音聊天（Ctrl+Shift+V），需应用提供语音功能",
            "live-voice",
        ),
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
        (
            11,
            "desktop-dictation",
            "点击听写",
            "按一次开始听写，再按一次停止",
            "toggle-dictation",
        ),
        (
            12,
            "desktop-submit",
            "提交当前输入",
            "若听写激活则先停并确认停止，再聚焦输入区提交",
            "submit",
        ),
    ] {
        codex_assignments.push((
            slot,
            id,
            label,
            "Agent",
            detail,
            ActionKind::AgentCommand {
                adapter: "codex".into(),
                command: command.into(),
            },
        ));
    }
    let codex_r25 = codex_assignments.clone();
    legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, codex_r25.clone()));
    replace_codex_top_six_with_session_keys(&mut codex_assignments);
    let codex_r26 = codex_assignments.clone();
    legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, codex_r26.clone()));
    for item in codex_assignments.iter_mut() {
        match item.0 {
            8 => {
                *item = (
                    8,
                    "desktop-new-tab",
                    "新建标签页",
                    "Agent",
                    "在当前窗口新建标签页（Cmd+T）",
                    ActionKind::AgentCommand {
                        adapter: "codex".into(),
                        command: "new-tab".into(),
                    },
                );
            }
            9 => {
                item.2 = "内置浏览器 · 布局";
                item.4 = "切换内置浏览器与工作区布局（Cmd+Shift+B）";
            }
            10 => {
                item.4 = "在当前项目中新建对话（Cmd+N）";
            }
            _ => {}
        }
    }
    specs.push((LOCAL_CODEX_PROFILE_NAME, codex_assignments));

    legacy_specs.extend(
        specs
            .iter()
            .filter(|(name, _)| is_coding_agent_model_picker_starter_profile(name))
            .cloned(),
    );
    for (name, assignments) in &specs {
        if is_coding_agent_model_picker_starter_profile(name) {
            let mut v080_assignments = assignments.clone();
            v080_assignments.retain(|(slot, ..)| !matches!(*slot, 13..=15));
            v080_assignments.extend([
                (
                    13,
                    "agent-model-picker-prev",
                    "选择上一模型 / 档位",
                    "Agent",
                    "在已打开的模型选择弹层中向上移动高亮项（直接向窗口投递按键，不重聚焦输入框）",
                    ActionKind::AgentCommand {
                        adapter: "host".into(),
                        command: "model-picker-prev".into(),
                    },
                ),
                (
                    14,
                    "agent-model-picker-next",
                    "选择下一模型 / 档位",
                    "Agent",
                    "在已打开的模型选择弹层中向下移动高亮项（直接向窗口投递按键，不重聚焦输入框）",
                    ActionKind::AgentCommand {
                        adapter: "host".into(),
                        command: "model-picker-next".into(),
                    },
                ),
                (
                    15,
                    "agent-model-picker-confirm",
                    "确认所选模型",
                    "Agent",
                    "在已打开的模型选择弹层中回车确认当前高亮项（直接向窗口投递按键，不重聚焦输入框）",
                    ActionKind::AgentCommand {
                        adapter: "host".into(),
                        command: "model-picker-confirm".into(),
                    },
                ),
            ]);
            v080_assignments.sort_by_key(|(slot, ..)| *slot);
            let mut v090_assignments = v080_assignments.clone();
            v090_assignments.retain(|(slot, ..)| *slot != 15);
            v090_assignments.push((
                15,
                "agent-model-picker-open",
                "弹出模型选择页",
                "Agent",
                "打开当前目标 Agent 的模型选择弹层并进入旋钮选模型与推理力度会话",
                ActionKind::AgentCommand {
                    adapter: "host".into(),
                    command: "model-picker-open".into(),
                },
            ));
            v090_assignments.sort_by_key(|(slot, ..)| *slot);
            legacy_specs.push((*name, v080_assignments));
            legacy_specs.push((*name, v090_assignments));
        }
    }
    for (name, assignments) in &mut specs {
        if is_coding_agent_model_picker_starter_profile(name) {
            replace_encoder_slots_with_model_picker(assignments);
        }
    }
    if let Some((_, ag_assignments)) = specs.iter_mut().find(|(name, _)| *name == "Antigravity") {
        legacy_specs.push(("Antigravity", ag_assignments.clone()));
        for item in ag_assignments.iter_mut() {
            if item.0 == 8 {
                *item = (
                    8,
                    "desktop-browser",
                    "打开内置浏览器",
                    "Agent",
                    "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）",
                    ActionKind::AgentCommand {
                        adapter: "antigravity".into(),
                        command: "browser".into(),
                    },
                );
            }
        }
        legacy_specs.push(("Antigravity", ag_assignments.clone()));
        for item in ag_assignments.iter_mut() {
            if item.0 == 9 {
                *item = (
                    9,
                    "desktop-side-question",
                    "打开 Side Question",
                    "Agent",
                    "打开 Antigravity Side Question 侧栏提问并聚焦输入框",
                    ActionKind::AgentCommand {
                        adapter: "antigravity".into(),
                        command: "side-question".into(),
                    },
                );
            }
        }
    }
    for (name, assignments) in &specs {
        if *name != "Codex" && assignments.iter().any(|(slot, ..)| *slot >= 16) {
            legacy_specs.push((*name, assignments.clone()));
        }
    }
    for mut hybrid in [codex_pre_slots, codex_r25, codex_r26] {
        replace_encoder_slots_with_model_picker(&mut hybrid);
        let mut stripped = hybrid.clone();
        stripped.retain(|(slot, ..)| *slot < 16);
        legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, hybrid));
        legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, stripped));
    }
    let dsh_hybrids: Vec<Vec<AgentAssignment>> = legacy_specs
        .iter()
        .filter(|(name, _)| *name == "DeepSeek Coder (DSH)")
        .map(|(_, a)| {
            let mut h = a.clone();
            replace_encoder_slots_with_model_picker(&mut h);
            h.retain(|(slot, ..)| *slot < 16);
            h
        })
        .collect();
    for h in dsh_hybrids {
        legacy_specs.push(("DeepSeek Coder (DSH)", h));
    }
    for (_, assignments) in &mut specs {
        assignments.retain(|(slot, ..)| *slot < 16);
    }
    legacy_specs.extend(
        specs
            .iter()
            .filter(|(name, _)| is_coding_agent_model_picker_starter_profile(name))
            .cloned(),
    );
    for (name, assignments) in &mut specs {
        if is_coding_agent_model_picker_starter_profile(name) {
            replace_top_six_with_subagent_and_left_click(assignments);
        }
    }
    legacy_specs.extend(
        specs
            .iter()
            .filter(|(name, _)| matches!(*name, "Antigravity" | LOCAL_CODEX_PROFILE_NAME))
            .cloned(),
    );
    if let Some((_, ag_assignments)) = specs.iter_mut().find(|(name, _)| *name == "Antigravity") {
        replace_antigravity_top_six_with_session_keys(ag_assignments);
        let mut prev_ag = ag_assignments.clone();
        prev_ag.extend([
            (
                16,
                "desktop-scroll-up",
                "向上滚动对话",
                "Agent",
                "目标应用的原生对话滚动与输入框定位；不抢占非目标窗口焦点",
                ActionKind::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "scroll-up".into(),
                },
            ),
            (
                17,
                "ag-open-side-panel",
                "打开右边栏",
                "Agent",
                "展开 Antigravity 右侧边栏（若已展开则保持不变）",
                ActionKind::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "open-side-panel".into(),
                },
            ),
            (
                18,
                "desktop-scroll-down",
                "向下滚动对话",
                "Agent",
                "目标应用的原生对话滚动与输入框定位；不抢占非目标窗口焦点",
                ActionKind::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "scroll-down".into(),
                },
            ),
            (
                19,
                "ag-close-side-panel",
                "关闭右边栏",
                "Agent",
                "收起 Antigravity 右侧边栏（若已收起则保持不变）",
                ActionKind::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "close-side-panel".into(),
                },
            ),
        ]);
        prev_ag.sort_by_key(|(slot, ..)| *slot);
        legacy_specs.push(("Antigravity", prev_ag));

        ag_assignments.retain(|(slot, ..)| *slot != 7);
        ag_assignments.push(canonical_antigravity_copy_conversation_id_slot7());
        ag_assignments.extend(canonical_antigravity_joystick_assignments());
        ag_assignments.sort_by_key(|(slot, ..)| *slot);
    }
    if let Some((_, codex_assignments)) = specs
        .iter_mut()
        .find(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
    {
        replace_codex_top_six_with_session_keys(codex_assignments);
        legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, codex_assignments.clone()));
        let mut codex_deeplink_with_legacy_new_tab = codex_assignments.clone();
        codex_deeplink_with_legacy_new_tab.retain(|(slot, ..)| *slot != 7);
        codex_deeplink_with_legacy_new_tab.push(canonical_codex_copy_deeplink_slot7());
        codex_deeplink_with_legacy_new_tab.sort_by_key(|(slot, ..)| *slot);
        legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, codex_deeplink_with_legacy_new_tab));
        for item in codex_assignments.iter_mut() {
            if item.0 == 8 {
                *item = (
                    8,
                    "desktop-side-chat",
                    "打开 Side Chat",
                    "Agent",
                    "打开 Codex Side Chat 侧栏（Option+Cmd+S）",
                    ActionKind::AgentCommand {
                        adapter: "codex".into(),
                        command: "side-chat".into(),
                    },
                );
            }
        }
        legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, codex_assignments.clone()));
        codex_assignments.retain(|(slot, ..)| *slot != 7);
        codex_assignments.push(canonical_codex_copy_deeplink_slot7());
        let codex_with_joystick: Vec<Vec<AgentAssignment>> = legacy_specs
            .iter()
            .filter(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
            .filter(|(_, a)| a.iter().all(|(slot, ..)| *slot < 16))
            .map(|(_, a)| {
                let mut with_js = a.clone();
                with_js.extend(canonical_codex_joystick_assignments());
                with_js.sort_by_key(|(slot, ..)| *slot);
                with_js
            })
            .collect();
        for with_js in codex_with_joystick {
            legacy_specs.push((LOCAL_CODEX_PROFILE_NAME, with_js));
        }
        codex_assignments.extend(canonical_codex_joystick_assignments());
        codex_assignments.sort_by_key(|(slot, ..)| *slot);
    }

    specs.push(("Rex", rex_starter_assignments()));
    specs.push(("Cursor", cursor_assignments()));
    (specs, legacy_specs)
}

fn cursor_assignments() -> Vec<AgentAssignment> {
    let action = |slot, id, label, detail, command: String| {
        (
            slot,
            id,
            label,
            "Agent",
            detail,
            ActionKind::AgentCommand {
                adapter: "cursor".into(),
                command,
            },
        )
    };
    let session_labels = ["会话 1", "会话 2", "会话 3", "会话 4", "会话 5", "会话 6"];
    let session_ids = [
        "cursor-session-0",
        "cursor-session-1",
        "cursor-session-2",
        "cursor-session-3",
        "cursor-session-4",
        "cursor-session-5",
    ];
    let mut assignments: Vec<_> = (0..6)
        .map(|slot| {
            action(
                slot as u32,
                session_ids[slot],
                session_labels[slot],
                "打开侧栏对应会话",
                format!("sidebar-slot:{slot}"),
            )
        })
        .collect();
    assignments.extend(
        [
            (
                7,
                "cursor-archive",
                "归档当前会话",
                "确认后归档当前会话并切换相邻会话",
                "archive-conversation",
            ),
            (
                8,
                "cursor-browser",
                "打开内置浏览器",
                "打开或聚焦 Cursor 内置浏览器",
                "browser",
            ),
            (
                9,
                "cursor-side-chat",
                "打开 Side Chat",
                "在当前 Agent 下打开 Side Chat",
                "side-question",
            ),
            (
                10,
                "cursor-new-agent",
                "在项目中新建 Agent",
                "在当前项目打开新会话输入框",
                "new-conversation-in-project",
            ),
            (
                11,
                "cursor-dictation",
                "按住说话 · 松开停止",
                "按住启动听写，松手转写",
                "push-to-talk",
            ),
            (
                12,
                "cursor-submit",
                "发送消息（先停听写）",
                "确认转写完成后发送当前输入",
                "submit",
            ),
            (
                13,
                "cursor-model-prev",
                "选择上一模型",
                "在模型选择器中向上移动",
                "model-picker-prev",
            ),
            (
                14,
                "cursor-model-next",
                "选择下一模型",
                "在模型选择器中向下移动",
                "model-picker-next",
            ),
            (
                15,
                "cursor-search",
                "搜索会话",
                "打开 Agents Window 会话搜索",
                "search",
            ),
            (
                16,
                "cursor-sidebar-up",
                "侧栏上一会话",
                "切换并滚动至侧栏上一会话",
                "sidebar-scroll-up",
            ),
            (
                17,
                "cursor-pane-open",
                "打开右边栏",
                "展开右侧 Apps 面板",
                "open-side-panel",
            ),
            (
                18,
                "cursor-sidebar-down",
                "侧栏下一会话",
                "切换并滚动至侧栏下一会话",
                "sidebar-scroll-down",
            ),
            (
                19,
                "cursor-pane-close",
                "关闭右边栏",
                "收起右侧 Apps 面板",
                "close-side-panel",
            ),
        ]
        .into_iter()
        .map(|(slot, id, label, detail, command)| action(slot, id, label, detail, command.into())),
    );
    assignments
}

fn canonical_codex_session_top_six_assignments() -> [AgentAssignment; 6] {
    [
        (
            0,
            "slot-open-0",
            "会话 1",
            "Codex 会话",
            "切换并回读对应状态的 Codex 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:0".into(),
            },
        ),
        (
            1,
            "slot-open-1",
            "会话 2",
            "Codex 会话",
            "切换并回读对应状态的 Codex 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:1".into(),
            },
        ),
        (
            2,
            "slot-open-2",
            "会话 3",
            "Codex 会话",
            "切换并回读对应状态的 Codex 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:2".into(),
            },
        ),
        (
            3,
            "slot-open-3",
            "会话 4",
            "Codex 会话",
            "切换并回读对应状态的 Codex 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:3".into(),
            },
        ),
        (
            4,
            "slot-open-4",
            "会话 5",
            "Codex 会话",
            "切换并回读对应状态的 Codex 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:4".into(),
            },
        ),
        (
            5,
            "slot-open-5",
            "会话 6",
            "Codex 会话",
            "切换并回读对应状态的 Codex 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:5".into(),
            },
        ),
    ]
}

fn replace_codex_top_six_with_session_keys(assignments: &mut Vec<AgentAssignment>) {
    assignments.retain(|(slot, ..)| !(0..=5).contains(slot));
    assignments.extend(canonical_codex_session_top_six_assignments());
    assignments.sort_by_key(|(slot, ..)| *slot);
}

fn canonical_antigravity_session_top_six_assignments() -> [AgentAssignment; 6] {
    [
        (
            0,
            "slot-open-0",
            "会话 1",
            "Antigravity 会话",
            "切换并回读对应状态的 Antigravity 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:0".into(),
            },
        ),
        (
            1,
            "slot-open-1",
            "会话 2",
            "Antigravity 会话",
            "切换并回读对应状态的 Antigravity 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:1".into(),
            },
        ),
        (
            2,
            "slot-open-2",
            "会话 3",
            "Antigravity 会话",
            "切换并回读对应状态的 Antigravity 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:2".into(),
            },
        ),
        (
            3,
            "slot-open-3",
            "会话 4",
            "Antigravity 会话",
            "切换并回读对应状态的 Antigravity 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:3".into(),
            },
        ),
        (
            4,
            "slot-open-4",
            "会话 5",
            "Antigravity 会话",
            "切换并回读对应状态的 Antigravity 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:4".into(),
            },
        ),
        (
            5,
            "slot-open-5",
            "会话 6",
            "Antigravity 会话",
            "切换并回读对应状态的 Antigravity 会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:5".into(),
            },
        ),
    ]
}

fn canonical_antigravity_copy_conversation_id_slot7() -> AgentAssignment {
    (
        7,
        "ag-copy-conversation-id",
        "复制当前会话 ID",
        "Agent",
        "复制 Antigravity 当前打开会话的 ID 到剪贴板",
        ActionKind::AgentCommand {
            adapter: "antigravity".into(),
            command: "copy-conversation-id".into(),
        },
    )
}

fn canonical_codex_copy_deeplink_slot7() -> AgentAssignment {
    (
        7,
        "codex-copy-deeplink",
        "复制当前会话 Deeplink",
        "Agent",
        "复制 Codex 当前打开会话的 Deeplink 到剪贴板（不抢焦点）",
        ActionKind::AgentCommand {
            adapter: "codex".into(),
            command: "copy-deeplink".into(),
        },
    )
}

fn canonical_antigravity_joystick_assignments() -> [AgentAssignment; 4] {
    [
        (
            16,
            "ag-sidebar-group-by-status",
            "侧栏按状态分组",
            "Agent",
            "将 Antigravity 左侧会话栏切换为按状态分组（Group By → Status）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "sidebar-group-by-status".into(),
            },
        ),
        (
            17,
            "ag-open-side-panel",
            "打开右边栏",
            "Agent",
            "展开 Antigravity 右侧边栏（若已展开则保持不变）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "open-side-panel".into(),
            },
        ),
        (
            18,
            "ag-sidebar-group-by-project",
            "侧栏按项目分组",
            "Agent",
            "将 Antigravity 左侧会话栏切换为按项目分组（Group By → Project）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "sidebar-group-by-project".into(),
            },
        ),
        (
            19,
            "ag-close-side-panel",
            "关闭右边栏",
            "Agent",
            "收起 Antigravity 右侧边栏（若已收起则保持不变）",
            ActionKind::AgentCommand {
                adapter: "antigravity".into(),
                command: "close-side-panel".into(),
            },
        ),
    ]
}

fn canonical_codex_joystick_assignments() -> [AgentAssignment; 4] {
    [
        (
            16,
            "codex-sidebar-activity-view",
            "侧栏活动视图",
            "Agent",
            "将 Codex 左侧会话栏切换为活动视图，筛选运行中、未读与待回复会话（Option+Cmd+U）",
            ActionKind::AgentCommand {
                adapter: "codex".into(),
                command: "sidebar-activity-view".into(),
            },
        ),
        (
            17,
            "codex-open-side-panel",
            "打开右边栏",
            "Agent",
            "展开 Codex 右侧面板或标签页分屏（若已展开则保持不变）",
            ActionKind::AgentCommand {
                adapter: "codex".into(),
                command: "open-side-panel".into(),
            },
        ),
        (
            18,
            "codex-sidebar-project-view",
            "侧栏项目视图",
            "Agent",
            "退出 Codex 活动视图并回到按项目组织的常规侧栏（若已在项目视图则保持不变）",
            ActionKind::AgentCommand {
                adapter: "codex".into(),
                command: "sidebar-project-view".into(),
            },
        ),
        (
            19,
            "codex-close-side-panel",
            "关闭右边栏",
            "Agent",
            "收起 Codex 右侧面板或标签页分屏（若已收起则保持不变）",
            ActionKind::AgentCommand {
                adapter: "codex".into(),
                command: "close-side-panel".into(),
            },
        ),
    ]
}

fn replace_antigravity_top_six_with_session_keys(assignments: &mut Vec<AgentAssignment>) {
    assignments.retain(|(slot, ..)| !(0..=5).contains(slot));
    assignments.extend(canonical_antigravity_session_top_six_assignments());
    assignments.sort_by_key(|(slot, ..)| *slot);
}

fn is_coding_agent_model_picker_starter_profile(profile_name: &str) -> bool {
    matches!(
        profile_name.trim(),
        "Antigravity" | "DeepSeek Coder (DSH)" | LOCAL_CODEX_PROFILE_NAME
    )
}

fn canonical_coding_agent_top_row_assignments() -> [AgentAssignment; 2] {
    [
        (
            0,
            "agent-subagent",
            "选择 Subagent",
            "Agent",
            "打开当前目标 Agent 的子智能体（Subagent）选择弹层，支持旋钮上下选择并短按打开",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "subagent".into(),
            },
        ),
        (
            1,
            "host-mouse-click-left",
            "鼠标左键点击",
            "鼠标控制",
            "在当前光标位置发送左键按下与抬起（CGEvent）",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "mouse-click:left".into(),
            },
        ),
    ]
}

fn replace_top_six_with_subagent_and_left_click(assignments: &mut Vec<AgentAssignment>) {
    assignments.retain(|(slot, ..)| !(0..=5).contains(slot));
    assignments.extend(canonical_coding_agent_top_row_assignments());
    assignments.sort_by_key(|(slot, ..)| *slot);
}

fn canonical_encoder_model_picker_assignments() -> [AgentAssignment; 3] {
    [
        (
            13,
            "agent-model-picker-prev",
            "选择上一模型 / 档位",
            "Agent",
            "若模型选择弹层未开则直接原位展开，并向上移动高亮项（不抢占输入框焦点）",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "model-picker-prev".into(),
            },
        ),
        (
            14,
            "agent-model-picker-next",
            "选择下一模型 / 档位",
            "Agent",
            "若模型选择弹层未开则直接原位展开，并向下移动高亮项（不抢占输入框焦点）",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "model-picker-next".into(),
            },
        ),
        (
            15,
            "agent-search",
            "搜索会话",
            "Agent",
            "打开当前目标 Agent 的会话搜索面板（Cmd+K）并进入旋钮上下选择会话",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "search".into(),
            },
        ),
    ]
}

fn replace_encoder_slots_with_model_picker(assignments: &mut Vec<AgentAssignment>) {
    assignments.retain(|(slot, ..)| !matches!(*slot, 13..=15));
    assignments.extend(canonical_encoder_model_picker_assignments());
    assignments.sort_by_key(|(slot, ..)| *slot);
}

pub fn canonical_encoder_hold_action() -> crate::draft::Action {
    crate::draft::Action {
        id: "agent-search".into(),
        name: "搜索会话".into(),
        category: "Agent".into(),
        detail: "打开当前目标 Agent 的会话搜索面板（Cmd+K）并进入旋钮上下选择会话".into(),
        payload: json!({
            "type": "agent_command",
            "adapter": "host",
            "command": "search"
        }),
    }
}

fn grokbot_starter_assignments() -> Vec<AgentAssignment> {
    vec![
        (
            6,
            "desktop-live-voice",
            "语音聊天",
            "Agent",
            "发起或挂断 Grok Bot 语音聊天（原生控件）",
            ActionKind::AgentCommand {
                adapter: "grokbot".into(),
                command: "live-voice".into(),
            },
        ),
        (
            11,
            "desktop-dictation",
            "点击听写",
            "Agent",
            "按一次开始语音输入，再按一次停止听写",
            ActionKind::AgentCommand {
                adapter: "grokbot".into(),
                command: "toggle-dictation".into(),
            },
        ),
        (
            12,
            "desktop-submit",
            "发送消息（听写后发送）",
            "提交控制",
            "听写激活时直触发送（自动停录并转写后提交），空闲时提交当前输入",
            ActionKind::AgentCommand {
                adapter: "grokbot".into(),
                command: "submit".into(),
            },
        ),
    ]
}

fn rex_starter_assignments() -> Vec<AgentAssignment> {
    [
        (0, "rex-history-back", "会话后退", "history-back"),
        (1, "rex-history-forward", "会话前进", "history-forward"),
        (2, "rex-session-prev", "上一个 Session", "session-prev"),
        (3, "rex-tab-prev", "上一个 Tab", "tab-prev"),
        (4, "rex-tab-next", "下一个 Tab", "tab-next"),
        (5, "rex-session-next", "下一个 Session", "session-next"),
        (6, "rex-next-attention", "下一条待处理", "next-attention"),
        (7, "rex-approve", "批准（预留）", "approve-reserved"),
        (8, "rex-deny", "拒绝（预留）", "deny-reserved"),
        (9, "rex-new-agent", "新建会话", "new-agent"),
        (
            11,
            "rex-dictation",
            "按住听写（预留）",
            "dictation-reserved",
        ),
        (12, "rex-submit", "发送", "submit"),
        (13, "rex-scroll-up", "向上滚动终端", "scroll-up"),
        (14, "rex-scroll-down", "向下滚动终端", "scroll-down"),
        (15, "rex-scroll-bottom", "跳到终端底部", "scroll-to-bottom"),
        (16, "rex-stick-back", "会话后退", "history-back"),
        (18, "rex-stick-forward", "会话前进", "history-forward"),
        (19, "rex-stick-continue", "继续（草稿）", "prompt:Continue"),
    ]
    .into_iter()
    .map(|(slot, id, label, command)| {
        (
            slot,
            id,
            label,
            "Agent",
            "Rex",
            ActionKind::AgentCommand {
                adapter: "rex".into(),
                command: command.into(),
            },
        )
    })
    .collect()
}

fn retired_herdr_starter_assignments() -> Vec<AgentAssignment> {
    [
        (0, "herdr-history-back", "会话后退", "history-back"),
        (1, "herdr-history-forward", "会话前进", "history-forward"),
        (2, "herdr-space-prev", "上一个 Space", "space-prev"),
        (3, "herdr-tab-prev", "上一个 Tab", "tab-prev"),
        (4, "herdr-tab-next", "下一个 Tab", "tab-next"),
        (5, "herdr-space-next", "下一个 Space", "space-next"),
        (6, "herdr-next-attention", "下一条待处理", "next-attention"),
        (7, "herdr-approve", "批准（预留）", "approve-reserved"),
        (8, "herdr-deny", "拒绝（预留）", "deny-reserved"),
        (9, "herdr-new-agent", "新建 Agent", "new-agent"),
        (
            11,
            "herdr-dictation",
            "按住听写（预留）",
            "dictation-reserved",
        ),
        (12, "herdr-submit", "发送", "submit"),
        (13, "herdr-scroll-up", "向上滚动终端", "scroll-up"),
        (14, "herdr-scroll-down", "向下滚动终端", "scroll-down"),
        (
            15,
            "herdr-scroll-bottom",
            "跳到终端底部",
            "scroll-to-bottom",
        ),
        (16, "herdr-stick-back", "会话后退", "history-back"),
        (18, "herdr-stick-forward", "会话前进", "history-forward"),
        (
            19,
            "herdr-stick-continue",
            "继续（草稿）",
            "prompt:Continue",
        ),
    ]
    .into_iter()
    .map(|(slot, id, label, command)| {
        (
            slot,
            id,
            label,
            "Agent",
            "Herdr",
            ActionKind::AgentCommand {
                adapter: "herdr".into(),
                command: command.into(),
            },
        )
    })
    .collect()
}

pub fn rex_starter_profile_id(doc: &LocalDocumentV2) -> Option<&str> {
    doc.editable.graph.profile_order.iter().find_map(|id| {
        (doc.editable.graph.profiles[id].name == "Rex"
            && doc.editable.source_refs.get(id).is_some_and(|source| {
                source["kind"] == "starter-profile" && source["preset"] == "rex"
            }))
        .then_some(id.as_str())
    })
}

fn unmodified_herdr_starter_profile(doc: &LocalDocumentV2) -> Option<(&str, &str)> {
    if rex_starter_profile_id(doc).is_some() {
        return None;
    }
    let v2_assignments = retired_herdr_starter_assignments();
    let v1_assignments: Vec<_> = v2_assignments
        .iter()
        .filter(|(slot, ..)| *slot < 16)
        .cloned()
        .collect();
    doc.editable.graph.profile_order.iter().find_map(|id| {
        let profile = doc.editable.graph.profiles.get(id)?;
        let source = doc.editable.source_refs.get(id)?;
        if profile.name != "Herdr"
            || source["kind"] != "starter-profile"
            || source["preset"] != "herdr"
        {
            return None;
        }
        let [layer_id] = profile.layer_order.as_slice() else {
            return None;
        };
        let layer = doc.editable.graph.layers.get(layer_id)?;
        if layer.name != "基础层"
            || !layer.control_settings.as_ref().is_some_and(|settings| {
                settings.joystick_mode == "logical_sectors"
                    && settings.active_sectors == 4
                    && settings.encoder_hold_action_id.is_none()
            })
            || !layer
                .controls
                .values()
                .all(|control| control.original == json!("Empty"))
        {
            return None;
        }
        let matches_v2 = layer_matches_starter_assignments(doc, layer, &v2_assignments);
        let matches_v1 = source
            .get("version")
            .is_none_or(|version| version == &json!(1))
            && layer_matches_starter_assignments(doc, layer, &v1_assignments);
        (matches_v2 || matches_v1).then_some((id.as_str(), layer_id.as_str()))
    })
}

fn unmodified_grokbot_profile(doc: &LocalDocumentV2) -> Option<(&str, &str)> {
    if rex_starter_profile_id(doc).is_some() {
        return None;
    }
    let assignments = grokbot_starter_assignments();
    doc.editable.graph.profile_order.iter().find_map(|id| {
        let profile = doc.editable.graph.profiles.get(id)?;
        let [layer_id] = profile.layer_order.as_slice() else {
            return None;
        };
        let layer = doc.editable.graph.layers.get(layer_id)?;
        (profile.name == "Grok Bot"
            && layer.name == "基础层"
            && !doc.editable.source_refs.contains_key(id)
            && layer.control_settings.as_ref().is_some_and(|settings| {
                settings.joystick_mode == "mouse"
                    && settings.active_sectors == 0
                    && settings.encoder_hold_action_id.is_none()
            })
            && layer
                .controls
                .values()
                .all(|control| control.original == json!("Empty"))
            && layer_matches_retired_starter(doc, layer, &assignments))
        .then_some((id.as_str(), layer_id.as_str()))
    })
}

fn retired_starter_specs() -> Vec<AgentProfileSpec> {
    let mut specs: Vec<AgentProfileSpec> = Vec::new();
    let mut herdr_desktop: Vec<AgentAssignment> = vec![(
        0,
        "desktop-open",
        "打开 Herdr",
        "应用",
        "dev.herdr.app",
        ActionKind::OpenApp {
            bundle_id: "dev.herdr.app".into(),
        },
    )];
    for (slot, label, key, modifiers) in [
        (1, "选择 Space / Tab", "p", vec!["command"]),
        (2, "搜索命令", "p", vec!["command", "shift"]),
        (3, "新建 Space", "n", vec!["command"]),
        (4, "新建 Tab / 终端", "t", vec!["command"]),
        (5, "向右分屏", "d", vec!["command"]),
        (6, "向下分屏", "d", vec!["command", "shift"]),
        (7, "上一个 Space", "[", vec!["command", "option"]),
        (8, "下一个 Space", "]", vec!["command", "option"]),
        (9, "上一个 Tab", "Tab", vec!["control", "shift"]),
        (10, "下一个 Tab", "Tab", vec!["control"]),
        (12, "放大 / 还原面板", "Return", vec!["command", "shift"]),
        (15, "显示 / 隐藏侧栏", "b", vec!["command"]),
        (16, "聚焦上方面板", "Up", vec!["command", "option"]),
        (17, "聚焦左方面板", "Left", vec!["command", "option"]),
        (18, "聚焦下方面板", "Down", vec!["command", "option"]),
        (19, "聚焦右方面板", "Right", vec!["command", "option"]),
    ] {
        herdr_desktop.push((
            slot,
            "herdr-desktop",
            label,
            "快捷键",
            "dev.herdr.app",
            ActionKind::Shortcut {
                key: key.into(),
                modifiers: modifiers.into_iter().map(str::to_owned).collect(),
                target: "dev.herdr.app".into(),
            },
        ));
    }
    specs.push(("Herdr", herdr_desktop));
    specs.push((
        "Herdr",
        vec![
            (
                0,
                "hd-s1",
                "聚焦 Session 1",
                "Agent",
                "herdr / session-1",
                ActionKind::FocusSession {
                    adapter: "herdr".into(),
                    session: "session-1".into(),
                },
            ),
            (
                1,
                "hd-s2",
                "聚焦 Session 2",
                "Agent",
                "herdr / session-2",
                ActionKind::FocusSession {
                    adapter: "herdr".into(),
                    session: "session-2".into(),
                },
            ),
            (
                2,
                "hd-s3",
                "聚焦 Session 3",
                "Agent",
                "herdr / session-3",
                ActionKind::FocusSession {
                    adapter: "herdr".into(),
                    session: "session-3".into(),
                },
            ),
            (
                3,
                "hd-s4",
                "聚焦 Session 4",
                "Agent",
                "herdr / session-4",
                ActionKind::FocusSession {
                    adapter: "herdr".into(),
                    session: "session-4".into(),
                },
            ),
            (
                4,
                "hd-s5",
                "聚焦 Session 5",
                "Agent",
                "herdr / session-5",
                ActionKind::FocusSession {
                    adapter: "herdr".into(),
                    session: "session-5".into(),
                },
            ),
            (
                5,
                "hd-s6",
                "聚焦 Session 6",
                "Agent",
                "herdr / session-6",
                ActionKind::FocusSession {
                    adapter: "herdr".into(),
                    session: "session-6".into(),
                },
            ),
            (
                6,
                "hd-new-ws",
                "新建工作区",
                "Agent",
                "herdr / new-workspace",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "new-workspace".into(),
                },
            ),
            (
                7,
                "hd-split-r",
                "向右分屏",
                "Agent",
                "herdr / split-right",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "split-right".into(),
                },
            ),
            (
                8,
                "hd-stack",
                "切换栈视图",
                "Agent",
                "herdr / toggle-stack",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "toggle-stack".into(),
                },
            ),
            (
                9,
                "hd-close-pane",
                "关闭当前窗格",
                "Agent",
                "herdr / close-pane",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "close-pane".into(),
                },
            ),
            (
                10,
                "hd-approve",
                "同意当前会话请求",
                "Agent",
                "herdr / approve-current",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "approve-current".into(),
                },
            ),
            (
                12,
                "hd-deny",
                "拒绝当前会话请求",
                "Agent",
                "herdr / deny-current",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "deny-current".into(),
                },
            ),
            (
                13,
                "hd-prev-session",
                "上一会话",
                "Agent",
                "herdr / prev-session",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "prev-session".into(),
                },
            ),
            (
                14,
                "hd-next-session",
                "下一会话",
                "Agent",
                "herdr / next-session",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "next-session".into(),
                },
            ),
            (
                15,
                "hd-enc-click",
                "切换窗格缩放",
                "Agent",
                "herdr / toggle-zoom",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "toggle-zoom".into(),
                },
            ),
            (
                16,
                "hd-pane-north",
                "北向分屏焦点",
                "Agent",
                "herdr / pane-north",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "pane-north".into(),
                },
            ),
            (
                17,
                "hd-pane-west",
                "西向分屏焦点",
                "Agent",
                "herdr / pane-west",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "pane-west".into(),
                },
            ),
            (
                18,
                "hd-pane-south",
                "南向分屏焦点",
                "Agent",
                "herdr / pane-south",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "pane-south".into(),
                },
            ),
            (
                19,
                "hd-pane-east",
                "东向分屏焦点",
                "Agent",
                "herdr / pane-east",
                ActionKind::AgentCommand {
                    adapter: "herdr".into(),
                    command: "pane-east".into(),
                },
            ),
        ],
    ));

    for (name, adapter, bundle) in [
        ("Qoder CN", "qoder-cn", "com.qodercn.app"),
        ("千问办公", "qwenwork", "cn.qwenwork.desktop.mac"),
    ] {
        let mut base = vec![
            (
                0,
                "desktop-open",
                "打开 / 聚焦应用",
                "应用",
                bundle,
                ActionKind::OpenApp {
                    bundle_id: bundle.into(),
                },
            ),
            (
                1,
                "desktop-input",
                "聚焦当前输入框",
                "Agent",
                bundle,
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "focus-input".into(),
                },
            ),
        ];
        if adapter == "qoder-cn" {
            base.push((
                2,
                "desktop-search",
                "搜索任务",
                "Agent",
                bundle,
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "search".into(),
                },
            ));
            base.push((
                3,
                "desktop-new",
                "新建任务",
                "Agent",
                bundle,
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "new-chat".into(),
                },
            ));
        } else {
            base.push((
                3,
                "desktop-new",
                "新建任务",
                "快捷键",
                bundle,
                ActionKind::Shortcut {
                    key: "n".into(),
                    modifiers: vec!["command".into()],
                    target: bundle.into(),
                },
            ));
            base.push((
                2,
                "desktop-search",
                "搜索全部任务",
                "快捷键",
                bundle,
                ActionKind::Shortcut {
                    key: "g".into(),
                    modifiers: vec!["command".into()],
                    target: bundle.into(),
                },
            ));
        }
        specs.push((name, base.clone()));

        let mut with_native = base;
        for (slot, id, label, command) in [
            (4, "desktop-model", "选择模型", "model"),
            (5, "desktop-effort", "调整思考力度", "effort"),
            (6, "desktop-dictation", "听写 / 语音输入", "dictation"),
            (7, "desktop-browser", "打开内置浏览器", "browser"),
            (8, "desktop-terminal", "打开终端面板", "terminal"),
        ] {
            with_native.push((
                slot,
                id,
                label,
                "Agent",
                "目标应用的原生控件；未提供时明确提示",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: command.into(),
                },
            ));
        }
        specs.push((name, with_native.clone()));

        let mut with_ptt = with_native;
        for (_, _, label, _, _, kind) in &mut with_ptt {
            if let ActionKind::AgentCommand { command, .. } = kind {
                if command == "dictation" {
                    *command = "push-to-talk".into();
                    *label = "按住说话 · 松开停止";
                }
            }
        }
        specs.push((name, with_ptt.clone()));

        let mut with_scroll = with_ptt;
        for (slot, id, label, command) in [
            (13, "desktop-scroll-up", "向上滚动对话", "scroll-up"),
            (14, "desktop-scroll-down", "向下滚动对话", "scroll-down"),
            (
                15,
                "desktop-scroll-bottom",
                "跳到底部并聚焦输入",
                "scroll-to-bottom",
            ),
        ] {
            with_scroll.push((
                slot,
                id,
                label,
                "Agent",
                "目标应用的原生对话滚动与输入框定位；不抢占非目标窗口焦点",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: command.into(),
                },
            ));
        }
        specs.push((name, with_scroll));
    }
    specs
}

fn layer_matches_retired_starter(
    doc: &LocalDocumentV2,
    layer: &crate::document::LayerNode,
    assignments: &[AgentAssignment],
) -> bool {
    let settings_ok = layer.control_settings.as_ref().is_none_or(|settings| {
        let hold_ok = match &settings.encoder_hold_action_id {
            None => true,
            Some(aid) => doc.editable.graph.actions.get(aid).is_some_and(|a| {
                (a.id == "agent-model-picker-open"
                    && a.payload.get("command").and_then(Value::as_str)
                        == Some("model-picker-open"))
                    || (a.id == "agent-search"
                        && a.payload.get("command").and_then(Value::as_str) == Some("search"))
            }),
        };
        hold_ok
            && ((settings.joystick_mode == "mouse" && settings.active_sectors == 0)
                || (settings.joystick_mode == "logical_sectors" && settings.active_sectors == 4))
    });
    settings_ok
        && layer.lighting.is_none()
        && layer
            .controls
            .values()
            .filter(|b| b.action_id.is_some())
            .count()
            == assignments.len()
        && assignments
            .iter()
            .all(|(slot, id, name, category, detail, kind)| {
                layer
                    .controls
                    .values()
                    .find(|b| b.logical_control == format!("logical-{slot}"))
                    .and_then(|b| b.action_id.as_ref())
                    .and_then(|aid| doc.editable.graph.actions.get(aid))
                    .is_some_and(|action| {
                        action.id == *id
                            && action.name == *name
                            && action.category == *category
                            && action.detail == *detail
                            && serde_json::to_value(kind).ok().as_ref() == Some(&action.payload)
                    })
            })
}

fn retired_unmodified_starter_profile_ids(doc: &LocalDocumentV2) -> Vec<String> {
    let retired_specs = retired_starter_specs();
    doc.editable
        .graph
        .profiles
        .iter()
        .filter_map(|(pid, p)| {
            if !matches!(p.name.as_str(), "Qoder CN" | "千问办公" | "Herdr")
                || p.layer_order.len() != 1
            {
                return None;
            }
            let layer = doc.editable.graph.layers.get(&p.layer_order[0])?;
            if p.name == "Herdr"
                && (layer.name != "基础层"
                    || layer
                        .controls
                        .values()
                        .any(|control| control.original != json!("Empty")))
            {
                return None;
            }
            let is_unmodified_empty =
                p.name != "Herdr" && layer_matches_retired_starter(doc, layer, &[]);
            let matches_canonical = retired_specs
                .iter()
                .filter(|(name, _)| *name == p.name.as_str())
                .any(|(_, assignments)| layer_matches_retired_starter(doc, layer, assignments));
            (is_unmodified_empty || matches_canonical).then(|| pid.clone())
        })
        .collect()
}

fn has_retired_unmodified_starter_profiles(doc: &LocalDocumentV2) -> bool {
    !retired_unmodified_starter_profile_ids(doc).is_empty()
}

/// Whether desktop startup can skip installing and migrating the starter profiles.
/// Customized bindings do not need to match the current defaults.
pub fn starter_profiles_up_to_date(doc: &LocalDocumentV2) -> bool {
    if has_retired_unmodified_starter_profiles(doc) {
        return false;
    }
    let profiles = &doc.editable.graph.profiles;
    let Some((local_id, local)) = profiles
        .iter()
        .find(|(_, p)| p.name == LOCAL_CODEX_PROFILE_NAME)
    else {
        return false;
    };
    if local_codex_profile_needs_starter_slot_migration(doc, local_id)
        || has_explicit_stale_codex_starter_version(doc, local_id)
        || local.layer_order.first().is_some_and(|lid| {
            local_codex_layer_needs_copy_deeplink_slot7_migration(doc, local_id, lid)
                || coding_agent_layer_needs_encoder_migration(doc, LOCAL_CODEX_PROFILE_NAME, lid)
                || local_codex_layer_needs_joystick_migration(doc, local_id, lid)
        })
    {
        return false;
    }

    // Check every profile, including duplicates that a canonical name lookup could skip.
    if profiles.keys().any(|pid| {
        starter_profile_needs_hardware_mouse_migration(doc, pid)
            || starter_profile_needs_legacy_spec_migration(doc, pid)
    }) {
        return false;
    }

    CANONICAL_DESKTOP_AGENT_PROFILES.into_iter().all(|name| {
        profiles.iter().any(|(pid, profile)| {
            if profile.name.trim() != name {
                return false;
            }
            match name {
                "Rex" => rex_starter_profile_id(doc) == Some(pid),
                "Codex" => profile
                    .layer_order
                    .iter()
                    .any(|lid| doc.is_protected_oai_layer(lid)),
                "Antigravity" => profile.layer_order.first().is_some_and(|lid| {
                    !antigravity_layer_needs_starter_slot_migration(doc, lid)
                        && !antigravity_layer_needs_sidebar_scroll_joystick_migration(doc, lid)
                        && !coding_agent_layer_needs_encoder_migration(doc, name, lid)
                }),
                "DeepSeek Coder (DSH)" => profile
                    .layer_order
                    .first()
                    .is_some_and(|lid| !coding_agent_layer_needs_encoder_migration(doc, name, lid)),
                _ => true,
            }
        })
    })
}

pub fn install_agent_starter_profiles(draft: &mut Draft) -> Result<Vec<String>, String> {
    let (specs, legacy_specs) = agent_starter_specs();
    let mut created_ids = Vec::new();
    let mut work = draft.clone();
    let mut seed = crate::demo().map_err(|e| format!("{e:?}"))?;
    if let Some(read_at) = draft.document.origin["config"]["read_at"].as_u64() {
        seed.read_at = read_at;
    }
    if draft.document.origin["kind"] == "synthetic-local"
        && draft.document.origin["config"]
            == serde_json::to_value(&seed).map_err(|e| e.to_string())?
    {
        for mut current in draft.config.profiles.clone() {
            let Some(pid) = current.id.as_str().map(str::to_owned) else {
                continue;
            };
            let Some(source) = draft.document.editable.source_refs.get(&pid) else {
                continue;
            };
            if source["kind"] != "source-profile" {
                continue;
            }
            let Some(original) = seed.profiles.iter().find(|p| p.id == source["source_id"]) else {
                continue;
            };
            let node = &draft.document.editable.graph.profiles[&pid];
            if node.layer_order.iter().any(|lid| {
                let l = &draft.document.editable.graph.layers[lid];
                l.lighting.is_some()
                    || l.control_settings.is_some()
                    || l.controls.values().any(|b| b.action_id.is_some())
            }) {
                continue;
            }
            current.id = original.id.clone();
            current.index = original.index;
            for (layer, lid) in current.layers.iter_mut().zip(&node.layer_order) {
                layer.id = draft
                    .document
                    .editable
                    .source_refs
                    .get(lid)
                    .map(|r| r["source_id"].clone())
                    .unwrap_or(Value::Null);
            }
            if serde_json::to_value(current).ok() == serde_json::to_value(original).ok() {
                work.delete_profile(&pid)?;
            }
        }
    }
    for pid in retired_unmodified_starter_profile_ids(&work.document) {
        work.delete_profile(&pid)?;
    }
    let migrated_rex_id = if let Some((profile, layer)) =
        unmodified_herdr_starter_profile(&work.document)
            .map(|(profile, layer)| (profile.to_owned(), layer.to_owned()))
    {
        for (slot, ..) in retired_herdr_starter_assignments() {
            work.unassign(&json!(profile), &json!(layer), slot)?;
        }
        work.rename_profile(&profile, "Rex")?;
        Some((profile, layer))
    } else if let Some((profile, layer)) = unmodified_grokbot_profile(&work.document)
        .map(|(profile, layer)| (profile.to_owned(), layer.to_owned()))
    {
        for (slot, ..) in grokbot_starter_assignments() {
            work.unassign(&json!(profile), &json!(layer), slot)?;
        }
        work.rename_profile(&profile, "Rex")?;
        Some((profile, layer))
    } else {
        None
    };
    for (profile_name, assignments) in specs {
        let is_native_oai_profile = matches!(profile_name, "Codex");
        let existing_id = if profile_name == "Rex" {
            if let Some(id) = rex_starter_profile_id(&work.document).map(str::to_owned) {
                created_ids.push(id);
                continue;
            }
            None
        } else {
            work.document
                .editable
                .graph
                .profiles
                .iter()
                .find(|(_, p)| p.name == profile_name)
                .map(|(id, _)| id.clone())
        };
        let pid = if let Some(pid) = existing_id {
            let p = &work.document.editable.graph.profiles[&pid];
            if is_native_oai_profile
                && p.layer_order
                    .iter()
                    .any(|lid| work.document.is_protected_oai_layer(lid))
            {
                created_ids.push(pid);
                continue;
            }
            let already_current = p.layer_order.len() == 1 && {
                let layer = &work.document.editable.graph.layers[&p.layer_order[0]];
                layer_has_expected_starter_joystick(profile_name, layer)
                    && layer_matches_starter_assignments(&work.document, layer, &assignments)
            };
            let can_upgrade = !already_current
                && if profile_name == LOCAL_CODEX_PROFILE_NAME {
                    local_codex_profile_needs_starter_slot_migration(&work.document, &pid)
                        || starter_profile_needs_hardware_mouse_migration(&work.document, &pid)
                } else {
                    starter_profile_needs_hardware_mouse_migration(&work.document, &pid)
                        || (p.layer_order.len() == 1
                            && ((is_native_oai_profile
                                && work.document.editable.graph.layers[&p.layer_order[0]].name
                                    == "基础层")
                                || legacy_specs
                                    .iter()
                                    .filter(|(name, _)| *name == profile_name)
                                    .any(|(_, old)| {
                                        layer_matches_starter_assignments(
                                            &work.document,
                                            &work.document.editable.graph.layers[&p.layer_order[0]],
                                            old,
                                        )
                                    })))
                };
            let first_lid = p.layer_order.first().cloned();
            if !can_upgrade {
                let ag_version_before = if profile_name == "Antigravity" {
                    antigravity_starter_version(&work.document, &pid)
                } else {
                    0
                };
                if profile_name == "Antigravity" {
                    if let Some(lid) = first_lid.clone() {
                        if antigravity_layer_needs_starter_slot_migration(&work.document, &lid) {
                            let slot_aid = |doc: &LocalDocumentV2, slot: &str| -> Option<String> {
                                doc.editable
                                    .graph
                                    .layers
                                    .get(&lid)?
                                    .controls
                                    .values()
                                    .find(|b| b.logical_control == slot)
                                    .and_then(|b| b.action_id.clone())
                            };
                            let aid7 = slot_aid(&work.document, "logical-7");
                            let aid8 = slot_aid(&work.document, "logical-8");
                            let aid9 = slot_aid(&work.document, "logical-9");
                            let aid10 = slot_aid(&work.document, "logical-10");
                            let aid11 = slot_aid(&work.document, "logical-11");
                            let aid12 = slot_aid(&work.document, "logical-12");
                            work.mutate(|doc| {
                                if let Some(id7) = &aid7 {
                                    let is_base_layer = !doc.is_protected_oai_layer(&lid)
                                        && doc
                                            .editable
                                            .graph
                                            .layers
                                            .get(&lid)
                                            .is_some_and(|l| l.name == "基础层");
                                    let slot7_archive_migration_pending = ag_version_before
                                        < ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7;
                                    let should_update_7 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id7)
                                        .is_some_and(|a| {
                                            (a.id == "desktop-browser"
                                                && a.payload.get("command").and_then(Value::as_str)
                                                    == Some("browser"))
                                                || (is_base_layer
                                                    && is_unmodified_antigravity_focus_input_slot7(
                                                        a,
                                                    ))
                                                || (is_base_layer
                                                    && slot7_archive_migration_pending
                                                    && is_unmodified_antigravity_archive_slot7(a))
                                        });
                                    if should_update_7 {
                                        let (_, id, name, category, detail, kind) =
                                            canonical_antigravity_copy_conversation_id_slot7();
                                        let new_action = crate::draft::Action {
                                            id: id.into(),
                                            name: name.into(),
                                            category: category.into(),
                                            detail: detail.into(),
                                            payload: serde_json::to_value(kind)
                                                .map_err(|e| e.to_string())?,
                                        };
                                        rebind_starter_slot_action(
                                            doc,
                                            &lid,
                                            "logical-7",
                                            new_action,
                                        );
                                        stamp_antigravity_starter_version(doc, &pid);
                                    }
                                }
                                if let Some(id8) = &aid8 {
                                    let should_update_8 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id8)
                                        .is_some_and(is_unmodified_antigravity_terminal_slot8);
                                    if should_update_8 {
                                        let new_action = crate::draft::Action {
                                            id: "desktop-browser".into(),
                                            name: "打开内置浏览器".into(),
                                            category: "Agent".into(),
                                            detail: "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）"
                                                .into(),
                                            payload: serde_json::to_value(
                                                ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "browser".into(),
                                                },
                                            )
                                            .map_err(|e| e.to_string())?,
                                        };
                                        rebind_starter_slot_action(
                                            doc,
                                            &lid,
                                            "logical-8",
                                            new_action,
                                        );
                                    }
                                }
                                if let Some(id9) = &aid9 {
                                    let should_update_9 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id9)
                                        .is_some_and(is_unmodified_antigravity_split_slot9);
                                    if should_update_9 {
                                        let new_action = crate::draft::Action {
                                            id: "desktop-side-question".into(),
                                            name: "打开 Side Question".into(),
                                            category: "Agent".into(),
                                            detail:
                                                "打开 Antigravity Side Question 侧栏提问并聚焦输入框"
                                                    .into(),
                                            payload: serde_json::to_value(
                                                ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "side-question".into(),
                                                },
                                            )
                                            .map_err(|e| e.to_string())?,
                                        };
                                        rebind_starter_slot_action(
                                            doc,
                                            &lid,
                                            "logical-9",
                                            new_action,
                                        );
                                    }
                                }
                                if let Some(id10) = &aid10 {
                                    let should_update_10 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id10)
                                        .is_some_and(|a| {
                                            (a.id == "desktop-input"
                                                && a.payload.get("command").and_then(Value::as_str)
                                                    == Some("focus-input"))
                                                || (a.id == "desktop-dictation"
                                                    && matches!(
                                                        a.payload
                                                            .get("command")
                                                            .and_then(Value::as_str),
                                                        Some("push-to-talk" | "dictation")
                                                    ))
                                        });
                                    if should_update_10 {
                                        if let Some(a10) = doc.editable.graph.actions.get_mut(id10)
                                        {
                                            a10.id = "desktop-new-project-chat".into();
                                            a10.name = "在项目中新建会话".into();
                                            a10.category = "Agent".into();
                                            a10.detail =
                                                "在当前或最近项目中新建会话（New Conversation in Project）"
                                                    .into();
                                            a10.payload =
                                                serde_json::to_value(ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "new-conversation-in-project".into(),
                                                })
                                                .map_err(|e| e.to_string())?;
                                        }
                                    }
                                }
                                if let Some(id11) = &aid11 {
                                    let should_update_11 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id11)
                                        .is_some_and(|a| {
                                            a.id == "desktop-dictation-r"
                                                && matches!(
                                                    a.payload
                                                        .get("command")
                                                        .and_then(Value::as_str),
                                                    Some("push-to-talk" | "dictation")
                                                )
                                        });
                                    if should_update_11 {
                                        if let Some(a11) = doc.editable.graph.actions.get_mut(id11)
                                        {
                                            a11.id = "desktop-dictation".into();
                                            a11.name = "按住说话 · 松开停止".into();
                                            a11.category = "Agent".into();
                                            a11.detail =
                                                "按住启动听写（Record Audio / Ctrl+M），松开自动停止"
                                                    .into();
                                            a11.payload =
                                                serde_json::to_value(ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "push-to-talk".into(),
                                                })
                                                .map_err(|e| e.to_string())?;
                                        }
                                    }
                                }
                                if let Some(id12) = &aid12 {
                                    let should_update_12 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id12)
                                        .is_some_and(|a| {
                                            a.id == "desktop-submit"
                                                && a.payload.get("command").and_then(Value::as_str)
                                                    == Some("submit")
                                        });
                                    if should_update_12 {
                                        if let Some(a12) = doc.editable.graph.actions.get_mut(id12)
                                        {
                                            a12.detail =
                                                "若听写激活则先停并确认停止，再聚焦输入区按 Cmd+Enter 提交"
                                                    .into();
                                        }
                                    }
                                }
                                Ok(())
                            })?;
                        }
                    }
                }
                if let Some(lid) = first_lid {
                    if profile_name == "Antigravity"
                        && antigravity_layer_needs_session_top_six_migration(&work.document, &lid)
                    {
                        for slot in 0..=5u32 {
                            work.unassign(&json!(pid), &json!(lid), slot)?;
                        }
                        for (slot, id, name, category, detail, kind) in
                            canonical_antigravity_session_top_six_assignments()
                        {
                            let action = crate::draft::Action {
                                id: id.into(),
                                name: name.into(),
                                category: category.into(),
                                detail: detail.into(),
                                payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                            };
                            work.assign(&json!(pid), &json!(lid), slot, action)?;
                        }
                    }
                    if profile_name == "Antigravity"
                        && antigravity_layer_needs_side_panel_joystick_migration(
                            &work.document,
                            &lid,
                        )
                    {
                        for slot in 16..=19u32 {
                            work.unassign(&json!(pid), &json!(lid), slot)?;
                        }
                        let existing_hold = work
                            .document
                            .editable
                            .graph
                            .layers
                            .get(&lid)
                            .and_then(|l| l.control_settings.as_ref())
                            .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                            .and_then(|aid| work.document.editable.graph.actions.get(aid))
                            .cloned();
                        work.set_control_settings(
                            &pid,
                            &lid,
                            crate::control_settings::ControlSettings {
                                joystick_mode: "logical_sectors".into(),
                                active_sectors: 4,
                                encoder_hold_action_id: None,
                            },
                        )?;
                        if let Some(hold_action) = existing_hold {
                            work.assign_encoder_hold(&json!(pid), &json!(lid), hold_action)?;
                        }
                        for (slot, id, name, category, detail, kind) in
                            canonical_antigravity_joystick_assignments()
                        {
                            let action = crate::draft::Action {
                                id: id.into(),
                                name: name.into(),
                                category: category.into(),
                                detail: detail.into(),
                                payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                            };
                            work.assign(&json!(pid), &json!(lid), slot, action)?;
                        }
                        work.mutate(|doc| {
                            stamp_antigravity_starter_version(doc, &pid);
                            Ok(())
                        })?;
                    }
                    let grouping_migration_pending =
                        ag_version_before < ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK;
                    if profile_name == "Antigravity"
                        && antigravity_layer_needs_sidebar_scroll_joystick_migration_with_pending(
                            &work.document,
                            &lid,
                            grouping_migration_pending,
                        )
                    {
                        let slot_aid = |doc: &LocalDocumentV2, slot: &str| -> Option<String> {
                            doc.editable
                                .graph
                                .layers
                                .get(&lid)?
                                .controls
                                .values()
                                .find(|b| b.logical_control == slot)
                                .and_then(|b| b.action_id.clone())
                        };
                        let aid16 = slot_aid(&work.document, "logical-16");
                        let aid18 = slot_aid(&work.document, "logical-18");
                        let joystick = canonical_antigravity_joystick_assignments();
                        work.mutate(|doc| {
                            if let Some(id16) = &aid16 {
                                if doc.editable.graph.actions.get(id16).is_some_and(|a| {
                                    is_unmodified_antigravity_scroll_up_slot16(a)
                                        || (grouping_migration_pending
                                            && is_unmodified_antigravity_sidebar_scroll_up_slot16(
                                                a,
                                            ))
                                }) {
                                    let (_, id, name, category, detail, kind) = &joystick[0];
                                    let new_action = crate::draft::Action {
                                        id: (*id).into(),
                                        name: (*name).into(),
                                        category: (*category).into(),
                                        detail: (*detail).into(),
                                        payload: serde_json::to_value(kind)
                                            .map_err(|e| e.to_string())?,
                                    };
                                    rebind_starter_slot_action(doc, &lid, "logical-16", new_action);
                                }
                            }
                            if let Some(id18) = &aid18 {
                                if doc.editable.graph.actions.get(id18).is_some_and(|a| {
                                    is_unmodified_antigravity_scroll_down_slot18(a)
                                        || (grouping_migration_pending
                                            && is_unmodified_antigravity_sidebar_scroll_down_slot18(
                                                a,
                                            ))
                                }) {
                                    let (_, id, name, category, detail, kind) = &joystick[2];
                                    let new_action = crate::draft::Action {
                                        id: (*id).into(),
                                        name: (*name).into(),
                                        category: (*category).into(),
                                        detail: (*detail).into(),
                                        payload: serde_json::to_value(kind)
                                            .map_err(|e| e.to_string())?,
                                    };
                                    rebind_starter_slot_action(doc, &lid, "logical-18", new_action);
                                }
                            }
                            stamp_antigravity_starter_version(doc, &pid);
                            Ok(())
                        })?;
                    }
                    if profile_name == "Antigravity"
                        && has_explicit_stale_antigravity_starter_version(&work.document, &pid)
                    {
                        work.mutate(|doc| {
                            stamp_antigravity_starter_version(doc, &pid);
                            Ok(())
                        })?;
                    }
                    if profile_name == LOCAL_CODEX_PROFILE_NAME {
                        if local_codex_layer_needs_copy_deeplink_slot7_migration(
                            &work.document,
                            &pid,
                            &lid,
                        ) {
                            let (_, id, name, category, detail, kind) =
                                canonical_codex_copy_deeplink_slot7();
                            let new_action = crate::draft::Action {
                                id: id.into(),
                                name: name.into(),
                                category: category.into(),
                                detail: detail.into(),
                                payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                            };
                            work.mutate(|doc| {
                                rebind_starter_slot_action(doc, &lid, "logical-7", new_action);
                                stamp_codex_starter_version(doc, &pid);
                                if doc.editable.graph.layers.get(&lid).is_some_and(|layer| {
                                    layer_has_expected_starter_joystick(
                                        LOCAL_CODEX_PROFILE_NAME,
                                        layer,
                                    )
                                }) {
                                    stamp_local_codex_starter_version(doc, &pid);
                                }
                                Ok(())
                            })?;
                        } else if has_explicit_stale_codex_starter_version(&work.document, &pid) {
                            work.mutate(|doc| {
                                stamp_codex_starter_version(doc, &pid);
                                Ok(())
                            })?;
                        }
                    }
                    if coding_agent_layer_needs_cockpit_top_six_migration(
                        &work.document,
                        profile_name,
                        &lid,
                    ) {
                        for slot in 0..=5u32 {
                            work.unassign(&json!(pid), &json!(lid), slot)?;
                        }
                        let replacement_top_six: Vec<AgentAssignment> =
                            if profile_name == LOCAL_CODEX_PROFILE_NAME {
                                canonical_codex_session_top_six_assignments().into()
                            } else {
                                canonical_coding_agent_top_row_assignments().into()
                            };
                        for (slot, id, name, category, detail, kind) in replacement_top_six {
                            let action = crate::draft::Action {
                                id: id.into(),
                                name: name.into(),
                                category: category.into(),
                                detail: detail.into(),
                                payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                            };
                            work.assign(&json!(pid), &json!(lid), slot, action)?;
                        }
                        let clear_preset_sectors = work
                            .document
                            .editable
                            .graph
                            .layers
                            .get(&lid)
                            .is_some_and(|layer| {
                                layer.control_settings.as_ref().is_some_and(|cs| {
                                    cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4
                                }) && (16..=19u32).all(|slot| {
                                    let logical = format!("logical-{slot}");
                                    layer
                                        .controls
                                        .values()
                                        .find(|b| b.logical_control == logical)
                                        .and_then(|b| b.action_id.as_ref())
                                        .and_then(|aid| {
                                            work.document.editable.graph.actions.get(aid)
                                        })
                                        .is_none_or(|a| {
                                            a.id.starts_with("ag-")
                                                || a.id.starts_with("navigate-")
                                                || a.id.starts_with("desktop-")
                                                || a.id.starts_with("codex-")
                                                || a.id.starts_with("host-mouse-")
                                        })
                                })
                            });
                        if clear_preset_sectors {
                            for slot in 16..=19u32 {
                                work.unassign(&json!(pid), &json!(lid), slot)?;
                            }
                            let existing_hold = work
                                .document
                                .editable
                                .graph
                                .layers
                                .get(&lid)
                                .and_then(|l| l.control_settings.as_ref())
                                .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                                .and_then(|aid| work.document.editable.graph.actions.get(aid))
                                .cloned();
                            work.set_control_settings(
                                &pid,
                                &lid,
                                crate::control_settings::ControlSettings {
                                    joystick_mode: "mouse".into(),
                                    active_sectors: 0,
                                    encoder_hold_action_id: None,
                                },
                            )?;
                            if let Some(hold_action) = existing_hold {
                                work.assign_encoder_hold(&json!(pid), &json!(lid), hold_action)?;
                            }
                        }
                    }
                    if profile_name == LOCAL_CODEX_PROFILE_NAME
                        && local_codex_layer_needs_joystick_migration(&work.document, &pid, &lid)
                    {
                        for slot in 16..=19u32 {
                            work.unassign(&json!(pid), &json!(lid), slot)?;
                        }
                        let existing_hold = work
                            .document
                            .editable
                            .graph
                            .layers
                            .get(&lid)
                            .and_then(|l| l.control_settings.as_ref())
                            .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                            .and_then(|aid| work.document.editable.graph.actions.get(aid))
                            .cloned();
                        work.set_control_settings(
                            &pid,
                            &lid,
                            crate::control_settings::ControlSettings {
                                joystick_mode: "logical_sectors".into(),
                                active_sectors: 4,
                                encoder_hold_action_id: None,
                            },
                        )?;
                        if let Some(hold_action) = existing_hold {
                            work.assign_encoder_hold(&json!(pid), &json!(lid), hold_action)?;
                        }
                        for (slot, id, name, category, detail, kind) in
                            canonical_codex_joystick_assignments()
                        {
                            let action = crate::draft::Action {
                                id: id.into(),
                                name: name.into(),
                                category: category.into(),
                                detail: detail.into(),
                                payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                            };
                            work.assign(&json!(pid), &json!(lid), slot, action)?;
                        }
                        work.mutate(|doc| {
                            stamp_local_codex_starter_version(doc, &pid);
                            Ok(())
                        })?;
                    }
                    if coding_agent_layer_needs_encoder_migration(
                        &work.document,
                        profile_name,
                        &lid,
                    ) {
                        for (slot, id, name, category, detail, kind) in
                            canonical_encoder_model_picker_assignments()
                        {
                            let action = crate::draft::Action {
                                id: id.into(),
                                name: name.into(),
                                category: category.into(),
                                detail: detail.into(),
                                payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                            };
                            work.assign(&json!(pid), &json!(lid), slot, action)?;
                        }
                        work.assign_encoder_hold(
                            &json!(pid),
                            &json!(lid),
                            canonical_encoder_hold_action(),
                        )?;
                    }
                }
                created_ids.push(pid);
                continue;
            }
            let lid = p.layer_order[0].clone();
            work.mutate(|doc| {
                let mut removed = std::collections::BTreeSet::new();
                let layer = doc.editable.graph.layers.get_mut(&lid).unwrap();
                if let Some(cs) = &mut layer.control_settings {
                    if let Some(hid) = cs.encoder_hold_action_id.take() {
                        removed.insert(hid);
                    }
                }
                for binding in layer.controls.values_mut() {
                    if let Some(id) = binding.action_id.take() {
                        removed.insert(id);
                    }
                }
                for id in removed {
                    if !doc.layer_references_action(&id)
                        && crate::multi::parent_references(doc, &id).is_empty()
                    {
                        doc.editable.graph.actions.remove(&id);
                        doc.editable.source_refs.remove(&id);
                    }
                }
                Ok(())
            })?;
            pid
        } else if let Some((profile, _)) =
            migrated_rex_id.as_ref().filter(|_| profile_name == "Rex")
        {
            profile.clone()
        } else {
            work.create_profile(profile_name)?
        };
        let lid = work.document.editable.graph.profiles[&pid].layer_order[0].clone();
        if is_native_oai_profile {
            work.mutate(|doc| {
                let layer = doc
                    .editable
                    .graph
                    .layers
                    .get_mut(&lid)
                    .ok_or_else(|| "层不存在".to_owned())?;
                layer.name = "ChatGPT".into();
                layer.lighting = None;
                layer.control_settings = None;
                let old_control_ids = std::mem::take(&mut layer.control_order);
                for cid in old_control_ids {
                    doc.editable.source_refs.remove(&cid);
                }
                layer.controls.clear();
                for (slot, token) in crate::OFFICIAL_OAI_KEY_TOKENS
                    .iter()
                    .chain(crate::OFFICIAL_OAI_ENCODER_TOKENS.iter())
                    .enumerate()
                {
                    let bid = crate::document::new_id();
                    layer.control_order.push(bid.clone());
                    layer.controls.insert(
                        bid,
                        crate::document::BindingNode {
                            logical_control: format!("logical-{slot}"),
                            original: serde_json::to_value(crate::Binding::Unknown(Value::String(
                                (*token).into(),
                            )))
                            .map_err(|e| e.to_string())?,
                            action_id: None,
                        },
                    );
                }
                Ok(())
            })?;
            created_ids.push(pid);
            continue;
        }
        let (joystick_mode, active_sectors) = starter_joystick_defaults(profile_name);
        work.set_control_settings(
            &pid,
            &lid,
            crate::control_settings::ControlSettings {
                joystick_mode: joystick_mode.into(),
                active_sectors,
                encoder_hold_action_id: None,
            },
        )?;
        work.mutate(|doc| {
            if profile_name == "Rex" {
                doc.editable.source_refs.insert(
                    pid.clone(),
                    json!({"kind":"starter-profile", "preset":"rex", "version":1}),
                );
            }
            if profile_name == "Antigravity" {
                stamp_antigravity_starter_version(doc, &pid);
            }
            if profile_name == LOCAL_CODEX_PROFILE_NAME {
                stamp_codex_starter_version(doc, &pid);
                stamp_local_codex_starter_version(doc, &pid);
            }
            let p = doc
                .editable
                .graph
                .profiles
                .get(&pid)
                .ok_or_else(|| "配置不存在".to_owned())?;
            if !p.layer_order.iter().any(|id| id == &lid) {
                return Err("层不属于所选配置".into());
            }
            if doc.is_protected_oai_layer(&lid) {
                return Err("受保护宿主层（原生 OAI）不支持修改按键映射".into());
            }
            for (slot, id, name, category, detail, kind) in assignments {
                let action = crate::draft::Action {
                    id: id.into(),
                    name: name.into(),
                    category: category.into(),
                    detail: detail.into(),
                    payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                };
                action.validate()?;
                let layer = doc
                    .editable
                    .graph
                    .layers
                    .get_mut(&lid)
                    .ok_or_else(|| "层不存在".to_owned())?;
                let logical = format!("logical-{slot}");
                let binding = layer
                    .controls
                    .values_mut()
                    .find(|b| b.logical_control == logical)
                    .ok_or_else(|| "控件不存在".to_owned())?;
                if binding
                    .action_id
                    .as_ref()
                    .and_then(|aid| doc.editable.graph.actions.get(aid))
                    == Some(&action)
                {
                    continue;
                }
                let new_aid = crate::document::new_id();
                let old = binding.action_id.replace(new_aid.clone());
                doc.editable.graph.actions.insert(new_aid, action);
                if let Some(old) = old {
                    if !doc.editable.graph.actions.get(&old).is_some_and(|a| {
                        crate::macro_library::is_local_macro(a) || crate::multi::is_local_multi(a)
                    }) && crate::multi::parent_references(doc, &old).is_empty()
                        && !doc.layer_references_action(&old)
                    {
                        doc.editable.graph.actions.remove(&old);
                        doc.editable.source_refs.remove(&old);
                    }
                }
            }
            Ok(())
        })?;
        if is_coding_agent_model_picker_starter_profile(profile_name) {
            work.assign_encoder_hold(&json!(pid), &json!(lid), canonical_encoder_hold_action())?;
        }
        created_ids.push(pid);
    }
    draft.mutate(|doc| {
        doc.editable = work.document.editable;
        Ok(created_ids)
    })
}

fn layer_matches_starter_assignments(
    doc: &LocalDocumentV2,
    layer: &crate::document::LayerNode,
    assignments: &[AgentAssignment],
) -> bool {
    let hold_ok = layer.control_settings.as_ref().is_none_or(|settings| {
        match &settings.encoder_hold_action_id {
            None => true,
            Some(aid) => doc.editable.graph.actions.get(aid).is_some_and(|a| {
                (a.id == "agent-model-picker-open"
                    && a.payload.get("command").and_then(Value::as_str)
                        == Some("model-picker-open"))
                    || (a.id == "agent-search"
                        && a.payload.get("command").and_then(Value::as_str) == Some("search"))
            }),
        }
    });
    hold_ok
        && layer.lighting.is_none()
        && layer.control_settings.as_ref().is_some_and(|settings| {
            (settings.joystick_mode == "mouse" && settings.active_sectors == 0)
                || (settings.joystick_mode == "logical_sectors" && settings.active_sectors == 4)
        })
        && layer
            .controls
            .values()
            .filter(|b| b.action_id.is_some())
            .count()
            == assignments.len()
        && assignments
            .iter()
            .all(|(slot, id, name, category, detail, kind)| {
                layer
                    .controls
                    .values()
                    .find(|b| b.logical_control == format!("logical-{slot}"))
                    .and_then(|b| b.action_id.as_ref())
                    .and_then(|aid| doc.editable.graph.actions.get(aid))
                    .is_some_and(|action| {
                        action.id == *id
                            && action.name == *name
                            && action.category == *category
                            && action.detail == *detail
                            && serde_json::to_value(kind).ok().as_ref() == Some(&action.payload)
                    })
            })
}

fn local_codex_profile_needs_starter_slot_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
) -> bool {
    let Some(profile) = doc.editable.graph.profiles.get(profile_id) else {
        return false;
    };
    if profile.name != LOCAL_CODEX_PROFILE_NAME || profile.layer_order.len() != 1 {
        return false;
    }
    let lid = &profile.layer_order[0];
    let Some(layer) = doc.editable.graph.layers.get(lid) else {
        return false;
    };
    let (specs, legacy_specs) = agent_starter_specs();
    let already_current = layer_has_expected_starter_joystick(LOCAL_CODEX_PROFILE_NAME, layer)
        && specs
            .iter()
            .filter(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
            .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments));
    if layer.name != "基础层" || already_current {
        return false;
    }
    if local_codex_layer_needs_joystick_migration(doc, profile_id, lid) {
        let mut pre_joystick: Vec<_> = specs
            .iter()
            .find(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
            .map(|(_, a)| a.clone())
            .unwrap_or_default();
        pre_joystick.retain(|(slot, ..)| *slot < 16);
        if layer_matches_starter_assignments(doc, layer, &pre_joystick) {
            return true;
        }
    }
    legacy_specs
        .iter()
        .filter(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
        .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments))
}

fn starter_joystick_defaults(profile_name: &str) -> (&'static str, u32) {
    if matches!(
        profile_name,
        "Antigravity" | "Cursor" | "Rex" | LOCAL_CODEX_PROFILE_NAME
    ) {
        ("logical_sectors", 4)
    } else {
        ("mouse", 0)
    }
}

fn layer_has_expected_starter_joystick(
    profile_name: &str,
    layer: &crate::document::LayerNode,
) -> bool {
    let (mode, sectors) = starter_joystick_defaults(profile_name);
    layer.control_settings.as_ref().is_some_and(|settings| {
        settings.joystick_mode == mode && settings.active_sectors == sectors
    })
}

fn starter_profile_needs_hardware_mouse_migration(doc: &LocalDocumentV2, profile_id: &str) -> bool {
    let Some(profile) = doc.editable.graph.profiles.get(profile_id) else {
        return false;
    };
    if profile.name == "Codex"
        || starter_joystick_defaults(&profile.name).0 != "mouse"
        || profile.layer_order.len() != 1
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(&profile.layer_order[0]) else {
        return false;
    };
    if !layer
        .control_settings
        .as_ref()
        .is_some_and(|cs| cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4)
    {
        return false;
    }
    let (specs, legacy_specs) = agent_starter_specs();
    specs
        .iter()
        .chain(legacy_specs.iter())
        .filter(|(name, _)| *name == profile.name)
        .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments))
}

fn starter_profile_needs_legacy_spec_migration(doc: &LocalDocumentV2, profile_id: &str) -> bool {
    let Some(profile) = doc.editable.graph.profiles.get(profile_id) else {
        return false;
    };
    if profile.name == "Codex" || profile.layer_order.len() != 1 {
        return false;
    }
    let lid = &profile.layer_order[0];
    let Some(layer) = doc.editable.graph.layers.get(lid) else {
        return false;
    };
    if layer.name != "基础层" {
        return false;
    }
    if coding_agent_layer_needs_cockpit_top_six_migration(doc, &profile.name, lid) {
        return true;
    }
    if profile.name == "Antigravity"
        && (antigravity_layer_needs_session_top_six_migration(doc, lid)
            || antigravity_layer_needs_side_panel_joystick_migration(doc, lid)
            || antigravity_layer_needs_sidebar_scroll_joystick_migration(doc, lid)
            || has_explicit_stale_antigravity_starter_version(doc, profile_id))
    {
        return true;
    }
    if profile.name == LOCAL_CODEX_PROFILE_NAME {
        return local_codex_profile_needs_starter_slot_migration(doc, profile_id)
            || local_codex_layer_needs_copy_deeplink_slot7_migration(doc, profile_id, lid)
            || has_explicit_stale_codex_starter_version(doc, profile_id)
            || local_codex_layer_needs_joystick_migration(doc, profile_id, lid);
    }
    let (specs, legacy_specs) = agent_starter_specs();
    let already_current = layer_has_expected_starter_joystick(&profile.name, layer)
        && specs
            .iter()
            .filter(|(name, _)| *name == profile.name)
            .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments));
    !already_current
        && legacy_specs
            .iter()
            .filter(|(name, _)| *name == profile.name)
            .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments))
}

fn rebind_starter_slot_action(
    doc: &mut LocalDocumentV2,
    layer_id: &str,
    logical_control: &str,
    new_action: crate::draft::Action,
) {
    let new_action_id = crate::document::new_id();
    let rebound = doc
        .editable
        .graph
        .layers
        .get_mut(layer_id)
        .and_then(|layer| {
            layer
                .controls
                .values_mut()
                .find(|b| b.logical_control == logical_control)
        })
        .map(|binding| {
            let old = binding.action_id.replace(new_action_id.clone());
            (old, new_action_id)
        });
    if let Some((old, new_action_id)) = rebound {
        doc.editable.graph.actions.insert(new_action_id, new_action);
        if let Some(old) = old {
            if !doc.editable.graph.actions.get(&old).is_some_and(|a| {
                crate::macro_library::is_local_macro(a) || crate::multi::is_local_multi(a)
            }) && crate::multi::parent_references(doc, &old).is_empty()
                && !doc.layer_references_action(&old)
            {
                doc.editable.graph.actions.remove(&old);
                doc.editable.source_refs.remove(&old);
            }
        }
    }
}

fn antigravity_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> u64 {
    doc.editable
        .source_refs
        .get(profile_id)
        .filter(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("antigravity")
        })
        .and_then(|source| source.get("version").and_then(Value::as_u64))
        .unwrap_or(0)
}

fn antigravity_profile_id_for_layer<'a>(
    doc: &'a LocalDocumentV2,
    layer_id: &str,
) -> Option<&'a str> {
    doc.editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| {
            p.name == "Antigravity" && p.layer_order.first().map(String::as_str) == Some(layer_id)
        })
        .map(|(id, _)| id.as_str())
}

fn has_explicit_stale_antigravity_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> bool {
    doc.editable
        .source_refs
        .get(profile_id)
        .is_some_and(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("antigravity")
                && source.get("version").and_then(Value::as_u64).unwrap_or(0)
                    < ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK
        })
}

fn stamp_antigravity_starter_version(doc: &mut LocalDocumentV2, profile_id: &str) {
    doc.editable.source_refs.insert(
        profile_id.to_owned(),
        json!({
            "kind": "starter-profile",
            "preset": "antigravity",
            "version": ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK,
        }),
    );
}

fn codex_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> u64 {
    doc.editable
        .source_refs
        .get(profile_id)
        .filter(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("codex")
        })
        .and_then(|source| source.get("version").and_then(Value::as_u64))
        .unwrap_or(0)
}

fn has_explicit_stale_codex_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> bool {
    doc.editable
        .source_refs
        .get(profile_id)
        .is_some_and(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("codex")
                && source
                    .get("version")
                    .and_then(Value::as_u64)
                    .is_some_and(|v| v < CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7)
        })
}

fn stamp_codex_starter_version(doc: &mut LocalDocumentV2, profile_id: &str) {
    let entry = doc
        .editable
        .source_refs
        .entry(profile_id.to_owned())
        .or_insert_with(|| {
            json!({
                "kind": "starter-profile",
                "preset": "codex",
            })
        });
    if !entry.is_object() {
        *entry = json!({
            "kind": "starter-profile",
            "preset": "codex",
        });
    }
    if let Some(obj) = entry.as_object_mut() {
        obj.entry("kind".to_owned())
            .or_insert_with(|| json!("starter-profile"));
        obj.entry("preset".to_owned())
            .or_insert_with(|| json!("codex"));
        obj.insert(
            "version".to_owned(),
            json!(CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7),
        );
    }
}

fn is_unmodified_codex_focus_input_slot7(action: &crate::draft::Action) -> bool {
    action.id == "desktop-input"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("codex")
        && action.payload.get("command").and_then(Value::as_str) == Some("focus-input")
}

fn local_codex_layer_needs_copy_deeplink_slot7_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    if codex_starter_version(doc, profile_id) >= CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7 {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" {
        return false;
    }
    layer
        .controls
        .values()
        .find(|b| b.logical_control == "logical-7")
        .and_then(|b| b.action_id.as_ref())
        .and_then(|aid| doc.editable.graph.actions.get(aid))
        .is_some_and(is_unmodified_codex_focus_input_slot7)
}

const LOCAL_CODEX_STARTER_VERSION_JOYSTICK: u64 = 1;

fn local_codex_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> u64 {
    doc.editable
        .source_refs
        .get(profile_id)
        .filter(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && matches!(
                    source.get("preset").and_then(Value::as_str),
                    Some("codex" | "local-codex")
                )
        })
        .and_then(|source| source.get("joystick_version").and_then(Value::as_u64))
        .unwrap_or(0)
}

fn stamp_local_codex_starter_version(doc: &mut LocalDocumentV2, profile_id: &str) {
    let entry = doc
        .editable
        .source_refs
        .entry(profile_id.to_owned())
        .or_insert_with(|| {
            json!({
                "kind": "starter-profile",
                "preset": "codex",
            })
        });
    if !entry.is_object() {
        *entry = json!({
            "kind": "starter-profile",
            "preset": "codex",
        });
    }
    if let Some(obj) = entry.as_object_mut() {
        obj.entry("kind".to_owned())
            .or_insert_with(|| json!("starter-profile"));
        obj.entry("preset".to_owned())
            .or_insert_with(|| json!("codex"));
        obj.insert(
            "joystick_version".to_owned(),
            json!(LOCAL_CODEX_STARTER_VERSION_JOYSTICK),
        );
    }
}

fn local_codex_layer_needs_joystick_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id)
        || local_codex_starter_version(doc, profile_id) >= LOCAL_CODEX_STARTER_VERSION_JOYSTICK
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let Some(cs) = layer.control_settings.as_ref() else {
        return false;
    };
    if !(cs.joystick_mode == "mouse" && cs.active_sectors == 0) {
        return false;
    }
    (16..=19u32).all(|slot| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == format!("logical-{slot}"))
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
            .is_none_or(|a| a.id.starts_with("agent-model-picker-"))
    })
}

fn is_unmodified_antigravity_focus_input_slot7(action: &crate::draft::Action) -> bool {
    action.id == "desktop-input"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("focus-input")
}

fn is_unmodified_antigravity_archive_slot7(action: &crate::draft::Action) -> bool {
    action.id == "ag-archive-conversation"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("archive-conversation")
}

fn is_unmodified_antigravity_scroll_up_slot16(action: &crate::draft::Action) -> bool {
    action.id == "desktop-scroll-up"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("scroll-up")
}

fn is_unmodified_antigravity_scroll_down_slot18(action: &crate::draft::Action) -> bool {
    action.id == "desktop-scroll-down"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("scroll-down")
}

fn is_unmodified_antigravity_sidebar_scroll_up_slot16(action: &crate::draft::Action) -> bool {
    action.id == "ag-sidebar-scroll-up"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("sidebar-scroll-up")
}

fn is_unmodified_antigravity_sidebar_scroll_down_slot18(action: &crate::draft::Action) -> bool {
    action.id == "ag-sidebar-scroll-down"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("sidebar-scroll-down")
}

fn is_unmodified_antigravity_terminal_slot8(action: &crate::draft::Action) -> bool {
    action.id == "desktop-terminal"
        && action.name == "打开终端面板"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("terminal")
}

fn is_unmodified_antigravity_split_slot9(action: &crate::draft::Action) -> bool {
    action.id == "desktop-split"
        && action.name == "快速向右分栏"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("split-right")
}

fn antigravity_layer_needs_starter_slot_migration(doc: &LocalDocumentV2, layer_id: &str) -> bool {
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let a7 = slot_action("logical-7");
    let a8 = slot_action("logical-8");
    let a9 = slot_action("logical-9");
    let a10 = slot_action("logical-10");
    let a11 = slot_action("logical-11");
    let is_cmd =
        |action: Option<&crate::draft::Action>, expected_id: &str, cmds: &[&str]| -> bool {
            action.is_some_and(|a| {
                a.id == expected_id
                    && a.payload
                        .get("command")
                        .and_then(Value::as_str)
                        .is_some_and(|c| cmds.contains(&c))
            })
        };
    let legacy_2u_dictation = is_cmd(a10, "desktop-dictation", &["push-to-talk", "dictation"])
        && is_cmd(a11, "desktop-dictation-r", &["push-to-talk", "dictation"]);
    let is_base_layer = !doc.is_protected_oai_layer(layer_id) && layer.name == "基础层";
    let slot7_archive_migration_pending = antigravity_profile_id_for_layer(doc, layer_id)
        .is_none_or(|pid| {
            antigravity_starter_version(doc, pid) < ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7
        });
    let previous_starter_slots = is_cmd(a7, "desktop-browser", &["browser"])
        || (is_base_layer && a7.is_some_and(is_unmodified_antigravity_focus_input_slot7))
        || (is_base_layer
            && slot7_archive_migration_pending
            && a7.is_some_and(is_unmodified_antigravity_archive_slot7))
        || a8.is_some_and(is_unmodified_antigravity_terminal_slot8)
        || (is_cmd(a10, "desktop-input", &["focus-input"])
            && is_cmd(a11, "desktop-dictation", &["push-to-talk", "dictation"]))
        || a9.is_some_and(is_unmodified_antigravity_split_slot9);
    legacy_2u_dictation || previous_starter_slots
}

fn antigravity_layer_needs_session_top_six_migration(
    doc: &LocalDocumentV2,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let is_cmd = |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str| -> bool {
        action.is_some_and(|a| {
            a.id == expected_id && a.payload.get("command").and_then(Value::as_str) == Some(cmd)
        })
    };
    is_cmd(slot_action("logical-0"), "agent-subagent", "subagent")
        && is_cmd(
            slot_action("logical-1"),
            "host-mouse-click-left",
            "mouse-click:left",
        )
        && (2..=5u32).all(|slot| slot_action(&format!("logical-{slot}")).is_none())
}

fn antigravity_layer_needs_side_panel_joystick_migration(
    doc: &LocalDocumentV2,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let Some(cs) = layer.control_settings.as_ref() else {
        return false;
    };
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    if cs.joystick_mode == "mouse" && cs.active_sectors == 0 {
        return (16..=19u32).all(|slot| {
            slot_action(&format!("logical-{slot}"))
                .is_none_or(|a| a.id.starts_with("agent-model-picker-"))
        });
    }
    if cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4 {
        let is_cmd =
            |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str| -> bool {
                action.is_some_and(|a| {
                    a.id == expected_id
                        && a.payload.get("command").and_then(Value::as_str) == Some(cmd)
                })
            };
        let is_legacy_nav =
            |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str, key: &str| {
                action.is_some_and(|a| {
                    a.id == expected_id
                        && (a.payload.get("command").and_then(Value::as_str) == Some(cmd)
                            || (a.payload.get("type").and_then(Value::as_str) == Some("shortcut")
                                && a.payload.get("key").and_then(Value::as_str) == Some(key)))
                })
            };
        return (is_cmd(slot_action("logical-16"), "desktop-scroll-up", "scroll-up")
            || is_cmd(
                slot_action("logical-16"),
                "ag-sidebar-scroll-up",
                "sidebar-scroll-up",
            )
            || is_cmd(
                slot_action("logical-16"),
                "ag-sidebar-group-by-status",
                "sidebar-group-by-status",
            ))
            && is_legacy_nav(
                slot_action("logical-17"),
                "desktop-nav-back",
                "nav-back",
                "[",
            )
            && (is_cmd(
                slot_action("logical-18"),
                "desktop-scroll-down",
                "scroll-down",
            ) || is_cmd(
                slot_action("logical-18"),
                "ag-sidebar-scroll-down",
                "sidebar-scroll-down",
            ) || is_cmd(
                slot_action("logical-18"),
                "ag-sidebar-group-by-project",
                "sidebar-group-by-project",
            ))
            && is_legacy_nav(
                slot_action("logical-19"),
                "desktop-nav-forward",
                "nav-forward",
                "]",
            );
    }
    false
}

fn antigravity_layer_needs_sidebar_scroll_joystick_migration_with_pending(
    doc: &LocalDocumentV2,
    layer_id: &str,
    grouping_migration_pending: bool,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" {
        return false;
    }
    if !layer
        .control_settings
        .as_ref()
        .is_some_and(|cs| cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4)
    {
        return false;
    }
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let a16 = slot_action("logical-16");
    let a18 = slot_action("logical-18");
    a16.is_some_and(is_unmodified_antigravity_scroll_up_slot16)
        || a18.is_some_and(is_unmodified_antigravity_scroll_down_slot18)
        || (grouping_migration_pending
            && (a16.is_some_and(is_unmodified_antigravity_sidebar_scroll_up_slot16)
                || a18.is_some_and(is_unmodified_antigravity_sidebar_scroll_down_slot18)))
}

fn antigravity_layer_needs_sidebar_scroll_joystick_migration(
    doc: &LocalDocumentV2,
    layer_id: &str,
) -> bool {
    let grouping_migration_pending =
        antigravity_profile_id_for_layer(doc, layer_id).is_none_or(|pid| {
            antigravity_starter_version(doc, pid)
                < ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK
        });
    antigravity_layer_needs_sidebar_scroll_joystick_migration_with_pending(
        doc,
        layer_id,
        grouping_migration_pending,
    )
}

fn coding_agent_layer_needs_encoder_migration(
    doc: &LocalDocumentV2,
    profile_name: &str,
    layer_id: &str,
) -> bool {
    if !is_coding_agent_model_picker_starter_profile(profile_name)
        || doc.is_protected_oai_layer(layer_id)
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    let hold_action = layer
        .control_settings
        .as_ref()
        .and_then(|cs| cs.encoder_hold_action_id.as_ref())
        .and_then(|aid| doc.editable.graph.actions.get(aid));

    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let is_cmd = |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str| -> bool {
        action.is_some_and(|a| {
            a.id == expected_id && a.payload.get("command").and_then(Value::as_str) == Some(cmd)
        })
    };
    let a13 = slot_action("logical-13");
    let a14 = slot_action("logical-14");
    let a15 = slot_action("logical-15");
    let legacy_scroll_trio = is_cmd(a13, "desktop-scroll-up", "scroll-up")
        && is_cmd(a14, "desktop-scroll-down", "scroll-down")
        && is_cmd(a15, "desktop-scroll-bottom", "scroll-to-bottom");
    let legacy_ag_chat_trio = profile_name.trim() == "Antigravity"
        && is_cmd(a13, "desktop-prev-chat", "prev-conversation")
        && is_cmd(a14, "desktop-next-chat", "next-conversation")
        && is_cmd(a15, "desktop-search", "search");

    let pre_v080 = hold_action.is_none() && (legacy_scroll_trio || legacy_ag_chat_trio);
    let unmodified_v080 = is_cmd(a13, "agent-model-picker-prev", "model-picker-prev")
        && is_cmd(a14, "agent-model-picker-next", "model-picker-next")
        && is_cmd(a15, "agent-model-picker-confirm", "model-picker-confirm")
        && is_cmd(hold_action, "agent-model-picker-open", "model-picker-open");
    let unmodified_v090 = is_cmd(a13, "agent-model-picker-prev", "model-picker-prev")
        && is_cmd(a14, "agent-model-picker-next", "model-picker-next")
        && is_cmd(a15, "agent-model-picker-open", "model-picker-open")
        && is_cmd(hold_action, "agent-search", "search");

    pre_v080 || unmodified_v080 || unmodified_v090
}

fn coding_agent_layer_needs_cockpit_top_six_migration(
    doc: &LocalDocumentV2,
    profile_name: &str,
    layer_id: &str,
) -> bool {
    if !matches!(
        profile_name.trim(),
        "DeepSeek Coder (DSH)" | LOCAL_CODEX_PROFILE_NAME
    ) || doc.is_protected_oai_layer(layer_id)
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let mut has_legacy_session_marker = false;
    for slot in 0..6u32 {
        let logical = format!("logical-{slot}");
        let Some(action) = layer
            .controls
            .values()
            .find(|b| b.logical_control == logical)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|aid| doc.editable.graph.actions.get(aid))
        else {
            return false;
        };
        let expected_cmd = format!("slot-open:{slot}");
        if action.payload.get("command").and_then(Value::as_str) != Some(expected_cmd.as_str()) {
            return false;
        }
        if action.id.starts_with("cockpit-slot-") {
            has_legacy_session_marker = true;
        }
    }
    has_legacy_session_marker
}

impl crate::apply::AppliedSixLayerPlan {
    /// Reconcile saved host defaults with the migrated document. Returns whether
    /// the caller needs to persist the plan.
    pub fn migrate_starter_defaults(&mut self, doc: &LocalDocumentV2) -> bool {
        let mut changed = false;
        for host in &mut self.hosts {
            if !matches!(
                host.adapter.as_str(),
                "antigravity" | "codex" | "dsh-desktop"
            ) {
                continue;
            }
            let Some(profile) = doc.editable.graph.profiles.get(&host.profile_id) else {
                continue;
            };
            let Some(first_lid) = profile.layer_order.first() else {
                continue;
            };
            let Some(layer) = doc.editable.graph.layers.get(first_lid) else {
                continue;
            };
            if doc.is_protected_oai_layer(first_lid) {
                continue;
            }

            let hold_action_id = layer
                .control_settings
                .as_ref()
                .and_then(|cs| cs.encoder_hold_action_id.as_ref());
            let hold_action = hold_action_id.and_then(|aid| doc.editable.graph.actions.get(aid));

            let slot_action = |slot: &str| {
                layer
                    .controls
                    .values()
                    .find(|b| b.logical_control == slot)
                    .and_then(|b| b.action_id.as_ref())
                    .and_then(|id| doc.editable.graph.actions.get(id))
            };
            let is_action_cmd =
                |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str| -> bool {
                    action.is_some_and(|a| {
                        a.id == expected_id
                            && a.payload.get("command").and_then(Value::as_str) == Some(cmd)
                    })
                };
            let d0 = slot_action("logical-0");
            let d1 = slot_action("logical-1");
            let d2 = slot_action("logical-2");
            let d3 = slot_action("logical-3");
            let d4 = slot_action("logical-4");
            let d5 = slot_action("logical-5");
            let doc_has_v2_top_six = is_action_cmd(d0, "agent-subagent", "subagent")
                && is_action_cmd(d1, "host-mouse-click-left", "mouse-click:left")
                && d2.is_none()
                && d3.is_none()
                && d4.is_none()
                && d5.is_none();
            if doc_has_v2_top_six && host.actions.len() >= 6 {
                let b0 = host.actions[0].as_ref();
                let b1 = host.actions[1].as_ref();
                let already_v2 = matches!(
                    b0,
                    Some(ResolvedHostAction::AgentCommand { command, .. }) if command == "subagent"
                ) && matches!(
                    b1,
                    Some(ResolvedHostAction::AgentCommand { adapter, command })
                        if adapter == "host" && command == "mouse-click:left"
                ) && host.actions[2..6].iter().all(Option::is_none);
                let baked_session_top_six = (0..6).all(|slot| {
                    matches!(
                        host.actions[slot].as_ref(),
                        Some(ResolvedHostAction::AgentCommand { command, .. })
                            if command == &format!("slot-open:{slot}")
                    )
                });
                let baked_legacy_starter_top_six =
                    matches!(b0, Some(ResolvedHostAction::OpenApp { .. }))
                        && matches!(
                            b1,
                            Some(ResolvedHostAction::AgentCommand { command, .. })
                                if command == "focus-input"
                        );
                if !already_v2 && (baked_session_top_six || baked_legacy_starter_top_six) {
                    host.actions[0] = Some(ResolvedHostAction::AgentCommand {
                        adapter: host.adapter.clone(),
                        command: "subagent".into(),
                    });
                    host.actions[1] = Some(ResolvedHostAction::AgentCommand {
                        adapter: "host".into(),
                        command: "mouse-click:left".into(),
                    });
                    for item in host.actions.iter_mut().take(6).skip(2) {
                        *item = None;
                    }
                    changed = true;
                }
            }
            let doc_has_session_top_six = (0..6usize).all(|slot| {
                let logical = format!("logical-{slot}");
                is_action_cmd(
                    slot_action(&logical),
                    &format!("slot-open-{slot}"),
                    &format!("slot-open:{slot}"),
                )
            });
            if matches!(host.adapter.as_str(), "antigravity" | "codex")
                && doc_has_session_top_six
                && host.actions.len() >= 6
            {
                let b0 = host.actions[0].as_ref();
                let b1 = host.actions[1].as_ref();
                let baked_v2_top_six = matches!(
                    b0,
                    Some(ResolvedHostAction::AgentCommand { command, .. }) if command == "subagent"
                ) && matches!(
                    b1,
                    Some(ResolvedHostAction::AgentCommand { adapter, command })
                        if adapter == "host" && command == "mouse-click:left"
                ) && host.actions[2..6].iter().all(Option::is_none);
                let baked_legacy_starter_top_six =
                    matches!(b0, Some(ResolvedHostAction::OpenApp { .. }))
                        && matches!(
                            b1,
                            Some(ResolvedHostAction::AgentCommand { command, .. })
                                if command == "focus-input"
                        );
                if baked_v2_top_six || baked_legacy_starter_top_six {
                    for (slot, item) in host.actions.iter_mut().enumerate().take(6) {
                        *item = Some(ResolvedHostAction::AgentCommand {
                            adapter: "four-app".into(),
                            command: format!("slot-open:{slot}"),
                        });
                    }
                    changed = true;
                }
            }
            if host.adapter == "antigravity" && host.actions.len() > 7 {
                let d7 = slot_action("logical-7");
                if is_action_cmd(d7, "ag-copy-conversation-id", "copy-conversation-id") {
                    let baked_legacy_slot7 = matches!(
                        host.actions[7].as_ref(),
                        Some(ResolvedHostAction::AgentCommand { adapter, command })
                            if adapter == "antigravity"
                                && matches!(
                                    command.as_str(),
                                    "focus-input" | "archive-conversation"
                                )
                    );
                    if baked_legacy_slot7 {
                        host.actions[7] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "antigravity".into(),
                            command: "copy-conversation-id".into(),
                        });
                        changed = true;
                    }
                } else if is_action_cmd(d7, "ag-archive-conversation", "archive-conversation") {
                    let baked_focus_input = matches!(
                        host.actions[7].as_ref(),
                        Some(ResolvedHostAction::AgentCommand { adapter, command })
                            if adapter == "antigravity" && command == "focus-input"
                    );
                    if baked_focus_input {
                        host.actions[7] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "antigravity".into(),
                            command: "archive-conversation".into(),
                        });
                        changed = true;
                    }
                }
            }
            if host.adapter == "codex" && host.actions.len() > 7 {
                let d7 = slot_action("logical-7");
                if is_action_cmd(d7, "codex-copy-deeplink", "copy-deeplink") {
                    let baked_focus_input = matches!(
                        host.actions[7].as_ref(),
                        Some(ResolvedHostAction::AgentCommand { adapter, command })
                            if adapter == "codex" && command == "focus-input"
                    );
                    if baked_focus_input {
                        host.actions[7] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "codex".into(),
                            command: "copy-deeplink".into(),
                        });
                        changed = true;
                    }
                }
            }
            if host.adapter == "codex" && host.actions.len() > 8 {
                let d8 = slot_action("logical-8");
                if is_action_cmd(d8, "desktop-side-chat", "side-chat") {
                    let baked_legacy_slot8 = matches!(
                        host.actions[8].as_ref(),
                        Some(ResolvedHostAction::AgentCommand { adapter, command })
                            if adapter == "codex"
                                && matches!(command.as_str(), "new-tab" | "terminal")
                    );
                    if baked_legacy_slot8 {
                        host.actions[8] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "codex".into(),
                            command: "side-chat".into(),
                        });
                        changed = true;
                    }
                }
            }
            if layer
                .control_settings
                .as_ref()
                .is_some_and(|cs| cs.joystick_mode == "mouse" && cs.active_sectors == 0)
            {
                if host.joystick_mode.as_deref() != Some("MOUSE") {
                    host.joystick_mode = Some("MOUSE".into());
                    changed = true;
                }
                if host.actions.len() >= 20 && host.actions[16..20].iter().any(Option::is_some) {
                    for item in host.actions.iter_mut().skip(16).take(4) {
                        *item = None;
                    }
                    changed = true;
                }
            } else if host.adapter == "antigravity"
                && layer.control_settings.as_ref().is_some_and(|cs| {
                    cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4
                })
            {
                let d16 = slot_action("logical-16");
                let d17 = slot_action("logical-17");
                let d18 = slot_action("logical-18");
                let d19 = slot_action("logical-19");
                let doc_has_canonical_joystick =
                    is_action_cmd(d16, "ag-sidebar-group-by-status", "sidebar-group-by-status")
                        && is_action_cmd(d17, "ag-open-side-panel", "open-side-panel")
                        && is_action_cmd(
                            d18,
                            "ag-sidebar-group-by-project",
                            "sidebar-group-by-project",
                        )
                        && is_action_cmd(d19, "ag-close-side-panel", "close-side-panel");
                if host.actions.len() >= 20 {
                    if doc_has_canonical_joystick {
                        let baked_mouse_joystick = host.joystick_mode.as_deref() == Some("MOUSE")
                            && host.actions[16..20].iter().all(|action| {
                                action.as_ref().is_none_or(|a| {
                                    matches!(
                                        a,
                                        ResolvedHostAction::AgentCommand { command, .. }
                                            if command.starts_with("model-picker-")
                                    )
                                })
                            });
                        let baked_legacy_nav_joystick = matches!(
                            host.actions[16].as_ref(),
                            Some(ResolvedHostAction::AgentCommand { command, .. })
                                if matches!(command.as_str(), "scroll-up" | "sidebar-scroll-up")
                        ) && matches!(
                            host.actions[17].as_ref(),
                            Some(ResolvedHostAction::Shortcut { key, .. }) if key == "["
                        ) && matches!(
                            host.actions[18].as_ref(),
                            Some(ResolvedHostAction::AgentCommand { command, .. })
                                if matches!(command.as_str(), "scroll-down" | "sidebar-scroll-down")
                        ) && matches!(
                            host.actions[19].as_ref(),
                            Some(ResolvedHostAction::Shortcut { key, .. }) if key == "]"
                        );
                        if baked_mouse_joystick || baked_legacy_nav_joystick {
                            host.joystick_mode = None;
                            host.actions[16] = Some(ResolvedHostAction::AgentCommand {
                                adapter: "antigravity".into(),
                                command: "sidebar-group-by-status".into(),
                            });
                            host.actions[17] = Some(ResolvedHostAction::AgentCommand {
                                adapter: "antigravity".into(),
                                command: "open-side-panel".into(),
                            });
                            host.actions[18] = Some(ResolvedHostAction::AgentCommand {
                                adapter: "antigravity".into(),
                                command: "sidebar-group-by-project".into(),
                            });
                            host.actions[19] = Some(ResolvedHostAction::AgentCommand {
                                adapter: "antigravity".into(),
                                command: "close-side-panel".into(),
                            });
                            changed = true;
                        }
                    }
                    if is_action_cmd(d16, "ag-sidebar-group-by-status", "sidebar-group-by-status")
                        && matches!(
                            host.actions[16].as_ref(),
                            Some(ResolvedHostAction::AgentCommand { adapter, command })
                                if adapter == "antigravity"
                                    && matches!(
                                        command.as_str(),
                                        "scroll-up" | "sidebar-scroll-up"
                                    )
                        )
                    {
                        host.actions[16] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "antigravity".into(),
                            command: "sidebar-group-by-status".into(),
                        });
                        changed = true;
                    } else if is_action_cmd(d16, "ag-sidebar-scroll-up", "sidebar-scroll-up")
                        && matches!(
                            host.actions[16].as_ref(),
                            Some(ResolvedHostAction::AgentCommand { adapter, command })
                                if adapter == "antigravity" && command == "scroll-up"
                        )
                    {
                        host.actions[16] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "antigravity".into(),
                            command: "sidebar-scroll-up".into(),
                        });
                        changed = true;
                    }
                    if is_action_cmd(
                        d18,
                        "ag-sidebar-group-by-project",
                        "sidebar-group-by-project",
                    ) && matches!(
                        host.actions[18].as_ref(),
                        Some(ResolvedHostAction::AgentCommand { adapter, command })
                            if adapter == "antigravity"
                                && matches!(
                                    command.as_str(),
                                    "scroll-down" | "sidebar-scroll-down"
                                )
                    ) {
                        host.actions[18] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "antigravity".into(),
                            command: "sidebar-group-by-project".into(),
                        });
                        changed = true;
                    } else if is_action_cmd(d18, "ag-sidebar-scroll-down", "sidebar-scroll-down")
                        && matches!(
                            host.actions[18].as_ref(),
                            Some(ResolvedHostAction::AgentCommand { adapter, command })
                                if adapter == "antigravity" && command == "scroll-down"
                        )
                    {
                        host.actions[18] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "antigravity".into(),
                            command: "sidebar-scroll-down".into(),
                        });
                        changed = true;
                    }
                }
            } else if host.adapter == "codex"
                && layer.control_settings.as_ref().is_some_and(|cs| {
                    cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4
                })
            {
                let d16 = slot_action("logical-16");
                let d17 = slot_action("logical-17");
                let d18 = slot_action("logical-18");
                let d19 = slot_action("logical-19");
                let doc_has_canonical_joystick =
                    is_action_cmd(d16, "codex-sidebar-activity-view", "sidebar-activity-view")
                        && is_action_cmd(d17, "codex-open-side-panel", "open-side-panel")
                        && is_action_cmd(d18, "codex-sidebar-project-view", "sidebar-project-view")
                        && is_action_cmd(d19, "codex-close-side-panel", "close-side-panel");
                if host.actions.len() >= 20 && doc_has_canonical_joystick {
                    let baked_mouse_joystick = host.joystick_mode.as_deref() == Some("MOUSE")
                        && host.actions[16..20].iter().all(|action| {
                            action.as_ref().is_none_or(|a| {
                                matches!(
                                    a,
                                    ResolvedHostAction::AgentCommand { command, .. }
                                        if command.starts_with("model-picker-")
                                )
                            })
                        });
                    if baked_mouse_joystick {
                        host.joystick_mode = None;
                        host.actions[16] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "codex".into(),
                            command: "sidebar-activity-view".into(),
                        });
                        host.actions[17] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "codex".into(),
                            command: "open-side-panel".into(),
                        });
                        host.actions[18] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "codex".into(),
                            command: "sidebar-project-view".into(),
                        });
                        host.actions[19] = Some(ResolvedHostAction::AgentCommand {
                            adapter: "codex".into(),
                            command: "close-side-panel".into(),
                        });
                        changed = true;
                    }
                }
            }

            let d13 = slot_action("logical-13");
            let d14 = slot_action("logical-14");
            let d15 = slot_action("logical-15");

            let is_current_doc = is_action_cmd(d13, "agent-model-picker-prev", "model-picker-prev")
                && is_action_cmd(d14, "agent-model-picker-next", "model-picker-next")
                && is_action_cmd(d15, "agent-search", "search")
                && is_action_cmd(hold_action, "agent-search", "search");

            let is_legacy_doc =
                coding_agent_layer_needs_encoder_migration(doc, &profile.name, first_lid);

            if !is_current_doc && !is_legacy_doc {
                continue;
            }

            let is_host_cmd = |action: Option<&ResolvedHostAction>, expected_cmd: &str| -> bool {
                match action {
                    Some(ResolvedHostAction::AgentCommand { command, .. }) => {
                        command == expected_cmd
                    }
                    _ => false,
                }
            };
            let b13 = host.actions.get(13).and_then(|a| a.as_ref());
            let b14 = host.actions.get(14).and_then(|a| a.as_ref());
            let b15 = host.actions.get(15).and_then(|a| a.as_ref());
            let b_hold = host.encoder_hold_action.as_ref();

            let baked_pre_v080 = (b_hold.is_none() || is_host_cmd(b_hold, "search"))
                && ((is_host_cmd(b13, "scroll-up")
                    && is_host_cmd(b14, "scroll-down")
                    && is_host_cmd(b15, "scroll-to-bottom"))
                    || (is_host_cmd(b13, "prev-conversation")
                        && is_host_cmd(b14, "next-conversation")
                        && is_host_cmd(b15, "search"))
                    || (is_host_cmd(b13, "cycle-attention-prev")
                        && is_host_cmd(b14, "cycle-attention-next")
                        && is_host_cmd(b15, "four-app-attention")));

            let baked_v080 = is_host_cmd(b13, "model-picker-prev")
                && is_host_cmd(b14, "model-picker-next")
                && is_host_cmd(b15, "model-picker-confirm")
                && is_host_cmd(b_hold, "model-picker-open");

            let baked_v090 = is_host_cmd(b13, "model-picker-prev")
                && is_host_cmd(b14, "model-picker-next")
                && is_host_cmd(b15, "model-picker-open")
                && is_host_cmd(b_hold, "search");

            if baked_pre_v080 || baked_v080 || baked_v090 {
                let adapter = host.adapter.clone();
                host.actions[13] = Some(ResolvedHostAction::AgentCommand {
                    adapter: adapter.clone(),
                    command: "model-picker-prev".into(),
                });
                host.actions[14] = Some(ResolvedHostAction::AgentCommand {
                    adapter: adapter.clone(),
                    command: "model-picker-next".into(),
                });
                host.actions[15] = Some(ResolvedHostAction::AgentCommand {
                    adapter: adapter.clone(),
                    command: "search".into(),
                });
                host.encoder_hold_action = Some(ResolvedHostAction::AgentCommand {
                    adapter,
                    command: "search".into(),
                });
                changed = true;
            }
        }
        changed
    }
}

pub fn install_four_app_cockpit_preset(
    draft: &mut Draft,
    profile_id: &str,
) -> Result<(String, String), String> {
    let mut work = draft.clone();
    let pid = if profile_id.trim().is_empty() {
        work.document
            .editable
            .graph
            .profile_order
            .first()
            .cloned()
            .ok_or_else(|| "不存在可用的 Profile".to_owned())?
    } else if work
        .document
        .editable
        .graph
        .profiles
        .contains_key(profile_id)
    {
        profile_id.to_owned()
    } else {
        return Err("指定的 Profile 不存在".into());
    };
    let profile_name = work.document.editable.graph.profiles[&pid].name.clone();
    let adapter = match profile_name.as_str() {
        "Antigravity" => "antigravity",
        "DeepSeek Coder (DSH)" => "dsh-desktop",
        "Codex" => "codex",
        _ => "antigravity",
    };
    let existing_layer = work.document.editable.graph.profiles[&pid]
        .layer_order
        .iter()
        .find(|lid| {
            work.document
                .editable
                .graph
                .layers
                .get(*lid)
                .is_some_and(|l| l.name == "四应用总控")
        })
        .cloned();
    let lid = match existing_layer {
        Some(lid) => lid,
        None => {
            let first_lid = work.document.editable.graph.profiles[&pid].layer_order[0].clone();
            if work.document.is_protected_oai_layer(&first_lid) {
                work.create_layer(&pid, "四应用总控")?
            } else {
                first_lid
            }
        }
    };
    work.set_control_settings(
        &pid,
        &lid,
        crate::control_settings::ControlSettings {
            joystick_mode: "mouse".into(),
            active_sectors: 0,
            encoder_hold_action_id: None,
        },
    )?;
    let assignments = [
        (
            0u32,
            "cockpit-slot-0",
            "四应用槽位 1 · AG00",
            "四应用总控",
            "直跳或长按绑定第 1 个跨应用活跃会话槽位",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:0".into(),
            },
        ),
        (
            1,
            "cockpit-slot-1",
            "四应用槽位 2 · AG01",
            "四应用总控",
            "直跳或长按绑定第 2 个跨应用活跃会话槽位",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:1".into(),
            },
        ),
        (
            2,
            "cockpit-slot-2",
            "四应用槽位 3 · AG02",
            "四应用总控",
            "直跳或长按绑定第 3 个跨应用活跃会话槽位",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:2".into(),
            },
        ),
        (
            3,
            "cockpit-slot-3",
            "四应用槽位 4 · AG03",
            "四应用总控",
            "直跳或长按绑定第 4 个跨应用活跃会话槽位",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:3".into(),
            },
        ),
        (
            4,
            "cockpit-slot-4",
            "四应用槽位 5 · AG04",
            "四应用总控",
            "直跳或长按绑定第 5 个跨应用活跃会话槽位",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:4".into(),
            },
        ),
        (
            5,
            "cockpit-slot-5",
            "四应用槽位 6 · AG05",
            "四应用总控",
            "直跳或长按绑定第 6 个跨应用活跃会话槽位",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "slot-open:5".into(),
            },
        ),
        (
            6,
            "cockpit-attention",
            "四应用全局待办跳转 · AG06",
            "四应用总控",
            "一键切到最高优先级待关注会话",
            ActionKind::AgentCommand {
                adapter: "four-app".into(),
                command: "four-app-attention".into(),
            },
        ),
        (
            7,
            "cockpit-approve",
            "审批通过 · AG07",
            "四应用总控",
            "批准当前或最高优先级待决交互请求",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "approve".into(),
            },
        ),
        (
            8,
            "cockpit-deny",
            "审批拒绝 · AG08",
            "四应用总控",
            "拒绝当前或最高优先级待决交互请求",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "deny".into(),
            },
        ),
        (
            9,
            "cockpit-new-or-stop",
            "新建或停止会话 · AG09",
            "四应用总控",
            "运行中则停止当前生成，空闲或冷启动则新建会话",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "new-or-stop".into(),
            },
        ),
        (
            10,
            "cockpit-ptt-left",
            "按住语音 · AG10 (2U 左)",
            "四应用总控",
            "2U 宽键按住说话，松开自动停止听写",
            ActionKind::AgentCommand {
                adapter: adapter.into(),
                command: "push-to-talk".into(),
            },
        ),
        (
            11,
            "cockpit-ptt-right",
            "按住语音 · AG11 (2U 右)",
            "四应用总控",
            "2U 宽键按住说话，松开自动停止听写",
            ActionKind::AgentCommand {
                adapter: adapter.into(),
                command: "push-to-talk".into(),
            },
        ),
        (
            12,
            "cockpit-submit",
            "停止听写并提交 · AG12",
            "四应用总控",
            "先停活跃听写再聚焦输入区回车提交",
            ActionKind::AgentCommand {
                adapter: "host".into(),
                command: "submit".into(),
            },
        ),
        (
            13,
            "cockpit-dial-ccw",
            "旋钮逆时针 · 向上滚屏",
            "四应用总控",
            "平滑向上滚动当前对话消息区",
            ActionKind::AgentCommand {
                adapter: adapter.into(),
                command: "scroll-up".into(),
            },
        ),
        (
            14,
            "cockpit-dial-cw",
            "旋钮顺时针 · 向下滚屏",
            "四应用总控",
            "平滑向下滚动当前对话消息区",
            ActionKind::AgentCommand {
                adapter: adapter.into(),
                command: "scroll-down".into(),
            },
        ),
        (
            15,
            "cockpit-dial-click",
            "旋钮按压 · 跳到底部",
            "四应用总控",
            "一键跳回当前对话流最底部",
            ActionKind::AgentCommand {
                adapter: adapter.into(),
                command: "scroll-to-bottom".into(),
            },
        ),
    ];
    for (slot, id, name, category, detail, kind) in assignments {
        let action = crate::draft::Action {
            id: id.into(),
            name: name.into(),
            category: category.into(),
            detail: detail.into(),
            payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
        };
        work.assign(&json!(pid), &json!(lid), slot, action)?;
    }
    draft.mutate(|doc| {
        doc.editable = work.document.editable;
        Ok((pid, lid))
    })
}

#[cfg(test)]
mod agent_migration_tests {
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
                crate::host_router::resolve_host_action(
                    &draft.document,
                    Some(&pid),
                    "ENC_CLK",
                    true
                )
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
}
