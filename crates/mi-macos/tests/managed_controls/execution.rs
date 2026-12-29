use super::*;

#[test]
fn live_executor_reports_confirmed_toggle_and_explicit_failure() {
    let provider = Provider::dsh();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    let action = ResolvedHostAction::AgentCommand {
        adapter: "dsh-desktop".into(),
        command: "toggle-dictation".into(),
    };
    let receipt = executor.execute("test", "button", &action);
    assert_eq!(receipt.outcome, "executed");
    assert_eq!(receipt.detail, "dictation_started");
    provider.0.lock().unwrap().effect = PressEffect::NoChange;
    let receipt = executor.execute("test", "button", &action);
    assert_eq!(receipt.outcome, "failed");
    assert_eq!(receipt.detail, "unconfirmed:dictation_readback");
    provider.0.lock().unwrap().window.controls.clear();
    assert_eq!(
        executor.execute("test", "button", &action).outcome,
        "blocked"
    );
}

#[test]
fn live_executor_blocks_unknown_native_and_untrusted_adapters_before_actions() {
    for (adapter, trusted) in [("unknown", true), ("rex", true), ("dsh-desktop", false)] {
        let provider = Provider::dsh();
        let executor = LiveHostActionExecutor::with_managed_controls(
            RecordingOsDriver::new(trusted),
            provider.controls(),
        );
        let receipt = executor.execute(
            "test",
            "button",
            &ResolvedHostAction::AgentCommand {
                adapter: adapter.into(),
                command: "toggle-dictation".into(),
            },
        );
        assert_eq!(receipt.outcome, "blocked");
        assert!(provider.events().is_empty());
    }
}

#[test]
fn live_executor_uses_targeted_paths_for_submit_and_ordinary_shortcuts() {
    let provider = Provider::dsh();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    for command in ["submit", "new-chat", "search", "terminal"] {
        let receipt = executor.execute(
            "test",
            "button",
            &ResolvedHostAction::AgentCommand {
                adapter: "dsh-desktop".into(),
                command: command.into(),
            },
        );
        assert_eq!(receipt.outcome, "executed", "{command}: {}", receipt.detail);
    }
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.as_str() == "targeted_shortcut")
            .count(),
        3
    );
}

#[test]
fn shortcut_and_paste_action_types_never_use_global_input_for_managed_targets() {
    for (bundle, adapter) in [
        ("com.google.antigravity", "antigravity"),
        ("com.deepseek.dsh", "dsh-desktop"),
    ] {
        let provider = Provider::dsh();
        provider.0.lock().unwrap().window.identity.bundle_id = bundle.into();
        let driver = RecordingOsDriver::new(true);
        let executor =
            LiveHostActionExecutor::with_managed_controls(driver.clone(), provider.controls());
        let action = ResolvedHostAction::Shortcut {
            key: "k".into(),
            key_code: 0x28,
            modifiers: vec!["command".into()],
            target_bundle_id: Some(bundle.into()),
        };
        assert_eq!(executor.execute("test", "key", &action).outcome, "executed");
        for (target_bundle_id, adapter, submit) in [
            (Some(bundle.into()), None, false),
            (Some(bundle.into()), Some(adapter.into()), true),
            (None, Some(adapter.into()), false),
        ] {
            let action = ResolvedHostAction::PasteText {
                text: "test\r\n".into(),
                target_bundle_id,
                adapter,
                no_newline: true,
                submit,
            };
            let receipt = executor.execute("test", "key", &action);
            assert_eq!(receipt.outcome, "executed", "{}", receipt.detail);
            assert_eq!(receipt.text_byte_len, Some(4));
        }
        assert_eq!(
            driver.events(),
            vec![RecordedOsEvent::CheckAccessibilityTrusted; 4]
        );
        let events = provider.events();
        assert_eq!(
            events
                .iter()
                .filter(|e| e.as_str() == "targeted_shortcut")
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e.as_str() == "insert:test")
                .count(),
            3
        );
        assert_eq!(events.iter().filter(|e| e.as_str() == "submit").count(), 1);
        assert!(events
            .iter()
            .filter(|e| e.starts_with("capture:"))
            .all(|e| e == &format!("capture:{bundle}")));
    }
}

#[test]
fn conflicting_paste_target_and_adapter_do_not_touch_either_app() {
    let provider = Provider::dsh();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    for (target, adapter) in [
        ("com.google.antigravity", "dsh-desktop"),
        ("com.apple.TextEdit", "dsh-desktop"),
    ] {
        let receipt = executor.execute(
            "test",
            "key",
            &ResolvedHostAction::PasteText {
                text: "test".into(),
                target_bundle_id: Some(target.into()),
                adapter: Some(adapter.into()),
                no_newline: true,
                submit: false,
            },
        );
        assert_eq!(receipt.outcome, "blocked");
        assert_eq!(receipt.detail, "blocked:managed_target_mismatch");
    }
    assert!(provider.events().is_empty());
}

#[test]
fn codex_targeted_scroll_without_ax_scroll_area_succeeds_and_rejects_sidebar() {
    let provider = Provider::codex();
    let controls = provider.controls();

    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: -4,
            jump_to_bottom: false,
            sidebar: false,
        })
        .unwrap();

    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: 4,
            jump_to_bottom: false,
            sidebar: false,
        })
        .unwrap();

    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: 120,
            jump_to_bottom: true,
            sidebar: false,
        })
        .unwrap();

    let err = controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: 4,
            jump_to_bottom: false,
            sidebar: true,
        })
        .unwrap_err();
    assert_eq!(
        err,
        "blocked:target_scrollbar_or_bottom_control_unavailable"
    );
}

#[test]
fn executor_skips_open_application_when_target_already_frontmost() {
    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.apple.TextEdit".into()));
    let executor = LiveHostActionExecutor::new(driver.clone());

    let shortcut_receipt = executor.execute(
        "General",
        "K01",
        &ResolvedHostAction::Shortcut {
            key_code: 0x08,
            modifiers: vec!["command".into()],
            target_bundle_id: Some("com.apple.TextEdit".into()),
            key: "C".into(),
        },
    );
    assert_eq!(shortcut_receipt.outcome, "executed", "{shortcut_receipt:?}");

    let paste_receipt = executor.execute(
        "General",
        "K02",
        &ResolvedHostAction::PasteText {
            text: "hello".into(),
            target_bundle_id: Some("com.apple.TextEdit".into()),
            adapter: None,
            no_newline: false,
            submit: false,
        },
    );
    assert_eq!(paste_receipt.outcome, "executed", "{paste_receipt:?}");
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "already-frontmost Shortcut/PasteText must skip open_application: {:?}",
        driver.events()
    );

    // OpenApp always calls open_application even when frontmost (e.g. to reopen closed window).
    let open_receipt = executor.execute(
        "General",
        "K03",
        &ResolvedHostAction::OpenApp {
            bundle_id: "com.apple.TextEdit".into(),
        },
    );
    assert_eq!(open_receipt.outcome, "executed", "{open_receipt:?}");
    assert!(driver.events().contains(&RecordedOsEvent::OpenApplication(
        "com.apple.TextEdit".into()
    )));

    // Different frontmost app -> Shortcut MUST call open_application.
    let other_driver = RecordingOsDriver::new(true);
    other_driver.set_frontmost_bundle_id(Some("com.apple.Safari".into()));
    let other_exec = LiveHostActionExecutor::new(other_driver.clone());
    let switched = other_exec.execute(
        "General",
        "K01",
        &ResolvedHostAction::Shortcut {
            key_code: 0x08,
            modifiers: vec!["command".into()],
            target_bundle_id: Some("com.apple.TextEdit".into()),
            key: "C".into(),
        },
    );
    assert_eq!(switched.outcome, "executed", "{switched:?}");
    assert!(other_driver
        .events()
        .contains(&RecordedOsEvent::OpenApplication(
            "com.apple.TextEdit".into()
        )));
}

#[test]
fn executor_legacy_agent_commands_skip_open_application_when_frontmost() {
    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.openai.atlas".into()));
    let executor = LiveHostActionExecutor::new(driver.clone());

    let submit_receipt = executor.execute(
        "ChatGPT",
        "K01",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "submit".into(),
        },
    );
    assert_eq!(submit_receipt.outcome, "executed", "{submit_receipt:?}");

    let insert_receipt = executor.execute(
        "ChatGPT",
        "K02",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "prompt:hello".into(),
        },
    );
    assert_eq!(insert_receipt.outcome, "executed", "{insert_receipt:?}");

    let shortcut_receipt = executor.execute(
        "ChatGPT",
        "K03",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "new-chat".into(),
        },
    );
    assert_eq!(shortcut_receipt.outcome, "executed", "{shortcut_receipt:?}");

    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "frontmost legacy agent submit/insert/shortcut must skip open_application: {:?}",
        driver.events()
    );

    // Non-frontmost app must still call open_application.
    let other_driver = RecordingOsDriver::new(true);
    other_driver.set_frontmost_bundle_id(Some("com.apple.Safari".into()));
    let other_exec = LiveHostActionExecutor::new(other_driver.clone());
    let switched = other_exec.execute(
        "ChatGPT",
        "K01",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "submit".into(),
        },
    );
    assert_eq!(switched.outcome, "executed", "{switched:?}");
    assert!(other_driver
        .events()
        .contains(&RecordedOsEvent::OpenApplication("com.openai.atlas".into())));
}
