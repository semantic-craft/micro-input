use super::*;

#[test]
fn ax_trust_backoff_and_immediate_event_probes() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let start = store.update_now;
    let at = |seconds| start + Duration::from_secs(seconds);
    store.accessibility_trusted_override = Some(false);
    store.poll_at(at(29));
    assert!(store.accessibility_trusted);
    store.poll_at(at(30));
    assert!(!store.accessibility_trusted);
    store.accessibility_trusted_override = Some(true);
    store.poll_at(at(31));
    assert!(!store.accessibility_trusted);
    store.poll_at(at(32));
    assert!(store.accessibility_trusted);

    store.accessibility_trusted_override = Some(false);
    store.apply_host_action_receipt(
        HostActionReceipt {
            outcome: "blocked".into(),
            detail: "blocked:accessibility_untrusted".into(),
            action_type: "agent_command".into(),
            binding_id: "AG11".into(),
            profile_id: String::new(),
            target: String::new(),
            text_byte_len: None,
            timestamp_ms: 0,
        },
        None,
        at(32),
    );
    store.commit_runtime_update();
    assert!(!store.accessibility_trusted);
    store.accessibility_trusted_override = Some(true);
    store.commit_runtime_update();
    assert!(!store.accessibility_trusted);
    store
        .dispatch_at(
            WorkbenchCommand::ForegroundAppChanged {
                bundle_id: Some("com.openai.codex".into()),
            },
            at(33),
        )
        .unwrap();
    assert!(store.accessibility_trusted);
    store.accessibility_trusted_override = Some(false);
    store.poll_at(at(62));
    assert!(store.accessibility_trusted);
}

#[test]
fn foreground_and_competitor_events_sync_without_duplicate_commits() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let shared = store.shared_foreground_bundle_id();
    for (bundle, expected) in [(" org.example.app ", Some("org.example.app")), ("*", None)] {
        store
            .dispatch_command(WorkbenchCommand::ForegroundAppChanged {
                bundle_id: Some(bundle.into()),
            })
            .unwrap();
        assert_eq!(shared.read().unwrap().as_deref(), expected);
    }
    store.set_radial_slot_config(
        SectorIndex::EAST,
        RadialSlotConfig::open_app("Input", "com.worklouder.input", None, None),
    );
    let before = store.runtime_perf_report().counters;
    let event = WorkbenchCommand::CompetingInputAppRunningChanged { running: true };
    store.dispatch_command(event.clone()).unwrap();
    assert!(store
        .projection()
        .status_menu
        .competing_host_notice
        .is_some());
    assert_eq!(
        store
            .projection_inputs()
            .applications
            .get("com.worklouder.input"),
        Some(&false)
    );
    let generation = store.projection_generation();
    let now = mi_test_support::epoch();
    store.dispatch_at(event, now).unwrap();
    assert_eq!(store.last_competing_app_check_at, now);
    assert_eq!(store.projection_generation(), generation);
    store
        .dispatch_command(WorkbenchCommand::CompetingInputAppRunningChanged { running: false })
        .unwrap();
    assert!(store
        .projection()
        .status_menu
        .competing_host_notice
        .is_none());
    store.poll_at(mi_test_support::epoch());
    let delta = store
        .runtime_perf_report()
        .counters
        .saturating_delta_since(&before);
    assert!(delta.store_commits >= 2 && delta.store_polls >= 1);
}
