use super::*;

#[test]
fn switching_between_antigravity_and_local_codex_preserves_both_slot_tables_and_coexisting_updates()
{
    let (_dir, mut store) = store();
    let ag_pid = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    let codex_pid = store.local_codex_profile_id().unwrap();
    let native_codex_pid = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();

    store.select_and_activate_profile(&ag_pid).unwrap();
    assert_eq!(
        store.desired_live_session_source(),
        super::LiveSessionSource::Antigravity
    );
    let ag_row = candidate("ag-1", "wm-ag");
    store.update_navigation_catalog(Some(catalog(vec![ag_row.clone()], "/tmp/hub")));
    let acks = store.lighting_arbiter.acknowledged_watermarks.clone();
    store
        .slot_table
        .pin_slot(0, ag_row.place.clone(), ag_row.title.clone(), 1000, &acks)
        .unwrap();
    assert_eq!(
        store.slot_table.slot_table().slots()[0].place.as_ref(),
        Some(&ag_row.place)
    );

    store.select_and_activate_profile(&codex_pid).unwrap();
    assert_eq!(
        store.desired_live_session_source(),
        super::LiveSessionSource::Codex
    );
    assert!(store.session_navigation.catalog.is_none());
    assert!(store.session_navigation.antigravity_catalog.is_some());
    assert_eq!(
        store.slot_table.slot_table().slots()[0].place.as_ref(),
        Some(&ag_row.place)
    );
    assert!(store
        .active_slot_table()
        .slot_table()
        .slots()
        .iter()
        .all(|s| s.place.is_none()));

    let ag_row_two = candidate("ag-2", "wm-ag-2");
    store.handle_hardware_loop_event(
        HardwareLoopEvent::LiveCandidatesUpdated {
            epoch: store.lifecycle_epoch.load(Ordering::Acquire),
            source: super::LiveSessionSource::Antigravity,
            catalog: Some(catalog(
                vec![ag_row.clone(), ag_row_two.clone()],
                "/tmp/hub",
            )),
        },
        mi_test_support::epoch(),
    );
    assert!(store.session_navigation.catalog.is_none());
    assert_eq!(
        store.slot_table.slot_table().slots()[1].place.as_ref(),
        Some(&ag_row_two.place)
    );
    assert!(store
        .codex_slot_table
        .slot_table()
        .slots()
        .iter()
        .all(|s| s.place.is_none()));

    let codex_cat = codex_observations_to_catalog(
        PathBuf::from("/tmp/codex-home"),
        &[codex_obs(
            "codex-1",
            "local",
            "Codex One",
            mi_macos::CodexObservedStatus::Working,
            3_000,
            "wm-c1",
        )],
    );
    store.handle_hardware_loop_event(
        HardwareLoopEvent::LiveCandidatesUpdated {
            epoch: store.lifecycle_epoch.load(Ordering::Acquire),
            source: super::LiveSessionSource::Codex,
            catalog: Some(codex_cat),
        },
        mi_test_support::epoch(),
    );
    assert_eq!(
        store.codex_slot_table.slot_table().slots()[0].place,
        Some(NavigationPlace::codex(
            "codex-1",
            "local",
            "/work/codex-repo"
        ))
    );
    assert_eq!(
        store.slot_table.slot_table().slots()[0].place.as_ref(),
        Some(&ag_row.place)
    );

    store
        .select_and_activate_profile(&native_codex_pid)
        .unwrap();
    assert_eq!(
        store.desired_live_session_source(),
        super::LiveSessionSource::Codex
    );
    assert_eq!(
        store.active_slot_table().slot_table().slots()[0].place,
        Some(NavigationPlace::codex(
            "codex-1",
            "local",
            "/work/codex-repo"
        ))
    );
}

#[test]
fn browse_profile_preserves_locked_and_active_codex_slots_lighting_and_activation() {
    let (_dir, mut store) = store();
    let ag_pid = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    let codex_pid = store.local_codex_profile_id().unwrap();

    store.select_and_activate_profile(&codex_pid).unwrap();
    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(true))
        .unwrap();
    let codex_cat = codex_observations_to_catalog(
        PathBuf::from("/tmp/codex-home"),
        &[codex_obs(
            "codex-locked-1",
            "local",
            "Locked Codex Thread",
            mi_macos::CodexObservedStatus::Working,
            4_000,
            "wm-locked-1",
        )],
    );
    store.update_navigation_catalog(Some(codex_cat));

    let expected_place = NavigationPlace::codex("codex-locked-1", "local", "/work/codex-repo");
    let before_rev = store
        .session_navigation
        .dispatch
        .slots
        .lock()
        .unwrap()
        .revision;
    let before_lighting = store
        .active_slot_table()
        .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks);
    assert_eq!(
        store.active_slot_table().slot_table().slots()[0]
            .place
            .as_ref(),
        Some(&expected_place)
    );
    assert_eq!(before_lighting[0].status, "running");

    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::BrowseProfile(ag_pid.clone()))
        .unwrap();
    store.poll_at(mi_test_support::epoch());

    assert_eq!(store.selected_profile_id(), Some(ag_pid.as_str()));
    assert_eq!(
        store.desired_live_session_source(),
        super::LiveSessionSource::Codex
    );
    assert_eq!(
        store.active_slot_table().slot_table().slots()[0]
            .place
            .as_ref(),
        Some(&expected_place)
    );
    assert_eq!(
        store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .revision,
        before_rev
    );
    assert_eq!(
        store
            .active_slot_table()
            .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks),
        before_lighting
    );

    let rx = worker(&mut store);
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    let (requested, reply) = rx.recv().unwrap();
    assert_eq!(requested, expected_place);
    reply.send(Ok(requested.clone())).unwrap();
    store.poll_session_navigation();
    assert_eq!(store.navigation_history.current(), Some(&expected_place));

    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(false))
        .unwrap();
    store
        .dispatch_sidebar_action(crate::sidebar::SidebarAction::BrowseProfile(ag_pid.clone()))
        .unwrap();
    store.poll_at(mi_test_support::epoch());

    assert_eq!(
        store.active_host_profile_id().as_deref(),
        Some(codex_pid.as_str())
    );
    assert_eq!(
        store.desired_live_session_source(),
        super::LiveSessionSource::Codex
    );
    assert_eq!(
        store.active_slot_table().slot_table().slots()[0]
            .place
            .as_ref(),
        Some(&expected_place)
    );
    assert_eq!(
        store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .revision,
        before_rev
    );
    assert_eq!(
        store
            .active_slot_table()
            .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks),
        before_lighting
    );

    let rx = worker(&mut store);
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    let (requested_unlocked, reply_unlocked) = rx.recv().unwrap();
    assert_eq!(requested_unlocked, expected_place);
    reply_unlocked.send(Ok(requested_unlocked)).unwrap();
    store.poll_session_navigation();
}

#[test]
fn antigravity_subagent_waiting_steps_roll_up_across_hops_ignore_killed_archived_and_guard_cycles()
{
    let payload = json!({
        "parent-1hop": {
            "summary": "Parent 1-Hop",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "hasRunningSubagents": true,
            "lastModifiedTime": "2026-04-20T10:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "child-1hop": {
            "summary": "Blocked Worker",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "waitingSteps": [{"stepIndex": 3}],
            "annotations": {"antigravity.isSubagent": true},
            "trajectoryMetadata": {"parentConversationId": "parent-1hop", "nestingDepth": 1},
            "lastModifiedTime": "2026-04-20T10:00:05Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "parent-multihop": {
            "summary": "Parent Multi-Hop",
            "status": "CASCADE_RUN_STATUS_IDLE",
            "hasRunningSubagents": true,
            "lastModifiedTime": "2026-04-20T10:01:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "mid-hop": {
            "summary": "Coordinator Subagent",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "trajectoryMetadata": {"parentConversationId": "parent-multihop", "nestingDepth": 1},
            "lastModifiedTime": "2026-04-20T10:01:01Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "leaf-hop": {
            "summary": "Permission Subagent",
            "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
            "trajectoryMetadata": {"parentConversationId": "mid-hop", "nestingDepth": 2},
            "lastModifiedTime": "2026-04-20T10:01:02Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "parent-ignored-subagents": {
            "summary": "Parent With Killed And Archived Subagents",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "lastModifiedTime": "2026-04-20T10:02:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "killed-sub": {
            "summary": "Killed Subagent",
            "status": "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT",
            "killed": true,
            "waitingSteps": [{"stepIndex": 1}],
            "trajectoryMetadata": {"parentConversationId": "parent-ignored-subagents"},
            "lastModifiedTime": "2026-04-20T10:02:01Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "archived-sub": {
            "summary": "Archived Subagent",
            "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
            "waitingSteps": [{"stepIndex": 2}],
            "annotations": {"archived": true},
            "trajectoryMetadata": {"parentConversationId": "parent-ignored-subagents"},
            "lastModifiedTime": "2026-04-20T10:02:02Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "cycle-a": {
            "summary": "Cycle A",
            "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
            "trajectoryMetadata": {"parentConversationId": "cycle-b"},
            "lastModifiedTime": "2026-04-20T10:03:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "cycle-b": {
            "summary": "Cycle B",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "trajectoryMetadata": {"parentConversationId": "cycle-a"},
            "lastModifiedTime": "2026-04-20T10:03:01Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        }
    });

    let mut seen_running = BTreeSet::new();
    let mut completed_watermarks = BTreeMap::new();
    let (candidates, _, _) = classify_antigravity_trajectory_summaries(
        payload.as_object().unwrap(),
        None,
        &mut seen_running,
        &mut completed_watermarks,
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

    assert_eq!(by_id.len(), 3);
    assert_eq!(
        by_id["parent-1hop"].phase,
        FourAppSessionKind::NeedsAttention
    );
    assert!(by_id["parent-1hop"].watermark.ends_with(":subwait"));
    assert_eq!(
        by_id["parent-multihop"].phase,
        FourAppSessionKind::NeedsAttention
    );
    assert!(by_id["parent-multihop"].watermark.ends_with(":subwait"));
    assert_eq!(
        by_id["parent-ignored-subagents"].phase,
        FourAppSessionKind::Working
    );
    assert!(!by_id["parent-ignored-subagents"]
        .watermark
        .ends_with(":subwait"));
}

#[test]
fn codex_observations_to_catalog_maps_needs_attention_and_propagates_frontmost_acknowledgement() {
    let observations = vec![
        codex_obs(
            "working-1",
            "local",
            "Working Task",
            mi_macos::CodexObservedStatus::Working,
            9_000,
            "wm-work",
        ),
        codex_obs(
            "attn-1",
            "local",
            "Approval Task",
            mi_macos::CodexObservedStatus::NeedsAttention,
            1_000,
            "wm-attn:attention",
        ),
        codex_obs(
            "acked-1",
            "local",
            "Viewed Unread Task",
            mi_macos::CodexObservedStatus::Idle,
            5_000,
            "wm-unread-1",
        ),
    ];
    let ack_place = NavigationPlace::codex("acked-1", "local", "/work/codex-repo");
    let cat = crate::store::codex_observations_to_catalog_with_ack(
        PathBuf::from("/tmp/codex-home"),
        &observations,
        Some((ack_place.clone(), "wm-unread-1".to_string())),
    );
    assert_eq!(cat.candidates[0].title, "Approval Task");
    assert_eq!(cat.candidates[0].phase, FourAppSessionKind::NeedsAttention);
    assert_eq!(cat.candidates[0].watermark, "wm-attn:attention");
    assert_eq!(
        cat.frontmost_acknowledged,
        Some((ack_place.clone(), "wm-unread-1".to_string()))
    );

    let (_dir, mut store) = store();
    store.update_navigation_catalog(Some(cat));

    let away_catalog = codex_observations_to_catalog(
        PathBuf::from("/tmp/codex-home"),
        &[codex_obs(
            "acked-1",
            "local",
            "Viewed Unread Task",
            mi_macos::CodexObservedStatus::Unread,
            5_000,
            "wm-unread-1",
        )],
    );
    assert_eq!(
        away_catalog.candidates[0].phase,
        FourAppSessionKind::BlueDotCompleted
    );
    assert!(!away_catalog.candidates[0]
        .is_unread_blue_dot(&store.lighting_arbiter.acknowledged_watermarks));
}

#[test]
fn actionability_slot_priority_protects_attention_error_and_unread_completed_from_working_eviction()
{
    let (_dir, mut store) = store();
    let mut rows = Vec::new();
    for idx in 1..=7u64 {
        rows.push(FourAppLiveCandidate {
            place: NavigationPlace::antigravity(format!("work-{idx}"), "/work"),
            title: format!("Working {idx}"),
            phase: FourAppSessionKind::Working,
            watermark: format!("wm-w{idx}"),
            last_modified_ms: 9_000 + idx,
            last_user_view_ms: 9_000 + idx,
            updated_at_ms: 9_000 + idx,
            status_detail: None,
        });
    }
    rows.push(FourAppLiveCandidate {
        place: NavigationPlace::antigravity("idle-newest", "/work"),
        title: "Idle Newest".into(),
        phase: FourAppSessionKind::Idle,
        watermark: "wm-idle".into(),
        last_modified_ms: 9_999,
        last_user_view_ms: 9_999,
        updated_at_ms: 9_999,
        status_detail: None,
    });
    rows.push(FourAppLiveCandidate {
        place: NavigationPlace::antigravity("done-unread", "/work"),
        title: "Completed Unread".into(),
        phase: FourAppSessionKind::BlueDotCompleted,
        watermark: "wm-done".into(),
        last_modified_ms: 1_200,
        last_user_view_ms: 100,
        updated_at_ms: 1_200,
        status_detail: None,
    });
    rows.push(FourAppLiveCandidate {
        place: NavigationPlace::antigravity("err-older", "/work"),
        title: "Error Older".into(),
        phase: FourAppSessionKind::Error,
        watermark: "wm-err".into(),
        last_modified_ms: 1_100,
        last_user_view_ms: 1_100,
        updated_at_ms: 1_100,
        status_detail: None,
    });
    rows.push(FourAppLiveCandidate {
        place: NavigationPlace::antigravity("attn-oldest", "/work"),
        title: "Attention Oldest".into(),
        phase: FourAppSessionKind::NeedsAttention,
        watermark: "wm-attn".into(),
        last_modified_ms: 1_000,
        last_user_view_ms: 1_000,
        updated_at_ms: 1_000,
        status_detail: None,
    });

    store.update_navigation_catalog(Some(catalog(rows, "/tmp/hub")));
    let proj = store.projection();
    assert_eq!(proj.session_strip.attention_count, 2);
    assert_eq!(proj.session_strip.unread_completed_count, 1);
    assert_eq!(proj.session_strip.working_count, 7);
    let slot_titles: Vec<&str> = proj
        .session_strip
        .slots
        .iter()
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(
        slot_titles,
        vec![
            "Attention Oldest",
            "Error Older",
            "Completed Unread",
            "Working 7",
            "Working 6",
            "Working 5",
        ]
    );

    store
        .dispatch_session_strip_action(SessionStripAction::AcknowledgeAllCompleted)
        .unwrap();
    let after = store.projection();
    assert_eq!(after.session_strip.unread_completed_count, 0);
    assert_eq!(after.session_strip.attention_count, 1);
    let after_titles: Vec<&str> = after
        .session_strip
        .slots
        .iter()
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(
        after_titles,
        vec![
            "Attention Oldest",
            "Working 7",
            "Working 6",
            "Working 5",
            "Working 4",
            "Working 3",
        ]
    );
}
