use super::*;

#[test]
fn dual_source_six_layer_coexistence_lights_codex_and_antigravity_keeps_dsh_dark_and_isolates_revisions(
) {
    #[cfg(unix)]
    {
        use mi_transport::ActivationPayload;
        use std::os::unix::net::UnixDatagram;

        let (dir, mut store) = store();
        store
            .document_store
            .set_unified_profile_mode(false)
            .unwrap();
        let local_codex = store.local_codex_profile_id().unwrap();
        let ag_pid = store
            .find_canonical_profile_id(CanonicalAgent::Antigravity)
            .unwrap();
        store.select_and_activate_profile(&local_codex).unwrap();
        store
            .dispatch_session_strip_action(
                crate::session_strip::SessionStripAction::BindTopSixAsSessionKeys,
            )
            .unwrap();
        store.select_and_activate_profile(&ag_pid).unwrap();
        store.six_layer_user_pinned = false;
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
        running.installation.plan = store.projection_inputs().compiled_six_layer_plan().unwrap();
        running.set_routing_context(store.build_six_layer_routing_mode(), None);
        running.navigation = Some(store.session_navigation.dispatch.clone());
        running.receiver.arm().unwrap();
        running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
        let receiver = running.receiver.clone();
        running.start_executor(Arc::clone(&store.live_executor));
        store.six_layer_running = Some(running);

        let codex_cat = codex_observations_to_catalog(
            dir.path().join("codex-home"),
            &[
                codex_obs(
                    "c-wait",
                    "local",
                    "Codex Waiting",
                    mi_macos::CodexObservedStatus::NeedsAttention,
                    2_000,
                    "wm-cw",
                ),
                codex_obs(
                    "c-work",
                    "local",
                    "Codex Running",
                    mi_macos::CodexObservedStatus::Working,
                    5_000,
                    "wm-cr",
                ),
            ],
        );
        let ag_rows = vec![
            FourAppLiveCandidate {
                place: NavigationPlace::antigravity("ag-done", "/work"),
                title: "AG Done".into(),
                phase: FourAppSessionKind::BlueDotCompleted,
                watermark: "wm-agd".into(),
                last_modified_ms: 4_000,
                last_user_view_ms: 100,
                updated_at_ms: 4_000,
                status_detail: None,
            },
            FourAppLiveCandidate {
                place: NavigationPlace::antigravity("ag-err", "/work"),
                title: "AG Error".into(),
                phase: FourAppSessionKind::Error,
                watermark: "wm-age".into(),
                last_modified_ms: 3_000,
                last_user_view_ms: 3_000,
                updated_at_ms: 3_000,
                status_detail: None,
            },
        ];
        store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex_cat));
        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(catalog(ag_rows.clone(), "/tmp/hub")),
        );

        let acks = store.lighting_arbiter.acknowledged_watermarks.clone();
        let (l1, l2, l3, preferred) = store.six_layer_slot_snapshots(&acks);
        let entries = store
            .lighting_arbiter
            .six_layer_thstatus_entries_for_layers(&l1, &l2, &l3, preferred);
        assert_eq!(entries.len(), 18);
        assert_eq!(entries[0].k, "AG00");
        assert_eq!(entries[0].c, 0xFFAA00);
        assert_eq!(entries[0].e, 4);
        assert!(entries[0].sa);
        assert_eq!(entries[1].c, 0);
        assert_eq!(entries[1].e, 0);
        assert_eq!(entries[6].k, "AG06");
        assert_eq!(entries[6].c, 0xFF2200);
        assert_eq!(entries[6].e, 4);
        assert!(!entries[6].sa);
        assert_eq!(entries[7].k, "AG07");
        assert_eq!(entries[7].c, 0x0088FF);
        assert_eq!(entries[7].e, 1);
        assert!(!entries[7].sa);
        for dsh_entry in &entries[12..18] {
            assert_eq!(dsh_entry.c, 0);
            assert_eq!(dsh_entry.b, 0.0);
            assert_eq!(dsh_entry.e, 0);
            assert!(!dsh_entry.sa);
        }

        let rx_codex = worker(&mut store);
        assert!(receiver.push_layer1_vendor_activation(0));
        let deadline = Instant::now() + Duration::from_secs(2);
        std::thread::sleep(Duration::from_millis(20));
        let mut ag_rows_extra = ag_rows;
        ag_rows_extra.push(FourAppLiveCandidate {
            place: NavigationPlace::antigravity("ag-attn-new", "/work"),
            title: "AG Attention New".into(),
            phase: FourAppSessionKind::NeedsAttention,
            watermark: "wm-ag-new".into(),
            last_modified_ms: 8_000,
            last_user_view_ms: 8_000,
            updated_at_ms: 8_000,
            status_detail: None,
        });
        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(catalog(ag_rows_extra, "/tmp/hub")),
        );
        while store.session_navigation.pending.is_none() {
            assert!(
                Instant::now() < deadline,
                "Layer 1 AG00 press must not be rejected when Antigravity slots change"
            );
            store.poll_session_navigation();
            std::thread::sleep(Duration::from_millis(5));
        }
        let (place_codex, reply_codex) = rx_codex.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(
            place_codex,
            NavigationPlace::codex("c-wait", "local", "/work/codex-repo")
        );
        reply_codex.send(Ok(place_codex.clone())).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&place_codex));

        let rx_ag = worker(&mut store);
        let payload =
            serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 0)).unwrap();
        UnixDatagram::unbound()
            .unwrap()
            .send_to(&payload, receiver.path())
            .unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let codex_cat_updated = codex_observations_to_catalog(
            dir.path().join("codex-home"),
            &[codex_obs(
                "c-err-new",
                "local",
                "Codex Error New",
                mi_macos::CodexObservedStatus::Error,
                9_000,
                "wm-ce",
            )],
        );
        store.update_navigation_catalog_for_source(
            LiveSessionSource::Codex,
            Some(codex_cat_updated),
        );
        let deadline_ag = Instant::now() + Duration::from_secs(2);
        while store.session_navigation.pending.is_none() {
            assert!(
                Instant::now() < deadline_ag,
                "Layer 2 AG06 press must not be rejected when Codex slots change"
            );
            store.poll_session_navigation();
            std::thread::sleep(Duration::from_millis(5));
        }
        let (place_ag, reply_ag) = rx_ag.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(
            place_ag,
            NavigationPlace::antigravity("ag-attn-new", "/work")
        );
        reply_ag.send(Ok(place_ag.clone())).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&place_ag));

        store
            .six_layer_running
            .take()
            .unwrap()
            .shutdown(&store.tokio_runtime)
            .unwrap();
    }
}

#[test]
fn auto_connect_usb_startup_preserves_response_driven_lighting_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = WorkbenchStoreConfig::isolated(dir.path());
    cfg.auto_connect_usb = true;
    let store = WorkbenchStore::open(cfg).unwrap();
    assert!(store.lighting_popover.only_glow_on_attention_or_completed);
    assert!(store.lighting_arbiter.only_glow_on_attention_or_completed);
    assert!(!store.lighting_popover.glow_on_working);
    assert!(!store.lighting_arbiter.glow_on_working_sessions);
}

#[test]
fn antigravity_and_codex_error_sessions_acknowledge_on_read_frontmost_jump_and_clear_all() {
    let payload = serde_json::json!({
        "err-read": {
            "summary": "Already Viewed Error",
            "status": "CASCADE_RUN_STATUS_ERROR",
            "lastModifiedTime": "2026-04-19T10:00:00Z",
            "annotations": {"lastUserViewTime": "2026-04-19T10:05:00Z"},
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "err-frontmost": {
            "summary": "Frontmost Error",
            "status": "CASCADE_RUN_STATUS_FAILED",
            "lastModifiedTime": "2026-04-19T11:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        },
        "err-unread": {
            "summary": "Unread Error",
            "status": "CASCADE_RUN_STATUS_ERROR",
            "lastModifiedTime": "2026-04-19T12:00:00Z",
            "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
        }
    });
    let mut seen_running = BTreeSet::new();
    let mut transition_watermarks = BTreeMap::new();
    let (rows, _, front_ack) = classify_antigravity_trajectory_summaries(
        payload.as_object().unwrap(),
        Some("err-frontmost"),
        &mut seen_running,
        &mut transition_watermarks,
    );
    let phase_of = |cid: &str| {
        rows.iter()
            .find(|r| r.place == NavigationPlace::antigravity(cid, "/work/repo"))
            .unwrap()
            .phase
    };
    assert_eq!(phase_of("err-read"), FourAppSessionKind::Idle);
    assert_eq!(phase_of("err-frontmost"), FourAppSessionKind::Idle);
    assert_eq!(phase_of("err-unread"), FourAppSessionKind::Error);
    assert_eq!(
        front_ack.as_ref().map(|(p, _)| p),
        Some(&NavigationPlace::antigravity("err-frontmost", "/work/repo"))
    );

    let (dir, mut store) = store();
    let err_place = NavigationPlace::antigravity("err-unread", "/work/repo");
    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(catalog(rows, "/tmp/hub")),
    );
    assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");

    let rx = worker(&mut store);
    store.request_session_navigation(err_place.clone());
    let (target, reply) = rx.recv().unwrap();
    assert_eq!(target, err_place);
    reply.send(Ok(err_place)).unwrap();
    store.poll_session_navigation();
    assert_eq!(store.projection().canvas.underglow_hex, "#000000");
    assert_eq!(store.projection().session_strip.attention_count, 0);

    let codex_cat = codex_observations_to_catalog(
        dir.path().join("codex-home"),
        &[codex_obs(
            "c-err-1",
            "local",
            "Codex Unread Fail",
            mi_macos::CodexObservedStatus::Error,
            5_000,
            "wm-cerr-1",
        )],
    );
    let local_codex = store.local_codex_profile_id().unwrap();
    store.select_and_activate_profile(&local_codex).unwrap();
    store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex_cat));
    assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");

    store
        .dispatch_session_strip_action(SessionStripAction::AcknowledgeAllCompleted)
        .unwrap();
    assert_eq!(store.projection().canvas.underglow_hex, "#000000");
    assert_eq!(store.projection().session_strip.attention_count, 0);
}

#[test]
fn source_exit_clears_stale_attention_leds_while_repeated_none_polls_do_not_churn_revision_or_drop_back(
) {
    #[cfg(unix)]
    {
        use mi_transport::ActivationPayload;
        use std::os::unix::net::UnixDatagram;

        let (dir, mut store) = store();
        let ag_pid = store
            .find_canonical_profile_id(CanonicalAgent::Antigravity)
            .unwrap();
        store.select_and_activate_profile(&ag_pid).unwrap();
        store
            .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
                slot: 6,
                action_id: "navigate-back".into(),
            })
            .unwrap();
        store.six_layer_user_pinned = false;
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
        running.installation.plan = store.projection_inputs().compiled_six_layer_plan().unwrap();
        running.set_routing_context(store.build_six_layer_routing_mode(), None);
        running.navigation = Some(store.session_navigation.dispatch.clone());
        running.receiver.arm().unwrap();
        running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
        let receiver = running.receiver.clone();
        running.observed_layer.store(2, Ordering::Release);
        let first_verified = running.first_event_verified.clone();
        running.start_executor(Arc::clone(&store.live_executor));
        store.six_layer_running = Some(running);

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(catalog(
                vec![FourAppLiveCandidate {
                    place: NavigationPlace::antigravity("ag-wait", "/work"),
                    title: "AG Waiting".into(),
                    phase: FourAppSessionKind::NeedsAttention,
                    watermark: "wm-wait".into(),
                    last_modified_ms: 2_000,
                    last_user_view_ms: 2_000,
                    updated_at_ms: 2_000,
                    status_detail: None,
                }],
                "/tmp/hub",
            )),
        );
        assert_eq!(store.projection().canvas.underglow_hex, "#FFAA00");
        assert_eq!(store.projection().session_strip.attention_count, 1);

        let back_payload =
            serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 6)).unwrap();
        UnixDatagram::unbound()
            .unwrap()
            .send_to(&back_payload, receiver.path())
            .unwrap();
        let delivery_deadline = Instant::now() + Duration::from_secs(2);
        while !first_verified.load(Ordering::Acquire) {
            assert!(Instant::now() < delivery_deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(15));

        store.update_navigation_catalog_for_source(LiveSessionSource::Antigravity, None);
        assert_eq!(store.projection().canvas.underglow_hex, "#000000");
        assert_eq!(store.projection().session_strip.attention_count, 0);
        assert_eq!(store.session_navigation.queued_intents.len(), 1);
        assert_eq!(
            store.session_navigation.queued_intents[0].command,
            NavigationCommand::Back
        );

        let rev_after_exit = {
            let slots = store.session_navigation.dispatch.slots.lock().unwrap();
            (
                slots.revision,
                slots.antigravity_revision,
                slots.codex_revision,
            )
        };
        let gen_after_exit = store.projection_generation();

        store.update_navigation_catalog_for_source(LiveSessionSource::Antigravity, None);
        let rev_after_repeat = {
            let slots = store.session_navigation.dispatch.slots.lock().unwrap();
            (
                slots.revision,
                slots.antigravity_revision,
                slots.codex_revision,
            )
        };
        assert_eq!(rev_after_repeat, rev_after_exit);
        assert_eq!(store.projection_generation(), gen_after_exit);
        assert_eq!(store.projection().canvas.underglow_hex, "#000000");
        assert_eq!(store.session_navigation.queued_intents.len(), 1);

        store
            .six_layer_running
            .take()
            .unwrap()
            .shutdown(&store.tokio_runtime)
            .unwrap();
    }
}

#[test]
fn reassigned_board_layer_aligns_source_cross_layer_back_ignores_slot_churn_and_manual_pin_unpin_resyncs(
) {
    #[cfg(unix)]
    {
        use mi_transport::ActivationPayload;
        use std::os::unix::net::UnixDatagram;

        let (dir, mut store) = store();
        store
            .document_store
            .set_unified_profile_mode(false)
            .unwrap();
        let local_codex = store.local_codex_profile_id().unwrap();
        let ag_pid = store
            .find_canonical_profile_id(CanonicalAgent::Antigravity)
            .unwrap();
        store.select_and_activate_profile(&local_codex).unwrap();
        store
            .dispatch_session_strip_action(SessionStripAction::BindTopSixAsSessionKeys)
            .unwrap();
        store
            .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
                slot: 6,
                action_id: "navigate-back".into(),
            })
            .unwrap();
        store.select_and_activate_profile(&ag_pid).unwrap();
        store
            .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
                slot: 6,
                action_id: "navigate-back".into(),
            })
            .unwrap();
        store.six_layer_user_pinned = false;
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
        let session_id = session.id;
        let mut running = crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
        running.installation.plan = store.projection_inputs().compiled_six_layer_plan().unwrap();
        running.set_routing_context(store.build_six_layer_routing_mode(), None);
        running.navigation = Some(store.session_navigation.dispatch.clone());
        running.receiver.arm().unwrap();
        running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
        let receiver = running.receiver.clone();
        running.start_executor(Arc::clone(&store.live_executor));
        store.six_layer_running = Some(running);
        store
            .assign_board_layer(
                mi_model::board_layers::BoardLayer::ALL[1],
                Some(local_codex.clone()),
            )
            .unwrap();

        let codex_place = NavigationPlace::codex("c-reassigned", "local", "/work/codex-repo");
        let codex_cat = codex_observations_to_catalog(
            dir.path().join("codex-home"),
            &[codex_obs(
                "c-reassigned",
                "local",
                "Codex On Layer 2",
                mi_macos::CodexObservedStatus::NeedsAttention,
                3_000,
                "wm-cr2",
            )],
        );
        store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex_cat));
        let ag_place = NavigationPlace::antigravity("ag-1", "/work/ag-repo");
        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(catalog(
                vec![FourAppLiveCandidate {
                    place: ag_place.clone(),
                    title: "AG Idle".into(),
                    phase: FourAppSessionKind::Idle,
                    watermark: "wm-ag1".into(),
                    last_modified_ms: 1_000,
                    last_user_view_ms: 1_000,
                    updated_at_ms: 1_000,
                    status_detail: None,
                }],
                "/tmp/hub",
            )),
        );

        assert_eq!(store.projection().canvas.underglow_hex, "#FFAA00");

        let rx1 = worker(&mut store);
        let payload_l2_slot0 =
            serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 0)).unwrap();
        UnixDatagram::unbound()
            .unwrap()
            .send_to(&payload_l2_slot0, receiver.path())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while store.session_navigation.pending.is_none() {
            assert!(Instant::now() < deadline);
            store.poll_session_navigation();
            std::thread::sleep(Duration::from_millis(5));
        }
        let (jumped_codex, reply1) = rx1.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(jumped_codex, codex_place);
        reply1.send(Ok(codex_place.clone())).unwrap();
        store.poll_session_navigation();

        let rx2 = worker(&mut store);
        store.request_session_navigation(ag_place.clone());
        let (_, reply2) = rx2.recv().unwrap();
        reply2.send(Ok(ag_place.clone())).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&ag_place));

        let rx_back = worker(&mut store);
        let payload_l2_back =
            serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 6)).unwrap();
        UnixDatagram::unbound()
            .unwrap()
            .send_to(&payload_l2_back, receiver.path())
            .unwrap();
        std::thread::sleep(Duration::from_millis(20));
        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(catalog(
                vec![
                    FourAppLiveCandidate {
                        place: ag_place,
                        title: "AG Idle".into(),
                        phase: FourAppSessionKind::Idle,
                        watermark: "wm-ag1".into(),
                        last_modified_ms: 1_000,
                        last_user_view_ms: 1_000,
                        updated_at_ms: 1_000,
                        status_detail: None,
                    },
                    FourAppLiveCandidate {
                        place: NavigationPlace::antigravity("ag-2", "/work/ag-repo"),
                        title: "AG Extra".into(),
                        phase: FourAppSessionKind::Working,
                        watermark: "wm-ag2".into(),
                        last_modified_ms: 4_000,
                        last_user_view_ms: 4_000,
                        updated_at_ms: 4_000,
                        status_detail: None,
                    },
                ],
                "/tmp/hub",
            )),
        );
        let back_deadline = Instant::now() + Duration::from_secs(2);
        while store.session_navigation.pending.is_none() {
            assert!(
                Instant::now() < back_deadline,
                "cross-layer Back must not fail with blocked:session_slots_changed"
            );
            store.poll_session_navigation();
            std::thread::sleep(Duration::from_millis(5));
        }
        let (back_target, reply_back) = rx_back.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(back_target, codex_place);
        reply_back.send(Ok(codex_place)).unwrap();
        store.poll_session_navigation();

        store
            .assign_board_layer(
                mi_model::board_layers::BoardLayer::ALL[1],
                Some(ag_pid.clone()),
            )
            .unwrap();
        store.select_and_activate_profile(&ag_pid).unwrap();
        assert!(store.six_layer_user_pinned);
        store.refresh_four_app_lighting();
        let pinned_entries = store.lighting_arbiter.last_six_layer_entries().unwrap();
        assert!(pinned_entries[12..18]
            .iter()
            .all(|e| e.c == 0 && e.e == 0 && !e.sa));
        assert_eq!(pinned_entries[0].c, 0);

        store.handle_v070_profile_layer_changed(session_id, 0, 1);
        assert!(!store.six_layer_user_pinned);
        let unpinned_entries = store.lighting_arbiter.last_six_layer_entries().unwrap();
        assert_eq!(unpinned_entries[0].c, 0xFFAA00);
        assert!(unpinned_entries[0].sa);

        store
            .six_layer_running
            .take()
            .unwrap()
            .shutdown(&store.tokio_runtime)
            .unwrap();
    }
}

#[test]
fn slot_and_layout_actions_immediately_refresh_six_layer_thstatus_entries() {
    let (dir, mut store) = store();
    let ag_pid = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    store.select_and_activate_profile(&ag_pid).unwrap();
    store.six_layer_user_pinned = false;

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
    let mut template_running =
        crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
    template_running.installation.plan =
        store.projection_inputs().compiled_six_layer_plan().unwrap();
    store.six_layer_state.installation = Some(template_running.installation.clone());
    template_running.shutdown(&store.tokio_runtime).unwrap();

    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(catalog(
            vec![FourAppLiveCandidate {
                place: NavigationPlace::antigravity("ag-attn", "/work"),
                title: "AG Attention".into(),
                phase: FourAppSessionKind::NeedsAttention,
                watermark: "wm-attn".into(),
                last_modified_ms: 5_000,
                last_user_view_ms: 5_000,
                updated_at_ms: 5_000,
                status_detail: None,
            }],
            "/tmp/hub",
        )),
    );
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0xFFAA00
    );

    store
        .dispatch_canvas_action(crate::canvas::CanvasAction::SelectLogicalSlot(0))
        .unwrap();
    store
        .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
        .unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0
    );

    store.undo_draft(false).unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0xFFAA00
    );

    store
        .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
        .unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0
    );

    store
        .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
            slot: 0,
            action_id: "slot-open-0".into(),
        })
        .unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0xFFAA00
    );

    store
        .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
        .unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0
    );

    store
        .dispatch_session_strip_action(SessionStripAction::BindTopSixAsSessionKeys)
        .unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0xFFAA00
    );

    store
        .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
        .unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0
    );

    store
        .dispatch_session_strip_action(SessionStripAction::RestoreDefaultLayout)
        .unwrap();
    assert_eq!(
        store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
        0xFFAA00
    );
}
