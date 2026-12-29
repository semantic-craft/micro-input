use super::*;

#[test]
fn cursor_merged_vendor_dictation_releases_after_both_switches_or_pause() {
    let receiver = UserCommandReceiver::bind().unwrap();
    let base = mi_test_support::epoch();
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base);
    let mut plan = test_plan();
    plan.bottom_row_layout = BottomRowLayout::Merged;
    let mut actions = std::array::from_fn(|_| None);
    actions[10] = Some(ResolvedHostAction::AgentCommand {
        adapter: "cursor".into(),
        command: "push-to-talk".into(),
    });
    actions[6] = actions[10].clone();
    let routing = Mutex::new(RoutingContext {
        mode: SixLayerRoutingMode::ManualPinned(Box::new(PinnedProfilePlan {
            profile_id: "cursor-profile".into(),
            bundle_id: Some(mi_model::host_router::CURSOR_BUNDLE_ID.into()),
            actions,
            encoder_hold_action: None,
        })),
        bundle_id: None,
    });
    let stop = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::sync_channel(16);
    let mut sequence = 0;
    let dispatched = std::cell::RefCell::new(Vec::new());
    execute_clicks_with_encoder_picker_wait(
        mi_test_support::epoch,
        &receiver,
        &plan,
        &stop,
        &policy,
        &AtomicU8::new(0),
        &AtomicBool::new(false),
        &routing,
        &tx,
        None,
        |_, _| {
            sequence += 1;
            let (control, released) = match sequence {
                1 => (10, false),
                2 => (11, false),
                3 => (10, true),
                4 => {
                    assert_eq!(rx.try_iter().count(), 1);
                    (11, true)
                }
                5 => (6, false),
                6 => (6, true),
                7 => (10, false),
                8 => {
                    let outcomes: Vec<_> = rx.try_iter().map(|r| r.outcome).collect();
                    assert_eq!(outcomes, ["executed", "blocked", "executed"]);
                    policy.set(false, false, mi_test_support::epoch());
                    return Ok(None);
                }
                _ => {
                    stop.store(true, Ordering::Release);
                    return Ok(None);
                }
            };
            Ok(Some(mi_transport::Activation {
                control,
                released,
                layer_override: Some(1),
                generation: receiver.generation().into(),
                received_sequence: sequence,
                received_at: mi_test_support::epoch(),
            }))
        },
        || Ok(()),
        |profile, binding, action, _| {
            let ResolvedHostAction::AgentCommand { command, .. } = action else {
                panic!("unexpected action: {action:?}");
            };
            dispatched.borrow_mut().push(command.clone());
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: command.clone(),
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "cursor".into(),
                text_byte_len: None,
                timestamp_ms: 0,
            }
        },
        || {
            dispatched.borrow_mut().push("release".into());
            Some(mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: "AG11".into(),
                detail: "released".into(),
                outcome: "executed".into(),
                profile_id: "cursor-profile".into(),
                target: "cursor".into(),
                text_byte_len: None,
                timestamp_ms: 0,
            })
        },
        || {},
    );
    assert_eq!(
        dispatched.into_inner(),
        ["push-to-talk", "release", "push-to-talk", "release"]
    );
}

#[test]
fn encoder_dispatch_uses_exact_deadlines_without_5ms_spin() {
    let mut draft = mi_model::draft::Draft::default();
    mi_model::preset::install_agent_starter_profiles(&mut draft).unwrap();
    let id = |name: &str| {
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired =
        BoardLayerPlan::recommended(id("Codex"), id("Antigravity"), id("DeepSeek Coder (DSH)"));
    let plan =
        AppliedSixLayerPlan::compile(&desired, &draft.document, BottomRowLayout::Split, true)
            .unwrap();
    let receiver = UserCommandReceiver::bind().unwrap();
    let stop = AtomicBool::new(false);
    let policy = ExecutionPolicy::default();
    policy.set(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(1),
    );
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let mut actions: [Option<ResolvedHostAction>; 20] = std::array::from_fn(|_| None);
    actions[10] = Some(ResolvedHostAction::AgentCommand {
        adapter: "cursor".into(),
        command: "push-to-talk".into(),
    });
    actions[15] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "model-picker-open".into(),
    });
    let routing = Mutex::new(RoutingContext {
        mode: SixLayerRoutingMode::Locked(Box::new(PinnedProfilePlan {
            profile_id: "ag-profile".into(),
            bundle_id: Some("com.google.antigravity".into()),
            actions,
            encoder_hold_action: Some(ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "search".into(),
            }),
        })),
        bundle_id: Some("com.google.antigravity".into()),
    });
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);
    let timeouts = std::cell::RefCell::new(Vec::<Option<Duration>>::new());
    let mut step = 0usize;

    execute_clicks_with_encoder_picker_wait(
        mi_test_support::epoch,
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        |_, timeout| {
            timeouts.borrow_mut().push(timeout);
            step += 1;
            let (control, released) = match step {
                // Step 1: idle -> expects None, then press push-to-talk (slot 10)
                1 => (10, false),
                // Step 2: during push-to-talk hold -> expects ~120s deadline, then release
                2 => (10, true),
                // Step 3: back to idle -> expects None, then press ENC_CLK (slot 15)
                3 => (15, false),
                // Step 4: during ENC_CLK hold press -> expects ~350ms deadline, then short-release to open model picker
                4 => (15, true),
                // Step 5: model picker overlay active -> expects ~12s deadline, then stop
                _ => {
                    stop.store(true, Ordering::Release);
                    return Ok(None);
                }
            };
            Ok(Some(mi_transport::Activation {
                control,
                released,
                layer_override: Some(1),
                generation: receiver.generation().into(),
                received_sequence: step as u64,
                received_at: mi_test_support::epoch(),
            }))
        },
        || Ok(()),
        |profile, binding, action, _| {
            let ResolvedHostAction::AgentCommand { adapter, command } = action else {
                panic!("unexpected action: {action:?}");
            };
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: format!("{adapter}/{command}"),
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: adapter.into(),
                text_byte_len: None,
                timestamp_ms: 0,
            }
        },
        || None,
        || {},
    );

    let recorded = timeouts.into_inner();
    assert_eq!(recorded.len(), 5, "recorded timeouts: {recorded:?}");
    assert_eq!(recorded[0], None, "idle must block without timeout");
    let ptt_timeout = recorded[1].expect("PTT hold must carry 120s deadline");
    assert!(
        ptt_timeout > Duration::from_secs(100),
        "PTT hold must not 5ms spin-wait, got {ptt_timeout:?}"
    );
    assert_eq!(recorded[2], None, "released PTT must return to idle block");
    let enc_hold_timeout = recorded[3].expect("ENC_CLK press must carry 350ms hold deadline");
    assert!(
        enc_hold_timeout >= Duration::from_millis(200)
            && enc_hold_timeout <= Duration::from_millis(360),
        "ENC_CLK press must wait for hold threshold, got {enc_hold_timeout:?}"
    );
    let overlay_timeout = recorded[4].expect("active model picker must carry 12s idle deadline");
    assert!(
        overlay_timeout > Duration::from_secs(10),
        "active model picker must not 5ms spin-wait, got {overlay_timeout:?}"
    );
}

#[test]
fn encoder_dispatch_cancels_active_dictation_immediately_on_policy_disable_and_disconnect() {
    let mut draft = mi_model::draft::Draft::default();
    mi_model::preset::install_agent_starter_profiles(&mut draft).unwrap();
    let id = |name: &str| {
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired =
        BoardLayerPlan::recommended(id("Codex"), id("Antigravity"), id("DeepSeek Coder (DSH)"));
    let plan =
        AppliedSixLayerPlan::compile(&desired, &draft.document, BottomRowLayout::Split, true)
            .unwrap();

    for trigger_disconnect in [false, true] {
        let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
        receiver.arm().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let policy = Arc::new(ExecutionPolicy::default());
        policy.set(
            true,
            true,
            mi_test_support::epoch() - Duration::from_secs(1),
        );
        let observed = Arc::new(AtomicU8::new(1));
        let first = Arc::new(AtomicBool::new(false));
        let mut actions: [Option<ResolvedHostAction>; 20] = std::array::from_fn(|_| None);
        actions[10] = Some(ResolvedHostAction::AgentCommand {
            adapter: "cursor".into(),
            command: "push-to-talk".into(),
        });
        let routing = Arc::new(Mutex::new(RoutingContext {
            mode: SixLayerRoutingMode::Locked(Box::new(PinnedProfilePlan {
                profile_id: "cursor-profile".into(),
                bundle_id: Some("com.todesktop.230313mzl4w4u92".into()),
                actions,
                encoder_hold_action: None,
            })),
            bundle_id: Some("com.todesktop.230313mzl4w4u92".into()),
        }));
        let (tx, rx) = std::sync::mpsc::sync_channel(16);

        let t_receiver = Arc::clone(&receiver);
        let t_plan = plan.clone();
        let t_stop = Arc::clone(&stop);
        let t_policy = Arc::clone(&policy);
        let t_observed = Arc::clone(&observed);
        let t_first = Arc::clone(&first);
        let t_routing = Arc::clone(&routing);
        let (waiting, armed) = std::sync::mpsc::channel();
        let handle = thread::spawn(move || {
            execute_clicks_with_encoder_picker_wait(
                mi_test_support::epoch,
                &t_receiver,
                &t_plan,
                &t_stop,
                &t_policy,
                &t_observed,
                &t_first,
                &t_routing,
                &tx,
                None,
                |wake_epoch, timeout| {
                    if timeout.is_some() {
                        waiting.send(()).unwrap();
                    }
                    t_receiver.next_wait_since(wake_epoch, timeout)
                },
                || t_receiver.failure().map_or(Ok(()), Err),
                |profile, binding, action, _| mi_macos::HostActionReceipt {
                    action_type: "agent_command".into(),
                    binding_id: binding.into(),
                    detail: format!("{action:?}"),
                    outcome: "executed".into(),
                    profile_id: profile.into(),
                    target: "cursor".into(),
                    text_byte_len: None,
                    timestamp_ms: 0,
                },
                || {
                    Some(mi_macos::HostActionReceipt {
                        action_type: "agent_command".into(),
                        binding_id: "AG10".into(),
                        detail: "released".into(),
                        outcome: "executed".into(),
                        profile_id: "cursor-profile".into(),
                        target: "cursor".into(),
                        text_byte_len: None,
                        timestamp_ms: 0,
                    })
                },
                || {},
            );
        });

        assert!(receiver.push_layer1_vendor_activation(10));
        let start_receipt = rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(start_receipt.outcome, "executed");
        armed.recv_timeout(Duration::from_secs(1)).unwrap();

        let cancel_started = mi_test_support::Latency::start();
        if trigger_disconnect {
            receiver.invalidate("usb disconnected");
        } else {
            policy.set(false, false, mi_test_support::epoch());
            receiver.wake_waiters();
        }
        let release_receipt = rx.recv_timeout(Duration::from_millis(250)).unwrap();
        assert_eq!(release_receipt.detail, "released");
        assert!(
            cancel_started.elapsed() < Duration::from_millis(200),
            "cancellation must wake immediately without waiting for 120s timeout (disconnect={trigger_disconnect})"
        );
        stop.store(true, Ordering::Release);
        receiver.wake_waiters();
        handle.join().unwrap();
    }
}

#[test]
fn encoder_dispatch_never_loses_wakeup_between_state_check_and_wait() {
    let mut draft = mi_model::draft::Draft::default();
    mi_model::preset::install_agent_starter_profiles(&mut draft).unwrap();
    let id = |name: &str| {
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired =
        BoardLayerPlan::recommended(id("Codex"), id("Antigravity"), id("DeepSeek Coder (DSH)"));
    let plan =
        AppliedSixLayerPlan::compile(&desired, &draft.document, BottomRowLayout::Split, true)
            .unwrap();
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let stop = AtomicBool::new(false);
    let policy = ExecutionPolicy::default();
    policy.set(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(1),
    );
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let mut actions: [Option<ResolvedHostAction>; 20] = std::array::from_fn(|_| None);
    actions[10] = Some(ResolvedHostAction::AgentCommand {
        adapter: "cursor".into(),
        command: "push-to-talk".into(),
    });
    let routing = Mutex::new(RoutingContext {
        mode: SixLayerRoutingMode::Locked(Box::new(PinnedProfilePlan {
            profile_id: "cursor-profile".into(),
            bundle_id: Some("com.todesktop.230313mzl4w4u92".into()),
            actions,
            encoder_hold_action: None,
        })),
        bundle_id: Some("com.todesktop.230313mzl4w4u92".into()),
    });
    let (tx, rx) = std::sync::mpsc::sync_channel(16);
    let mut step = 0usize;
    let released = std::cell::Cell::new(false);
    let race_elapsed = std::cell::Cell::new(Duration::ZERO);

    execute_clicks_with_encoder_picker_wait(
        mi_test_support::epoch,
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        |wake_epoch, timeout| {
            step += 1;
            match step {
                1 => Ok(Some(mi_transport::Activation {
                    control: 10,
                    released: false,
                    layer_override: Some(1),
                    generation: receiver.generation().into(),
                    received_sequence: 1,
                    received_at: mi_test_support::epoch(),
                })),
                2 => {
                    // Simulate policy disable + wake_waiters firing AFTER the loop's
                    // top-of-iteration checks and BEFORE entering next_wait_since(120s).
                    assert!(
                        timeout.is_some_and(|d| d > Duration::from_secs(100)),
                        "expected ~120s PTT wait timeout, got {timeout:?}"
                    );
                    policy.set(false, false, mi_test_support::epoch());
                    receiver.wake_waiters();
                    let started = mi_test_support::Latency::start();
                    let next = receiver.next_wait_since(wake_epoch, timeout);
                    race_elapsed.set(started.elapsed());
                    next
                }
                _ => {
                    stop.store(true, Ordering::Release);
                    Ok(None)
                }
            }
        },
        || Ok(()),
        |profile, binding, action, _| mi_macos::HostActionReceipt {
            action_type: "agent_command".into(),
            binding_id: binding.into(),
            detail: format!("{action:?}"),
            outcome: "executed".into(),
            profile_id: profile.into(),
            target: "cursor".into(),
            text_byte_len: None,
            timestamp_ms: 0,
        },
        || {
            released.set(true);
            Some(mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: "AG10".into(),
                detail: "released".into(),
                outcome: "executed".into(),
                profile_id: "cursor-profile".into(),
                target: "cursor".into(),
                text_byte_len: None,
                timestamp_ms: 0,
            })
        },
        || {},
    );

    assert!(released.get(), "dictation must release on next iteration");
    assert!(
        race_elapsed.get() < Duration::from_millis(50),
        "latched wake_epoch must prevent sleeping through the 120s timeout, elapsed={:?}",
        race_elapsed.get()
    );
    let details: Vec<_> = rx.try_iter().map(|r| r.detail).collect();
    assert_eq!(details.len(), 2);
    assert_eq!(details[1], "released");
}
