use super::*;

#[test]
fn failed_observation_expires_and_recovery_republishes_identical_rows() {
    use crate::store::antigravity_daemon::{CatalogEmission, LiveCatalogEmitter};
    let (_dir, mut store) = store();
    let mut emitter = LiveCatalogEmitter::default();
    let source = LiveSessionSource::Antigravity;
    let tx = store.hardware_event_tx.clone();
    let row = candidate("old", "wm");
    let mut ag = catalog(vec![row.clone()], "hub");
    ag.observed_at -= ANTIGRAVITY_CATALOG_TTL + Duration::from_secs(2);
    store.live_heartbeats = Arc::new(LiveHeartbeats::new(ag.observed_at));
    let beats = store.live_heartbeats.clone();
    emitter
        .publish(&tx, &beats, source, 0, Some(ag.clone()), true)
        .unwrap();
    for event in tx.take_batch() {
        store.handle_hardware_loop_event(event, mi_test_support::epoch());
    }
    ag.observed_at = mi_test_support::epoch();
    emitter
        .publish(&tx, &beats, source, 0, Some(ag.clone()), false)
        .unwrap();
    store.poll_session_navigation();
    assert!(store
        .session_navigation
        .catalog_for_source(source)
        .is_none());
    assert_eq!(
        emitter
            .publish(&tx, &beats, source, 0, Some(ag), true)
            .unwrap(),
        CatalogEmission::Republish
    );
    for event in tx.take_batch() {
        store.handle_hardware_loop_event(event, mi_test_support::epoch());
    }
    assert!(store.navigation_available(&row.place));
}

#[test]
fn live_heartbeats_cannot_revive_expired_rows_while_replacement_is_queued() {
    use crate::store::antigravity_daemon::LiveCatalogEmitter;
    let (_dir, mut store) = store();
    let mut emitter = LiveCatalogEmitter::default();
    let source = LiveSessionSource::Antigravity;
    let tx = store.hardware_event_tx.clone();
    let beats = store.live_heartbeats.clone();
    let row = candidate("old", "wm");
    let mut old = catalog(vec![row.clone()], "hub");
    old.observed_at -= ANTIGRAVITY_CATALOG_TTL + Duration::from_secs(2);
    store.update_navigation_catalog_for_source(source, Some(old));
    let mut new = catalog(vec![], "hub");
    for _ in 0..2 {
        new.observed_at = mi_test_support::epoch();
        emitter
            .publish(&tx, &beats, source, 0, Some(new.clone()), true)
            .unwrap();
    }
    assert!(!store.navigation_available(&row.place));
}

#[test]
fn live_heartbeats_keep_only_successfully_observed_sources_fresh_without_wakes() {
    use crate::store::antigravity_daemon::LiveCatalogEmitter;
    let (_dir, mut store) = store();
    let wakes = Arc::new(AtomicU64::new(0));
    let count = wakes.clone();
    store.set_wake_callback(Some(Arc::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
    })));
    let tx = store.hardware_event_tx.clone();
    store.live_heartbeats = Arc::new(LiveHeartbeats::new(
        mi_test_support::epoch() - ANTIGRAVITY_CATALOG_TTL - Duration::from_secs(5),
    ));
    let beats = store.live_heartbeats.clone();
    let mut emitter = LiveCatalogEmitter::default();
    let source = LiveSessionSource::Antigravity;
    let row = candidate("live", "wm");
    let mut ag = catalog(vec![row.clone()], "hub");
    ag.observed_at -= ANTIGRAVITY_CATALOG_TTL + Duration::from_secs(2);
    emitter
        .publish(&tx, &beats, source, 0, Some(ag.clone()), true)
        .unwrap();
    assert_eq!(wakes.swap(0, Ordering::Relaxed), 1);
    for event in tx.take_batch() {
        store.handle_hardware_loop_event(event, mi_test_support::epoch());
    }
    let mut codex = catalog(vec![], "unused");
    codex.instance = CatalogInstance::Codex {
        codex_home: "/tmp/codex".into(),
    };
    codex.observed_at = mi_test_support::epoch() - CODEX_CATALOG_TTL - Duration::from_secs(2);
    store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex));
    assert!(!store.navigation_available(&row.place));
    for _ in 0..3 {
        ag.observed_at += Duration::from_secs(16);
        emitter
            .publish(&tx, &beats, source, 0, Some(ag.clone()), true)
            .unwrap();
    }
    assert!(store.navigation_available(&row.place));
    store.poll_session_navigation();
    assert!(store.navigation_available(&row.place));
    assert!(store.session_navigation.codex_catalog.is_none());
    assert!(tx.take_batch().is_empty());
    assert_eq!(wakes.load(Ordering::Relaxed), 0);

    store.system_will_sleep();
    assert!(!store.navigation_available(&row.place));
    store.system_did_wake();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.hardware_event_tx.reset_wake_signal();
        store.poll_workspace_lifecycle();
        store.system_lifecycle == SystemLifecycle::Awake
    });
    assert!(!store.navigation_available(&row.place));
    let epoch = store.lifecycle_epoch.load(Ordering::Acquire);
    emitter
        .publish(&tx, &beats, source, epoch, Some(ag), true)
        .unwrap();
    let events = tx.take_batch();
    assert_eq!(events.len(), 1);
    for event in events {
        store.handle_hardware_loop_event(event, mi_test_support::epoch());
    }
    assert!(store.navigation_available(&row.place));
}

#[test]
fn empty_stale_pinned_and_expired_catalog_never_acknowledge_or_visit() {
    let (_dir, mut store) = store();
    worker(&mut store);
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    let row = candidate("old", "wm");
    store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
    store
        .dispatch_session_strip_action(SessionStripAction::TogglePinSlot(0))
        .unwrap();
    store.update_navigation_catalog(Some(catalog(vec![], "hub")));
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    assert_eq!(
        store.slot_table.slot_table().slots()[0].place,
        Some(row.place.clone())
    );
    store.update_navigation_catalog(Some(catalog(vec![row], "hub")));
    store
        .session_navigation
        .catalog
        .as_mut()
        .unwrap()
        .observed_at = mi_test_support::epoch() - ANTIGRAVITY_CATALOG_TTL - Duration::from_secs(1);
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    assert!(store.navigation_history.is_empty());
    assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
    assert!(store.session_navigation.pending.is_none());
}

#[test]
fn confirmation_commits_original_target_and_watermark_once_even_if_slot_changes() {
    let (_dir, mut store) = store();
    let original = candidate("original", "wm1");
    store.update_navigation_catalog(Some(catalog(vec![original.clone()], "hub")));
    let rx = worker(&mut store);
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    assert!(store.navigation_history.is_empty());
    assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
    let (requested, reply) = rx.recv().unwrap();
    assert_eq!(requested, original.place);
    let mut newer = candidate("original", "wm2");
    newer.updated_at_ms = 6000;
    let mut replacement = candidate("replacement", "other");
    replacement.updated_at_ms = 7000;
    store.update_navigation_catalog(Some(catalog(vec![replacement.clone(), newer], "hub")));
    assert_eq!(
        store.slot_table.slot_table().slots()[0].place,
        Some(replacement.place)
    );
    reply.send(Ok(requested.clone())).unwrap();
    store.poll_session_navigation();
    store.poll_session_navigation();
    assert_eq!(
        store.navigation_history.entries(),
        std::slice::from_ref(&requested)
    );
    assert_eq!(
        store.lighting_arbiter.acknowledged_watermarks[&requested.target_id()],
        "wm1"
    );
    assert!(store
        .slot_table
        .find_candidate(&requested)
        .unwrap()
        .is_unread_blue_dot(&store.lighting_arbiter.acknowledged_watermarks));
    assert_eq!(
        store
            .dispatched_receipts
            .iter()
            .filter(|r| r.detail == "session_selection_confirmed")
            .count(),
        1
    );
}

#[test]
fn rejected_mismatched_disconnected_and_replaced_results_preserve_history() {
    for failure in 0..5 {
        let (_dir, mut store) = store();
        let row = candidate("wanted", "wm");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
        let prior = NavigationPlace::app("prior.app");
        store.navigation_history.visit(prior.clone());
        let rx = worker(&mut store);
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        let (requested, reply) = rx.recv().unwrap();
        match failure {
            0 => reply.send(Err("rejected".into())).unwrap(),
            1 => reply
                .send(Ok(NavigationPlace::antigravity(
                    "wanted",
                    "/other-workspace",
                )))
                .unwrap(),
            2 => drop(reply),
            3 => {
                store.update_navigation_catalog(Some(catalog(vec![row], "replacement")));
                reply.send(Ok(requested)).unwrap();
            }
            _ => {
                store.foreground_changed(Some("other.app"));
                reply.send(Ok(requested)).unwrap();
            }
        }
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&prior));
        assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
        assert!(store.session_navigation.pending.is_none());
    }
}

#[test]
fn history_cursor_moves_only_after_confirmation_and_keeps_forward_branch() {
    let (_dir, mut store) = store();
    let a = candidate("a", "a1");
    let b = candidate("b", "b1");
    store.update_navigation_catalog(Some(catalog(vec![a.clone(), b.clone()], "hub")));
    store.navigation_history.visit(a.place.clone());
    store.navigation_history.visit(b.place.clone());
    for succeeds in [false, true] {
        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Back,
            None,
            None,
            "test".into(),
            "back".into(),
        );
        assert_eq!(store.navigation_history.current(), Some(&b.place));
        let (requested, tx) = rx.recv().unwrap();
        assert_eq!(requested, a.place);
        tx.send(if succeeds {
            Ok(requested)
        } else {
            Err("rejected".into())
        })
        .unwrap();
        store.poll_session_navigation();
    }
    assert_eq!(store.navigation_history.current(), Some(&a.place));
    assert!(store.navigation_history.can_go_forward(|_| true));
    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Forward,
        None,
        None,
        "test".into(),
        "forward".into(),
    );
    let (requested, tx) = rx.recv().unwrap();
    tx.send(Ok(requested)).unwrap();
    store.poll_session_navigation();
    assert_eq!(store.navigation_history.current(), Some(&b.place));
    assert_eq!(store.navigation_history.len(), 2);
}

#[test]
fn queued_revision_cannot_retarget_and_sleep_discards_late_success() {
    let (_dir, mut store) = store();
    let row = candidate("a", "a1");
    store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
    let revision = store
        .session_navigation
        .dispatch
        .slots
        .lock()
        .unwrap()
        .revision;
    store.update_navigation_catalog(Some(catalog(
        vec![candidate("b", "b1"), row.clone()],
        "hub",
    )));
    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(0),
        Some(revision),
        None,
        "test".into(),
        "AG00".into(),
    );
    assert!(rx.try_recv().is_err());
    store.request_session_navigation(row.place.clone());
    let (_, tx) = rx.recv().unwrap();
    store.system_will_sleep();
    tx.send(Ok(row.place)).unwrap();
    store.poll_session_navigation();
    assert!(store.navigation_history.is_empty());
    assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
}

#[test]
fn full_catalog_keeps_selection_identity_beyond_the_recent_display_limit() {
    let (_dir, mut store) = store();
    let candidates: Vec<_> = (0..30)
        .map(|index| candidate(&format!("c{index:02}"), "wm"))
        .collect();
    let older = candidates[25].clone();
    store.update_navigation_catalog(Some(catalog(candidates.clone(), "hub")));
    assert_eq!(
        store
            .session_navigation
            .catalog
            .as_ref()
            .unwrap()
            .candidates
            .len(),
        30
    );
    assert_eq!(store.slot_table.candidates().len(), 24);
    assert!(store.navigation_available(&older.place));
    store
        .slot_table
        .pin_slot(0, older.place.clone(), older.title, 5000, &BTreeMap::new())
        .unwrap();
    store.update_navigation_catalog(Some(catalog(candidates, "hub")));
    assert!(store.slot_table.find_candidate(&older.place).is_some());
}

#[test]
fn workspace_identity_requires_one_consistent_path_across_catalog_fields() {
    let row = json!({"workspaces": [{"workspaceFolderAbsolutePath": "/work space"}], "trajectoryMetadata": {"workspaceUris": ["file:///work%20space"]}});
    assert_eq!(workspace_from_summary(&row).as_deref(), Some("/work space"));
    assert_eq!(
        workspace_from_summary(
            &json!({"trajectoryMetadata": {"workspaceUris": ["file:///workspace"]}})
        )
        .as_deref(),
        Some("/workspace")
    );
    for row in [
        json!({}),
        json!({"workspaces": [{"workspaceFolderAbsolutePath": "/a"}, {"workspaceFolderAbsolutePath": "/b"}]}),
        json!({"workspaces": [{"workspaceFolderAbsolutePath": "/a"}], "trajectoryMetadata": {"workspaceUris": ["file:///b"]}}),
    ] {
        assert!(workspace_from_summary(&row).is_none());
    }
}

#[test]
fn literal_percent_paths_are_not_uri_decoded() {
    let row = json!({"workspaces": [{"workspaceFolderAbsolutePath": "/work%20space", "workspaceFolderAbsoluteUri": "file:///work%2520space"}]});
    assert_eq!(
        workspace_from_summary(&row).as_deref(),
        Some("/work%20space")
    );
    let row = json!({"workspaces": [{"workspaceFolderAbsolutePath": "/100%"}]});
    assert_eq!(workspace_from_summary(&row).as_deref(), Some("/100%"));
}

#[test]
fn newer_explicit_ack_and_concurrent_history_are_never_overwritten() {
    let (_dir, mut store) = store();
    let row = candidate("a", "wm1");
    store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
    let rx = worker(&mut store);
    store.request_session_navigation(row.place.clone());
    let (_, tx) = rx.recv().unwrap();
    store.update_navigation_catalog(Some(catalog(vec![candidate("a", "wm2")], "hub")));
    store
        .dispatch_session_strip_action(SessionStripAction::AcknowledgeAllCompleted)
        .unwrap();
    tx.send(Ok(row.place.clone())).unwrap();
    store.poll_session_navigation();
    assert_eq!(
        store.lighting_arbiter.acknowledged_watermarks[&row.place.target_id()],
        "wm2"
    );
    assert_eq!(store.projection.session_strip.unread_completed_count, 0);
    let rx = worker(&mut store);
    store.request_session_navigation(row.place.clone());
    let (_, tx) = rx.recv().unwrap();
    let app = NavigationPlace::app("another.app");
    store.navigation_history.visit(app.clone());
    tx.send(Ok(row.place)).unwrap();
    store.poll_session_navigation();
    assert_eq!(store.navigation_history.current(), Some(&app));
    assert_eq!(store.navigation_history.len(), 2);
}

#[test]
fn vendor_navigation_retires_on_pause_disconnect_and_input_release() {
    for change in 0..3 {
        let (_dir, mut store) = store();
        store.set_host_execution_enabled(true).unwrap();
        let row = candidate("a", "wm");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
        let session = {
            let _entered = store.tokio_runtime.enter();
            let (link, _) = mi_transport::MockLink::new();
            DeviceSession::new(
                link,
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        store.device_session = Some(session.clone());
        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            None,
            Some(NavigationInputLease::Vendor(session.id)),
            "legacy".into(),
            "AG00".into(),
        );
        let (_, tx) = rx.recv().unwrap();
        match change {
            0 => store.set_host_execution_enabled(false).unwrap(),
            1 => session.disconnect(),
            _ => store.release_board_inputs(mi_test_support::epoch()),
        }
        tx.send(Ok(row.place)).unwrap();
        store.poll_session_navigation();
        assert!(store.navigation_history.is_empty());
        assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
        store.tokio_runtime.block_on(session.shutdown());
    }
    let (_dir, mut store) = store();
    let row = candidate("a", "wm");
    store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
    let rx = worker(&mut store);
    store.request_session_navigation(row.place.clone());
    let (_, tx) = rx.recv().unwrap();
    store.set_host_execution_enabled(false).unwrap();
    tx.send(Ok(row.place.clone())).unwrap();
    store.poll_session_navigation();
    assert_eq!(store.navigation_history.current(), Some(&row.place));
}

#[test]
#[ignore = "requires a running Antigravity and an explicitly chosen session"]
fn native_session_navigation_verifies_catalog_and_selected_url() {
    let conversation =
        std::env::var("MI_VERIFY_SESSION_ID").expect("MI_VERIFY_SESSION_ID is required");
    let catalog = poll_antigravity_daemon_candidates(&mut BTreeSet::new(), &mut BTreeMap::new())
        .expect("live catalog");
    let place = catalog.candidates.iter().find(|c| matches!(&c.place, NavigationPlace::Antigravity { conversation_id, .. } if conversation_id == &conversation)).expect("exact catalog target").place.clone();
    let project_id = catalog.project_ids.get(&conversation).map(String::as_str);
    execute_navigation(
        &MacOsSystemDriver::default(),
        &place,
        Some(&catalog.instance),
        project_id,
        &AtomicBool::new(false),
    )
    .unwrap();
}

#[test]
fn six_layer_receiver_and_workbench_resolve_the_same_dynamic_target() {
    use mi_transport::ActivationPayload;
    use std::os::unix::net::UnixDatagram;
    let (dir, mut store) = store();
    let row = candidate("dynamic", "wm");
    store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
    store.set_host_execution_enabled(true).unwrap();
    let session = {
        let _entered = store.tokio_runtime.enter();
        let (link, _) = mi_transport::MockLink::new();
        DeviceSession::new(
            link,
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig::default(),
        )
    };
    let mut running = crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
    running.installation.plan.hosts[0].actions[0] = Some(ResolvedHostAction::AgentCommand {
        adapter: "four-app".into(),
        command: "slot-open:0".into(),
    });
    running.navigation = Some(store.session_navigation.dispatch.clone());
    running.receiver.arm().unwrap();
    running.set_execution_policy(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(1),
    );
    let receiver = running.receiver.clone();
    running.start_executor(Arc::clone(&store.live_executor));
    store.six_layer_running = Some(running);
    let rx = worker(&mut store);
    let payload = serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 0)).unwrap();
    UnixDatagram::unbound()
        .unwrap()
        .send_to(&payload, receiver.path())
        .unwrap();
    receive_intent(&mut store);
    store.poll_session_navigation();
    assert!(store.session_navigation.pending.is_some());
    let (physical, reply) = rx.recv().unwrap();
    assert_eq!(physical, row.place);
    reply.send(Ok(physical.clone())).unwrap();
    store.poll_session_navigation();
    let rx = worker(&mut store);
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    let (workbench, reply) = rx.recv().unwrap();
    assert_eq!(physical, workbench);
    reply.send(Ok(workbench)).unwrap();
    store.poll_session_navigation();
    assert_eq!(store.navigation_history.entries(), &[row.place]);
    store
        .six_layer_running
        .take()
        .unwrap()
        .shutdown(&store.tokio_runtime)
        .unwrap();
}

#[test]
fn watermark_ticks_with_unchanged_slot_places_keep_physical_revision_valid() {
    let (_dir, mut store) = store();
    let initial = candidate("session-a", "wm1");
    store.update_navigation_catalog(Some(catalog(vec![initial.clone()], "hub")));
    let initial_places: Vec<_> = store
        .slot_table
        .slot_table()
        .slots()
        .iter()
        .map(|slot| slot.place.clone())
        .collect();
    assert_eq!(initial_places.len(), 6);
    let (initial_revision, initial_changed_at) = {
        let slots = store.session_navigation.dispatch.slots.lock().unwrap();
        (slots.revision, slots.changed_at)
    };

    let mut updated = candidate("session-a", "wm2");
    updated.updated_at_ms = 6000;
    store.update_navigation_catalog(Some(catalog(vec![updated.clone()], "hub")));
    let after_tick_places: Vec<_> = store
        .slot_table
        .slot_table()
        .slots()
        .iter()
        .map(|slot| slot.place.clone())
        .collect();
    assert_eq!(after_tick_places, initial_places);
    let (after_tick_revision, after_tick_changed_at) = {
        let slots = store.session_navigation.dispatch.slots.lock().unwrap();
        (slots.revision, slots.changed_at)
    };
    assert_eq!(after_tick_revision, initial_revision);
    assert_eq!(after_tick_changed_at, initial_changed_at);

    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(0),
        Some(initial_revision),
        None,
        "test".into(),
        "AG00".into(),
    );
    let (requested, reply) = rx.recv().unwrap();
    assert_eq!(requested, initial.place);
    reply.send(Ok(requested)).unwrap();
    store.poll_session_navigation();
    assert_eq!(
        store.lighting_arbiter.acknowledged_watermarks[&initial.place.target_id()],
        "wm2"
    );

    let mut other = candidate("session-b", "wm3");
    other.updated_at_ms = 7000;
    store.update_navigation_catalog(Some(catalog(vec![other.clone(), updated.clone()], "hub")));
    let slot_changed_revision = store
        .session_navigation
        .dispatch
        .slots
        .lock()
        .unwrap()
        .revision;
    assert!(slot_changed_revision > initial_revision);
    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(0),
        Some(initial_revision),
        None,
        "test".into(),
        "AG00".into(),
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(
        store.dispatched_receipts.last().unwrap().detail,
        "blocked:session_slots_changed"
    );

    store.update_navigation_catalog(Some(catalog(vec![other, updated], "replacement-hub")));
    let instance_changed_revision = store
        .session_navigation
        .dispatch
        .slots
        .lock()
        .unwrap()
        .revision;
    assert!(instance_changed_revision > slot_changed_revision);
    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(0),
        Some(slot_changed_revision),
        None,
        "test".into(),
        "AG00".into(),
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(
        store.dispatched_receipts.last().unwrap().detail,
        "blocked:session_slots_changed"
    );
}

#[test]
fn classify_antigravity_trajectories_matches_frontend_status_predicates() {
    let payload = json!({
        "busy-status": {
            "summary": "Busy Run",
            "status": "CASCADE_RUN_STATUS_BUSY",
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}],
            "trajectoryMetadata": {"projectId": "  proj-1  "}
        },
        "running-subagents": {
            "summary": "Delegating",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "hasRunningSubagents": true,
            "lastModifiedTime": "2026-04-19T12:01:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "not-fully-idle": {
            "summary": "Draining",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "notFullyIdle": true,
            "lastModifiedTime": "2026-04-19T12:02:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "waiting-steps": {
            "summary": "Needs Approval",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "waitingSteps": [{"stepIndex": 4}],
            "lastModifiedTime": "2026-04-19T12:03:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "stale-unviewed-blue-dot": {
            "summary": "Finished Two Hours Ago",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "latestExecutorTerminationReason": "EXECUTOR_TERMINATION_REASON_USER_STOPPED",
            "lastModifiedTime": "2026-04-19T08:00:00Z",
            "annotations": {"lastUserViewTime": "2026-04-19T07:30:00Z"},
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "marked-unread": {
            "summary": "Explicitly Unread",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "lastModifiedTime": "2026-04-19T09:00:00Z",
            "annotations": {
                "lastUserViewTime": "2026-04-19T09:30:00Z",
                "markedAsUnread": true
            },
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "frontmost-open": {
            "summary": "Currently Viewed In Antigravity",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "lastModifiedTime": "2026-04-19T11:59:00Z",
            "annotations": {"lastUserViewTime": "2026-04-19T10:00:00Z"},
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "errored-term": {
            "summary": "Executor Error",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "latestExecutorTerminationReason": "EXECUTOR_TERMINATION_REASON_INTERNAL_ERROR",
            "lastModifiedTime": "2026-04-19T11:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "killed-running": {
            "summary": "Killed Run Viewed",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "killed": true,
            "lastModifiedTime": "2026-04-19T10:00:00Z",
            "annotations": {"lastUserViewTime": "2026-04-19T10:01:00Z"},
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "archived-conv": {
            "summary": "Archived",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "annotations": {"archived": true},
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "battle-fork": {
            "summary": "Arena Fork",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "trajectoryMetadata": {"isBattleModeFork": true},
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "side-question": {
            "summary": "Quick Side Question",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "trajectoryType": "TRAJECTORY_TYPE_SIDE_QUESTION",
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "commit-gen": {
            "summary": "Commit Message",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "trajectoryMetadata": {"trajectoryType": "CASCADE_COMMIT_MESSAGE_GENERATION"},
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "hidden-source": {
            "summary": "Hidden Automation",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "trajectoryMetadata": {"sourceMetadata": {"hideFromConversationList": true}},
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "subagent-spec": {
            "summary": "Worker",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "trajectoryMetadata": {"subagentSpec": {"role": "builder"}},
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        }
    });

    let mut seen_running = BTreeSet::new();
    let mut completed_watermarks = BTreeMap::new();
    let (candidates, project_ids, frontmost_ack) = classify_antigravity_trajectory_summaries(
        payload.as_object().unwrap(),
        Some("frontmost-open"),
        &mut seen_running,
        &mut completed_watermarks,
    );
    assert_eq!(
        frontmost_ack,
        Some((
            NavigationPlace::antigravity("frontmost-open", "/work/repo"),
            "CASCADE_RUN_STATUS_IDLE:2026-04-19T11:59:00Z:".to_string(),
        ))
    );

    assert_eq!(
        project_ids.get("busy-status").map(String::as_str),
        Some("proj-1")
    );
    let by_id: BTreeMap<String, &FourAppLiveCandidate> = candidates
        .iter()
        .filter_map(|c| match &c.place {
            NavigationPlace::Antigravity {
                conversation_id, ..
            } => Some((conversation_id.clone(), c)),
            _ => None,
        })
        .collect();

    for excluded in [
        "archived-conv",
        "battle-fork",
        "side-question",
        "commit-gen",
        "hidden-source",
        "subagent-spec",
    ] {
        assert!(!by_id.contains_key(excluded), "{excluded} must be excluded");
    }

    assert_eq!(by_id["busy-status"].phase, FourAppSessionKind::Working);
    assert_eq!(
        by_id["running-subagents"].phase,
        FourAppSessionKind::Working
    );
    assert_eq!(by_id["not-fully-idle"].phase, FourAppSessionKind::Working);
    assert_eq!(
        by_id["waiting-steps"].phase,
        FourAppSessionKind::NeedsAttention
    );
    assert_eq!(by_id["errored-term"].phase, FourAppSessionKind::Error);
    assert_eq!(by_id["killed-running"].phase, FourAppSessionKind::Idle);

    let stale = by_id["stale-unviewed-blue-dot"];
    assert_eq!(stale.phase, FourAppSessionKind::BlueDotCompleted);
    assert!(stale.is_unread_blue_dot(&BTreeMap::new()));

    let unread = by_id["marked-unread"];
    assert_eq!(unread.phase, FourAppSessionKind::BlueDotCompleted);
    assert!(unread.is_unread_blue_dot(&BTreeMap::new()));

    let frontmost = by_id["frontmost-open"];
    assert_eq!(frontmost.phase, FourAppSessionKind::Idle);
    assert!(!frontmost.is_unread_blue_dot(&BTreeMap::new()));

    let (_, _, unread_frontmost_ack) = classify_antigravity_trajectory_summaries(
        payload.as_object().unwrap(),
        Some("marked-unread"),
        &mut BTreeSet::new(),
        &mut BTreeMap::new(),
    );
    assert!(unread_frontmost_ack.is_none());

    let (_dir, mut store) = store();
    let mut viewed_cat = catalog(candidates.clone(), "/tmp/hub");
    viewed_cat.frontmost_acknowledged = frontmost_ack;
    store.update_navigation_catalog(Some(viewed_cat));

    let (away_candidates, _, away_ack) = classify_antigravity_trajectory_summaries(
        payload.as_object().unwrap(),
        None,
        &mut BTreeSet::new(),
        &mut BTreeMap::new(),
    );
    assert!(away_ack.is_none());
    let away_frontmost = away_candidates
        .iter()
        .find(|c| c.place == NavigationPlace::antigravity("frontmost-open", "/work/repo"))
        .unwrap()
        .clone();
    assert_eq!(away_frontmost.phase, FourAppSessionKind::BlueDotCompleted);
    store.update_navigation_catalog(Some(catalog(away_candidates, "/tmp/hub")));
    assert!(!away_frontmost.is_unread_blue_dot(&store.lighting_arbiter.acknowledged_watermarks));
    assert!(!store
        .projection()
        .session_strip
        .completed_blue_dot_pills
        .iter()
        .any(|p| p.title == "Currently Viewed"));
}

#[test]
fn navigation_waits_for_non_fn_host_cleanup() {
    let (_dir, mut store) = store();
    let row = candidate("conv-cleanup", "wm-cleanup");
    store.update_navigation_catalog(Some(catalog(vec![row.clone()], "/tmp/hub")));
    let requests = worker(&mut store);
    store
        .finish_host_cleanup(Err("original window stop unconfirmed".into()))
        .unwrap_err();
    let mut history = store.navigation_history.clone();
    history.visit(row.place.clone());
    store.begin_session_navigation_with_commit(
        row.place,
        history,
        None,
        "workbench".into(),
        "session-strip".into(),
        true,
    );
    assert!(requests.try_recv().is_err());
    assert!(store.session_navigation.pending.is_none());
    assert_eq!(store.last_host_action_receipt().unwrap().outcome, "blocked");
}

#[test]
fn begin_session_navigation_rejects_when_unconfirmed_apple_fn_release_is_pending() {
    let (_dir, mut store) = store();
    let row = candidate("conv-fn", "wm-fn");
    store.update_navigation_catalog(Some(catalog(vec![row.clone()], "/tmp/hub")));
    worker(&mut store);

    let mut history = store.navigation_history.clone();
    history.visit(row.place.clone());
    store
        .live_executor
        .set_unconfirmed_apple_fn_release_for_test(Some(HeldInputId {
            session_id: 1,
            binding_id: "fn".into(),
        }));
    store.begin_session_navigation_with_commit(
        row.place.clone(),
        history,
        None,
        "workbench".into(),
        "session-strip".into(),
        true,
    );
    assert!(store.session_navigation.pending.is_none());
    assert_eq!(
        store.status_message,
        "会话未切换 · 苹果 Fn 听写键释放未确认，请点击「重试清理」"
    );
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("苹果 Fn 听写键释放未确认，请点击「重试清理」")
    );
    assert_eq!(
        store
            .last_host_action_receipt()
            .map(|receipt| receipt.detail.as_str()),
        Some("blocked:unconfirmed_apple_fn_release")
    );
}
