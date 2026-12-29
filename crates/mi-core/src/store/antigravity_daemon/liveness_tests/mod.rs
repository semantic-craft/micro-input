use super::*;
use crate::store::antigravity_log::{
    AntigravityLogApiError, AntigravityLogRetry, AntigravityLogSnapshot,
};

fn make_ag_candidate(
    cid: &str,
    phase: FourAppSessionKind,
    last_modified_ms: u64,
) -> FourAppLiveCandidate {
    FourAppLiveCandidate {
        place: NavigationPlace::antigravity(cid, "/ws/ag"),
        title: format!("Conv {cid}"),
        phase,
        watermark: format!("wm:{cid}:{last_modified_ms}"),
        last_modified_ms,
        last_user_view_ms: 0,
        updated_at_ms: last_modified_ms,
        status_detail: None,
    }
}

#[test]
fn retry_promotes_working_and_clears_on_progress_or_adaptive_window_expiry() {
    let mut progress = BTreeMap::new();
    let now_ms = 1_700_000_100_000u64;
    let retry_log = AntigravityLogSnapshot {
        latest_retry: Some(AntigravityLogRetry {
            attempt: 2,
            reason: "stream reading error: unexpected EOF".to_string(),
            retry_delay: Some("4s".to_string()),
            ts_ms: now_ms - 1_000,
        }),
        latest_api_error: None,
    };

    let mut cands = vec![make_ag_candidate(
        "c1",
        FourAppSessionKind::Working,
        now_ms - 5_000,
    )];
    apply_antigravity_liveness(&mut cands, &retry_log, &mut progress, now_ms);
    assert_eq!(cands[0].phase, FourAppSessionKind::NeedsAttention);
    assert_eq!(
        cands[0].status_detail.as_deref(),
        Some("模型自动重试（第 2 次）：stream reading error: unexpected EOF · 4s")
    );

    let mut cands_progress = vec![make_ag_candidate(
        "c1",
        FourAppSessionKind::Working,
        now_ms + 4_000,
    )];
    apply_antigravity_liveness(
        &mut cands_progress,
        &retry_log,
        &mut progress,
        now_ms + 5_000,
    );
    assert_eq!(cands_progress[0].phase, FourAppSessionKind::Working);
    assert_eq!(cands_progress[0].status_detail, None);

    let mut progress_expiry = BTreeMap::new();
    let mut cands_expired = vec![make_ag_candidate(
        "c2",
        FourAppSessionKind::Working,
        now_ms + 50_000,
    )];
    apply_antigravity_liveness(
        &mut cands_expired,
        &retry_log,
        &mut progress_expiry,
        now_ms + 95_000,
    );
    assert_eq!(cands_expired[0].phase, FourAppSessionKind::Working);
    assert_eq!(cands_expired[0].status_detail, None);
}

#[test]
fn stall_detail_changes_only_at_minute_boundaries_after_sixty_seconds() {
    for (ms, expected) in [
        (5_999, "0m05s"),
        (59_999, "0m59s"),
        (60_000, "1m"),
        (75_000, "1m"),
        (119_999, "1m"),
        (120_000, "2m"),
    ] {
        assert_eq!(
            format_stall_detail(ms),
            format!("等待模型响应已 {expected}（超 60s 无进展）")
        );
    }
}

#[test]
fn stall_seeds_from_last_modified_and_reorders_ahead_of_healthy_working() {
    let mut progress = BTreeMap::new();
    let log = AntigravityLogSnapshot::default();
    let t0 = 1_700_000_100_000u64;

    let mut immediate = vec![make_ag_candidate(
        "pre-stalled",
        FourAppSessionKind::Working,
        t0 - 75_000,
    )];
    apply_antigravity_liveness(&mut immediate, &log, &mut progress, t0);
    assert_eq!(immediate[0].phase, FourAppSessionKind::NeedsAttention);
    assert_eq!(
        immediate[0].status_detail.as_deref(),
        Some("等待模型响应已 1m（超 60s 无进展）")
    );

    let mut progress2 = BTreeMap::new();
    let mut tick1 = vec![
        make_ag_candidate("healthy", FourAppSessionKind::Working, t0 - 2_000),
        make_ag_candidate("stalled", FourAppSessionKind::Working, t0 - 5_000),
    ];
    apply_antigravity_liveness(&mut tick1, &log, &mut progress2, t0);
    assert_eq!(tick1[0].phase, FourAppSessionKind::Working);
    assert_eq!(tick1[0].status_detail, None);
    assert_eq!(tick1[1].phase, FourAppSessionKind::Working);
    assert_eq!(tick1[1].status_detail, None);

    let mut tick2 = vec![
        make_ag_candidate("healthy", FourAppSessionKind::Working, t0 + 60_000),
        make_ag_candidate("stalled", FourAppSessionKind::Working, t0 - 5_000),
    ];
    apply_antigravity_liveness(&mut tick2, &log, &mut progress2, t0 + 60_000);
    assert_eq!(
        tick2[0].place,
        NavigationPlace::antigravity("stalled", "/ws/ag")
    );
    assert_eq!(tick2[0].phase, FourAppSessionKind::NeedsAttention);
    assert_eq!(
        tick2[0].status_detail.as_deref(),
        Some("等待模型响应已 1m（超 60s 无进展）")
    );
    assert_eq!(
        tick2[1].place,
        NavigationPlace::antigravity("healthy", "/ws/ag")
    );
    assert_eq!(tick2[1].phase, FourAppSessionKind::Working);
    assert_eq!(tick2[1].status_detail, None);
}

#[test]
fn api_error_enriches_matching_error_candidate_and_falls_back_when_stale() {
    let mut progress = BTreeMap::new();
    let err_ts = 1_700_000_100_000u64;
    let log = AntigravityLogSnapshot {
        latest_retry: None,
        latest_api_error: Some(AntigravityLogApiError {
            reason: "RESOURCE_EXHAUSTED (code 429): Individual quota reached. Resets in 13m8s"
                .to_string(),
            ts_ms: err_ts,
        }),
    };

    let mut cands = vec![
        make_ag_candidate("matched", FourAppSessionKind::Error, err_ts - 15_000),
        make_ag_candidate("stale", FourAppSessionKind::Error, err_ts - 200_000),
        make_ag_candidate("done", FourAppSessionKind::BlueDotCompleted, err_ts - 5_000),
    ];
    apply_antigravity_liveness(&mut cands, &log, &mut progress, err_ts + 2_000);
    let by_id: BTreeMap<String, &FourAppLiveCandidate> =
        cands.iter().map(|c| (c.place.target_id(), c)).collect();
    assert_eq!(
        by_id[&NavigationPlace::antigravity("matched", "/ws/ag").target_id()]
            .status_detail
            .as_deref(),
        Some("API 报错：RESOURCE_EXHAUSTED (code 429): Individual quota reached. Resets in 13m8s")
    );
    assert_eq!(
        by_id[&NavigationPlace::antigravity("stale", "/ws/ag").target_id()]
            .status_detail
            .as_deref(),
        Some("执行出错，点击查看")
    );
    assert_eq!(
        by_id[&NavigationPlace::antigravity("done", "/ws/ag").target_id()]
            .status_detail
            .as_deref(),
        Some("已完成未读 · 按键直达")
    );
}

#[test]
fn liveness_tracker_keeps_existing_during_grace_resets_on_pid_restart_and_bumps_episodes() {
    let mut tracker = AntigravityLivenessTracker::new();
    let t0 = mi_test_support::epoch();
    let now_ms = 1_700_000_000_000u64;

    assert!(matches!(
        tracker.reconcile_poll_result(None, || Some(4242), t0, now_ms),
        AntigravityPollUpdate::KeepExisting
    ));
    assert!(matches!(
        tracker.reconcile_poll_result(
            None,
            || Some(4242),
            t0 + Duration::from_secs(2),
            now_ms + 2_000
        ),
        AntigravityPollUpdate::KeepExisting
    ));

    let AntigravityPollUpdate::Replace(Some(warn_cat)) = tracker.reconcile_poll_result(
        None,
        || Some(4242),
        t0 + Duration::from_secs(5),
        now_ms + 5_000,
    ) else {
        panic!("expected warn synthetic catalog");
    };
    assert_eq!(warn_cat.candidates.len(), 1);
    assert_eq!(
        warn_cat.candidates[0].place,
        NavigationPlace::app("com.google.antigravity")
    );
    assert_eq!(
        warn_cat.candidates[0].phase,
        FourAppSessionKind::NeedsAttention
    );
    assert_eq!(warn_cat.candidates[0].title, "Antigravity 后台重连中");
    assert_eq!(warn_cat.candidates[0].watermark, "disconnect:warn:4242:1");
    assert_eq!(
        warn_cat.candidates[0].status_detail.as_deref(),
        Some("正在重连 Antigravity 后台服务")
    );
    assert_eq!(warn_cat.candidates[0].last_modified_ms, now_ms);
    assert_eq!(warn_cat.candidates[0].updated_at_ms, now_ms);

    let AntigravityPollUpdate::Replace(Some(err_cat_1)) = tracker.reconcile_poll_result(
        None,
        || Some(4242),
        t0 + Duration::from_secs(14),
        now_ms + 14_000,
    ) else {
        panic!("expected error synthetic catalog");
    };
    assert_eq!(err_cat_1.candidates[0].phase, FourAppSessionKind::Error);
    assert_eq!(err_cat_1.candidates[0].title, "Antigravity 后台断连");
    assert_eq!(err_cat_1.candidates[0].watermark, "disconnect:error:4242:1");
    assert_eq!(
        err_cat_1.candidates[0].status_detail.as_deref(),
        Some("Antigravity 后台守护进程无响应")
    );
    assert_eq!(err_cat_1.candidates[0].last_modified_ms, now_ms);
    assert_eq!(err_cat_1.candidates[0].updated_at_ms, now_ms);

    let healthy_cat = NavigationCatalog {
        instance: CatalogInstance::Antigravity(AntigravityInstance {
            hub: "hub-ok".into(),
            pid: 4242,
            ui_port: 8443,
            http_port: 8080,
        }),
        observed_at: t0 + Duration::from_secs(20),
        candidates: Vec::new(),
        project_ids: BTreeMap::new(),
        frontmost_acknowledged: None,
    };
    assert!(matches!(
        tracker.reconcile_poll_result(
            Some(healthy_cat),
            || Some(4242),
            t0 + Duration::from_secs(20),
            now_ms + 20_000,
        ),
        AntigravityPollUpdate::Replace(Some(_))
    ));

    assert!(matches!(
        tracker.reconcile_poll_result(
            None,
            || Some(4242),
            t0 + Duration::from_secs(30),
            now_ms + 30_000,
        ),
        AntigravityPollUpdate::KeepExisting
    ));
    let AntigravityPollUpdate::Replace(Some(err_cat_2)) = tracker.reconcile_poll_result(
        None,
        || Some(4242),
        t0 + Duration::from_secs(45),
        now_ms + 45_000,
    ) else {
        panic!("expected second disconnect error catalog");
    };
    assert_eq!(err_cat_2.candidates[0].watermark, "disconnect:error:4242:2");
    assert_ne!(
        err_cat_2.candidates[0].watermark,
        err_cat_1.candidates[0].watermark
    );

    assert!(matches!(
        tracker.reconcile_poll_result(
            None,
            || Some(9999),
            t0 + Duration::from_secs(46),
            now_ms + 46_000,
        ),
        AntigravityPollUpdate::KeepExisting
    ));
    let AntigravityPollUpdate::Replace(Some(restarted_warn)) = tracker.reconcile_poll_result(
        None,
        || Some(9999),
        t0 + Duration::from_secs(50),
        now_ms + 50_000,
    ) else {
        panic!("expected restarted pid warn catalog");
    };
    assert_eq!(
        restarted_warn.candidates[0].phase,
        FourAppSessionKind::NeedsAttention
    );
    assert_eq!(
        restarted_warn.candidates[0].watermark,
        "disconnect:warn:9999:3"
    );

    assert!(matches!(
        tracker
            .reconcile_poll_result(None, || None, t0 + Duration::from_secs(55), now_ms + 55_000,),
        AntigravityPollUpdate::Replace(None)
    ));
}

#[test]
fn activating_disconnect_slot_acknowledges_episode_and_second_episode_relights_red() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let place = NavigationPlace::app("com.google.antigravity");

    let make_disconnect_cat = |episode: u64| NavigationCatalog {
        instance: CatalogInstance::Antigravity(AntigravityInstance {
            hub: "disconnected".into(),
            pid: 4242,
            ui_port: 0,
            http_port: 0,
        }),
        observed_at: mi_test_support::epoch(),
        candidates: vec![FourAppLiveCandidate {
            place: place.clone(),
            title: "Antigravity 后台断连".into(),
            phase: FourAppSessionKind::Error,
            watermark: format!("disconnect:error:4242:{episode}"),
            last_modified_ms: 10_000 + episode,
            last_user_view_ms: 0,
            updated_at_ms: 10_000 + episode,
            status_detail: Some("Antigravity 后台守护进程无响应已 14s".into()),
        }],
        project_ids: BTreeMap::new(),
        frontmost_acknowledged: None,
    };

    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(make_disconnect_cat(1)),
    );
    assert_eq!(
        store.projection().session_strip.slots[0].kind,
        FourAppSessionKind::Error
    );
    assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");

    store.session_navigation.test_worker = Some(Box::new(|selected, reply| {
        let _ = reply.send(Ok(selected));
    }));
    store
        .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
        .unwrap();
    store.poll_session_navigation();
    assert_eq!(
        store
            .lighting_arbiter
            .acknowledged_watermarks
            .get(&place.target_id())
            .map(String::as_str),
        Some("disconnect:error:4242:1")
    );
    assert_eq!(
        store.projection().session_strip.slots[0].kind,
        FourAppSessionKind::Idle
    );
    assert_eq!(
        store.projection().session_strip.slots[0].status_detail,
        None
    );
    assert_eq!(store.projection().canvas.underglow_hex, "#000000");

    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(make_disconnect_cat(2)),
    );
    assert_eq!(
        store.projection().session_strip.slots[0].kind,
        FourAppSessionKind::Error
    );
    assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");
}

#[test]
fn status_detail_updates_projection_without_churning_slot_revision_or_hardware_led_and_localizes_en(
) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    let place = NavigationPlace::antigravity("conv-detail", "/ws/ag");

    let make_cat = |title: &str, phase, detail: Option<&str>| NavigationCatalog {
        instance: CatalogInstance::Antigravity(AntigravityInstance {
            hub: "hub-1".into(),
            pid: 100,
            ui_port: 8443,
            http_port: 8080,
        }),
        observed_at: mi_test_support::epoch(),
        candidates: vec![FourAppLiveCandidate {
            place: place.clone(),
            title: title.into(),
            phase,
            watermark: "wm-err-1".into(),
            last_modified_ms: 10_000,
            last_user_view_ms: 0,
            updated_at_ms: 10_000,
            status_detail: detail.map(str::to_string),
        }],
        project_ids: BTreeMap::new(),
        frontmost_acknowledged: None,
    };

    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(make_cat(
            "Retry Conv",
            FourAppSessionKind::NeedsAttention,
            Some("等待模型响应已 1m01s（超 60s 无进展）"),
        )),
    );
    let gen1 = store.projection_generation();
    let rev1 = store
        .session_navigation
        .dispatch
        .slots
        .lock()
        .unwrap()
        .antigravity_revision;
    let digest1 = store.lighting_arbiter.last_hardware_sync_json.clone();
    assert_eq!(
        store.projection().session_strip.slots[0]
            .status_detail
            .as_deref(),
        Some("等待模型响应已 1m01s（超 60s 无进展）")
    );

    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(make_cat(
            "Retry Conv",
            FourAppSessionKind::NeedsAttention,
            Some("等待模型响应已 1m05s（超 60s 无进展）"),
        )),
    );
    let gen2 = store.projection_generation();
    let rev2 = store
        .session_navigation
        .dispatch
        .slots
        .lock()
        .unwrap()
        .antigravity_revision;
    let digest2 = store.lighting_arbiter.last_hardware_sync_json.clone();
    assert!(gen2 > gen1);
    assert_eq!(rev2, rev1);
    assert_eq!(digest2, digest1);

    store
        .dispatch_header_action(HeaderAction::SetUiLanguage {
            language: mi_model::UiLanguagePreference::En,
        })
        .unwrap();
    assert_eq!(
        store.projection().session_strip.slots[0]
            .status_detail
            .as_deref(),
        Some("Waiting for model response for 1m05s (>60s stalled)")
    );

    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(make_cat(
            "Antigravity 后台重连中",
            FourAppSessionKind::NeedsAttention,
            Some("正在重连 Antigravity 后台服务（5s）"),
        )),
    );
    assert_eq!(
        store.projection().session_strip.slots[0].title,
        "Reconnecting Antigravity Daemon"
    );
    assert_eq!(
        store.projection().session_strip.slots[0]
            .status_detail
            .as_deref(),
        Some("Reconnecting Antigravity daemon (5s)")
    );

    store.update_navigation_catalog_for_source(
        LiveSessionSource::Antigravity,
        Some(make_cat(
            "Antigravity 后台断连",
            FourAppSessionKind::Error,
            Some("API 报错：RESOURCE_EXHAUSTED (code 429)"),
        )),
    );
    assert_eq!(
        store.projection().session_strip.slots[0].title,
        "Antigravity Daemon Disconnected"
    );
    assert_eq!(
        store.projection().session_strip.slots[0]
            .status_detail
            .as_deref(),
        Some("API error: RESOURCE_EXHAUSTED (code 429)")
    );

    assert_eq!(
        crate::i18n::localize_session_status_detail(
            "模型自动重试（第 2 次）：unexpected EOF · 4s",
            mi_model::ResolvedLocale::En,
        ),
        "Model retrying (attempt 2): unexpected EOF · 4s"
    );
    assert_eq!(
        crate::i18n::localize_session_status_detail(
            "Antigravity 后台守护进程无响应已 14s",
            mi_model::ResolvedLocale::En,
        ),
        "Antigravity daemon unresponsive for 14s"
    );
    assert_eq!(
        crate::i18n::localize_session_status_detail(
            "子代理等待审批或用户输入",
            mi_model::ResolvedLocale::En,
        ),
        "Subagent waiting for approval or user input"
    );

    store.lighting_arbiter.acknowledge_slot(&place, "wm-err-1");
    let acks_after = store.lighting_arbiter.acknowledged_watermarks.clone();
    store.slot_table.refresh_with_watermarks(&acks_after);
    store.refresh_four_app_lighting();
    store.commit_runtime_update();
    assert_eq!(
        store.projection().session_strip.slots[0].kind,
        FourAppSessionKind::Idle
    );
    assert_eq!(
        store.projection().session_strip.slots[0].status_detail,
        None
    );
}

#[test]
fn classify_sets_direct_waiting_and_descendant_waiting_status_details() {
    let summaries = serde_json::json!({
        "main-direct": {
            "summary": "Direct Wait",
            "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
            "lastModifiedTime": "2026-11-21T14:00:00Z",
            "workspaces": [{ "workspaceFolderAbsoluteUri": "file:///ws/a" }]
        },
        "main-parent": {
            "summary": "Parent With Subagent",
            "status": "CASCADE_RUN_STATUS_RUNNING",
            "lastModifiedTime": "2026-11-21T14:00:00Z",
            "workspaces": [{ "workspaceFolderAbsoluteUri": "file:///ws/a" }]
        },
        "child-sub": {
            "summary": "Subagent",
            "status": "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT",
            "trajectoryMetadata": { "parentConversationId": "main-parent" },
            "workspaces": [{ "workspaceFolderAbsoluteUri": "file:///ws/a" }]
        }
    });
    let mut seen = BTreeSet::new();
    let mut wms = BTreeMap::new();
    let (cands, _, _) = classify_antigravity_trajectory_summaries(
        summaries.as_object().unwrap(),
        None,
        &mut seen,
        &mut wms,
    );
    let by_title: BTreeMap<&str, &FourAppLiveCandidate> =
        cands.iter().map(|c| (c.title.as_str(), c)).collect();
    assert_eq!(
        by_title["Direct Wait"].status_detail.as_deref(),
        Some("等待审批或用户输入")
    );
    assert_eq!(
        by_title["Parent With Subagent"].status_detail.as_deref(),
        Some("子代理等待审批或用户输入")
    );
}

fn test_instance() -> AntigravityInstance {
    AntigravityInstance {
        hub: "hub-1".into(),
        pid: 99,
        ui_port: 8443,
        http_port: 8080,
    }
}

mod polling;
mod responses;
