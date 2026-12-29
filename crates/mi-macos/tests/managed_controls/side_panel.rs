use super::*;

#[test]
fn side_question_flow_opens_closed_side_panel_then_clicks_side_question_and_focuses_input() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXButton".into(),
                    label: "Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXButton".into(),
                    label: "New Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"activate_window".to_string()));
    assert!(events.contains(&"press:Toggle Side Panel".to_string()));
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_flow_clicks_new_tab_in_open_side_panel_then_clicks_side_question_and_focuses() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "New tab" {
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXButton".into(),
                    label: "Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXButton".into(),
                    label: "New Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"activate_window".to_string()));
    assert!(events.contains(&"press:New tab".to_string()));
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_returns_blocked_when_side_question_button_disabled_with_zero_press() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 20,
                role: "AXButton".into(),
                label: "Side Question".into(),
                enabled: false,
                pressable: false,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    let err = controls.open_side_question("antigravity").unwrap_err();
    assert_eq!(err, "blocked:side_question_unavailable");

    let events = provider.events();
    assert!(!events.iter().any(|ev| ev.starts_with("press:")));
}

#[test]
fn side_question_already_open_focuses_composer_directly() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 30,
                role: "AXButton".into(),
                label: "New Side Question".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 31,
                role: "AXTextArea".into(),
                label: "Side Question Input".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    let executor =
        LiveHostActionExecutor::with_managed_controls(RecordingOsDriver::default(), controls);
    assert!(executor
        .execute(
            "test",
            "button",
            &ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "side-question".into(),
            }
        )
        .succeeded());
    let events = provider.events();
    assert!(!events.iter().any(|ev| ev.starts_with("press:")));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_flow_presses_toggle_side_panel_only_once_during_delayed_expansion() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.side_panel_delay_reads = Some(2);
        state.after_press = Some(|fixture, label, _id| {
            if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXButton".into(),
                    label: "New Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert_eq!(
        events
            .iter()
            .filter(|ev| *ev == "press:Toggle Side Panel")
            .count(),
        1,
        "Toggle Side Panel must be pressed exactly once during delayed expansion"
    );
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_already_open_without_new_side_question_button_focuses_directly_with_zero_press() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 31,
                role: "AXTextArea".into(),
                label: "Side Question Input".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(!events.iter().any(|ev| ev.starts_with("press:")));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_collapsed_toggle_side_panel_precedes_unrelated_new_tab_button() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXButton".into(),
                    label: "Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:Toggle Side Panel".to_string()));
    assert!(!events.contains(&"press:New tab".to_string()));
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_pre_press_read_error_preserves_blocked_prefix() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.after_capture = Some(|fixture| {
            fixture.read_pid = Some(999);
        });
    }

    let controls = provider.controls();
    let err = controls.open_side_question("antigravity").unwrap_err();
    assert!(
        err.starts_with("blocked:"),
        "pre-press read failure must stay blocked:*, got {err}"
    );
}

#[test]
fn focus_input_with_primary_and_unfocused_side_question_input_focuses_primary() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 3,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 31,
                role: "AXTextArea".into(),
                label: "Side Question Input".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    controls.focus_input("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"focus:3".to_string()));
    assert!(!events.contains(&"focus:31".to_string()));
}

#[test]
fn antigravity_side_panel_open_and_close_are_directional_idempotent_and_verified() {
    let ag = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 42,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                ctrl.expanded = Some(!ctrl.expanded.unwrap_or(false));
            }
        });
    }
    let exec =
        LiveHostActionExecutor::with_managed_controls(RecordingOsDriver::new(true), ag.controls());
    let open_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "open-side-panel".into(),
    };
    let close_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "close-side-panel".into(),
    };

    let press_events = || -> Vec<String> {
        ag.events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect()
    };

    let r_close_noop = exec.execute("antigravity", "AG18", &close_cmd);
    assert_eq!(r_close_noop.outcome, "executed", "{r_close_noop:?}");
    assert!(press_events().is_empty());

    let r_open = exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_open.outcome, "executed", "{r_open:?}");
    assert_eq!(press_events(), vec!["press:Toggle Side Panel".to_string()]);

    let r_open_noop = exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_open_noop.outcome, "executed", "{r_open_noop:?}");
    assert_eq!(press_events().len(), 1);

    let r_close = exec.execute("antigravity", "AG18", &close_cmd);
    assert_eq!(r_close.outcome, "executed", "{r_close:?}");
    assert_eq!(press_events().len(), 2);

    let ag_unknown = Provider::with_target("com.google.antigravity", "Record voice memo");
    ag_unknown
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 43,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let unknown_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_unknown.controls(),
    );
    let r_unknown = unknown_exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_unknown.outcome, "blocked", "{r_unknown:?}");
    assert_eq!(r_unknown.detail, "blocked:side_panel_state_unknown");
    assert!(!ag_unknown.events().iter().any(|e| e.starts_with("press:")));

    let ag_stuck = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_stuck.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 44,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    }
    let stuck_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ManagedAxControls::with_readback_timeout(
            ag_stuck.clone(),
            std::time::Duration::from_millis(30),
        ),
    );
    let r_stuck = stuck_exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_stuck.outcome, "failed", "{r_stuck:?}");
    assert_eq!(r_stuck.detail, "unconfirmed:side_panel_open");

    let ag_replaced = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_replaced.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 45,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            fixture.window.controls.retain(|c| c.id != id);
            fixture.window.controls.push(ManagedControl {
                id: 145,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            });
        });
    }
    let replaced_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_replaced.controls(),
    );
    let r_replaced = replaced_exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_replaced.outcome, "executed", "{r_replaced:?}");
}

#[test]
fn open_side_question_reuses_initial_capture_without_extra_read() {
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        reads: usize,
        focuses: usize,
    }
    #[derive(Clone)]
    struct FastSideQuestionProvider(Arc<Mutex<State>>);
    impl ManagedAxProvider for FastSideQuestionProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            id: u64,
        ) -> Result<ManagedControl, String> {
            let st = self.0.lock().unwrap();
            st.controls
                .iter()
                .find(|c| c.id == id)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, id: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            st.focuses += 1;
            if let Some(c) = st.controls.iter_mut().find(|c| c.id == id) {
                c.focused = true;
            }
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
    }

    let provider = FastSideQuestionProvider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 7001,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![ManagedControl {
            id: 42,
            role: "AXTextArea".into(),
            label: "Side Question Input".into(),
            enabled: true,
            pressable: false,
            editable: true,
            focused: false,
            expanded: None,
        }],
        reads: 0,
        focuses: 0,
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(120));
    controls.open_side_question("antigravity").unwrap();
    let st = provider.0.lock().unwrap();
    assert_eq!(st.focuses, 1);
    assert_eq!(
        st.reads, 0,
        "open_side_question must reuse initial capture without an immediate full read()"
    );
}

#[test]
fn codex_side_panel_opens_and_closes_idempotently_across_split_and_full_tab_views() {
    let codex = Provider::with_target("com.openai.codex", "Start voice mode");
    {
        let mut state = codex.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 801,
            role: "AXCheckBox".into(),
            label: "Show tabs".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                match ctrl.label.as_str() {
                    "Show tabs" => {
                        ctrl.label = "Hide tabs".into();
                        ctrl.expanded = Some(true);
                    }
                    "Hide tabs" | "Close panel" => {
                        ctrl.label = "Show tabs".into();
                        ctrl.expanded = Some(false);
                    }
                    "Enter split view" => {
                        ctrl.label = "Hide tabs".into();
                        ctrl.expanded = Some(true);
                    }
                    _ => {}
                }
            }
        });
    }
    let exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex.controls(),
    );
    let open_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "open-side-panel".into(),
    };
    let close_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "close-side-panel".into(),
    };
    let press_events = || -> Vec<String> {
        codex
            .events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect()
    };

    let r_close_noop = exec.execute("Codex · Micro Input", "AG18", &close_cmd);
    assert_eq!(r_close_noop.outcome, "executed", "{r_close_noop:?}");
    assert!(press_events().is_empty());

    let r_open = exec.execute("Codex · Micro Input", "AG16", &open_cmd);
    assert_eq!(r_open.outcome, "executed", "{r_open:?}");
    assert_eq!(press_events(), vec!["press:Show tabs".to_string()]);

    let r_open_noop = exec.execute("Codex · Micro Input", "AG16", &open_cmd);
    assert_eq!(r_open_noop.outcome, "executed", "{r_open_noop:?}");
    assert_eq!(press_events().len(), 1);

    let r_close = exec.execute("Codex · Micro Input", "AG18", &close_cmd);
    assert_eq!(r_close.outcome, "executed", "{r_close:?}");
    assert_eq!(
        press_events(),
        vec!["press:Show tabs".to_string(), "press:Hide tabs".to_string()]
    );

    // Full tab view ("Enter split view") steps through split view to closed on close-side-panel.
    {
        let mut state = codex.0.lock().unwrap();
        state.events.clear();
        let ctrl = state
            .window
            .controls
            .iter_mut()
            .find(|c| c.id == 801)
            .unwrap();
        ctrl.label = "Enter split view".into();
        ctrl.expanded = Some(true);
    }
    let r_open_full_noop = exec.execute("Codex · Micro Input", "AG16", &open_cmd);
    assert_eq!(r_open_full_noop.outcome, "executed", "{r_open_full_noop:?}");
    assert!(press_events().is_empty());

    let r_close_full = exec.execute("Codex · Micro Input", "AG18", &close_cmd);
    assert_eq!(r_close_full.outcome, "executed", "{r_close_full:?}");
    assert_eq!(
        press_events(),
        vec![
            "press:Enter split view".to_string(),
            "press:Hide tabs".to_string()
        ]
    );
}
