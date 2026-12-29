use super::*;
pub(super) fn legacy_agent_specs() -> Vec<AgentProfileSpec> {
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

pub(super) fn agent_starter_specs() -> (Vec<AgentProfileSpec>, Vec<AgentProfileSpec>) {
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
