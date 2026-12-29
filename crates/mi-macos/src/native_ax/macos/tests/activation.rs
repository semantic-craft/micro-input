use super::*;
#[test]
fn select_target_window_index_resolves_priority_and_strict_mode() {
    assert_eq!(select_target_window_index(0, None, None, true), None);
    assert_eq!(select_target_window_index(0, Some(0), Some(0), true), None);
    assert_eq!(select_target_window_index(0, None, None, false), None);

    assert_eq!(select_target_window_index(1, None, None, true), Some(0));
    assert_eq!(select_target_window_index(1, None, None, false), Some(0));
    assert_eq!(select_target_window_index(1, Some(0), None, true), Some(0));
    assert_eq!(select_target_window_index(1, None, Some(0), true), Some(0));

    assert_eq!(
        select_target_window_index(3, Some(2), Some(1), true),
        Some(2)
    );
    assert_eq!(select_target_window_index(3, None, Some(1), true), Some(1));
    assert_eq!(select_target_window_index(3, None, None, true), None);
    assert_eq!(
        select_target_window_index(3, Some(3), Some(1), true),
        Some(1)
    );
    assert_eq!(select_target_window_index(3, Some(3), Some(4), true), None);

    assert_eq!(select_target_window_index(3, Some(0), Some(0), false), None);
    assert_eq!(select_target_window_index(3, None, Some(1), false), None);
    assert_eq!(select_target_window_index(3, None, None, false), None);
}

fn activate_fixture<T>(
    validate_container: impl FnMut() -> Result<T, String>,
    is_focused: impl FnMut(&T) -> Result<bool, String>,
    request_activation: impl FnOnce(&T) -> Result<(), String>,
    timeout: Duration,
    poll_interval: Duration,
) -> Result<T, String> {
    let clock = std::cell::Cell::new(mi_test_support::epoch());
    activate_window_on_clock(
        validate_container,
        is_focused,
        request_activation,
        timeout,
        poll_interval,
        || clock.get(),
        |step| clock.set(clock.get() + step),
    )
}

#[test]
fn activate_window_with_covers_fast_path_convergence_timeout_and_invalidation() {
    let mut validations = 0usize;
    let mut activation_calls = 0usize;
    let fast = activate_fixture(
        || {
            validations += 1;
            Ok("Already Frontmost".to_string())
        },
        |_| Ok(true),
        |_| {
            activation_calls += 1;
            Ok(())
        },
        Duration::from_millis(50),
        Duration::from_millis(5),
    );
    assert_eq!(fast, Ok("Already Frontmost".to_string()));
    assert_eq!(validations, 1);
    assert_eq!(activation_calls, 0);

    let mut poll_count = 0usize;
    let mut bg_activations = 0usize;
    let converged = activate_fixture(
        || {
            poll_count += 1;
            Ok((poll_count, format!("Title #{poll_count}")))
        },
        |(count, _)| Ok(*count >= 3),
        |_| {
            bg_activations += 1;
            Ok(())
        },
        Duration::from_secs(2),
        Duration::from_millis(2),
    );
    assert_eq!(converged, Ok((3, "Title #3".to_string())));
    assert_eq!(bg_activations, 1);
    assert_eq!(poll_count, 3);

    let mut timeout_validations = 0usize;
    let mut timeout_activations = 0usize;
    let timed_out = activate_fixture(
        || {
            timeout_validations += 1;
            Ok(())
        },
        |_| Ok(false),
        |_| {
            timeout_activations += 1;
            Ok(())
        },
        Duration::from_millis(20),
        Duration::from_millis(2),
    );
    assert_eq!(timed_out, Err(blocked("target_window_not_focused")));
    assert_eq!(timeout_activations, 1);
    assert_eq!(timeout_validations, 12);

    let mut invalid_polls = 0usize;
    let invalidated = activate_fixture(
        || {
            invalid_polls += 1;
            if invalid_polls == 1 {
                Ok(())
            } else {
                Err(blocked("target_window_changed"))
            }
        },
        |_| Ok(false),
        |_| Ok(()),
        Duration::from_secs(2),
        Duration::from_millis(5),
    );
    assert_eq!(invalidated, Err(blocked("target_window_changed")));
    assert_eq!(invalid_polls, 2);
}

#[test]
fn antigravity_filter_scopes_sidebar_grouping_menu_items_and_populates_toggle_sidebar_expanded() {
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
                element: Owned::text("customize-btn").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXPopUpButton".into(),
                    label: "Customize Sidebar".into(),
                    enabled: true,
                    pressable: true,
                    expanded: Some(true),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("toggle-sidebar-lazy").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Toggle Sidebar".into(),
                    enabled: true,
                    pressable: true,
                    expanded: None,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("open-sidebar").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXButton".into(),
                    label: "Open Sidebar".into(),
                    enabled: true,
                    pressable: true,
                    expanded: None,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("customize-menu").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXMenu".into(),
                    label: "Customize Sidebar".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("group-by-item-scoped").unwrap(),
                parent: Some(4),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "Group By Project".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("status-in-customize-menu").unwrap(),
                parent: Some(4),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "Status".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("group-by-submenu").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXMenu".into(),
                    label: "Group By Project".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("status-scoped").unwrap(),
                parent: Some(7),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "Status".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("project-scoped").unwrap(),
                parent: Some(7),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "Project".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("other-menu").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXMenu".into(),
                    label: "Context Menu".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("group-by-wrong-menu").unwrap(),
                parent: Some(10),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "Group By Status".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("status-wrong-menu").unwrap(),
                parent: Some(10),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "Status".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("project-no-menu").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "Project".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("zh-customize-menu").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXMenu".into(),
                    label: "自定义侧边栏".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("zh-group-by-scoped").unwrap(),
                parent: Some(14),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "分组方式：状态".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("zh-group-by-submenu").unwrap(),
                parent: Some(0),
                data: NodeData {
                    role: "AXMenu".into(),
                    label: "分组方式：状态".into(),
                    ..Default::default()
                },
            },
            ObservedNode {
                element: Owned::text("zh-project-scoped").unwrap(),
                parent: Some(16),
                data: NodeData {
                    role: "AXMenuItem".into(),
                    label: "项目".into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                },
            },
        ],
    };

    let mut lazy_expanded_queries = Vec::new();
    let filtered = NativeAxProvider::filter_controls_from_observation_with(
        &observation,
        Some("com.google.antigravity"),
        |node_idx, _| Ok(node_idx as u64 + 1),
        |elem| {
            let key = elem.string().unwrap_or_default();
            lazy_expanded_queries.push(key.clone());
            (key == "toggle-sidebar-lazy").then_some(false)
        },
    )
    .unwrap();

    assert_eq!(lazy_expanded_queries, vec!["toggle-sidebar-lazy"]);

    let toggle_sidebar = filtered
        .controls
        .iter()
        .find(|c| c.label == "Toggle Sidebar")
        .expect("Toggle Sidebar must be retained");
    assert_eq!(toggle_sidebar.expanded, Some(false));
    assert!(toggle_sidebar.pressable);

    let open_sidebar = filtered
        .controls
        .iter()
        .find(|c| c.label == "Open Sidebar")
        .expect("Open Sidebar must be retained");
    assert_eq!(open_sidebar.expanded, None);

    let kept_ids: Vec<u64> = filtered.controls.iter().map(|c| c.id).collect();
    assert_eq!(kept_ids, vec![2, 3, 4, 6, 9, 10, 16, 18]);

    let path_ids: Vec<u64> = filtered.control_paths.iter().map(|(id, _)| *id).collect();
    assert_eq!(path_ids, kept_ids);
}

#[test]
#[ignore = "mutates live Antigravity sidebar grouping and restores original mode"]
fn live_antigravity_sidebar_grouping_roundtrip() {
    use crate::managed_controls::{AntigravitySidebarGrouping, ManagedAxControls};

    let detect_current_grouping = || -> Option<AntigravitySidebarGrouping> {
        let mut probe = NativeAxProvider::default();
        let window = probe
            .capture(
                "com.google.antigravity",
                CaptureScope::FullWindow,
                WindowActivationPolicy::InteractiveBringToFront,
            )
            .ok()?;
        let identity = window.identity.clone();
        let trigger = window.controls.iter().find(|c| {
            c.role == "AXPopUpButton"
                && crate::antigravity_ax_labels::is_customize_sidebar(&c.label)
        })?;
        let trigger_id = trigger.id;
        let was_open = trigger.expanded == Some(true);
        if !was_open {
            probe.press(&identity, trigger_id).ok()?;
        }
        let detected = activate_window_with(
            || Ok(probe.read(&identity).ok()),
            |observed| {
                let Some(w) = observed else { return Ok(false) };
                Ok(w.controls.iter().any(|c| {
                    c.role == "AXMenuItem"
                        && crate::antigravity_ax_labels::is_group_by_menu_item(&c.label)
                }))
            },
            |_| Ok(()),
            Duration::from_millis(800),
            Duration::from_millis(20),
        )
        .ok()
        .flatten()
        .and_then(|window| {
            let item = window.controls.iter().find(|c| {
                c.role == "AXMenuItem"
                    && crate::antigravity_ax_labels::is_group_by_menu_item(&c.label)
            })?;
            if crate::antigravity_ax_labels::group_by_menu_item_matches_status(&item.label) {
                Some(AntigravitySidebarGrouping::Status)
            } else if crate::antigravity_ax_labels::group_by_menu_item_matches_project(&item.label)
            {
                Some(AntigravitySidebarGrouping::Project)
            } else {
                None
            }
        });
        if !was_open {
            probe.press(&identity, trigger_id).ok()?;
            activate_window_with(
                || Ok(probe.read(&identity).ok()),
                |observed| {
                    let Some(w) = observed else { return Ok(false) };
                    Ok(!w.controls.iter().any(|c| {
                        c.role == "AXPopUpButton"
                            && crate::antigravity_ax_labels::is_customize_sidebar(&c.label)
                            && c.expanded == Some(true)
                    }))
                },
                |_| Ok(()),
                Duration::from_millis(400),
                Duration::from_millis(20),
            )
            .expect("customize menu must close");
        }
        detected
    };

    let assert_no_open_grouping_menus = |phase: &str| {
        let mut probe = NativeAxProvider::default();
        let window = probe
            .capture(
                "com.google.antigravity",
                CaptureScope::FullWindow,
                WindowActivationPolicy::PreserveFocus,
            )
            .expect("capture live Antigravity window after grouping");
        let trigger_expanded = window.controls.iter().any(|c| {
            c.role == "AXPopUpButton"
                && crate::antigravity_ax_labels::is_customize_sidebar(&c.label)
                && c.expanded == Some(true)
        });
        let open_items: Vec<_> = window
            .controls
            .iter()
            .filter(|c| c.role == "AXMenuItem")
            .map(|c| c.label.clone())
            .collect();
        assert!(
            !trigger_expanded && open_items.is_empty(),
            "{phase}: expected zero open menus, trigger_expanded={trigger_expanded}, items={open_items:?}"
        );
    };

    let original = detect_current_grouping();
    println!("live Antigravity initial sidebar grouping: {original:?}");

    let controls = ManagedAxControls::new(NativeAxProvider::default());
    controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Project)
        .expect("switch sidebar grouping to Project");
    assert_no_open_grouping_menus("after Project");

    controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
        .expect("switch sidebar grouping to Status");
    assert_no_open_grouping_menus("after Status");

    controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
        .expect("idempotent Status sidebar grouping");
    assert_no_open_grouping_menus("after idempotent Status");

    if original == Some(AntigravitySidebarGrouping::Project) {
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Project)
            .expect("restore original Project sidebar grouping");
        assert_no_open_grouping_menus("after restore Project");
    }
}

#[test]
fn session_documents_prunes_web_area_dom_toolbars_and_deep_empty_wrappers() {
    let mut visited = Vec::new();
    let observation = observe_tree_once_with_limit(
        Owned::text("window").unwrap(),
        mi_test_support::epoch() + Duration::from_secs(1),
        Some(MAX_SESSION_DOCUMENTS_EMPTY_WEB_AREA_DEPTH),
        |element| {
            let id = element.string().unwrap();
            visited.push(id.clone());
            read_observed_node(
                ObservationPurpose::SessionDocuments,
                |names| match (id.as_str(), names) {
                    ("window", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWindow"),
                        None,
                        None,
                        ax_array(&["toolbar", "root-group"]),
                    ]),
                    ("toolbar", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXToolbar"),
                        None,
                        None,
                        ax_array(&["toolbar-btn-1", "toolbar-btn-2"]),
                    ]),
                    ("root-group", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXGroup"),
                        None,
                        None,
                        ax_array(&[
                            "hub-web",
                            "bootstrap-web",
                            "catcher-web",
                            "wrapper-web",
                            "blank-dom-web",
                        ]),
                    ]),
                    ("hub-web", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&["hub-dom-0", "hub-dom-1", "hub-dom-2"]),
                    ]),
                    ("hub-web", ["AXURL"]) => {
                        Ok(vec![Owned::text("https://127.0.0.1:4321/c/conv-active")])
                    }
                    ("bootstrap-web", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["bootstrap-dom-0"]),
                        ])
                    }
                    ("bootstrap-web", ["AXURL"]) => {
                        Ok(vec![Owned::text("https://127.0.0.1:4321/")])
                    }
                    ("catcher-web", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&["catcher-dom-0"]),
                    ]),
                    ("catcher-web", ["AXURL"]) => Ok(vec![Owned::text("data:text/html,catcher")]),
                    ("wrapper-web", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => Ok(vec![
                        Owned::text("AXWebArea"),
                        None,
                        None,
                        ax_array(&["wrapped-conv-web"]),
                    ]),
                    ("wrapper-web", ["AXURL"]) => Ok(vec![Owned::text("")]),
                    ("wrapped-conv-web", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["wrapped-dom-0"]),
                        ])
                    }
                    ("wrapped-conv-web", ["AXURL"]) => {
                        Ok(vec![Owned::text("https://127.0.0.1:4321/c/wrapped")])
                    }
                    ("blank-dom-web", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXWebArea"),
                            None,
                            None,
                            ax_array(&["blank-dom-d1"]),
                        ])
                    }
                    ("blank-dom-web", ["AXURL"]) => Ok(vec![None]),
                    ("blank-dom-d1", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXGroup"),
                            None,
                            None,
                            ax_array(&["blank-dom-d2"]),
                        ])
                    }
                    ("blank-dom-d2", ["AXRole", "AXSubrole", "AXHidden", "AXChildren"]) => {
                        Ok(vec![
                            Owned::text("AXGroup"),
                            None,
                            None,
                            ax_array(&["blank-dom-d3-forbidden"]),
                        ])
                    }
                    (other, batch) => {
                        panic!("SessionDocuments must prune {other}: {batch:?}")
                    }
                },
                |_| panic!("SessionDocuments never checks settable"),
                || panic!("SessionDocuments never queries actions"),
            )
        },
    )
    .unwrap();

    assert_eq!(
        selected_web_area_urls(&observation),
        vec![
            "https://127.0.0.1:4321/c/conv-active".to_string(),
            "https://127.0.0.1:4321/".to_string(),
            "data:text/html,catcher".to_string(),
            "https://127.0.0.1:4321/c/wrapped".to_string(),
        ]
    );
    assert!(
        !visited
            .iter()
            .any(|id| id.contains("toolbar-btn") || id.contains("dom-0") || id.contains("forbidden")),
        "must never visit toolbar widgets, DOM children inside URL'd AXWebAreas, or deep DOM inside blank AXWebAreas: {visited:?}"
    );
    assert_eq!(
        visited.len(),
        11,
        "expected minimal container skeleton only: {visited:?}"
    );
}
