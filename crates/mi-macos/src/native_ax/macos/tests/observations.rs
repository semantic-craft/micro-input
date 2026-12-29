use super::*;
#[test]
fn codex_dictation_controls_remain_observed_when_disabled() {
    let provider = NativeAxProvider::default();
    for label in [
        "Dictate",
        "听写",
        "Stop dictation",
        "停止听写",
        "Finishing dictation",
        "正在完成听写",
    ] {
        let control = provider
            .control_from_node_data(
                1,
                NodeData {
                    role: "AXButton".into(),
                    label: label.into(),
                    enabled: false,
                    pressable: false,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(control.label, label);
        assert!(!control.enabled);
        assert!(!control.pressable);
    }
}

#[test]
fn codex_native_submit_rejects_observed_recording_or_finishing_controls() {
    let mut window = ManagedWindow {
        identity: ManagedWindowIdentity {
            bundle_id: "com.openai.codex".into(),
            pid: 100,
            window_id: 1,
            scope_id: 0,
            title: "Test".into(),
        },
        controls: vec![],
    };
    assert!(crate::managed_controls::validate_codex_submit(&window).is_ok());
    for (label, enabled, pressable, allowed) in [
        ("Dictate", true, true, true),
        ("听写", true, true, true),
        ("Dictate", false, true, false),
        ("Stop dictation", true, true, false),
        ("Finishing dictation", false, false, false),
        ("正在完成听写", false, false, false),
    ] {
        window.controls = vec![ManagedControl {
            id: 2,
            role: "AXButton".into(),
            label: label.into(),
            enabled,
            pressable,
            editable: false,
            focused: false,
            expanded: None,
        }];
        assert_eq!(
            crate::managed_controls::validate_codex_submit(&window).is_ok(),
            allowed,
            "{label}"
        );
    }
    window.controls[0].label = "Dictate".into();
    window.controls[0].enabled = true;
    window.controls[0].pressable = true;
    window.controls.push(ManagedControl {
        id: 3,
        ..window.controls[0].clone()
    });
    assert!(crate::managed_controls::validate_codex_submit(&window).is_err());
}

#[test]
fn grokbot_status_node_and_trilingual_controls_are_captured_and_guarded() {
    let status_data = read_observed_node(
        ObservationPurpose::Controls,
        |names| {
            Ok(names
                .iter()
                .map(|name| match *name {
                    "AXRole" => Owned::text("AXGroup"),
                    "AXSubrole" => Owned::text("AXApplicationStatus"),
                    "AXHidden" => Some(unsafe { Owned(CFRetain(kCFBooleanFalse)) }),
                    "AXChildren" => None,
                    "AXDescription" => Owned::text("正在转写语音输入…"),
                    "AXTitle" => None,
                    "AXEnabled" => Some(unsafe { Owned(CFRetain(kCFBooleanTrue)) }),
                    _ => None,
                })
                .collect())
        },
        |_| Ok(false),
        || Ok(Vec::new()),
    )
    .unwrap()
    .expect("AXApplicationStatus node observed");
    assert_eq!(status_data.role, "AXGroup");
    assert_eq!(status_data.label, "正在转写语音输入…");
    assert!(!status_data.pressable);

    let status_control = NativeAxProvider::managed_control_from_node(
        Some(ManagedAdapter::GrokBot),
        41,
        &status_data,
    )
    .expect("Grok Bot transcribing status node retained");
    assert_eq!(status_control.label, "正在转写语音输入…");
    assert!(!status_control.pressable);

    for (label, pressable, enabled) in [
        ("Start voice input", true, true),
        ("开始语音输入", true, true),
        ("開始語音輸入", true, true),
        ("Stop dictation", true, true),
        ("停止听写", true, true),
        ("停止聽寫", true, true),
        ("Start voice chat", true, true),
        ("发起语音聊天", true, true),
        ("發起語音聊天", true, true),
        ("Hang up", true, true),
        ("挂断", false, false),
        ("掛斷", true, false),
        ("Send message", true, true),
        ("发送消息", true, true),
        ("傳送訊息", true, true),
    ] {
        let retained = NativeAxProvider::managed_control_from_node(
            Some(ManagedAdapter::GrokBot),
            50,
            &NodeData {
                role: "AXButton".into(),
                label: label.into(),
                enabled,
                pressable,
                ..Default::default()
            },
        )
        .unwrap_or_else(|| panic!("Grok Bot control must be retained: {label}"));
        assert_eq!(retained.label, label);
        assert_eq!(retained.enabled, enabled);
    }

    let mut window = ManagedWindow {
        identity: ManagedWindowIdentity {
            bundle_id: "com.anysphere.sand".into(),
            pid: 200,
            window_id: 2,
            scope_id: 0,
            title: "Grok Bot".into(),
        },
        controls: vec![],
    };
    assert!(crate::managed_controls::validate_codex_submit(&window).is_ok());
    for (role, label, enabled, pressable, allowed) in [
        ("AXButton", "Start voice input", true, true, true),
        ("AXButton", "开始语音输入", true, true, true),
        ("AXButton", "開始語音輸入", true, true, true),
        ("AXButton", "Stop dictation", true, true, false),
        ("AXButton", "停止听写", true, true, false),
        ("AXButton", "停止聽寫", true, true, false),
        ("AXGroup", "Transcribing voice input…", true, false, false),
        ("AXGroup", "正在转写语音输入…", true, false, false),
        ("AXGroup", "正在轉錄語音輸入…", true, false, false),
    ] {
        window.controls = vec![ManagedControl {
            id: 7,
            role: role.into(),
            label: label.into(),
            enabled,
            pressable,
            editable: false,
            focused: false,
            expanded: None,
        }];
        assert_eq!(
            crate::managed_controls::validate_codex_submit(&window).is_ok(),
            allowed,
            "{label}"
        );
    }
}

#[test]
fn observe_sidebar_conversations_classifies_spinner_unread_and_read_rows_across_layouts() {
    let grouped = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node("list", "AXList", "", Some(0), None, None, false),
            node("row-run", "AXGroup", "", Some(1), None, None, false),
            node(
                "link-run",
                "AXLink",
                "Duplicate Title",
                Some(2),
                Some("https://127.0.0.1:4321/c/uuid-running"),
                None,
                true,
            ),
            node(
                "txt-run",
                "AXStaticText",
                "Duplicate Title",
                Some(3),
                None,
                None,
                false,
            ),
            node(
                "btn-stop",
                "AXButton",
                "Stop execution",
                Some(2),
                None,
                None,
                true,
            ),
            node("row-unread", "AXGroup", "", Some(1), None, None, false),
            node(
                "link-unread",
                "AXLink",
                "Duplicate Title",
                Some(6),
                Some("https://127.0.0.1:4321/c/uuid-unread"),
                None,
                true,
            ),
            node(
                "btn-pin-u",
                "AXButton",
                "Pin conversation",
                Some(6),
                None,
                None,
                true,
            ),
            node(
                "btn-arch-u",
                "AXButton",
                "Archive conversation",
                Some(6),
                None,
                None,
                true,
            ),
            node("row-read", "AXGroup", "", Some(1), None, None, false),
            node(
                "link-read",
                "AXLink",
                "Duplicate Title",
                Some(10),
                Some("https://127.0.0.1:4321/c/uuid-read"),
                None,
                true,
            ),
            node(
                "btn-arch-r",
                "AXButton",
                "Archive conversation",
                Some(10),
                None,
                None,
                true,
            ),
            node("age-r", "AXStaticText", "4h", Some(10), None, None, false),
            node("chat-pane", "AXGroup", "", Some(0), None, None, false),
            node(
                "body-link",
                "AXLink",
                "Spoofed Chat Link",
                Some(14),
                Some("https://127.0.0.1:4321/c/uuid-spoof"),
                None,
                true,
            ),
        ],
    };
    assert_eq!(
        observe_sidebar_conversations(
            &grouped,
            crate::session_navigation::AntigravityUiPorts::single(4321),
        ),
        vec![
            SidebarConversationObservation {
                conversation_id: "uuid-running".into(),
                title: "Duplicate Title".into(),
                state: SidebarRowVisualState::InProgress,
            },
            SidebarConversationObservation {
                conversation_id: "uuid-unread".into(),
                title: "Duplicate Title".into(),
                state: SidebarRowVisualState::UnreadIdle,
            },
            SidebarConversationObservation {
                conversation_id: "uuid-read".into(),
                title: "Duplicate Title".into(),
                state: SidebarRowVisualState::ReadIdle,
            },
        ]
    );

    let flattened = WindowObservation {
        nodes: vec![
            node("list", "AXGroup", "", None, None, None, false),
            node(
                "link-1",
                "AXLink",
                "",
                Some(0),
                Some("https://127.0.0.1:4321/c/flat-unread"),
                None,
                true,
            ),
            node(
                "title-1",
                "AXStaticText",
                "Same Name",
                Some(1),
                None,
                None,
                false,
            ),
            node(
                "arch-1",
                "AXButton",
                "Archive conversation",
                Some(0),
                None,
                None,
                true,
            ),
            node(
                "link-2",
                "AXLink",
                "Same Name",
                Some(0),
                Some("https://127.0.0.1:4321/c/flat-read"),
                None,
                true,
            ),
            node(
                "arch-2",
                "AXButton",
                "Archive conversation",
                Some(0),
                None,
                None,
                true,
            ),
            node("age-2", "AXStaticText", "10m", Some(0), None, None, false),
            node(
                "link-3",
                "AXLink",
                "Same Name",
                Some(0),
                Some("https://127.0.0.1:4321/c/flat-run"),
                None,
                true,
            ),
            node(
                "stop-3",
                "AXButton",
                "Stop execution",
                Some(0),
                None,
                None,
                true,
            ),
            node(
                "see-all",
                "AXButton",
                "See all (8)",
                Some(0),
                None,
                None,
                true,
            ),
        ],
    };
    assert_eq!(
        observe_sidebar_conversations(
            &flattened,
            crate::session_navigation::AntigravityUiPorts::single(4321),
        ),
        vec![
            SidebarConversationObservation {
                conversation_id: "flat-unread".into(),
                title: "Same Name".into(),
                state: SidebarRowVisualState::UnreadIdle,
            },
            SidebarConversationObservation {
                conversation_id: "flat-read".into(),
                title: "Same Name".into(),
                state: SidebarRowVisualState::ReadIdle,
            },
            SidebarConversationObservation {
                conversation_id: "flat-run".into(),
                title: "Same Name".into(),
                state: SidebarRowVisualState::InProgress,
            },
        ]
    );
}

#[test]
fn direct_sidebar_link_verification_rejects_spoofed_urls_and_window_changes() {
    let window = Owned::text("window-1").unwrap();
    let link = Owned::text("link-target").unwrap();
    for (scenario, win_id, role, enabled, live_url, should_succeed) in [
        (
            "valid",
            "window-1",
            "AXLink",
            true,
            "https://127.0.0.1:4321/c/target-id",
            true,
        ),
        (
            "wrong-window",
            "window-2",
            "AXLink",
            true,
            "https://127.0.0.1:4321/c/target-id",
            false,
        ),
        (
            "wrong-role",
            "window-1",
            "AXButton",
            true,
            "https://127.0.0.1:4321/c/target-id",
            false,
        ),
        (
            "disabled",
            "window-1",
            "AXLink",
            false,
            "https://127.0.0.1:4321/c/target-id",
            false,
        ),
        (
            "spoof-origin",
            "window-1",
            "AXLink",
            true,
            "https://evil.example:4321/c/target-id",
            false,
        ),
        (
            "spoof-port",
            "window-1",
            "AXLink",
            true,
            "https://127.0.0.1:9999/c/target-id",
            false,
        ),
        (
            "spoof-prefix",
            "window-1",
            "AXLink",
            true,
            "https://127.0.0.1:4321/c/target-id-extra",
            false,
        ),
        (
            "spoof-nested",
            "window-1",
            "AXLink",
            true,
            "https://127.0.0.1:4321/c/target-id/sub",
            false,
        ),
    ] {
        let outcome = verify_sidebar_link_with(
            &window,
            &link,
            crate::session_navigation::AntigravityUiPorts::single(4321),
            "target-id",
            mi_test_support::epoch() + Duration::from_millis(400),
            |_, names, _| {
                Ok(names
                    .iter()
                    .map(|name| match *name {
                        "AXWindow" => Owned::text(win_id),
                        "AXRole" => Owned::text(role),
                        "AXEnabled" => unsafe {
                            Some(Owned(CFRetain(if enabled {
                                kCFBooleanTrue
                            } else {
                                kCFBooleanFalse
                            })))
                        },
                        "AXURL" => Owned::text(live_url),
                        _ => None,
                    })
                    .collect())
            },
        );
        assert_eq!(outcome.is_ok(), should_succeed, "{scenario}");
    }
}

#[test]
fn cancellation_while_query_is_applying_never_rewrites_the_query() {
    let writes = std::cell::Cell::new(0);
    let mut reads = 0;
    let result = write_with_readback(
        || {
            writes.set(writes.get() + 1);
            Ok(())
        },
        || {
            reads += 1;
            if reads == 1 {
                Ok(false)
            } else {
                Err(blocked("session_navigation_retired"))
            }
        },
        "value_not_applied",
    );
    assert_eq!(
        result.unwrap_err(),
        "unconfirmed:blocked:session_navigation_retired"
    );
    assert_eq!(writes.get(), 1);
    assert_eq!(reads, 2);
}

#[test]
fn unsupported_attributes_are_absent_but_failed_reads_abort_observation() {
    for code in [-25205i32, -25212] {
        let value =
            unsafe { Owned::from_create(AXValueCreate(5, (&code as *const i32).cast())) }.unwrap();
        assert!(decode_attribute_slot(value).unwrap().is_none());
    }
    let code = -25204i32;
    let value =
        unsafe { Owned::from_create(AXValueCreate(5, (&code as *const i32).cast())) }.unwrap();
    assert!(decode_attribute_slot(value).is_err());
    let value = decode_attribute_slot(Owned::text("AXLink").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(value.string().as_deref(), Some("AXLink"));
}

#[test]
fn successful_write_with_failed_observation_is_unconfirmed_and_never_retried() {
    let writes = std::cell::Cell::new(0);
    let result = write_with_readback(
        || {
            writes.set(writes.get() + 1);
            Ok(())
        },
        || Err("blocked:ax_attribute_-25204".into()),
        "value_readback",
    );
    assert_eq!(writes.get(), 1);
    assert_eq!(
        result.unwrap_err(),
        "unconfirmed:blocked:ax_attribute_-25204"
    );
    assert!(write_with_readback(
        || Err("unconfirmed:ax_set_-25204".into()),
        || panic!("no read after failed write"),
        "value_readback"
    )
    .is_err());
}

#[test]
fn a_partial_tree_never_publishes_a_unique_candidate() {
    let mut visited = 0;
    let observation = observe_fixture_tree(
        Owned::text("root").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |element| {
            visited += 1;
            match element.string().as_deref() {
                Some("root") => Ok(Some(NodeData {
                    children: vec![
                        Owned::text("candidate").unwrap(),
                        Owned::text("unreadable").unwrap(),
                    ],
                    ..Default::default()
                })),
                Some("candidate") => Ok(Some(NodeData {
                    role: "AXLink".into(),
                    url: Some("https://127.0.0.1:1/c/target".into()),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                })),
                _ => Err("blocked:ax_attribute_-25204".into()),
            }
        },
    );
    assert_eq!(visited, 3);
    assert!(observation.is_err());
    let complete = observe_fixture_tree(
        Owned::text("leaf").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |_| Ok(Some(NodeData::default())),
    )
    .unwrap();
    assert_eq!(complete.nodes.len(), 1);
}

#[test]
fn transient_rebuild_discards_the_entire_incomplete_attempt() {
    let mut attempt = 0;
    let observation = observe_fixture_tree(
        Owned::text("window").unwrap(),
        mi_test_support::epoch() + Duration::from_millis(300),
        |element| match element.string().as_deref() {
            Some("window") => {
                attempt += 1;
                let children = if attempt == 1 {
                    vec![
                        Owned::text("old-candidate").unwrap(),
                        Owned::text("retired-node").unwrap(),
                    ]
                } else {
                    vec![Owned::text("new-candidate").unwrap()]
                };
                Ok(Some(NodeData {
                    children,
                    ..Default::default()
                }))
            }
            Some("retired-node") => Err("blocked:ax_batch_-25202".into()),
            _ => Ok(Some(NodeData {
                role: "AXLink".into(),
                ..Default::default()
            })),
        },
    )
    .unwrap();
    assert_eq!(attempt, 2);
    assert_eq!(observation.nodes.len(), 2);
    assert_eq!(
        observation.nodes[1].element.string().as_deref(),
        Some("new-candidate")
    );
    assert!(observe_fixture_tree(
        Owned::text("retired-window").unwrap(),
        mi_test_support::epoch() + Duration::from_millis(20),
        |_| Err("blocked:ax_batch_-25202".into())
    )
    .is_err());
}

#[test]
fn traversal_refuses_cycles_deadlines_and_oversized_frontiers() {
    assert!(observe_fixture_tree(
        Owned::text("cycle").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |element| Ok(Some(NodeData {
            children: vec![element.clone()],
            ..Default::default()
        }))
    )
    .is_err());
    assert!(observe_fixture_tree(
        Owned::text("expired").unwrap(),
        mi_test_support::epoch() - Duration::from_millis(1),
        |_| panic!("expired reads must not start")
    )
    .is_err());
    let leaf = Owned::text("leaf").unwrap();
    assert!(observe_fixture_tree(
        Owned::text("wide").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |_| Ok(Some(NodeData {
            children: vec![leaf.clone(); MAX_NODES],
            ..Default::default()
        }))
    )
    .is_err());
}

#[test]
#[ignore = "read-only observation of the running Antigravity window"]
fn native_window_observation_reads_both_purposes_without_input_values() {
    use crate::session_navigation::SessionNavigationProvider;
    let pid = crate::session_navigation::antigravity_process_id().expect("running Antigravity");
    let mut sessions = NativeSessionNavigation::default();
    let selected = sessions.capture(pid).unwrap();
    assert!(selected
        .selected_urls
        .iter()
        .any(|url| { crate::session_navigation::parse_antigravity_loopback_url(url).is_some() }));
    let mut controls = NativeAxProvider::default();
    let snapshot = controls
        .capture(
            "com.google.antigravity",
            CaptureScope::FocusedPane,
            WindowActivationPolicy::PreserveFocus,
        )
        .unwrap();
    assert_eq!(snapshot.identity.pid, pid);
    assert!(snapshot.controls.iter().any(|control| control.editable));
    assert_eq!(
        controls.read(&snapshot.identity).unwrap().identity,
        snapshot.identity
    );
}
