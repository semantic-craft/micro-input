use super::*;
use std::sync::atomic::AtomicUsize;

fn input(session_id: u64, kind: InputEventKind) -> InputEvent {
    InputEvent {
        session_id,
        board_layer: None,
        sequence: 1,
        ingress_sequence: 1,
        radial_center: None,
        radial_position: None,
        timestamp_ms: 0,
        kind,
        logical_switch: None,
        binding_id: Some("AG11".into()),
        physical_control: None,
        keycap_group: None,
        action_role: None,
        lost_count: 0,
        action_eligible: true,
    }
}

fn active_store() -> (tempfile::TempDir, WorkbenchStore, Instant) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let now = mi_test_support::epoch() + Duration::from_secs(3600);
    let profile = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    store
        .select_and_activate_profile_at(&profile, now, false)
        .unwrap();
    store.set_host_execution_enabled(true).unwrap();
    (dir, store, now)
}

#[test]
fn projector_reads_only_captured_facts_and_browsing_preserves_presentation() {
    let (_dir, mut store, now) = active_store();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    store.app_cache = Arc::new(AppBundleCache::with_resolver(Arc::new(move |id| {
        observed.fetch_add(1, Ordering::SeqCst);
        AppBundleInfo {
            bundle_id: id.into(),
            installed: false,
            app_path: None,
            display_name: None,
            icon_cached: false,
        }
    })));
    let before = store.projection().clone();
    let generation = store.projection_generation();
    store.update_now = now + Duration::from_secs(10000);
    for _ in 0..5 {
        assert_eq!(store.projection_inputs().project(), before);
        assert_eq!(store.projection(), &before);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(store.projection_generation(), generation);
    let rex = store
        .find_canonical_profile_id(CanonicalAgent::Rex)
        .unwrap();
    store.browse_profile(&rex).unwrap();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "browsing uses captured application facts"
    );
    assert_eq!(
        store.projection().overlay.panel_spec,
        before.overlay.panel_spec
    );
    assert_eq!(
        store.projection().radial.panel_spec,
        before.radial.panel_spec
    );
    assert_eq!(store.projection().status_menu, before.status_menu);
}

#[test]
fn notice_projection_stays_stable_until_expiry_from_consumption_time() {
    let (_dir, mut store, now) = active_store();
    let profile = store.active_host_profile_id().unwrap();
    store
        .select_and_activate_profile_at(&profile, now, true)
        .unwrap();
    assert!(store.projection().overlay.panel_spec.is_some());
    let notice = store.projection().overlay.panel_spec.clone();
    let menu = store.projection().status_menu.clone();
    store.poll_at(now + Duration::from_millis(100));
    assert_eq!(store.projection().overlay.panel_spec, notice);
    assert_eq!(store.projection().status_menu, menu);
    let deadline = now + crate::PASSIVE_NOTICE_DURATION;
    store.poll_at(deadline - Duration::from_nanos(1));
    assert!(store.projection().overlay.panel_spec.is_some());
    store.poll_at(deadline);
    assert!(store.projection().overlay.panel_spec.is_none());
    assert_eq!(store.projection().status_menu, menu);
}

#[test]
fn dictation_release_keeps_original_session_profile_and_adapter_after_deletion() {
    let (_dir, mut store, now) = active_store();
    let original = store
        .consume_physical_input_event(input(4, InputEventKind::Pressed), now)
        .unwrap();
    let replacement = store
        .find_canonical_profile_id(CanonicalAgent::DeepseekHarness)
        .unwrap();
    store
        .select_and_activate_profile_at(&replacement, now, false)
        .unwrap();
    store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .remove(&original.profile_id);
    assert!(store
        .consume_physical_input_event(input(5, InputEventKind::Released), now)
        .is_none());
    assert!(store.live_executor.dictation_active());
    let released = store
        .consume_physical_input_event(input(4, InputEventKind::Released), now)
        .unwrap();
    assert_eq!(released.profile_id, original.profile_id);
    assert_eq!(released.target, original.target);
    assert!(!store.live_executor.dictation_active());
    assert!(store
        .consume_physical_input_event(input(4, InputEventKind::Released), now)
        .is_none());
}

#[test]
fn uncertain_dictation_cleanup_retains_origin_and_blocks_new_press_until_retry() {
    let (_dir, mut store, now) = active_store();
    let original = store
        .consume_physical_input_event(input(4, InputEventKind::Pressed), now)
        .unwrap();
    let failed = store.live_executor.board_origin().unwrap();
    let error = Err("original window stop unconfirmed".into());
    store.live_executor.fail_dictation_release_for_test();
    let failed = store.finish_dictation(failed, error);
    assert_eq!(failed.outcome, "unconfirmed");
    assert_eq!(failed.profile_id, original.profile_id);
    assert!(store.live_executor.board_origin().is_some());
    assert!(store.live_executor.has_unconfirmed_cleanup());
    assert!(store
        .consume_physical_input_event(input(5, InputEventKind::Pressed), now)
        .is_none());
    let released = store
        .consume_physical_input_event(input(4, InputEventKind::Released), now)
        .unwrap();
    assert_eq!(released.profile_id, original.profile_id);
    assert!(store.live_executor.board_origin().is_none());
    assert!(!store.live_executor.has_unconfirmed_cleanup());
    assert!(store
        .consume_physical_input_event(input(5, InputEventKind::Pressed), now)
        .is_some());
}

#[test]
fn legacy_and_managed_gaps_cancel_without_reconstructing_releases_from_current_profile() {
    for routing in [BoardRouting::Legacy, BoardRouting::Managed { layer: 1 }] {
        let (_dir, mut store, now) = active_store();
        let original = store
            .consume_physical_input_event(input(4, InputEventKind::Pressed), now)
            .unwrap();
        store.board_routing = routing;
        let replacement = store
            .find_canonical_profile_id(CanonicalAgent::DeepseekHarness)
            .unwrap();
        store
            .select_and_activate_profile_at(&replacement, now, false)
            .unwrap();
        store.route_board_input(input(4, InputEventKind::InputStreamGap), now);
        assert!(!store.live_executor.dictation_active());
        assert!(store.live_executor.board_origin().is_none());
        assert_eq!(
            store.last_host_action_receipt.as_ref().unwrap().profile_id,
            original.profile_id
        );
        assert!(store
            .consume_physical_input_event(input(4, InputEventKind::Pressed), now)
            .is_none());
        store.poll_at(now + Duration::from_secs(10));
        assert!(
            store
                .consume_physical_input_event(input(4, InputEventKind::Pressed), now)
                .is_none(),
            "polling must not revive a lost stream"
        );
    }
}

#[test]
fn disabling_execution_cancels_original_dictation() {
    let (_dir, mut store, now) = active_store();
    store
        .consume_physical_input_event(input(4, InputEventKind::Pressed), now)
        .unwrap();
    store.set_host_execution_enabled(false).unwrap();
    assert!(store.live_executor.board_origin().is_none());
    assert!(!store.live_executor.dictation_active());
    assert!(!store.live_executor.has_unconfirmed_cleanup());
}

#[test]
fn identical_consumption_times_replay_commands_ownership_and_overlay_expiry() {
    let dir = tempfile::tempdir().unwrap();
    let now = mi_test_support::epoch() - Duration::from_secs(60);
    let first = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let profile = first
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    let replacement = first
        .find_canonical_profile_id(CanonicalAgent::DeepseekHarness)
        .unwrap();
    fs::write(
        dir.path().join("workbench.json"),
        serde_json::to_vec(&first.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(first);
    let second_dir = tempfile::tempdir().unwrap();
    for name in ["workbench.json", "workbench.preferences.json"] {
        if dir.path().join(name).exists() {
            fs::copy(dir.path().join(name), second_dir.path().join(name)).unwrap();
        }
    }
    let mut first = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let mut second = WorkbenchStore::open_isolated(second_dir.path()).unwrap();
    let replay = |store: &mut WorkbenchStore| {
        store
            .dispatch_at(
                WorkbenchCommand::Sidebar(SidebarAction::SelectProfile(profile.clone())),
                now,
            )
            .unwrap();
        store.set_host_execution_enabled(true).unwrap();
        store
            .consume_physical_input_event(
                input(88, InputEventKind::Pressed),
                now + Duration::from_millis(10),
            )
            .unwrap();
        store
            .dispatch_at(
                WorkbenchCommand::Sidebar(SidebarAction::SelectProfile(replacement.clone())),
                now + Duration::from_millis(20),
            )
            .unwrap();
        let release = store
            .consume_physical_input_event(
                input(88, InputEventKind::Released),
                now + Duration::from_millis(30),
            )
            .unwrap();
        store.poll_at(now + Duration::from_secs(5));
        (store.projection().clone(), release)
    };
    let (first_projection, first_release) = replay(&mut first);
    let (second_projection, second_release) = replay(&mut second);
    assert_eq!(first_projection, second_projection);
    assert_eq!(first_release, second_release);
    assert_eq!(first_release.profile_id, profile);
    assert!(first_projection.overlay.panel_spec.is_none());
}

#[test]
fn loss_latched_after_batch_prefetch_blocks_remaining_presses_before_next_poll() {
    let (_dir, mut store, now) = active_store();
    store.hardware_event_tx.open_source(4);
    store
        .hardware_event_tx
        .send(HardwareLoopEvent::Input(input(4, InputEventKind::Pressed)))
        .unwrap();
    let prefetched = store.hardware_event_tx.take_batch();
    for _ in 0..=runtime_inbox::INPUT_CAPACITY {
        store
            .hardware_event_tx
            .send(HardwareLoopEvent::Input(input(4, InputEventKind::Pressed)))
            .unwrap();
    }
    let HardwareLoopEvent::Input(event) = prefetched.into_iter().next().unwrap() else {
        panic!("expected input");
    };
    assert!(store.consume_physical_input_event(event, now).is_none());
    assert!(!store.live_executor.dictation_active());
    assert!(store.live_executor.board_origin().is_none());
}

#[test]
fn radial_host_failure_is_preserved_and_does_not_claim_success() {
    let (_dir, mut store, now) = active_store();
    store.set_radial_menu_enabled(true);
    store.consume_radial_input(
        RadialInputEvent::Position {
            session_id: 7,
            ingress_seq: 1,
            sample: RadialPositionSample::new(0.0, 0.1),
            admitted: true,
        },
        now,
    );
    store.consume_radial_input(
        RadialInputEvent::Position {
            session_id: 7,
            ingress_seq: 2,
            sample: RadialPositionSample::new(0.0, 0.9),
            admitted: true,
        },
        now + Duration::from_millis(20),
    );
    let session = store.radial_state.session().unwrap().clone();
    let expected = HostActionReceipt {
        action_type: "open_app".into(),
        binding_id: "radial-menu".into(),
        profile_id: session.route.profile_id.clone().unwrap(),
        target: "test-app".into(),
        detail: "apple_fn_cleanup_unconfirmed".into(),
        outcome: "blocked".into(),
        text_byte_len: None,
        timestamp_ms: 0,
    };
    let receipt = store.execute_radial_intent_using(&session, &RadialIntent::OpenApp { bundle_id: "test-app".into() }, |profile, action| {
        assert_eq!(profile, expected.profile_id);
        assert!(matches!(action, ResolvedHostAction::OpenApp { bundle_id } if bundle_id == "test-app"));
        expected.clone()
    });
    assert_eq!(receipt, expected);
    assert_eq!(store.last_host_action_receipt(), Some(&expected));
    assert!(!receipt.succeeded());
}

#[test]
fn global_cleanup_without_a_core_ptt_owner_recovers_admission_after_confirmed_retry() {
    let (_dir, mut store, now) = active_store();
    assert!(store.live_executor.board_origin().is_none());
    assert!(store
        .finish_host_cleanup(Err("six-layer original window stop unconfirmed".into()))
        .is_err());
    assert!(store.live_executor.has_unconfirmed_cleanup());
    assert!(store
        .consume_physical_input_event(input(7, InputEventKind::Pressed), now)
        .is_none());
    store.set_host_execution_enabled(false).unwrap();
    assert!(!store.live_executor.has_unconfirmed_cleanup());
    store.set_host_execution_enabled(true).unwrap();
    assert!(store
        .consume_physical_input_event(input(7, InputEventKind::Pressed), now)
        .is_some());
}

mod codex_controls;
#[test]
fn host_mouse_commands_preserve_host_adapter_in_compile_profile_twenty_slots() {
    for target_agent in [CanonicalAgent::Antigravity, CanonicalAgent::Codex] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let target_pid = store.find_canonical_profile_id(target_agent).unwrap();
        let edit_pid = if target_agent == CanonicalAgent::Codex {
            store.local_codex_profile_id().unwrap()
        } else {
            target_pid.clone()
        };
        store.select_and_activate_profile(&edit_pid).unwrap();
        store
            .dispatch_canvas_action(CanvasAction::ApplyKnobJoystickPreset(
                KnobJoystickPreset::MousePointerAndScroll,
            ))
            .unwrap();

        let compiled = store.compile_profile_twenty_slots(&target_pid).unwrap();
        for (slot, action) in compiled.actions.iter().enumerate().skip(13) {
            match action {
                Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                    adapter,
                    command,
                }) => {
                    assert_eq!(
                        adapter, "host",
                        "{target_agent:?} slot {slot} ({command}) must preserve adapter == host"
                    );
                    assert!(mi_model::is_host_mouse_command(command));
                }
                other => panic!(
                    "{target_agent:?} slot {slot} expected host mouse AgentCommand, got {other:?}"
                ),
            }
        }
    }
}

mod host_failures;
mod polling;
#[test]
fn hardware_event_triggers_coalesced_wake_callback_and_adaptive_poll_interval_tracks_deadlines() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (_dir, mut store, now) = active_store();
    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_clone = Arc::clone(&wakes);
    store.set_wake_callback(Some(Arc::new(move || {
        wakes_clone.fetch_add(1, Ordering::AcqRel);
    })));

    assert_eq!(
        store.next_poll_interval_ms_at(now),
        5_000,
        "idle store without short-lived deadlines must use slow 5s housekeeping interval"
    );

    let tx = store.hardware_event_tx.clone();
    tx.send(HardwareLoopEvent::DiscoveryChanged { epoch: 1 })
        .unwrap();
    tx.send(HardwareLoopEvent::DiscoveryChanged { epoch: 2 })
        .unwrap();
    assert_eq!(
        wakes.load(Ordering::Acquire),
        1,
        "burst hardware events must wake immediately and coalesce into a single wakeup until drained"
    );
    assert_eq!(
        store.next_poll_interval_ms_at(now),
        120,
        "pending inbox events must keep poll interval fast"
    );

    let _ = store.poll_at(now);
    assert_eq!(store.next_poll_interval_ms_at(now), 5_000);

    tx.send(HardwareLoopEvent::DiscoveryChanged { epoch: 3 })
        .unwrap();
    assert_eq!(
        wakes.load(Ordering::Acquire),
        2,
        "new event after poll_at must arm and trigger a fresh wakeup"
    );
    let _ = store.poll_at(now);

    let press = InputEvent {
        binding_id: Some("ENC_CLK".into()),
        ..input(11, InputEventKind::Pressed)
    };
    assert!(store.consume_physical_input_event(press, now).is_none());
    assert_eq!(
        store.next_poll_interval_ms_at(now),
        120,
        "active encoder hold must report fast 120ms poll interval"
    );

    let _ = store.poll_at(now + crate::ENCODER_HOLD_THRESHOLD);
    let release = InputEvent {
        binding_id: Some("ENC_CLK".into()),
        ..input(11, InputEventKind::Released)
    };
    let _ = store.consume_physical_input_event(release, now + Duration::from_millis(400));
    assert_eq!(
        store.next_poll_interval_ms_at(now + Duration::from_millis(400)),
        120,
        "active encoder model picker must report fast 120ms poll interval"
    );

    let _ = store.poll_at(
        now + Duration::from_millis(400)
            + crate::MODEL_PICKER_IDLE_TIMEOUT
            + Duration::from_millis(1),
    );
    assert_eq!(
        store.next_poll_interval_ms_at(
            now + Duration::from_millis(400)
                + crate::MODEL_PICKER_IDLE_TIMEOUT
                + Duration::from_millis(1)
        ),
        5_000,
        "expired encoder session must return to slow 5s idle interval"
    );

    let profile = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    let t_notice = now + Duration::from_secs(30);
    store
        .select_and_activate_profile_at(&profile, t_notice, true)
        .unwrap();
    assert_eq!(
        store.next_poll_interval_ms_at(t_notice),
        120,
        "expiring passive overlay notice must report fast 120ms interval"
    );
    let _ = store.poll_at(t_notice + crate::PASSIVE_NOTICE_DURATION);
    assert_eq!(
        store.next_poll_interval_ms_at(t_notice + crate::PASSIVE_NOTICE_DURATION),
        5_000
    );
}

#[test]
fn canvas_and_inspector_slot_role_stay_aligned_on_cross_slot_session_action_after_undo() {
    let (_dir, mut store, _) = active_store();
    let pid = store.selected_profile_id().unwrap().to_owned();
    let lid = store.selected_layer_id().unwrap().to_owned();

    // Select slot 0 (AG00) and bind cross-slot `slot-open-1` onto slot 0.
    store
        .dispatch_canvas_action(CanvasAction::SelectSurface(ControlSurfaceId::Key0))
        .unwrap();
    store
        .set_slot_action(&pid, &lid, Some(0), None, Some("slot-open-1"))
        .unwrap();

    let assert_aligned = |store: &WorkbenchStore, expected_role: KeycapRole, label: &str| {
        let proj = store.projection();
        let expected_canvas = match expected_role {
            KeycapRole::TaskKey => "TaskKey",
            KeycapRole::ActionKey => "ActionKey",
        };
        assert_eq!(
            proj.canvas.keycap_cells[0].slot_role, expected_canvas,
            "canvas slot_role mismatch ({label})"
        );
        let binding = proj
            .inspector
            .editable()
            .unwrap_or_else(|| panic!("expected editable inspector ({label})"));
        assert_eq!(
            binding.slot_role, expected_role,
            "inspector slot_role mismatch ({label})"
        );
    };

    assert_aligned(&store, KeycapRole::ActionKey, "initial cross-slot bind");

    // Mutate another slot and undo so `slot_role_overrides` is cleared.
    store
        .set_slot_action(&pid, &lid, Some(6), None, Some("save"))
        .unwrap();
    store.dispatch_header_action(HeaderAction::Undo).unwrap();
    assert!(store.slot_role_overrides.is_empty());
    assert_aligned(
        &store,
        KeycapRole::ActionKey,
        "after undo clears slot_role_overrides",
    );

    // Binding exact-slot `slot-open-0` onto slot 0 stays TaskKey on both canvas and inspector after undo.
    store
        .set_slot_action(&pid, &lid, Some(0), None, Some("slot-open-0"))
        .unwrap();
    assert_aligned(&store, KeycapRole::TaskKey, "matching slot-open-0 bind");
    store
        .set_slot_action(&pid, &lid, Some(6), None, Some("save"))
        .unwrap();
    store.dispatch_header_action(HeaderAction::Undo).unwrap();
    assert!(store.slot_role_overrides.is_empty());
    assert_aligned(
        &store,
        KeycapRole::TaskKey,
        "matching slot-open-0 after undo",
    );
}

#[test]
fn deleting_active_or_locked_profile_falls_back_cleanly_to_antigravity() {
    let (_dir, mut store, _) = active_store();
    let ag_id = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();

    store
        .apply_profile_command(ProfileCommand::Create {
            name: "Active Custom".into(),
        })
        .unwrap();
    let custom_active = store.selected_profile_id().unwrap().to_owned();
    store.select_and_activate_profile(&custom_active).unwrap();
    assert_eq!(
        store.resolved_active_profile_id().as_deref(),
        Some(custom_active.as_str())
    );
    store
        .apply_profile_command(ProfileCommand::Delete {
            profile_id: custom_active,
        })
        .unwrap();
    assert_eq!(
        store.resolved_active_profile_id().as_deref(),
        Some(ag_id.as_str())
    );

    store
        .apply_profile_command(ProfileCommand::Create {
            name: "Locked Custom".into(),
        })
        .unwrap();
    let custom_locked = store.selected_profile_id().unwrap().to_owned();
    store.select_and_activate_profile(&custom_locked).unwrap();
    store.set_profile_locked(true, true).unwrap();
    assert_eq!(
        store.document_store.locked_profile_id().as_deref(),
        Some(custom_locked.as_str())
    );
    store
        .apply_profile_command(ProfileCommand::Delete {
            profile_id: custom_locked,
        })
        .unwrap();
    assert!(store.document_store.locked_profile_id().is_none());
    assert_eq!(
        store.resolved_active_profile_id().as_deref(),
        Some(ag_id.as_str())
    );
}
