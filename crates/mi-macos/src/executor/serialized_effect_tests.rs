use super::*;
use std::fs;

#[test]
fn codex_managed_controls_do_not_redirect_official_shortcuts_through_the_composer() {
    assert!(is_managed_adapter("codex"));
    assert!(!is_composer_shortcut_adapter("codex"));
    assert!(is_composer_shortcut_adapter("antigravity"));
    assert!(is_composer_shortcut_adapter("dsh-desktop"));
    let driver = RecordingOsDriver::new(true);
    let executor = LiveHostActionExecutor::new(driver.clone());
    let receipt = executor.execute(
        "test",
        "button",
        &ResolvedHostAction::Shortcut {
            key: "terminal".into(),
            key_code: 0x11,
            modifiers: vec!["command".into()],
            target_bundle_id: Some("com.openai.codex".into()),
        },
    );
    assert_eq!(receipt.outcome, "executed");
    assert!(driver.events().iter().any(|event| matches!(
        event,
        RecordedOsEvent::PostKeyShortcut {
            key_code: 0x11,
            key_down: true,
            ..
        }
    )));
    assert!(!driver
        .events()
        .iter()
        .any(|event| matches!(event, RecordedOsEvent::FocusAgentInput(_))));
}

#[test]
fn with_serialized_host_effect_enforces_lock_admission_and_unconfirmed_apple_fn_gate() {
    let driver = RecordingOsDriver::new(true);
    let executor = Arc::new(LiveHostActionExecutor::new(driver.clone()));

    assert_eq!(
        executor.with_serialized_host_effect(|| false, |_| Ok(())),
        Err("blocked:session_navigation_retired".to_string())
    );

    let held_input = HeldInputId {
        session_id: 1,
        binding_id: "AG00".into(),
    };
    let press_receipt = executor
        .handle_apple_fn_press(&held_input, "prof", "frontmost-editor")
        .unwrap();
    assert_eq!(press_receipt.outcome, "executed");
    driver.set_accessibility_trusted(false);
    let release_receipt = executor.handle_apple_fn_release(&held_input).unwrap();
    assert_eq!(release_receipt.outcome, "failed");
    assert!(executor.has_unconfirmed_cleanup());

    assert_eq!(
        executor.with_serialized_host_effect(|| true, |d| d.open_application("com.example.app")),
        Err("blocked:unconfirmed_apple_fn_release".to_string())
    );

    driver.set_accessibility_trusted(true);
    executor.stop_owned_actions().unwrap();
    assert!(!executor.has_unconfirmed_cleanup());

    let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
    let (release_tx, release_rx) = std::sync::mpsc::sync_channel(1);
    let exec_bg = Arc::clone(&executor);
    let bg = std::thread::spawn(move || {
        exec_bg
            .with_serialized_host_effect(
                || true,
                |d| {
                    entered_tx.send(()).unwrap();
                    release_rx
                        .recv_timeout(std::time::Duration::from_secs(2))
                        .unwrap();
                    d.open_application("com.google.antigravity")
                },
            )
            .unwrap();
    });
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap();

    let exec_fg = Arc::clone(&executor);
    let before = executor.lock_contentions.load(Ordering::Acquire);
    let fg = std::thread::spawn(move || {
        exec_fg.execute(
            "prof",
            "AG01",
            &ResolvedHostAction::OpenApp {
                bundle_id: "com.openai.codex".into(),
            },
        )
    });
    executor.lock_progress.until(Duration::from_secs(1), || {
        executor.lock_contentions.load(Ordering::Acquire) > before
    });
    assert!(!fg.is_finished());
    release_tx.send(()).unwrap();
    bg.join().unwrap();
    let fg_receipt = fg.join().unwrap();
    assert_eq!(fg_receipt.outcome, "executed");

    let app_opens: Vec<String> = driver
        .events()
        .into_iter()
        .filter_map(|ev| match ev {
            RecordedOsEvent::OpenApplication(bundle) => Some(bundle),
            _ => None,
        })
        .collect();
    assert_eq!(
        app_opens,
        vec![
            "com.google.antigravity".to_string(),
            "com.openai.codex".to_string()
        ]
    );
}

#[test]
fn host_mouse_commands_move_click_scroll_and_respect_speed_gears_and_trust() {
    let driver = RecordingOsDriver::new(true);
    let executor = LiveHostActionExecutor::new(driver.clone());
    let run = |command: &str| {
        executor.execute(
            "prof",
            "btn",
            &ResolvedHostAction::AgentCommand {
                adapter: "host".into(),
                command: command.into(),
            },
        )
    };

    assert_eq!(run("mouse-move:up").outcome, "executed");
    assert_eq!(run("mouse-click:left").outcome, "executed");
    assert_eq!(run("mouse-click:right").outcome, "executed");
    assert_eq!(run("mouse-click:middle").outcome, "executed");
    assert_eq!(run("mouse-scroll:down").outcome, "executed");
    assert_eq!(run("mouse-scroll:left").outcome, "executed");

    assert_eq!(run("mouse-speed:0").detail, "mouse-speed:0");
    assert_eq!(run("mouse-move:right").outcome, "executed");
    assert_eq!(run("mouse-speed:2").detail, "mouse-speed:2");
    assert_eq!(run("mouse-scroll:up").outcome, "executed");
    assert_eq!(run("mouse-speed:cycle").detail, "mouse-speed:0");
    assert_eq!(run("mouse-move:left").outcome, "executed");

    let mouse_events: Vec<_> = driver
        .events()
        .into_iter()
        .filter(|ev| !matches!(ev, RecordedOsEvent::CheckAccessibilityTrusted))
        .collect();
    assert_eq!(
        mouse_events,
        vec![
            RecordedOsEvent::MoveCursorBy { dx: 0, dy: -22 },
            RecordedOsEvent::ClickMouseButton(MouseButtonKind::Left),
            RecordedOsEvent::ClickMouseButton(MouseButtonKind::Right),
            RecordedOsEvent::ClickMouseButton(MouseButtonKind::Middle),
            RecordedOsEvent::ScrollCursorWheel {
                dx_lines: 0,
                dy_lines: -4
            },
            RecordedOsEvent::ScrollCursorWheel {
                dx_lines: -4,
                dy_lines: 0
            },
            RecordedOsEvent::MoveCursorBy { dx: 8, dy: 0 },
            RecordedOsEvent::ScrollCursorWheel {
                dx_lines: 0,
                dy_lines: 9
            },
            RecordedOsEvent::MoveCursorBy { dx: -8, dy: 0 },
        ]
    );

    driver.set_accessibility_trusted(false);
    let blocked = run("mouse-move:down");
    assert_eq!(blocked.outcome, "blocked");
    assert_eq!(blocked.detail, "accessibility_untrusted");
}

#[test]
fn clamp_point_to_rects_handles_negative_multimonitor_and_offscreen_bounds() {
    let displays = [(-1920.0, 0.0, 1920.0, 1080.0), (0.0, 0.0, 2560.0, 1440.0)];

    assert_eq!(
        clamp_point_to_rects((500.0, 400.0), &displays),
        (500.0, 400.0)
    );
    assert_eq!(
        clamp_point_to_rects((-100.0, 300.0), &displays),
        (-100.0, 300.0)
    );

    assert_eq!(
        clamp_point_to_rects((-2400.0, 300.0), &displays),
        (-1920.0, 300.0)
    );
    assert_eq!(
        clamp_point_to_rects((-500.0, -40.0), &displays),
        (-500.0, 0.0)
    );
    assert_eq!(
        clamp_point_to_rects((-500.0, 1200.0), &displays),
        (-500.0, 1079.0)
    );

    assert_eq!(
        clamp_point_to_rects((3000.0, 1600.0), &displays),
        (2559.0, 1439.0)
    );

    assert_eq!(clamp_point_to_rects((-30.0, 40.0), &[]), (-30.0, 40.0));
}

#[cfg(target_os = "macos")]
#[test]
fn accessibility_prompt_options_builds_version_adaptive_cf_dictionary() {
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanFalse: CFTypeRef;
        fn CFDictionaryGetCount(
            the_dict: crate::accessibility_trust::CFDictionaryRef,
        ) -> crate::accessibility_trust::CFIndex;
        fn CFDictionaryGetValue(
            the_dict: crate::accessibility_trust::CFDictionaryRef,
            key: CFTypeRef,
        ) -> CFTypeRef;
    }
    let expected_count = if crate::accessibility_trust::current_macos_is_27_3_or_newer() {
        2
    } else {
        1
    };
    unsafe {
        let result = with_accessibility_prompt_options(false, |dict| {
            let count = CFDictionaryGetCount(dict);
            let key = crate::accessibility_trust::cf_string_from_str("AXTrustedCheckOptionPrompt");
            let value = CFDictionaryGetValue(dict, key as CFTypeRef);
            CFRelease(key);
            (count, value == kCFBooleanFalse)
        });
        assert_eq!(result, Some((expected_count, true)));
    }
}

#[test]
fn open_url_command_args_adds_double_dash_and_validates_scheme() {
    assert_eq!(
        open_url_command_args("https://example.com/a?b=1").unwrap(),
        ["--", "https://example.com/a?b=1"]
    );
    assert!(open_url_command_args("-open").is_err());
    assert!(open_url_command_args("file:///etc/passwd").is_err());
    assert!(open_url_command_args("javascript:alert(1)").is_err());
}

#[test]
fn shell_command_enforces_timeout_kills_child_and_nulls_stdin() {
    let driver = RecordingOsDriver::new(true);
    let executor =
        LiveHostActionExecutor::new(driver).with_shell_command_timeout(Duration::from_millis(80));
    let t0 = mi_test_support::Latency::start();
    let receipt = executor.execute(
        "Antigravity",
        "AG00",
        &ResolvedHostAction::ShellCommand {
            command: "sleep 5".into(),
            working_directory: "/tmp".into(),
        },
    );
    let elapsed = t0.elapsed();
    assert_eq!(receipt.outcome, "failed");
    assert!(
        receipt.detail.contains("shell_timeout_80ms"),
        "unexpected timeout detail: {}",
        receipt.detail
    );
    assert!(
        elapsed < Duration::from_millis(2_000),
        "timeout wait took too long: {elapsed:?}"
    );

    let stdin_executor = LiveHostActionExecutor::new(RecordingOsDriver::new(true))
        .with_shell_command_timeout(Duration::from_secs(2));
    let stdin_receipt = stdin_executor.execute(
        "Antigravity",
        "AG00",
        &ResolvedHostAction::ShellCommand {
            command: "test ! -t 0 && ! IFS= read -r line && [ -z \"$line\" ]".into(),
            working_directory: "/tmp".into(),
        },
    );
    assert_eq!(
        stdin_receipt.outcome, "executed",
        "unexpected stdin detail: {}",
        stdin_receipt.detail
    );
}

#[test]
fn shell_command_timeout_kills_process_group_orphans() {
    struct PidCleanup(Option<libc::pid_t>);
    impl Drop for PidCleanup {
        fn drop(&mut self) {
            if let Some(pid) = self.0 {
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                }
            }
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let pid_file = temp.path().join("grandchild.pid");
    let driver = RecordingOsDriver::new(true);
    let executor =
        LiveHostActionExecutor::new(driver).with_shell_command_timeout(Duration::from_millis(250));
    let receipt = executor.execute(
        "Antigravity",
        "AG00",
        &ResolvedHostAction::ShellCommand {
            command: format!("sleep 10 & echo $! > {}; wait", pid_file.display()),
            working_directory: "/tmp".into(),
        },
    );
    assert_eq!(receipt.outcome, "failed");
    assert!(receipt.detail.contains("shell_timeout_250ms"));

    let grandchild_pid: libc::pid_t = fs::read_to_string(&pid_file)
        .expect("grandchild pid written")
        .trim()
        .parse()
        .expect("valid pid");
    let mut guard = PidCleanup(Some(grandchild_pid));

    // Grandchildren are reaped by the OS. Observe exit without polling the PID.
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        // SAFETY: kqueue returns a fresh descriptor. kevent reads and writes one
        // initialized event. ESRCH on registration means exit already happened.
        unsafe {
            let fd = libc::kqueue();
            assert!(fd >= 0);
            let queue = OwnedFd::from_raw_fd(fd);
            let change = libc::kevent {
                ident: grandchild_pid as _,
                filter: libc::EVFILT_PROC,
                flags: libc::EV_ADD | libc::EV_ONESHOT,
                fflags: libc::NOTE_EXIT,
                data: 0,
                udata: std::ptr::null_mut(),
            };
            let mut event = std::mem::zeroed();
            let timeout = libc::timespec {
                tv_sec: 0,
                tv_nsec: 250_000_000,
            };
            let result = libc::kevent(queue.as_raw_fd(), &change, 1, &mut event, 1, &timeout);
            assert!(
                result == 1
                    || (result < 0
                        && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH))
            );
        }
    }
    let exited = unsafe { libc::kill(grandchild_pid, 0) } != 0
        && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
    if exited {
        guard.0 = None;
    }
    assert!(
        exited,
        "timed-out ShellCommand must kill entire process group including grandchild PID {grandchild_pid}"
    );
}

#[test]
fn shell_command_empty_command_or_invalid_working_dir_reports_failed() {
    let driver = RecordingOsDriver::new(true);
    let executor = LiveHostActionExecutor::new(driver);

    let empty_cmd = executor.execute(
        "Antigravity",
        "AG00",
        &ResolvedHostAction::ShellCommand {
            command: "   \t\n ".into(),
            working_directory: "/tmp".into(),
        },
    );
    assert_eq!(empty_cmd.outcome, "failed");
    assert_eq!(empty_cmd.detail, "empty_shell_command");

    let bad_dir = executor.execute(
        "Antigravity",
        "AG00",
        &ResolvedHostAction::ShellCommand {
            command: "echo ok".into(),
            working_directory: "/nonexistent/mi-shell-working-dir-404".into(),
        },
    );
    assert_eq!(bad_dir.outcome, "failed");
    assert_eq!(bad_dir.detail, "invalid_working_directory");
}

#[cfg(unix)]
#[test]
fn audit_log_append_refuses_symlinks_and_fifo_without_blocking() {
    let dir = tempfile::tempdir().unwrap();
    let victim = dir.path().join("victim.txt");
    fs::write(&victim, b"SAFE").unwrap();
    let link_log = dir.path().join("audit.jsonl");
    std::os::unix::fs::symlink(&victim, &link_log).unwrap();

    let receipt = HostActionReceipt {
        action_type: "open_app".into(),
        binding_id: "AG00".into(),
        detail: "ok".into(),
        outcome: "executed".into(),
        profile_id: "p1".into(),
        target: "t".into(),
        text_byte_len: None,
        timestamp_ms: 1,
    };
    assert!(
        receipt.append_to_audit_log(&link_log).is_err(),
        "append_to_audit_log must refuse symlink target"
    );
    assert_eq!(fs::read(&victim).unwrap(), b"SAFE");

    let fifo = dir.path().join("audit.fifo");
    let c_fifo = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c_fifo.as_ptr(), 0o600) }, 0);
    let (tx, rx) = std::sync::mpsc::channel();
    let fifo_clone = fifo.clone();
    let receipt_clone = receipt.clone();
    let handle = std::thread::spawn(move || {
        let _ = tx.send(receipt_clone.append_to_audit_log(&fifo_clone));
    });
    let recv_res = rx.recv_timeout(Duration::from_millis(200));
    if recv_res.is_err() {
        let drain_fd = unsafe { libc::open(c_fifo.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK) };
        let _ = handle.join();
        if drain_fd >= 0 {
            unsafe { libc::close(drain_fd) };
        }
        panic!("append_to_audit_log blocked on FIFO");
    }
    let _ = handle.join();
    assert!(recv_res.unwrap().is_err());
}

#[test]
fn pbcopy_helper_propagates_non_zero_exit_and_spawn_errors() {
    let missing = Path::new("/nonexistent/mi-pbcopy-missing");
    assert!(pbcopy_plain_text_with_binary(missing, "hello").is_err());

    let false_bin = Path::new("/usr/bin/false");
    let err = pbcopy_plain_text_with_binary(false_bin, "hello").unwrap_err();
    assert!(err.contains("clipboard write failed"), "err={err}");
}

#[test]
fn paste_text_aborts_before_paste_when_clipboard_write_fails() {
    let driver = RecordingOsDriver::new(true);
    driver.set_clipboard_write_error(Some("pbcopy exited 1".into()));
    let executor = LiveHostActionExecutor::new(driver.clone());
    let receipt = executor.execute(
        "Notes",
        "AG00",
        &ResolvedHostAction::PasteText {
            text: "secret-snippet".into(),
            target_bundle_id: None,
            adapter: None,
            no_newline: false,
            submit: false,
        },
    );
    assert_eq!(receipt.outcome, "failed");
    assert_eq!(receipt.detail, "pbcopy exited 1");
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::PostKeyShortcut { .. })),
        "must never send Cmd+V after clipboard write failure"
    );
}

#[derive(Debug)]
struct MockClipboardState {
    change_count: u64,
    items: Vec<ClipboardItemSnapshot>,
    clear_calls: usize,
    restore_calls: usize,
    fail_next_write: Option<String>,
}

#[derive(Debug)]
struct MockClipboardBackend {
    state: Mutex<MockClipboardState>,
}

impl MockClipboardBackend {
    fn new(items: Vec<ClipboardItemSnapshot>, change_count: u64) -> Self {
        Self {
            state: Mutex::new(MockClipboardState {
                change_count,
                items,
                clear_calls: 0,
                restore_calls: 0,
                fail_next_write: None,
            }),
        }
    }
}

impl ClipboardBackend for MockClipboardBackend {
    fn change_count(&self) -> u64 {
        self.state.lock().unwrap().change_count
    }

    fn snapshot(&self, max_bytes: usize) -> (ClipboardSnapshot, bool) {
        let st = self.state.lock().unwrap();
        let was_empty = st.items.is_empty();
        let mut total = 0usize;
        let mut items = Vec::new();
        for item in &st.items {
            if total + item.total_bytes() <= max_bytes {
                total += item.total_bytes();
                items.push(item.clone());
            } else {
                break;
            }
        }
        (
            ClipboardSnapshot {
                change_count: st.change_count,
                items,
            },
            was_empty,
        )
    }

    fn write_plain_text(&self, text: &str) -> Result<u64, String> {
        let mut st = self.state.lock().unwrap();
        if let Some(err) = st.fail_next_write.take() {
            return Err(err);
        }
        st.change_count += 1;
        st.items = vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())],
        }];
        Ok(st.change_count)
    }

    fn restore_items(&self, snapshot: &ClipboardSnapshot) -> Result<bool, String> {
        let mut st = self.state.lock().unwrap();
        st.restore_calls += 1;
        st.change_count += 1;
        st.items = snapshot.items.clone();
        Ok(true)
    }

    fn clear_contents(&self) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        st.clear_calls += 1;
        st.change_count += 1;
        st.items.clear();
        Ok(())
    }

    fn restore_delay(&self) -> Duration {
        Duration::ZERO
    }
}

#[test]
fn macos_driver_preserves_newer_clipboard_and_clears_when_originally_empty() {
    let backend = Arc::new(MockClipboardBackend::new(Vec::new(), 5));
    let driver = MacOsSystemDriver::with_clipboard_backend(Arc::clone(&backend) as _);

    let snap = driver.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
    let written_cc = driver.write_clipboard_plain_text_checked("temp").unwrap();
    assert_eq!(written_cc, 6);
    assert!(driver.restore_clipboard(&snap, written_cc));
    assert_eq!(backend.state.lock().unwrap().clear_calls, 1);
    assert!(backend.state.lock().unwrap().items.is_empty());

    let snap2 = driver.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
    let written_cc2 = driver.write_clipboard_plain_text_checked("temp2").unwrap();
    {
        let mut st = backend.state.lock().unwrap();
        st.change_count += 1;
        st.items = vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), b"user-newer".to_vec())],
        }];
    }
    assert!(!driver.restore_clipboard(&snap2, written_cc2));
    assert_eq!(
        backend.state.lock().unwrap().items[0].types_and_bytes[0].1,
        b"user-newer"
    );
    assert_eq!(backend.state.lock().unwrap().restore_calls, 0);
}

#[cfg(target_os = "macos")]
#[test]
fn live_appkit_pasteboard_snapshots_and_restores_multiple_items_and_types() {
    let Some(backend) = LiveMacOsClipboardBackend::unique_for_test() else {
        panic!("pasteboardWithUniqueName should succeed on macOS");
    };
    let backend = Arc::new(backend);
    let original = vec![
        ClipboardItemSnapshot {
            types_and_bytes: vec![
                ("public.utf8-plain-text".into(), b"alpha".to_vec()),
                ("public.html".into(), b"<b>alpha</b>".to_vec()),
            ],
        },
        ClipboardItemSnapshot {
            types_and_bytes: vec![("public.png".into(), vec![0x89, 0x50, 0x4E, 0x47])],
        },
    ];
    backend.pasteboard.write_items(&original).unwrap();
    let driver = MacOsSystemDriver::with_clipboard_backend(Arc::clone(&backend) as _);

    let snap = driver.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
    assert_eq!(snap.items.len(), 2);
    let cc_after_write = driver
        .write_clipboard_plain_text_checked("ephemeral")
        .unwrap();
    assert!(cc_after_write > snap.change_count);
    assert!(driver.restore_clipboard(&snap, cc_after_write));

    let (restored, was_empty) = backend.snapshot(MAX_CLIPBOARD_STASH_BYTES);
    assert!(!was_empty);
    assert_eq!(restored.items.len(), 2);
    assert!(restored.items[0]
        .types_and_bytes
        .iter()
        .any(|(t, b)| t == "public.html" && b == b"<b>alpha</b>"));
    assert!(restored.items[1]
        .types_and_bytes
        .iter()
        .any(|(t, b)| t == "public.png" && b == &[0x89, 0x50, 0x4E, 0x47]));

    backend.clear_contents().unwrap();
    let (empty_snap, is_empty) = backend.snapshot(MAX_CLIPBOARD_STASH_BYTES);
    assert!(is_empty);
    assert!(empty_snap.items.is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn live_appkit_pasteboard_skips_concealed_and_transient_types_and_clears_injected_text() {
    let Some(backend) = LiveMacOsClipboardBackend::unique_for_test() else {
        panic!("pasteboardWithUniqueName should succeed on macOS");
    };
    let backend = Arc::new(backend);
    backend
        .pasteboard
        .write_items(&[ClipboardItemSnapshot {
            types_and_bytes: vec![
                ("public.utf8-plain-text".into(), b"s3cr3t-pass".to_vec()),
                ("org.nspasteboard.ConcealedType".into(), b"1".to_vec()),
            ],
        }])
        .unwrap();
    let driver = MacOsSystemDriver::with_clipboard_backend(Arc::clone(&backend) as _);

    let snapshot = driver.snapshot_clipboard(65536);
    assert!(snapshot.items.is_empty());
    let new_cc = driver
        .write_clipboard_plain_text_checked("injected")
        .unwrap();
    assert!(driver.restore_clipboard(&snapshot, new_cc));

    let (after, was_empty) = backend.snapshot(65536);
    assert!(was_empty);
    assert!(after.items.is_empty());

    backend
        .pasteboard
        .write_items(&[
            ClipboardItemSnapshot {
                types_and_bytes: vec![("public.utf8-plain-text".into(), b"first-item".to_vec())],
            },
            ClipboardItemSnapshot {
                types_and_bytes: vec![("ORG.NSPASTEBOARD.TRANSIENTTYPE".into(), b"1".to_vec())],
            },
        ])
        .unwrap();
    let (transient_snap, transient_empty) = backend.snapshot(65536);
    assert!(transient_empty);
    assert!(transient_snap.items.is_empty());

    let snap2 = driver.snapshot_clipboard(65536);
    let written_cc2 = driver
        .write_clipboard_plain_text_checked("injected-2")
        .unwrap();
    backend
        .pasteboard
        .write_items(&[ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), b"user-newer".to_vec())],
        }])
        .unwrap();
    assert!(!driver.restore_clipboard(&snap2, written_cc2));
    let (newer, newer_empty) = backend.snapshot(65536);
    assert!(!newer_empty);
    assert_eq!(newer.items[0].types_and_bytes[0].1, b"user-newer");
}

#[test]
fn in_memory_clipboard_skips_transient_and_concealed_types_case_insensitively() {
    let backend = Arc::new(InMemoryClipboardBackend::default());
    {
        let mut st = backend.state.lock().unwrap();
        st.change_count = 10;
        st.items = vec![ClipboardItemSnapshot {
            types_and_bytes: vec![
                ("public.utf8-plain-text".into(), b"secret".to_vec()),
                ("ORG.NSPASTEBOARD.TRANSIENTTYPE".into(), b"1".to_vec()),
            ],
        }];
    }
    let (snap, was_empty) = backend.snapshot(65536);
    assert!(was_empty);
    assert!(snap.items.is_empty());
    assert_eq!(snap.change_count, 10);

    let driver = MacOsSystemDriver::with_clipboard_backend(Arc::clone(&backend) as _);
    let driver_snap = driver.snapshot_clipboard(65536);
    assert!(driver_snap.items.is_empty());
    let written_cc = driver
        .write_clipboard_plain_text_checked("injected")
        .unwrap();
    {
        let mut st = backend.state.lock().unwrap();
        st.change_count += 1;
        st.items = vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), b"newer-user".to_vec())],
        }];
    }
    assert!(!driver.restore_clipboard(&driver_snap, written_cc));
    assert_eq!(
        backend.state.lock().unwrap().items[0].types_and_bytes[0].1,
        b"newer-user"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn pasteboard_require_objc_object_rejects_null_mutable_array() {
    let err = macos_pasteboard::PasteboardRef::require_objc_object(
        std::ptr::null_mut(),
        "NSMutableArray",
    )
    .unwrap_err();
    assert!(err.contains("NSMutableArray"));
}

#[test]
fn open_application_rejects_malformed_and_option_injection_bundle_ids() {
    let driver = MacOsSystemDriver::new_isolated();
    for bad in [
        "",
        "-a.evil",
        "com.apple.Safari' || kMDItemFSName == '*'",
        "singleword",
        "com.example..app",
    ] {
        assert_eq!(
            driver.open_application(bad).unwrap_err(),
            "invalid_bundle_id"
        );
    }
}

#[test]
fn paste_text_with_invalid_target_bundle_id_fails_without_touching_clipboard_or_cmd_v() {
    struct TrustedMacOpenDriver {
        system: MacOsSystemDriver,
        recording: RecordingOsDriver,
    }

    impl HostOsDriver for TrustedMacOpenDriver {
        fn is_accessibility_trusted(&self) -> bool {
            self.recording.is_accessibility_trusted()
        }
        fn open_application(&self, bundle_id: &str) -> Result<(), String> {
            self.system.open_application(bundle_id)
        }
        fn post_key_shortcut(
            &self,
            key_code: u16,
            modifiers: &[String],
            key_down: bool,
        ) -> Result<(), String> {
            self.recording
                .post_key_shortcut(key_code, modifiers, key_down)
        }
        fn post_apple_fn_flags(&self, key_down: bool) -> Result<(), String> {
            self.recording.post_apple_fn_flags(key_down)
        }
        fn snapshot_clipboard(&self, max_bytes: usize) -> ClipboardSnapshot {
            self.recording.snapshot_clipboard(max_bytes)
        }
        fn write_clipboard_plain_text_checked(&self, text: &str) -> Result<u64, String> {
            self.recording.write_clipboard_plain_text_checked(text)
        }
        fn restore_clipboard(&self, snapshot: &ClipboardSnapshot, expected: u64) -> bool {
            self.recording.restore_clipboard(snapshot, expected)
        }
        fn open_url(&self, url: &str) -> Result<(), String> {
            self.recording.open_url(url)
        }
        fn scroll_window(&self, req: &DialScrollRequest) -> Result<(), String> {
            self.recording.scroll_window(req)
        }
        fn move_cursor_by(&self, dx: f64, dy: f64) -> Result<(), String> {
            self.recording.move_cursor_by(dx, dy)
        }
        fn click_mouse_button(&self, button: MouseButtonKind) -> Result<(), String> {
            self.recording.click_mouse_button(button)
        }
        fn scroll_cursor_wheel(&self, dx: i32, dy: i32) -> Result<(), String> {
            self.recording.scroll_cursor_wheel(dx, dy)
        }
    }

    let recording = RecordingOsDriver::new(true);
    recording.seed_clipboard(
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), b"keep-me".to_vec())],
        }],
        7,
    );
    let driver = TrustedMacOpenDriver {
        system: MacOsSystemDriver::new_isolated(),
        recording: recording.clone(),
    };
    let executor = LiveHostActionExecutor::with_managed_controls(
        driver,
        ManagedAxControls::new(recording.clone()),
    );
    let receipt = executor.execute(
        "Notes",
        "AG00",
        &ResolvedHostAction::PasteText {
            text: "secret-snippet".into(),
            target_bundle_id: Some("-a.evil".into()),
            adapter: None,
            no_newline: false,
            submit: false,
        },
    );
    assert_eq!(receipt.outcome, "failed");
    assert_eq!(receipt.detail, "invalid_bundle_id");
    assert_eq!(recording.current_clipboard().change_count, 7);
    assert_eq!(
        recording.current_clipboard().items,
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), b"keep-me".to_vec())],
        }]
    );
    assert!(!recording.events().iter().any(|e| matches!(
        e,
        RecordedOsEvent::SnapshotClipboard { .. }
            | RecordedOsEvent::WriteClipboardPlainText(_)
            | RecordedOsEvent::RestoreClipboard { .. }
            | RecordedOsEvent::PostKeyShortcut { .. }
    )));
}

#[test]
fn mouse_click_state_progresses_to_double_and_triple_click_then_resets_on_delay_or_motion() {
    let t0 = mi_test_support::epoch();
    let c1 = next_mouse_click_state(None, MouseButtonKind::Left, t0, 100.0, 200.0);
    assert_eq!(c1.count, 1);

    let c2 = next_mouse_click_state(
        Some(c1),
        MouseButtonKind::Left,
        t0 + Duration::from_millis(180),
        101.5,
        201.0,
    );
    assert_eq!(c2.count, 2);

    let c3 = next_mouse_click_state(
        Some(c2),
        MouseButtonKind::Left,
        t0 + Duration::from_millis(320),
        102.0,
        201.0,
    );
    assert_eq!(c3.count, 3);

    let c4 = next_mouse_click_state(
        Some(c3),
        MouseButtonKind::Left,
        t0 + Duration::from_millis(420),
        102.0,
        201.0,
    );
    assert_eq!(c4.count, 1);

    let c_slight_jitter = next_mouse_click_state(
        Some(c1),
        MouseButtonKind::Left,
        t0 + Duration::from_millis(480),
        106.0,
        200.0,
    );
    assert_eq!(c_slight_jitter.count, 2);

    let c_moved = next_mouse_click_state(
        Some(c1),
        MouseButtonKind::Left,
        t0 + Duration::from_millis(120),
        112.0,
        200.0,
    );
    assert_eq!(c_moved.count, 1);

    let c_slow = next_mouse_click_state(
        Some(c1),
        MouseButtonKind::Left,
        t0 + Duration::from_millis(550),
        100.0,
        200.0,
    );
    assert_eq!(c_slow.count, 1);
}

#[test]
fn dsh_desktop_shortcut_mappings_cover_all_native_commands() {
    let cases: &[(&str, u16, &[&str])] = &[
        ("new-chat", 0x2D, &["command"]),
        ("new-or-stop", 0x2D, &["command"]),
        ("search", 0x28, &["command"]),
        ("focus-input", 0x28, &["command"]),
        ("model", 0x2C, &["command"]),
        ("effort", 0x2C, &["command"]),
        ("model-picker-open", 0x2C, &["command"]),
        ("project", 0x1F, &["command"]),
        ("prev-project", 0x1F, &["command"]),
        ("next-project", 0x1F, &["command"]),
        ("terminal", 0x32, &["control"]),
        ("browser", 0x11, &["command"]),
        ("prev-conversation", 0x7E, &["option"]),
        ("next-conversation", 0x7D, &["option"]),
    ];
    for adapter in ["dsh-desktop", "dsh", "deepseek"] {
        for &(command, expected_code, expected_mods) in cases {
            let expected = Some((
                expected_code,
                expected_mods
                    .iter()
                    .map(|m| (*m).to_string())
                    .collect::<Vec<_>>(),
            ));
            assert_eq!(
                native_shortcut_for_agent_command(adapter, command),
                expected,
                "adapter={adapter}, command={command}"
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn native_running_application_and_frontmost_queries_work_off_main_thread() {
    let handle = std::thread::spawn(|| {
        assert!(!is_bundle_running(""));
        assert!(!is_bundle_running("*"));
        assert!(!is_bundle_running(
            "com.example.nonexistent.microinput.probe"
        ));
        assert_eq!(
            find_pid_for_bundle_id("com.example.nonexistent.microinput.probe"),
            None
        );
        assert!(!is_bundle_frontmost(""));
        assert!(!is_bundle_frontmost("*"));
        assert!(!is_bundle_frontmost(
            "com.example.nonexistent.microinput.probe"
        ));
        let _ = crate::platform::frontmost_application_pid();
        let finder_pid = find_pid_for_bundle_id("com.apple.finder");
        if let Some(pid) = finder_pid {
            assert!(pid > 0);
            assert!(is_bundle_running("com.apple.finder"));
        }
    });
    handle.join().unwrap();
}
