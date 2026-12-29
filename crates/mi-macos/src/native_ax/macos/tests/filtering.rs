use super::*;
#[test]
fn antigravity_controls_from_observation_identifies_side_question_input() {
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
                element: Owned::text("toggle-btn").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Toggle Side Panel".into(),
                    enabled: true,
                    pressable: true,
                    expanded: Some(true),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-panel-group").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: "Side Question".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-question-textarea").unwrap(),
                parent: Some(2),
                data: NodeData {
                    role: "AXTextArea".into(),
                    label: String::new(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
        ],
    };

    let controls = provider.controls_from_observation(observation).unwrap();
    let sq_input = controls
        .iter()
        .find(|c| c.role == "AXTextArea")
        .expect("Side Question textarea must be observed");
    assert_eq!(sq_input.label, "Side Question Input");
}

#[test]
fn read_observed_node_extracts_textfield_and_combobox_labels_for_antigravity_browser() {
    for (role, label, expected_editable, expect_children_kept) in [
        ("AXComboBox", "Address bar", false, true),
        ("AXTextField", "Search for content to open", true, false),
    ] {
        let mut pass = 0usize;
        let observed = read_observed_node(
            ObservationPurpose::Controls,
            |names| {
                pass += 1;
                if pass == 1 {
                    assert_eq!(names, &["AXRole", "AXSubrole", "AXHidden", "AXChildren"]);
                    Ok(vec![Owned::text(role), None, None, ax_array(&["child"])])
                } else {
                    assert_eq!(
                        names,
                        &["AXDescription", "AXTitle", "AXEnabled", "AXFocused"]
                    );
                    Ok(vec![Owned::text(label), None, None, None])
                }
            },
            |attr| {
                assert_eq!(attr, "AXValue");
                Ok(expected_editable)
            },
            || panic!("labeled inputs should not query AXActions"),
        )
        .unwrap()
        .expect("labeled input/combobox must be observed");
        assert_eq!(observed.role, role);
        assert_eq!(observed.label, label);
        assert_eq!(observed.editable, expected_editable);
        assert_eq!(!observed.children.is_empty(), expect_children_kept);
    }

    let make_provider = |bundle_id: &str| NativeAxProvider {
        target: Some(Target {
            identity: ManagedWindowIdentity {
                bundle_id: bundle_id.into(),
                pid: 42,
                window_id: 1,
                scope_id: 0,
                title: "App".into(),
            },
            window: CapturedWindow {
                bundle_id: bundle_id.into(),
                pid: 42,
                application: Owned::text("app").unwrap(),
                element: Owned::text("win").unwrap(),
                title: "App".into(),
            },
            scope: Owned::text("win").unwrap(),
        }),
        ..Default::default()
    };

    let ag = make_provider("com.google.antigravity");
    let address_bar = ag
        .control_from_node_data(
            1,
            NodeData {
                role: "AXComboBox".into(),
                label: "Address bar".into(),
                enabled: true,
                editable: false,
                ..Default::default()
            },
        )
        .expect("Antigravity Address bar combobox must be retained even if editable=false");
    assert_eq!(address_bar.label, "Address bar");

    let codex = make_provider("com.openai.codex");
    assert!(
        codex
            .control_from_node_data(
                2,
                NodeData {
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            )
            .is_none(),
        "non-Antigravity AXComboBox must not leak into Codex controls"
    );
}

#[test]
fn antigravity_controls_from_observation_filters_settings_code_preview_and_unrelated_clear_search()
{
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
                element: Owned::text("sidebar-clear").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Clear search".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("code-preview").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Preview".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("chat-open-external").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open in External Browser".into(),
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
                element: Owned::text("new-tab-search-group").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("new-tab-search").unwrap(),
                parent: Some(6),
                data: NodeData {
                    role: "AXTextField".into(),
                    label: "Search for content to open".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("new-tab-clear").unwrap(),
                parent: Some(6),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Clear search".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("new-tab-browser").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("new-tab-preview").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Preview".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("browser-open-external").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("browser-address-bar").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("composer-browser-menuitem").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXMenuItem".into(),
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
            ("AXButton", "Clear search"),
            ("AXButton", "Browser"),
            ("AXButton", "Preview"),
            ("AXButton", "Open in external browser"),
            ("AXComboBox", "Address bar"),
        ]
    );
    assert_eq!(
        provider.control_paths.len(),
        controls.len(),
        "control_paths must stay synchronized with filtered controls"
    );
}

#[test]
fn antigravity_controls_observation_prunes_guest_browser_and_catcher_web_areas() {
    let mut visited_forbidden = Vec::new();
    let observation = observe_tree_once(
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
                            "google-wcv",
                            "catcher-wcv",
                            "local-http-wcv",
                            "local-https-foreign-wcv",
                            "plugin-wcv",
                            "hub-wcv",
                            "jetski-bootstrap-wcv",
                        ]),
                    ]),
                    (
                        "google-wcv"
                        | "catcher-wcv"
                        | "local-http-wcv"
                        | "local-https-foreign-wcv"
                        | "plugin-wcv"
                        | "nested-iframe-wcv",
                        ["AXRole", "AXSubrole", "AXHidden", "AXChildren"],
                    ) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&[&format!("{id}-child")]),
                    ]),
                    ("google-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("https://www.google.com/?zx=1"),
                        Owned::text("Google"),
                    ]),
                    ("catcher-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("data:text/html,<!doctype html>"),
                        Owned::text(""),
                    ]),
                    ("local-http-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("http://localhost:3000/"),
                        Owned::text("Local Dev"),
                    ]),
                    ("local-https-foreign-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("https://127.0.0.1:8443/"),
                        Owned::text("User Local HTTPS App"),
                    ]),
                    ("plugin-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("plugin://ext-authority/index.html"),
                        Owned::text("Extension"),
                    ]),
                    ("nested-iframe-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("https://example.com/preview"),
                        Owned::text("Example"),
                    ]),
                    ("hub-wcv", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&["hub-address-bar", "nested-iframe-wcv"]),
                    ]),
                    ("hub-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("https://127.0.0.1:61037/c/conv-1"),
                        Owned::text("My Chat - Antigravity"),
                    ]),
                    ("jetski-bootstrap-wcv", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["bootstrap-toggle"]),
                        ])
                    }
                    ("jetski-bootstrap-wcv", ["AXURL", "AXTitle"]) => Ok(vec![
                        Owned::text("https://127.0.0.1:61037/"),
                        Owned::text("Jetski Web"),
                    ]),
                    ("hub-address-bar", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![Owned::text("AXComboBox"), None, None, ax_array(&[])])
                    }
                    ("hub-address-bar", ["AXDescription", "AXTitle", "AXEnabled", "AXFocused"]) => {
                        Ok(vec![
                            Owned::text("Address bar"),
                            None,
                            unsafe { Some(Owned(CFRetain(kCFBooleanTrue))) },
                            unsafe { Some(Owned(CFRetain(kCFBooleanFalse))) },
                        ])
                    }
                    ("bootstrap-toggle", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![Owned::text("AXButton"), None, None, ax_array(&[])])
                    }
                    ("bootstrap-toggle", ["AXDescription", "AXTitle", "AXEnabled"]) => {
                        Ok(vec![Owned::text("Toggle Side Panel"), None, unsafe {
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
        "guest/catcher/plugin/iframe AXWebArea children must never be traversed, saw: {visited_forbidden:?}"
    );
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
                element: Owned::text("window").unwrap(),
                title: "Antigravity".into(),
            },
            scope: Owned::text("window").unwrap(),
        }),
        ..Default::default()
    };
    let controls = provider.controls_from_observation(observation).unwrap();
    let summary: Vec<(&str, &str)> = controls
        .iter()
        .map(|c| (c.role.as_str(), c.label.as_str()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("AXComboBox", "Address bar"),
            ("AXButton", "Toggle Side Panel"),
        ]
    );
}

#[test]
fn antigravity_controls_filter_blocks_settings_browser_button_beyond_depth_16() {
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

    let mut nodes = vec![
        ObservedNode {
            element: Owned::text("win").unwrap(),
            parent: None,
            data: NodeData {
                role: "AXWindow".into(),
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
    ];
    for depth in 0..20 {
        let parent = nodes.len() - 1;
        nodes.push(ObservedNode {
            element: Owned::text(&format!("nest-{depth}")).unwrap(),
            parent: Some(parent),
            data: NodeData {
                role: "AXGroup".into(),
                ..Default::default()
            },
        });
    }
    let deep_parent = nodes.len() - 1;
    nodes.push(ObservedNode {
        element: Owned::text("deep-settings-browser").unwrap(),
        parent: Some(deep_parent),
        data: NodeData {
            role: "AXButton".into(),
            label: "Browser".into(),
            enabled: true,
            pressable: true,
            ..Default::default()
        },
    });

    let controls = provider
        .controls_from_observation(WindowObservation { nodes })
        .unwrap();
    assert!(
        controls.is_empty(),
        "Settings Browser button nested >16 levels deep must still be filtered out, got: {controls:?}"
    );
}

#[test]
fn antigravity_controls_filter_blocks_chat_transcript_and_settings_browser_false_positives() {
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
                element: Owned::text("new-tab-search").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXTextField".into(),
                    label: "Search for content to open".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("user-msg").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXList".into(),
                    label: "User message".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("user-clear-search").unwrap(),
                parent: Some(2),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Clear search".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("user-browser").unwrap(),
                parent: Some(2),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("conv-turns").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXGroup".into(),
                    label: "Conversation turns".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("turns-browser").unwrap(),
                parent: Some(5),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("turns-address-bar").unwrap(),
                parent: Some(5),
                data: NodeData {
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("turns-subagent").unwrap(),
                parent: Some(5),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open subagent: worker-1".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("agent-resp").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXScrollArea".into(),
                    label: "Agent response".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("agent-preview").unwrap(),
                parent: Some(9),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Preview".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("agent-open-external").unwrap(),
                parent: Some(9),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("agent-address-bar").unwrap(),
                parent: Some(9),
                data: NodeData {
                    role: "AXTextField".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    editable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("settings-modal").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXDialog".into(),
                    label: "Settings".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("settings-open-external").unwrap(),
                parent: Some(13),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("settings-address-bar").unwrap(),
                parent: Some(13),
                data: NodeData {
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    editable: false,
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
            ObservedNode {
                element: Owned::text("side-panel-open-external").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("side-panel-address-bar").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    editable: true,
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
            ("AXButton", "Open subagent: worker-1"),
            ("AXScrollArea", "Agent response"),
            ("AXButton", "Browser"),
            ("AXButton", "Open in external browser"),
            ("AXComboBox", "Address bar"),
        ]
    );
    assert_eq!(
        provider.control_paths.len(),
        controls.len(),
        "control_paths must remain synchronized after chat/settings filtering"
    );
}
