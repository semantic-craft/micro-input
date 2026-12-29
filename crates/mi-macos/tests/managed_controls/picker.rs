use super::*;

#[test]
fn model_picker_navigation_keys_deliver_direct_window_keys_without_refocusing_composer() {
    for (bundle, adapter, trigger_label) in [
        (
            "com.google.antigravity",
            "antigravity",
            "Select model, current: Gemini 4 Carbon High",
        ),
        ("com.openai.codex", "codex", "GPT-5.4 Standard"),
        ("com.deepseek.dsh", "dsh-desktop", "DeepSeek-R1"),
    ] {
        let provider = Provider::with_target(bundle, "Dictate");
        provider
            .0
            .lock()
            .unwrap()
            .window
            .controls
            .push(ManagedControl {
                id: 50,
                role: "AXPopUpButton".into(),
                label: trigger_label.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            });
        let executor = LiveHostActionExecutor::with_managed_controls(
            RecordingOsDriver::new(true),
            provider.controls(),
        );
        for (command, expected_event) in [
            ("model-picker-prev", "window_key:arrow_up"),
            ("model-picker-next", "window_key:arrow_down"),
            ("model-picker-effort-right", "window_key:arrow_right"),
            ("model-picker-effort-left", "window_key:arrow_left"),
            ("model-picker-confirm", "window_key:return"),
            ("model-picker-cancel", "window_key:escape"),
        ] {
            let receipt = executor.execute(
                "Local Antigravity",
                "ENC_CW",
                &ResolvedHostAction::AgentCommand {
                    adapter: adapter.into(),
                    command: command.into(),
                },
            );
            assert_eq!(
                receipt.outcome, "executed",
                "{adapter}/{command}: {}",
                receipt.detail
            );
            assert!(
                provider.events().iter().any(|ev| ev == expected_event),
                "missing {expected_event} in {:?}",
                provider.events()
            );
        }
        assert!(
            !provider.events().iter().any(|ev| ev.starts_with("focus:")),
            "popup navigation must never refocus composer for {adapter}: {:?}",
            provider.events()
        );
    }
}

#[test]
fn model_picker_open_supports_antigravity_codex_and_dsh_with_ax_fallbacks() {
    let ag_provider = Provider::with_target("com.google.antigravity", "Start dictation");
    let ag_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_provider.controls(),
    );
    for cmd in ["model", "model-picker-open"] {
        let receipt = ag_executor.execute(
            "Local Antigravity",
            "ENC_CLK",
            &ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: cmd.into(),
            },
        );
        assert_eq!(receipt.outcome, "executed", "{cmd}: {}", receipt.detail);
    }
    assert_eq!(
        ag_provider
            .events()
            .iter()
            .filter(|ev| ev.as_str() == "targeted_shortcut")
            .count(),
        2
    );

    let codex_provider = Provider::codex();
    let codex_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex_provider.controls(),
    );
    let codex_receipt = codex_executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(codex_receipt.outcome, "executed");
    assert!(codex_provider
        .events()
        .contains(&"window_key:control+shift:2e".to_string()));
    assert!(!codex_provider
        .events()
        .iter()
        .any(|ev| ev.starts_with("focus:")));

    let codex_ax_provider = Provider::codex();
    {
        let mut st = codex_ax_provider.0.lock().unwrap();
        st.window_key_error = Some("blocked:window_key_unavailable".into());
        st.window.controls.push(ManagedControl {
            id: 20,
            role: "AXPopUpButton".into(),
            label: "GPT-5.4 Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }
    let codex_ax_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex_ax_provider.controls(),
    );
    let codex_ax_receipt = codex_ax_executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(codex_ax_receipt.outcome, "executed");
    assert!(codex_ax_provider
        .events()
        .contains(&"press:GPT-5.4 Standard".to_string()));
    assert!(codex_ax_provider
        .events()
        .contains(&"press:Select model".to_string()));

    let dsh_provider = Provider::dsh();
    dsh_provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 30,
            role: "AXPopUpButton".into(),
            label: "DeepSeek-R1".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let dsh_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        dsh_provider.controls(),
    );
    let dsh_receipt = dsh_executor.execute(
        "Local DeepSeek",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "model".into(),
        },
    );
    assert_eq!(dsh_receipt.outcome, "executed");
    assert!(dsh_provider
        .events()
        .contains(&"press:DeepSeek-R1".to_string()));
    assert!(!dsh_provider
        .events()
        .iter()
        .any(|ev| ev.starts_with("focus:")));

    let dsh_fallback_provider = Provider::dsh();
    let dsh_fallback_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        dsh_fallback_provider.controls(),
    );
    let dsh_fallback_receipt = dsh_fallback_executor.execute(
        "Local DeepSeek",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(dsh_fallback_receipt.outcome, "executed");
    assert!(dsh_fallback_provider
        .events()
        .contains(&"targeted_shortcut".to_string()));
}

#[test]
fn host_search_command_resolves_to_active_agent_and_posts_cmd_k() {
    use mi_macos::executor::{RecordedOsEvent, RecordingOsDriver};

    let rec_driver = RecordingOsDriver::new(true);
    let provider = Provider::antigravity();
    let executor =
        LiveHostActionExecutor::with_managed_controls(rec_driver.clone(), provider.controls());

    let receipt_ag = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "search".into(),
        },
    );
    assert_eq!(receipt_ag.outcome, "executed");
    assert!(provider.events().contains(&"targeted_shortcut".into()));
    assert_eq!(
        rec_driver.events(),
        [RecordedOsEvent::CheckAccessibilityTrusted]
    );

    let receipt_codex = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "search".into(),
        },
    );
    assert_eq!(receipt_codex.outcome, "executed");
    let events = rec_driver.events();
    assert!(events.iter().any(|ev| matches!(
        ev,
        RecordedOsEvent::OpenApplication(bundle) if bundle == "com.openai.codex"
    )));
    assert!(events.iter().any(|ev| matches!(
        ev,
        RecordedOsEvent::PostKeyShortcut {
            key_code: 0x28,
            modifiers,
            key_down: true,
        } if modifiers == &["command".to_string()]
    )));
}

#[test]
fn antigravity_direct_step_activates_window_presses_select_model_and_steps_without_focusing_composer(
) {
    let provider = Provider::with_target("com.google.antigravity", "Start dictation");
    let trigger_label = "Select model, current: Gemini 4 Carbon High";
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 40,
            role: "AXPopUpButton".into(),
            label: trigger_label.into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );

    let first_turn = executor.execute(
        "Local Antigravity",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(first_turn.outcome, "executed");
    assert_eq!(first_turn.detail, "antigravity/model-picker-next");
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "activate_window",
            &format!("press:{trigger_label}"),
            "window_key:arrow_down",
        ]
    );
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(true)
    );

    let second_turn = executor.execute(
        "Local Antigravity",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(second_turn.outcome, "executed");
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "activate_window",
            &format!("press:{trigger_label}"),
            "window_key:arrow_down",
            "capture:com.google.antigravity",
            "window_key:arrow_down",
        ]
    );

    let idempotent_open = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(idempotent_open.outcome, "executed");
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|ev| ev.starts_with("press:"))
            .count(),
        1
    );
    assert!(!provider.events().iter().any(|ev| ev.starts_with("focus:")));

    {
        let mut st = provider.0.lock().unwrap();
        st.window.controls[2].expanded = Some(false);
        st.effect = PressEffect::NoChange;
    }
    let unconfirmed_step = executor.execute(
        "Local Antigravity",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(unconfirmed_step.outcome, "failed");
    assert_eq!(
        unconfirmed_step.detail,
        "unconfirmed:model_picker_open_readback"
    );
}

#[test]
fn external_popup_dismissal_reopens_on_next_step_and_confirm_reopens_without_sending_return() {
    let provider = Provider::with_target("com.google.antigravity", "Start dictation");
    let trigger_label = "Select model, current: Gemini 4 Carbon High";
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 41,
            role: "AXPopUpButton".into(),
            label: trigger_label.into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );

    let open = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(open.outcome, "executed");
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(true)
    );

    provider.0.lock().unwrap().window.controls[2].expanded = Some(false);
    provider.0.lock().unwrap().events.clear();

    let step_after_dismiss = executor.execute(
        "Local Antigravity",
        "ENC_CC",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-prev".into(),
        },
    );
    assert_eq!(step_after_dismiss.outcome, "executed");
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "activate_window",
            &format!("press:{trigger_label}"),
            "window_key:arrow_up",
        ]
    );

    provider.0.lock().unwrap().window.controls[2].expanded = Some(false);
    provider.0.lock().unwrap().events.clear();

    let confirm_when_closed = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(confirm_when_closed.outcome, "executed");
    assert_eq!(
        confirm_when_closed.detail,
        "antigravity/model-picker-already-closed"
    );
    assert_eq!(provider.events(), vec!["capture:com.google.antigravity"]);
    assert!(!provider.events().contains(&"window_key:return".to_string()));
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(false)
    );

    provider.0.lock().unwrap().window.controls[2].expanded = Some(true);
    provider.0.lock().unwrap().events.clear();
    let confirm_when_open = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(confirm_when_open.outcome, "executed");
    assert_eq!(confirm_when_open.detail, "antigravity/model-picker-confirm");
    assert_eq!(
        provider.events(),
        vec!["capture:com.google.antigravity", "window_key:return"]
    );

    let codex_provider = Provider::codex();
    codex_provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 42,
            role: "AXPopUpButton".into(),
            label: "GPT-5.4 Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let codex_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex_provider.controls(),
    );
    let codex_closed = codex_executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(codex_closed.outcome, "executed");
    assert_eq!(codex_closed.detail, "codex/model-picker-already-closed");
    assert_eq!(codex_provider.events(), vec!["capture:com.openai.codex"]);
    assert!(!codex_provider
        .events()
        .contains(&"window_key:return".to_string()));
}

#[test]
fn search_navigation_commands_send_direct_window_keys_without_pressing_model_picker() {
    let provider = Provider::with_target("com.google.antigravity", "Start dictation");
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 45,
            role: "AXPopUpButton".into(),
            label: "Select model, current: Gemini 4 Carbon High".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    let simulated = SimulatedHostActionExecutor::new();

    for (command, expected_key) in [
        ("search-prev", "window_key:arrow_up"),
        ("search-next", "window_key:arrow_down"),
        ("search-confirm", "window_key:return"),
    ] {
        let action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: command.into(),
        };
        let sim_receipt = simulated.execute("Local Antigravity", "ENC_CW", &action);
        assert_eq!(sim_receipt.outcome, "simulated");
        assert_eq!(sim_receipt.detail, format!("antigravity/{command}"));

        provider.0.lock().unwrap().events.clear();
        let live_receipt = executor.execute("Local Antigravity", "ENC_CW", &action);
        assert_eq!(live_receipt.outcome, "executed");
        assert_eq!(live_receipt.detail, format!("antigravity/{command}"));
        assert_eq!(
            provider.events(),
            vec!["capture:com.google.antigravity", expected_key]
        );
    }
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(false)
    );
}

#[test]
fn codex_modal_focusing_composer_reopens_on_confirm_while_unfocused_composer_steps_and_confirms() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 46,
            role: "AXPopUpButton".into(),
            label: "GPT-5.4 Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );

    let open_receipt = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(open_receipt.outcome, "executed");
    assert!(provider
        .events()
        .contains(&"window_key:control+shift:2e".to_string()));
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(false)
    );

    provider.0.lock().unwrap().events.clear();
    let step_receipt = executor.execute(
        "Local Codex",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(step_receipt.outcome, "executed");
    assert_eq!(
        provider.events(),
        vec!["capture:com.openai.codex", "window_key:arrow_down"]
    );

    provider.0.lock().unwrap().events.clear();
    let confirm_receipt = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(confirm_receipt.outcome, "executed");
    assert_eq!(confirm_receipt.detail, "codex/model-picker-confirm");
    assert_eq!(
        provider.events(),
        vec!["capture:com.openai.codex", "window_key:return"]
    );

    let reopen_receipt = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(reopen_receipt.outcome, "executed");

    {
        let mut st = provider.0.lock().unwrap();
        st.window.controls[1].focused = true;
        st.events.clear();
    }

    let guarded_confirm = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(guarded_confirm.outcome, "executed");
    assert_eq!(guarded_confirm.detail, "codex/model-picker-already-closed");
    assert_eq!(provider.events(), vec!["capture:com.openai.codex"]);
    assert!(!provider.events().contains(&"window_key:return".to_string()));
}

#[test]
fn subagent_picker_opens_steps_and_confirms_across_antigravity_dsh_and_codex() {
    let ag = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = ag.0.lock().unwrap();
        state.window.controls.extend([
            ManagedControl {
                id: 50,
                role: "AXButton".into(),
                label: "Stop subagent".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 51,
                role: "AXPopUpButton".into(),
                label: "1 subagent".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
            ManagedControl {
                id: 52,
                role: "AXPopUpButton".into(),
                label: "2 subagents running".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
        ]);
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                if ctrl.role == "AXPopUpButton" {
                    ctrl.expanded = Some(true);
                }
            }
        });
    }
    let ag_exec =
        LiveHostActionExecutor::with_managed_controls(RecordingOsDriver::new(true), ag.controls());
    let r_open = ag_exec.execute(
        "antigravity",
        "logical-0",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent".into(),
        },
    );
    assert_eq!(r_open.outcome, "executed", "{r_open:?}");
    let r_next = ag_exec.execute(
        "antigravity",
        "logical-14",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent-next".into(),
        },
    );
    assert_eq!(r_next.outcome, "executed", "{r_next:?}");
    let r_confirm = ag_exec.execute(
        "antigravity",
        "logical-15",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent-confirm".into(),
        },
    );
    assert_eq!(r_confirm.outcome, "executed", "{r_confirm:?}");
    let ag_events = ag.events();
    assert!(ag_events.contains(&"press:2 subagents running".to_string()));
    assert!(!ag_events.contains(&"press:Stop subagent".to_string()));
    assert!(ag_events.contains(&"window_key:arrow_down".to_string()));
    assert!(ag_events.contains(&"window_key:return".to_string()));

    let dsh = Provider::dsh();
    {
        let mut state = dsh.0.lock().unwrap();
        state.window.controls.extend([
            ManagedControl {
                id: 60,
                role: "AXButton".into(),
                label: "在侧边栏打开".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 61,
                role: "AXButton".into(),
                label: "3 个子智能体".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ]);
    }
    let dsh_controls = dsh.controls();
    dsh_controls.open_subagent_picker("dsh-desktop").unwrap();
    dsh_controls
        .step_subagent_picker("dsh-desktop", 0x7D)
        .unwrap();
    assert_eq!(
        dsh_controls.confirm_subagent_picker("dsh-desktop").unwrap(),
        ModelPickerConfirmResult::Confirmed
    );
    let dsh_events = dsh.events();
    assert_eq!(
        dsh_events
            .iter()
            .filter(|e| *e == "press:3 个子智能体")
            .count(),
        1,
        "step_subagent_picker must not re-press AXButton while subagent dialog is active: {dsh_events:?}"
    );
    assert!(!dsh_events.contains(&"press:在侧边栏打开".to_string()));
    assert!(dsh_events.contains(&"window_key:arrow_down".to_string()));
    assert!(dsh_events.contains(&"window_key:return".to_string()));

    let codex = Provider::codex();
    let codex_controls = codex.controls();
    let err = codex_controls.open_subagent_picker("codex").unwrap_err();
    assert_eq!(err, "blocked:subagent_picker_unavailable");
    assert!(
        !codex.events().iter().any(|e| e.starts_with("press:")),
        "missing subagent picker must never press unrelated controls"
    );

    let ag_zero = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_zero.0.lock().unwrap();
        state.window.controls.extend([
            ManagedControl {
                id: 70,
                role: "AXCheckBox".into(),
                label: "Toggle Overview Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 71,
                role: "AXButton".into(),
                label: "Improvement Coding Worker Stop subagent".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ]);
    }
    let ag_zero_controls = ag_zero.controls();
    assert_eq!(
        ag_zero_controls
            .open_subagent_picker("antigravity")
            .unwrap_err(),
        "blocked:subagent_picker_unavailable"
    );
    assert!(
        !ag_zero.events().iter().any(|e| e.starts_with("press:")),
        "0-subagent conversation must never toggle Overview panel or press Stop subagent"
    );

    let ag_direct = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_direct.0.lock().unwrap();
        state.window.controls.push(ManagedControl {
            id: 80,
            role: "AXButton".into(),
            label: "Open Subagent: Code Quality Auditor & Release Engineer (DeepCoder)".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }
    let ag_direct_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_direct.controls(),
    );
    let r_direct = ag_direct_exec.execute(
        "antigravity",
        "logical-0",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent".into(),
        },
    );
    assert_eq!(r_direct.outcome, "executed");
    assert_eq!(r_direct.detail, "antigravity/subagent-opened-direct");
    let r_direct_confirm = ag_direct_exec.execute(
        "antigravity",
        "logical-15",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent-confirm".into(),
        },
    );
    assert_eq!(r_direct_confirm.outcome, "executed");
    assert_eq!(
        r_direct_confirm.detail,
        "antigravity/subagent-picker-already-closed"
    );
    assert!(
        !ag_direct
            .events()
            .contains(&"window_key:return".to_string()),
        "direct subagent button must never fire stray Return into composer"
    );

    let dsh_model = Provider::dsh();
    {
        let mut state = dsh_model.0.lock().unwrap();
        state.window.controls.push(ManagedControl {
            id: 90,
            role: "AXPopUpButton".into(),
            label: "选择模型，当前 DeepSeek-V4.1-Flash，推理等级 High".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                ctrl.expanded = Some(true);
            }
        });
    }
    dsh_model
        .controls()
        .open_model_picker("dsh-desktop")
        .unwrap();
    assert!(dsh_model
        .events()
        .contains(&"press:选择模型，当前 DeepSeek-V4.1-Flash，推理等级 High".to_string()));
}

#[test]
fn active_model_picker_stays_active_when_window_title_changes_in_place() {
    let ag_provider = Provider::antigravity();
    {
        let mut state = ag_provider.0.lock().unwrap();
        state.window.identity.title = "Conversation A".into();
        state.window.controls.push(ManagedControl {
            id: 40,
            role: "AXButton".into(),
            label: "Select model".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }
    let ag_controls = ag_provider.controls();
    ag_controls.open_model_picker("antigravity").unwrap();
    ag_provider.0.lock().unwrap().window.identity.title = "Conversation B".into();
    ag_controls.step_model_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        ag_controls.confirm_model_picker("antigravity"),
        Ok(ModelPickerConfirmResult::Confirmed)
    );
    let ag_events = ag_provider.events();
    assert_eq!(
        ag_events
            .iter()
            .filter(|e| *e == "press:Select model")
            .count(),
        1,
        "in-place title drift must not re-open an already active Antigravity model picker: {ag_events:?}"
    );
    assert!(ag_events.contains(&"window_key:arrow_down".to_string()));
    assert!(ag_events.contains(&"window_key:return".to_string()));

    ag_controls.open_model_picker("antigravity").unwrap();
    ag_provider.0.lock().unwrap().window.identity.window_id = 2;
    ag_controls.step_model_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        ag_provider
            .events()
            .iter()
            .filter(|e| *e == "press:Select model")
            .count(),
        3,
        "switching to a different window container must not inherit the prior active picker target"
    );

    let codex_provider = Provider::codex();
    {
        let mut state = codex_provider.0.lock().unwrap();
        state.window.identity.title = "Thread A".into();
        state.window.controls.push(ManagedControl {
            id: 41,
            role: "AXPopUpButton".into(),
            label: "GPT-5".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    }
    let codex_controls = codex_provider.controls();
    codex_controls.open_model_picker("codex").unwrap();
    codex_provider.0.lock().unwrap().window.identity.title = "Thread B".into();
    codex_controls.step_model_picker("codex", 0x7D).unwrap();
    assert_eq!(
        codex_controls.confirm_model_picker("codex"),
        Ok(ModelPickerConfirmResult::Confirmed),
        "in-place title drift must keep an active Codex model picker confirmable"
    );
    let codex_events = codex_provider.events();
    assert_eq!(
        codex_events
            .iter()
            .filter(|e| *e == "window_key:control+shift:2e")
            .count(),
        1,
        "in-place title drift must not re-send Ctrl+Shift+M on an active Codex picker: {codex_events:?}"
    );
    assert!(codex_events.contains(&"window_key:arrow_down".to_string()));
    assert!(codex_events.contains(&"window_key:return".to_string()));
}

#[test]
fn send_model_picker_effort_key_preserves_active_trigger_cache_without_capture_window_identity() {
    struct State {
        window: ManagedWindow,
        cache_valid: bool,
        full_captures: usize,
        identity_captures: usize,
        trigger_probes: usize,
        keys: Vec<u16>,
    }
    #[derive(Clone)]
    struct CacheSensitiveProvider(std::sync::Arc<std::sync::Mutex<State>>);
    impl ManagedAxProvider for CacheSensitiveProvider {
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
            st.full_captures += 1;
            st.cache_valid = true;
            Ok(st.window.clone())
        }
        fn capture_window_identity(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindowIdentity, String> {
            let mut st = self.0.lock().unwrap();
            st.identity_captures += 1;
            // Mirrors NativeAxProvider::register_captured_window clearing elements/control_paths.
            st.cache_valid = false;
            Ok(st.window.identity.clone())
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let mut st = self.0.lock().unwrap();
            st.cache_valid = true;
            Ok(Some((st.window.clone(), 1)))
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
            if !st.cache_valid {
                return Ok(None);
            }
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
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            self.0
                .lock()
                .unwrap()
                .window
                .controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if let Some(c) = st.window.controls.iter_mut().find(|c| c.id == control) {
                c.expanded = Some(true);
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
            bundle_id: "com.google.antigravity".into(),
            pid: 7101,
            window_id: 9,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: "Ask anything".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 42,
                role: "AXPopUpButton".into(),
                label: "Select model: Gemini 2.5 Pro".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
        ],
    };
    let provider = CacheSensitiveProvider(std::sync::Arc::new(std::sync::Mutex::new(State {
        window,
        cache_valid: false,
        full_captures: 0,
        identity_captures: 0,
        trigger_probes: 0,
        keys: Vec::new(),
    })));
    let controls = ManagedAxControls::new(provider.clone());

    controls.open_model_picker("antigravity").unwrap();
    controls.send_model_picker_key("antigravity", 0x7C).unwrap();
    controls.step_model_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        controls.confirm_model_picker("antigravity").unwrap(),
        ModelPickerConfirmResult::Confirmed
    );

    let st = provider.0.lock().unwrap();
    assert_eq!(st.full_captures, 0, "must never fall back to full capture");
    assert_eq!(
        st.identity_captures, 0,
        "effort key must not invoke destructive capture_window_identity while picker is open"
    );
    assert_eq!(
        st.trigger_probes, 3,
        "effort key, step, and confirm must all use O(1) trigger probe"
    );
    assert_eq!(st.keys, vec![0x7C, 0x7D, 0x24]);
}
