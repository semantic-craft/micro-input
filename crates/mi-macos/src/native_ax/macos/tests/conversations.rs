use super::super::provider::{matching_scroll_bottom_buttons, matching_submit_buttons};
use super::*;
#[test]
fn execution_scroll_and_submit_route_through_bilingual_registry() {
    let make_button = |id: u64, label: &str| ManagedControl {
        id,
        role: "AXButton".into(),
        label: label.into(),
        enabled: true,
        pressable: true,
        editable: false,
        focused: false,
        expanded: None,
    };
    let scroll_controls = vec![
        make_button(1, "Scroll to Bottom"),
        make_button(2, "跳到底部"),
        make_button(3, "滚动到底部"),
        make_button(4, "Send message"),
    ];
    let matched_scroll: Vec<u64> = matching_scroll_bottom_buttons(&scroll_controls)
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(matched_scroll, vec![1, 2, 3]);

    let submit_controls = vec![
        make_button(10, "Send"),
        make_button(11, "Send message"),
        make_button(12, "Submit"),
        make_button(13, "发送"),
        make_button(14, "发送消息"),
        make_button(15, "傳送訊息"),
        make_button(16, "提交"),
        make_button(17, "Scroll to Bottom"),
    ];
    let matched_submit: Vec<u64> = matching_submit_buttons(&submit_controls)
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(matched_submit, vec![10, 11, 12, 13, 14, 15, 16]);
}

#[test]
fn extract_antigravity_conversation_id_parses_loopback_urls_and_rejects_invalid() {
    assert_eq!(
        extract_antigravity_conversation_id("https://127.0.0.1:43210/c/conv-abc-123"),
        Some("conv-abc-123")
    );
    assert_eq!(
        extract_antigravity_conversation_id(
            "http://127.0.0.1:61890/c/conv-http-123?project=proj-a"
        ),
        Some("conv-http-123")
    );
    assert_eq!(
        extract_antigravity_conversation_id(
            "https://127.0.0.1:43210/c/conv-abc-123?project=foo#turn-1"
        ),
        Some("conv-abc-123")
    );
    assert_eq!(
        extract_antigravity_conversation_id("http://localhost:8080/c/conv-local/details"),
        Some("conv-local")
    );
    assert_eq!(
        extract_antigravity_conversation_id("https://localhost:443/c/conv-https"),
        Some("conv-https")
    );
    assert_eq!(
        extract_antigravity_conversation_id("https://127.0.0.1:43210/c/"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("https://127.0.0.1:43210/c/?project=foo"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("https://127.0.0.1:0/c/conv-zero-port"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("http://127.0.0.1:0/c/conv-zero-port"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("http://127.0.0.1:+61890/c/conv-plus"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("http://127.0.0.1:061890/c/conv-leading-zero"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("http://example.com:61890/c/conv-remote"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("https://example.com:443/c/conv-remote"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("http://127.0.0.1.evil.com:61890/c/conv-spoof"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("http://127.0.0.1:61890@evil.com/c/conv-userinfo"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("file:///c/conv-file"),
        None
    );
    assert_eq!(
        extract_antigravity_conversation_id("https://127.0.0.1:43210/settings"),
        None
    );
}

#[test]
fn antigravity_http_loopback_hub_controls_sessions_and_security_rejections() {
    for (url, title, expected) in [
        (
            Some("http://127.0.0.1:61890/c/conv-1?project=proj-a"),
            Some("My Chat - Antigravity"),
            true,
        ),
        (
            Some("https://127.0.0.1:61889/c/conv-1"),
            Some("My Chat - Antigravity"),
            true,
        ),
        (Some("http://127.0.0.1:61890/"), Some("Jetski Web"), true),
        (Some("http://localhost:61890/c/conv-1"), None, true),
        (Some("https://localhost:61889/c/conv-1"), None, true),
        (Some("http://localhost:3000/"), Some("Local Dev"), false),
        (
            Some("https://127.0.0.1:8443/"),
            Some("User Local HTTPS App"),
            false,
        ),
        (
            Some("http://example.com/c/conv-1"),
            Some("My Chat - Antigravity"),
            false,
        ),
        (
            Some("https://evil.com/c/conv-1"),
            Some("My Chat - Antigravity"),
            false,
        ),
        (
            Some("http://127.0.0.1.evil.com:61890/c/conv-1"),
            Some("My Chat - Antigravity"),
            false,
        ),
        (
            Some("http://127.0.0.1:61890@evil.com/c/conv-1"),
            None,
            false,
        ),
        (Some("http://127.0.0.1:0/c/conv-1"), None, false),
        (Some("http://127.0.0.1:+61890/c/conv-1"), None, false),
        (
            Some("file:///c/conv-1"),
            Some("My Chat - Antigravity"),
            false,
        ),
        (Some("data:text/html,<!doctype html>"), None, false),
    ] {
        assert_eq!(
            is_antigravity_hub_web_area(url, title),
            expected,
            "url={url:?} title={title:?}"
        );
    }

    let mut visited_forbidden = Vec::new();
    let controls_obs = observe_tree_once(
        Owned::text("window").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |element| {
            let id = element.string().unwrap();
            if id.ends_with("-child") {
                visited_forbidden.push(id.clone());
            }
            read_observed_node(
                ObservationPurpose::AntigravityControls,
                |names| match (id.as_str(), names) {
                    ("window", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWindow"),
                        None,
                        None,
                        ax_array(&[
                            "http-hub-wcv",
                            "http-spoof-wcv",
                            "http-userinfo-wcv",
                            "file-wcv",
                        ]),
                    ]),
                    (
                        "http-spoof-wcv" | "http-userinfo-wcv" | "file-wcv",
                        ["AXRole", "AXSubrole", "AXHidden", "AXChildren"],
                    ) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&[&format!("{id}-child")]),
                    ]),
                    ("http-spoof-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("http://127.0.0.1.evil.com:61890/c/conv-1"),
                        Owned::text("My Chat - Antigravity"),
                    ]),
                    ("http-userinfo-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("http://127.0.0.1:61890@evil.com/c/conv-1"),
                        Owned::text("My Chat - Antigravity"),
                    ]),
                    ("file-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("file:///c/conv-1"),
                        Owned::text("My Chat - Antigravity"),
                    ]),
                    ("http-hub-wcv", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["http-voice-btn"]),
                        ])
                    }
                    ("http-hub-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("http://127.0.0.1:61890/c/conv-http?project=proj-a"),
                        Owned::text("My Chat - Antigravity"),
                    ]),
                    ("http-voice-btn", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![Owned::text("AXButton"), None, None, ax_array(&[])])
                    }
                    ("http-voice-btn", ["AXDescription", "AXTitle", "AXEnabled"]) => {
                        Ok(vec![Owned::text("Record voice memo"), None, unsafe {
                            Some(Owned(CFRetain(kCFBooleanTrue)))
                        }])
                    }
                    (other, batch) => panic!("unexpected AX read on {other}: {batch:?}"),
                },
                |_| Ok(true),
                || Ok(vec!["AXPress".to_string()]),
            )
        },
    )
    .unwrap();
    assert!(
        visited_forbidden.is_empty(),
        "visited: {visited_forbidden:?}"
    );
    assert_eq!(
        read_hub_active_cid(&controls_obs).1.as_deref(),
        Some("conv-http")
    );
    assert!(controls_obs
        .nodes
        .iter()
        .any(|n| n.data.role == "AXButton" && n.data.label == "Record voice memo"));

    let sessions_obs = observe_tree_once(
        Owned::text("window").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |element| {
            let id = element.string().unwrap();
            read_observed_node(
                ObservationPurpose::Sessions,
                |names| match (id.as_str(), names) {
                    ("window", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWindow"),
                        None,
                        None,
                        ax_array(&["http-hub-wcv", "evil-wcv"]),
                    ]),
                    ("http-hub-wcv", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&[
                                "http-proj-link",
                                "http-conv-link",
                                "http-evil-link",
                                "http-userinfo-link",
                            ]),
                        ])
                    }
                    ("http-hub-wcv", ["AXURL"]) => {
                        Ok(vec![Owned::text("http://127.0.0.1:61890/c/conv-active")])
                    }
                    ("evil-wcv", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&["evil-wcv-never-visited"]),
                    ]),
                    ("evil-wcv", ["AXURL"]) => Ok(vec![Owned::text("http://example.com/c/spoof")]),
                    (
                        "http-proj-link" | "http-conv-link" | "http-evil-link"
                        | "http-userinfo-link",
                        ["AXRole", "AXSubrole", "AXHidden", "AXChildren"],
                    ) => Ok(vec![Owned::text("AXLink"), None, None, ax_array(&[])]),
                    ("http-proj-link", ["AXDescription", "AXTitle", "AXEnabled", "AXURL"]) => {
                        Ok(vec![
                            Owned::text("New Conversation"),
                            None,
                            unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                            Owned::text("http://127.0.0.1:61890/?project=proj-a"),
                        ])
                    }
                    ("http-conv-link", ["AXDescription", "AXTitle", "AXEnabled", "AXURL"]) => {
                        Ok(vec![
                            Owned::text("HTTP Chat"),
                            None,
                            unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                            Owned::text("http://127.0.0.1:61890/c/conv-2"),
                        ])
                    }
                    ("http-evil-link", ["AXDescription", "AXTitle", "AXEnabled", "AXURL"]) => {
                        Ok(vec![
                            Owned::text("Evil"),
                            None,
                            unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                            Owned::text("http://127.0.0.1.evil.com:61890/c/conv-3"),
                        ])
                    }
                    ("http-userinfo-link", ["AXDescription", "AXTitle", "AXEnabled", "AXURL"]) => {
                        Ok(vec![
                            Owned::text("Userinfo"),
                            None,
                            unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                            Owned::text("http://127.0.0.1:61890@evil.com/c/conv-4"),
                        ])
                    }
                    (other, batch) => panic!("unexpected AX read on {other}: {batch:?}"),
                },
                |_| panic!("Sessions never queries settable"),
                || Ok(vec!["AXPress".to_string()]),
            )
        },
    )
    .unwrap();
    let pressable_by_label = |label: &str| {
        sessions_obs
            .nodes
            .iter()
            .find(|n| n.data.label == label)
            .map(|n| n.data.pressable)
    };
    assert_eq!(pressable_by_label("New Conversation"), Some(true));
    assert_eq!(pressable_by_label("HTTP Chat"), Some(true));
    assert_eq!(pressable_by_label("Evil"), Some(false));
    assert_eq!(pressable_by_label("Userinfo"), Some(false));

    let dual_ports = crate::session_navigation::AntigravityUiPorts::new(61890, 61889);
    let http_sidebar = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node("row-http", "AXGroup", "", Some(0), None, None, false),
            node(
                "link-http",
                "AXLink",
                "HTTP Chat",
                Some(1),
                Some("http://127.0.0.1:61890/c/uuid-http"),
                None,
                true,
            ),
            node(
                "arch-http",
                "AXButton",
                "Archive conversation",
                Some(1),
                None,
                None,
                true,
            ),
            node("row-https", "AXGroup", "", Some(0), None, None, false),
            node(
                "link-https",
                "AXLink",
                "HTTPS Chat",
                Some(4),
                Some("https://127.0.0.1:61889/c/uuid-https"),
                None,
                true,
            ),
            node(
                "arch-https",
                "AXButton",
                "Archive conversation",
                Some(4),
                None,
                None,
                true,
            ),
            node("row-cross", "AXGroup", "", Some(0), None, None, false),
            node(
                "link-cross",
                "AXLink",
                "Cross Scheme",
                Some(7),
                Some("http://127.0.0.1:61889/c/uuid-cross"),
                None,
                true,
            ),
            node(
                "arch-cross",
                "AXButton",
                "Archive conversation",
                Some(7),
                None,
                None,
                true,
            ),
        ],
    };
    let rows = observe_sidebar_conversations(&http_sidebar, dual_ports);
    let ids: Vec<&str> = rows.iter().map(|r| r.conversation_id.as_str()).collect();
    assert_eq!(ids, vec!["uuid-http", "uuid-https"]);

    let mut backend = MockSidebarBackend::new(vec![http_sidebar]);
    let target = crate::session_navigation::SessionNavigationWindow {
        pid: 42,
        window: 1,
        selected_urls: vec!["http://127.0.0.1:61890/c/other".into()],
    };
    drive_sidebar_selection(
        &mut backend,
        &target,
        dual_ports,
        "/work/micro-input",
        None,
        "uuid-http",
        &mut || Ok(()),
        &|| true,
        |_, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(backend.pressed_links, vec!["link-http".to_string()]);
}

#[test]
fn select_adjacent_sidebar_conversation_steps_and_handles_edges_and_unknown_active() {
    let empty: Vec<String> = Vec::new();
    assert_eq!(
        select_adjacent_sidebar_conversation(&empty, None, SidebarStepDirection::Next),
        None
    );
    let cids: Vec<String> = ["c1", "c2", "c3"].into_iter().map(str::to_string).collect();
    assert_eq!(
        select_adjacent_sidebar_conversation(&cids, Some("c2"), SidebarStepDirection::Previous),
        Some("c1")
    );
    assert_eq!(
        select_adjacent_sidebar_conversation(&cids, Some("c2"), SidebarStepDirection::Next),
        Some("c3")
    );
    assert_eq!(
        select_adjacent_sidebar_conversation(&cids, Some("c1"), SidebarStepDirection::Previous),
        None
    );
    assert_eq!(
        select_adjacent_sidebar_conversation(&cids, Some("c3"), SidebarStepDirection::Next),
        None
    );
    assert_eq!(
        select_adjacent_sidebar_conversation(&cids, None, SidebarStepDirection::Next),
        Some("c1")
    );
    assert_eq!(
        select_adjacent_sidebar_conversation(
            &cids,
            Some("missing"),
            SidebarStepDirection::Previous
        ),
        Some("c1")
    );
}

#[test]
fn select_post_archive_conversation_picks_next_then_previous_then_none() {
    let cids: Vec<String> = ["c1", "c2", "c3"].into_iter().map(str::to_string).collect();
    assert_eq!(select_post_archive_conversation(&cids, "c2"), Some("c3"));
    assert_eq!(select_post_archive_conversation(&cids, "c1"), Some("c2"));
    assert_eq!(select_post_archive_conversation(&cids, "c3"), Some("c2"));
    let single = vec!["c1".to_string()];
    assert_eq!(select_post_archive_conversation(&single, "c1"), None);
    assert_eq!(select_post_archive_conversation(&cids, "missing"), None);
}

#[test]
fn find_sidebar_row_archive_action_handles_en_zh_running_and_missing() {
    let node = |id: &str,
                role: &str,
                label: &str,
                parent: Option<usize>,
                url: Option<&str>,
                pressable: bool| ObservedNode {
        element: Owned::text(id).unwrap(),
        parent,
        data: NodeData {
            role: role.into(),
            label: label.into(),
            enabled: true,
            pressable,
            url: url.map(str::to_string),
            ..Default::default()
        },
    };

    let observation = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, false),
            node("row-en", "AXGroup", "", Some(0), None, false),
            node(
                "link-en",
                "AXLink",
                "English Idle",
                Some(1),
                Some("https://127.0.0.1:4321/c/cid-en"),
                true,
            ),
            node(
                "btn-en-archive",
                "AXButton",
                "Archive conversation",
                Some(1),
                None,
                true,
            ),
            node("row-zh", "AXGroup", "", Some(0), None, false),
            node(
                "link-zh",
                "AXLink",
                "中文空闲",
                Some(4),
                Some("https://127.0.0.1:4321/c/cid-zh"),
                true,
            ),
            node(
                "btn-zh-archive",
                "AXButton",
                "归档会话",
                Some(4),
                None,
                true,
            ),
            node("row-run-en", "AXGroup", "", Some(0), None, false),
            node(
                "link-run-en",
                "AXLink",
                "Running EN",
                Some(7),
                Some("https://127.0.0.1:4321/c/cid-run-en"),
                true,
            ),
            node(
                "btn-run-en",
                "AXButton",
                "Stop execution",
                Some(7),
                None,
                true,
            ),
            node("row-run-zh", "AXGroup", "", Some(0), None, false),
            node(
                "link-run-zh",
                "AXLink",
                "Running ZH",
                Some(10),
                Some("https://127.0.0.1:4321/c/cid-run-zh"),
                true,
            ),
            node("btn-run-zh", "AXButton", "停止执行", Some(10), None, true),
            node("row-missing", "AXGroup", "", Some(0), None, false),
            node(
                "link-missing",
                "AXLink",
                "No Actions",
                Some(13),
                Some("https://127.0.0.1:4321/c/cid-no-btn"),
                true,
            ),
        ],
    };

    assert_eq!(
        find_sidebar_row_archive_action(&observation, "cid-en"),
        SidebarArchiveLookup::Found {
            archive_button_idx: 3
        }
    );
    assert_eq!(
        find_sidebar_row_archive_action(&observation, "cid-zh"),
        SidebarArchiveLookup::Found {
            archive_button_idx: 6
        }
    );
    assert_eq!(
        find_sidebar_row_archive_action(&observation, "cid-run-en"),
        SidebarArchiveLookup::RunningConversation
    );
    assert_eq!(
        find_sidebar_row_archive_action(&observation, "cid-run-zh"),
        SidebarArchiveLookup::RunningConversation
    );
    assert_eq!(
        find_sidebar_row_archive_action(&observation, "cid-no-btn"),
        SidebarArchiveLookup::ArchiveControlMissing
    );
    assert_eq!(
        find_sidebar_row_archive_action(&observation, "cid-absent"),
        SidebarArchiveLookup::RowNotFound
    );
}
