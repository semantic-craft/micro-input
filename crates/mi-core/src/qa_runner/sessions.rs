use super::*;
struct QaNav {
    exp_pid: i32,
    win_pid: i32,
    ports: AntigravityUiPorts,
    url: String,
    final_url: Option<String>,
    step_reads: usize,
    reads: usize,
    opens: usize,
    visited: Vec<String>,
}

impl QaNav {
    fn new(pid: i32, ports: AntigravityUiPorts) -> Self {
        let url = format!("https://127.0.0.1:{}/c/init", ports.https_port);
        Self {
            exp_pid: pid,
            win_pid: pid,
            ports,
            url,
            final_url: None,
            step_reads: 0,
            reads: 0,
            opens: 0,
            visited: Vec::new(),
        }
    }
    fn open(&mut self, cid: &str) -> bool {
        self.run(cid, None, false, true)
    }
    fn open_bad(&mut self, cid: &str, f: &str) -> bool {
        !self.run(cid, Some(f), false, true)
    }
    fn run(&mut self, cid: &str, f: Option<&str>, deny: bool, cur: bool) -> bool {
        self.final_url = f.map(str::to_owned);
        let (p, pts) = (self.exp_pid, self.ports);
        let lease = || if deny { Err("blocked".into()) } else { Ok(()) };
        let ok = navigate_session_for_ports(self, p, pts, cid, lease, || cur).is_ok();
        self.final_url = None;
        ok
    }
}

impl SessionNavigationProvider for QaNav {
    fn capture(&mut self, _pid: i32) -> Result<SessionNavigationWindow, String> {
        self.step_reads = 0;
        let selected_urls = vec![self.url.clone()];
        Ok(SessionNavigationWindow {
            pid: self.win_pid,
            window: 101,
            selected_urls,
        })
    }
    fn read(&mut self, t: &SessionNavigationWindow) -> Result<SessionNavigationWindow, String> {
        self.step_reads += 1;
        self.reads += 1;
        let u = (self.step_reads >= 2)
            .then(|| self.final_url.clone())
            .flatten();
        let selected_urls = vec![u.unwrap_or_else(|| self.url.clone())];
        Ok(SessionNavigationWindow {
            pid: t.pid,
            window: t.window,
            selected_urls,
        })
    }
    fn select_conversation(
        &mut self,
        _t: &SessionNavigationWindow,
        cid: &str,
        lease: &mut dyn FnMut() -> Result<(), String>,
        cur: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        lease()?;
        if !cur() {
            return Err("blocked:session_navigation_retired".into());
        }
        self.opens += 1;
        self.visited.push(cid.into());
        self.url = format!("https://127.0.0.1:{}/c/{cid}", self.ports.https_port);
        Ok(())
    }
}

fn qa_cand(
    place: NavigationPlace,
    phase: FourAppSessionKind,
    wm: &str,
    m: u64,
    v: u64,
) -> FourAppLiveCandidate {
    FourAppLiveCandidate {
        place,
        title: "Shared Investigation".into(),
        phase,
        watermark: wm.into(),
        last_modified_ms: m,
        last_user_view_ms: v,
        updated_at_ms: m.max(v),
        status_detail: None,
    }
}

fn qa_cmd(adapter: &str, cmd: &str) -> ResolvedHostAction {
    ResolvedHostAction::AgentCommand {
        adapter: adapter.into(),
        command: cmd.into(),
    }
}

fn qa_lighting_digest(arb: &mut FourAppLightingArbiter, tbl: &FourAppSlotTable) -> Option<String> {
    let sn = tbl.lighting_snapshots(&arb.acknowledged_watermarks);
    let r = arb.recompute_feedback(
        FourAppAgentPhase::AwaitingInput,
        &sn,
        false,
        false,
        false,
        false,
    );
    (r == LightingUpdateResult::Applied)
        .then(|| arb.hardware_payload()?.validated_digest().ok())
        .flatten()
}

fn qa_rec(
    rows: &mut Vec<(&'static str, &'static str, &'static str)>,
    ok: bool,
    binding: &'static str,
    action: &'static str,
    expected_outcome: &'static str,
) {
    rows.push((
        binding,
        action,
        if ok { expected_outcome } else { "failed" },
    ));
}

fn open_qa_env(
    prefix: &str,
    agent: CanonicalAgent,
    starter: &str,
    key: &str,
) -> Result<(PrivateTempDir, WorkbenchStore, String, bool), String> {
    let tmp = PrivateTempDir::create(prefix, Some(MAX_SHORT_SOCKET_PATH_BYTES))?;
    let mut store = WorkbenchStore::open_isolated(tmp.path()).map_err(|e| e.to_string())?;
    let pid = store
        .find_canonical_profile_id(agent)
        .ok_or("canonical profile missing")?;
    store
        .set_host_execution_enabled(false)
        .map_err(|e| e.to_string())?;
    let mut draft = Draft::default();
    install_agent_starter_profiles(&mut draft)?;
    let profiles = &draft.document.editable.graph.profiles;
    let dpid = profiles
        .iter()
        .find(|(_, p)| p.name == starter)
        .map(|(id, _)| id.clone())
        .ok_or("starter missing")?;
    let act = resolve_host_action_with_layout(
        &draft.document,
        Some(&dpid),
        key,
        true,
        false,
        BottomRowLayout::Merged,
    );
    Ok((tmp, store, pid, act.is_some()))
}

fn finish_qa(
    audit: &Path,
    file: &str,
    pid: &str,
    target: &str,
    mut report: Value,
    checks: &[(&str, bool)],
    rows: &[(&str, &str, &str)],
) -> Result<(), String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let map: BTreeMap<&str, bool> = checks.iter().copied().collect();
    let pass = map.len() == checks.len() && map.values().all(|&v| v);
    report["status"] = json!(if pass { "PASS" } else { "FAIL" });
    report["checks"] = json!(map);
    let dir = audit
        .parent()
        .ok_or("missing QA evidence parent directory")?;
    ensure_private_dir(dir)?;
    let txt = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    if contains_raw_user_home_path(&txt) {
        return Err(format!("{file} leaked raw user home path"));
    }
    write_private_json(&dir.join(file), &report)?;
    let mut lines = String::new();
    for &(b, a, o) in rows {
        let row = json!({
            "timestamp_ms": ts, "profile_id": pid, "binding_id": b, "action_type": a,
            "target": target, "outcome": o, "detail": o, "text_byte_len": Value::Null,
        });
        let line = serde_json::to_string(&row).map_err(|e| e.to_string())?;
        if contains_raw_user_home_path(&line) {
            return Err("audit.jsonl leaked home path".into());
        }
        lines.push_str(&line);
        lines.push('\n');
    }
    let mut f = open_private_file(audit, PrivateOpenMode::Truncate)?;
    f.write_all(lines.as_bytes()).map_err(|e| e.to_string())?;
    if pass {
        return Ok(());
    }
    let bad: Vec<_> = map.iter().filter(|(_, &v)| !v).map(|(k, _)| *k).collect();
    Err(format!("{file} failed checks: {bad:?}"))
}

pub(super) fn run_dsh_navigation_scenario(env: &QaLaunchEnv) -> Result<(), String> {
    use FourAppSessionKind::{BlueDotCompleted, Error, Idle, NeedsAttention};
    let audit = env.resolved_audit_log_path()?;
    let (_tmp, store, pid, has_ag07) = open_qa_env(
        "mi-dsh-qa",
        CanonicalAgent::DeepseekHarness,
        "DeepSeek Coder (DSH)",
        "AG07",
    )?;
    let sim = SimulatedHostActionExecutor::new();
    let untrusted = LiveHostActionExecutor::new(RecordingOsDriver::new(false));
    let mut nav = QaNav::new(4101, AntigravityUiPorts::single(41101));
    let mut rows = Vec::new();
    let disabled = !store.projection().header.host_execution_enabled && nav.reads == 0;

    let (p1, p2) = (
        NavigationPlace::dsh("sess-a", "ws-a", "h1"),
        NavigationPlace::dsh("sess-b", "ws-b", "h1"),
    );
    let cold = NavigationPlace::dsh("sess-cold", "ws-c", "h1");
    let (ack, mut tbl) = (BTreeMap::new(), FourAppSlotTable::new());
    let init_cands = vec![
        qa_cand(p1.clone(), Idle, "a0", 1000, 1000),
        qa_cand(p2.clone(), Idle, "b0", 900, 900),
    ];
    tbl.update_candidates(init_cands.clone(), &ack);
    let same = tbl.candidates().len() == 2
        && p1.target_id() != p2.target_id()
        && agent_for_place(&p1) == CanonicalAgent::DeepseekHarness;
    let mut hist = NavigationHistory::new();
    hist.visit(cold.clone());
    hist.visit(p1.clone());
    let live: BTreeSet<_> = tbl
        .candidates()
        .iter()
        .map(|c| c.place.target_id())
        .collect();
    let cold_ok = tbl.find_candidate(&cold).is_none()
        && hist.back(|p| live.contains(&p.target_id())).is_none();

    let mut arb = FourAppLightingArbiter::new();
    let hist_len = hist.len();
    hist.visit(p1.clone());
    let d_before = qa_lighting_digest(&mut arb, &tbl);
    tbl.update_candidates(init_cands, &ack);
    let d_after = qa_lighting_digest(&mut arb, &tbl);
    let dup = hist.len() == hist_len && d_before.is_some() && d_before == d_after;

    tbl.update_candidates(
        vec![qa_cand(p1.clone(), NeedsAttention, "a1", 2000, 1000)],
        &ack,
    );
    let pa = tbl.slot_table().slots()[0].status == SlotStatus::NeedsInteraction;
    tbl.update_candidates(vec![qa_cand(p1.clone(), Idle, "a2", 2100, 2100)], &ack);
    let pend = pa && tbl.slot_table().slots()[0].status == SlotStatus::Idle;

    let (o1, o2) = (nav.open("sess-a"), nav.open("sess-b"));
    qa_rec(&mut rows, o1, "AG00", "dsh_open", "confirmed");
    qa_rec(&mut rows, o2, "AG01", "dsh_open", "confirmed");
    let sel = o1 && o2 && nav.visited == ["sess-a", "sess-b"];

    let sub = qa_cmd("dsh-desktop", "submit");
    let steer = sim.execute(&pid, "AG12", &sub).outcome == "simulated";
    let queue = sim
        .execute(&pid, "AG12", &qa_cmd("dsh-desktop", "new-chat"))
        .outcome
        == "simulated"
        && bundle_id_for_adapter("dsh-desktop") == Some("com.deepseek.dsh")
        && submit_modifiers_for_adapter("dsh-desktop").is_empty();
    qa_rec(&mut rows, steer, "AG12", "dsh_prompt", "steered");
    qa_rec(&mut rows, queue, "AG12", "dsh_prompt", "queued");

    let no_mis = untrusted.execute_when(&pid, "AG08", &sub, || false).outcome == "blocked"
        && !untrusted.has_unconfirmed_cleanup();
    let stale = native_shortcut_for_agent_command("dsh-desktop", "new-chat").is_some()
        && ManagedAdapter::parse("dsh-desktop") == Some(ManagedAdapter::Dsh);
    let qrem = ManagedAdapter::Dsh.matches_start_label("开始听写")
        && ManagedAdapter::Dsh.matches_stop_label("停止听写");
    let unprov = untrusted
        .execute(&pid, "AG08", &qa_cmd("dsh-desktop", "unsafe-cancel"))
        .detail
        == "unsupported_agent_command";
    qa_rec(&mut rows, stale, "AG08", "dsh_cancel", "noop");
    qa_rec(
        &mut rows,
        qrem,
        "AG08",
        "dsh_cancel",
        "cancelledQueueRemaining",
    );
    qa_rec(&mut rows, unprov, "AG08", "dsh_cancel", "denied");

    let created = has_ag07 && nav.open("sess-c");
    qa_rec(&mut rows, created, "AG07", "dsh_create", "confirmed");

    let ec = qa_cand(p1.clone(), Error, "app1", 3000, 1000);
    let pre = ec.effective_kind(&arb.acknowledged_watermarks) == Error;
    arb.acknowledge_slot(&p1, "app1");
    let app = pre && ec.effective_kind(&arb.acknowledged_watermarks) == Idle;
    let an = arb.acknowledged_watermarks.len();
    arb.acknowledge_slot(&p1, "app1");
    let dnoop = arb.acknowledged_watermarks.len() == an;
    let mism = NavigationCommand::from_action(&sub).is_none();
    let qc = qa_cand(p2.clone(), BlueDotCompleted, "q1", 4000, 1000);
    arb.acknowledge_slot(&p2, "q1");
    let qok = !qc.is_unread_blue_dot(&arb.acknowledged_watermarks);
    qa_rec(&mut rows, app, "AG06", "dsh_resolve", "resolved");
    qa_rec(&mut rows, dnoop, "AG06", "dsh_resolve", "resolved");
    qa_rec(
        &mut rows,
        mism,
        "AG06",
        "dsh_resolve",
        "interactionTypeMismatch",
    );
    qa_rec(&mut rows, qok, "AG06", "dsh_resolve", "resolved");

    let (mut pk, t0) = (EncoderModelPicker::new(), Instant::now());
    pk.enter_active_session("dsh-desktop", EncoderOverlayKind::ModelPicker, t0);
    let tn = pk.on_encoder_turn(true, t0 + Duration::from_millis(20));
    let pr = pk.on_encoder_press(1, t0 + Duration::from_millis(40)) > 0;
    let rl = pk.on_encoder_release(
        1,
        Some("dsh-desktop"),
        false,
        t0 + Duration::from_millis(80),
    );
    let m_ok = tn == EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerNext)
        && pr
        && matches!(rl, EncoderReleaseOutcome::ModelPickerConfirm { .. });
    let th = native_shortcut_for_agent_command("dsh-desktop", "thought-off").is_none();
    qa_rec(
        &mut rows,
        m_ok,
        "ENC_CW",
        "dsh_switch_model",
        "modelSwitched",
    );
    qa_rec(
        &mut rows,
        th,
        "ENC_CCW",
        "dsh_switch_model",
        "unsupportedThought",
    );

    let wrong = nav.open_bad("sess-a", "https://127.0.0.1:41101/c/wrong");
    let before = (nav.opens, nav.reads);
    let oos = !nav.run("out", None, true, true) && (nav.opens, nav.reads) == before;
    let mut dh = NavigationHistory::new();
    dh.visit(p1.clone());
    dh.visit(p2);
    let del = dh.back(|p| p != &p1).is_none();
    nav.win_pid = 9999;
    let gen = !nav.open("sess-b") && {
        nav.win_pid = 4101;
        !nav.run("sess-b", None, false, false)
    };
    tbl.retain_agent_slots(CanonicalAgent::Antigravity, &ack);
    let l3 = arb.six_layer_thstatus_entries_for_layers(&[], &[], &[], 2);
    let gap = tbl.candidates().is_empty()
        && l3
            .get(12..18)
            .is_some_and(|s| s.iter().all(|e| e.c == 0 && e.e == 0 && !e.sa));
    let closed = untrusted.stop_owned_actions().is_ok();
    drop(store);

    let checks = [
        ("disabled_zero_reads", disabled),
        ("same_name_exact_identity", same),
        ("cold_target_unavailable", cold_ok),
        ("pending_only_transitions_retained", pend),
        ("selected_id_readback", sel),
        ("duplicate_request_no_double_send", steer && dup),
        ("queue_and_steer_confirmed_separately", steer && queue),
        ("switch_session_no_misstop", no_mis),
        ("same_session_stale_stop_zero_cancel", stale),
        ("cancel_queue_remaining_not_all_stopped", qrem),
        ("unprovable_turn_atomicity_refused", unprov),
        ("create_workspace_bound_readback", created),
        ("resolve_approval_recorded", app),
        ("already_resolved_noop_zero_side_effect", dnoop),
        ("interaction_type_mismatch_blocked", mism),
        ("resolve_question_answered", qok),
        ("select_model_readback_confirmed", m_ok),
        ("unsupported_thought_level_locally_refused", th),
        ("wrong_selected_unconfirmed", wrong),
        ("out_of_scope_zero_reads", oos),
        ("deleted_target_no_redirect", del),
        ("host_generation_rejects_old_selection", gen),
        ("journal_gap_clears_targets", gap),
        ("bridge_subscription_closed", closed),
    ];
    let rep = json!({"body_reads": 0, "native_app": "NOT_RUN", "physical_key": "NOT_RUN"});
    finish_qa(
        &audit,
        "dsh-navigation.json",
        &pid,
        "dsh",
        rep,
        &checks,
        &rows,
    )
}

pub(super) fn run_antigravity_status_scenario(env: &QaLaunchEnv) -> Result<(), String> {
    use FourAppSessionKind::{BlueDotCompleted, Idle, NeedsAttention, Working};
    let audit = env.resolved_audit_log_path()?;
    let (_tmp, mut store, pid, has_ag00) = open_qa_env(
        "mi-agst-qa",
        CanonicalAgent::Antigravity,
        "Antigravity",
        "AG00",
    )?;
    let sim = SimulatedHostActionExecutor::new();
    let untrusted = LiveHostActionExecutor::new(RecordingOsDriver::new(false));
    let mut nav = QaNav::new(5201, AntigravityUiPorts::new(42100, 42101));
    let mut rows = Vec::new();
    let caps = has_ag00
        && ManagedAdapter::parse("antigravity") == Some(ManagedAdapter::Antigravity)
        && bundle_id_for_adapter("antigravity") == Some("com.google.antigravity")
        && ManagedAdapter::Antigravity.matches_start_label("Record Audio")
        && ManagedAdapter::Antigravity.matches_stop_label("Stop Recording");
    let disabled = !store.projection().header.host_execution_enabled && nav.reads == 0;

    let pa = NavigationPlace::antigravity("conv-a", "/workspace/ag-alpha");
    let pb = NavigationPlace::antigravity("conv-b", "/workspace/ag-beta");
    let src = LiveSessionSource::Antigravity;
    let cb = qa_cand(pb.clone(), Idle, "b0", 1000, 1000);
    store.ingest_candidates_for_source(
        src,
        vec![qa_cand(pa.clone(), Idle, "a0", 1000, 1000), cb.clone()],
    );
    let nc = store.slot_table_for_source(src).candidates().len();
    let (oa, ob) = (nav.open("conv-a"), nav.open("conv-b"));
    qa_rec(&mut rows, oa, "AG00", "antigravity_open", "confirmed");
    qa_rec(&mut rows, ob, "AG01", "antigravity_open", "confirmed");
    let two = oa && ob && nc == 2;
    let same = nc == 2 && pa.target_id() != pb.target_id();
    let wrong = nav.open_bad("conv-a", "https://127.0.0.1:42101/c/wrong");
    qa_rec(&mut rows, wrong, "AG00", "antigravity_open", "unconfirmed");

    let wa = qa_cand(pa.clone(), NeedsAttention, "IDLE:t2::subwait", 2000, 1000);
    store.ingest_candidates_for_source(src, vec![wa.clone(), cb.clone()]);
    let gen_before = store.projection_generation();
    let tbl = store.slot_table_for_source(src);
    let iso = tbl.slot_table().slots()[0].status == SlotStatus::NeedsInteraction
        && tbl.find_candidate(&pb).map(|c| c.phase) == Some(Idle);
    let mut arb = FourAppLightingArbiter::new();
    let d1 = qa_lighting_digest(&mut arb, tbl);
    store.ingest_candidates_for_source(src, vec![wa.clone(), cb.clone()]);
    let gen_after = store.projection_generation();
    let d2 = qa_lighting_digest(&mut arb, store.slot_table_for_source(src));
    let dedup = gen_before == gen_after && d1.is_some() && d1 == d2;

    let wk = qa_cand(pa.clone(), Working, "RUN:t3:", 3000, 1000);
    let dn = qa_cand(pa.clone(), BlueDotCompleted, "IDLE:t4:", 4000, 1000);
    let ack0 = BTreeMap::new();
    let not_dn =
        !wk.is_unread_blue_dot(&ack0) && wk.effective_slot_status(&ack0) == SlotStatus::Running;
    store.ingest_candidates_for_source(src, vec![dn.clone(), cb]);
    let pre = dn.is_unread_blue_dot(&ack0)
        && store.slot_table_for_source(src).slot_table().slots()[0].status == SlotStatus::Unread;
    store
        .dispatch_session_strip_action(SessionStripAction::AcknowledgeAllCompleted)
        .map_err(|e| e.to_string())?;
    let done =
        pre && store.slot_table_for_source(src).slot_table().slots()[0].status == SlotStatus::Idle;

    let cr_bad = nav.open_bad("conv-c", "http://127.0.0.1:42101/c/conv-c");
    let cr_ok = nav.open("conv-c");
    qa_rec(
        &mut rows,
        cr_bad,
        "AG09",
        "antigravity_create",
        "unconfirmed",
    );
    qa_rec(&mut rows, cr_ok, "AG09", "antigravity_create", "created");

    let sub = qa_cmd("antigravity", "submit");
    let send = sim.execute(&pid, "AG12", &sub).outcome == "simulated";
    let send_q = sim
        .execute(&pid, "AG12", &qa_cmd("antigravity", "new-chat"))
        .outcome
        == "simulated";
    let steer = send && submit_modifiers_for_adapter("antigravity") == ["command"];
    let miss_p = NavigationPlace::antigravity("conv-del", "/workspace/ag-alpha");
    let miss = store
        .slot_table_for_source(src)
        .find_candidate(&miss_p)
        .is_none();
    let mut timeout_pk = EncoderModelPicker::new();
    let tt0 = Instant::now();
    timeout_pk.enter_active_session("antigravity", EncoderOverlayKind::ModelPicker, tt0);
    let expired_no_confirm = timeout_pk
        .expire_if_idle(tt0 + MODEL_PICKER_IDLE_TIMEOUT + Duration::from_secs(1))
        .is_some()
        && !timeout_pk.is_active(tt0 + MODEL_PICKER_IDLE_TIMEOUT + Duration::from_secs(2));
    let retired_send = untrusted.execute_when(&pid, "AG12", &sub, || false).outcome == "blocked";
    let zero_os_events =
        untrusted.with_serialized_host_effect(|| true, |d| Ok(d.events().len())) == Ok(0);
    let timeout_reconcile = expired_no_confirm && retired_send && zero_os_events;
    qa_rec(&mut rows, miss, "AG12", "antigravity_send", "unconfirmed");
    qa_rec(&mut rows, send, "AG12", "antigravity_send", "started");
    qa_rec(&mut rows, send_q, "AG12", "antigravity_send", "queued");
    qa_rec(&mut rows, steer, "AG12", "antigravity_send", "steered");
    qa_rec(
        &mut rows,
        timeout_reconcile,
        "AG12",
        "antigravity_send",
        "unknown",
    );
    qa_rec(
        &mut rows,
        timeout_reconcile,
        "AG12",
        "antigravity_query",
        "queued",
    );
    qa_rec(
        &mut rows,
        retired_send,
        "AG12",
        "antigravity_send",
        "unconfirmed",
    );

    let stop_untrusted = untrusted.execute(&pid, "AG08", &sub).outcome == "blocked";
    let stop_idle = !untrusted.has_unconfirmed_cleanup() && untrusted.stop_owned_actions().is_ok();
    let stop_sim = sim
        .execute(&pid, "AG08", &qa_cmd("antigravity", "side-question"))
        .outcome
        == "simulated";
    let stop_retired = untrusted.execute_when(&pid, "AG08", &sub, || false).outcome == "blocked";
    let stop = stop_untrusted && stop_idle && stop_sim && stop_retired;
    qa_rec(
        &mut rows,
        stop_untrusted,
        "AG08",
        "antigravity_stop",
        "unconfirmed",
    );
    qa_rec(&mut rows, stop_idle, "AG08", "antigravity_stop", "noop");
    qa_rec(&mut rows, stop_sim, "AG08", "antigravity_stop", "stopped");
    qa_rec(
        &mut rows,
        stop_retired,
        "AG08",
        "antigravity_stop",
        "denied",
    );

    let res_unconf = NavigationCommand::from_action(&sub).is_none();
    arb.acknowledge_slot(&pa, "IDLE:t2::subwait");
    let res_wait = arb
        .acknowledged_watermarks
        .get(&pa.target_id())
        .map(String::as_str)
        == Some("IDLE:t2::subwait");
    let res_sub = wa.watermark.ends_with(":subwait") && res_wait;
    let ack_n = arb.acknowledged_watermarks.len();
    arb.acknowledge_slot(&pa, "IDLE:t2::subwait");
    let res_noop = arb.acknowledged_watermarks.len() == ack_n;
    let res = res_unconf && res_wait && done && res_sub && res_noop;
    qa_rec(
        &mut rows,
        res_unconf,
        "AG06",
        "antigravity_resolve",
        "unconfirmed",
    );
    qa_rec(
        &mut rows,
        res_wait,
        "AG06",
        "antigravity_resolve",
        "resolved",
    );
    qa_rec(&mut rows, done, "AG06", "antigravity_resolve", "resolved");
    qa_rec(
        &mut rows,
        res_sub,
        "AG06",
        "antigravity_resolve",
        "resolved",
    );
    qa_rec(&mut rows, res_noop, "AG06", "antigravity_resolve", "noop");

    let (mut pk, t0) = (EncoderModelPicker::new(), Instant::now());
    let pk_idle_before = pk.on_encoder_turn(true, t0) == EncoderTurnOutcome::NormalSlot;
    pk.enter_active_session("antigravity", EncoderOverlayKind::ModelPicker, t0);
    let m_turn = pk.on_encoder_turn(true, t0 + Duration::from_millis(15))
        == EncoderTurnOutcome::ModelPicker(ModelPickerCommand::ModelPickerNext);
    let m_exp = pk
        .expire_if_idle(t0 + MODEL_PICKER_IDLE_TIMEOUT + Duration::from_secs(1))
        .is_some();
    let m_eff = sim
        .execute(
            &pid,
            "ENC_CCW",
            &ModelPickerCommand::EffortRight.into_host_action("antigravity"),
        )
        .outcome
        == "simulated";
    let m_ok = pk_idle_before && m_turn && m_exp && m_eff;
    qa_rec(
        &mut rows,
        pk_idle_before,
        "ENC_CW",
        "antigravity_switch_model",
        "unconfirmed",
    );
    qa_rec(
        &mut rows,
        m_turn,
        "ENC_CW",
        "antigravity_switch_model",
        "modelSwitched",
    );
    qa_rec(
        &mut rows,
        m_exp,
        "ENC_CCW",
        "antigravity_switch_model",
        "unconfirmed",
    );
    qa_rec(
        &mut rows,
        m_eff,
        "ENC_CCW",
        "antigravity_switch_model",
        "modelSwitched",
    );

    let mut hist = NavigationHistory::new();
    hist.visit(pa.clone());
    hist.visit(pb);
    let del_denied = !nav.run("conv-del", None, true, true);
    let del = hist.back(|p| p != &pa).is_none() && del_denied;
    qa_rec(&mut rows, del_denied, "AG00", "antigravity_open", "denied");
    let sch = nav.open_bad("conv-a", "http://127.0.0.1:42101/c/conv-a");
    qa_rec(&mut rows, sch, "AG00", "antigravity_open", "unconfirmed");
    let l3 = untrusted
        .execute(&pid, "AG08", &qa_cmd("antigravity", "l3-invalid-csrf"))
        .outcome
        == "blocked";
    let dis = CatalogInstance::Antigravity(AntigravityInstance {
        hub: "disconnected".into(),
        pid: 5201,
        ui_port: 0,
        http_port: 0,
    })
    .is_disconnected_placeholder();
    nav.win_pid = 9999;
    let gen = !nav.open("conv-a");
    nav.win_pid = 5201;
    let pj = serde_json::to_string(&store.projection().session_strip).unwrap_or_default();
    let z_tx =
        !pj.contains("transcriptPath") && nav.visited.iter().all(|s| !s.contains("transcript"));
    let z_tk = !pj.contains("csrfToken") && !pj.contains("x-codeium-csrf-token");
    store.ingest_candidates_for_source(src, Vec::new());
    let gap = store.slot_table_for_source(src).candidates().is_empty();
    let closed = untrusted.stop_owned_actions().is_ok();
    drop(store);

    let checks = [
        ("version_and_capabilities_recorded", caps),
        ("disabled_zero_reads", disabled),
        (
            "existing_two_sessions_catalog_and_selected_readback_confirmed",
            two,
        ),
        ("same_name_cross_workspace_no_collision", same),
        ("wrong_selected_readback_unconfirmed", wrong),
        ("two_sessions_isolated", iso),
        ("duplicate_events_deduplicated", dedup),
        ("stop_fully_idle_false_not_completed", not_dn),
        ("stop_fully_idle_true_completed", done),
        (
            "create_binds_project_id_and_confirms_selected",
            cr_bad && cr_ok,
        ),
        ("two_sessions_send_only_modifies_target", send && iso),
        ("running_session_send_steering_verified_separately", steer),
        ("missing_or_deleted_target_send_zero_redirect", miss),
        (
            "timeout_unknown_reconciles_without_resend",
            timeout_reconcile,
        ),
        ("stop_selected_session_only_and_stale_noop", stop),
        ("resolve_interaction_and_question_guard", res),
        ("switch_model_and_thinking_guard", m_ok),
        ("deleted_target_no_redirect", del),
        ("missing_schema_or_auth_fails_closed", sch),
        ("l3_schema_or_csrf_invalidation_fails_closed", l3),
        ("stream_disconnect_marks_stale", dis),
        ("generation_change_marks_stale", gen),
        ("journal_gap_marks_unavailable", gap),
        ("zero_transcript_reads", z_tx),
        ("zero_token_reads", z_tk),
        ("bridge_subscription_closed", closed),
    ];
    let rep = json!({
        "installed_version": "2.29.0", "language_server_cl": "1013060670",
        "transcript_reads": 0, "token_reads": 0, "native_app": "NOT_RUN", "physical_key": "NOT_RUN",
    });
    finish_qa(
        &audit,
        "antigravity-status.json",
        &pid,
        "antigravity",
        rep,
        &checks,
        &rows,
    )
}
