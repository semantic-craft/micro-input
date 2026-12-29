use super::*;

#[test]
fn codex_observations_to_catalog_excludes_unknown_prioritizes_active_and_shares_one_slot_table() {
    let observations = vec![
        codex_obs(
            "idle-new",
            "local",
            "Idle New",
            mi_macos::CodexObservedStatus::Idle,
            9_000,
            "w1",
        ),
        codex_obs(
            "idle-mid",
            "local",
            "Idle Mid",
            mi_macos::CodexObservedStatus::Idle,
            8_000,
            "w2",
        ),
        codex_obs(
            "idle-old",
            "local",
            "Idle Old",
            mi_macos::CodexObservedStatus::Idle,
            7_000,
            "w3",
        ),
        codex_obs(
            "idle-drop",
            "local",
            "Idle Drop",
            mi_macos::CodexObservedStatus::Idle,
            6_000,
            "w4",
        ),
        codex_obs(
            "working-1",
            "local",
            "Working Task",
            mi_macos::CodexObservedStatus::Working,
            2_000,
            "w5",
        ),
        codex_obs(
            "error-1",
            "local",
            "Error Task",
            mi_macos::CodexObservedStatus::Error,
            1_500,
            "w6",
        ),
        codex_obs(
            "unread-1",
            "local",
            "Unread Task",
            mi_macos::CodexObservedStatus::Unread,
            1_000,
            "w7",
        ),
        codex_obs(
            "unknown-1",
            "local",
            "Unknown Task",
            mi_macos::CodexObservedStatus::Unknown("paused".into()),
            99_000,
            "w8",
        ),
    ];
    let catalog = codex_observations_to_catalog(PathBuf::from("/tmp/codex-home"), &observations);
    assert_eq!(catalog.candidates.len(), 7);
    let phase_by_id: BTreeMap<&str, FourAppSessionKind> = catalog
        .candidates
        .iter()
        .filter_map(|c| match &c.place {
            NavigationPlace::Codex { thread_id, .. } => Some((thread_id.as_str(), c.phase)),
            _ => None,
        })
        .collect();
    assert_eq!(
        phase_by_id.get("working-1"),
        Some(&FourAppSessionKind::Working)
    );
    assert_eq!(phase_by_id.get("error-1"), Some(&FourAppSessionKind::Error));
    assert_eq!(
        phase_by_id.get("unread-1"),
        Some(&FourAppSessionKind::BlueDotCompleted)
    );
    assert_eq!(phase_by_id.get("idle-new"), Some(&FourAppSessionKind::Idle));
    assert!(!phase_by_id.contains_key("unknown-1"));

    let (_dir, mut store) = store();
    let codex_pid = store.local_codex_profile_id().unwrap();
    store.select_and_activate_profile(&codex_pid).unwrap();
    store.update_navigation_catalog(Some(catalog));

    let strip_titles: Vec<&str> = store
        .projection()
        .session_strip
        .slots
        .iter()
        .filter(|s| s.place.is_some())
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(
        strip_titles,
        vec![
            "Error Task",
            "Unread Task",
            "Working Task",
            "Idle New",
            "Idle Mid",
            "Idle Old",
        ]
    );
    let slot_targets: Vec<Option<NavigationPlace>> = store
        .codex_slot_table
        .slot_table()
        .slots()
        .iter()
        .map(|s| s.place.clone())
        .collect();
    let rev_targets: Vec<Option<NavigationPlace>> = store
        .session_navigation
        .dispatch
        .slots
        .lock()
        .unwrap()
        .targets
        .clone();
    assert_eq!(rev_targets, slot_targets);
    let lighting = store
        .codex_slot_table
        .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks);
    assert_eq!(lighting[0].status, "error");
    assert_eq!(lighting[1].status, "completed");
    assert_eq!(lighting[2].status, "running");
    assert_eq!(lighting[3].status, "idle");
}

#[test]
fn codex_empty_slot_open_rejects_without_app_or_recent_fallback() {
    let (_dir, mut store) = store();
    let codex_pid = store.local_codex_profile_id().unwrap();
    store.select_and_activate_profile(&codex_pid).unwrap();
    let observations = vec![
        codex_obs(
            "t1",
            "local",
            "One",
            mi_macos::CodexObservedStatus::Working,
            2_000,
            "w1",
        ),
        codex_obs(
            "t2",
            "local",
            "Two",
            mi_macos::CodexObservedStatus::Idle,
            1_000,
            "w2",
        ),
    ];
    store.update_navigation_catalog(Some(codex_observations_to_catalog(
        PathBuf::from("/tmp/codex-home"),
        &observations,
    )));
    let _rx = worker(&mut store);

    store.request_navigation_command(
        NavigationCommand::Slot(5),
        None,
        None,
        "workbench".into(),
        "AG05".into(),
    );
    assert!(store.session_navigation.pending.is_none());
    assert!(store.navigation_history.is_empty());
    assert_eq!(store.status_message, "会话未切换 · 目标会话当前不可用");
    assert_eq!(
        store
            .projection()
            .status_menu
            .host_caution_notice
            .as_deref(),
        Some("目标会话当前不可用")
    );
    let receipt = store.last_host_action_receipt().unwrap();
    assert!(!receipt.succeeded());
    assert!(receipt
        .detail
        .contains("blocked:session_target_unavailable"));
}

#[test]
fn codex_duplicate_titles_preserve_distinct_navigation_places_and_target_ids() {
    let (_dir, mut store) = store();
    let codex_pid = store.local_codex_profile_id().unwrap();
    store.select_and_activate_profile(&codex_pid).unwrap();
    let observations = vec![
        codex_obs(
            "thread-a",
            "local",
            "Fix Bug",
            mi_macos::CodexObservedStatus::Working,
            2_000,
            "wa",
        ),
        codex_obs(
            "thread-b",
            "remote-1",
            "Fix Bug",
            mi_macos::CodexObservedStatus::Working,
            1_000,
            "wb",
        ),
    ];
    store.update_navigation_catalog(Some(codex_observations_to_catalog(
        PathBuf::from("/tmp/codex-home"),
        &observations,
    )));

    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(0),
        None,
        None,
        "workbench".into(),
        "AG00".into(),
    );
    let (place0, tx0) = rx.recv().unwrap();
    assert_eq!(place0.target_id(), "codex:local:thread-a");
    tx0.send(Ok(place0)).unwrap();
    store.poll_session_navigation();

    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(1),
        None,
        None,
        "workbench".into(),
        "AG01".into(),
    );
    let (place1, tx1) = rx.recv().unwrap();
    assert_eq!(place1.target_id(), "codex:remote-1:thread-b");
    tx1.send(Ok(place1)).unwrap();
    store.poll_session_navigation();
    assert_eq!(store.navigation_history.len(), 2);
}

#[test]
fn codex_disappeared_or_stale_revision_fails_closed_without_mutating_history_or_acks() {
    let missing_home = tempfile::tempdir().unwrap();
    let place = NavigationPlace::codex("missing-thread", "local", "/work/codex-repo");
    let cancelled = AtomicBool::new(false);
    let (_dir, mut store) = store();
    let driver = mi_macos::RecordingOsDriver::default();
    let err = execute_navigation(
        &driver,
        &place,
        Some(&CatalogInstance::Codex {
            codex_home: missing_home.path().to_path_buf(),
        }),
        None,
        &cancelled,
    )
    .unwrap_err();
    assert!(err.contains("blocked:session_catalog_unavailable"));
    assert!(driver.events().is_empty());

    let codex_pid = store.local_codex_profile_id().unwrap();
    store.select_and_activate_profile(&codex_pid).unwrap();
    let initial = codex_observations_to_catalog(
        missing_home.path().to_path_buf(),
        &[codex_obs(
            "t-stale",
            "local",
            "Unread One",
            mi_macos::CodexObservedStatus::Unread,
            5_000,
            "wm-stale",
        )],
    );
    store.update_navigation_catalog(Some(initial));
    let stale_rev = {
        let guard = store.session_navigation.dispatch.slots.lock().unwrap();
        (guard.revision, guard.targets[0].clone().unwrap())
    };
    let replacement = codex_observations_to_catalog(
        missing_home.path().to_path_buf(),
        &[codex_obs(
            "t-other",
            "local",
            "Other",
            mi_macos::CodexObservedStatus::Working,
            6_000,
            "wm-other",
        )],
    );
    store.update_navigation_catalog(Some(replacement));

    let _rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(0),
        Some(stale_rev.0),
        None,
        "workbench".into(),
        "AG00".into(),
    );
    assert!(store.session_navigation.pending.is_none());
    assert!(store.navigation_history.is_empty());
    assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
    assert_eq!(
        store.status_message,
        "会话未切换 · 会话列表已更新，请重新按键切换"
    );
    assert_eq!(
        store
            .last_host_action_receipt()
            .map(|receipt| receipt.detail.as_str()),
        Some("blocked:session_slots_changed")
    );
}

#[test]
fn codex_confirmed_navigation_commits_history_and_acknowledges_unread_watermark() {
    let (_dir, mut store) = store();
    let codex_pid = store.local_codex_profile_id().unwrap();
    store.select_and_activate_profile(&codex_pid).unwrap();
    let catalog = codex_observations_to_catalog(
        PathBuf::from("/tmp/codex-home"),
        &[codex_obs(
            "t-unread",
            "local",
            "Completed Thread",
            mi_macos::CodexObservedStatus::Unread,
            5_000,
            "wm-codex-1",
        )],
    );
    let expected_place = catalog.candidates[0].place.clone();
    store.update_navigation_catalog(Some(catalog));
    assert_eq!(
        store
            .projection()
            .session_strip
            .completed_blue_dot_pills
            .len(),
        1
    );

    let rx = worker(&mut store);
    store.request_navigation_command(
        NavigationCommand::Slot(0),
        None,
        None,
        "workbench".into(),
        "AG00".into(),
    );
    let (place, tx) = rx.recv().unwrap();
    assert_eq!(place, expected_place);
    tx.send(Ok(place.clone())).unwrap();
    store.poll_session_navigation();

    assert_eq!(store.navigation_history.current(), Some(&expected_place));
    assert_eq!(
        store
            .lighting_arbiter
            .acknowledged_watermarks
            .get(&expected_place.target_id())
            .map(String::as_str),
        Some("wm-codex-1")
    );
    assert!(store
        .projection()
        .session_strip
        .completed_blue_dot_pills
        .is_empty());
}

#[test]
fn native_codex_top_six_receiver_controls_navigate_our_catalog_with_native_identity() {
    use mi_transport::ActivationPayload;
    use std::os::unix::net::UnixDatagram;

    for locked in [false, true] {
        let (dir, mut store) = store();
        let local_codex = store.local_codex_profile_id().unwrap();
        store.select_and_activate_profile(&local_codex).unwrap();
        store
            .dispatch_session_strip_action(
                crate::session_strip::SessionStripAction::BindTopSixAsSessionKeys,
            )
            .unwrap();
        let native = store
            .find_canonical_profile_id(CanonicalAgent::Codex)
            .unwrap();
        store.select_and_activate_profile(&native).unwrap();
        store.set_host_execution_enabled(true).unwrap();
        if locked {
            store
                .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(true))
                .unwrap();
        }
        assert_eq!(
            store.desired_live_session_source(),
            LiveSessionSource::Codex
        );
        let observations = (0..6)
            .map(|slot| {
                codex_obs(
                    &format!("native-{slot}"),
                    "local",
                    &format!("Thread {slot}"),
                    mi_macos::CodexObservedStatus::Working,
                    6000 - slot,
                    &format!("wm-{slot}"),
                )
            })
            .collect::<Vec<_>>();
        store.update_navigation_catalog(Some(codex_observations_to_catalog(
            dir.path().join("codex-home"),
            &observations,
        )));
        let acks = store.lighting_arbiter.acknowledged_watermarks.clone();
        for slot in 0..6 {
            store
                .codex_slot_table
                .pin_slot(
                    slot,
                    NavigationPlace::codex(format!("native-{slot}"), "local", "/work/codex-repo"),
                    format!("Thread {slot}"),
                    1000,
                    &acks,
                )
                .unwrap();
        }
        store.refresh_navigation_revision();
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
        running.installation.plan = store.projection_inputs().compiled_six_layer_plan().unwrap();
        running.set_routing_context(
            store.build_six_layer_routing_mode(),
            Some("com.openai.codex"),
        );
        running.navigation = Some(store.session_navigation.dispatch.clone());
        running.receiver.arm().unwrap();
        running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
        let receiver = running.receiver.clone();
        running.start_executor(Arc::clone(&store.live_executor));
        store.six_layer_running = Some(running);
        for slot in 0..6 {
            let rx = worker(&mut store);
            let payload =
                serde_json::to_vec(&ActivationPayload::new(receiver.generation(), slot)).unwrap();
            UnixDatagram::unbound()
                .unwrap()
                .send_to(&payload, receiver.path())
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while store.session_navigation.pending.is_none() {
                assert!(
                    Instant::now() < deadline,
                    "slot {slot} navigation was not delivered"
                );
                store.poll_session_navigation();
                std::thread::sleep(Duration::from_millis(5));
            }
            let pending = store.session_navigation.pending.as_ref().unwrap();
            assert_eq!(pending.profile, native);
            assert_eq!(pending.binding, format!("AG{slot:02}"));
            let (place, reply) = rx.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(
                place,
                NavigationPlace::codex(format!("native-{slot}"), "local", "/work/codex-repo")
            );
            reply.send(Ok(place.clone())).unwrap();
            store.poll_session_navigation();
            assert_eq!(store.navigation_history.current(), Some(&place));
            assert_eq!(store.last_host_action_receipt().unwrap().profile_id, native);
        }
        assert_eq!(store.navigation_history.len(), 6);
        assert!(store
            .six_layer_running
            .as_ref()
            .unwrap()
            .receipts
            .as_ref()
            .unwrap()
            .try_recv()
            .is_err());
        store
            .six_layer_running
            .take()
            .unwrap()
            .shutdown(&store.tokio_runtime)
            .unwrap();
    }
}
