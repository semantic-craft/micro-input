use mi_core::encoder_model_picker::{
    commit_local_model_host_action, EncoderModelPicker, EncoderReleaseOutcome, EncoderTurnOutcome,
    ModelCatalogCache, ModelCatalogItem, ModelDispatchCapability, ENCODER_HOLD_THRESHOLD,
    LOCAL_MODEL_HUD_IDLE_TIMEOUT, MAX_MODELS_CACHE_BYTES,
};
use mi_core::overlay::{
    ActiveHudContent, HostOverlayAction, ModelEffortHudProjection, ModelHudRow,
};
use mi_core::{CanonicalAgent, WorkbenchCommand, WorkbenchStore};
use mi_macos::executor::{apply_model_via_ax_fallback, AxModelFallbackRequest, RecordingOsDriver};
use mi_macos::managed_controls::{ManagedControl, ManagedWindow, ManagedWindowIdentity};
use mi_macos::{
    CaptureScope, DialScrollRequest, LiveHostActionExecutor, ManagedAxProvider,
    WindowActivationPolicy,
};
use mi_model::host_router::ResolvedHostAction;
use mi_session::{InputEvent, InputEventKind};
use std::collections::VecDeque;
use std::fs;
use std::time::{Duration, Instant};

fn mk_input_event(seq: u64, binding: &str, kind: InputEventKind) -> InputEvent {
    InputEvent {
        session_id: 1,
        board_layer: None,
        sequence: seq,
        ingress_sequence: seq,
        radial_center: None,
        radial_position: None,
        timestamp_ms: seq,
        kind,
        logical_switch: None,
        binding_id: Some(binding.into()),
        physical_control: None,
        keycap_group: None,
        action_role: None,
        lost_count: 0,
        action_eligible: true,
    }
}

#[test]
fn idle_turn_opens_local_hud_zero_remote_dispatches_and_commits_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open store");
    store.set_host_execution_enabled(true).unwrap();
    let ag_id = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    store.select_and_activate_profile(&ag_id).unwrap();

    // Verify HotSlice overlay updates live even with the main workbench window closed.
    store.set_workbench_window_visible(false);
    let gen_before = store.projection_generation();
    let receipts_before = store.dispatched_receipts().len();
    let t0 = Instant::now();

    // Detent 1 CW opens LocalHudOpen immediately with 0 remote dispatches.
    assert!(store
        .consume_physical_input_event(mk_input_event(1, "AG14", InputEventKind::Pressed), t0)
        .is_none());
    assert_eq!(store.dispatched_receipts().len(), receipts_before);
    assert!(store.projection_generation() > gen_before);
    let ActiveHudContent::ModelEffortPicker(ref hud1) = store.projection().overlay.content else {
        panic!("expected ModelEffortPicker overlay after detent 1");
    };
    assert_eq!(hud1.agent_id, "antigravity");
    assert_eq!(hud1.selected_model_index, 1);
    assert!(hud1.is_ax_fallback);

    // Browse multiple detents CW/CCW: still 0 remote dispatches, clamped cleanly.
    for seq in 2..=6 {
        assert!(store
            .consume_physical_input_event(
                mk_input_event(seq, "AG14", InputEventKind::Pressed),
                t0 + Duration::from_millis(seq * 15),
            )
            .is_none());
    }
    assert_eq!(store.dispatched_receipts().len(), receipts_before);
    let ActiveHudContent::ModelEffortPicker(ref hud_clamped) = store.projection().overlay.content
    else {
        panic!("expected ModelEffortPicker overlay during browsing");
    };
    assert_eq!(
        hud_clamped.selected_model_index,
        hud_clamped.models.len() - 1
    );

    // Step back CCW once.
    assert!(store
        .consume_physical_input_event(
            mk_input_event(7, "AG13", InputEventKind::Pressed),
            t0 + Duration::from_millis(120),
        )
        .is_none());
    assert_eq!(store.dispatched_receipts().len(), receipts_before);
    let expected_model = store
        .encoder_model_picker
        .local_hud_state()
        .unwrap()
        .selected_model()
        .unwrap()
        .id
        .clone();
    let expected_effort = store
        .encoder_model_picker
        .local_hud_state()
        .unwrap()
        .selected_effort()
        .unwrap()
        .to_string();

    // Short ENC_CLK press+release closes HUD immediately and emits 1 single atomic commit.
    assert!(store
        .consume_physical_input_event(
            mk_input_event(8, "ENC_CLK", InputEventKind::Pressed),
            t0 + Duration::from_millis(150),
        )
        .is_none());
    let commit = store
        .consume_physical_input_event(
            mk_input_event(9, "ENC_CLK", InputEventKind::Released),
            t0 + Duration::from_millis(200),
        )
        .expect("short ENC_CLK release commits atomically");
    assert_eq!(
        commit.detail,
        format!("antigravity/model-apply-ax:{expected_model}:{expected_effort}")
    );
    assert_eq!(store.dispatched_receipts().len(), receipts_before + 1);
    assert!(store.encoder_model_picker.local_hud_state().is_none());
    assert_eq!(store.projection().overlay.content, ActiveHudContent::Hidden);
}

#[test]
fn direct_rpc_capability_emits_structured_rpc_commit_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open store");
    store.set_host_execution_enabled(true).unwrap();
    let codex_id = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();
    store.select_and_activate_profile(&codex_id).unwrap();
    {
        let mut catalog = store.model_catalog.write().unwrap();
        catalog.set_dispatch_capability("codex", ModelDispatchCapability::DirectRpc);
    }

    let t0 = Instant::now();
    assert!(store
        .consume_physical_input_event(mk_input_event(1, "AG14", InputEventKind::Pressed), t0)
        .is_none());
    let ActiveHudContent::ModelEffortPicker(ref hud) = store.projection().overlay.content else {
        panic!("expected ModelEffortPicker overlay");
    };
    assert!(!hud.is_ax_fallback);
    assert_eq!(hud.agent_id, "codex");

    assert!(store
        .consume_physical_input_event(
            mk_input_event(2, "ENC_CLK", InputEventKind::Pressed),
            t0 + Duration::from_millis(30),
        )
        .is_none());
    let commit = store
        .consume_physical_input_event(
            mk_input_event(3, "ENC_CLK", InputEventKind::Released),
            t0 + Duration::from_millis(70),
        )
        .expect("DirectRpc commit receipt");
    assert_eq!(commit.detail, "codex/model-apply-rpc:gpt-5.4-mini:medium");
}

#[test]
fn chord_press_turn_at_1ms_emits_fast_scroll_zero_penalty_and_short_tap_has_zero_wait() {
    let mut picker = EncoderModelPicker::new();
    let t0 = Instant::now();

    // Case 1: Idle + ENC_CLK Down -> ENC_CW at 1ms -> FastScroll immediately, hold disarmed.
    let gen = picker.on_encoder_press(1, t0);
    assert_eq!(
        picker.on_encoder_turn(true, t0 + Duration::from_millis(1)),
        EncoderTurnOutcome::FastScroll { clockwise: true }
    );
    assert!(picker.turned_while_pressed());
    assert!(picker.next_deadline().is_none());
    // 350ms timer is disarmed and ignored.
    assert_eq!(
        picker.on_hold_timer(gen, Some("codex"), true, t0 + ENCODER_HOLD_THRESHOLD),
        mi_core::encoder_model_picker::EncoderHoldTimerOutcome::Ignored
    );
    // Release is Consumed (no accidental tap or hold).
    assert_eq!(
        picker.on_encoder_release(1, Some("codex"), true, t0 + Duration::from_millis(400)),
        EncoderReleaseOutcome::Consumed
    );

    // Case 2: Idle + ENC_CLK Down -> Up at 5ms (0 detents) -> ShortPress with 0ms wait.
    let t1 = t0 + Duration::from_secs(1);
    picker.on_encoder_press(2, t1);
    assert_eq!(
        picker.on_encoder_release(2, Some("codex"), true, t1 + Duration::from_millis(5)),
        EncoderReleaseOutcome::ShortPress
    );
}

#[test]
fn local_hud_press_turn_chord_and_joystick_cycle_effort_without_confirming() {
    let mut picker = EncoderModelPicker::new();
    let catalog = ModelCatalogCache::with_defaults();
    let t0 = Instant::now();

    // Open LocalHudOpen on detent 1 CW for codex (models: gpt-5.4, gpt-5.4-mini, ...).
    assert_eq!(
        picker.on_encoder_turn_with_catalog(true, "codex", true, &catalog, t0),
        EncoderTurnOutcome::LocalHudUpdated
    );
    let initial_effort = picker.local_hud_state().unwrap().selected_effort_index;

    // Press ENC_CLK + turn CW at 1ms -> cycles effort locally, release is Consumed (HUD stays open!).
    picker.on_encoder_press(10, t0 + Duration::from_millis(10));
    assert_eq!(
        picker.on_encoder_turn(true, t0 + Duration::from_millis(11)),
        EncoderTurnOutcome::LocalHudUpdated
    );
    assert!(picker.turned_while_pressed());
    assert_eq!(
        picker.local_hud_state().unwrap().selected_effort_index,
        initial_effort + 1
    );
    assert_eq!(
        picker.on_encoder_release(10, Some("codex"), true, t0 + Duration::from_millis(40)),
        EncoderReleaseOutcome::Consumed
    );
    assert!(picker.local_hud_state().is_some());

    // JS_W / JS_E effort stepping works locally too.
    let proj_west = picker
        .step_local_effort(false, t0 + Duration::from_millis(60))
        .expect("effort left");
    assert_eq!(proj_west.selected_effort_index, initial_effort);
    let proj_east = picker
        .step_local_effort(true, t0 + Duration::from_millis(80))
        .expect("effort right");
    assert_eq!(proj_east.selected_effort_index, initial_effort + 1);
    let expected_effort = proj_east.efforts[proj_east.selected_effort_index].clone();

    // Short release without turning confirms single atomic CommitLocalModel.
    picker.on_encoder_press(11, t0 + Duration::from_millis(100));
    assert_eq!(
        picker.on_encoder_release(11, Some("codex"), true, t0 + Duration::from_millis(140)),
        EncoderReleaseOutcome::CommitLocalModel {
            agent: "codex".into(),
            model_id: "gpt-5.4-mini".into(),
            effort: Some(expected_effort),
            dispatch_mode: ModelDispatchCapability::AxMenuFallback,
        }
    );
    assert!(picker.local_hud_state().is_none());
}

#[test]
fn local_hud_auto_dismisses_after_4s_and_on_cancel_events_with_zero_remote_dispatches() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(dir.path()).expect("open store");
    store.set_host_execution_enabled(true).unwrap();
    let ag_id = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .unwrap();
    let codex_id = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .unwrap();
    store.select_and_activate_profile(&ag_id).unwrap();

    let t0 = Instant::now();
    let receipts_before = store.dispatched_receipts().len();

    // 1. 4s idle auto-dismiss with exact next_deadline() and 0 remote dispatches.
    assert!(store
        .consume_physical_input_event(mk_input_event(1, "AG14", InputEventKind::Pressed), t0)
        .is_none());
    assert_eq!(
        store.encoder_model_picker.next_deadline(),
        Some(t0 + LOCAL_MODEL_HUD_IDLE_TIMEOUT + Duration::from_millis(1))
    );
    assert!(!store.poll_at(t0 + Duration::from_millis(3_900)));
    assert!(matches!(
        store.projection().overlay.content,
        ActiveHudContent::ModelEffortPicker(_)
    ));
    assert!(store.poll_at(t0 + LOCAL_MODEL_HUD_IDLE_TIMEOUT + Duration::from_millis(1)));
    assert_eq!(store.projection().overlay.content, ActiveHudContent::Hidden);
    assert!(store.encoder_model_picker.local_hud_state().is_none());
    assert_eq!(store.dispatched_receipts().len(), receipts_before);

    // 2. HostOverlayAction::DismissModelEffortHud dismisses silently with 0 remote dispatches.
    let t1 = t0 + Duration::from_secs(6);
    assert!(store
        .consume_physical_input_event(mk_input_event(2, "AG14", InputEventKind::Pressed), t1)
        .is_none());
    assert!(matches!(
        store.projection().overlay.content,
        ActiveHudContent::ModelEffortPicker(_)
    ));
    store
        .dispatch_command(WorkbenchCommand::Overlay(
            HostOverlayAction::DismissModelEffortHud,
        ))
        .unwrap();
    assert_eq!(store.projection().overlay.content, ActiveHudContent::Hidden);
    assert!(store.encoder_model_picker.local_hud_state().is_none());
    assert_eq!(store.dispatched_receipts().len(), receipts_before);

    // 3. Profile/agent switch cancels local HUD silently with 0 remote dispatches.
    let t2 = t1 + Duration::from_secs(1);
    assert!(store
        .consume_physical_input_event(mk_input_event(3, "AG14", InputEventKind::Pressed), t2)
        .is_none());
    store.select_and_activate_profile(&codex_id).unwrap();
    assert!(store.encoder_model_picker.local_hud_state().is_none());
    assert!(!matches!(
        store.projection().overlay.content,
        ActiveHudContent::ModelEffortPicker(_)
    ));
    assert_eq!(store.dispatched_receipts().len(), receipts_before);

    // 4. Host execution disabled cancels local HUD immediately with 0 remote dispatches.
    let t3 = t2 + Duration::from_secs(1);
    assert!(store
        .consume_physical_input_event(mk_input_event(4, "AG14", InputEventKind::Pressed), t3)
        .is_none());
    assert!(matches!(
        store.projection().overlay.content,
        ActiveHudContent::ModelEffortPicker(_)
    ));
    store.set_host_execution_enabled(false).unwrap();
    let _ = store.poll_at(t3 + Duration::from_millis(20));
    assert!(store.encoder_model_picker.local_hud_state().is_none());
    assert_eq!(store.projection().overlay.content, ActiveHudContent::Hidden);
    assert_eq!(store.dispatched_receipts().len(), receipts_before);

    // 5. System sleep cancels local HUD immediately with 0 remote dispatches.
    store.set_host_execution_enabled(true).unwrap();
    let t4 = t3 + Duration::from_secs(1);
    assert!(store
        .consume_physical_input_event(mk_input_event(5, "AG14", InputEventKind::Pressed), t4)
        .is_none());
    assert!(matches!(
        store.projection().overlay.content,
        ActiveHudContent::ModelEffortPicker(_)
    ));
    store.system_will_sleep();
    assert!(store.encoder_model_picker.local_hud_state().is_none());
    assert_eq!(store.projection().overlay.content, ActiveHudContent::Hidden);
    assert_eq!(store.dispatched_receipts().len(), receipts_before);
}

#[test]
fn model_catalog_cache_parses_codex_json_enforces_1mib_cap_and_fails_soft() {
    let dir = tempfile::tempdir().unwrap();

    // Valid Codex models_cache.json with hidden model filtered out.
    let valid_path = dir.path().join("models_cache.json");
    fs::write(
        &valid_path,
        r#"{
            "models": [
                {
                    "slug": "gpt-5.4-pro",
                    "display_name": "GPT-5.4 Pro",
                    "supported_reasoning_levels": [{"effort": "low"}, {"effort": "high"}, {"effort": "xhigh"}],
                    "default_reasoning_level": "high"
                },
                {
                    "slug": "internal-hidden",
                    "display_name": "Hidden",
                    "visibility": "hidden"
                }
            ]
        }"#,
    )
    .unwrap();
    let parsed = ModelCatalogCache::load_codex_models_from_path(&valid_path).expect("valid parse");
    assert_eq!(
        parsed,
        vec![ModelCatalogItem {
            id: "gpt-5.4-pro".into(),
            label: "GPT-5.4 Pro".into(),
            efforts: vec!["low".into(), "high".into(), "xhigh".into()],
            default_effort: Some("high".into()),
        }]
    );

    let mut cache = ModelCatalogCache::with_defaults();
    assert!(cache.populate_from_codex_home(dir.path()));
    assert_eq!(cache.entry_for("codex").models[0].id, "gpt-5.4-pro");

    // Oversized (> 1 MiB) cache file is rejected fail-soft.
    let big_path = dir.path().join("oversized.json");
    let big_payload = vec![b' '; (MAX_MODELS_CACHE_BYTES as usize) + 64];
    fs::write(&big_path, big_payload).unwrap();
    assert!(ModelCatalogCache::load_codex_models_from_path(&big_path).is_none());

    // Malformed JSON fails soft and preserves defaults.
    let bad_path = dir.path().join("bad.json");
    fs::write(&bad_path, b"{not json").unwrap();
    assert!(ModelCatalogCache::load_codex_models_from_path(&bad_path).is_none());

    // Curated defaults cover all 4 desktop agents.
    let defaults = ModelCatalogCache::with_defaults();
    for agent in ["codex", "antigravity", "cursor", "dsh-desktop"] {
        assert!(!defaults.entry_for(agent).models.is_empty(), "{agent}");
    }
}

#[test]
fn overlay_and_dismiss_command_wire_json_match_swift_b3_contract() {
    let content = ActiveHudContent::ModelEffortPicker(ModelEffortHudProjection {
        agent_id: "codex".into(),
        agent_label: "Codex".into(),
        models: vec![
            ModelHudRow {
                id: "gpt-5.4".into(),
                label: "GPT-5.4".into(),
                is_current: true,
            },
            ModelHudRow {
                id: "gpt-5.4-mini".into(),
                label: "GPT-5.4 Mini".into(),
                is_current: false,
            },
        ],
        selected_model_index: 1,
        efforts: vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()],
        selected_effort_index: 2,
        is_ax_fallback: true,
        hint_text: "AX 确认".into(),
    });
    let json = serde_json::to_value(&content).unwrap();
    let inner = json
        .get("ModelEffortPicker")
        .expect("externally tagged ModelEffortPicker");
    assert_eq!(inner["agent_id"], "codex");
    assert_eq!(inner["agent_label"], "Codex");
    assert_eq!(inner["selected_model_index"], 1);
    assert_eq!(inner["selected_effort_index"], 2);
    assert_eq!(inner["is_ax_fallback"], true);
    assert_eq!(inner["hint_text"], "AX 确认");
    assert_eq!(inner["models"][0]["id"], "gpt-5.4");
    assert_eq!(inner["models"][0]["label"], "GPT-5.4");
    assert_eq!(inner["models"][0]["is_current"], true);
    assert_eq!(inner["efforts"][3], "xhigh");

    let cmd = WorkbenchCommand::Overlay(HostOverlayAction::DismissModelEffortHud);
    let cmd_json = serde_json::to_value(&cmd).unwrap();
    assert_eq!(cmd_json["domain"], "overlay");
    assert_eq!(cmd_json["action"], "DismissModelEffortHud");
    let decoded: WorkbenchCommand = serde_json::from_value(cmd_json).unwrap();
    assert!(matches!(
        decoded,
        WorkbenchCommand::Overlay(HostOverlayAction::DismissModelEffortHud)
    ));
}

#[derive(Clone)]
struct StubAxProvider {
    capture_window: ManagedWindow,
    read_snapshots: VecDeque<ManagedWindow>,
    sent_keys: Vec<(u16, Vec<String>)>,
    pressed_controls: Vec<u64>,
}

impl StubAxProvider {
    fn new(capture_window: ManagedWindow, read_snapshots: Vec<ManagedWindow>) -> Self {
        Self {
            capture_window,
            read_snapshots: read_snapshots.into(),
            sent_keys: Vec::new(),
            pressed_controls: Vec::new(),
        }
    }

    fn has_blind_arrow_keys(&self) -> bool {
        self.sent_keys
            .iter()
            .any(|(key, _)| matches!(*key, 0x7B | 0x7C | 0x7D | 0x7E))
    }
}

impl ManagedAxProvider for StubAxProvider {
    fn capture(
        &mut self,
        _bundle_id: &str,
        _scope: CaptureScope,
        _activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        Ok(self.capture_window.clone())
    }

    fn read(&mut self, _target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        Ok(self
            .read_snapshots
            .pop_front()
            .unwrap_or_else(|| self.capture_window.clone()))
    }

    fn press(&mut self, _target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        self.pressed_controls.push(control);
        Ok(())
    }

    fn focus(&mut self, _target: &ManagedWindowIdentity, _control: u64) -> Result<(), String> {
        Ok(())
    }

    fn scroll(
        &mut self,
        _target: &ManagedWindowIdentity,
        _request: &DialScrollRequest,
    ) -> Result<(), String> {
        Ok(())
    }

    fn shortcut(
        &mut self,
        _target: &ManagedWindowIdentity,
        _control: u64,
        key: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        self.sent_keys.push((key, modifiers.to_vec()));
        Ok(())
    }

    fn insert_text(
        &mut self,
        _target: &ManagedWindowIdentity,
        _control: u64,
        _text: &str,
    ) -> Result<(), String> {
        Ok(())
    }

    fn submit(&mut self, _target: &ManagedWindowIdentity, _control: u64) -> Result<(), String> {
        Ok(())
    }

    fn send_window_key(
        &mut self,
        _target: &ManagedWindowIdentity,
        key: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        self.sent_keys.push((key, modifiers.to_vec()));
        Ok(())
    }
}

fn codex_window(controls: Vec<ManagedControl>) -> ManagedWindow {
    ManagedWindow {
        identity: ManagedWindowIdentity {
            bundle_id: "com.openai.codex".into(),
            pid: 4242,
            window_id: 7,
            scope_id: 1,
            title: "Codex".into(),
        },
        controls,
    }
}

fn menu_item(id: u64, label: &str) -> ManagedControl {
    ManagedControl {
        id,
        role: "AXMenuItem".into(),
        label: label.into(),
        enabled: true,
        pressable: true,
        editable: false,
        focused: false,
        expanded: None,
    }
}

#[test]
fn ax_fallback_executes_bounded_atomic_confirm_and_fails_closed_without_blind_arrows() {
    let req = AxModelFallbackRequest {
        adapter: "codex",
        bundle_id: "com.openai.codex",
        model_id: "gpt-5.4",
        effort: Some("xhigh"),
    };

    // 1. Happy path: opens once -> unique model press -> unique effort press -> Return once -> verified closed.
    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.openai.codex".into()));
    let closed_win = codex_window(vec![]);
    let model_menu = codex_window(vec![
        menu_item(10, "GPT-5.4"),
        menu_item(11, "GPT-5.4 Mini"),
    ]);
    let effort_menu = codex_window(vec![
        menu_item(20, "low"),
        menu_item(21, "high"),
        menu_item(22, "xhigh"),
    ]);
    let still_open = codex_window(vec![menu_item(22, "xhigh")]);
    let mut provider = StubAxProvider::new(
        closed_win.clone(),
        vec![model_menu, effort_menu, still_open, closed_win.clone()],
    );
    let detail = apply_model_via_ax_fallback(&driver, &mut provider, &req).expect("atomic apply");
    assert_eq!(detail, "codex/model-apply-ax:gpt-5.4:xhigh");
    assert!(!provider.has_blind_arrow_keys());
    assert_eq!(provider.pressed_controls, vec![10, 22]);
    assert_eq!(provider.sent_keys.len(), 2); // 1 open shortcut + 1 Return confirm
    assert_eq!(provider.sent_keys[1].0, mi_macos::executor::KEY_CODE_RETURN);

    // 2. Non-frontmost app -> fail-closed blocked:model_apply_ambiguous, 0 keys sent.
    let wrong_front = RecordingOsDriver::new(true);
    wrong_front.set_frontmost_bundle_id(Some("com.apple.Safari".into()));
    let mut prov_wrong = StubAxProvider::new(closed_win.clone(), vec![]);
    assert_eq!(
        apply_model_via_ax_fallback(&wrong_front, &mut prov_wrong, &req),
        Err("blocked:model_apply_ambiguous".into())
    );
    assert!(prov_wrong.sent_keys.is_empty());

    // 3. Secure Input active -> fail-closed blocked:secure_input_active, 0 keys sent.
    let secure_driver = RecordingOsDriver::new(true);
    secure_driver.set_frontmost_bundle_id(Some("com.openai.codex".into()));
    secure_driver.set_secure_input_enabled(true);
    let mut prov_secure = StubAxProvider::new(closed_win.clone(), vec![]);
    assert_eq!(
        apply_model_via_ax_fallback(&secure_driver, &mut prov_secure, &req),
        Err("blocked:secure_input_active".into())
    );
    assert!(prov_secure.sent_keys.is_empty());

    // 4. Ambiguous duplicate labels -> fail-closed blocked:model_apply_ambiguous, 0 blind arrows.
    let dup_menu = codex_window(vec![menu_item(10, "GPT-5.4"), menu_item(11, "GPT-5.4")]);
    let mut prov_dup = StubAxProvider::new(closed_win.clone(), vec![dup_menu]);
    assert_eq!(
        apply_model_via_ax_fallback(&driver, &mut prov_dup, &req),
        Err("blocked:model_apply_ambiguous".into())
    );
    assert!(!prov_dup.has_blind_arrow_keys());
    assert!(prov_dup.pressed_controls.is_empty());

    // 5. Missing label -> fail-closed blocked:model_apply_ambiguous, 0 blind arrows.
    let missing_menu = codex_window(vec![menu_item(10, "o3")]);
    let mut prov_missing = StubAxProvider::new(closed_win.clone(), vec![missing_menu]);
    assert_eq!(
        apply_model_via_ax_fallback(&driver, &mut prov_missing, &req),
        Err("blocked:model_apply_ambiguous".into())
    );
    assert!(!prov_missing.has_blind_arrow_keys());

    // 6. Popup still open after Return -> fail-closed blocked:model_apply_ambiguous.
    let stuck_menu = codex_window(vec![menu_item(10, "GPT-5.4")]);
    let mut prov_stuck = StubAxProvider::new(
        stuck_menu.clone(),
        vec![stuck_menu.clone(), stuck_menu.clone(), stuck_menu],
    );
    assert_eq!(
        apply_model_via_ax_fallback(&driver, &mut prov_stuck, &req),
        Err("blocked:model_apply_ambiguous".into())
    );
    assert!(!prov_stuck.has_blind_arrow_keys());

    // 7. LiveHostActionExecutor routes DirectRpc, fail-closed AX fallback, and unified-inbox cleanly.
    let exec_driver = RecordingOsDriver::new(true);
    let executor = LiveHostActionExecutor::new(exec_driver);
    let rpc_receipt = executor.execute(
        "codex",
        "ENC_CLK",
        &commit_local_model_host_action(
            "codex",
            "gpt-5.4",
            Some("xhigh"),
            ModelDispatchCapability::DirectRpc,
        ),
    );
    assert_eq!(rpc_receipt.outcome, "executed");
    assert_eq!(rpc_receipt.detail, "codex/model-apply-rpc:gpt-5.4:xhigh");

    // Without verified frontmost bundle, LiveHostActionExecutor AX fallback fails closed.
    let ax_blocked = executor.execute(
        "codex",
        "ENC_CLK",
        &commit_local_model_host_action(
            "codex",
            "gpt-5.4",
            Some("xhigh"),
            ModelDispatchCapability::AxMenuFallback,
        ),
    );
    assert_eq!(ax_blocked.outcome, "blocked");
    assert_eq!(ax_blocked.detail, "blocked:model_apply_ambiguous");

    // unified-inbox slot-open hitting raw executor fails closed cleanly.
    let inbox_blocked = executor.execute(
        "codex",
        "AG00",
        &ResolvedHostAction::AgentCommand {
            adapter: "unified-inbox".into(),
            command: "slot-open:0".into(),
        },
    );
    assert_eq!(inbox_blocked.outcome, "blocked");
    assert_eq!(inbox_blocked.detail, "session_navigation_unavailable");
}
