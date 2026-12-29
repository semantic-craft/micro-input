use super::*;

#[test]
fn interleaved_karabiner_l2_and_vendor_l1_and_expired_l1_never_misroute() {
    let plan = test_plan();
    let ag_id = plan.hosts[0].profile_id.clone();
    let custom_codex = PinnedProfilePlan {
        profile_id: "local-codex".into(),
        bundle_id: Some("com.openai.codex".into()),
        actions: std::array::from_fn(|i| {
            (i == 0).then(|| ResolvedHostAction::OpenApp {
                bundle_id: "com.openai.codex".into(),
            })
        }),
        encoder_hold_action: None,
    };
    let routing = Mutex::new(RoutingContext {
        mode: SixLayerRoutingMode::BoardLayers {
            layer_one: Some(Box::new(custom_codex)),
            layer_two: None,
            layer_three: None,
            layer_four: None,
        },
        bundle_id: None,
    });

    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    assert!(!receiver.push_layer1_vendor_activation(20));

    let mut received_events = Vec::new();
    send(&receiver, 0);
    let deadline = Instant::now() + Duration::from_secs(2);
    while received_events.is_empty() && Instant::now() < deadline {
        if let Some(ev) = receiver.next().unwrap() {
            received_events.push(ev);
        } else {
            thread::sleep(Duration::from_millis(2));
        }
    }
    assert_eq!(received_events.len(), 1);
    assert_eq!(received_events[0].control, 0);
    assert_eq!(received_events[0].layer_override, None);

    let mut mask = 0u64;
    let ag00 = mi_session::ReceivedNotification {
        ingress_sequence: 1,
        notification: mi_proto::HostNotification::Unknown(
            serde_json::from_str(r#"{"m":"v.oai.hid","p":{"k":"AG00","act":1}}"#).unwrap(),
        ),
    };
    handle_vendor_slot_notification(&ag00, &mut mask, &receiver, true);
    let l1_event = receiver
        .next()
        .unwrap()
        .expect("AG00 vendor notification must queue L1 activation");
    assert_eq!(l1_event.control, 0);
    assert_eq!(l1_event.layer_override, Some(1));

    let now = Instant::now();
    let policy = ExecutionPolicy::default();
    policy.set(true, true, now);
    let expired_l1 = mi_transport::Activation {
        control: 0,
        layer_override: Some(1),
        released: false,
        generation: receiver.generation().into(),
        received_sequence: 3,
        received_at: now - Duration::from_secs(1),
    };
    let fresh_l2 = mi_transport::Activation {
        control: 0,
        layer_override: None,
        released: false,
        generation: receiver.generation().into(),
        received_sequence: 4,
        received_at: now + Duration::from_millis(1),
    };
    let mut queue = std::collections::VecDeque::from([
        mi_transport::Activation {
            received_at: now,
            ..received_events.remove(0)
        },
        mi_transport::Activation {
            received_at: now,
            ..l1_event
        },
        expired_l1,
        fresh_l2,
    ]);

    let stop = AtomicBool::new(false);
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(8);
    let mut calls = Vec::new();
    execute_clicks(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match queue.pop_front() {
            Some(ev) => Ok(Some(ev)),
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, _action, _admission| {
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
    assert_eq!(
        calls,
        vec![
            (ag_id.clone(), "AG00".into()),
            ("local-codex".into(), "AG00".into()),
            (ag_id, "AG00".into()),
        ]
    );
}

#[test]
fn vendor_pressed_mask_keeps_ag00_ag06_act06_and_radial_disjoint() {
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let mut mask = 0u64;
    let mut send_vendor = |json: &str| {
        let received = mi_session::ReceivedNotification {
            ingress_sequence: 1,
            notification: mi_proto::HostNotification::Unknown(serde_json::from_str(json).unwrap()),
        };
        handle_vendor_slot_notification(&received, &mut mask, &receiver, true);
    };

    send_vendor(r#"{"m":"v.oai.hid","p":{"k":"AG00","act":1}}"#);
    send_vendor(r#"{"m":"v.oai.hid","p":{"k":"AG06","act":1}}"#);
    send_vendor(r#"{"m":"v.oai.hid","p":{"k":"ACT06","act":1}}"#);
    send_vendor(r#"{"m":"v.oai.hid","p":{"k":"AG06","act":0}}"#);
    send_vendor(r#"{"m":"v.oai.hid","p":{"k":"AG00","act":1}}"#);
    send_vendor(r#"{"m":"v.oai.hid","p":{"k":"AG00","act":0}}"#);
    send_vendor(r#"{"m":"v.oai.hid","p":{"k":"AG00","act":1}}"#);
    send_vendor(r#"{"m":"v.oai.rad","p":{"a":0.75,"d":0.8}}"#);
    send_vendor(r#"{"m":"v.oai.rad","p":{"a":0.25,"d":0.8}}"#);
    send_vendor(r#"{"m":"v.oai.rad","p":{"a":0.25,"d":0.1}}"#);
    send_vendor(r#"{"m":"v.oai.rad","p":{"a":0.25,"d":0.8}}"#);

    let mut events = Vec::new();
    while let Some(ev) = receiver.next().unwrap() {
        events.push((ev.control, ev.layer_override));
    }
    assert_eq!(
        events,
        vec![
            (0, Some(1)),
            (0, None),
            (6, Some(1)),
            (0, Some(1)),
            (16, Some(1)),
            (18, Some(1)),
        ]
    );
}

#[test]
fn enc_clk_press_and_release_edges_emit_input_events_across_l1_vendor_and_l2_l3_karabiner() {
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let mut mask = 0u64;
    let send_vendor = |raw: &str, mask: &mut u64| {
        let received = mi_session::ReceivedNotification {
            ingress_sequence: 1,
            notification: mi_proto::HostNotification::Unknown(serde_json::from_str(raw).unwrap()),
        };
        handle_vendor_slot_notification(&received, mask, &receiver, true);
    };

    send_vendor(
        r#"{"m":"v.oai.hid","p":{"k":"ENC_CLK","act":1}}"#,
        &mut mask,
    );
    send_vendor(
        r#"{"m":"v.oai.hid","p":{"k":"ENC_CLK","act":0}}"#,
        &mut mask,
    );
    send_vendor(
        r#"{"m":"v.oai.hid","p":{"k":"ENC_CLK","act":0}}"#,
        &mut mask,
    );

    let l1_press = receiver.next().unwrap().expect("L1 ENC_CLK press");
    let l1_release = receiver.next().unwrap().expect("L1 ENC_CLK release");
    assert!(receiver.next().unwrap().is_none());

    let l1_press_input = activation_to_input_event(&l1_press, 7).unwrap();
    let l1_release_input = activation_to_input_event(&l1_release, 7).unwrap();
    assert_eq!(l1_press_input.binding_id.as_deref(), Some("ENC_CLK"));
    assert_eq!(l1_press_input.board_layer, Some(1));
    assert_eq!(l1_press_input.kind, mi_session::InputEventKind::Pressed);
    assert_eq!(l1_release_input.binding_id.as_deref(), Some("ENC_CLK"));
    assert_eq!(l1_release_input.board_layer, Some(1));
    assert_eq!(l1_release_input.kind, mi_session::InputEventKind::Released);

    for &(control_id, expected_layer) in &[(15u8, 2u8), (35u8, 3u8), (55u8, 4u8)] {
        let sock = std::os::unix::net::UnixDatagram::unbound().unwrap();
        let press_payload = serde_json::to_vec(&mi_transport::ActivationPayload::new(
            receiver.generation(),
            control_id,
        ))
        .unwrap();
        let release_payload = serde_json::to_vec(&mi_transport::ActivationPayload::new_release(
            receiver.generation(),
            control_id,
        ))
        .unwrap();
        sock.send_to(&press_payload, receiver.path()).unwrap();
        sock.send_to(&release_payload, receiver.path()).unwrap();

        let wait_next = |label: &str| {
            let deadline = Instant::now() + Duration::from_millis(500);
            loop {
                if let Some(ev) = receiver.next().unwrap() {
                    return ev;
                }
                assert!(Instant::now() < deadline, "timed out waiting for {label}");
                thread::sleep(Duration::from_millis(2));
            }
        };

        let press = wait_next("Karabiner ENC_CLK press");
        let release = wait_next("Karabiner ENC_CLK release");
        assert!(!press.released);
        assert!(release.released);
        let press_ev = activation_to_input_event(&press, 9).unwrap();
        let release_ev = activation_to_input_event(&release, 9).unwrap();
        assert_eq!(press_ev.binding_id.as_deref(), Some("ENC_CLK"));
        assert_eq!(press_ev.board_layer, Some(expected_layer));
        assert_eq!(press_ev.kind, mi_session::InputEventKind::Pressed);
        assert_eq!(release_ev.binding_id.as_deref(), Some("ENC_CLK"));
        assert_eq!(release_ev.board_layer, Some(expected_layer));
        assert_eq!(release_ev.kind, mi_session::InputEventKind::Released);
    }
}

#[test]
fn six_layer_encoder_hold_opens_model_picker_navigates_and_confirms_without_short_press_leak() {
    let receiver = UserCommandReceiver::bind().unwrap();
    let mut plan = test_plan();
    plan.hosts[0].actions[15] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "submit".into(),
    });
    plan.hosts[0].actions[19] = None;
    plan.hosts[0].encoder_hold_action = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "model-picker-open".into(),
    });
    let ag_profile_id = plan.hosts[0].profile_id.clone();

    let base = Instant::now() - Duration::from_millis(100);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 15, false, base)),
        Some(mk_ev(2, 15, true, base + Duration::from_millis(380))),
        Some(mk_ev(3, 14, false, base + Duration::from_millis(400))),
        Some(mk_ev(4, 19, false, base + Duration::from_millis(420))),
        None,
        Some(mk_ev(5, 15, false, base + Duration::from_millis(450))),
        Some(mk_ev(6, 15, true, base + Duration::from_millis(520))),
        Some(mk_ev(7, 15, false, base + Duration::from_millis(560))),
        Some(mk_ev(8, 15, true, base + Duration::from_millis(620))),
    ]);

    let mut dispatched = Vec::new();

    execute_clicks_with_encoder_picker(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            Some(None) => Ok(None),
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let cmd = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    format!("{adapter}:{command}")
                }
                other => format!("{other:?}"),
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd.clone()));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: cmd,
                outcome: "delivered".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
        dispatched,
        vec![
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:model-picker-open".into(),
            ),
            (
                ag_profile_id.clone(),
                "AG14".into(),
                "antigravity:model-picker-next".into(),
            ),
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:model-picker-confirm".into(),
            ),
            (ag_profile_id, "ENC_CLK".into(), "antigravity:submit".into(),),
        ]
    );
}

#[test]
fn six_layer_custom_and_unassigned_encoder_hold_and_live_board_layer_override() {
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let mut stale_plan = test_plan();
    stale_plan.hosts[0].encoder_hold_action = None;
    stale_plan.hosts[0].actions[15] = Some(ResolvedHostAction::OpenUrl {
        url: "https://stale.example/slot15".into(),
    });

    let base = Instant::now() - Duration::from_millis(100);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut l2_unassigned_actions: [Option<ResolvedHostAction>; SLOTS_PER_LAYER] =
        std::array::from_fn(|_| None);
    l2_unassigned_actions[15] = Some(ResolvedHostAction::OpenUrl {
        url: "https://live.example/immediate-short".into(),
    });
    let l2_unassigned = PinnedProfilePlan {
        profile_id: "live-ag".into(),
        bundle_id: Some("com.google.antigravity".into()),
        actions: l2_unassigned_actions,
        encoder_hold_action: None,
    };
    let routing = Mutex::new(RoutingContext::default());
    routing.lock().unwrap().set_routing(
        SixLayerRoutingMode::BoardLayers {
            layer_one: None,
            layer_two: Some(Box::new(l2_unassigned)),
            layer_three: None,
            layer_four: None,
        },
        None,
    );
    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 15, false, base)),
        Some(mk_ev(2, 15, true, base + Duration::from_millis(500))),
    ]);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);
    let mut dispatched = Vec::new();
    execute_clicks_with_encoder_picker(
        &receiver,
        &stale_plan,
        &stop,
        &policy,
        &AtomicU8::new(1),
        &AtomicBool::new(false),
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            _ => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _| {
            dispatched.push((profile.to_owned(), binding.to_owned(), action.clone()));
            mi_macos::HostActionReceipt {
                action_type: "url".into(),
                binding_id: binding.into(),
                detail: format!("{action:?}"),
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "host".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );
    assert_eq!(
        dispatched,
        vec![(
            "live-ag".into(),
            "ENC_CLK".into(),
            ResolvedHostAction::OpenUrl {
                url: "https://live.example/immediate-short".into(),
            },
        )]
    );

    let mut custom_actions: [Option<ResolvedHostAction>; SLOTS_PER_LAYER] =
        std::array::from_fn(|_| None);
    custom_actions[14] = Some(ResolvedHostAction::OpenUrl {
        url: "https://custom.example/cw".into(),
    });
    custom_actions[15] = Some(ResolvedHostAction::OpenUrl {
        url: "https://custom.example/short".into(),
    });
    let locked_custom = PinnedProfilePlan {
        profile_id: "custom-figma".into(),
        bundle_id: None,
        actions: custom_actions,
        encoder_hold_action: Some(ResolvedHostAction::OpenUrl {
            url: "https://custom.example/hold".into(),
        }),
    };
    assert!(locked_custom.has_any_action());
    routing.lock().unwrap().set_routing(
        SixLayerRoutingMode::Locked(Box::new(locked_custom)),
        Some("com.figma.Desktop"),
    );
    let mut steps2 = std::collections::VecDeque::from([
        Some(mk_ev(10, 15, false, base)),
        Some(mk_ev(11, 15, true, base + Duration::from_millis(400))),
        Some(mk_ev(12, 14, false, base + Duration::from_millis(430))),
    ]);
    let stop2 = AtomicBool::new(false);
    let mut dispatched2 = Vec::new();
    execute_clicks_with_encoder_picker(
        &receiver,
        &stale_plan,
        &stop2,
        &policy,
        &AtomicU8::new(1),
        &AtomicBool::new(false),
        &routing,
        &tx,
        None,
        || match steps2.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            _ => {
                stop2.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _| {
            dispatched2.push((profile.to_owned(), binding.to_owned(), action.clone()));
            mi_macos::HostActionReceipt {
                action_type: "url".into(),
                binding_id: binding.into(),
                detail: format!("{action:?}"),
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "host".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );
    assert_eq!(
        dispatched2,
        vec![
            (
                "custom-figma".into(),
                "ENC_CLK".into(),
                ResolvedHostAction::OpenUrl {
                    url: "https://custom.example/hold".into(),
                },
            ),
            (
                "custom-figma".into(),
                "AG14".into(),
                ResolvedHostAction::OpenUrl {
                    url: "https://custom.example/cw".into(),
                },
            ),
        ]
    );
}

#[test]
fn six_layer_v090_short_press_enc_clk_opens_model_picker_and_second_short_press_confirms() {
    let receiver = UserCommandReceiver::bind().unwrap();
    let plan = test_plan();
    let ag_profile_id = plan.hosts[0].profile_id.clone();

    let base = Instant::now() - Duration::from_millis(100);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 15, false, base)),
        Some(mk_ev(2, 15, true, base + Duration::from_millis(50))),
        Some(mk_ev(3, 14, false, base + Duration::from_millis(100))),
        Some(mk_ev(4, 15, false, base + Duration::from_millis(150))),
        Some(mk_ev(5, 15, true, base + Duration::from_millis(200))),
    ]);

    let mut dispatched = Vec::new();

    execute_clicks_with_encoder_picker(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            Some(None) => Ok(None),
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let cmd = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    format!("{adapter}:{command}")
                }
                other => format!("{other:?}"),
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd.clone()));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: cmd,
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
        dispatched,
        vec![
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:search".into(),
            ),
            (
                ag_profile_id.clone(),
                "AG14".into(),
                "antigravity:search-next".into(),
            ),
            (
                ag_profile_id,
                "ENC_CLK".into(),
                "antigravity:search-confirm".into(),
            ),
        ]
    );
}

#[test]
fn six_layer_v090_long_hold_enc_clk_opens_search_and_second_short_press_confirms() {
    let receiver = UserCommandReceiver::bind().unwrap();
    let plan = test_plan();
    let ag_profile_id = plan.hosts[0].profile_id.clone();

    let base = Instant::now() - Duration::from_millis(100);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 15, false, base)),
        Some(mk_ev(2, 15, true, base + Duration::from_millis(380))),
        Some(mk_ev(3, 14, false, base + Duration::from_millis(420))),
        Some(mk_ev(4, 15, false, base + Duration::from_millis(460))),
        Some(mk_ev(5, 15, true, base + Duration::from_millis(500))),
    ]);

    let mut dispatched = Vec::new();

    execute_clicks_with_encoder_picker(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            Some(None) => Ok(None),
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let cmd = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    format!("{adapter}:{command}")
                }
                other => format!("{other:?}"),
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd.clone()));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: cmd,
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
        dispatched,
        vec![
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:search".into(),
            ),
            (
                ag_profile_id.clone(),
                "AG14".into(),
                "antigravity:search-next".into(),
            ),
            (
                ag_profile_id,
                "ENC_CLK".into(),
                "antigravity:search-confirm".into(),
            ),
        ]
    );
}

#[test]
fn six_layer_v090_holding_search_while_model_picker_active_sends_esc_then_search() {
    let receiver = UserCommandReceiver::bind().unwrap();
    let plan = test_plan();
    let ag_profile_id = plan.hosts[0].profile_id.clone();

    let base = Instant::now() - Duration::from_millis(100);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 14, false, base)),
        Some(mk_ev(2, 15, false, base + Duration::from_millis(100))),
        Some(mk_ev(3, 15, true, base + Duration::from_millis(480))),
    ]);

    let mut dispatched = Vec::new();

    execute_clicks_with_encoder_picker(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            Some(None) => Ok(None),
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let cmd = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    format!("{adapter}:{command}")
                }
                other => format!("{other:?}"),
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd.clone()));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: cmd,
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
        dispatched,
        vec![
            (
                ag_profile_id.clone(),
                "AG14".into(),
                "antigravity:model-picker-next".into(),
            ),
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:model-picker-cancel".into(),
            ),
            (ag_profile_id, "ENC_CLK".into(), "antigravity:search".into(),),
        ]
    );
}

#[test]
fn six_layer_foreground_app_switch_cancels_model_picker_on_idle_tick() {
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let plan = test_plan();

    let base = Instant::now() - Duration::from_millis(100);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut step = 0;
    let mut dispatched = Vec::new();

    execute_clicks_with_encoder_picker(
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
            step += 1;
            match step {
                1 => Ok(Some(mk_ev(1, 14, false, base))),
                2 => {
                    routing.lock().unwrap().update(Some("com.apple.Safari"));
                    Ok(None)
                }
                _ => {
                    stop.store(true, Ordering::Release);
                    Ok(None)
                }
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let cmd = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    format!("{adapter}:{command}")
                }
                other => format!("{other:?}"),
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd.clone()));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: cmd,
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );
}

#[test]
fn six_layer_due_hold_timer_fires_search_and_transitions_from_model_picker() {
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let plan = test_plan();
    let ag_profile_id = plan.hosts[0].profile_id.clone();

    let policy = ExecutionPolicy::default();
    policy.set(true, true, Instant::now() - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let now = Instant::now();
    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 14, false, now)),
        Some(mk_ev(2, 15, false, now)),
        None,
        Some(mk_ev(3, 15, true, now)),
    ]);

    let mut dispatched = Vec::new();
    let mut slept_for_hold = false;

    execute_clicks_with_encoder_picker(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => {
                let mut ev = ev;
                ev.received_at = Instant::now();
                Ok(Some(ev))
            }
            Some(None) => {
                if !slept_for_hold {
                    slept_for_hold = true;
                    thread::sleep(Duration::from_millis(360));
                }
                Ok(None)
            }
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let cmd = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    format!("{adapter}:{command}")
                }
                other => format!("{other:?}"),
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd.clone()));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: cmd,
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
        dispatched,
        vec![
            (
                ag_profile_id.clone(),
                "AG14".into(),
                "antigravity:model-picker-next".into(),
            ),
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:model-picker-cancel".into(),
            ),
            (ag_profile_id, "ENC_CLK".into(), "antigravity:search".into()),
        ]
    );
}

#[test]
fn six_layer_sector_press_during_search_overlay_cancels_overlay() {
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let mut plan = test_plan();
    plan.hosts[0].actions[19] = Some(ResolvedHostAction::Shortcut {
        key: "]".into(),
        key_code: 30,
        modifiers: vec!["command".into()],
        target_bundle_id: Some("com.google.antigravity".into()),
    });
    let ag_profile_id = plan.hosts[0].profile_id.clone();

    let base = Instant::now() - Duration::from_millis(500);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, _rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 15, false, base)),
        Some(mk_ev(2, 15, true, base + Duration::from_millis(450))),
        None,
        Some(mk_ev(3, 19, false, base + Duration::from_millis(500))),
        Some(mk_ev(4, 14, false, base + Duration::from_millis(550))),
    ]);

    let mut dispatched = Vec::new();

    execute_clicks_with_encoder_picker(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            Some(None) => Ok(None),
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let cmd = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    format!("{adapter}:{command}")
                }
                other => format!("{other:?}"),
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd.clone()));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail: cmd,
                outcome: "executed".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
            dispatched,
            vec![
                (
                    ag_profile_id.clone(),
                    "ENC_CLK".into(),
                    "antigravity:search".into(),
                ),
                (
                    ag_profile_id.clone(),
                    "AG18".into(),
                    "Shortcut { key: \"]\", key_code: 30, modifiers: [\"command\"], target_bundle_id: Some(\"com.google.antigravity\") }".into(),
                ),
                (
                    ag_profile_id,
                    "AG14".into(),
                    "antigravity:model-picker-next".into(),
                ),
            ]
        );
}

#[test]
fn six_layer_idle_turn_activates_model_picker_and_reopened_confirm_preserves_session() {
    assert_closed_picker_fallback(
        "model-picker-prev",
        "model-picker-confirm",
        "model-picker-already-closed",
    );
}

#[test]
fn six_layer_closed_subagent_confirm_falls_back_once() {
    assert_closed_picker_fallback(
        "subagent-prev",
        "subagent-confirm",
        "subagent-picker-already-closed",
    );
}

fn assert_closed_picker_fallback(open: &str, confirm: &str, closed: &str) {
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    let mut plan = test_plan();
    plan.hosts[0].actions[13] = Some(ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: open.into(),
    });
    let ag_profile_id = plan.hosts[0].profile_id.clone();

    let base = Instant::now() - Duration::from_millis(200);
    let policy = ExecutionPolicy::default();
    policy.set(true, true, base - Duration::from_secs(1));
    let routing = Mutex::new(RoutingContext::default());
    let observed = AtomicU8::new(1);
    let first = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let (tx, rx) = std::sync::mpsc::sync_channel(16);

    let gen: String = receiver.generation().into();
    let mk_ev = |seq: u64, control: u8, released: bool, at: Instant| mi_transport::Activation {
        control,
        layer_override: None,
        released,
        generation: gen.clone(),
        received_sequence: seq,
        received_at: at,
    };

    let mut steps = std::collections::VecDeque::from([
        Some(mk_ev(1, 13, false, base)),
        None,
        Some(mk_ev(2, 15, false, base + Duration::from_millis(60))),
        Some(mk_ev(3, 15, true, base + Duration::from_millis(100))),
        Some(mk_ev(4, 14, false, base + Duration::from_millis(140))),
        Some(mk_ev(5, 15, false, base + Duration::from_millis(180))),
        Some(mk_ev(6, 15, true, base + Duration::from_millis(220))),
        Some(mk_ev(7, 15, false, base + Duration::from_millis(260))),
        Some(mk_ev(8, 14, false, base + Duration::from_millis(300))),
        Some(mk_ev(9, 15, true, base + Duration::from_millis(340))),
    ]);

    let mut dispatched = Vec::new();
    let mut already_closed_first_confirm = true;

    execute_clicks_with_encoder_picker(
        &receiver,
        &plan,
        &stop,
        &policy,
        &observed,
        &first,
        &routing,
        &tx,
        None,
        || match steps.pop_front() {
            Some(Some(ev)) => Ok(Some(ev)),
            Some(None) => Ok(None),
            None => {
                stop.store(true, Ordering::Release);
                Ok(None)
            }
        },
        || Ok(()),
        |profile, binding, action, _admission| {
            let (cmd, detail) = match action {
                ResolvedHostAction::AgentCommand { adapter, command } => {
                    let logged = format!("{adapter}:{command}");
                    let receipt_detail = if command == confirm && already_closed_first_confirm {
                        already_closed_first_confirm = false;
                        format!("{adapter}/{closed}")
                    } else {
                        format!("{adapter}/{command}")
                    };
                    (logged, receipt_detail)
                }
                other => {
                    let dbg = format!("{other:?}");
                    (dbg.clone(), dbg)
                }
            };
            dispatched.push((profile.to_owned(), binding.to_owned(), cmd));
            mi_macos::HostActionReceipt {
                action_type: "agent_command".into(),
                binding_id: binding.into(),
                detail,
                outcome: "simulated".into(),
                profile_id: profile.into(),
                target: "antigravity".into(),
                text_byte_len: None,
                timestamp_ms: 1,
            }
        },
    );

    assert_eq!(
        dispatched,
        vec![
            (
                ag_profile_id.clone(),
                "AG13".into(),
                format!("antigravity:{open}"),
            ),
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                format!("antigravity:{confirm}"),
            ),
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:search".into(),
            ),
            (
                ag_profile_id.clone(),
                "AG14".into(),
                "antigravity:search-next".into(),
            ),
            (
                ag_profile_id.clone(),
                "ENC_CLK".into(),
                "antigravity:search-confirm".into(),
            ),
            (
                ag_profile_id,
                "AG14".into(),
                "antigravity:scroll-down-fast".into(),
            ),
        ]
    );
    assert_eq!(rx.try_iter().count(), dispatched.len() - 1);
}
