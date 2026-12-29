use super::*;

fn escape_count(provider: &Provider) -> usize {
    provider
        .events()
        .iter()
        .filter(|e| *e == "window_key:escape")
        .count()
}

#[test]
fn codex_reasoning_effort_opens_popover_sends_arrow_and_auto_dismisses() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "o3-mini Medium".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let (controls, timer) = ManagedAxControls::with_manual_dismiss_timer(
        provider.clone(),
        Duration::from_millis(60),
        mi_test_support::epoch(),
    );

    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:o3-mini Medium".to_string()));
    assert!(events.contains(&"window_key:arrow_left".to_string()));
    {
        assert!(!events.contains(&"window_key:escape".to_string()));
    }

    timer.advance(Duration::from_millis(60));
    assert_eq!(escape_count(&provider), 1);
}

#[test]
fn codex_reasoning_effort_repeat_turn_cancels_previous_auto_dismiss() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select effort".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let (controls, timer) = ManagedAxControls::with_manual_dismiss_timer(
        provider.clone(),
        Duration::from_millis(160),
        mi_test_support::epoch(),
    );
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();

    timer.advance(Duration::from_millis(50));
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();

    timer.advance(Duration::from_millis(130));
    {
        let escape_count = provider
            .events()
            .iter()
            .filter(|e| *e == "window_key:escape")
            .count();
        assert_eq!(
            escape_count, 0,
            "turn 1 auto-dismiss must be cancelled by turn 2"
        );
    }

    timer.advance(Duration::from_millis(30));
    assert_eq!(
        escape_count(&provider),
        1,
        "turn 2 auto-dismiss must fire once"
    );
}

#[test]
fn codex_reasoning_effort_no_op_when_popover_already_closed() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select model".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let (controls, timer) = ManagedAxControls::with_manual_dismiss_timer(
        provider.clone(),
        Duration::from_millis(60),
        mi_test_support::epoch(),
    );
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();

    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .retain(|c| c.role != "AXMenuItem");

    timer.advance(Duration::from_millis(100));
    assert!(
        !provider.events().contains(&"window_key:escape".to_string()),
        "auto-dismiss must not send Escape if popover was already closed"
    );
}

#[test]
fn codex_reasoning_fails_closed_when_trigger_missing_or_ambiguous() {
    let provider = Provider::codex();
    let controls = provider.controls();
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap_err();
    assert_eq!(err, "blocked:reasoning_control_unavailable");

    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "o1 High".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 11,
            role: "AXPopUpButton".into(),
            label: "o3-mini Medium".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap_err();
    assert_eq!(err, "blocked:reasoning_control_unavailable");
}

#[test]
fn codex_toggle_fast_mode_flips_label_and_schedules_auto_dismiss() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "GPT-4o Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let (controls, timer) = ManagedAxControls::with_manual_dismiss_timer(
        provider.clone(),
        Duration::from_millis(60),
        mi_test_support::epoch(),
    );
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:GPT-4o Standard".to_string()));
    assert!(events.contains(&"press:Enable fast mode".to_string()));

    timer.advance(Duration::from_millis(60));
    assert_eq!(escape_count(&provider), 1);
}

#[test]
fn codex_toggle_fast_mode_missing_item_closes_popover_and_fails() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().include_fast_mode = false;
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Auto Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls();
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
        .unwrap_err();
    assert_eq!(err, "blocked:fast_mode_unavailable");
    assert!(provider.events().contains(&"window_key:escape".to_string()));
}

#[test]
fn codex_reasoning_prefers_explicit_effort_over_fallback_and_ignores_non_effort_controls() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().window.controls.extend([
        ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select effort".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 11,
            role: "AXPopUpButton".into(),
            label: "GPT-6 Astra".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 12,
            role: "AXPopUpButton".into(),
            label: "Codex Settings".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 13,
            role: "AXPopUpButton".into(),
            label: "Auto approve".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
    ]);
    let (controls, _timer) = ManagedAxControls::with_manual_dismiss_timer(
        provider.clone(),
        Duration::from_millis(60),
        mi_test_support::epoch(),
    );
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:Select effort".to_string()));
    assert!(!events.contains(&"press:GPT-6 Astra".to_string()));
    assert!(!events.contains(&"press:Codex Settings".to_string()));
    assert!(!events.contains(&"press:Auto approve".to_string()));
}

#[test]
fn codex_reasoning_manually_opened_popover_does_not_schedule_auto_dismiss() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().window.controls.extend([
        ManagedControl {
            id: 1001,
            role: "AXMenuItem".into(),
            label: "Select model".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 1002,
            role: "AXMenuItem".into(),
            label: "Enable fast mode".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
    ]);
    let (controls, timer) = ManagedAxControls::with_manual_dismiss_timer(
        provider.clone(),
        Duration::from_millis(60),
        mi_test_support::epoch(),
    );
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"window_key:arrow_left".to_string()));

    timer.advance(Duration::from_millis(100));
    let events = provider.events();
    assert!(
        !events.contains(&"window_key:escape".to_string()),
        "manually opened popover must not send escape after auto-dismiss delay"
    );
}

#[test]
fn codex_toggle_fast_mode_unconfirmed_flip_fails_closed_and_closes_popover() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().effect = PressEffect::NoChange;
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "o3-mini Medium".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls();
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
        .unwrap_err();
    assert_eq!(err, "unconfirmed:fast_mode_toggle_readback");
    assert!(provider.events().contains(&"window_key:escape".to_string()));
}

#[test]
fn codex_fast_mode_requires_positive_readback_after_press() {
    for effect in [
        PressEffect::LoseTarget,
        PressEffect::LoseScope,
        PressEffect::Hide,
    ] {
        let provider = Provider::codex();
        {
            let mut state = provider.0.lock().unwrap();
            state.effect = effect;
            state.window.controls = vec![ManagedControl {
                id: 1002,
                role: "AXMenuItem".into(),
                label: "Enable fast mode".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            }];
        }
        let error = provider
            .controls()
            .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
            .unwrap_err();
        assert_eq!(error, "unconfirmed:fast_mode_toggle_readback");
        assert_eq!(
            provider.events(),
            vec!["capture:com.openai.codex", "press:Enable fast mode"]
        );
    }
}

#[test]
fn codex_dial_commands_use_the_managed_popover_without_global_keys() {
    for (command, event) in [
        ("effort-down", "window_key:arrow_left"),
        ("effort-up", "window_key:arrow_right"),
        ("toggle-fast-mode", "press:Enable fast mode"),
    ] {
        let provider = Provider::codex();
        provider
            .0
            .lock()
            .unwrap()
            .window
            .controls
            .push(ManagedControl {
                id: 10,
                role: "AXPopUpButton".into(),
                label: "GPT-4o Standard".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        let driver = RecordingOsDriver::new(true);
        let executor =
            LiveHostActionExecutor::with_managed_controls(driver.clone(), provider.controls());
        let receipt = executor.execute(
            "Codex",
            "AG00",
            &ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: command.into(),
            },
        );
        assert!(receipt.succeeded(), "{receipt:?}");
        assert_eq!(receipt.detail, format!("codex/{command}"));
        assert!(
            provider.events().contains(&event.to_owned()),
            "{:?}",
            provider.events()
        );
        assert_eq!(
            driver.events(),
            [RecordedOsEvent::CheckAccessibilityTrusted]
        );
    }
}

#[test]
fn codex_reasoning_consecutive_effort_turns_use_fast_popover_probe_and_fallback_when_closed() {
    struct State {
        window: ManagedWindow,
        captures: usize,
        trigger_probes: usize,
        keys: Vec<u16>,
    }
    #[derive(Clone)]
    struct CodexFastProvider(std::sync::Arc<std::sync::Mutex<State>>);
    impl ManagedAxProvider for CodexFastProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.captures += 1;
            Ok(st.window.clone())
        }
        fn try_read_active_picker_trigger(
            &mut self,
            _: &str,
            _: &ManagedWindowIdentity,
            trigger_id: u64,
            _: WindowActivationPolicy,
        ) -> Result<Option<ManagedControl>, String> {
            let mut st = self.0.lock().unwrap();
            st.trigger_probes += 1;
            Ok(st
                .window
                .controls
                .iter()
                .find(|c| c.id == trigger_id)
                .cloned())
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(self.0.lock().unwrap().window.clone())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if control == 10 {
                st.window.controls.push(ManagedControl {
                    id: 90,
                    role: "AXMenuItem".into(),
                    label: "Enable Fast mode".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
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
        fn send_window_key(
            &mut self,
            _: &ManagedWindowIdentity,
            key_code: u16,
            _: &[String],
        ) -> Result<(), String> {
            self.0.lock().unwrap().keys.push(key_code);
            Ok(())
        }
    }

    let window = ManagedWindow {
        identity: ManagedWindowIdentity {
            bundle_id: "com.openai.codex".into(),
            pid: 7103,
            window_id: 11,
            scope_id: 0,
            title: "Codex".into(),
        },
        controls: vec![ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select effort".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        }],
    };
    let provider = CodexFastProvider(std::sync::Arc::new(std::sync::Mutex::new(State {
        window,
        captures: 0,
        trigger_probes: 0,
        keys: Vec::new(),
    })));
    let controls =
        ManagedAxControls::with_auto_dismiss_delay(provider.clone(), Duration::from_secs(10));

    // Turn 1 opens popover via full capture.
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();
    // Turn 2 hits O(1) popover item probe with zero full capture.
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.captures, 1, "turn 2 must skip full capture");
        assert_eq!(st.trigger_probes, 1);
        assert_eq!(st.keys, vec![0x7C, 0x7B]);
    }

    // Externally close popover -> turn 3 probes, misses, falls back to capture and reopens.
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .retain(|c| c.role != "AXMenuItem");
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();
    let st = provider.0.lock().unwrap();
    assert_eq!(st.captures, 2, "closed popover must fall back to capture");
    assert_eq!(st.trigger_probes, 2);
    assert_eq!(st.keys, vec![0x7C, 0x7B, 0x7C]);
}
