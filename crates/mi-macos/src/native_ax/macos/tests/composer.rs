use super::*;
#[test]
fn resolve_focused_input_path_validates_scope_window_and_antigravity_hub_web_area() {
    let deadline = mi_test_support::epoch() + Duration::from_secs(1);
    let same = |a: &&str, b: &&str| a == b;

    // 1. Valid focused AXTextArea inside Antigravity hub AXWebArea and narrowed scope.
    let mut visited = 0usize;
    let path = resolve_focused_input_path(
        "textarea",
        &FocusedInputScope {
            scope: &"pane",
            window: &"window",
            pid: 42,
            require_antigravity_hub_web_area: true,
            deadline,
        },
        same,
        |node| {
            visited += 1;
            Ok(match *node {
                "textarea" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXTextArea".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("pane"),
                    web_area_url: None,
                    web_area_title: None,
                },
                "pane" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXGroup".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("hub-web"),
                    web_area_url: None,
                    web_area_title: None,
                },
                "hub-web" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXWebArea".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("window"),
                    web_area_url: Some("https://127.0.0.1:61037/c/conv-1".into()),
                    web_area_title: Some("My Chat - Antigravity".into()),
                },
                "window" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXWindow".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: None,
                    web_area_url: None,
                    web_area_title: None,
                },
                other => panic!("unexpected node {other}"),
            })
        },
    )
    .unwrap();
    assert_eq!(path, Some(vec!["pane", "textarea"]));
    assert_eq!(visited, 4);

    // 2. Guest/iframe AXWebArea in Antigravity is rejected by shallow fast-path.
    let guest_rejected = resolve_focused_input_path(
        "guest-textarea",
        &FocusedInputScope {
            scope: &"window",
            window: &"window",
            pid: 42,
            require_antigravity_hub_web_area: true,
            deadline,
        },
        same,
        |node| {
            Ok(match *node {
                "guest-textarea" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXTextArea".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("guest-web"),
                    web_area_url: None,
                    web_area_title: None,
                },
                "guest-web" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXWebArea".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("window"),
                    web_area_url: Some("https://example.com/form".into()),
                    web_area_title: Some("Example".into()),
                },
                other => panic!("must stop on guest web area before {other}"),
            })
        },
    )
    .unwrap();
    assert_eq!(guest_rejected, None);

    // 3. Hidden ancestor, wrong PID, wrong owner window, or missing scope all reject.
    let hidden_rejected = resolve_focused_input_path(
        "textarea",
        &FocusedInputScope {
            scope: &"window",
            window: &"window",
            pid: 42,
            require_antigravity_hub_web_area: false,
            deadline,
        },
        same,
        |node| {
            Ok(FocusedAncestorNode {
                pid: Some(42),
                role: Some("AXGroup".into()),
                hidden: *node == "hidden-parent",
                window: Some("window"),
                parent: (*node == "textarea").then_some("hidden-parent"),
                web_area_url: None,
                web_area_title: None,
            })
        },
    )
    .unwrap();
    assert_eq!(hidden_rejected, None);

    let out_of_scope = resolve_focused_input_path(
        "textarea",
        &FocusedInputScope {
            scope: &"other-pane",
            window: &"window",
            pid: 42,
            require_antigravity_hub_web_area: false,
            deadline,
        },
        same,
        |node| {
            Ok(FocusedAncestorNode {
                pid: Some(42),
                role: Some("AXGroup".into()),
                hidden: false,
                window: Some("window"),
                parent: (*node == "textarea").then_some("window"),
                web_area_url: None,
                web_area_title: None,
            })
        },
    )
    .unwrap();
    assert_eq!(out_of_scope, None);
}

#[test]
fn chromium_parent_only_scroll_area_bridge_collapses_and_passes_membership_validation() {
    let deadline = mi_test_support::epoch() + Duration::from_secs(1);
    let same = |a: &&str, b: &&str| a == b;

    // Live Chromium/Electron structure:
    //   AXParent walk up:   textarea -> composer -> hub-web -> scroll-bridge -> host-group -> window
    //   AXChildren walk down: window -> host-group -> hub-web -> composer -> textarea
    //   (host-group.AXChildren skips scroll-bridge and points straight to hub-web)
    let (raw_path, raw_roles) = resolve_focused_input_path_with_roles(
        "textarea",
        &FocusedInputScope {
            scope: &"window",
            window: &"window",
            pid: 42,
            require_antigravity_hub_web_area: true,
            deadline,
        },
        same,
        |node| {
            Ok(match *node {
                "textarea" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXTextArea".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("composer"),
                    web_area_url: None,
                    web_area_title: None,
                },
                "composer" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXGroup".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("hub-web"),
                    web_area_url: None,
                    web_area_title: None,
                },
                "hub-web" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXWebArea".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("scroll-bridge"),
                    web_area_url: Some("http://127.0.0.1:54294/c/conv-1".into()),
                    web_area_title: Some("Chat - Antigravity".into()),
                },
                "scroll-bridge" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXScrollArea".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("host-group"),
                    web_area_url: None,
                    web_area_title: None,
                },
                "host-group" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXGroup".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: Some("window"),
                    web_area_url: None,
                    web_area_title: None,
                },
                "window" => FocusedAncestorNode {
                    pid: Some(42),
                    role: Some("AXWindow".into()),
                    hidden: false,
                    window: Some("window"),
                    parent: None,
                    web_area_url: None,
                    web_area_title: None,
                },
                other => panic!("unexpected node {other}"),
            })
        },
    )
    .unwrap()
    .expect("focused input path must resolve");

    assert_eq!(
        raw_path,
        vec![
            "window",
            "host-group",
            "scroll-bridge",
            "hub-web",
            "composer",
            "textarea"
        ]
    );

    // Before bridge collapse, validate_control_membership fails with ax_control_removed.
    let children_of = |node: &&str| -> Result<Vec<&str>, String> {
        Ok(match *node {
            "window" => vec!["host-group"],
            "host-group" => vec!["hub-web"], // skips scroll-bridge!
            "hub-web" => vec!["composer"],
            "composer" => vec!["textarea"],
            "textarea" => vec![],
            _ => vec![],
        })
    };
    let raw_err = validate_control_membership(
        &raw_path,
        &"window",
        &"window",
        42,
        deadline,
        same,
        |node| {
            Ok(ControlNode {
                pid: Some(42),
                role: Some("AXGroup".into()),
                hidden: false,
                window: Some("window"),
                children: children_of(node)?,
            })
        },
    )
    .unwrap_err();
    assert_eq!(raw_err, "blocked:ax_control_removed");

    // After bridge collapse, scroll-bridge is removed and downward validation succeeds.
    let (normalized, norm_roles) =
        collapse_parent_only_ax_bridges(raw_path, raw_roles, same, children_of)
            .unwrap()
            .expect("bridge collapse must succeed");
    assert_eq!(
        normalized,
        vec!["window", "host-group", "hub-web", "composer", "textarea"]
    );
    assert_eq!(
        norm_roles.iter().map(|r| r.as_deref()).collect::<Vec<_>>(),
        vec![
            Some("AXWindow"),
            Some("AXGroup"),
            Some("AXWebArea"),
            Some("AXGroup"),
            Some("AXTextArea"),
        ]
    );
    validate_control_membership(
        &normalized,
        &"window",
        &"window",
        42,
        deadline,
        same,
        |node| {
            Ok(ControlNode {
                pid: Some(42),
                role: Some("AXGroup".into()),
                hidden: false,
                window: Some("window"),
                children: children_of(node)?,
            })
        },
    )
    .expect("collapsed path must pass downward validate_control_membership");

    // When AXScrollArea IS genuinely in parent.AXChildren, keep it intact.
    let kept = collapse_parent_only_ax_bridges(
        vec!["host-group", "real-scroll", "hub-web"],
        vec![
            Some("AXGroup".into()),
            Some("AXScrollArea".into()),
            Some("AXWebArea".into()),
        ],
        same,
        |node| {
            Ok(if *node == "host-group" {
                vec!["real-scroll"]
            } else {
                vec![]
            })
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(kept.0, vec!["host-group", "real-scroll", "hub-web"]);

    // When host-group contains neither AXScrollArea nor AXWebArea, reject fail-closed.
    let rejected = collapse_parent_only_ax_bridges(
        vec!["host-group", "scroll-bridge", "hub-web"],
        vec![
            Some("AXGroup".into()),
            Some("AXScrollArea".into()),
            Some("AXWebArea".into()),
        ],
        same,
        |_| Ok(vec!["unrelated"]),
    )
    .unwrap();
    assert_eq!(rejected, None);
}

#[test]
fn composer_ancestor_candidates_stay_strictly_below_web_area_and_scope() {
    // Antigravity-shaped path: AXWindow (0) .. AXWebArea (8) .. AXTextArea (36)
    let mut roles: Vec<Option<String>> = vec![Some("AXGroup".into()); 37];
    roles[0] = Some("AXWindow".into());
    roles[8] = Some("AXWebArea".into());
    roles[36] = Some("AXTextArea".into());
    assert_eq!(composer_ancestor_candidates(&roles), vec![31, 30, 32]);

    // Shallow web app where AXTextArea is only 3 steps below AXWebArea:
    // must never climb to or above AXWebArea (index 2).
    let shallow = vec![
        Some("AXWindow".into()),
        Some("AXGroup".into()),
        Some("AXWebArea".into()),
        Some("AXGroup".into()),
        Some("AXGroup".into()),
        Some("AXGroup".into()),
        Some("AXTextArea".into()),
    ];
    assert!(composer_ancestor_candidates(&shallow)
        .into_iter()
        .all(|idx| idx > 2 && idx < 6));

    // Codex/DSH shallow composer (AXTextArea 1-2 steps below composer container)
    // must be discovered by bundle-aware candidates while staying below AXWebArea.
    let codex_candidates = composer_ancestor_candidates_for_bundle("com.openai.codex", &shallow);
    assert_eq!(codex_candidates, vec![4, 3, 5]);
}

#[test]
fn antigravity_disabled_dictation_controls_remain_observed_as_passive() {
    let provider = NativeAxProvider::default();
    for label in [
        "Record voice memo",
        "Stop recording",
        "Stop recording voice memo",
        "Finalizing...",
        "Transcribing...",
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
            .unwrap_or_else(|| panic!("expected passive observation for {label}"));
        assert_eq!(control.label, label);
        assert!(!control.enabled);
        assert!(!control.pressable);
    }
}

#[test]
fn read_observed_composer_node_batches_single_attribute_call_for_buttons_and_inputs() {
    let mut attr_calls = 0usize;
    let button = read_observed_composer_node(
        ObservationPurpose::AntigravityControls,
        |names| {
            attr_calls += 1;
            assert_eq!(
                names,
                &[
                    "AXRole",
                    "AXSubrole",
                    "AXHidden",
                    "AXChildren",
                    "AXDescription",
                    "AXTitle",
                    "AXHelp",
                    "AXEnabled",
                    "AXFocused",
                    "AXExpanded",
                ]
            );
            Ok(vec![
                Owned::text("AXButton"),
                None,
                unsafe { Owned::from_create(CFRetain(kCFBooleanFalse)) },
                None,
                Owned::text("Send"),
                None,
                None,
                unsafe { Owned::from_create(CFRetain(kCFBooleanTrue)) },
                None,
                None,
            ])
        },
        |_| Ok(false),
        || Ok(vec!["AXPress".into()]),
    )
    .unwrap()
    .expect("button must be observed");
    assert_eq!(attr_calls, 1);
    assert_eq!(button.role, "AXButton");
    assert_eq!(button.label, "Send");
    assert!(button.enabled);
    assert!(button.pressable);

    // Icon-only button with empty AXDescription and empty AXTitle falls back to AXHelp.
    let mut help_attr_calls = 0usize;
    let icon_only = read_observed_composer_node(
        ObservationPurpose::AntigravityControls,
        |_| {
            help_attr_calls += 1;
            Ok(vec![
                Owned::text("AXButton"),
                None,
                unsafe { Owned::from_create(CFRetain(kCFBooleanFalse)) },
                None,
                Owned::text("   "),
                Owned::text(""),
                Owned::text("Send (⌘↩)"),
                unsafe { Owned::from_create(CFRetain(kCFBooleanTrue)) },
                None,
                None,
            ])
        },
        |_| Ok(false),
        || Ok(vec!["AXPress".into()]),
    )
    .unwrap()
    .expect("icon-only button with AXHelp must be observed");
    assert_eq!(help_attr_calls, 1);
    assert_eq!(icon_only.label, "Send (⌘↩)");
    assert!(icon_only.pressable);

    // Non-empty AXTitle takes precedence over AXHelp.
    let titled = read_observed_composer_node(
        ObservationPurpose::AntigravityControls,
        |_| {
            Ok(vec![
                Owned::text("AXButton"),
                None,
                unsafe { Owned::from_create(CFRetain(kCFBooleanFalse)) },
                None,
                None,
                Owned::text("Send"),
                Owned::text("Wrong tooltip"),
                unsafe { Owned::from_create(CFRetain(kCFBooleanTrue)) },
                None,
                None,
            ])
        },
        |_| Ok(false),
        || Ok(vec!["AXPress".into()]),
    )
    .unwrap()
    .expect("titled button must be observed");
    assert_eq!(titled.label, "Send");

    let mut input_attr_calls = 0usize;
    let input = read_observed_composer_node(
        ObservationPurpose::AntigravityControls,
        |_| {
            input_attr_calls += 1;
            Ok(vec![
                Owned::text("AXTextArea"),
                None,
                unsafe { Owned::from_create(CFRetain(kCFBooleanFalse)) },
                None,
                Owned::text("Message input"),
                None,
                None,
                unsafe { Owned::from_create(CFRetain(kCFBooleanTrue)) },
                unsafe { Owned::from_create(CFRetain(kCFBooleanTrue)) },
                None,
            ])
        },
        |name| Ok(name == "AXValue"),
        || Ok(vec![]),
    )
    .unwrap()
    .expect("textarea must be observed");
    assert_eq!(input_attr_calls, 1);
    assert_eq!(input.role, "AXTextArea");
    assert!(input.enabled);
    assert!(input.editable);
    assert!(input.focused);

    let skipped = read_observed_composer_node(
        ObservationPurpose::AntigravityControls,
        |_| {
            Ok(vec![
                Owned::text("AXStaticText"),
                None,
                unsafe { Owned::from_create(CFRetain(kCFBooleanFalse)) },
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ])
        },
        |_| Ok(false),
        || Ok(vec![]),
    )
    .unwrap();
    assert!(skipped.is_none());
}

#[test]
fn read_observed_node_falls_back_to_ax_help_only_for_unlabeled_buttons() {
    let mut passes = Vec::new();
    let icon_button = read_observed_node(
        ObservationPurpose::AntigravityControls,
        |names| {
            passes.push(names.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
            match names {
                ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => {
                    Ok(vec![Owned::text("AXButton"), None, None, None])
                }
                ["AXDescription", "AXTitle", "AXEnabled"] => {
                    Ok(vec![Owned::text(""), Owned::text("  "), unsafe {
                        Owned::from_create(CFRetain(kCFBooleanTrue))
                    }])
                }
                ["AXHelp"] => Ok(vec![Owned::text("Send message")]),
                other => panic!("unexpected batch: {other:?}"),
            }
        },
        |_| Ok(false),
        || Ok(vec!["AXPress".into()]),
    )
    .unwrap()
    .expect("icon-only button must be observed");
    assert_eq!(passes.len(), 3);
    assert_eq!(icon_button.label, "Send message");
    assert!(icon_button.pressable);

    // Non-button heading with empty description/title must NOT query AXHelp.
    let mut heading_passes = 0usize;
    let heading = read_observed_node(
        ObservationPurpose::AntigravityControls,
        |names| {
            heading_passes += 1;
            match names {
                ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => {
                    Ok(vec![Owned::text("AXHeading"), None, None, None])
                }
                ["AXDescription", "AXTitle", "AXEnabled"] => Ok(vec![None, None, None]),
                other => panic!("heading must not query AXHelp: {other:?}"),
            }
        },
        |_| Ok(false),
        || Ok(vec![]),
    )
    .unwrap()
    .expect("heading observed");
    assert_eq!(heading_passes, 2);
    assert_eq!(heading.label, "");

    // Transient AX error on lazy AXHelp query must propagate so tree rebuild retry runs.
    let err = read_observed_node(
        ObservationPurpose::AntigravityControls,
        |names| match names {
            ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => {
                Ok(vec![Owned::text("AXButton"), None, None, None])
            }
            ["AXDescription", "AXTitle", "AXEnabled"] => Ok(vec![None, None, None]),
            ["AXHelp"] => Err(blocked("ax_batch_-25202")),
            other => panic!("unexpected batch: {other:?}"),
        },
        |_| Ok(false),
        || Ok(vec!["AXPress".into()]),
    )
    .err()
    .expect("transient AX error on AXHelp must propagate");
    assert_eq!(err, "blocked:ax_batch_-25202");
}

#[test]
fn model_picker_menu_purpose_retains_model_items_and_prunes_chat_transcript() {
    let menu_item = read_observed_node(
        ObservationPurpose::ModelPickerMenu { antigravity: true },
        |names| match names {
            ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => {
                Ok(vec![Owned::text("AXMenuItem"), None, None, None])
            }
            ["AXDescription", "AXTitle", "AXEnabled"] => {
                Ok(vec![Owned::text("Gemini 2.5 Pro"), None, unsafe {
                    Owned::from_create(CFRetain(kCFBooleanTrue))
                }])
            }
            other => panic!("unexpected batch: {other:?}"),
        },
        |_| Ok(false),
        || Ok(vec!["AXPress".into()]),
    )
    .unwrap()
    .expect("model AXMenuItem must be observed");
    assert_eq!(menu_item.role, "AXMenuItem");
    assert_eq!(menu_item.label, "Gemini 2.5 Pro");
    assert!(menu_item.enabled);
    assert!(menu_item.pressable);
    assert!(
        NativeAxProvider::managed_control_from_node(
            Some(ManagedAdapter::Antigravity),
            77,
            &menu_item,
        )
        .is_none(),
        "standard catalog intentionally omits arbitrary model menu items"
    );
    let picker_ctrl = NativeAxProvider::picker_menu_control_from_node(77, &menu_item)
        .expect("picker_menu_control_from_node must retain model menu items");
    assert_eq!(picker_ctrl.id, 77);
    assert_eq!(picker_ctrl.label, "Gemini 2.5 Pro");
    assert!(picker_ctrl.pressable);

    // Empty-label menu items must be dropped by picker_menu_control_from_node
    // and must not trigger redundant AXActions IPC in read_observed_node.
    let blank_observed = read_observed_node(
        ObservationPurpose::ModelPickerMenu { antigravity: false },
        |names| match names {
            ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => {
                Ok(vec![Owned::text("AXButton"), None, None, None])
            }
            ["AXDescription", "AXTitle", "AXEnabled"] => Ok(vec![None, None, None]),
            ["AXHelp"] => Ok(vec![None]),
            other => panic!("unexpected batch: {other:?}"),
        },
        |_| Ok(false),
        || panic!("blank-label ModelPickerMenu control must skip AXActions IPC"),
    )
    .unwrap()
    .expect("blank button observed");
    assert!(!blank_observed.pressable);
    assert!(NativeAxProvider::picker_menu_control_from_node(78, &blank_observed).is_none());

    // AXRow picker items (e.g. Cursor/Electron listboxes) must be observed and retained.
    let row_item = read_observed_node(
        ObservationPurpose::ModelPickerMenu { antigravity: false },
        |names| match names {
            ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => {
                Ok(vec![Owned::text("AXRow"), None, None, None])
            }
            ["AXDescription", "AXTitle", "AXEnabled"] => {
                Ok(vec![None, Owned::text("GPT-5.4"), unsafe {
                    Owned::from_create(CFRetain(kCFBooleanTrue))
                }])
            }
            other => panic!("unexpected batch: {other:?}"),
        },
        |_| Ok(false),
        || Ok(vec!["AXPress".into()]),
    )
    .unwrap()
    .expect("model AXRow must be observed");
    let row_ctrl = NativeAxProvider::picker_menu_control_from_node(79, &row_item)
        .expect("picker_menu_control_from_node must retain AXRow items");
    assert_eq!(row_ctrl.role, "AXRow");
    assert_eq!(row_ctrl.label, "GPT-5.4");
    assert!(row_ctrl.pressable);

    // Chat transcript region must be pruned in ModelPickerMenu to avoid crawling messages.
    let child = Owned::text("child-sentinel").unwrap();
    let children_array = unsafe {
        let ptrs = [child.0];
        Owned::from_create(CFArrayCreate(
            std::ptr::null(),
            ptrs.as_ptr(),
            1,
            (&raw const kCFTypeArrayCallBacks).cast(),
        ))
    };
    let transcript = read_observed_node(
        ObservationPurpose::ModelPickerMenu { antigravity: true },
        |names| match names {
            ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => Ok(vec![
                Owned::text("AXScrollArea"),
                None,
                None,
                children_array.clone(),
            ]),
            ["AXDescription", "AXTitle"] => Ok(vec![Owned::text("Conversation turns"), None]),
            other => panic!("unexpected batch: {other:?}"),
        },
        |_| Ok(false),
        || Ok(vec![]),
    )
    .unwrap()
    .expect("transcript container observed");
    assert!(
        transcript.children.is_empty(),
        "ModelPickerMenu must prune chat_transcript_region children"
    );

    // Non-hub AXWebArea must be pruned when antigravity: true.
    let external_web = read_observed_node(
        ObservationPurpose::ModelPickerMenu { antigravity: true },
        |names| match names {
            ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => Ok(vec![
                Owned::text("AXWebArea"),
                None,
                None,
                children_array.clone(),
            ]),
            ["AXURL", "AXTitle"] => Ok(vec![
                Owned::text("https://example.com"),
                Owned::text("Docs"),
            ]),
            other => panic!("unexpected batch: {other:?}"),
        },
        |_| Ok(false),
        || Ok(vec![]),
    )
    .unwrap()
    .expect("web area observed");
    assert!(
        external_web.children.is_empty(),
        "Antigravity ModelPickerMenu must prune non-hub AXWebArea children"
    );

    // Non-Antigravity ModelPickerMenu must NOT prune AXWebArea children.
    let codex_web = read_observed_node(
        ObservationPurpose::ModelPickerMenu { antigravity: false },
        |names| match names {
            ["AXRole", "AXSubrole", "AXHidden", "AXChildren"] => Ok(vec![
                Owned::text("AXWebArea"),
                None,
                None,
                children_array.clone(),
            ]),
            other => panic!("unexpected batch: {other:?}"),
        },
        |_| Ok(false),
        || Ok(vec![]),
    )
    .unwrap()
    .expect("non-Antigravity web area observed");
    assert_eq!(codex_web.children.len(), 1);
}

#[test]
fn composer_has_recognized_action_accepts_model_picker_triggers() {
    let ag_model = ManagedControl {
        id: 1,
        role: "AXPopUpButton".into(),
        label: "Select model: Gemini 2.5 Pro".into(),
        enabled: true,
        pressable: true,
        editable: false,
        focused: false,
        expanded: Some(false),
    };
    assert!(NativeAxProvider::composer_has_recognized_action(
        ManagedAdapter::Antigravity.bundle_id(),
        std::slice::from_ref(&ag_model),
    ));
    let dsh_model = ManagedControl {
        id: 2,
        role: "AXPopUpButton".into(),
        label: "Model".into(),
        enabled: true,
        pressable: true,
        editable: false,
        focused: false,
        expanded: Some(false),
    };
    assert!(NativeAxProvider::composer_has_recognized_action(
        ManagedAdapter::Dsh.bundle_id(),
        std::slice::from_ref(&dsh_model),
    ));
}
