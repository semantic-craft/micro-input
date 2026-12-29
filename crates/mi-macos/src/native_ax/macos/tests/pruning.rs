use super::*;
#[test]
fn antigravity_controls_filter_blocks_unlabeled_heading_anchored_chat_log_and_markdown_preview() {
    let mut provider = NativeAxProvider {
        target: Some(Target {
            identity: ManagedWindowIdentity {
                bundle_id: "com.google.antigravity".into(),
                pid: 42,
                window_id: 1,
                scope_id: 0,
                title: "Antigravity".into(),
            },
            window: CapturedWindow {
                bundle_id: "com.google.antigravity".into(),
                pid: 42,
                application: Owned::text("app").unwrap(),
                element: Owned::text("win").unwrap(),
                title: "Antigravity".into(),
            },
            scope: Owned::text("win").unwrap(),
        }),
        ..Default::default()
    };

    let observation = WindowObservation {
        nodes: vec![
            ObservedNode {
                element: Owned::text("win").unwrap(),
                parent: None,
                data: NodeData {
                    role: "AXWindow".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("hub-web").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXWebArea".into(),
                    url: Some("https://127.0.0.1:61037/c/test".into()),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("new-tab-search").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXTextField".into(),
                    label: "Search for content to open".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-log-group").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: String::new(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("heading-conv-log").unwrap(),
                parent: Some(3),
                data: NodeData {
                    role: "AXHeading".into(),
                    label: "Conversation Log".into(),
                    enabled: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("heading-agent-said").unwrap(),
                parent: Some(3),
                data: NodeData {
                    role: "AXHeading".into(),
                    label: "Agent said".into(),
                    enabled: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-clear-search").unwrap(),
                parent: Some(3),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Clear search".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-step-group").unwrap(),
                parent: Some(3),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: String::new(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-browser").unwrap(),
                parent: Some(7),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-open-external").unwrap(),
                parent: Some(7),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-address-bar").unwrap(),
                parent: Some(7),
                data: NodeData {
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-open-subagent").unwrap(),
                parent: Some(7),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open subagent: reviewer-1".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("subagent-turn-group").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: String::new(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("heading-agent-working").unwrap(),
                parent: Some(12),
                data: NodeData {
                    role: "AXHeading".into(),
                    label: "Agent working".into(),
                    enabled: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("subagent-browser").unwrap(),
                parent: Some(12),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("subagent-preview").unwrap(),
                parent: Some(12),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Preview".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("markdown-view-mode").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: "Markdown view mode".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("code-block-preview").unwrap(),
                parent: Some(16),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Preview".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-panel-preview").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Preview".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-panel-browser").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
        ],
    };

    let controls = provider.controls_from_observation(observation).unwrap();
    let summary: Vec<(&str, &str)> = controls
        .iter()
        .map(|c| (c.role.as_str(), c.label.as_str()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("AXTextField", "Search for content to open"),
            ("AXHeading", "Conversation Log"),
            ("AXButton", "Open subagent: reviewer-1"),
            ("AXButton", "Preview"),
            ("AXButton", "Browser"),
        ]
    );
    assert_eq!(
        provider.control_paths.len(),
        controls.len(),
        "control_paths must remain synchronized after heading-anchored chat filtering"
    );

    let guarded_obs = WindowObservation {
        nodes: vec![
            ObservedNode {
                element: Owned::text("win").unwrap(),
                parent: None,
                data: NodeData {
                    role: "AXWindow".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("hub-web").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXWebArea".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("direct-heading").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXHeading".into(),
                    label: "Conversation Log".into(),
                    enabled: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("legit-browser").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
        ],
    };
    let guarded_controls = provider.controls_from_observation(guarded_obs).unwrap();
    assert!(
        guarded_controls
            .iter()
            .any(|c| c.role == "AXButton" && c.label == "Browser"),
        "AXWebArea must never be treated as a chat transcript container: {guarded_controls:?}"
    );
}

#[test]
fn controls_from_observation_for_bundle_matches_antigravity_pruning_without_provider_state() {
    let ag_observation = WindowObservation {
        nodes: vec![
            ObservedNode {
                element: Owned::text("ag-win").unwrap(),
                parent: None,
                data: NodeData {
                    role: "AXWindow".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-container").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-heading").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXHeading".into(),
                    label: "Conversation Log".into(),
                    enabled: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-browser").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("settings-dialog").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: "Settings".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("settings-browser").unwrap(),
                parent: Some(4),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("voice-idle").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Record voice memo".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-panel-browser").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
        ],
    };

    let pure_controls = NativeAxProvider::controls_from_observation_for_bundle(
        &ag_observation,
        "com.google.antigravity",
    );
    let pure_summary: Vec<(&str, &str)> = pure_controls
        .iter()
        .map(|c| (c.role.as_str(), c.label.as_str()))
        .collect();
    assert_eq!(
        pure_summary,
        vec![
            ("AXHeading", "Conversation Log"),
            ("AXButton", "Record voice memo"),
            ("AXButton", "Browser"),
        ]
    );

    let mut ag_provider = NativeAxProvider {
        target: Some(Target {
            identity: ManagedWindowIdentity {
                bundle_id: "com.google.antigravity".into(),
                pid: 42,
                window_id: 1,
                scope_id: 0,
                title: "Antigravity".into(),
            },
            window: CapturedWindow {
                bundle_id: "com.google.antigravity".into(),
                pid: 42,
                application: Owned::text("ag-app").unwrap(),
                element: Owned::text("ag-win").unwrap(),
                title: "Antigravity".into(),
            },
            scope: Owned::text("ag-win").unwrap(),
        }),
        ..Default::default()
    };
    let stateful_controls = ag_provider
        .controls_from_observation(ag_observation)
        .unwrap();
    let stateful_summary: Vec<(&str, &str)> = stateful_controls
        .iter()
        .map(|c| (c.role.as_str(), c.label.as_str()))
        .collect();
    assert_eq!(pure_summary, stateful_summary);

    let codex_observation = WindowObservation {
        nodes: vec![
            ObservedNode {
                element: Owned::text("codex-win").unwrap(),
                parent: None,
                data: NodeData {
                    role: "AXWindow".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("codex-finishing").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Finishing dictation".into(),
                    enabled: false,
                    pressable: false,
                    ..Default::default()
                },
            },
        ],
    };
    let codex_controls = NativeAxProvider::controls_from_observation_for_bundle(
        &codex_observation,
        "com.openai.codex",
    );
    assert_eq!(codex_controls.len(), 1);
    assert_eq!(codex_controls[0].label, "Finishing dictation");
}

#[test]
fn antigravity_chinese_controls_filter_retains_controls_and_excludes_transcript_and_settings() {
    let observation = WindowObservation {
        nodes: vec![
            ObservedNode {
                element: Owned::text("win").unwrap(),
                parent: None,
                data: NodeData {
                    role: "AXWindow".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-group").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-heading").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXHeading".into(),
                    label: "会话日志".into(),
                    enabled: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-browser-false-pos").unwrap(),
                parent: Some(1),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "内置浏览器".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("agent-reply-group").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: "智能体回复".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("reply-preview-false-pos").unwrap(),
                parent: Some(4),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "预览".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("settings-group").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: "系统设置".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("settings-browser-false-pos").unwrap(),
                parent: Some(6),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "内置浏览器".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("voice-start").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "录制语音输入".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("live-voice").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "开启语音模式".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("model-picker").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "模型，当前：Gemini 4 Neon High".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("toggle-panel").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "切换侧边面板".into(),
                    enabled: true,
                    pressable: true,
                    expanded: Some(true),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-browser").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "内置浏览器".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("address-bar").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXComboBox".into(),
                    label: "地址栏".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("search-group").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("new-tab-search").unwrap(),
                parent: Some(14),
                data: NodeData {
                    role: "AXTextField".into(),
                    label: "搜索要打开的内容".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("clear-search").unwrap(),
                parent: Some(14),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "清除搜索".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("new-tab-preview").unwrap(),
                parent: Some(14),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "预览".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-question-btn").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "旁路提问".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-question-group").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: "旁路提问".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-question-input").unwrap(),
                parent: Some(19),
                data: NodeData {
                    role: "AXTextArea".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
        ],
    };

    let controls = NativeAxProvider::controls_from_observation_for_bundle(
        &observation,
        "com.google.antigravity",
    );
    let labels: Vec<(&str, &str)> = controls
        .iter()
        .map(|c| (c.role.as_str(), c.label.as_str()))
        .collect();
    assert_eq!(
        labels,
        vec![
            ("AXHeading", "会话日志"),
            ("AXButton", "录制语音输入"),
            ("AXButton", "开启语音模式"),
            ("AXButton", "模型，当前：Gemini 4 Neon High"),
            ("AXButton", "切换侧边面板"),
            ("AXButton", "内置浏览器"),
            ("AXComboBox", "地址栏"),
            ("AXTextField", "搜索要打开的内容"),
            ("AXButton", "清除搜索"),
            ("AXButton", "预览"),
            ("AXButton", "旁路提问"),
            ("AXTextArea", "Side Question Input"),
        ]
    );
}

#[test]
fn antigravity_chinese_sidebar_observation_classifies_states_and_finds_controls() {
    let sidebar = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node(
                "toggle-sb",
                "AXButton",
                "切换侧边栏",
                Some(0),
                None,
                Some(false),
                true,
            ),
            node(
                "sec-proj",
                "AXButton",
                "项目管理",
                Some(0),
                None,
                None,
                true,
            ),
            node(
                "proj-hdr",
                "AXButton",
                "micro-input",
                Some(0),
                None,
                Some(true),
                true,
            ),
            node(
                "proj-opt",
                "AXButton",
                "项目选项",
                Some(0),
                None,
                None,
                true,
            ),
            node("list", "AXList", "", Some(0), None, None, false),
            node("row-run", "AXGroup", "", Some(5), None, None, false),
            node(
                "link-run",
                "AXLink",
                "运行中会话",
                Some(6),
                Some("https://127.0.0.1:4321/c/uuid-zh-run"),
                None,
                true,
            ),
            node(
                "btn-stop",
                "AXButton",
                "停止执行",
                Some(6),
                None,
                None,
                true,
            ),
            node("row-unread", "AXGroup", "", Some(5), None, None, false),
            node(
                "link-unread",
                "AXLink",
                "未读会话",
                Some(9),
                Some("https://127.0.0.1:4321/c/uuid-zh-unread"),
                None,
                true,
            ),
            node(
                "btn-arch-u",
                "AXButton",
                "归档会话",
                Some(9),
                None,
                None,
                true,
            ),
            node("row-read", "AXGroup", "", Some(5), None, None, false),
            node(
                "link-read",
                "AXLink",
                "已读会话",
                Some(12),
                Some("https://127.0.0.1:4321/c/uuid-zh-read"),
                None,
                true,
            ),
            node(
                "btn-arch-r",
                "AXButton",
                "归档会话",
                Some(12),
                None,
                None,
                true,
            ),
            node(
                "ts-read",
                "AXStaticText",
                "2 分钟前",
                Some(12),
                None,
                None,
                false,
            ),
            node(
                "see-all",
                "AXButton",
                "查看全部 (8)",
                Some(0),
                None,
                None,
                true,
            ),
        ],
    };

    let rows = observe_sidebar_conversations(
        &sidebar,
        crate::session_navigation::AntigravityUiPorts::single(4321),
    );
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].conversation_id, "uuid-zh-run");
    assert_eq!(
        rows[0].state,
        crate::session_navigation::SidebarRowVisualState::InProgress
    );
    assert_eq!(rows[1].conversation_id, "uuid-zh-unread");
    assert_eq!(
        rows[1].state,
        crate::session_navigation::SidebarRowVisualState::UnreadIdle
    );
    assert_eq!(rows[2].conversation_id, "uuid-zh-read");
    assert_eq!(
        rows[2].state,
        crate::session_navigation::SidebarRowVisualState::ReadIdle
    );

    assert_eq!(find_collapsed_toggle_sidebar_button(&sidebar), Some(1));
    assert_eq!(
        find_project_see_all_button(
            &sidebar,
            crate::session_navigation::AntigravityUiPorts::single(4321),
            "/tmp/micro-input",
            None,
        ),
        Some(16)
    );
}
