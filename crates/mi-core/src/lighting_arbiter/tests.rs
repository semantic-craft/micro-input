use super::*;

#[test]
fn six_layer_underglow_follows_ambient_key_across_layers() {
    let mut arbiter = FourAppLightingArbiter::new();
    for (status, color, brightness, speed) in [
        ("error", "#FF2200", 0.65, 0.85),
        ("waiting", "#FFAA00", 0.95 * 0.65, 0.75),
    ] {
        let other_layer = [FourAppSlotSnapshot {
            app: "antigravity".into(),
            title: "Task".into(),
            status: status.into(),
            place: Some(NavigationPlace::antigravity("conv-1", "/tmp/ws")),
            watermark: "1".into(),
        }];
        arbiter.recompute_feedback(FourAppAgentPhase::Idle, &[], false, false, false, false);
        arbiter.sync_six_layer_hardware_for_layers(&[], &other_layer, &[], 1, |_, _| Ok(None));
        let dual = arbiter.dual_zone_feedback.as_ref().unwrap();
        assert_eq!(dual.underglow_color, color);
        assert_eq!(dual.underglow_effect, "breath");
        assert_eq!(dual.underglow_brightness, brightness);
        assert_eq!(dual.underglow_speed, speed);
        arbiter.sync_six_layer_hardware_for_layers(&[], &[], &[], 1, |_, _| Ok(None));
        assert_eq!(
            arbiter.dual_zone_feedback.as_ref().unwrap().underglow_color,
            "#000000"
        );
    }
}

#[test]
fn protected_layer_releases_the_frame_used_for_device_acceptance() {
    let mut arbiter = FourAppLightingArbiter::new();
    arbiter.recompute_feedback(FourAppAgentPhase::Error, &[], false, false, false, false);
    assert_eq!(
        arbiter.hardware_payload().unwrap().preview.underglow.color,
        Some(0xFF2200)
    );
    arbiter.recompute_feedback(FourAppAgentPhase::Idle, &[], false, true, false, false);
    assert!(arbiter.hardware_payload().is_none());
}

#[test]
fn typed_sync_retries_rejected_frames_and_refreshes_completed_key_brightness() {
    let mut arbiter = FourAppLightingArbiter::new();
    let slots = [FourAppSlotSnapshot {
        app: "antigravity".into(),
        title: "Done".into(),
        status: "completed".into(),
        place: Some(NavigationPlace::antigravity("conv-1", "/tmp/ws")),
        watermark: "done".into(),
    }];
    let sync = |arbiter: &mut FourAppLightingArbiter, response, brightness| {
        arbiter.update_feedback(
            FourAppAgentPhase::Completed,
            &slots,
            false,
            false,
            false,
            false,
            Some("device"),
            |frame| {
                assert_eq!(frame.entries[0].b, brightness);
                response
            },
        );
    };
    for response in [Ok(false), Err("offline".into())] {
        sync(&mut arbiter, response, 0.85 * 0.65);
        assert!(!arbiter.hardware_synced);
        assert_eq!(arbiter.hardware_write_count, 0);
    }
    sync(&mut arbiter, Ok(true), 0.85 * 0.65);
    assert_eq!(arbiter.hardware_write_count, 1);
    arbiter
        .settings_mut()
        .set_brightness(LightingBrightnessPreset::Soft);
    sync(&mut arbiter, Ok(true), 0.35);
    assert_eq!(arbiter.hardware_write_count, 2);
}

#[test]
fn test_lighting_arbiter_deduplicates_identical_hardware_payload_digest() {
    let mut arbiter = FourAppLightingArbiter::new();
    let slots = vec![FourAppSlotSnapshot {
        app: "antigravity".into(),
        title: "Task 1".into(),
        status: "waiting_approval".into(),
        place: Some(NavigationPlace::antigravity("conv-1", "/tmp/ws")),
        watermark: "1:1:waiting".into(),
    }];

    let r1 = arbiter.update_feedback(
        FourAppAgentPhase::AwaitingInput,
        &slots,
        false,
        false,
        false,
        false,
        Some("dev-1"),
        |_| Ok(true),
    );
    assert_eq!(r1, LightingUpdateResult::Applied);
    assert_eq!(arbiter.hardware_write_count, 1);
    assert!(arbiter.hardware_synced);

    let r2 = arbiter.update_feedback(
        FourAppAgentPhase::AwaitingInput,
        &slots,
        false,
        false,
        false,
        false,
        Some("dev-1"),
        |_| Ok(true),
    );
    assert_eq!(r2, LightingUpdateResult::Applied);
    assert_eq!(arbiter.hardware_write_count, 1);

    let done_slots = vec![FourAppSlotSnapshot {
        app: "antigravity".into(),
        title: "Task 1".into(),
        status: "completed".into(),
        place: Some(NavigationPlace::antigravity("conv-1", "/tmp/ws")),
        watermark: "1:2:done".into(),
    }];
    let r3 = arbiter.update_feedback(
        FourAppAgentPhase::Completed,
        &done_slots,
        false,
        false,
        false,
        false,
        Some("dev-1"),
        |_| Ok(true),
    );
    assert_eq!(r3, LightingUpdateResult::Applied);
    assert_eq!(arbiter.hardware_write_count, 2);

    arbiter.invalidate_hardware_cache();
    let r4 = arbiter.update_feedback(
        FourAppAgentPhase::Completed,
        &done_slots,
        false,
        false,
        false,
        false,
        Some("dev-1"),
        |_| Ok(true),
    );
    assert_eq!(r4, LightingUpdateResult::Applied);
    assert_eq!(arbiter.hardware_write_count, 3);
}

#[test]
fn test_response_driven_defaults_keep_running_dark_completed_solid_without_underglow() {
    let mut arbiter = FourAppLightingArbiter::new();
    assert!(!arbiter.settings.glow_on_working_sessions);
    assert_eq!(arbiter.settings.ambient_color.hex(), "#0088FF");
    assert_eq!(arbiter.settings.working_color.hex(), "#00FF66");

    let running_slot = FourAppSlotSnapshot {
        app: "antigravity".into(),
        title: "In Progress Task".into(),
        status: "running".into(),
        place: Some(NavigationPlace::antigravity("conv-run", "/tmp/ws")),
        watermark: "running:1".into(),
    };
    let _ = arbiter.update_feedback(
        FourAppAgentPhase::Thinking,
        std::slice::from_ref(&running_slot),
        false,
        false,
        false,
        false,
        Some("dev-1"),
        |_| Ok(true),
    );
    let dz_running = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz_running.underglow_color, "#000000");
    assert_eq!(dz_running.underglow_effect, "off");
    assert_eq!(dz_running.backlight_color, "#000000");
    assert_eq!(arbiter.full_keypad_feedback[0].color, "#000000");

    arbiter.settings.glow_on_working_sessions = true;
    let _ = arbiter.update_feedback(
        FourAppAgentPhase::Thinking,
        &[running_slot],
        false,
        false,
        false,
        false,
        Some("dev-1"),
        |_| Ok(true),
    );
    let dz_opt_in = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz_opt_in.backlight_color, "#00FF66");
    assert_eq!(dz_opt_in.underglow_color, "#000000");
    assert_eq!(dz_opt_in.underglow_effect, "off");
    assert_eq!(arbiter.full_keypad_feedback[0].color, "#00FF66");

    arbiter.settings.glow_on_working_sessions = false;
    let completed_slot = FourAppSlotSnapshot {
        app: "antigravity".into(),
        title: "Completed Unread Task".into(),
        status: "completed".into(),
        place: Some(NavigationPlace::antigravity("conv-run", "/tmp/ws")),
        watermark: "idle:2".into(),
    };
    let _ = arbiter.update_feedback(
        FourAppAgentPhase::Completed,
        &[completed_slot],
        false,
        false,
        false,
        false,
        Some("dev-1"),
        |_| Ok(true),
    );
    let dz_done = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz_done.underglow_color, "#000000");
    assert_eq!(dz_done.underglow_effect, "off");
    assert_eq!(dz_done.backlight_color, "#000000");
    assert_eq!(arbiter.full_keypad_feedback[0].color, "#0088FF");
    let frame = arbiter.hardware_payload().unwrap();
    assert_eq!(frame.preview.underglow.effect.as_deref(), Some("off"));
    assert_eq!(
        frame.entries[0],
        OaiKeyStatusEntry::with_style("AG00", 0x0088FF, 0.85 * 0.65, 1, 0.5)
    );
}

#[test]
fn six_layer_thstatus_entries_maps_running_green_completed_solid_blue_and_all_eighteen_keys() {
    let mut arbiter = FourAppLightingArbiter::new();
    arbiter.settings.only_glow_on_attention_or_completed = false;
    arbiter.settings.glow_on_working_sessions = true;
    let slots = vec![
        FourAppSlotSnapshot {
            app: "antigravity".into(),
            title: "Running".into(),
            status: "running".into(),
            place: Some(NavigationPlace::antigravity("conv-run", "/tmp/ws")),
            watermark: "run:1".into(),
        },
        FourAppSlotSnapshot {
            app: "antigravity".into(),
            title: "Completed".into(),
            status: "completed".into(),
            place: Some(NavigationPlace::antigravity("conv-done", "/tmp/ws")),
            watermark: "done:1".into(),
        },
        FourAppSlotSnapshot {
            app: "dsh-desktop".into(),
            title: "Idle".into(),
            status: "idle".into(),
            place: Some(NavigationPlace::session("dsh-desktop", "sess-idle")),
            watermark: "idle:1".into(),
        },
    ];

    assert_eq!(
        arbiter.recompute_feedback(
            FourAppAgentPhase::Thinking,
            &slots,
            false,
            false,
            false,
            false,
        ),
        LightingUpdateResult::Applied
    );

    assert!(arbiter
        .full_keypad_feedback
        .iter()
        .all(|fb| !fb.binding_id.starts_with("ENC_")));
    assert!(arbiter
        .per_key_feedback
        .iter()
        .all(|fb| !fb.binding_id.starts_with("ENC_")));

    let entries = arbiter.six_layer_thstatus_entries();
    let keys: Vec<&str> = entries.iter().map(|e| e.k.as_str()).collect();
    assert_eq!(keys, SIX_LAYER_SESSION_KEYS.to_vec());
    for idx in 0..6 {
        assert_eq!(entries[idx].c, 0);
        assert_eq!(entries[idx].e, 0);
        assert!(!entries[idx].sa);
    }
    assert_eq!(entries[6].c, 0x00FF66);
    assert_eq!(entries[6].e, 4);
    assert_eq!(entries[12].c, 0x00FF66);
    assert_eq!(entries[7].c, 0x0088FF);
    assert_eq!(entries[7].e, 1);
    assert_eq!(entries[7].s, 0.5);
    assert_eq!(entries[13].c, 0x0088FF);
    assert_eq!(entries[13].e, 1);
    assert_eq!(entries[8].c, 0x0088FF);
    assert_eq!(entries[8].e, 1);
    assert_eq!(entries[14].c, 0x0088FF);
    assert!(entries.iter().all(|e| !e.sa));
    for empty_idx in [9, 10, 11, 15, 16, 17] {
        assert_eq!(entries[empty_idx].c, 0);
        assert_eq!(entries[empty_idx].b, 0.0);
        assert_eq!(entries[empty_idx].e, 0);
    }
}

#[test]
fn six_layer_thstatus_for_layers_selects_single_ambient_sync_by_urgency_preferred_layer_and_index()
{
    let arbiter = FourAppLightingArbiter::new();
    let l1 = [
        FourAppSlotSnapshot {
            app: "com.openai.codex".into(),
            title: "Codex Error".into(),
            status: "error".into(),
            place: Some(NavigationPlace::codex("c-err", "local", "/tmp/c")),
            watermark: "w1".into(),
        },
        FourAppSlotSnapshot {
            app: "com.openai.codex".into(),
            title: "Codex Waiting".into(),
            status: "waiting_approval".into(),
            place: Some(NavigationPlace::codex("c-wait", "local", "/tmp/c")),
            watermark: "w2".into(),
        },
    ];
    let l2 = [
        FourAppSlotSnapshot {
            app: "com.google.antigravity".into(),
            title: "AG Waiting".into(),
            status: "waiting".into(),
            place: Some(NavigationPlace::antigravity("ag-wait", "/tmp/ag")),
            watermark: "w3".into(),
        },
        FourAppSlotSnapshot {
            app: "com.google.antigravity".into(),
            title: "AG Done".into(),
            status: "completed".into(),
            place: Some(NavigationPlace::antigravity("ag-done", "/tmp/ag")),
            watermark: "w4".into(),
        },
    ];

    let prefer_l2 = arbiter.six_layer_thstatus_entries_for_layers(&l1, &l2, &[], 2);
    assert_eq!(prefer_l2.len(), 18);
    assert_eq!(prefer_l2.iter().filter(|e| e.sa).count(), 1);
    assert!(prefer_l2[6].sa);
    assert_eq!(prefer_l2[0].c, 0xFF2200);
    assert_eq!(prefer_l2[0].e, 4);
    assert_eq!(prefer_l2[0].s, 0.75);
    assert_eq!(prefer_l2[1].c, 0xFFAA00);
    assert_eq!(prefer_l2[1].e, 4);
    assert_eq!(prefer_l2[7].c, 0x0088FF);
    assert_eq!(prefer_l2[7].e, 1);
    assert!(!prefer_l2[7].sa);

    let prefer_l1 = arbiter.six_layer_thstatus_entries_for_layers(&l1, &l2, &[], 1);
    assert_eq!(prefer_l1.iter().filter(|e| e.sa).count(), 1);
    assert!(prefer_l1[1].sa);

    let completed_only = arbiter.six_layer_thstatus_entries_for_layers(&[], &l2[1..2], &[], 2);
    assert!(completed_only.iter().all(|e| !e.sa));
    assert_eq!(completed_only[6].c, 0x0088FF);
    assert_eq!(completed_only[6].e, 1);
}

#[test]
fn sync_six_layer_hardware_waits_for_wire_ack_and_prevents_stale_replay_on_offline_disable() {
    let mut arbiter = FourAppLightingArbiter::new();
    arbiter.settings.manual_preview_phase = Some(FourAppAgentPhase::AwaitingInput);
    arbiter.recompute_feedback(FourAppAgentPhase::Idle, &[], false, false, false, false);
    let preview_entries = arbiter.six_layer_thstatus_entries();
    assert_eq!(preview_entries.len(), 18);
    assert!(preview_entries
        .iter()
        .all(|e| e.c == 0xFFAA00 && e.e == 4 && e.b > 0.0));
    assert!(preview_entries[0].sa);
    assert!(preview_entries[1..].iter().all(|e| !e.sa));

    arbiter.settings.manual_preview_phase = Some(FourAppAgentPhase::Completed);
    let completed_preview = arbiter.six_layer_thstatus_entries();
    assert!(completed_preview.iter().all(|e| e.e == 1 && !e.sa));
    arbiter.settings.manual_preview_phase = None;

    arbiter.settings.glow_on_working_sessions = true;
    let slots = vec![FourAppSlotSnapshot {
        app: "antigravity".into(),
        title: "Running".into(),
        status: "running".into(),
        place: Some(NavigationPlace::antigravity("conv-run", "/tmp/ws")),
        watermark: "run:1".into(),
    }];
    arbiter.recompute_feedback(
        FourAppAgentPhase::Thinking,
        &slots,
        false,
        false,
        false,
        false,
    );

    let mut queued: Option<(String, Vec<OaiKeyStatusEntry>)> = None;
    assert!(!arbiter.sync_six_layer_hardware(|digest, entries| {
        queued = Some((digest.to_owned(), entries.to_vec()));
        Ok(None)
    }));
    assert!(!arbiter.hardware_synced);
    assert!(arbiter.last_synced_payload_digest.is_none());
    assert_eq!(arbiter.hardware_write_count, 0);
    let (lit_digest, lit_entries) = queued.clone().unwrap();
    assert_eq!(lit_entries[6].c, 0x00FF66);
    assert_eq!(lit_entries[12].c, 0x00FF66);

    assert!(arbiter.reconcile_six_layer_confirmed(Some(&lit_digest)));
    assert!(arbiter.hardware_synced);
    assert_eq!(arbiter.hardware_write_count, 1);
    assert!(!arbiter.reconcile_six_layer_confirmed(Some(&lit_digest)));
    assert_eq!(arbiter.hardware_write_count, 1);

    assert!(arbiter.reconcile_six_layer_confirmed(None));
    assert!(!arbiter.hardware_synced);
    assert!(arbiter.last_synced_payload_digest.is_none());

    arbiter.settings.lighting_enabled = false;
    arbiter.recompute_feedback(
        FourAppAgentPhase::Thinking,
        &slots,
        false,
        false,
        false,
        false,
    );
    assert!(!arbiter.sync_six_layer_hardware(|digest, entries| {
        queued = Some((digest.to_owned(), entries.to_vec()));
        Ok(None)
    }));
    let (off_digest, off_entries) = queued.unwrap();
    assert_ne!(off_digest, lit_digest);
    assert!(off_entries
        .iter()
        .all(|e| e.c == 0 && e.b == 0.0 && e.e == 0 && !e.sa));
    assert!(!arbiter.hardware_synced);

    assert!(arbiter.reconcile_six_layer_confirmed(Some(&off_digest)));
    assert!(!arbiter.hardware_synced);
    assert_eq!(
        arbiter.last_synced_payload_digest.as_deref(),
        Some(off_digest.as_str())
    );
}

#[test]
fn unlinked_session_lighting_and_error_watermark_acknowledgement_align_ui_and_hardware() {
    let mut arbiter = FourAppLightingArbiter::new();
    arbiter.settings.session_lighting_linked = false;
    let err_place = NavigationPlace::antigravity("conv-err", "/tmp/ws");
    let run_place = NavigationPlace::antigravity("conv-run", "/tmp/ws");
    let slots = vec![
        FourAppSlotSnapshot {
            app: "antigravity".into(),
            title: "Errored".into(),
            status: "error".into(),
            place: Some(err_place.clone()),
            watermark: "err:1".into(),
        },
        FourAppSlotSnapshot {
            app: "antigravity".into(),
            title: "Running".into(),
            status: "running".into(),
            place: Some(run_place),
            watermark: "run:1".into(),
        },
    ];

    arbiter.recompute_feedback(FourAppAgentPhase::Error, &slots, false, false, false, false);
    assert_eq!(arbiter.full_keypad_feedback[0].color, "#0088FF");
    assert_eq!(arbiter.full_keypad_feedback[1].color, "#000000");
    assert_eq!(
        arbiter.dual_zone_feedback.as_ref().unwrap().underglow_color,
        "#0088FF"
    );
    let unlinked_entries = arbiter.six_layer_thstatus_entries_for_layers(&[], &slots, &[], 2);
    assert_eq!(unlinked_entries[6].c, 0x0088FF);
    assert_eq!(unlinked_entries[7].c, 0);

    arbiter.settings.session_lighting_linked = true;
    arbiter.acknowledge_slot(&err_place, "err:1");
    assert!(!arbiter.is_slot_attention_needed(&slots[0]));
    arbiter.recompute_feedback(FourAppAgentPhase::Idle, &slots, false, false, false, false);
    assert_eq!(arbiter.full_keypad_feedback[0].color, "#000000");
    assert_eq!(
        arbiter.dual_zone_feedback.as_ref().unwrap().underglow_color,
        "#000000"
    );
    let acked_entries = arbiter.six_layer_thstatus_entries_for_layers(&[], &slots, &[], 2);
    assert_eq!(acked_entries[6].c, 0);
    assert!(acked_entries.iter().all(|e| !e.sa));
}
