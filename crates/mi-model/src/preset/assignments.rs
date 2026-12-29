use super::*;
pub(super) fn cursor_assignments() -> Vec<AgentAssignment> {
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

pub(super) fn canonical_codex_session_top_six_assignments() -> [AgentAssignment; 6] {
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

pub(super) fn replace_codex_top_six_with_session_keys(assignments: &mut Vec<AgentAssignment>) {
    assignments.retain(|(slot, ..)| !(0..=5).contains(slot));
    assignments.extend(canonical_codex_session_top_six_assignments());
    assignments.sort_by_key(|(slot, ..)| *slot);
}

pub(super) fn canonical_antigravity_session_top_six_assignments() -> [AgentAssignment; 6] {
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

pub(super) fn canonical_antigravity_copy_conversation_id_slot7() -> AgentAssignment {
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

pub(super) fn canonical_codex_copy_deeplink_slot7() -> AgentAssignment {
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

pub(super) fn canonical_antigravity_joystick_assignments() -> [AgentAssignment; 4] {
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

pub(super) fn canonical_codex_joystick_assignments() -> [AgentAssignment; 4] {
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

pub(super) fn replace_antigravity_top_six_with_session_keys(
    assignments: &mut Vec<AgentAssignment>,
) {
    assignments.retain(|(slot, ..)| !(0..=5).contains(slot));
    assignments.extend(canonical_antigravity_session_top_six_assignments());
    assignments.sort_by_key(|(slot, ..)| *slot);
}

pub(super) fn is_coding_agent_model_picker_starter_profile(profile_name: &str) -> bool {
    matches!(
        profile_name.trim(),
        "Antigravity" | "DeepSeek Coder (DSH)" | LOCAL_CODEX_PROFILE_NAME
    )
}

pub(super) fn canonical_coding_agent_top_row_assignments() -> [AgentAssignment; 2] {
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

pub(super) fn replace_top_six_with_subagent_and_left_click(assignments: &mut Vec<AgentAssignment>) {
    assignments.retain(|(slot, ..)| !(0..=5).contains(slot));
    assignments.extend(canonical_coding_agent_top_row_assignments());
    assignments.sort_by_key(|(slot, ..)| *slot);
}

pub(super) fn canonical_encoder_model_picker_assignments() -> [AgentAssignment; 3] {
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

pub(super) fn replace_encoder_slots_with_model_picker(assignments: &mut Vec<AgentAssignment>) {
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

pub(super) fn grokbot_starter_assignments() -> Vec<AgentAssignment> {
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

pub(super) fn rex_starter_assignments() -> Vec<AgentAssignment> {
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
