use super::*;
pub(super) fn retired_herdr_starter_assignments() -> Vec<AgentAssignment> {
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

pub(super) fn unmodified_herdr_starter_profile(doc: &LocalDocumentV2) -> Option<(&str, &str)> {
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

pub(super) fn unmodified_grokbot_profile(doc: &LocalDocumentV2) -> Option<(&str, &str)> {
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

pub(super) fn retired_starter_specs() -> Vec<AgentProfileSpec> {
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

pub(super) fn retired_unmodified_starter_profile_ids(doc: &LocalDocumentV2) -> Vec<String> {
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

pub(super) fn has_retired_unmodified_starter_profiles(doc: &LocalDocumentV2) -> bool {
    !retired_unmodified_starter_profile_ids(doc).is_empty()
}
