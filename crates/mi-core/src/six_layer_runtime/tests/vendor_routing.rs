use super::*;

#[test]
fn disjoint_pressed_mask_ignores_other_layer_releases_and_codex_layer_never_emits_host_activation()
{
    use mi_proto::Framer;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (link, _) = mi_transport::MockLink::new();
    let session = {
        let _entered = runtime.enter();
        DeviceSession::new(
            link.clone(),
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig::default(),
        )
    };
    let mut running = RunningSixLayer::isolated(session.clone(), dir.path());
    running.receiver.arm().unwrap();
    running.attach_test_vendor_session(&runtime, session);

    let framer = mi_proto::NativeFramer::default();
    for packet in [
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":1}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG12","act":0}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":1}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG00","act":0}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG00","act":1}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG00","act":0}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":0}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":1}}"#,
        r#"{"m":"v.oai.hid","p":{"k":"AG06","act":0}}"#,
    ] {
        let mut line = packet.to_string();
        line.push('\n');
        for frame in framer.encode(line.as_bytes()).unwrap() {
            link.inject.send(frame).unwrap();
        }
    }

    let mut controls = Vec::new();
    running.bridge_observer().received(9);
    while let Some(ev) = running.receiver.next().unwrap() {
        controls.push(ev.control);
    }
    assert_eq!(controls, vec![0, 0]);
    running.shutdown(&runtime).unwrap();
}

#[test]
fn shared_vendor_bridge_rotates_after_shutting_down_seized_session_without_sleep_and_retire_takes_session(
) {
    use mi_proto::Framer;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let make_rpc_session = |rt: &tokio::runtime::Runtime| {
        let (link, mut writes) = mi_transport::MockLink::new();
        let inject = link.inject.clone();
        let session = {
            let _entered = rt.enter();
            DeviceSession::new(
                link.clone(),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig {
                    timeout: Duration::from_secs(2),
                    interval: Duration::ZERO,
                },
            )
        };
        rt.spawn(async move {
                let mut in_framer = mi_proto::NativeFramer::default();
                let out_framer = mi_proto::NativeFramer::default();
                while let Some(report) = writes.recv().await {
                    let Ok(messages) = in_framer.feed(&report) else {
                        break;
                    };
                    for msg in messages {
                        let Ok(req) = serde_json::from_slice::<serde_json::Value>(&msg) else {
                            continue;
                        };
                        let result_val = if req["method"].as_str() == Some("v.oai.thstatus") {
                            serde_json::Value::Null
                        } else {
                            serde_json::json!({"version": "0.6.3", "profile_index": 1, "layer_index": 1})
                        };
                        let reply = serde_json::json!({
                            "id": req["id"],
                            "result": result_val
                        });
                        let mut wire = reply.to_string();
                        wire.push('\n');
                        for frame in out_framer.encode(wire.as_bytes()).unwrap() {
                            let _ = inject.send(frame);
                        }
                    }
                }
            });
        (link, session)
    };

    let (link1, session1) = make_rpc_session(&runtime);
    runtime.block_on(async {
        for _ in 0..900 {
            session1
                .request(mi_proto::Method::DeviceStatus, serde_json::Value::Null)
                .await
                .unwrap();
        }
    });
    assert_eq!(session1.request_count(), 900);

    let (link2, session2) = make_rpc_session(&runtime);
    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    receiver.arm().unwrap();

    let framer = mi_proto::NativeFramer::default();
    let mut press_line = r#"{"m":"v.oai.hid","p":{"k":"AG06","act":1}}"#.to_string();
    press_line.push('\n');

    let mut bridge = VendorBridge::new(Some(session1.clone()));

    let old_for_check = session1.clone();
    let reopen_session = session2.clone();
    let reopened_flag = Arc::new(AtomicBool::new(false));
    let reopened_flag_inner = Arc::clone(&reopened_flag);
    let rotation_started = mi_test_support::Latency::start();

    let routing = Arc::new(Mutex::new(RoutingContext::default()));
    bridge.spawn_with_reopen(
        &runtime,
        Some(session1.clone()),
        Arc::clone(&receiver),
        routing,
        true,
        move || {
            assert!(old_for_check.is_disconnected());
            reopened_flag_inner.store(true, Ordering::Release);
            let next = reopen_session.clone();
            async move { Some(next) }
        },
    );

    bridge.observer.until(|| {
        bridge
            .session_snapshot()
            .is_some_and(|s| s.id == session2.id)
    });
    assert!(reopened_flag.load(Ordering::Acquire));
    assert!(rotation_started.elapsed() < Duration::from_millis(500));
    assert!(session1.is_disconnected());
    let _ = link1;

    for frame in framer.encode(press_line.as_bytes()).unwrap() {
        link2.inject.send(frame).unwrap();
    }
    assert_eq!(
        receiver
            .next_timeout(Duration::from_secs(1))
            .unwrap()
            .unwrap()
            .control,
        0
    );
    let entries = vec![OaiKeyStatusEntry::new("AG06", 0x22c55e)];
    bridge.queue_session_lighting("digest-backoff", &entries);
    bridge
        .observer
        .until(|| bridge.retry_not_before.lock().unwrap().is_some());
    assert!(bridge.retry_not_before.lock().unwrap().is_some());
    assert!(!bridge.needs_lighting_sync());

    bridge.retire();
    assert!(bridge.session_snapshot().is_none());
    bridge.shutdown(&runtime);
}

#[test]
fn locked_and_manual_pinned_modes_route_layers_two_to_four_and_layer_one_vendor_fallback() {
    use mi_proto::Framer;

    let plan = test_plan();
    let ag_id = plan.hosts[0].profile_id.clone();
    let pinned_actions = plan.hosts[0].actions.clone();
    assert!(pinned_actions[0].is_some());
    assert!(pinned_actions[7].is_some());
    assert!(pinned_actions[15].is_some());
    let expected_slot15_binding = CONTROL_BINDINGS[15].to_string();
    let pinned = PinnedProfilePlan {
        profile_id: ag_id.clone(),
        bundle_id: Some("com.google.antigravity".into()),
        actions: pinned_actions,
        encoder_hold_action: plan.hosts[0].encoder_hold_action.clone(),
    };

    let routing = Arc::new(Mutex::new(RoutingContext::default()));
    {
        let mut ctx = routing.lock().unwrap();
        ctx.set_routing(
            SixLayerRoutingMode::Locked(Box::new(pinned.clone())),
            Some("com.google.antigravity"),
        );
        assert!(!ctx.update(Some("com.openai.codex")));
        assert!(!ctx.update(Some("com.deepseek.dsh")));
        assert_eq!(
            ctx.effective_profile_id(&plan, 1).as_deref(),
            Some(ag_id.as_str())
        );
        assert_eq!(
            ctx.effective_profile_id(&plan, 3).as_deref(),
            Some(ag_id.as_str())
        );
    }

    let receiver = Arc::new(UserCommandReceiver::bind().unwrap());
    receiver.arm().unwrap();
    send(&receiver, 0);
    send(&receiver, 27);
    send(&receiver, 55);
    let mut pending = (0..3)
        .map(|_| {
            receiver
                .next_timeout(Duration::from_secs(1))
                .unwrap()
                .unwrap()
        })
        .collect::<Vec<_>>()
        .into_iter();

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
    let mut dispatched = Vec::new();

    execute_clicks(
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
        || {
            let next = Ok(pending.next());
            if matches!(&next, Ok(None)) {
                stop.store(true, Ordering::Release);
            }
            next
        },
        || Ok(()),
        |profile, binding, _action, _epoch| {
            dispatched.push((profile.to_owned(), binding.to_owned()));
            mi_macos::HostActionReceipt {
                action_type: "open_app".into(),
                binding_id: binding.into(),
                detail: "ok".into(),
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "com.google.antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
        dispatched,
        vec![
            (ag_id.clone(), "AG00".into()),
            (ag_id.clone(), "AG07".into()),
            (ag_id.clone(), expected_slot15_binding),
        ]
    );
    assert_eq!(rx.try_iter().count(), 3);

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (link, _writes) = mi_transport::MockLink::new();
    let session = {
        let _entered = runtime.enter();
        DeviceSession::new(
            link.clone(),
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig {
                timeout: Duration::from_secs(1),
                interval: Duration::ZERO,
            },
        )
    };
    let mut bridge = VendorBridge::new(Some(session.clone()));
    bridge.spawn_with_reopen(
        &runtime,
        Some(session),
        Arc::clone(&receiver),
        Arc::clone(&routing),
        true,
        || async { None },
    );
    let framer = mi_proto::NativeFramer::default();
    let mut oai_press = r#"{"m":"v.oai.hid","p":{"k":"AG00","act":1}}"#.to_string();
    oai_press.push('\n');
    for frame in framer.encode(oai_press.as_bytes()).unwrap() {
        link.inject.send(frame).unwrap();
    }
    let mut vendor_controls = vec![
        receiver
            .next_timeout(Duration::from_secs(1))
            .unwrap()
            .unwrap()
            .control,
    ];
    vendor_controls.extend(receiver.take().unwrap().into_iter().map(|e| e.control));
    assert_eq!(vendor_controls, vec![0]);
    bridge.retire();
    bridge.shutdown(&runtime);

    routing.lock().unwrap().set_routing(
        SixLayerRoutingMode::ManualPinned(Box::new(pinned)),
        Some("com.deepseek.dsh"),
    );
    send(&receiver, 20);
    let mut pending = (0..1)
        .map(|_| {
            receiver
                .next_timeout(Duration::from_secs(1))
                .unwrap()
                .unwrap()
        })
        .collect::<Vec<_>>()
        .into_iter();
    stop.store(false, Ordering::Release);
    let mut manual_dispatched = Vec::new();
    execute_clicks(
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
        || {
            let next = Ok(pending.next());
            if matches!(&next, Ok(None)) {
                stop.store(true, Ordering::Release);
            }
            next
        },
        || Ok(()),
        |profile, binding, _action, _epoch| {
            manual_dispatched.push((profile.to_owned(), binding.to_owned()));
            mi_macos::HostActionReceipt {
                action_type: "open_app".into(),
                binding_id: binding.into(),
                detail: "ok".into(),
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "com.google.antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );
    assert_eq!(manual_dispatched, vec![(ag_id, "AG00".into())]);
}
