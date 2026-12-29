use super::*;
#[test]
fn accessibility_cache_tracks_each_process_and_retries_failures() {
    let cache = AccessibilityCache::default();
    let mut calls = 0;
    for (pid, start) in [(10, 1), (20, 1), (10, 1), (10, 2)] {
        cache
            .enable(pid, start, || {
                calls += 1;
                Ok(true)
            })
            .unwrap();
    }
    assert_eq!(calls, 3);
    assert!(cache.enable(30, 1, || Err("failed".into())).is_err());
    cache
        .enable(30, 1, || {
            calls += 1;
            Ok(false)
        })
        .unwrap();
    cache
        .enable(30, 1, || {
            calls += 1;
            Ok(true)
        })
        .unwrap();
    assert_eq!(calls, 5);
}

#[test]
fn accessibility_cache_requires_confirmed_enablement() {
    assert!(
        !enable_application_accessibility_with(|_| Ok(true), |_| Ok(Some(false)), |_| 0).unwrap()
    );
}

#[test]
fn accessibility_enablement_falls_back_to_enhanced_ui_when_manual_stays_false() {
    let mut written = Vec::new();
    enable_application_accessibility_with(
        |name| Ok(name == "AXManualAccessibility"),
        |_| Ok(Some(false)),
        |name| {
            written.push(name.to_string());
            if name == "AXEnhancedUserInterface" {
                -25208
            } else {
                0
            }
        },
    )
    .unwrap();
    assert_eq!(
        written,
        vec![
            "AXManualAccessibility".to_string(),
            "AXEnhancedUserInterface".to_string()
        ]
    );
}

#[test]
fn codex_window_snapshot_separates_sidebar_active_row_main_pane_and_resume_errors() {
    let n = |parent: Option<usize>,
             role: &str,
             title: &str,
             desc: &str,
             val: &str,
             aria: Option<&str>| CodexObservedNode {
        parent,
        role: role.into(),
        title: title.into(),
        description: desc.into(),
        value: val.into(),
        aria_current: aria.map(str::to_owned),
        url: None,
    };
    let nodes = vec![
        n(None, "AXWindow", "Same Title", "", "", None),
        n(Some(0), "AXToolbar", "", "Chat toolbar", "", None),
        n(Some(1), "AXImage", "", "Project: micro-input", "", None),
        n(Some(0), "AXWebArea", "", "", "", None),
        n(Some(3), "AXList", "", "Threads", "", None),
        n(Some(4), "AXButton", "Same Title", "", "", Some("page")),
        n(Some(5), "AXStaticText", "", "", "Active row subtitle", None),
        n(Some(4), "AXButton", "Same Title", "", "", None),
        n(
            Some(7),
            "AXStaticText",
            "",
            "",
            "Inactive sibling row text",
            None,
        ),
        n(Some(3), "AXGroup", "", "Main", "", None),
        n(
            Some(9),
            "AXStaticText",
            "",
            "",
            "Main pane target message",
            None,
        ),
        n(Some(9), "AXList", "", "", "", None),
        n(Some(11), "AXListMarker", "", "", "•", None),
        n(
            Some(11),
            "AXStaticText",
            "",
            "",
            "Bullet item inside main pane",
            None,
        ),
    ];
    let snap = summarize_codex_window("Same Title".into(), &nodes);
    assert_eq!(snap.window_title, "Same Title");
    assert_eq!(snap.toolbar_project.as_deref(), Some("micro-input"));
    assert_eq!(
        snap.active_sidebar_texts,
        vec!["Same Title".to_string(), "Active row subtitle".to_string()]
    );
    assert_eq!(
        snap.main_pane_texts,
        vec![
            "Main pane target message".to_string(),
            "Bullet item inside main pane".to_string()
        ]
    );
    assert!(snap.web_area_urls.is_empty());
    assert!(!snap.has_resume_error);

    let mut url_nodes = nodes.clone();
    url_nodes[3].url = Some("  app://-/threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0  ".into());
    url_nodes.push(CodexObservedNode {
        parent: Some(0),
        role: "AXWebArea".into(),
        title: String::new(),
        description: String::new(),
        value: String::new(),
        aria_current: None,
        url: Some("app://-/threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0".into()),
    });
    let url_snap = summarize_codex_window("Same Title".into(), &url_nodes);
    assert_eq!(
        url_snap.web_area_urls,
        vec!["app://-/threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0".to_string()]
    );

    let err_nodes = vec![
        n(None, "AXWindow", "ChatGPT", "", "", None),
        n(Some(0), "AXWebArea", "", "", "", None),
        n(
            Some(1),
            "AXStaticText",
            "",
            "",
            "Failed to resume chat: no rollout found for thread id 0000",
            None,
        ),
    ];
    let err_snap = summarize_codex_window("ChatGPT".into(), &err_nodes);
    assert!(err_snap.has_resume_error);

    let short_err_snap = summarize_codex_window("Other Title".into(), &err_nodes);
    assert!(short_err_snap.has_resume_error);

    let normal_chat_nodes = vec![
        n(None, "AXWindow", "Debug chat", "", "", None),
        n(Some(0), "AXWebArea", "", "", "", None),
        n(
            Some(1),
            "AXStaticText",
            "",
            "",
            "Why did it say Failed to resume chat?",
            None,
        ),
    ];
    let normal_snap = summarize_codex_window("Debug chat".into(), &normal_chat_nodes);
    assert!(!normal_snap.has_resume_error);

    let attention_nodes = vec![
        n(None, "AXWindow", "Active Thread", "", "", None),
        n(Some(0), "AXToolbar", "", "Chat toolbar", "", None),
        n(Some(1), "AXImage", "", "Project: micro-input", "", None),
        n(Some(0), "AXWebArea", "", "", "", None),
        n(Some(3), "AXList", "", "Threads", "", None),
        n(Some(4), "AXButton", "Active Thread", "", "", Some("page")),
        n(Some(5), "AXStaticText", "", "", "2m", None),
        n(Some(4), "AXButton", "Deploy Staging", "", "", None),
        n(Some(7), "AXStaticText", "", "", "Needs approval", None),
        n(Some(7), "AXStaticText", "", "", "2m", None),
        n(Some(7), "AXStaticText", "", "", "+12 -4", None),
        n(Some(4), "AXButton", "", "", "", None),
        n(Some(11), "AXStaticText", "", "", "迁移数据库", None),
        n(Some(11), "AXStaticText", "", "", "需要批准", None),
        n(Some(11), "AXStaticText", "", "", "just now", None),
        n(Some(11), "AXStaticText", "", "", "+12", None),
        n(Some(4), "AXButton", "Fix needs approval copy", "", "", None),
        n(Some(16), "AXStaticText", "", "", "Running", None),
    ];
    let second_window_nodes = vec![
        n(None, "AXWindow", "Other Window", "", "", None),
        n(Some(0), "AXToolbar", "", "Chat toolbar", "", None),
        n(Some(1), "AXImage", "", "Project: sibling-repo", "", None),
        n(Some(0), "AXWebArea", "", "", "", None),
        n(Some(3), "AXList", "", "Threads", "", None),
        n(Some(4), "AXButton", "Audit Auth", "", "", None),
        n(Some(5), "AXStaticText", "", "", "Needs input", None),
        n(Some(5), "AXStaticText", "", "", "15mins", None),
    ];
    let live_signals =
        summarize_codex_live_window_signals_multi(true, &attention_nodes, &[second_window_nodes]);
    assert!(live_signals.is_frontmost);
    assert_eq!(live_signals.toolbar_project.as_deref(), Some("micro-input"));
    assert_eq!(
        live_signals.active_sidebar_texts,
        vec!["Active Thread".to_string(), "2m".to_string()]
    );
    assert_eq!(
        live_signals.attention_sidebar_titles,
        vec![
            "Deploy Staging".to_string(),
            "迁移数据库".to_string(),
            "Audit Auth".to_string()
        ]
    );
    assert_eq!(
        live_signals.attention_windows,
        vec![
            (
                Some("micro-input".to_string()),
                vec!["Deploy Staging".to_string(), "迁移数据库".to_string()]
            ),
            (
                Some("sibling-repo".to_string()),
                vec!["Audit Auth".to_string()]
            )
        ]
    );
}

#[test]
fn read_observed_node_extracts_popup_button_and_menu_item_labels_and_pressability() {
    for (role, label, expected_expanded) in [
        ("AXPopUpButton", "GPT-5.4 Standard", Some(false)),
        ("AXMenuItem", "Select model", None),
    ] {
        let mut pass = 0usize;
        let observed = read_observed_node(
            ObservationPurpose::Controls,
            |names| {
                pass += 1;
                if pass == 1 {
                    assert_eq!(names, &["AXRole", "AXSubrole", "AXHidden", "AXChildren"]);
                    Ok(vec![Owned::text(role), None, None, None])
                } else if role == "AXPopUpButton" {
                    assert_eq!(
                        names,
                        &["AXDescription", "AXTitle", "AXEnabled", "AXExpanded"]
                    );
                    Ok(vec![None, Owned::text(label), None, unsafe {
                        Some(Owned(CFRetain(kCFBooleanFalse)))
                    }])
                } else {
                    assert_eq!(names, &["AXDescription", "AXTitle", "AXEnabled"]);
                    Ok(vec![None, Owned::text(label), None])
                }
            },
            |_| Ok(false),
            || Ok(vec!["AXPress".to_string()]),
        )
        .unwrap()
        .expect("popup/menu control must be observed");
        assert_eq!(observed.role, role);
        assert_eq!(observed.label, label);
        assert!(observed.enabled);
        assert!(observed.pressable);
        assert_eq!(observed.expanded, expected_expanded);
    }

    let provider = NativeAxProvider {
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
    let trigger = provider
        .control_from_node_data(
            7,
            NodeData {
                role: "AXPopUpButton".into(),
                label: "Select model, current: Gemini 4 Carbon High".into(),
                enabled: true,
                pressable: true,
                expanded: Some(false),
                ..Default::default()
            },
        )
        .expect("Antigravity Select model popup button must be observed");
    assert!(trigger.pressable);
    assert_eq!(trigger.expanded, Some(false));
    for excluded in [
        "Agent permissions",
        "Add context",
        "Display options",
        "Project options",
        "Customize sections",
        "Notifications",
        "Extensions",
    ] {
        assert!(provider
            .control_from_node_data(
                8,
                NodeData {
                    role: "AXPopUpButton".into(),
                    label: excluded.into(),
                    enabled: true,
                    pressable: true,
                    expanded: Some(false),
                    ..Default::default()
                },
            )
            .is_none());
    }
}

#[test]
fn codex_ax_traversal_enforces_depth_and_node_caps() {
    let leaf = Owned::text("leaf").unwrap();
    assert!(collect_codex_nodes(
        Owned::text("wide").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |_| Ok(Some(CodexAxNodeData {
            role: "AXGroup".into(),
            children: vec![leaf.clone(); MAX_NODES],
            ..Default::default()
        }))
    )
    .is_err());
}

#[test]
fn owned_text_returns_none_when_cfstring_create_returns_null() {
    unsafe extern "C" fn null_cfstring(_: Ref, _: *const u8, _: isize, _: u32, _: u8) -> Ref {
        std::ptr::null()
    }
    assert!(Owned::text_with("hello", null_cfstring).is_none());
    assert!(Owned::text("hello").is_some());
}

#[test]
fn codex_toggle_checkboxes_prefer_ax_value_over_false_ax_expanded() {
    let observation = WindowObservation {
        nodes: vec![
            ObservedNode {
                element: Owned::text("codex-root").unwrap(),
                parent: None,
                data: NodeData {
                    role: "AXWindow".into(),
                    label: "ChatGPT".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("codex-activity-checkbox").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXCheckBox".into(),
                    label: "Activity view".into(),
                    enabled: true,
                    pressable: true,
                    expanded: None,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("codex-side-panel-checkbox").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXCheckBox".into(),
                    label: "Toggle side panel".into(),
                    enabled: true,
                    pressable: true,
                    expanded: None,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("codex-hide-sidebar-button").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Hide sidebar".into(),
                    enabled: true,
                    pressable: true,
                    expanded: None,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("codex-unrelated-checkbox").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXCheckBox".into(),
                    label: "Summary".into(),
                    enabled: true,
                    pressable: true,
                    expanded: None,
                    ..Default::default()
                },
            },
        ],
    };

    let mut value_queries = Vec::new();
    let mut expanded_queries = Vec::new();
    let filtered = NativeAxProvider::filter_controls_from_observation_with_toggles(
        &observation,
        Some("com.openai.codex"),
        |node_idx, _| Ok(node_idx as u64 + 1),
        |elem| {
            let key = elem.string().unwrap_or_default();
            expanded_queries.push(key.clone());
            // Electron reports AXExpanded=false on AXCheckBox toggle buttons even when pressed.
            Some(key == "codex-hide-sidebar-button")
        },
        |elem| {
            let key = elem.string().unwrap_or_default();
            value_queries.push(key.clone());
            match key.as_str() {
                "codex-activity-checkbox" => Some(true),
                "codex-side-panel-checkbox" => Some(false),
                _ => None,
            }
        },
    )
    .unwrap();

    assert_eq!(
        value_queries,
        vec!["codex-activity-checkbox", "codex-side-panel-checkbox"]
    );
    assert_eq!(expanded_queries, vec!["codex-hide-sidebar-button"]);
    assert!(
        !filtered.controls.iter().any(|c| c.label == "Summary"),
        "unrelated Codex checkboxes must not be admitted"
    );
    let activity = filtered
        .controls
        .iter()
        .find(|c| c.label == "Activity view")
        .expect("Activity view must be retained");
    assert_eq!(activity.expanded, Some(true));
    let side_panel = filtered
        .controls
        .iter()
        .find(|c| c.label == "Toggle side panel")
        .expect("Toggle side panel must be retained");
    assert_eq!(side_panel.expanded, Some(false));
    let sidebar = filtered
        .controls
        .iter()
        .find(|c| c.label == "Hide sidebar")
        .expect("Hide sidebar must be retained");
    assert_eq!(sidebar.expanded, Some(true));
}
