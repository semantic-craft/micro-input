use super::*;
#[test]
fn control_from_node_data_exposes_subagent_and_dsh_model_triggers_while_dropping_stop_buttons() {
    let make_provider = |bundle: &str| NativeAxProvider {
        target: Some(Target {
            identity: ManagedWindowIdentity {
                bundle_id: bundle.into(),
                pid: 42,
                window_id: 1,
                scope_id: 0,
                title: "window".into(),
            },
            window: CapturedWindow {
                bundle_id: bundle.into(),
                pid: 42,
                application: Owned::text("app").unwrap(),
                element: Owned::text("win").unwrap(),
                title: "window".into(),
            },
            scope: Owned::text("win").unwrap(),
        }),
        ..Default::default()
    };

    let ag = make_provider("com.google.antigravity");
    assert!(ag
        .control_from_node_data(
            1,
            NodeData {
                role: "AXPopUpButton".into(),
                label: "1 subagent running".into(),
                enabled: true,
                pressable: true,
                expanded: Some(false),
                ..Default::default()
            }
        )
        .is_some());
    assert!(ag
        .control_from_node_data(
            2,
            NodeData {
                role: "AXButton".into(),
                label: "Open Subagent: Code Quality Auditor & Release Engineer (DeepCoder)".into(),
                enabled: true,
                pressable: true,
                ..Default::default()
            }
        )
        .is_some());
    for stop_label in [
        "Stop subagent",
        "Improvement Coding Worker Stop subagent",
        "Close Layer 0 Coding Worker",
    ] {
        assert!(
            ag.control_from_node_data(
                3,
                NodeData {
                    role: "AXButton".into(),
                    label: stop_label.into(),
                    enabled: true,
                    pressable: true,
                    ..Default::default()
                }
            )
            .is_none(),
            "must drop {stop_label}"
        );
    }

    let dsh = make_provider("com.deepseek.dsh");
    assert!(dsh
        .control_from_node_data(
            10,
            NodeData {
                role: "AXPopUpButton".into(),
                label: "选择模型，当前 DeepSeek-V4.1-Flash，推理等级 High".into(),
                enabled: true,
                pressable: true,
                expanded: Some(false),
                ..Default::default()
            }
        )
        .is_some());
    assert!(dsh
        .control_from_node_data(
            11,
            NodeData {
                role: "AXButton".into(),
                label: "3 个子智能体".into(),
                enabled: true,
                pressable: true,
                ..Default::default()
            }
        )
        .is_some());

    let codex = make_provider("com.openai.codex");
    assert!(codex
        .control_from_node_data(
            20,
            NodeData {
                role: "AXPopUpButton".into(),
                label: "2 subagents".into(),
                enabled: true,
                pressable: true,
                expanded: Some(false),
                ..Default::default()
            }
        )
        .is_some());
}

#[test]
#[ignore = "read-only observation of running Antigravity and DSH windows"]
fn live_native_ax_provider_surfaces_subagent_and_model_controls_readonly() {
    let mut provider = NativeAxProvider::default();
    if let Ok(ag_win) = provider.capture(
        "com.google.antigravity",
        CaptureScope::FullWindow,
        WindowActivationPolicy::PreserveFocus,
    ) {
        println!(
            "live Antigravity filtered controls ({}): {:?}",
            ag_win.controls.len(),
            ag_win
                .controls
                .iter()
                .map(|c| (&c.role, &c.label, c.expanded))
                .collect::<Vec<_>>()
        );
        assert!(
            !ag_win
                .controls
                .iter()
                .any(|c| c.label.to_lowercase().contains("stop subagent")),
            "filtered Antigravity controls must never include Stop subagent"
        );
        if let Some(toggle) = ag_win.controls.iter().find(|c| {
            c.role == "AXButton" && crate::antigravity_ax_labels::is_toggle_side_panel(&c.label)
        }) {
            let reread = provider
                .read_control(&ag_win.identity, toggle.id)
                .expect("read_control on Toggle Side Panel");
            assert_eq!(
                reread.expanded, toggle.expanded,
                "read_control must preserve AXExpanded on Toggle Side Panel"
            );
            assert!(
                reread.expanded.is_some(),
                "Toggle Side Panel must expose Some(bool) AXExpanded via read_control"
            );
        }
    }
    if let Ok(dsh_win) = provider.capture(
        "com.deepseek.dsh",
        CaptureScope::FullWindow,
        WindowActivationPolicy::PreserveFocus,
    ) {
        println!(
            "live DSH filtered controls ({}): {:?}",
            dsh_win.controls.len(),
            dsh_win
                .controls
                .iter()
                .map(|c| (&c.role, &c.label, c.expanded))
                .collect::<Vec<_>>()
        );
        assert!(
            dsh_win
                .controls
                .iter()
                .any(|c| { crate::ax_catalog::is_dsh_model_picker_trigger(&c.label) }),
            "filtered DSH controls must surface the composer model picker popup"
        );
    }
}

#[test]
fn owned_window_handles_survive_other_app_and_replacement_captures() {
    let target = |bundle: &str, id: u64| Target {
        identity: ManagedWindowIdentity {
            bundle_id: bundle.into(),
            pid: 123,
            window_id: id,
            scope_id: 0,
            title: format!("window-{id}"),
        },
        window: CapturedWindow {
            bundle_id: bundle.into(),
            pid: 123,
            application: Owned::text(&format!("app-{bundle}")).unwrap(),
            element: Owned::text(&format!("window-{id}")).unwrap(),
            title: format!("window-{id}"),
        },
        scope: Owned::text(&format!("window-{id}")).unwrap(),
    };
    let original = target("com.google.antigravity", 1);
    let identity = original.identity.clone();
    let original_window = original.window.clone();
    let mut provider = NativeAxProvider {
        target: Some(original),
        ..Default::default()
    };
    provider.retain_target(&identity).unwrap();
    provider.target = Some(target("com.deepseek.dsh", 2));
    assert_eq!(
        provider.checked_exact_control(&identity, 1).unwrap_err(),
        "blocked:target_identity_changed"
    );
    assert_eq!(
        provider.target_for(&identity).unwrap().window.element.0,
        original_window.element.0
    );
    provider.target = Some(target("com.google.antigravity", 3));
    assert_eq!(
        provider.target_for(&identity).unwrap().window.element.0,
        original_window.element.0
    );
    provider.release_target(&identity);
    assert!(provider.target_for(&identity).is_none());
    assert!(provider.retained_targets.is_empty());
}

#[test]
fn retained_scope_survives_switching_panes_in_the_same_window() {
    let window = Owned::text("window").unwrap();
    let target = Target {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 123,
            window_id: 1,
            scope_id: 10,
            title: "window".into(),
        },
        window: CapturedWindow {
            bundle_id: "com.google.antigravity".into(),
            pid: 123,
            application: Owned::text("app").unwrap(),
            element: window,
            title: "window".into(),
        },
        scope: Owned::text("left-pane").unwrap(),
    };
    let original = target.identity.clone();
    let original_scope = target.scope.clone();
    let mut provider = NativeAxProvider {
        target: Some(target.clone()),
        ..Default::default()
    };
    provider.retain_target(&original).unwrap();
    let mut right = target;
    right.identity.scope_id = 11;
    right.scope = Owned::text("right-pane").unwrap();
    provider.target = Some(right);
    assert_eq!(
        provider.checked_exact_control(&original, 1).unwrap_err(),
        "blocked:target_identity_changed"
    );
    assert_eq!(
        provider.target_for(&original).unwrap().scope.0,
        original_scope.0
    );
    provider.release_target(&original);
    assert!(provider.target_for(&original).is_none());
}

#[test]
fn rebuilt_panes_do_not_accumulate_scope_handles_or_exhaust_a_cache() {
    let mut provider = NativeAxProvider::default();
    let mut last = 0;
    for index in 0..256 {
        let scope = Owned::text(&format!("pane-{index}")).unwrap();
        let id = provider.scope_identity(123, 1, &scope, None).unwrap();
        assert!(id > last);
        last = id;
    }
    assert!(provider.retained_targets.is_empty());
    assert!(provider.target.is_none());
}

fn control_nodes(count: usize) -> Vec<ControlNode<usize>> {
    (0..count)
        .map(|index| ControlNode {
            pid: Some(123),
            role: Some(
                if index + 1 == count {
                    "AXTextArea"
                } else {
                    "AXGroup"
                }
                .into(),
            ),
            hidden: false,
            window: Some(count),
            children: if index + 1 < count {
                vec![index + 1]
            } else {
                Vec::new()
            },
        })
        .collect()
}

fn check_path(nodes: &[ControlNode<usize>], path: &[usize]) -> Result<(), String> {
    validate_control_membership(
        path,
        &0,
        &nodes.len(),
        123,
        mi_test_support::epoch() + Duration::from_secs(1),
        |left, right| left == right,
        |node| {
            nodes
                .get(*node)
                .cloned()
                .ok_or_else(|| blocked("ax_control_removed"))
        },
    )
}

#[test]
fn exact_control_membership_accepts_live_path_with_optional_window() {
    let mut nodes = control_nodes(3);
    check_path(&nodes, &[0, 1, 2]).unwrap();
    for node in &mut nodes {
        node.window = None;
    }
    check_path(&nodes, &[0, 1, 2]).unwrap();
}

#[test]
fn exact_control_membership_rejects_removed_or_replaced_path_edges() {
    for index in 0..2 {
        for children in [vec![], vec![8]] {
            let mut nodes = control_nodes(3);
            nodes[index].children = children;
            assert_eq!(
                check_path(&nodes, &[0, 1, 2]).unwrap_err(),
                "blocked:ax_control_removed"
            );
        }
    }
}

#[test]
fn exact_control_membership_requires_the_original_scope() {
    let nodes = control_nodes(3);
    for path in [vec![], vec![1, 2]] {
        assert_eq!(
            check_path(&nodes, &path).unwrap_err(),
            "blocked:ax_control_scope_changed"
        );
    }
}

#[test]
fn exact_control_membership_rejects_hidden_or_invalid_path_nodes() {
    for index in 0..3 {
        let mut nodes = control_nodes(3);
        nodes[index].hidden = true;
        assert_eq!(
            check_path(&nodes, &[0, 1, 2]).unwrap_err(),
            "blocked:ax_control_hidden"
        );
        nodes[index].hidden = false;
        nodes[index].role = None;
        assert_eq!(
            check_path(&nodes, &[0, 1, 2]).unwrap_err(),
            "blocked:ax_role_unavailable"
        );
        nodes[index].role = Some("AXGroup".into());
        nodes[index].pid = Some(999);
        assert_eq!(
            check_path(&nodes, &[0, 1, 2]).unwrap_err(),
            "blocked:control_pid_mismatch"
        );
        nodes[index].pid = Some(123);
        nodes[index].window = Some(9);
        assert_eq!(
            check_path(&nodes, &[0, 1, 2]).unwrap_err(),
            "blocked:ax_control_window_changed"
        );
    }
}

#[test]
fn exact_control_membership_rejects_cyclic_or_overlong_paths() {
    let mut nodes = control_nodes(3);
    nodes[1].children = vec![0];
    assert_eq!(
        check_path(&nodes, &[0, 1, 0]).unwrap_err(),
        "blocked:ax_control_ancestry_cycle"
    );
    let nodes = control_nodes(MAX_DEPTH + 2);
    let path: Vec<_> = (0..nodes.len()).collect();
    assert_eq!(
        check_path(&nodes, &path).unwrap_err(),
        "blocked:ax_tree_limit"
    );
}

#[test]
fn exact_control_membership_rejects_read_errors_and_expired_budget() {
    let read_error = validate_control_membership(
        &[0, 1, 2],
        &0,
        &3,
        123,
        mi_test_support::epoch() + Duration::from_secs(1),
        |left, right| left == right,
        |_| Err(blocked("ax_attribute_failed")),
    );
    assert_eq!(read_error.unwrap_err(), "blocked:ax_attribute_failed");
    let expired = validate_control_membership(
        &[0, 1, 2],
        &0,
        &3,
        123,
        mi_test_support::epoch(),
        |left, right| left == right,
        |_| panic!("expired validation must not read AX"),
    );
    assert_eq!(
        expired.unwrap_err(),
        "blocked:ax_control_validation_timeout"
    );
}

#[test]
fn scroll_points_stay_inside_window_above_the_composer() {
    let window = rect(-1500.0, 100.0, 900.0, 800.0);
    let composer = rect(-1200.0, 730.0, 700.0, 120.0);
    let points = scroll_candidate_points(window, composer, None);
    assert!(!points.is_empty());
    assert!(points
        .iter()
        .all(|p| p.x > -1200.0 && p.x < -600.0 && p.y > 100.0 && p.y < 730.0));
    assert!(scroll_candidate_points(window, rect(-1200.0, 950.0, 300.0, 100.0), None).is_empty());
    assert!(scroll_candidate_points(window, rect(-1200.0, 100.0, 300.0, 100.0), None).is_empty());
}

#[test]
fn known_chat_region_constrains_scroll_points() {
    let points = scroll_candidate_points(
        rect(0.0, 0.0, 1200.0, 900.0),
        rect(300.0, 700.0, 500.0, 100.0),
        Some(rect(250.0, 150.0, 600.0, 450.0)),
    );
    assert!(!points.is_empty());
    assert!(points
        .iter()
        .all(|p| p.x > 300.0 && p.x < 800.0 && p.y > 150.0 && p.y < 600.0));
}

#[test]
fn process_exit_requires_esrch_and_never_treats_this_process_as_exited() {
    let provider = NativeAxProvider::default();
    assert!(!provider.process_has_exited(std::process::id() as i32));
    assert!(!provider.process_has_exited(0));
    let mut process = std::process::Command::new("/usr/bin/true").spawn().unwrap();
    let pid = process.id() as i32;
    process.wait().unwrap();
    assert!(provider.process_has_exited(pid));
}
