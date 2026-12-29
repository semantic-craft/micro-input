use super::*;
#[test]
fn keepalive_counter_only_counts_antigravity_republishes() {
    let tx = RuntimeInbox::default();
    let beats = state::sessions::LiveHeartbeats::new(mi_test_support::epoch());
    let count = || mi_macos::perf::snapshot_counters().ag_keepalive_emits;
    for (source, expected) in [
        (LiveSessionSource::Codex, 0),
        (LiveSessionSource::Antigravity, 1),
    ] {
        let mut emitter = LiveCatalogEmitter::default();
        let before = count();
        for epoch in [0, 0, 1] {
            emitter
                .publish(&tx, &beats, source, epoch, None, true)
                .unwrap();
        }
        assert_eq!(count() - before, expected, "{source:?}");
    }
}

#[test]
fn live_catalog_emitter_skips_unchanged_polls_beyond_ttl() {
    let t0 = mi_test_support::epoch();
    let make_cat = |phase: FourAppSessionKind| NavigationCatalog {
        instance: CatalogInstance::Antigravity(AntigravityInstance {
            hub: "hub-1".into(),
            pid: 42,
            ui_port: 8443,
            http_port: 8080,
        }),
        observed_at: t0,
        candidates: vec![make_ag_candidate("c1", phase, 10_000)],
        project_ids: BTreeMap::new(),
        frontmost_acknowledged: None,
    };

    let mut emitter = LiveCatalogEmitter::default();
    assert_eq!(emitter.observe(None, 0), CatalogEmission::Changed);
    assert_eq!(emitter.observe(None, 0), CatalogEmission::Skip);
    let mut idle_cat = make_cat(FourAppSessionKind::Idle);
    assert_eq!(
        emitter.observe(Some(&idle_cat), 0),
        CatalogEmission::Changed
    );
    idle_cat.observed_at += Duration::from_secs(14);
    assert_eq!(emitter.observe(Some(&idle_cat), 0), CatalogEmission::Skip);
    let working_cat = make_cat(FourAppSessionKind::Working);
    assert_eq!(
        emitter.observe(Some(&working_cat), 0),
        CatalogEmission::Changed
    );

    assert_eq!(emitter.observe(None, 1), CatalogEmission::Changed);
    assert_eq!(emitter.observe(None, 2), CatalogEmission::Republish);
    assert_eq!(emitter.observe(None, 2), CatalogEmission::Skip);
    let unread_cat = make_cat(FourAppSessionKind::BlueDotCompleted);
    assert!(
        !catalog_has_active_candidates(Some(&unread_cat), false),
        "background unread catalog must back off to idle polling interval"
    );
    assert!(
        catalog_has_active_candidates(Some(&unread_cat), true),
        "frontmost unread catalog must stay on fast polling interval for quick ack"
    );
    assert!(
        catalog_has_active_candidates(Some(&working_cat), false),
        "working catalog must stay on fast polling interval even in background"
    );

    assert_eq!(
        live_poller_wait_interval(false, false),
        LIVE_POLLER_IDLE_INTERVAL
    );
    assert_eq!(
        live_poller_wait_interval(true, false),
        LIVE_POLLER_ACTIVE_INTERVAL
    );
    assert_eq!(
        live_poller_wait_interval(false, true),
        LIVE_POLLER_ACTIVE_INTERVAL
    );
}

#[test]
fn antigravity_cadence_backs_off_only_after_a_stable_poll() {
    let now = mi_test_support::epoch();
    let mut emitter = LiveCatalogEmitter::default();
    let mut catalog = NavigationCatalog {
        instance: CatalogInstance::Antigravity(test_instance()),
        observed_at: now,
        candidates: vec![make_ag_candidate(
            "c1",
            FourAppSessionKind::BlueDotCompleted,
            10000,
        )],
        project_ids: BTreeMap::new(),
        frontmost_acknowledged: None,
    };
    let mut tick = |cat: &NavigationCatalog| {
        let emission = emitter.observe(Some(cat), 0);
        live_poller_wait_interval(emission.ag_needs_fast_poll(Some(cat)), false)
    };
    for phase in [
        FourAppSessionKind::BlueDotCompleted,
        FourAppSessionKind::Error,
    ] {
        catalog.candidates[0].phase = phase;
        assert_eq!(tick(&catalog), Duration::from_millis(1500));
        catalog.observed_at += Duration::from_secs(1);
        assert_eq!(tick(&catalog), Duration::from_secs(4));
        catalog.observed_at += Duration::from_secs(4);
        assert_eq!(tick(&catalog), Duration::from_secs(4));
    }
    catalog
        .candidates
        .push(make_ag_candidate("c2", FourAppSessionKind::Working, 20000));
    assert_eq!(tick(&catalog), Duration::from_millis(1500));
    assert_eq!(tick(&catalog), Duration::from_millis(1500));
}

#[test]
fn frontmost_checks_follow_window_changes_and_unconfirmed_watermarks() {
    let mut cache = AntigravityPollCache::default();
    let mut seen = BTreeSet::new();
    let mut transitions = BTreeMap::new();
    let mut poll = |instance: &AntigravityInstance,
                    status: &str,
                    manual: bool,
                    focus,
                    selected: Option<&str>| {
        let body = serde_json::to_vec(&serde_json::json!({"trajectorySummaries":{"c1":{
            "summary":"Conv", "status":status, "lastModifiedTime":"2026-11-21T14:00:00Z",
            "annotations":{"markedAsUnread":manual},
            "workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]
        }}}))
        .unwrap();
        let mut crawled = false;
        let result = cache
            .classify_and_confirm(
                instance,
                &body,
                &mut seen,
                &mut transitions,
                |_| focus,
                || {
                    crawled = true;
                    selected.map(str::to_owned)
                },
            )
            .unwrap();
        (crawled, result.0[0].phase, result.2.is_some())
    };
    let mut instance = test_instance();
    let running = "CASCADE_RUN_STATUS_RUNNING";
    let idle = "CASCADE_RUN_STATUS_IDLE";
    let error = "CASCADE_RUN_STATUS_ERROR";
    assert!(poll(&instance, running, false, Some(true), None).0);
    assert!(!poll(&instance, running, false, Some(false), None).0);
    assert!(poll(&instance, running, false, Some(true), None).0);
    instance.ui_port += 1;
    assert!(poll(&instance, running, false, Some(false), None).0);
    assert_eq!(
        poll(&instance, idle, false, Some(false), None),
        (true, FourAppSessionKind::BlueDotCompleted, false)
    );
    // Unchanged window + unchanged body with unacknowledged background BlueDotCompleted
    // must not re-crawl AX on repeat polls.
    assert_eq!(
        poll(&instance, idle, false, Some(false), Some("c1")),
        (false, FourAppSessionKind::BlueDotCompleted, false)
    );
    // Window change immediately triggers re-crawl and acknowledges the selected session.
    assert_eq!(
        poll(&instance, idle, false, Some(true), Some("c1")),
        (true, FourAppSessionKind::Idle, true)
    );
    assert!(!poll(&instance, idle, false, Some(false), None).0);
    assert_eq!(
        poll(&instance, error, false, None, None),
        (false, FourAppSessionKind::Error, false)
    );
    assert_eq!(
        poll(&instance, error, false, Some(false), Some("c1")),
        (true, FourAppSessionKind::Idle, true)
    );
    assert_eq!(
        poll(&instance, idle, true, Some(false), Some("c1")),
        (false, FourAppSessionKind::BlueDotCompleted, false)
    );
    assert_eq!(
        poll(&instance, idle, true, Some(true), Some("c1")),
        (true, FourAppSessionKind::BlueDotCompleted, false)
    );
}

#[test]
fn pending_blue_dot_crawls_at_most_once_until_window_body_or_focus_changes() {
    let mut cache = AntigravityPollCache::default();
    let mut seen = BTreeSet::new();
    let mut transitions = BTreeMap::new();
    let instance = test_instance();

    let make_body = |c2_mod: &str, include_c3: bool| {
        let mut map = serde_json::Map::new();
        map.insert(
            "c1".into(),
            serde_json::json!({
                "summary": "Viewed Conv",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "lastModifiedTime": "2026-11-21T14:00:00Z",
                "annotations": {"lastUserViewTime": "2026-11-21T14:05:00Z"},
                "workspaces": [{"workspaceFolderAbsoluteUri": "file:///ws/a"}]
            }),
        );
        map.insert(
            "c2".into(),
            serde_json::json!({
                "summary": "Background Done",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "lastModifiedTime": c2_mod,
                "annotations": {"lastUserViewTime": "2026-11-21T13:00:00Z"},
                "workspaces": [{"workspaceFolderAbsoluteUri": "file:///ws/a"}]
            }),
        );
        if include_c3 {
            map.insert(
                "c3".into(),
                serde_json::json!({
                    "summary": "Second Background Done",
                    "status": "CASCADE_RUN_STATUS_IDLE",
                    "lastModifiedTime": "2026-11-21T14:20:00Z",
                    "annotations": {"lastUserViewTime": "2026-11-21T13:00:00Z"},
                    "workspaces": [{"workspaceFolderAbsoluteUri": "file:///ws/a"}]
                }),
            );
        }
        serde_json::to_vec(&serde_json::json!({"trajectorySummaries": map})).unwrap()
    };

    let body_v1 = make_body("2026-11-21T14:10:00Z", false);
    let mut crawl_count = 0usize;
    for i in 0..10 {
        let focus = if i == 0 { Some(true) } else { Some(false) };
        let classified = cache
            .classify_and_confirm(
                &instance,
                &body_v1,
                &mut seen,
                &mut transitions,
                |_| focus,
                || {
                    crawl_count += 1;
                    Some("c1".to_string())
                },
            )
            .unwrap();
        let c2 = classified
            .0
            .iter()
            .find(|c| c.title == "Background Done")
            .unwrap();
        assert_eq!(c2.phase, FourAppSessionKind::BlueDotCompleted);
    }
    assert_eq!(
        crawl_count, 1,
        "10 identical polls with unacknowledged background BlueDotCompleted must crawl at most once"
    );

    // Window change immediately re-crawls and acknowledges c2 when opened.
    let opened_c2 = cache
        .classify_and_confirm(
            &instance,
            &body_v1,
            &mut seen,
            &mut transitions,
            |_| Some(true),
            || {
                crawl_count += 1;
                Some("c2".to_string())
            },
        )
        .unwrap();
    assert_eq!(crawl_count, 2);
    let c2 = opened_c2
        .0
        .iter()
        .find(|c| c.title == "Background Done")
        .unwrap();
    assert_eq!(c2.phase, FourAppSessionKind::Idle);
    assert_eq!(
        opened_c2.2.as_ref().map(|(p, _)| p.target_id()),
        Some(c2.place.target_id())
    );

    // Body change with unchanged window immediately re-crawls once, then suppresses repeats.
    let body_v2 = make_body("2026-11-21T14:10:00Z", true);
    for _ in 0..10 {
        let classified = cache
            .classify_and_confirm(
                &instance,
                &body_v2,
                &mut seen,
                &mut transitions,
                |_| Some(false),
                || {
                    crawl_count += 1;
                    Some("c1".to_string())
                },
            )
            .unwrap();
        let c3 = classified
            .0
            .iter()
            .find(|c| c.title == "Second Background Done")
            .unwrap();
        assert_eq!(c3.phase, FourAppSessionKind::BlueDotCompleted);
    }
    assert_eq!(
        crawl_count, 3,
        "body change must trigger exactly one re-crawl across 10 identical follow-up polls"
    );

    // Leaving Antigravity resets the pending gate so returning re-crawls and acknowledges c3.
    let bg = cache
        .classify_and_confirm(
            &instance,
            &body_v2,
            &mut seen,
            &mut transitions,
            |_| None,
            || {
                crawl_count += 1;
                Some("c3".to_string())
            },
        )
        .unwrap();
    assert_eq!(crawl_count, 3);
    assert!(bg.2.is_none());

    let returned = cache
        .classify_and_confirm(
            &instance,
            &body_v2,
            &mut seen,
            &mut transitions,
            |_| Some(false),
            || {
                crawl_count += 1;
                Some("c3".to_string())
            },
        )
        .unwrap();
    assert_eq!(crawl_count, 4);
    let c3 = returned
        .0
        .iter()
        .find(|c| c.title == "Second Background Done")
        .unwrap();
    assert_eq!(c3.phase, FourAppSessionKind::Idle);
    assert_eq!(
        returned.2.as_ref().map(|(p, _)| p.target_id()),
        Some(c3.place.target_id())
    );

    // Another body change on c2 immediately re-crawls without a window change.
    let body_v3 = make_body("2026-11-21T14:30:00Z", true);
    let ack_body = cache
        .classify_and_confirm(
            &instance,
            &body_v3,
            &mut seen,
            &mut transitions,
            |_| Some(false),
            || {
                crawl_count += 1;
                Some("c2".to_string())
            },
        )
        .unwrap();
    assert_eq!(crawl_count, 5);
    let c2_after = ack_body
        .0
        .iter()
        .find(|c| c.title == "Background Done")
        .unwrap();
    assert_eq!(c2_after.phase, FourAppSessionKind::Idle);
    assert_eq!(
        ack_body.2.as_ref().map(|(p, _)| p.target_id()),
        Some(c2_after.place.target_id())
    );
}

#[test]
fn codex_poller_wait_interval_prefers_wal_idle_window_and_falls_back_cleanly() {
    assert_eq!(
        codex_poller_wait_interval(true, true),
        LIVE_POLLER_ACTIVE_INTERVAL
    );
    assert_eq!(
        codex_poller_wait_interval(true, false),
        LIVE_POLLER_ACTIVE_INTERVAL
    );
    assert_eq!(
        codex_poller_wait_interval(false, true),
        CODEX_WAL_IDLE_INTERVAL
    );
    assert_eq!(
        codex_poller_wait_interval(false, false),
        LIVE_POLLER_IDLE_INTERVAL
    );
}

#[cfg(target_os = "macos")]
#[test]
fn codex_wal_waiter_wakes_on_wal_write_and_external_wake_without_fd_leaks() {
    use std::io::Write;
    use std::sync::mpsc;

    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("state_5.sqlite");
    let wal_path = dir.path().join("state_5.sqlite-wal");
    fs::write(&db_path, b"db").unwrap();
    fs::write(&wal_path, b"wal-0").unwrap();

    let open_fd_count = || fs::read_dir("/dev/fd").unwrap().count();
    let baseline_fds = open_fd_count();

    let live_source = Arc::new((
        Mutex::new(LiveSessionSourceState {
            source: LiveSessionSource::Codex,
            generation: 0,
            codex_generation: 0,
            codex_waker: None,
        }),
        Condvar::new(),
    ));
    let tx = RuntimeInbox::default();
    let (done_tx, done_rx) = mpsc::channel();
    let (ready_tx, ready_rx) = mpsc::channel();

    let worker_source = Arc::clone(&live_source);
    let worker_tx = tx.clone();
    let codex_home = dir.path().to_path_buf();
    let handle = std::thread::spawn(move || {
        let mut waiter = CodexWalWaiter::new(Arc::clone(&worker_source), Some(codex_home));
        assert!(waiter.has_watcher());
        waiter.wait_ready = Some(ready_tx);
        for _ in 0..3 {
            let (source_gen, codex_gen) = {
                let guard = worker_source.0.lock().unwrap();
                (guard.generation, guard.codex_generation)
            };

            let outcome = waiter.wait_for_next_poll(
                &worker_tx,
                source_gen,
                codex_gen,
                false,
                mi_test_support::epoch(),
            );
            done_tx.send(outcome).unwrap();
            if worker_tx.is_closed() {
                break;
            }
        }
    });

    // 1. Idle 30s wait wakes promptly on a real -wal write.
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let write_at = mi_test_support::Latency::start();
    {
        let mut f = fs::OpenOptions::new().append(true).open(&wal_path).unwrap();
        f.write_all(b"-frame1").unwrap();
        f.flush().unwrap();
    }
    let wal_outcome = done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("idle CodexWalWaiter must wake promptly on -wal write");
    assert_eq!(wal_outcome, CodexWaitOutcome::WalChanged);
    assert!(
        write_at.elapsed() < Duration::from_secs(1),
        "WAL write wake exceeded 1s"
    );

    // 2. Idle 30s wait wakes promptly on external waker (source/foreground change).
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let wake_at = mi_test_support::Latency::start();
    let waker = {
        let mut guard = live_source.0.lock().unwrap();
        guard.codex_generation = guard.codex_generation.wrapping_add(1);
        live_source.1.notify_all();
        guard.codex_waker.clone().expect("codex_waker registered")
    };
    waker.wake().unwrap();
    drop(waker);
    let ext_outcome = done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("idle CodexWalWaiter must wake promptly on CodexWalWaker");
    assert_eq!(ext_outcome, CodexWaitOutcome::ExternalWake);
    assert!(
        wake_at.elapsed() < Duration::from_secs(1),
        "external wake exceeded 1s"
    );

    // 3. Shutdown closes inbox + wakes watcher cleanly and drops all fds.
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    tx.close();
    let waker = {
        let mut guard = live_source.0.lock().unwrap();
        guard.generation = guard.generation.wrapping_add(1);
        live_source.1.notify_all();
        guard.codex_waker.clone()
    };
    if let Some(waker) = waker {
        let _ = waker.wake();
    }
    let shutdown_outcome = done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("shutdown wake must interrupt idle wait");
    assert_eq!(shutdown_outcome, CodexWaitOutcome::ExternalWake);
    handle.join().unwrap();
    assert!(
        live_source.0.lock().unwrap().codex_waker.is_none(),
        "codex_waker must be cleared on poller exit"
    );

    // Repeat 64 attach/drop cycles (each opens kqueue + dir + file fds) to confirm zero fd leaks.
    for _ in 0..64 {
        let waiter = CodexWalWaiter::new(Arc::clone(&live_source), Some(dir.path().into()));
        assert!(waiter.has_watcher());
        drop(waiter);
    }
    assert!(live_source.0.lock().unwrap().codex_waker.is_none());
    let after_fds = open_fd_count();
    assert!(
        after_fds < baseline_fds + 32,
        "possible fd leak across 64 cycles: baseline={baseline_fds}, after={after_fds}"
    );
}

#[test]
fn codex_wal_waiter_falls_back_when_missing_and_attaches_when_codex_home_appears() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-codex-yet");
    let live_source = Arc::new((
        Mutex::new(LiveSessionSourceState {
            source: LiveSessionSource::Codex,
            generation: 0,
            codex_generation: 0,
            codex_waker: None,
        }),
        Condvar::new(),
    ));
    let tx = RuntimeInbox::default();

    let mut waiter = CodexWalWaiter::new(Arc::clone(&live_source), Some(missing.clone()));
    assert!(!waiter.has_watcher());
    assert!(live_source.0.lock().unwrap().codex_waker.is_none());

    // Fallback wait wakes promptly when inbox closes + condvar notifies.
    let wake_source = Arc::clone(&live_source);
    let wake_tx = tx.clone();
    let (ready, waiting) = std::sync::mpsc::channel();
    waiter.wait_ready = Some(ready);
    let notifier = std::thread::spawn(move || {
        waiting.recv_timeout(Duration::from_secs(2)).unwrap();
        wake_tx.close();
        let mut guard = wake_source.0.lock().unwrap();
        guard.generation = guard.generation.wrapping_add(1);
        wake_source.1.notify_all();
    });
    let started = mi_test_support::Latency::start();
    let outcome = waiter.wait_for_next_poll(&tx, 0, 0, false, mi_test_support::epoch());
    notifier.join().unwrap();
    assert_eq!(outcome, CodexWaitOutcome::Fallback);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "fallback wait must wake immediately on shutdown"
    );

    // Once ~/.codex appears on macOS, ensure_attached attaches seamlessly.
    fs::create_dir_all(&missing).unwrap();
    waiter.ensure_attached();
    #[cfg(target_os = "macos")]
    {
        assert!(waiter.has_watcher());
        assert!(live_source.0.lock().unwrap().codex_waker.is_some());
    }
    drop(waiter);
    assert!(live_source.0.lock().unwrap().codex_waker.is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn workbench_store_wakes_codex_wal_waiter_on_wake_and_codex_foreground() {
    use std::sync::mpsc;

    let doc_dir = tempfile::tempdir().unwrap();
    let codex_dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(doc_dir.path()).unwrap();
    let live_source = Arc::clone(&store.live_session_source);
    let tx = store.hardware_event_tx.clone();
    let codex_home = codex_dir.path().to_path_buf();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();

    let handle = std::thread::spawn(move || {
        let mut waiter = CodexWalWaiter::new(Arc::clone(&live_source), Some(codex_home));
        assert!(waiter.has_watcher());
        waiter.wait_ready = Some(ready_tx);
        for _ in 0..2 {
            let (source_gen, codex_gen) = {
                let guard = live_source.0.lock().unwrap();
                (guard.generation, guard.codex_generation)
            };

            let outcome = waiter.wait_for_next_poll(
                &tx,
                source_gen,
                codex_gen,
                false,
                mi_test_support::epoch(),
            );
            done_tx.send(outcome).unwrap();
        }
    });

    // 1. Switching foreground to Codex wakes the idle kqueue waiter without bumping AG generation.
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let ag_gen_before = store.live_session_source.0.lock().unwrap().generation;
    store.foreground_changed(Some("com.openai.codex"));
    assert_eq!(
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        CodexWaitOutcome::ExternalWake
    );
    assert_eq!(
        store.live_session_source.0.lock().unwrap().generation,
        ag_gen_before,
        "Codex foreground wake must not spuriously bump Antigravity generation"
    );

    // 2. wake_live_session_poller wakes the idle kqueue waiter and bumps shared generation.
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    store.wake_live_session_poller();
    assert_eq!(
        done_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        CodexWaitOutcome::ExternalWake
    );
    assert_eq!(
        store.live_session_source.0.lock().unwrap().generation,
        ag_gen_before.wrapping_add(1)
    );
    handle.join().unwrap();
    assert!(store
        .live_session_source
        .0
        .lock()
        .unwrap()
        .codex_waker
        .is_none());
}

#[test]
fn antigravity_poll_cache_reuses_classification_when_raw_body_and_frontmost_unchanged() {
    let mut cache = AntigravityPollCache::default();
    let instance = test_instance();
    let payload = br#"{"trajectorySummaries":{"c1":{"summary":"Idle Conv","status":"CASCADE_RUN_STATUS_IDLE","lastModifiedTime":"2026-11-21T14:00:00Z","annotations":{"lastUserViewTime":"2026-11-21T14:05:00Z"},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]}}}"#;
    let mut seen = BTreeSet::new();
    let mut wms = BTreeMap::new();
    let first = cache
        .classify_or_reuse(&instance, payload, &mut seen, &mut wms)
        .unwrap();
    assert_eq!(first.0.len(), 1);
    assert_eq!(first.0[0].phase, FourAppSessionKind::Idle);

    let second = cache
        .classify_or_reuse(&instance, payload, &mut seen, &mut wms)
        .unwrap();
    assert_eq!(second.0, first.0);

    let changed_payload = br#"{"trajectorySummaries":{"c1":{"summary":"Working Conv","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:06:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]}}}"#;
    let third = cache
        .classify_or_reuse(&instance, changed_payload, &mut seen, &mut wms)
        .unwrap();
    assert_eq!(third.0.len(), 1);
    assert_eq!(third.0[0].phase, FourAppSessionKind::Working);
}

#[test]
fn typed_parser_handles_over_4mib_payload_with_subagents_and_hash_cache_reuse() {
    let mut raw = String::with_capacity(5 * 1024 * 1024);
    raw.push_str(r#"{"trajectorySummaries":{"#);
    raw.push_str(
        r#""parent-1":{"summary":"Main Task","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:00:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/main"}],"trajectoryMetadata":{"projectId":"proj-1"},"extraBlob":{"deep":[1,2,3]}},"#,
    );
    raw.push_str(
        r#""sub-wait":{"summary":"Waiting Sub","status":"CASCADE_RUN_STATUS_IDLE","waitingSteps":[{"id":"step-1","payload":"ignored"}],"trajectoryMetadata":{"parentConversationId":"parent-1","subagentSpec":{"large":"ignored"}},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/main"}]},"#,
    );
    raw.push_str(
        r#""unread-1":{"summary":"Unread Task","status":"CASCADE_RUN_STATUS_IDLE","lastModifiedTime":"2026-11-21T14:05:00Z","annotations":{"lastUserViewTime":"2026-11-21T14:00:00Z","markedAsUnread":true},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/main"}]}"#,
    );
    let padding = "z".repeat(2_000);
    for i in 0..2_200usize {
        use std::fmt::Write;
        let _ = write!(
            raw,
            r#","sub-{i}":{{"summary":"Sub {i}","status":"CASCADE_RUN_STATUS_IDLE","annotations":{{"antigravity.isSubagent":"true"}},"trajectoryMetadata":{{"parentConversationId":"parent-1","nestingDepth":1,"subagentSpec":{{"blob":"{padding}"}}}},"workspaces":[{{"workspaceFolderAbsoluteUri":"file:///ws/main"}}]}}"#
        );
    }
    raw.push_str("}}");
    let bytes = raw.as_bytes();
    assert!(
        bytes.len() > 4 * 1024 * 1024,
        "synthetic payload must exceed legacy 4 MiB cap, got {}",
        bytes.len()
    );
    assert!(bytes.len() < MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES);

    let mut cache = AntigravityPollCache::default();
    let instance = test_instance();
    let mut seen = BTreeSet::new();
    let mut wms = BTreeMap::new();

    let first = cache
        .classify_or_reuse(&instance, bytes, &mut seen, &mut wms)
        .unwrap();
    assert_eq!(first.0.len(), 2);
    assert_eq!(first.1.get("parent-1").map(String::as_str), Some("proj-1"));
    let by_title: BTreeMap<&str, &FourAppLiveCandidate> =
        first.0.iter().map(|c| (c.title.as_str(), c)).collect();
    assert_eq!(
        by_title["Main Task"].phase,
        FourAppSessionKind::NeedsAttention
    );
    assert_eq!(
        by_title["Main Task"].status_detail.as_deref(),
        Some("子代理等待审批或用户输入")
    );
    assert_eq!(
        by_title["Unread Task"].phase,
        FourAppSessionKind::BlueDotCompleted
    );
    assert!(by_title["Unread Task"].watermark.ends_with(":unread"));
    assert_eq!(cache.last_body_fingerprint, Some(body_fingerprint(bytes)));

    let reused = cache
        .classify_or_reuse(&instance, bytes, &mut seen, &mut wms)
        .unwrap();
    assert_eq!(reused.0, first.0);
    assert_eq!(reused.1, first.1);
}

#[test]
fn disconnect_rows_freeze_semantics_to_at_most_two_emissions_and_backoff_exponentially() {
    let mut tracker = AntigravityLivenessTracker::new();
    let mut emitter = LiveCatalogEmitter::default();
    let tx = RuntimeInbox::default();
    let beats = state::sessions::LiveHeartbeats::new(mi_test_support::epoch());
    let t0 = mi_test_support::epoch();
    let now_ms = 1_700_000_000_000u64;
    let mut total_emitted = 0usize;
    let mut total_inbox_events = 0usize;
    let mut observed_backoffs = Vec::new();

    for (secs, expected_phase) in [
        (0u64, None),
        (3, Some(FourAppSessionKind::NeedsAttention)),
        (8, Some(FourAppSessionKind::NeedsAttention)),
        (23, Some(FourAppSessionKind::Error)),
        (53, Some(FourAppSessionKind::Error)),
        (83, Some(FourAppSessionKind::Error)),
    ] {
        let update = tracker.reconcile_poll_result(
            None,
            || Some(4242),
            t0 + Duration::from_secs(secs),
            now_ms + secs * 1_000,
        );
        observed_backoffs.push(antigravity_poller_wait_interval(
            false,
            tracker.consecutive_failures(),
            Duration::from_millis(50),
        ));
        if let AntigravityPollUpdate::Replace(cat) = update {
            if let Some(phase) = expected_phase {
                let row = &cat.as_ref().unwrap().candidates[0];
                assert_eq!(row.phase, phase);
                assert_eq!(row.last_modified_ms, now_ms);
                assert_eq!(row.updated_at_ms, now_ms);
            }
            let emission = emitter
                .publish(
                    &tx,
                    &beats,
                    LiveSessionSource::Antigravity,
                    0,
                    cat,
                    tracker.disconnect.is_none(),
                )
                .unwrap();
            let delivered = tx.take_batch().len();
            total_inbox_events += delivered;
            if emission != CatalogEmission::Skip {
                assert_eq!(delivered, 1);
                total_emitted += 1;
            } else {
                assert_eq!(delivered, 0);
            }
        } else {
            assert!(expected_phase.is_none());
        }
    }

    assert_eq!(total_emitted, 2, "must emit only warn once and error once");
    assert_eq!(total_inbox_events, 2);
    assert_eq!(
        observed_backoffs,
        vec![
            Duration::from_secs(3),
            Duration::from_secs(5),
            Duration::from_secs(15),
            Duration::from_secs(30),
            Duration::from_secs(30),
            Duration::from_secs(30),
        ]
    );

    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let mut stale_disconnect = emitter.last_catalog.clone().unwrap();
    stale_disconnect.observed_at = mi_test_support::epoch()
        - session_navigation::ANTIGRAVITY_CATALOG_TTL
        - Duration::from_secs(30);
    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(stale_disconnect),
    );
    store.poll_session_navigation();
    assert_eq!(
        store.projection().session_strip.slots[0].kind,
        FourAppSessionKind::Error,
        "disconnect placeholder must not be TTL-evicted while daemon remains disconnected"
    );
    assert_eq!(
        crate::i18n::localize_session_status_detail(
            "正在重连 Antigravity 后台服务",
            mi_model::ResolvedLocale::En,
        ),
        "Reconnecting Antigravity daemon"
    );
    assert_eq!(
        crate::i18n::localize_session_status_detail(
            "Antigravity 后台守护进程无响应",
            mi_model::ResolvedLocale::En,
        ),
        "Antigravity daemon unresponsive"
    );
}

#[test]
fn antigravity_poller_applies_adaptive_slow_poll_backoff() {
    assert_eq!(
        antigravity_poller_wait_interval(true, 0, Duration::from_millis(500)),
        LIVE_POLLER_ACTIVE_INTERVAL
    );
    assert_eq!(
        antigravity_poller_wait_interval(false, 0, Duration::from_secs(2)),
        LIVE_POLLER_IDLE_INTERVAL
    );
    assert_eq!(
        antigravity_poller_wait_interval(true, 0, Duration::from_secs(3)),
        Duration::from_secs(6)
    );
    assert_eq!(
        antigravity_poller_wait_interval(true, 0, Duration::from_millis(8_990)),
        Duration::from_secs(15)
    );
    assert_eq!(
        antigravity_poller_wait_interval(false, 0, Duration::from_secs(12)),
        Duration::from_secs(15)
    );
}

#[test]
fn truncated_or_malformed_trajectories_payload_leaves_tracking_state_untouched() {
    let mut seen = BTreeSet::from(["archived-cid".to_string(), "other-cid".to_string()]);
    let mut watermarks = BTreeMap::from([
        ("archived-cid".to_string(), "wm-archived".to_string()),
        ("other-cid".to_string(), "wm-other".to_string()),
    ]);

    // Truncated right after an archived entry that would otherwise prune tracking state.
    let truncated = br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}},"next-cid":{"summary":"unterminated"#;
    assert!(parse_and_classify_antigravity_trajectories(
        truncated,
        None,
        &mut seen,
        &mut watermarks,
    )
    .is_none());
    assert!(
        seen.contains("archived-cid"),
        "truncated JSON must not prune seen_running_ids"
    );
    assert_eq!(
        watermarks.get("archived-cid").map(String::as_str),
        Some("wm-archived"),
        "truncated JSON must not prune completed_transition_watermarks"
    );

    // Trailing garbage after a valid root object (rejected by de.end()) must also be atomic.
    let trailing_garbage =
        br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}}}} trailing"#;
    assert!(parse_and_classify_antigravity_trajectories(
        trailing_garbage,
        None,
        &mut seen,
        &mut watermarks,
    )
    .is_none());
    assert!(seen.contains("archived-cid"));
    assert_eq!(
        watermarks.get("archived-cid").map(String::as_str),
        Some("wm-archived")
    );

    // Once a complete valid JSON payload arrives, archived-cid is pruned cleanly.
    let valid = br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}}}}"#;
    assert!(
        parse_and_classify_antigravity_trajectories(valid, None, &mut seen, &mut watermarks,)
            .is_some()
    );
    assert!(!seen.contains("archived-cid"));
    assert!(!watermarks.contains_key("archived-cid"));
    assert!(seen.contains("other-cid"));
    assert_eq!(
        watermarks.get("other-cid").map(String::as_str),
        Some("wm-other")
    );
}
