use super::*;

#[test]
fn native_codex_all_controls_dispatch_compiled_actions_and_pause_without_events() {
    let directory = tempfile::tempdir().unwrap();
    let mut store = crate::WorkbenchStore::open_isolated(directory.path()).unwrap();
    let local = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, profile)| profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
        .unwrap()
        .0
        .clone();
    let graph = &mut store.document_store.draft.document.editable.graph;
    let layer_id = graph.profiles[&local].layer_order[0].clone();
    graph.layers.get_mut(&layer_id).unwrap().control_settings =
        Some(mi_model::control_settings::ControlSettings {
            joystick_mode: "logical_sectors".into(),
            active_sectors: 4,
            encoder_hold_action_id: None,
        });
    let template = graph.actions.values().next().unwrap().clone();
    for binding in graph
        .layers
        .get_mut(&layer_id)
        .unwrap()
        .controls
        .values_mut()
    {
        let slot = binding.logical_control.strip_prefix("logical-").unwrap();
        let id = format!("receiver-control-{slot}");
        let mut action = template.clone();
        action.payload = serde_json::json!({
            "type": "open_url", "url": format!("https://example.com/control/{slot}")
        });
        graph.actions.insert(id.clone(), action);
        binding.action_id = Some(id);
    }
    let native = store
        .find_canonical_profile_id(crate::CanonicalAgent::Codex)
        .unwrap();
    let pinned = store.compile_profile_twenty_slots(&native).unwrap();
    let plan = test_plan();
    for mode in [
        SixLayerRoutingMode::Locked(Box::new(pinned.clone())),
        SixLayerRoutingMode::ManualPinned(Box::new(pinned.clone())),
    ] {
        for enabled in [true, false] {
            let receiver = UserCommandReceiver::bind().unwrap();
            receiver.arm().unwrap();
            let routing = Mutex::new(RoutingContext::default());
            routing
                .lock()
                .unwrap()
                .set_routing(mode.clone(), Some("com.openai.codex"));
            for control in 0..20 {
                send(&receiver, control);
            }
            let stop = AtomicBool::new(false);
            let policy = ExecutionPolicy::default();
            policy.set(
                enabled,
                true,
                mi_test_support::epoch() - Duration::from_secs(1),
            );
            let (tx, rx) = std::sync::mpsc::sync_channel(20);
            let mut dispatched = Vec::new();
            let mut received = 0;

            execute_clicks(
                mi_test_support::epoch,
                &receiver,
                &plan,
                &stop,
                &policy,
                &AtomicU8::new(1),
                &AtomicBool::new(false),
                &routing,
                &tx,
                None,
                || {
                    if received == 20 {
                        receiver.sync_worker();
                        let next = receiver.next();
                        if matches!(next, Ok(None)) {
                            stop.store(true, Ordering::Release);
                            return next;
                        }
                        panic!("unexpected event or error after 20 controls: {next:?}");
                    }
                    let next = receiver.next_timeout(Duration::from_secs(1));
                    assert!(
                        matches!(next, Ok(Some(_))),
                        "input delivery failed: {next:?}"
                    );
                    received += 1;
                    next
                },
                || Ok(()),
                |profile, binding, action, _| {
                    dispatched.push((profile.to_owned(), binding.to_owned(), action.clone()));
                    mi_macos::SimulatedHostActionExecutor.execute(profile, binding, action)
                },
            );
            let expected = if enabled {
                (0..20)
                    .map(|slot| {
                        (
                            native.clone(),
                            mi_model::direct_controls::CONTROL_BINDINGS[slot].into(),
                            ResolvedHostAction::OpenUrl {
                                url: format!("https://example.com/control/{slot}"),
                            },
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            assert_eq!(dispatched, expected);
            let receipts: Vec<_> = rx.try_iter().collect();
            assert_eq!(receipts.len(), if enabled { 20 } else { 0 });
            assert!(receipts.iter().all(|r| r.outcome == "simulated"));
            assert!(receiver.failure().is_none());
        }
    }
}

#[test]
fn custom_codex_routes_layer_one_vendor_in_manual_and_board_layer_modes() {
    let plan = test_plan();
    let custom = PinnedProfilePlan {
        profile_id: "local-codex".into(),
        bundle_id: Some("com.openai.codex".into()),
        actions: plan.hosts[0].actions.clone(),
        encoder_hold_action: plan.hosts[0].encoder_hold_action.clone(),
    };
    for mode in [
        SixLayerRoutingMode::ManualPinned(Box::new(custom.clone())),
        SixLayerRoutingMode::BoardLayers {
            layer_one: Some(Box::new(custom.clone())),
            layer_two: None,
            layer_three: None,
            layer_four: None,
        },
    ] {
        let mut context = RoutingContext::default();
        context.set_routing(mode, Some("com.apple.Safari"));
        assert!(context.accepts_layer1_vendor_fallback());
        assert_eq!(
            context.effective_profile_id(&plan, 1).as_deref(),
            Some("local-codex")
        );
        assert_eq!(
            context.resolve_control(&plan, 1, 0).map(|(id, _)| id),
            Some("local-codex")
        );
    }
}

#[test]
fn custom_codex_vendor_dispatches_in_each_mode_and_stops_when_exclusive_session_is_lost() {
    use mi_proto::Framer;
    use mi_transport::HidLink;

    let plan = test_plan();
    let custom = PinnedProfilePlan {
        profile_id: "local-codex".into(),
        bundle_id: Some("com.openai.codex".into()),
        actions: std::array::from_fn(|slot| {
            (slot == 0).then(|| ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: "focus-input".into(),
            })
        }),
        encoder_hold_action: None,
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    for mode in [
        SixLayerRoutingMode::Locked(Box::new(custom.clone())),
        SixLayerRoutingMode::ManualPinned(Box::new(custom.clone())),
        SixLayerRoutingMode::BoardLayers {
            layer_one: Some(Box::new(custom.clone())),
            layer_two: None,
            layer_three: None,
            layer_four: None,
        },
    ] {
        let (link, _writes) = mi_transport::MockLink::new();
        let session = {
            let _entered = runtime.enter();
            DeviceSession::new(
                Arc::new(MockVendorLink {
                    inner: link.clone(),
                    exclusive: true,
                }),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        assert!(session.has_exclusive_vendor_link());
        let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
        receiver.arm().unwrap();
        let routing = Arc::new(Mutex::new(RoutingContext::default()));
        routing
            .lock()
            .unwrap()
            .set_routing(mode, Some("com.openai.codex"));
        let mut bridge = VendorBridge::new(Some(session.clone()));
        bridge.spawn_with_reopen(
            &runtime,
            Some(session.clone()),
            receiver.clone(),
            routing.clone(),
            true,
            || async { None },
        );
        let wire = b"{\"m\":\"v.oai.hid\",\"p\":{\"k\":\"AG00\",\"act\":1}}\n";
        for frame in mi_proto::NativeFramer::default().encode(wire).unwrap() {
            link.inject.send(frame).unwrap();
        }
        let mut event = receiver.next_timeout(Duration::from_secs(1)).unwrap();
        assert!(event.is_some(), "Codex vendor press was not delivered");
        let stop = AtomicBool::new(false);
        let policy = ExecutionPolicy::default();
        policy.set(
            true,
            true,
            mi_test_support::epoch() - Duration::from_secs(1),
        );
        let (tx, rx) = std::sync::mpsc::sync_channel(2);
        execute_clicks(
            mi_test_support::epoch,
            &receiver,
            &plan,
            &stop,
            &policy,
            &AtomicU8::new(1),
            &AtomicBool::new(false),
            &routing,
            &tx,
            None,
            || {
                let next = event.take();
                if next.is_none() {
                    stop.store(true, Ordering::Release);
                }
                Ok(next)
            },
            || {
                session
                    .has_exclusive_vendor_link()
                    .then_some(())
                    .ok_or_else(|| "exclusive ownership missing".into())
            },
            |profile, binding, action, _| {
                mi_macos::SimulatedHostActionExecutor.execute(profile, binding, action)
            },
        );
        let receipt = rx.try_recv().unwrap();
        assert_eq!(receipt.profile_id, "local-codex");
        assert_eq!(receipt.detail, "codex/focus-input");
        assert_eq!(receipt.outcome, "simulated");
        link.close();
        assert!(
            receiver.next_timeout(Duration::from_secs(1)).is_err(),
            "lost owner must retire input"
        );
        assert!(receiver.next().is_err());
        assert!(rx.try_recv().is_err());
        bridge.shutdown(&runtime);
    }
    let mut context = RoutingContext::default();
    let protected = PinnedProfilePlan {
        actions: std::array::from_fn(|_| None),
        encoder_hold_action: None,
        ..custom
    };
    for mode in [
        SixLayerRoutingMode::Locked(Box::new(protected.clone())),
        SixLayerRoutingMode::ManualPinned(Box::new(protected)),
    ] {
        context.set_routing(mode, Some("com.openai.codex"));
        assert!(!context.accepts_layer1_vendor_fallback());
        assert!(context.resolve_control(&plan, 1, 0).is_none());
    }
}

#[test]
fn six_layer_connection_rejects_a_shared_vendor_link() {
    let (link, _writes) = mi_transport::MockLink::new();
    let transport = mi_transport::MockTransport::new(link);
    let target = TargetKeyboard {
        vendor_id: 0x303a,
        product_id: 0x8298,
        location_id: 1,
        usb_parent: 1,
        vendor_path: "synthetic".into(),
    };
    transport.set_devices(vec![HidCandidate {
        path: target.vendor_path.clone(),
        vid: target.vendor_id,
        pid: target.product_id,
        product: "Synthetic".into(),
        usage_page: 0xff00,
        usage: 1,
        usage_pairs: vec![],
        transport_hint: mi_transport::TransportHint::Usb,
        serial_number: None,
        location_id: Some(target.location_id),
    }]);
    assert!(matches!(
        connect(
            &transport,
            &target,
            &mi_transport::budget::DeviceBudgetRegistry::new(),
        ),
        Err(error) if error.contains("未取得 USB 专用接口独占")
    ));
}

#[test]
fn board_layers_route_by_physical_layer_regardless_of_foreground_app() {
    let plan = test_plan();
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let layer_one = PinnedProfilePlan {
        profile_id: "local-codex".into(),
        bundle_id: Some("com.openai.codex".into()),
        actions: std::array::from_fn(|_| None),
        encoder_hold_action: None,
    };
    let routing = Mutex::new(RoutingContext::default());
    routing.lock().unwrap().set_routing(
        SixLayerRoutingMode::BoardLayers {
            layer_one: Some(Box::new(layer_one)),
            layer_two: None,
            layer_three: None,
            layer_four: None,
        },
        Some("com.google.antigravity"),
    );
    send(&receiver, 27);
    let mut queued = Some(
        receiver
            .next_timeout(Duration::from_secs(1))
            .unwrap()
            .unwrap(),
    );
    routing.lock().unwrap().update(Some("com.deepseek.dsh"));
    send(&receiver, 7);
    let stop = AtomicBool::new(false);
    let policy = ExecutionPolicy::default();
    policy.set(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(1),
    );
    let observed = AtomicU8::new(1);
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    let mut dispatched = 0;
    thread::scope(|scope| {
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let stop_ref = &stop;
        scope.spawn(move || {
            if wait.recv_timeout(Duration::from_secs(5)).is_err() {
                stop_ref.store(true, Ordering::Release);
            }
        });
        execute_clicks(
            mi_test_support::epoch,
            &receiver,
            &plan,
            &stop,
            &policy,
            &observed,
            &AtomicBool::new(false),
            &routing,
            &tx,
            None,
            || match queued.take() {
                Some(ev) => Ok(Some(ev)),
                None => receiver.next_timeout(Duration::from_secs(1)),
            },
            || Ok(()),
            |profile, binding, action, _| {
                dispatched += 1;
                if dispatched == 2 {
                    stop.store(true, Ordering::Release);
                }
                mi_macos::SimulatedHostActionExecutor.execute(profile, binding, action)
            },
        );
        let _ = done.send(());
    });
    let receipts: Vec<_> = rx.try_iter().collect();
    assert_eq!(receipts.len(), 2);
    assert_eq!(receipts[0].profile_id, plan.hosts[1].profile_id);
    assert_eq!(receipts[0].detail, "dsh-desktop/browser");
    assert_eq!(receipts[1].profile_id, plan.hosts[0].profile_id);
    assert_eq!(receipts[1].detail, "antigravity/copy-conversation-id");
    assert_eq!(observed.load(Ordering::Acquire), 2);
    let mut ctx = routing.lock().unwrap();
    ctx.update(Some("com.apple.finder"));
    assert_eq!(
        ctx.effective_profile_id(&plan, 1).as_deref(),
        Some("local-codex")
    );
    assert_eq!(
        ctx.effective_profile_id(&plan, 2).as_deref(),
        Some(plan.hosts[0].profile_id.as_str())
    );
    assert_eq!(
        ctx.effective_profile_id(&plan, 3).as_deref(),
        Some(plan.hosts[1].profile_id.as_str())
    );
    assert!(ctx.effective_profile_id(&plan, 4).is_none());
}

#[test]
fn execute_clicks_ignores_retired_layer_and_stops_on_connection_loss() {
    let plan = test_plan();
    let ag_id = plan.hosts[0].profile_id.clone();
    let dsh_id = plan.hosts[1].profile_id.clone();

    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    receiver.arm().unwrap();
    send(&receiver, 0);
    send(&receiver, 20);
    send(&receiver, 40);
    send(&receiver, 21);

    let stop = AtomicBool::new(false);
    let policy = ExecutionPolicy::default();
    policy.set(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(1),
    );
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    let mut calls = Vec::new();
    let mut permit_calls = 0usize;

    execute_clicks(
        mi_test_support::epoch,
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &Mutex::new(RoutingContext::default()),
        &tx,
        None,
        || receiver.next_timeout(Duration::from_secs(1)),
        || {
            permit_calls += 1;
            if permit_calls <= 2 {
                Ok(())
            } else {
                Err("设备连接已结束".into())
            }
        },
        |profile, binding, _action, _epoch| {
            calls.push((profile.to_owned(), binding.to_owned()));
            mi_macos::HostActionReceipt {
                action_type: "open_app".into(),
                binding_id: binding.into(),
                detail: "ok".into(),
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "test".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert!(first.load(Ordering::Acquire));
    assert_eq!(observed.load(Ordering::Acquire), 3);
    assert_eq!(
        calls,
        vec![(ag_id, "AG00".into()), (dsh_id, "AG00".into()),]
    );
    assert_eq!(rx.try_iter().count(), 2);
    assert_eq!(receiver.failure().as_deref(), Some("设备连接已结束"));
}

#[test]
fn a_click_expiring_during_connection_check_does_not_stop_fresh_clicks() {
    let plan = test_plan();
    let dsh_id = plan.hosts[1].profile_id.clone();

    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    receiver.arm().unwrap();
    send(&receiver, 0);

    let clock = std::cell::Cell::new(mi_test_support::epoch());
    let stop = AtomicBool::new(false);
    let policy = ExecutionPolicy::default();
    policy.set(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(3),
    );
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    let mut calls = Vec::new();
    let mut permit_calls = 0;
    thread::scope(|scope| {
        let (cancel_tx, cancel_rx) = std::sync::mpsc::channel::<()>();
        let watchdog_stop = &stop;
        scope.spawn(move || {
            if cancel_rx.recv_timeout(Duration::from_secs(5)).is_err() {
                watchdog_stop.store(true, Ordering::Release);
            }
        });
        execute_clicks(
            || clock.get(),
            &receiver,
            &plan,
            &stop,
            &policy,
            &observed,
            &first,
            &Mutex::new(RoutingContext::default()),
            &tx,
            None,
            || {
                receiver.next_timeout(Duration::from_secs(1)).map(|event| {
                    event.map(|mut e| {
                        e.received_at = clock.get();
                        e
                    })
                })
            },
            || {
                permit_calls += 1;
                if permit_calls == 1 {
                    clock.set(clock.get() + Duration::from_millis(2100));
                    send(&receiver, 20);
                }
                Ok(())
            },
            |profile, binding, _, _| {
                calls.push((profile.to_owned(), binding.to_owned()));
                stop.store(true, Ordering::Release);
                mi_macos::HostActionReceipt {
                    action_type: "open_app".into(),
                    binding_id: binding.into(),
                    detail: "ok".into(),
                    outcome: "executed".into(),
                    profile_id: profile.into(),
                    target: "test".into(),
                    text_byte_len: None,
                    timestamp_ms: 1,
                }
            },
        );
        let _ = cancel_tx.send(());
    });
    assert_eq!(calls, vec![(dsh_id, "AG00".into())]);
    assert_eq!(permit_calls, 2);
    assert_eq!(rx.try_iter().count(), 1);
    assert!(receiver.failure().is_none());
}

#[test]
fn disable_then_enable_rejects_in_flight_request_and_accepts_new_input() {
    use mi_macos::{LiveHostActionExecutor, RecordingOsDriver};
    use std::sync::mpsc;

    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    let plan = test_plan();
    let now = mi_test_support::epoch();
    let policy = Arc::new(ExecutionPolicy::default());
    policy.set(true, true, now);
    let old_admission = policy.capture(now);
    policy.set(true, true, now + Duration::from_millis(1));
    assert_eq!(policy.capture(now).epoch, old_admission.epoch);
    let driver = RecordingOsDriver::new(true);
    let executor = Arc::new(LiveHostActionExecutor::new(driver.clone()));
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let (resume_tx, resume_rx) = mpsc::sync_channel(1);
    let (receipt_tx, receipt_rx) = mpsc::sync_channel(1);
    let worker_policy = Arc::clone(&policy);
    let worker_executor = Arc::clone(&executor);
    let worker = thread::spawn(move || {
        let stop = AtomicBool::new(false);
        let event = mi_transport::Activation {
            control: 0,
            layer_override: None,
            released: false,
            generation: receiver.generation().into(),
            received_sequence: 1,
            received_at: now,
        };
        let mut pending = Some(event);
        execute_clicks(
            mi_test_support::epoch,
            &receiver,
            &plan,
            &stop,
            &worker_policy,
            &AtomicU8::new(1),
            &AtomicBool::new(false),
            &Mutex::new(RoutingContext::default()),
            &receipt_tx,
            None,
            || {
                pending
                    .take()
                    .map(Some)
                    .ok_or_else(|| "test input exhausted".into())
            },
            || {
                entered_tx.send(()).unwrap();
                resume_rx.recv_timeout(Duration::from_secs(2)).unwrap();
                Ok(())
            },
            |profile, binding, action, admission| {
                let receipt = worker_executor.execute_when(profile, binding, action, || {
                    !stop.load(Ordering::Acquire)
                        && receiver.failure().is_none()
                        && worker_policy.admits(admission, action)
                });
                stop.store(true, Ordering::Release);
                receipt
            },
        );
    });
    entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    policy.set(false, true, now + Duration::from_millis(2));
    executor.stop_owned_actions().unwrap();
    policy.set(true, true, now + Duration::from_millis(3));
    resume_tx.send(()).unwrap();
    worker.join().unwrap();
    let receipt = receipt_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(receipt.outcome, "blocked");
    assert_eq!(receipt.detail, "input_retired");
    assert!(driver.events().is_empty());
    let action = ResolvedHostAction::OpenApp {
        bundle_id: "com.example.editor".into(),
    };
    let new_admission = policy.capture(now + Duration::from_millis(4));
    let receipt = executor.execute_when("new", "AG00", &action, || {
        policy.admits(new_admission, &action)
    });
    assert_eq!(receipt.outcome, "executed");
    assert!(!driver.events().is_empty());
}

#[test]
fn disable_then_enable_discards_queued_old_input_before_execution() {
    use mi_macos::{LiveHostActionExecutor, RecordingOsDriver};

    let receiver = UserCommandReceiver::bind().unwrap();
    let plan = test_plan();
    let now = mi_test_support::epoch();
    let policy = ExecutionPolicy::default();
    policy.set(true, true, now);
    let mut pending = std::collections::VecDeque::from([
        mi_transport::Activation {
            control: 7,
            layer_override: None,
            released: false,
            generation: receiver.generation().into(),
            received_sequence: 1,
            received_at: now,
        },
        mi_transport::Activation {
            control: 7,
            layer_override: None,
            released: false,
            generation: receiver.generation().into(),
            received_sequence: 2,
            received_at: now + Duration::from_millis(3),
        },
    ]);
    let driver = RecordingOsDriver::new(true);
    let executor = LiveHostActionExecutor::new(driver.clone());
    policy.set(false, true, now + Duration::from_millis(1));
    executor.stop_owned_actions().unwrap();
    policy.set(true, true, now + Duration::from_millis(2));
    let stop = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    let mut executed = 0;
    execute_clicks(
        mi_test_support::epoch,
        &receiver,
        &plan,
        &stop,
        &policy,
        &AtomicU8::new(1),
        &AtomicBool::new(false),
        &Mutex::new(RoutingContext::default()),
        &tx,
        None,
        || {
            pending
                .pop_front()
                .map(Some)
                .ok_or_else(|| "test input exhausted".into())
        },
        || Ok(()),
        |profile, binding, action, admission| {
            assert_eq!(admission.received_at, now + Duration::from_millis(3));
            assert!(driver.events().is_empty());
            executed += 1;
            let receipt = executor.execute_when(profile, binding, action, || {
                !stop.load(Ordering::Acquire)
                    && receiver.failure().is_none()
                    && policy.admits(admission, action)
            });
            stop.store(true, Ordering::Release);
            receipt
        },
    );
    assert_eq!(executed, 1);
    assert_eq!(rx.try_iter().count(), 1);
    assert!(!driver.events().is_empty());
    assert!(receiver.failure().is_none());
}
