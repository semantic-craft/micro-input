use mi_core::encoder_model_picker::EncoderOverlayKind;
use mi_core::v070_session_sa_rgb::{DesiredTarget, UrgentClearReason};
use mi_core::{
    agent_badge, canonical_agent_slug, parse_canonical_agent_slug, AgentInboxBus,
    AmbientColorPreset, CanonicalAgent, CognitiveLoadTier, FourAppAgentPhase,
    FourAppLightingArbiter, FourAppLiveCandidate, FourAppSessionKind, FourAppSlotSnapshot,
    LightingBrightnessPreset, LightingUpdateResult, LiveSessionSource, SessionSlotCardProjection,
    SessionStripAction, SessionStripProjection, SidebarAction, UnifiedInboxRadarState,
    WorkbenchCommand, WorkbenchStore,
};
use mi_model::host_router::{ResolvedHostAction, CURSOR_BUNDLE_ID};
use mi_model::navigation_history::NavigationPlace;
use mi_model::slot_table::{SlotEntry, SlotMode};
use mi_proto::v070_capabilities::SaRgbEffect;
use std::collections::BTreeMap;
use std::time::Instant;

fn open_store() -> (tempfile::TempDir, WorkbenchStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = WorkbenchStore::open_isolated(dir.path()).unwrap();
    (dir, store)
}

fn dispatch(
    store: &mut WorkbenchStore,
    cmd: WorkbenchCommand,
) -> Result<(), mi_core::WorkbenchError> {
    store.dispatch_at(cmd, Instant::now())
}

fn make_candidate(
    place: NavigationPlace,
    title: &str,
    phase: FourAppSessionKind,
    watermark: &str,
    updated_at_ms: u64,
) -> FourAppLiveCandidate {
    FourAppLiveCandidate {
        place,
        title: title.to_string(),
        phase,
        watermark: watermark.to_string(),
        last_modified_ms: updated_at_ms,
        last_user_view_ms: 0,
        updated_at_ms,
        status_detail: None,
    }
}

fn ag_cand(id: &str, phase: FourAppSessionKind, updated_at_ms: u64) -> FourAppLiveCandidate {
    make_candidate(
        NavigationPlace::antigravity(id, "/tmp/ws-ag"),
        &format!("AG {id}"),
        phase,
        &format!("ag-wm-{id}-{updated_at_ms}"),
        updated_at_ms,
    )
}

fn codex_cand(id: &str, phase: FourAppSessionKind, updated_at_ms: u64) -> FourAppLiveCandidate {
    make_candidate(
        NavigationPlace::codex(id, "local", "/tmp/ws-cx"),
        &format!("CX {id}"),
        phase,
        &format!("cx-wm-{id}-{updated_at_ms}"),
        updated_at_ms,
    )
}

fn rex_cand(id: &str, phase: FourAppSessionKind, updated_at_ms: u64) -> FourAppLiveCandidate {
    make_candidate(
        NavigationPlace::session("rex", id),
        &format!("RX {id}"),
        phase,
        &format!("rx-wm-{id}-{updated_at_ms}"),
        updated_at_ms,
    )
}

fn cursor_cand(id: &str, phase: FourAppSessionKind, updated_at_ms: u64) -> FourAppLiveCandidate {
    make_candidate(
        NavigationPlace::session("cursor", id),
        &format!("CU {id}"),
        phase,
        &format!("cu-wm-{id}-{updated_at_ms}"),
        updated_at_ms,
    )
}

fn cursor_app_cand(phase: FourAppSessionKind, updated_at_ms: u64) -> FourAppLiveCandidate {
    make_candidate(
        NavigationPlace::app(CURSOR_BUNDLE_ID),
        "Cursor App",
        phase,
        &format!("cu-app-wm-{updated_at_ms}"),
        updated_at_ms,
    )
}

#[test]
fn preferences_default_false_persist_and_preserve_classic_six_layer_split() {
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("workbench.preferences.json");
    std::fs::write(
        &prefs_path,
        r#"{"schema_version":2,"favorites":[],"usb_startup_profile_id":null,"board_layer_plan":null,"preview_selection":"UsbStartup","legacy_three_bindings":null}"#,
    )
    .unwrap();

    // Open with disk-backed document store (isolated=false, auto_connect_usb=false).
    let mut cfg = mi_core::WorkbenchStoreConfig::isolated(dir.path());
    cfg.isolated = false;
    let mut store = WorkbenchStore::open(cfg.clone()).unwrap();
    assert!(store.document_store.unified_profile_mode());
    assert!(!store.document_store.unified_inbox_mode());
    assert!(!store.effective_unified_inbox());
    assert!(!store.projection().session_strip.unified_inbox_mode);
    assert_eq!(store.projection().session_strip.intent_bound_agent, None);
    assert_eq!(store.projection().session_strip.inbox_urgent_count, 0);

    // Enable unified inbox while unified_profile_mode == true -> persists and activates.
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true)),
    )
    .unwrap();
    assert!(store.document_store.unified_inbox_mode());
    assert!(store.effective_unified_inbox());
    assert!(store.projection().session_strip.unified_inbox_mode);
    drop(store);

    // Reopen from disk and confirm persistence.
    let mut reopened = WorkbenchStore::open(cfg).unwrap();
    assert!(reopened.document_store.unified_inbox_mode());
    assert!(reopened.effective_unified_inbox());

    // Disable unified_profile_mode -> classic 6-layer split takes over, effective_unified_inbox MUST be false.
    dispatch(
        &mut reopened,
        WorkbenchCommand::Sidebar(SidebarAction::SetUnifiedProfileMode(false)),
    )
    .unwrap();
    assert!(!reopened.document_store.unified_profile_mode());
    assert!(reopened.document_store.unified_inbox_mode());
    assert!(!reopened.effective_unified_inbox());
    assert!(!reopened.projection().session_strip.unified_inbox_mode);
    assert_eq!(reopened.projection().session_strip.intent_bound_agent, None);
    assert_eq!(reopened.projection().session_strip.inbox_urgent_count, 0);
    assert!(matches!(
        reopened.current_six_layer_routing_mode(),
        mi_core::six_layer_runtime::SixLayerRoutingMode::BoardLayers { .. }
    ));

    // Re-enable unified_profile_mode -> unified inbox re-activates; then disable unified_inbox_mode -> omits field.
    dispatch(
        &mut reopened,
        WorkbenchCommand::Sidebar(SidebarAction::SetUnifiedProfileMode(true)),
    )
    .unwrap();
    assert!(reopened.effective_unified_inbox());
    dispatch(
        &mut reopened,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(false)),
    )
    .unwrap();
    assert!(!reopened.effective_unified_inbox());
    let saved_prefs = std::fs::read_to_string(&prefs_path).unwrap();
    assert!(!saved_prefs.contains("unified_inbox_mode"));
}

#[test]
fn wire_json_schema_parity_and_backward_compatible_deserialization() {
    let enable_cmd = WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true));
    let enable_json = serde_json::to_string(&enable_cmd).unwrap();
    assert_eq!(
        enable_json,
        r#"{"domain":"session_strip","action":{"SetUnifiedInboxMode":true}}"#
    );
    assert_eq!(
        serde_json::to_string(&SessionStripAction::SetUnifiedInboxMode(true)).unwrap(),
        r#"{"SetUnifiedInboxMode":true}"#
    );
    assert!(matches!(
        serde_json::from_str::<WorkbenchCommand>(&enable_json).unwrap(),
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true))
    ));

    let bind_cmd = WorkbenchCommand::SessionStrip(SessionStripAction::SetIntentBoundAgent(Some(
        "codex".into(),
    )));
    let bind_json = serde_json::to_string(&bind_cmd).unwrap();
    assert_eq!(
        bind_json,
        r#"{"domain":"session_strip","action":{"SetIntentBoundAgent":"codex"}}"#
    );
    assert_eq!(
        serde_json::to_string(&SessionStripAction::SetIntentBoundAgent(Some(
            "codex".into()
        )))
        .unwrap(),
        r#"{"SetIntentBoundAgent":"codex"}"#
    );
    assert!(matches!(
        serde_json::from_str::<WorkbenchCommand>(&bind_json).unwrap(),
        WorkbenchCommand::SessionStrip(SessionStripAction::SetIntentBoundAgent(Some(s)))
            if s == "codex"
    ));

    let clear_cmd = WorkbenchCommand::SessionStrip(SessionStripAction::SetIntentBoundAgent(None));
    let clear_json = serde_json::to_string(&clear_cmd).unwrap();
    assert_eq!(
        clear_json,
        r#"{"domain":"session_strip","action":{"SetIntentBoundAgent":null}}"#
    );
    assert_eq!(
        serde_json::to_string(&SessionStripAction::SetIntentBoundAgent(None)).unwrap(),
        r#"{"SetIntentBoundAgent":null}"#
    );
    assert!(matches!(
        serde_json::from_str::<WorkbenchCommand>(&clear_json).unwrap(),
        WorkbenchCommand::SessionStrip(SessionStripAction::SetIntentBoundAgent(None))
    ));

    // Strip new fields from serialized SessionStripProjection to verify #[serde(default)] backward compatibility.
    let mut val = serde_json::to_value(SessionStripProjection::default()).unwrap();
    let obj = val.as_object_mut().unwrap();
    obj.remove("unified_inbox_mode");
    obj.remove("intent_bound_agent");
    obj.remove("inbox_urgent_count");
    for slot in obj.get_mut("slots").unwrap().as_array_mut().unwrap() {
        slot.as_object_mut().unwrap().remove("agent_badge");
    }
    let decoded: SessionStripProjection = serde_json::from_value(val).unwrap();
    assert!(!decoded.unified_inbox_mode);
    assert_eq!(decoded.intent_bound_agent, None);
    assert_eq!(decoded.inbox_urgent_count, 0);
    assert!(decoded
        .slots
        .iter()
        .all(|s: &SessionSlotCardProjection| s.agent_badge.is_empty()));

    // Slug and badge mapping helpers.
    assert_eq!(agent_badge(CanonicalAgent::Antigravity), "AG");
    assert_eq!(agent_badge(CanonicalAgent::Codex), "CX");
    assert_eq!(agent_badge(CanonicalAgent::Rex), "RX");
    assert_eq!(agent_badge(CanonicalAgent::Cursor), "CU");
    assert_eq!(
        canonical_agent_slug(CanonicalAgent::Antigravity),
        Some("antigravity")
    );
    assert_eq!(canonical_agent_slug(CanonicalAgent::Codex), Some("codex"));
    assert_eq!(canonical_agent_slug(CanonicalAgent::Rex), Some("rex"));
    assert_eq!(canonical_agent_slug(CanonicalAgent::Cursor), Some("cursor"));
    assert_eq!(
        parse_canonical_agent_slug("antigravity"),
        Some(CanonicalAgent::Antigravity)
    );
    assert_eq!(
        parse_canonical_agent_slug("codex"),
        Some(CanonicalAgent::Codex)
    );
    assert_eq!(parse_canonical_agent_slug("rex"), Some(CanonicalAgent::Rex));
    assert_eq!(
        parse_canonical_agent_slug("cursor"),
        Some(CanonicalAgent::Cursor)
    );
    assert_eq!(parse_canonical_agent_slug("unknown-agent"), None);
}

#[test]
fn agent_inbox_bus_merges_sorts_caps_preserves_pins_and_namespaces_acks() {
    let ag = vec![
        ag_cand("ag-idle", FourAppSessionKind::Idle, 9000),
        ag_cand("ag-done", FourAppSessionKind::BlueDotCompleted, 5000),
        ag_cand("ag-attn-old", FourAppSessionKind::NeedsAttention, 4000),
    ];
    let cx = vec![
        codex_cand("cx-err", FourAppSessionKind::Error, 8000),
        codex_cand("cx-attn-new", FourAppSessionKind::NeedsAttention, 7000),
    ];
    let rx = vec![
        rex_cand("rx-work", FourAppSessionKind::Working, 6000),
        rex_cand("rx-attn-tie", FourAppSessionKind::NeedsAttention, 7000),
    ];
    let cu = vec![
        cursor_cand("cu-err", FourAppSessionKind::Error, 9500),
        cursor_app_cand(FourAppSessionKind::BlueDotCompleted, 5500),
    ];

    let acks = BTreeMap::new();
    let frame = AgentInboxBus::merge(&ag, &cx, &[&rx, &cu], &[], &acks);
    assert_eq!(frame.urgent_count, 5);
    assert!(frame.has_error);
    assert_eq!(frame.load_tier, CognitiveLoadTier::FastAlert);

    let ordered_ids: Vec<String> = frame
        .ranked_candidates
        .iter()
        .map(|c| c.place.target_id())
        .collect();
    // NeedsAttention (updated_at DESC, target_id ASC) > Error > BlueDotCompleted > Working > Idle.
    assert_eq!(
        ordered_ids,
        vec![
            codex_cand("cx-attn-new", FourAppSessionKind::NeedsAttention, 7000)
                .place
                .target_id(),
            rex_cand("rx-attn-tie", FourAppSessionKind::NeedsAttention, 7000)
                .place
                .target_id(),
            ag_cand("ag-attn-old", FourAppSessionKind::NeedsAttention, 4000)
                .place
                .target_id(),
            cursor_cand("cu-err", FourAppSessionKind::Error, 9500)
                .place
                .target_id(),
            codex_cand("cx-err", FourAppSessionKind::Error, 8000)
                .place
                .target_id(),
            cursor_app_cand(FourAppSessionKind::BlueDotCompleted, 5500)
                .place
                .target_id(),
            ag_cand("ag-done", FourAppSessionKind::BlueDotCompleted, 5000)
                .place
                .target_id(),
            rex_cand("rx-work", FourAppSessionKind::Working, 6000)
                .place
                .target_id(),
            ag_cand("ag-idle", FourAppSessionKind::Idle, 9000)
                .place
                .target_id(),
        ]
    );

    // Acknowledge Cursor error watermark -> demotes to Idle while Codex error remains unacked.
    let mut acked = BTreeMap::new();
    acked.insert(cu[0].place.target_id(), cu[0].watermark.clone());
    let after_ack = AgentInboxBus::merge(&ag, &cx, &[&rx, &cu], &[], &acked);
    assert_eq!(after_ack.urgent_count, 4);
    assert!(after_ack.has_error);
    assert_eq!(
        after_ack.ranked_candidates.last().unwrap().place,
        ag[0].place
    );

    // Cap to top 24 + preserve pinned candidate ranked beyond 24.
    let many_ag: Vec<_> = (0..30)
        .map(|i| {
            ag_cand(
                &format!("s{i:02}"),
                FourAppSessionKind::Idle,
                1000 + i as u64,
            )
        })
        .collect();
    let pinned_place = many_ag[0].place.clone(); // oldest -> ranked #30
    let pinned_slot = SlotEntry {
        slot_index: 5,
        mode: SlotMode::Pinned,
        place: Some(pinned_place.clone()),
        title: "Pinned Old".into(),
        status: mi_model::slot_table::SlotStatus::Idle,
        pinned_at: Some(1),
        updated_at: Some(1000),
    };
    let capped = AgentInboxBus::merge(&many_ag, &[], &[], &[pinned_slot], &BTreeMap::new());
    assert_eq!(capped.ranked_candidates.len(), 25);
    assert!(capped
        .ranked_candidates
        .iter()
        .any(|c| c.place == pinned_place));
}

#[test]
fn unified_slot_table_preserves_pinned_slot_across_cross_agent_updates() {
    let (_dir, mut store) = open_store();
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true)),
    )
    .unwrap();

    let ag = ag_cand("pinned-ag", FourAppSessionKind::Working, 1000);
    store.ingest_candidates_for_source(LiveSessionSource::Antigravity, vec![ag.clone()]);
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::TogglePinSlot(0)),
    )
    .unwrap();
    assert_eq!(
        store.projection().session_strip.slots[0].mode,
        SlotMode::Pinned
    );
    assert_eq!(
        store.projection().session_strip.slots[0].place,
        Some(ag.place.clone())
    );

    // Incoming urgent Codex session MUST occupy slot 1 while pinned AG stays locked on slot 0.
    let cx = codex_cand("urgent-cx", FourAppSessionKind::NeedsAttention, 5000);
    store.ingest_candidates_for_source(LiveSessionSource::Codex, vec![cx.clone()]);
    let strip = &store.projection().session_strip;
    assert_eq!(strip.slots[0].mode, SlotMode::Pinned);
    assert_eq!(strip.slots[0].place, Some(ag.place));
    assert_eq!(strip.slots[0].agent_badge, "AG");
    assert_eq!(strip.slots[1].place, Some(cx.place));
    assert_eq!(strip.slots[1].agent_badge, "CX");
}

#[test]
fn unified_revision_mirrors_and_rejects_stale_top_row_press_fail_closed() {
    let (_dir, mut store) = open_store();
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true)),
    )
    .unwrap();

    store.ingest_candidates_for_source(
        LiveSessionSource::Codex,
        vec![codex_cand("cx-1", FourAppSessionKind::NeedsAttention, 2000)],
    );
    store.ingest_candidates_for_source(
        LiveSessionSource::Antigravity,
        vec![ag_cand("ag-1", FourAppSessionKind::Working, 1500)],
    );

    let (rev, ag_rev, cx_rev, unified_rev) = store.slot_revisions_snapshot();
    assert!(unified_rev > 0);
    assert_eq!(rev, unified_rev);
    assert_eq!(ag_rev, unified_rev);
    assert_eq!(cx_rev, unified_rev);

    // Pre-bind Antigravity explicitly.
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetIntentBoundAgent(Some(
            "antigravity".into(),
        ))),
    )
    .unwrap();
    assert_eq!(
        store.unified_slot_table().intent_bound_agent(),
        Some(CanonicalAgent::Antigravity)
    );

    // New higher-urgency/newer Cursor session displaces slot 0 and bumps unified_revision.
    store.ingest_inbox_feed(
        CanonicalAgent::Cursor,
        vec![cursor_cand(
            "cu-1",
            FourAppSessionKind::NeedsAttention,
            5000,
        )],
    );
    let (rev2, ag_rev2, cx_rev2, unified_rev2) = store.slot_revisions_snapshot();
    assert!(unified_rev2 > unified_rev);
    assert_eq!(rev2, unified_rev2);
    assert_eq!(ag_rev2, unified_rev2);
    assert_eq!(cx_rev2, unified_rev2);

    // Stale press with old `unified_rev` MUST fail-closed and MUST NOT mutate `intent_bound_agent`.
    store.activate_slot_with_revision(0, unified_rev, "AG00");
    let last_receipt = store.last_host_action_receipt.as_ref().unwrap();
    assert_eq!(last_receipt.outcome, "blocked");
    assert_eq!(last_receipt.detail, "blocked:session_slots_changed");
    assert_eq!(
        store.unified_slot_table().intent_bound_agent(),
        Some(CanonicalAgent::Antigravity)
    );

    // Fresh press with current `unified_rev2` atomically binds slot 0's agent (Cursor).
    store.activate_slot_with_revision(0, unified_rev2, "AG00");
    assert_eq!(
        store.unified_slot_table().intent_bound_agent(),
        Some(CanonicalAgent::Cursor)
    );
    assert_eq!(
        store
            .projection()
            .session_strip
            .intent_bound_agent
            .as_deref(),
        Some("cursor")
    );
}

#[test]
fn top_key_press_atomically_binds_bottom_keys_encoder_cancels_picker_and_ignores_foreground() {
    let (_dir, mut store) = open_store();
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true)),
    )
    .unwrap();

    // Feed AG + Codex + Rex + Cursor sessions.
    store.ingest_candidates_for_source(
        LiveSessionSource::Codex,
        vec![codex_cand(
            "cx-urgent",
            FourAppSessionKind::NeedsAttention,
            4000,
        )],
    );
    store.ingest_candidates_for_source(
        LiveSessionSource::Antigravity,
        vec![ag_cand(
            "ag-done",
            FourAppSessionKind::BlueDotCompleted,
            3000,
        )],
    );
    store.ingest_inbox_feed(
        CanonicalAgent::Rex,
        vec![rex_cand("rx-work", FourAppSessionKind::Working, 2000)],
    );
    store.ingest_inbox_feed(
        CanonicalAgent::Cursor,
        vec![cursor_cand("cu-idle", FourAppSessionKind::Idle, 1000)],
    );

    // Verify HotSlice projection badges & urgent count.
    let strip = &store.projection().session_strip;
    assert!(strip.unified_inbox_mode);
    assert_eq!(strip.inbox_urgent_count, 1);
    assert_eq!(strip.slots[0].agent_badge, "CX");
    assert_eq!(strip.slots[1].agent_badge, "AG");
    assert_eq!(strip.slots[2].agent_badge, "RX");
    assert_eq!(strip.slots[3].agent_badge, "CU");
    assert_eq!(strip.slots[4].agent_badge, "");

    // Open an active encoder model picker session to prove top-key binding cancels it.
    let now = Instant::now();
    store.encoder_model_picker.enter_active_session(
        "antigravity",
        EncoderOverlayKind::ModelPicker,
        now,
    );
    assert!(store.encoder_model_picker.active_session().is_some());

    // Press AG00 (Codex urgent slot 0) with valid revision.
    let rev = store.unified_slot_revision();
    store.activate_slot_with_revision(0, rev, "AG00");

    // Atomic assertions: bound to Codex + encoder picker cancelled + routing compiled for Codex.
    assert_eq!(
        store.unified_slot_table().intent_bound_agent(),
        Some(CanonicalAgent::Codex)
    );
    assert_eq!(
        store
            .projection()
            .session_strip
            .intent_bound_agent
            .as_deref(),
        Some("codex")
    );
    assert!(
        store.encoder_model_picker.active_session().is_none(),
        "top-row agent switch must cancel active encoder model picker"
    );

    let codex_plan = match store.current_six_layer_routing_mode() {
        mi_core::six_layer_runtime::SixLayerRoutingMode::Locked(plan) => plan,
        other => panic!("expected Locked routing mode in unified inbox, got {other:?}"),
    };
    assert_eq!(
        codex_plan.bundle_id.as_deref(),
        Some(CanonicalAgent::Codex.bundle_id())
    );
    for idx in 0..6 {
        assert_eq!(
            codex_plan.actions[idx],
            Some(ResolvedHostAction::AgentCommand {
                adapter: "unified-inbox".into(),
                command: format!("slot-open:{idx}"),
            })
        );
    }
    // AG06 maps to Jump Next Urgent (`slot-open:0`) while urgent > 0.
    assert_eq!(
        codex_plan.actions[6],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "unified-inbox".into(),
            command: "slot-open:0".into(),
        })
    );

    // HARD GUARD: ForegroundAppChanged MUST NEVER mutate intent_bound_agent or compiled routing!
    for bundle in [
        Some("com.google.antigravity".to_string()),
        Some("com.apple.finder".to_string()),
        Some(CURSOR_BUNDLE_ID.to_string()),
        None,
    ] {
        dispatch(
            &mut store,
            WorkbenchCommand::ForegroundAppChanged { bundle_id: bundle },
        )
        .unwrap();
        assert_eq!(
            store.unified_slot_table().intent_bound_agent(),
            Some(CanonicalAgent::Codex)
        );
        assert_eq!(
            store
                .projection()
                .session_strip
                .intent_bound_agent
                .as_deref(),
            Some("codex")
        );
    }

    // Press AG01 (Antigravity slot 1) -> atomically rebinds bottom 7 + encoder/joystick to Antigravity.
    let rev = store.unified_slot_revision();
    store.activate_slot_with_revision(1, rev, "AG01");
    assert_eq!(
        store.unified_slot_table().intent_bound_agent(),
        Some(CanonicalAgent::Antigravity)
    );
    let ag_plan = match store.current_six_layer_routing_mode() {
        mi_core::six_layer_runtime::SixLayerRoutingMode::Locked(plan) => plan,
        other => panic!("expected Locked routing mode, got {other:?}"),
    };
    assert_eq!(
        ag_plan.bundle_id.as_deref(),
        Some(CanonicalAgent::Antigravity.bundle_id())
    );
    assert_ne!(ag_plan.profile_id, codex_plan.profile_id);

    // Clear urgent sessions -> AG06 reverts from unified-inbox slot-open:0 back to bound profile default.
    store.ingest_candidates_for_source(
        LiveSessionSource::Codex,
        vec![codex_cand("cx-urgent", FourAppSessionKind::Idle, 4500)],
    );
    assert_eq!(store.projection().session_strip.inbox_urgent_count, 0);
    let calm_plan = match store.current_six_layer_routing_mode() {
        mi_core::six_layer_runtime::SixLayerRoutingMode::Locked(plan) => plan,
        other => panic!("expected Locked routing mode, got {other:?}"),
    };
    assert_ne!(
        calm_plan.actions[6],
        Some(ResolvedHostAction::AgentCommand {
            adapter: "unified-inbox".into(),
            command: "slot-open:0".into(),
        })
    );

    // Empty/unlit slot press fails closed with blocked:session_target_unavailable and preserves intent_bound_agent.
    let rev_before_empty = store.unified_slot_revision();
    store.activate_slot_with_revision(4, rev_before_empty, "AG04");
    assert_eq!(
        store.last_host_action_receipt.as_ref().unwrap().detail,
        "blocked:session_target_unavailable"
    );
    assert_eq!(
        store.unified_slot_table().intent_bound_agent(),
        Some(CanonicalAgent::Antigravity)
    );

    // Explicit quick-switch profile selection updates intent_bound_agent in unified inbox mode.
    if let Some(cursor_pid) = store.find_canonical_profile_id(CanonicalAgent::Cursor) {
        store.select_and_activate_profile(&cursor_pid).unwrap();
        assert_eq!(
            store.unified_slot_table().intent_bound_agent(),
            Some(CanonicalAgent::Cursor)
        );
        assert_eq!(
            store
                .projection()
                .session_strip
                .intent_bound_agent
                .as_deref(),
            Some("cursor")
        );
    }

    // Invalid SetIntentBoundAgent slug fails cleanly without mutating current binding.
    assert!(dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetIntentBoundAgent(Some(
            "not-an-agent".into(),
        ))),
    )
    .is_err());
    assert_eq!(
        store.unified_slot_table().intent_bound_agent(),
        Some(CanonicalAgent::Cursor)
    );

    // Turning unified_inbox_mode off clears intent_bound_agent and restores active-profile slots.
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(false)),
    )
    .unwrap();
    assert_eq!(store.unified_slot_table().intent_bound_agent(), None);
    assert_eq!(store.projection().session_strip.intent_bound_agent, None);
    assert!(!store.projection().session_strip.unified_inbox_mode);
}

#[test]
fn cognitive_load_radar_tiers_ptt_override_and_protected_layer_clear() {
    let mut arbiter = FourAppLightingArbiter::new();
    let scale = LightingBrightnessPreset::Standard.scale(); // 0.65

    // 1. Calm (urgent == 0) with only_glow_on_attention_or_completed == true -> underglow off, all sa=false.
    assert_eq!(
        AgentInboxBus::classify_load(0, false),
        CognitiveLoadTier::Calm
    );
    arbiter.set_unified_inbox_radar(Some(UnifiedInboxRadarState {
        urgent_count: 0,
        has_error: false,
        load_tier: CognitiveLoadTier::Calm,
    }));
    let completed_slot = FourAppSlotSnapshot {
        app: "com.google.antigravity".into(),
        title: "Done".into(),
        status: "completed".into(),
        place: Some(NavigationPlace::antigravity("c1", "/tmp/ws")),
        watermark: "w1".into(),
    };
    assert_eq!(
        arbiter.recompute_feedback(
            FourAppAgentPhase::Completed,
            std::slice::from_ref(&completed_slot),
            false,
            false,
            false,
            true,
        ),
        LightingUpdateResult::Applied
    );
    let dz = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz.underglow_effect, "off");
    assert_eq!(dz.underglow_color, "#000000");
    assert!(arbiter
        .hardware_payload()
        .unwrap()
        .entries
        .iter()
        .all(|e| !e.sa));
    assert!(arbiter
        .six_layer_thstatus_entries_for_layers(
            std::slice::from_ref(&completed_slot),
            std::slice::from_ref(&completed_slot),
            std::slice::from_ref(&completed_slot),
            2,
        )
        .iter()
        .all(|e| !e.sa));

    // Calm with only_glow_on_attention_or_completed == false via WorkbenchStore -> solid ambient_color, 0.35*scale, speed 0.25.
    let (_dir, mut calm_store) = open_store();
    dispatch(
        &mut calm_store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true)),
    )
    .unwrap();
    dispatch(
        &mut calm_store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetOnlyGlowOnAttentionOrCompleted(
            false,
        )),
    )
    .unwrap();
    dispatch(
        &mut calm_store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetAmbientColor(
            AmbientColorPreset::OceanBlue,
        )),
    )
    .unwrap();
    let dz = calm_store
        .lighting_arbiter
        .dual_zone_feedback
        .as_ref()
        .unwrap();
    assert_eq!(dz.underglow_color, "#0088FF");
    assert_eq!(dz.underglow_effect, "solid");
    assert!((dz.underglow_brightness - 0.35 * scale).abs() < 1e-6);
    assert!((dz.underglow_speed - 0.25).abs() < 1e-6);

    // End-to-end radar progression on WorkbenchStore: Calm -> SlowPulse (Error #FF2200) -> FastAlert -> AcknowledgeAllCompleted -> Calm.
    calm_store.ingest_candidates_for_source(
        LiveSessionSource::Codex,
        vec![codex_cand("cx-err-1", FourAppSessionKind::Error, 4000)],
    );
    let dz = calm_store
        .lighting_arbiter
        .dual_zone_feedback
        .as_ref()
        .unwrap();
    assert_eq!(dz.underglow_color, "#FF2200");
    assert_eq!(dz.underglow_effect, "breath");
    assert!((dz.underglow_brightness - 0.85 * scale).abs() < 1e-6);
    assert!((dz.underglow_speed - 0.45).abs() < 1e-6);

    calm_store.ingest_inbox_feed(
        CanonicalAgent::Rex,
        vec![rex_cand("rx-err-2", FourAppSessionKind::Error, 4500)],
    );
    let dz = calm_store
        .lighting_arbiter
        .dual_zone_feedback
        .as_ref()
        .unwrap();
    assert_eq!(dz.underglow_color, "#FF2200");
    assert_eq!(dz.underglow_effect, "breath");
    assert!((dz.underglow_brightness - 1.0 * scale).abs() < 1e-6);
    assert!((dz.underglow_speed - 0.90).abs() < 1e-6);
    assert_eq!(calm_store.projection().session_strip.inbox_urgent_count, 2);

    dispatch(
        &mut calm_store,
        WorkbenchCommand::SessionStrip(SessionStripAction::AcknowledgeAllCompleted),
    )
    .unwrap();
    assert_eq!(calm_store.projection().session_strip.inbox_urgent_count, 0);
    let dz = calm_store
        .lighting_arbiter
        .dual_zone_feedback
        .as_ref()
        .unwrap();
    assert_eq!(dz.underglow_color, "#0088FF");
    assert_eq!(dz.underglow_effect, "solid");
    assert!((dz.underglow_brightness - 0.35 * scale).abs() < 1e-6);
    assert!((dz.underglow_speed - 0.25).abs() < 1e-6);

    // 2. SlowPulse (urgent == 1, Attention) -> #FFAA00 breath, speed 0.45, brightness 0.85*scale, single sa=true.
    let attn_slot = FourAppSlotSnapshot {
        app: "com.openai.codex".into(),
        title: "Need Approval".into(),
        status: "waiting".into(),
        place: Some(NavigationPlace::codex("t1", "local", "/tmp/ws")),
        watermark: "w2".into(),
    };
    arbiter.set_unified_inbox_radar(Some(UnifiedInboxRadarState {
        urgent_count: 1,
        has_error: false,
        load_tier: AgentInboxBus::classify_load(1, false),
    }));
    assert_eq!(
        arbiter.recompute_feedback(
            FourAppAgentPhase::AwaitingInput,
            std::slice::from_ref(&attn_slot),
            false,
            false,
            false,
            true,
        ),
        LightingUpdateResult::Applied
    );
    let dz = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz.underglow_color, "#FFAA00");
    assert_eq!(dz.underglow_effect, "breath");
    assert!((dz.underglow_brightness - 0.85 * scale).abs() < 1e-6);
    assert!((dz.underglow_speed - 0.45).abs() < 1e-6);
    let six_entries = arbiter.six_layer_thstatus_entries_for_layers(
        std::slice::from_ref(&attn_slot),
        std::slice::from_ref(&attn_slot),
        std::slice::from_ref(&attn_slot),
        2,
    );
    let sa_entries: Vec<_> = six_entries.iter().filter(|e| e.sa).collect();
    assert_eq!(sa_entries.len(), 1);
    assert_eq!(sa_entries[0].c, 0xFFAA00);
    assert_eq!(sa_entries[0].e, SaRgbEffect::Breath.as_u8());
    assert!((sa_entries[0].s - 0.45).abs() < 1e-6);
    assert!((sa_entries[0].b - 0.85 * scale).abs() < 1e-6);

    // 3a. FastAlert (urgent >= 2, no error) -> #FFAA00 breath, speed 0.90, brightness 1.0*scale.
    let attn_slot_2 = FourAppSlotSnapshot {
        app: "com.google.antigravity".into(),
        title: "Need Approval 2".into(),
        status: "waiting".into(),
        place: Some(NavigationPlace::antigravity("c-wait", "/tmp/ws")),
        watermark: "w2b".into(),
    };
    let two_attn = [attn_slot.clone(), attn_slot_2];
    arbiter.set_unified_inbox_radar(Some(UnifiedInboxRadarState {
        urgent_count: 2,
        has_error: false,
        load_tier: AgentInboxBus::classify_load(2, false),
    }));
    assert_eq!(
        arbiter.recompute_feedback(
            FourAppAgentPhase::AwaitingInput,
            &two_attn,
            false,
            false,
            false,
            true,
        ),
        LightingUpdateResult::Applied
    );
    let dz = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz.underglow_color, "#FFAA00");
    assert_eq!(dz.underglow_effect, "breath");
    assert!((dz.underglow_brightness - 1.0 * scale).abs() < 1e-6);
    assert!((dz.underglow_speed - 0.90).abs() < 1e-6);

    // 3b. FastAlert (urgent >= 2, has_error == true) -> #FF2200 breath, speed 0.90, brightness 1.0*scale, single sa=true.
    let err_slot = FourAppSlotSnapshot {
        app: "com.google.antigravity".into(),
        title: "Build Failed".into(),
        status: "error".into(),
        place: Some(NavigationPlace::antigravity("c-err", "/tmp/ws")),
        watermark: "w3".into(),
    };
    let two_urgent = [attn_slot.clone(), err_slot.clone()];
    arbiter.set_unified_inbox_radar(Some(UnifiedInboxRadarState {
        urgent_count: 2,
        has_error: true,
        load_tier: AgentInboxBus::classify_load(2, true),
    }));
    assert_eq!(
        arbiter.recompute_feedback(
            FourAppAgentPhase::AwaitingInput,
            &two_urgent,
            false,
            false,
            false,
            true,
        ),
        LightingUpdateResult::Applied
    );
    let dz = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz.underglow_color, "#FF2200");
    assert_eq!(dz.underglow_effect, "breath");
    assert!((dz.underglow_brightness - 1.0 * scale).abs() < 1e-6);
    assert!((dz.underglow_speed - 0.90).abs() < 1e-6);
    let six_entries =
        arbiter.six_layer_thstatus_entries_for_layers(&two_urgent, &two_urgent, &two_urgent, 2);
    let sa_entries: Vec<_> = six_entries.iter().filter(|e| e.sa).collect();
    assert_eq!(sa_entries.len(), 1);
    assert_eq!(sa_entries[0].c, 0xFF2200);
    assert_eq!(sa_entries[0].e, SaRgbEffect::Breath.as_u8());
    assert!((sa_entries[0].s - 0.90).abs() < 1e-6);
    assert!((sa_entries[0].b - 1.0 * scale).abs() < 1e-6);

    // 4. PTT dictation override -> underglow #8800FF solid, no sa hijacking.
    assert_eq!(
        arbiter.recompute_feedback(
            FourAppAgentPhase::AwaitingInput,
            &two_urgent,
            true,
            false,
            false,
            true,
        ),
        LightingUpdateResult::Applied
    );
    let dz = arbiter.dual_zone_feedback.as_ref().unwrap();
    assert_eq!(dz.underglow_color, "#8800FF");
    assert_eq!(dz.underglow_effect, "solid");
    assert!(arbiter
        .six_layer_thstatus_entries_for_layers(&two_urgent, &two_urgent, &two_urgent, 2)
        .iter()
        .all(|e| !e.sa));

    // 5. Protected layer (L5-L6) ALWAYS emits SuspendedByProtectedLayer + all-off entries.
    assert_eq!(
        arbiter.recompute_feedback(
            FourAppAgentPhase::Error,
            &two_urgent,
            false,
            true,
            false,
            true,
        ),
        LightingUpdateResult::SuspendedByProtectedLayer
    );
    assert!(arbiter.hardware_payload().is_none());
    assert!(arbiter
        .six_layer_thstatus_entries_for_layers(&two_urgent, &two_urgent, &two_urgent, 2)
        .iter()
        .all(|e| !e.sa && e.c == 0 && e.b == 0.0));
}

#[test]
fn v070_session_sa_rgb_uses_unified_slot_table_and_clears_on_protected_layer() {
    let (_dir, mut store) = open_store();
    let ag_pid = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    store.select_and_activate_profile(&ag_pid).unwrap();
    let active_lid = store.selected_layer_id().unwrap().to_string();
    // Bind SA tokens onto top-row controls of the active Antigravity layer so SA RGB can project per-slot overrides.
    store
        .document_store
        .update(|draft| {
            draft.mutate(|doc| {
                let layer = doc
                    .editable
                    .graph
                    .layers
                    .get_mut(&active_lid)
                    .ok_or_else(|| "missing layer".to_string())?;
                for (slot, token) in [
                    (0u32, "SA_101"),
                    (1, "SA_102"),
                    (2, "SA_103"),
                    (3, "SA_104"),
                    (4, "SA_105"),
                    (5, "SA_106"),
                ] {
                    let logical = format!("logical-{slot}");
                    if let Some(ctrl) = layer
                        .controls
                        .values_mut()
                        .find(|c| c.logical_control == logical)
                    {
                        ctrl.original = serde_json::to_value(mi_model::Binding::Basic(
                            mi_model::Token(token.to_string()),
                        ))
                        .unwrap();
                        ctrl.action_id = None;
                    }
                }
                Ok(())
            })
        })
        .unwrap();

    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true)),
    )
    .unwrap();

    // Active profile is Antigravity; ingest a Codex urgent session so only unified_slot_table sees it on slot 0.
    store.ingest_candidates_for_source(
        LiveSessionSource::Codex,
        vec![codex_cand(
            "cx-sa",
            FourAppSessionKind::NeedsAttention,
            5000,
        )],
    );
    assert_eq!(
        store
            .unified_slot_table()
            .slot_session_kinds(&store.lighting_arbiter.acknowledged_watermarks)[0],
        FourAppSessionKind::NeedsAttention
    );
    assert_eq!(
        store
            .slot_table
            .slot_session_kinds(&store.lighting_arbiter.acknowledged_watermarks)[0],
        FourAppSessionKind::Idle
    );

    let target = store.preview_v070_session_sa_rgb_target();
    match target {
        DesiredTarget::Active(map) => {
            assert!(
                map.values().any(|style| style.rgb() == 0xFFAA00),
                "expected unified Codex NeedsAttention to drive v070 SA RGB amber override, got {map:?}"
            );
        }
        other => panic!("expected DesiredTarget::Active, got {other:?}"),
    }

    // Turning unified_inbox_mode off restores Antigravity slot_table (all Idle -> no amber override).
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(false)),
    )
    .unwrap();
    let non_unified = store.preview_v070_session_sa_rgb_target();
    match non_unified {
        DesiredTarget::Active(map) => assert!(
            map.is_empty(),
            "expected classic Antigravity table (Idle) to emit empty SA RGB map, got {map:?}"
        ),
        other => panic!("expected DesiredTarget::Active(empty), got {other:?}"),
    }

    // Re-enable unified inbox and switch to protected OAI profile -> MUST emit UrgentClear(ProtectedLayer).
    dispatch(
        &mut store,
        WorkbenchCommand::SessionStrip(SessionStripAction::SetUnifiedInboxMode(true)),
    )
    .unwrap();
    let protected_pid = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| {
            p.layer_order.iter().any(|lid| {
                store
                    .document_store
                    .draft
                    .document
                    .is_protected_oai_layer(lid)
            })
        })
        .map(|(pid, _)| pid.clone());
    assert!(
        protected_pid.is_some(),
        "default starter document must include a protected OAI profile for verification"
    );
    if let Some(pid) = protected_pid {
        store.select_and_activate_profile(&pid).unwrap();
        assert_eq!(
            store.preview_v070_session_sa_rgb_target(),
            DesiredTarget::UrgentClear(UrgentClearReason::ProtectedLayer)
        );
    }
}
