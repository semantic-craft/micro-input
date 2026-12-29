use super::*;

#[test]
fn antigravity_archive_conversation_handles_success_running_and_unsupported_adapter() {
    let provider = SidebarAndArchiveProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    assert_eq!(controls.archive_conversation("antigravity"), Ok(()));
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec![
            "capture_full_window:com.google.antigravity",
            "archive_conversation",
        ]
    );

    provider.0.lock().unwrap().archive_result =
        Some(Err(blocked("conversation_running_cannot_archive")));
    assert_eq!(
        controls.archive_conversation("antigravity"),
        Err(blocked("conversation_running_cannot_archive"))
    );

    assert_eq!(
        controls.archive_conversation("codex"),
        Err(blocked("unsupported_agent_adapter"))
    );
    assert_eq!(
        controls.archive_conversation("dsh-desktop"),
        Err(blocked("unsupported_agent_adapter"))
    );
}

#[test]
fn antigravity_sidebar_scroll_routes_to_step_sidebar_conversation() {
    let provider = SidebarAndArchiveProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    let up_req = mi_macos::executor::parse_dial_scroll_command("antigravity", "sidebar-scroll-up")
        .expect("sidebar-scroll-up request");
    let down_req =
        mi_macos::executor::parse_dial_scroll_command("antigravity", "sidebar-scroll-down")
            .expect("sidebar-scroll-down request");

    assert_eq!(controls.scroll(&up_req), Ok(()));
    assert_eq!(controls.scroll(&down_req), Ok(()));
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec![
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Previous",
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Next",
        ]
    );

    provider.0.lock().unwrap().events.clear();
    let main_req = mi_macos::executor::parse_dial_scroll_command("antigravity", "scroll-up")
        .expect("scroll-up request");
    assert_eq!(controls.scroll(&main_req), Ok(()));
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec!["capture:com.google.antigravity", "scroll"]
    );
}

#[test]
fn live_executor_dispatches_archive_conversation_and_surfaces_managed_errors() {
    let provider = SidebarAndArchiveProvider::default();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20)),
    );
    let action = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "archive-conversation".into(),
    };
    let ok = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(ok.outcome, "executed");

    provider.0.lock().unwrap().archive_result =
        Some(Err(blocked("conversation_running_cannot_archive")));
    let running = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(running.outcome, "blocked");
    assert_eq!(
        running.detail,
        "blocked:conversation_running_cannot_archive"
    );

    provider.0.lock().unwrap().archive_result =
        Some(Err("unconfirmed:archive_conversation_readback".into()));
    let unconfirmed = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(unconfirmed.outcome, "failed");
    assert_eq!(
        unconfirmed.detail,
        "unconfirmed:archive_conversation_readback"
    );

    let untrusted = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(false),
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20)),
    );
    let blocked_perm = untrusted.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_perm.outcome, "blocked");
    assert_eq!(blocked_perm.detail, "accessibility_untrusted");
}

#[test]
fn antigravity_active_conversation_id_reads_trimmed_uuid_and_rejects_empty_or_unsupported() {
    let provider = SidebarAndArchiveProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    provider.0.lock().unwrap().active_cid_result =
        Some(Ok("  2a74c36b-2003-4686-aa90-8d2b1c138820 \n ".into()));
    assert_eq!(
        controls.active_conversation_id("antigravity"),
        Ok("2a74c36b-2003-4686-aa90-8d2b1c138820".into())
    );
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec![
            "capture_window_identity:com.google.antigravity",
            "active_conversation_id",
        ]
    );

    for empty in ["", "   \t\n "] {
        provider.0.lock().unwrap().active_cid_result = Some(Ok(empty.into()));
        assert_eq!(
            controls.active_conversation_id("antigravity"),
            Err(blocked("no_active_conversation"))
        );
    }

    provider.0.lock().unwrap().active_cid_result = Some(Err(blocked("no_active_conversation")));
    assert_eq!(
        controls.active_conversation_id("antigravity"),
        Err(blocked("no_active_conversation"))
    );

    for unsupported in ["codex", "dsh-desktop", "cursor"] {
        assert_eq!(
            controls.active_conversation_id(unsupported),
            Err(blocked("unsupported_agent_adapter"))
        );
    }
}

#[test]
fn live_executor_copy_conversation_id_writes_bare_uuid_without_restoring_and_preserves_clipboard_on_errors(
) {
    use mi_macos::executor::{ClipboardItemSnapshot, RecordedOsEvent, RecordingOsDriver};

    let seed_item = |text: &str| {
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())],
        }]
    };
    let clipboard_text = |driver: &RecordingOsDriver| -> String {
        let snap = driver.current_clipboard();
        String::from_utf8(snap.items[0].types_and_bytes[0].1.clone()).unwrap()
    };

    let action = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "copy-conversation-id".into(),
    };

    let driver = RecordingOsDriver::new(true);
    driver.seed_clipboard(seed_item("prior-clipboard-content"), 10);
    driver.set_active_conversation_id_result(Some(Ok(
        " 44056ef1-e4cf-4089-9ceb-8ed6d5ec54af \n".into()
    )));
    let executor = LiveHostActionExecutor::new(driver.clone());
    let ok = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(ok.outcome, "executed");
    assert_eq!(ok.detail, "antigravity/copy-conversation-id");
    assert_eq!(
        clipboard_text(&driver),
        "44056ef1-e4cf-4089-9ceb-8ed6d5ec54af"
    );
    assert_eq!(
        driver.events(),
        vec![
            RecordedOsEvent::CheckAccessibilityTrusted,
            RecordedOsEvent::CopyConversationId("antigravity".into()),
            RecordedOsEvent::WriteClipboardPlainText("44056ef1-e4cf-4089-9ceb-8ed6d5ec54af".into()),
        ]
    );

    let driver_no_conv = RecordingOsDriver::new(true);
    driver_no_conv.seed_clipboard(seed_item("must-stay-untouched"), 20);
    driver_no_conv.set_active_conversation_id_result(Some(Err(blocked("no_active_conversation"))));
    let exec_no_conv = LiveHostActionExecutor::new(driver_no_conv.clone());
    let blocked_no_conv = exec_no_conv.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_no_conv.outcome, "blocked");
    assert_eq!(blocked_no_conv.detail, "blocked:no_active_conversation");
    assert_eq!(clipboard_text(&driver_no_conv), "must-stay-untouched");
    assert_eq!(driver_no_conv.current_clipboard().change_count, 20);

    let driver_blank = RecordingOsDriver::new(true);
    driver_blank.seed_clipboard(seed_item("still-untouched"), 21);
    driver_blank.set_active_conversation_id_result(Some(Ok("   \n ".into())));
    let exec_blank = LiveHostActionExecutor::new(driver_blank.clone());
    let blocked_blank = exec_blank.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_blank.outcome, "blocked");
    assert_eq!(blocked_blank.detail, "blocked:no_active_conversation");
    assert_eq!(clipboard_text(&driver_blank), "still-untouched");
    assert_eq!(driver_blank.current_clipboard().change_count, 21);

    let driver_untrusted = RecordingOsDriver::new(false);
    driver_untrusted.seed_clipboard(seed_item("untrusted-untouched"), 30);
    let exec_untrusted = LiveHostActionExecutor::new(driver_untrusted.clone());
    let blocked_perm = exec_untrusted.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_perm.outcome, "blocked");
    assert_eq!(blocked_perm.detail, "accessibility_untrusted");
    assert_eq!(clipboard_text(&driver_untrusted), "untrusted-untouched");
    assert_eq!(driver_untrusted.current_clipboard().change_count, 30);

    let driver_write_err = RecordingOsDriver::new(true);
    driver_write_err.seed_clipboard(seed_item("before-write-failure"), 40);
    driver_write_err
        .set_active_conversation_id_result(Some(Ok("44056ef1-e4cf-4089-9ceb-8ed6d5ec54af".into())));
    driver_write_err.set_clipboard_write_error(Some("clipboard_write_failed".into()));
    let exec_write_err = LiveHostActionExecutor::new(driver_write_err.clone());
    let failed = exec_write_err.execute("Antigravity", "AG07", &action);
    assert_eq!(failed.outcome, "failed");
    assert_eq!(failed.detail, "clipboard_write_failed");
    assert_eq!(clipboard_text(&driver_write_err), "before-write-failure");
    assert_eq!(driver_write_err.current_clipboard().change_count, 40);
}

#[test]
fn new_conversation_in_project_prefers_web_title_then_first_visible_or_targeted_cmd_n() {
    for (title, expected) in [
        (
            "Chat - responsay-macos - Antigravity",
            "press:New Conversation in Workspace",
        ),
        ("micro-input - Antigravity", "press:在项目中新建对话"),
        ("Other - Antigravity", "press:New Conversation in Project"),
        ("", "press:在项目中新建对话"),
    ] {
        let provider = Provider::antigravity();
        {
            let mut state = provider.0.lock().unwrap();
            state.window.identity.title = "micro-input - Antigravity".into();
            for (idx, (role, label)) in [
                ("AXWebArea", title),
                ("AXButton", "agent-fleet"),
                ("AXPopUpButton", "Project options"),
                ("AXLink", "New Conversation in Project"),
                ("AXButton", "responsay-macos"),
                ("AXLink", "New Conversation in Workspace"),
                ("AXButton", "micro-input"),
                ("AXButton", "项目选项"),
                ("AXButton", "在项目中新建对话"),
            ]
            .into_iter()
            .enumerate()
            {
                state.window.controls.push(ManagedControl {
                    id: idx as u64 + 10,
                    role: role.into(),
                    label: label.into(),
                    enabled: true,
                    pressable: true,
                    focused: false,
                    editable: false,
                    expanded: None,
                });
            }
        }
        let driver = RecordingOsDriver::new(true);
        let executor =
            LiveHostActionExecutor::with_managed_controls(driver.clone(), provider.controls());
        let action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "new-conversation-in-project".into(),
        };
        let receipt = executor.execute("test", "button", &action);
        assert_eq!(receipt.outcome, "executed", "{receipt:?}");
        assert_eq!(
            provider.events(),
            ["capture:com.google.antigravity", expected]
        );
        assert_eq!(
            driver.events(),
            [
                RecordedOsEvent::CheckAccessibilityTrusted,
                RecordedOsEvent::OpenApplication("com.google.antigravity".into())
            ]
        );
        if title == "micro-input - Antigravity" {
            for (enabled, pressable) in [(false, true), (true, false)] {
                {
                    let mut state = provider.0.lock().unwrap();
                    let active = state.window.controls.last_mut().unwrap();
                    active.enabled = enabled;
                    active.pressable = pressable;
                }
                assert!(executor.execute("test", "button", &action).succeeded());
                assert_eq!(provider.events().last().unwrap(), "targeted_shortcut");
            }
        }
        provider.0.lock().unwrap().window.controls.truncate(2);
        assert!(executor.execute("test", "button", &action).succeeded());
        assert_eq!(provider.events().last().unwrap(), "targeted_shortcut");
        assert_eq!(
            provider.0.lock().unwrap().last_shortcut,
            Some((0x2D, vec!["command".into()]))
        );
        driver.set_accessibility_trusted(false);
        let before = provider.events();
        assert_eq!(
            executor.execute("test", "button", &action).detail,
            "accessibility_untrusted"
        );
        assert_eq!(provider.events(), before);
    }
}

#[test]
fn managed_controls_active_codex_deeplink_preserves_focus_and_validates_output() {
    #[derive(Default)]
    struct CodexDeeplinkState {
        captures: Vec<(String, WindowActivationPolicy)>,
        result: Option<Result<String, String>>,
    }

    #[derive(Clone, Default)]
    struct CodexDeeplinkProvider(Arc<Mutex<CodexDeeplinkState>>);

    impl ManagedAxProvider for CodexDeeplinkProvider {
        fn capture(
            &mut self,
            bundle_id: &str,
            _: CaptureScope,
            activation: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            self.0
                .lock()
                .unwrap()
                .captures
                .push((bundle_id.to_string(), activation));
            Ok(ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: bundle_id.to_string(),
                    pid: 4242,
                    window_id: 9,
                    scope_id: 0,
                    title: "Codex Thread".into(),
                },
                controls: vec![],
            })
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(ManagedWindow {
                identity: target.clone(),
                controls: vec![],
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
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
        fn active_codex_deeplink(
            &mut self,
            target: &ManagedWindowIdentity,
        ) -> Result<String, String> {
            assert_eq!(target.bundle_id, "com.openai.codex");
            self.0
                .lock()
                .unwrap()
                .result
                .clone()
                .unwrap_or_else(|| Err(blocked("no_active_conversation")))
        }
    }

    let provider = CodexDeeplinkProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    provider.0.lock().unwrap().result = Some(Ok(
        "  codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0 \n ".into(),
    ));
    assert_eq!(
        controls.active_codex_deeplink(),
        Ok("codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0".into())
    );
    assert_eq!(
        provider.0.lock().unwrap().captures,
        vec![(
            "com.openai.codex".into(),
            WindowActivationPolicy::PreserveFocus
        )]
    );

    for blank in ["", "   \n\t "] {
        provider.0.lock().unwrap().result = Some(Ok(blank.into()));
        assert_eq!(
            controls.active_codex_deeplink(),
            Err(blocked("no_active_conversation"))
        );
    }

    provider.0.lock().unwrap().result = Some(Err(blocked("codex_thread_ambiguous")));
    assert_eq!(
        controls.active_codex_deeplink(),
        Err(blocked("codex_thread_ambiguous"))
    );

    // Provider that does not override active_codex_deeplink falls back to unsupported_agent_adapter.
    let default_provider = SidebarAndArchiveProvider::default();
    let default_controls =
        ManagedAxControls::with_readback_timeout(default_provider, Duration::from_millis(20));
    assert_eq!(
        default_controls.active_codex_deeplink(),
        Err(blocked("unsupported_agent_adapter"))
    );
}

#[test]
fn live_executor_codex_copy_deeplink_writes_clipboard_without_restoring_and_preserves_on_errors() {
    use mi_macos::executor::{
        ClipboardItemSnapshot, RecordedOsEvent, RecordingOsDriver, SimulatedHostActionExecutor,
    };

    let seed_item = |text: &str| {
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())],
        }]
    };
    let clipboard_text = |driver: &RecordingOsDriver| -> String {
        let snap = driver.current_clipboard();
        String::from_utf8(snap.items[0].types_and_bytes[0].1.clone()).unwrap()
    };

    let action = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "copy-deeplink".into(),
    };

    let sim = SimulatedHostActionExecutor::new().execute("Codex", "AG07", &action);
    assert_eq!(sim.outcome, "simulated");
    assert_eq!(sim.detail, "codex/copy-deeplink");

    let driver = RecordingOsDriver::new(true);
    driver.seed_clipboard(seed_item("prior-clipboard"), 10);
    driver.set_active_codex_deeplink_result(Some(Ok(
        " codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0?hostId=remote-ssh%3Adevbox \n"
            .into(),
    )));
    let executor = LiveHostActionExecutor::new(driver.clone());
    let ok = executor.execute("Codex", "AG07", &action);
    assert_eq!(ok.outcome, "executed");
    assert_eq!(ok.detail, "codex/copy-deeplink");
    assert_eq!(
        clipboard_text(&driver),
        "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0?hostId=remote-ssh%3Adevbox"
    );
    assert_eq!(
        driver.events(),
        vec![
            RecordedOsEvent::CheckAccessibilityTrusted,
            RecordedOsEvent::CopyCodexDeeplink,
            RecordedOsEvent::WriteClipboardPlainText(
                "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0?hostId=remote-ssh%3Adevbox"
                    .into()
            ),
        ]
    );
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "codex/copy-deeplink must never activate Codex"
    );

    for (err_code, expected_outcome) in [
        ("blocked:no_active_conversation", "blocked"),
        ("blocked:codex_thread_ambiguous", "blocked"),
        ("blocked:codex_resume_error", "blocked"),
    ] {
        let err_driver = RecordingOsDriver::new(true);
        err_driver.seed_clipboard(seed_item("untouched-clipboard"), 20);
        err_driver.set_active_codex_deeplink_result(Some(Err(err_code.into())));
        let exec = LiveHostActionExecutor::new(err_driver.clone());
        let receipt = exec.execute("Codex", "AG07", &action);
        assert_eq!(receipt.outcome, expected_outcome);
        assert_eq!(receipt.detail, err_code);
        assert_eq!(clipboard_text(&err_driver), "untouched-clipboard");
        assert_eq!(err_driver.current_clipboard().change_count, 20);
    }

    let untrusted = RecordingOsDriver::new(false);
    untrusted.seed_clipboard(seed_item("untrusted-stay"), 30);
    let exec_untrusted = LiveHostActionExecutor::new(untrusted.clone());
    let blocked_perm = exec_untrusted.execute("Codex", "AG07", &action);
    assert_eq!(blocked_perm.outcome, "blocked");
    assert_eq!(blocked_perm.detail, "accessibility_untrusted");
    assert_eq!(clipboard_text(&untrusted), "untrusted-stay");
    assert_eq!(untrusted.current_clipboard().change_count, 30);

    let write_err = RecordingOsDriver::new(true);
    write_err.seed_clipboard(seed_item("before-write-fail"), 40);
    write_err.set_active_codex_deeplink_result(Some(Ok(
        "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0".into(),
    )));
    write_err.set_clipboard_write_error(Some("clipboard_write_failed".into()));
    let exec_write_err = LiveHostActionExecutor::new(write_err.clone());
    let failed = exec_write_err.execute("Codex", "AG07", &action);
    assert_eq!(failed.outcome, "failed");
    assert_eq!(failed.detail, "clipboard_write_failed");
    assert_eq!(clipboard_text(&write_err), "before-write-fail");
    assert_eq!(write_err.current_clipboard().change_count, 40);
}

#[test]
fn live_executor_host_insert_codex_deeplink_pastes_without_enter_restores_clipboard_and_never_activates_codex(
) {
    use mi_macos::executor::{
        ClipboardItemSnapshot, RecordedOsEvent, RecordingOsDriver, SimulatedHostActionExecutor,
    };

    let seed_item = |text: &str| {
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())],
        }]
    };
    let clipboard_text = |driver: &RecordingOsDriver| -> String {
        let snap = driver.current_clipboard();
        String::from_utf8(snap.items[0].types_and_bytes[0].1.clone()).unwrap()
    };

    let action = ResolvedHostAction::AgentCommand {
        adapter: "host".into(),
        command: "insert-codex-deeplink".into(),
    };
    let deeplink = "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0";

    let sim = SimulatedHostActionExecutor::new().execute("Antigravity", "K08", &action);
    assert_eq!(sim.outcome, "simulated");
    assert_eq!(sim.target, "host");
    assert_eq!(sim.detail, "host/insert-codex-deeplink");

    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.google.antigravity".into()));
    driver.seed_clipboard(seed_item("my-copied-code-snippet"), 10);
    driver.set_active_codex_deeplink_result(Some(Ok(deeplink.into())));
    let executor = LiveHostActionExecutor::new(driver.clone());
    let ok = executor.execute("Antigravity", "K08", &action);
    assert_eq!(ok.outcome, "executed");
    assert_eq!(ok.action_type, "agent_command");
    assert_eq!(ok.target, "host");
    assert_eq!(ok.detail, "host/insert-codex-deeplink");
    assert_eq!(ok.text_byte_len, Some(deeplink.len()));
    assert_eq!(clipboard_text(&driver), "my-copied-code-snippet");
    assert_eq!(
        driver.events(),
        vec![
            RecordedOsEvent::CheckAccessibilityTrusted,
            RecordedOsEvent::CopyCodexDeeplink,
            RecordedOsEvent::SnapshotClipboard {
                max_bytes: 4_194_304,
            },
            RecordedOsEvent::WriteClipboardPlainText(deeplink.into()),
            RecordedOsEvent::PostKeyShortcut {
                key_code: 9,
                modifiers: vec!["command".into()],
                key_down: true,
            },
            RecordedOsEvent::PostKeyShortcut {
                key_code: 9,
                modifiers: vec!["command".into()],
                key_down: false,
            },
            RecordedOsEvent::RestoreClipboard {
                expected_change_count: 11,
                restored: true,
            },
        ]
    );
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "host/insert-codex-deeplink must never activate Codex or switch windows"
    );
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::PostKeyShortcut { key_code: 36, .. })),
        "host/insert-codex-deeplink must never press Return"
    );

    // Resolution failure leaves clipboard and keyboard completely untouched
    let err_driver = RecordingOsDriver::new(true);
    err_driver.seed_clipboard(seed_item("preserve-on-resolve-error"), 25);
    err_driver.set_active_codex_deeplink_result(Some(Err("blocked:codex_thread_ambiguous".into())));
    let exec_err = LiveHostActionExecutor::new(err_driver.clone());
    let blocked_res = exec_err.execute("Cursor", "K08", &action);
    assert_eq!(blocked_res.outcome, "blocked");
    assert_eq!(blocked_res.detail, "blocked:codex_thread_ambiguous");
    assert_eq!(clipboard_text(&err_driver), "preserve-on-resolve-error");
    assert_eq!(err_driver.current_clipboard().change_count, 25);
    assert!(
        !err_driver.events().iter().any(|e| matches!(
            e,
            RecordedOsEvent::PostKeyShortcut { .. }
                | RecordedOsEvent::SnapshotClipboard { .. }
                | RecordedOsEvent::WriteClipboardPlainText(_)
                | RecordedOsEvent::OpenApplication(_)
        )),
        "resolution failure must emit zero clipboard/key/activation side effects"
    );

    // Accessibility untrusted blocks before resolving or touching clipboard
    let untrusted = RecordingOsDriver::new(false);
    untrusted.seed_clipboard(seed_item("untrusted-preserve"), 35);
    let exec_untrusted = LiveHostActionExecutor::new(untrusted.clone());
    let denied = exec_untrusted.execute("其他软件", "K08", &action);
    assert_eq!(denied.outcome, "blocked");
    assert_eq!(denied.detail, "accessibility_untrusted");
    assert_eq!(clipboard_text(&untrusted), "untrusted-preserve");
    assert_eq!(untrusted.current_clipboard().change_count, 35);
    assert_eq!(
        untrusted.events(),
        vec![RecordedOsEvent::CheckAccessibilityTrusted]
    );
}
