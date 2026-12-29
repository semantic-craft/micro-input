use super::*;
#[test]
fn project_sidebar_reads_help_and_hub_title_and_skips_transcript_and_guest() {
    let observation = observe_tree_once(
        Owned::text("hub").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |element| {
            let id = element.string().unwrap();
            read_observed_node(
                ObservationPurpose::ProjectSidebar,
                |names| {
                    Ok(names
                        .iter()
                        .map(|name| match (id.as_str(), *name) {
                            ("hub" | "guest", "AXRole") => Owned::text("AXWebArea"),
                            ("hub", "AXTitle") => Owned::text("demo - Antigravity"),
                            ("hub", "AXChildren") => ax_array(&["project", "new", "chat", "guest"]),
                            ("guest", "AXURL") => Owned::text("https://example.org"),
                            ("guest" | "chat", "AXChildren") => ax_array(&["forbidden"]),
                            ("chat", "AXRole") => Owned::text("AXGroup"),
                            ("chat", "AXHelp") => Owned::text("Conversation turns"),
                            ("project", "AXRole") => Owned::text("AXButton"),
                            ("project", "AXTitle") => Owned::text("demo"),
                            ("new", "AXRole") => Owned::text("AXLink"),
                            ("new", "AXHelp") => Owned::text("在项目中新建对话"),
                            ("forbidden", _) => panic!("must prune unrelated descendants"),
                            _ => None,
                        })
                        .collect())
                },
                |_| unreachable!(),
                || Ok(vec!["AXPress".into()]),
            )
        },
    )
    .unwrap();
    let nodes = observation.nodes;
    assert_eq!(nodes[0].data.label, "demo - Antigravity");
    assert_eq!(nodes[1].data.label, "demo");
    assert_eq!(nodes[2].data.label, "在项目中新建对话");
    assert!(nodes[2].data.pressable);
}

#[test]
fn session_documents_prunes_non_empty_web_areas_after_traversing_wrappers() {
    let mut container_batches = 0;
    let observation = observe_tree_once(
        Owned::text("window").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        |element| {
            let id = element.string().unwrap();
            read_observed_node(
                ObservationPurpose::SessionDocuments,
                |names| match (id.as_str(), names) {
                    ("window", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        container_batches += 1;
                        Ok(vec![
                            Owned::text("AXWindow"),
                            None,
                            None,
                            ax_array(&["split"]),
                        ])
                    }
                    ("split", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        container_batches += 1;
                        Ok(vec![
                            Owned::text("AXSplitGroup"),
                            None,
                            None,
                            ax_array(&["empty-wrapper", "none-wrapper"]),
                        ])
                    }
                    ("empty-wrapper", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["conversation"]),
                        ])
                    }
                    ("empty-wrapper", ["AXURL"]) => Ok(vec![Owned::text("")]),
                    ("conversation", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["conversation-dom"]),
                        ])
                    }
                    ("conversation", ["AXURL"]) => {
                        Ok(vec![Owned::text("https://127.0.0.1:4321/c/target")])
                    }
                    ("none-wrapper", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["background"]),
                        ])
                    }
                    ("none-wrapper", ["AXURL"]) => Ok(vec![None]),
                    ("background", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&["background-dom"]),
                    ]),
                    ("background", ["AXURL"]) => Ok(vec![Owned::text("data:text/html,background")]),
                    (other, batch) => {
                        panic!("unexpected read on {other}: {batch:?}")
                    }
                },
                |_| panic!("SessionDocuments never checks settable"),
                || panic!("SessionDocuments never queries actions"),
            )
        },
    )
    .unwrap();
    assert_eq!(container_batches, 2);
    assert_eq!(
        selected_web_area_urls(&observation),
        vec![
            "https://127.0.0.1:4321/c/target".to_string(),
            "data:text/html,background".to_string(),
        ]
    );
}

#[test]
fn sessions_purpose_batches_links_buttons_and_timestamps_without_extra_action_ipc() {
    let mut action_queries = Vec::new();
    let observation = observe_tree_once(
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
                        ax_array(&[
                            "project-btn",
                            "local-link",
                            "external-link",
                            "disabled-link",
                            "age-text",
                            "conv-turns",
                        ]),
                    ]),
                    ("project-btn", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![Owned::text("AXButton"), None, None, ax_array(&[])])
                    }
                    ("project-btn", ["AXDescription", "AXTitle", "AXEnabled", "AXExpanded"]) => {
                        Ok(vec![
                            None,
                            Owned::text("micro-input"),
                            unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                            unsafe { Some(Owned(CFRetain(kCFBooleanFalse))) },
                        ])
                    }
                    ("local-link", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![Owned::text("AXLink"), None, None, ax_array(&[])])
                    }
                    ("local-link", ["AXDescription", "AXTitle", "AXEnabled", "AXURL"]) => Ok(vec![
                        Owned::text("Fix sidebar"),
                        Owned::text("Fallback"),
                        unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                        Owned::text("https://127.0.0.1:4321/c/c1"),
                    ]),
                    ("external-link", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![Owned::text("AXLink"), None, None, ax_array(&[])])
                    }
                    ("external-link", ["AXDescription", "AXTitle", "AXEnabled", "AXURL"]) => {
                        Ok(vec![
                            Owned::text("Docs"),
                            None,
                            unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                            Owned::text("https://example.com/docs"),
                        ])
                    }
                    ("disabled-link", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![Owned::text("AXLink"), None, None, ax_array(&[])])
                    }
                    ("disabled-link", ["AXDescription", "AXTitle", "AXEnabled", "AXURL"]) => {
                        Ok(vec![
                            Owned::text("Disabled"),
                            None,
                            unsafe { Some(Owned(CFRetain(kCFBooleanFalse))) },
                            Owned::text("https://127.0.0.1:4321/c/c2"),
                        ])
                    }
                    ("age-text", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXStaticText"),
                        None,
                        None,
                        ax_array(&["inline-box-never-visited"]),
                    ]),
                    ("age-text", ["AXValue", "AXEnabled"]) => {
                        Ok(vec![Owned::text("10m"), unsafe {
                            Some(Owned(CFRetain(kCFBooleanTrue)))
                        }])
                    }
                    ("conv-turns", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXGroup"),
                        None,
                        None,
                        ax_array(&["turn-body-never-visited"]),
                    ]),
                    ("conv-turns", ["AXDescription", "AXTitle"]) => {
                        Ok(vec![Owned::text("Conversation turns"), None])
                    }
                    (other, batch) => panic!("unexpected read on {other}: {batch:?}"),
                },
                |_| panic!("Sessions never queries settable"),
                || {
                    action_queries.push(id.clone());
                    Ok(vec!["AXPress".into()])
                },
            )
        },
    )
    .unwrap();
    assert_eq!(
        action_queries,
        vec!["project-btn".to_string(), "local-link".to_string()]
    );
    assert_eq!(observation.nodes.len(), 7);
    assert_eq!(observation.nodes[1].data.expanded, Some(false));
    assert!(observation.nodes[1].data.pressable);
    assert_eq!(observation.nodes[2].data.label, "Fix sidebar");
    assert!(observation.nodes[2].data.pressable);
    assert!(!observation.nodes[3].data.pressable);
    assert!(!observation.nodes[4].data.pressable);
    assert_eq!(observation.nodes[5].data.label, "10m");
    assert!(!observation.nodes[5].data.pressable);
    assert!(observation.nodes[6].data.children.is_empty());
}

#[test]
fn sidebar_selection_fast_paths_already_selected_and_expands_collapsed_sections_without_search() {
    let already_open = SessionNavigationWindow {
        pid: 42,
        window: 1,
        selected_urls: vec!["https://127.0.0.1:4321/c/active-cid".into()],
    };
    let mut backend = MockSidebarBackend::new(vec![]);
    drive_sidebar_selection(
        &mut backend,
        &already_open,
        crate::session_navigation::AntigravityUiPorts::single(4321),
        "/work/micro-input",
        Some("proj-mi"),
        "active-cid",
        &mut || Ok(()),
        &|| true,
        |validate, is_current| {
            validate()?;
            assert!(is_current());
            Ok(())
        },
    )
    .unwrap();
    assert!(backend.pressed_buttons.is_empty());
    assert!(backend.pressed_links.is_empty());

    let other_open = SessionNavigationWindow {
        pid: 42,
        window: 1,
        selected_urls: vec!["https://127.0.0.1:4321/c/other-cid".into()],
    };

    let collapsed_by_project_id = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node("hdr-a", "AXGroup", "", Some(0), None, None, false),
            node(
                "btn-proj-a",
                "AXButton",
                "micro-input",
                Some(1),
                None,
                Some(false),
                true,
            ),
            node(
                "new-proj-a",
                "AXLink",
                "New Conversation in Project",
                Some(1),
                Some("https://127.0.0.1:4321/?project=proj-a"),
                None,
                true,
            ),
            node("hdr-b", "AXGroup", "", Some(0), None, None, false),
            node(
                "btn-proj-b",
                "AXButton",
                "micro-input",
                Some(4),
                None,
                Some(false),
                true,
            ),
            node(
                "new-proj-b",
                "AXLink",
                "New Conversation in Project",
                Some(4),
                Some("https://127.0.0.1:4321/?project=proj-b"),
                None,
                true,
            ),
        ],
    };
    let expanded_with_see_all = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node(
                "btn-proj-other",
                "AXButton",
                "other-repo",
                Some(0),
                None,
                Some(true),
                true,
            ),
            node(
                "see-all-other",
                "AXButton",
                "See all (3)",
                Some(0),
                None,
                None,
                true,
            ),
            node("hdr-b", "AXGroup", "", Some(0), None, None, false),
            node(
                "btn-proj-b",
                "AXButton",
                "micro-input",
                Some(3),
                None,
                Some(true),
                true,
            ),
            node(
                "new-proj-b",
                "AXLink",
                "New Conversation in Project",
                Some(3),
                Some("https://127.0.0.1:4321/?project=proj-b"),
                None,
                true,
            ),
            node(
                "see-all-b",
                "AXButton",
                "See all (8)",
                Some(0),
                None,
                None,
                true,
            ),
        ],
    };
    let mounted_target = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node("row", "AXGroup", "", Some(0), None, None, false),
            node(
                "link-wanted",
                "AXLink",
                "Target Session",
                Some(1),
                Some("https://127.0.0.1:4321/c/wanted-uuid"),
                None,
                true,
            ),
            node(
                "arch",
                "AXButton",
                "Archive conversation",
                Some(1),
                None,
                None,
                true,
            ),
        ],
    };
    let mut backend = MockSidebarBackend::new(vec![
        collapsed_by_project_id,
        expanded_with_see_all,
        mounted_target,
    ]);
    drive_sidebar_selection(
        &mut backend,
        &other_open,
        crate::session_navigation::AntigravityUiPorts::single(4321),
        "/work/second/micro-input",
        Some("proj-b"),
        "wanted-uuid",
        &mut || Ok(()),
        &|| true,
        |_, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(
        backend.pressed_buttons,
        vec![
            ("btn-proj-b".to_string(), Some(false)),
            ("see-all-b".to_string(), None),
        ]
    );
    assert_eq!(backend.pressed_links, vec!["link-wanted".to_string()]);

    let collapsed_basename_only = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node(
                "toggle-sidebar",
                "AXButton",
                "Toggle sidebar",
                Some(0),
                None,
                Some(false),
                true,
            ),
        ],
    };
    let after_sidebar_open = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node(
                "toggle-sidebar",
                "AXButton",
                "Toggle sidebar",
                Some(0),
                None,
                Some(true),
                true,
            ),
            node(
                "btn-basename",
                "AXButton",
                "solo-repo",
                Some(0),
                None,
                Some(false),
                true,
            ),
        ],
    };
    let after_basename_expand = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node("row-solo", "AXGroup", "", Some(0), None, None, false),
            node(
                "link-solo",
                "AXLink",
                "Solo Chat",
                Some(1),
                Some("https://127.0.0.1:4321/c/solo-uuid"),
                None,
                true,
            ),
            node(
                "arch-solo",
                "AXButton",
                "Archive conversation",
                Some(1),
                None,
                None,
                true,
            ),
        ],
    };
    let mut backend = MockSidebarBackend::new(vec![
        collapsed_basename_only,
        after_sidebar_open,
        after_basename_expand,
    ]);
    drive_sidebar_selection(
        &mut backend,
        &other_open,
        crate::session_navigation::AntigravityUiPorts::single(4321),
        "/work/solo-repo",
        None,
        "solo-uuid",
        &mut || Ok(()),
        &|| true,
        |_, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(
        backend.pressed_buttons,
        vec![
            ("toggle-sidebar".to_string(), Some(false)),
            ("btn-basename".to_string(), Some(false)),
        ]
    );
    assert_eq!(backend.pressed_links, vec!["link-solo".to_string()]);

    let ambiguous_basenames = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node(
                "btn-dup-1",
                "AXButton",
                "micro-input",
                Some(0),
                None,
                Some(false),
                true,
            ),
            node(
                "btn-dup-2",
                "AXButton",
                "micro-input",
                Some(0),
                None,
                Some(false),
                true,
            ),
        ],
    };
    let mut ambiguous_backend = MockSidebarBackend::new(vec![ambiguous_basenames]);
    let err = drive_sidebar_selection(
        &mut ambiguous_backend,
        &other_open,
        crate::session_navigation::AntigravityUiPorts::single(4321),
        "/work/dup/micro-input",
        None,
        "missing-uuid",
        &mut || Ok(()),
        &|| true,
        |_, _| unreachable!(),
    )
    .unwrap_err();
    assert_eq!(err, "unconfirmed:session_sidebar_link_unavailable");
    assert!(ambiguous_backend.pressed_buttons.is_empty());
    assert!(ambiguous_backend.pressed_links.is_empty());
}

#[test]
fn sidebar_selection_ignores_unclassified_chat_body_links_and_honors_project_id_collapsed_filter() {
    let other_open = SessionNavigationWindow {
        pid: 42,
        window: 7,
        selected_urls: vec!["https://127.0.0.1:4321/c/current-uuid".into()],
    };
    let collapsed_with_body_link = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node(
                "toggle-sidebar",
                "AXButton",
                "Toggle sidebar",
                Some(0),
                None,
                Some(false),
                true,
            ),
            node(
                "chat-body-link",
                "AXLink",
                "Reference conversation://target-uuid",
                Some(0),
                Some("https://127.0.0.1:4321/c/target-uuid"),
                None,
                true,
            ),
        ],
    };
    let expanded_sidebar = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node(
                "chat-body-link",
                "AXLink",
                "Reference conversation://target-uuid",
                Some(0),
                Some("https://127.0.0.1:4321/c/target-uuid"),
                None,
                true,
            ),
            node("row-sidebar", "AXGroup", "", Some(0), None, None, false),
            node(
                "sidebar-link",
                "AXLink",
                "Target Chat",
                Some(2),
                Some("https://127.0.0.1:4321/c/target-uuid"),
                None,
                true,
            ),
            node(
                "arch-btn",
                "AXButton",
                "Archive conversation",
                Some(2),
                None,
                None,
                true,
            ),
        ],
    };
    let mut backend = MockSidebarBackend::new(vec![collapsed_with_body_link, expanded_sidebar]);
    drive_sidebar_selection(
        &mut backend,
        &other_open,
        crate::session_navigation::AntigravityUiPorts::single(4321),
        "/work/micro-input",
        Some("proj-1"),
        "target-uuid",
        &mut || Ok(()),
        &|| true,
        |_, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(
        backend.pressed_buttons,
        vec![("toggle-sidebar".to_string(), Some(false))]
    );
    assert_eq!(backend.pressed_links, vec!["sidebar-link".to_string()]);

    let already_expanded_project_obs = WindowObservation {
        nodes: vec![
            node("win", "AXWindow", "", None, None, None, false),
            node("hdr-1", "AXGroup", "", Some(0), None, None, false),
            node(
                "btn-proj-1",
                "AXButton",
                "micro-input",
                Some(1),
                None,
                Some(true),
                true,
            ),
            node(
                "new-conv-1",
                "AXLink",
                "New Conversation",
                Some(1),
                Some("https://127.0.0.1:4321/?project=proj-1"),
                None,
                true,
            ),
            node(
                "btn-other-same-basename",
                "AXButton",
                "micro-input",
                Some(0),
                None,
                Some(false),
                true,
            ),
        ],
    };
    assert_eq!(
        locate_target_project_header(
            &already_expanded_project_obs,
            crate::session_navigation::AntigravityUiPorts::single(4321),
            "/work/micro-input",
            Some("proj-1"),
            true,
        ),
        None
    );
    assert_eq!(
        locate_target_project_header(
            &already_expanded_project_obs,
            crate::session_navigation::AntigravityUiPorts::single(4321),
            "/work/micro-input",
            Some("proj-1"),
            false,
        ),
        Some(2)
    );

    let duplicate_basename_obs = WindowObservation {
        nodes: vec![
            node("root", "AXGroup", "", None, None, None, false),
            node(
                "picker-btn",
                "AXButton",
                "agent-tasks",
                Some(0),
                None,
                Some(false),
                true,
            ),
            node(
                "picker-show-all",
                "AXButton",
                "Show All",
                Some(0),
                None,
                Some(false),
                true,
            ),
            node(
                "sidebar-project",
                "AXButton",
                "agent-tasks",
                Some(0),
                None,
                Some(false),
                true,
            ),
            node(
                "sidebar-new-conv",
                "AXLink",
                "New Conversation in Project",
                Some(0),
                None,
                None,
                true,
            ),
        ],
    };
    assert_eq!(
        locate_target_project_header(
            &duplicate_basename_obs,
            crate::session_navigation::AntigravityUiPorts::single(4321),
            "/work/agent-tasks",
            None,
            true,
        ),
        Some(3)
    );
}

#[test]
fn collapsed_open_sidebar_button_reveals_target_link() {
    let mut backend = MockSidebarBackend::new(vec![
        WindowObservation {
            nodes: vec![
                node("root", "AXGroup", "", None, None, None, false),
                node(
                    "open-sidebar",
                    "AXButton",
                    "Open sidebar",
                    Some(0),
                    None,
                    None,
                    true,
                ),
            ],
        },
        WindowObservation {
            nodes: vec![
                node("root", "AXGroup", "", None, None, None, false),
                node("row", "AXGroup", "", Some(0), None, None, false),
                node(
                    "target-link",
                    "AXLink",
                    "Target",
                    Some(1),
                    Some("https://127.0.0.1:4321/c/target-1"),
                    None,
                    true,
                ),
                node(
                    "archive",
                    "AXButton",
                    "Archive conversation",
                    Some(1),
                    None,
                    Some(false),
                    true,
                ),
            ],
        },
    ]);
    let target = crate::session_navigation::SessionNavigationWindow {
        pid: 1,
        window: 1,
        selected_urls: vec!["https://127.0.0.1:4321/c/current".into()],
    };
    drive_sidebar_selection(
        &mut backend,
        &target,
        crate::session_navigation::AntigravityUiPorts::single(4321),
        "/work/agent-tasks",
        None,
        "target-1",
        &mut || Ok(()),
        &|| true,
        |_, _| Ok(()),
    )
    .unwrap();
    assert_eq!(
        backend.pressed_buttons,
        vec![("open-sidebar".to_string(), None)]
    );
    assert_eq!(backend.pressed_links, vec!["target-link".to_string()]);
}
