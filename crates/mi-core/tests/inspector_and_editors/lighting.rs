use super::*;

#[test]
fn lighting_editor_dual_zone_all_layers_preview_and_protected_layer_isolation() {
    let ws = TempWorkspace::new("lighting-and-protected");
    let mut store = WorkbenchStore::open_isolated(&ws.dir).expect("open isolated workbench");

    store
        .dispatch_inspector_action(InspectorAction::CreateCustomLayer {
            name: "扩展层 2".into(),
        })
        .expect("create second editable layer");

    store
        .dispatch_editor_action(EditorAction::OpenLightingEditor)
        .expect("open lighting editor");
    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .expect("initialize default dual-zone lighting");
    store
        .dispatch_editor_action(EditorAction::LightingEditEffect {
            zone: LightingZone::Backlight,
            effect: LightingEffect::Breath,
            all_layers: true,
        })
        .expect("set backlight effect to Breath across all layers");
    store
        .dispatch_editor_action(EditorAction::LightingEditColorHex {
            zone: LightingZone::Backlight,
            color_hex: "#33AAFF".into(),
            all_layers: true,
        })
        .expect("set backlight color to #33AAFF");
    store
        .dispatch_editor_action(EditorAction::LightingEditBrightness {
            zone: LightingZone::Backlight,
            brightness_percent: 75,
            all_layers: false,
        })
        .expect("set backlight brightness to 75%");
    store
        .dispatch_editor_action(EditorAction::LightingEditSpeed {
            zone: LightingZone::Backlight,
            speed_percent: 60,
            all_layers: false,
        })
        .expect("set backlight speed to 60%");
    store
        .dispatch_editor_action(EditorAction::LightingEditMagic {
            zone: LightingZone::Backlight,
            magic_percent: 40,
            all_layers: false,
        })
        .expect("set backlight magic to 40%");
    store
        .dispatch_editor_action(EditorAction::LightingEditEffect {
            zone: LightingZone::Underglow,
            effect: LightingEffect::Solid,
            all_layers: false,
        })
        .expect("set underglow effect to Solid");
    store
        .dispatch_editor_action(EditorAction::LightingEditColorHex {
            zone: LightingZone::Underglow,
            color_hex: "#FF8800".into(),
            all_layers: false,
        })
        .expect("set underglow color to #FF8800");

    let before_gen = store.projection_generation();
    let offline_err = store
        .dispatch_editor_action(EditorAction::LightingBeginPreview)
        .expect_err("offline default starter must reject hardware lighting preview");
    assert!(matches!(offline_err, WorkbenchError::Routing(_)));
    assert!(
        store.projection_generation() > before_gen,
        "offline preview rejection must bump projection_generation so FFI publishes validation_error"
    );
    if let Some(EditorModalProjection::LightingEditor(modal)) = store.active_modal() {
        assert!(modal.has_lighting);
        assert!(!modal.preview_active);
        assert_eq!(modal.preview_remaining_secs, 0);
        let err = modal
            .validation_error
            .as_deref()
            .expect("offline rejection must populate modal validation_error");
        assert!(err.contains("USB"));
        let bl = modal.backlight.as_ref().expect("backlight projection");
        assert_eq!(bl.effect, Some(LightingEffect::Breath));
        assert_eq!(bl.color_hex, "#33AAFF");
        assert_eq!(bl.brightness_percent, 75);
        assert_eq!(bl.speed_percent, 60);
        assert_eq!(bl.magic_percent, 40);
        let ug = modal.underglow.as_ref().expect("underglow projection");
        assert_eq!(ug.effect, Some(LightingEffect::Solid));
        assert_eq!(ug.color_hex, "#FF8800");
    } else {
        panic!("expected LightingEditor modal");
    }

    store
        .dispatch_header_action(HeaderAction::SetUiLanguage {
            language: UiLanguagePreference::En,
        })
        .expect("switch UI locale to English");
    if let Some(EditorModalProjection::LightingEditor(modal)) = store.active_modal() {
        let err_en = modal
            .validation_error
            .as_deref()
            .expect("English localized validation_error");
        assert!(
            err_en.contains("No verified USB exclusive keypad connected"),
            "unexpected English validation_error: {err_en}"
        );
    } else {
        panic!("expected LightingEditor modal after locale switch");
    }

    let before_bad_hex = store.projection_generation();
    assert!(store
        .dispatch_editor_action(EditorAction::LightingEditColorHex {
            zone: LightingZone::Backlight,
            color_hex: "#ZZZZZZ".into(),
            all_layers: false,
        })
        .is_err());
    assert!(store.projection_generation() > before_bad_hex);
    if let Some(EditorModalProjection::LightingEditor(modal)) = store.active_modal() {
        let hex_err = modal
            .validation_error
            .as_deref()
            .expect("invalid hex must populate validation_error");
        assert!(hex_err.contains("Invalid hex color"), "got: {hex_err}");
    } else {
        panic!("expected LightingEditor modal after invalid hex");
    }

    store
        .dispatch_editor_action(EditorAction::LightingEndPreview)
        .expect("end lighting preview is idempotent when idle");
    if let Some(EditorModalProjection::LightingEditor(modal)) = store.active_modal() {
        assert!(!modal.preview_active);
        assert_eq!(modal.preview_remaining_secs, 0);
        assert!(modal.validation_error.is_none());
    }

    store
        .dispatch_inspector_action(InspectorAction::StartShortcutRecording)
        .expect("start shortcut recording before switching to protected profile");

    let codex_id = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .expect("Codex canonical profile must exist");
    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(codex_id))
        .expect("switch to protected Codex profile");

    assert!(store.is_selected_layer_protected());
    assert!(
        store.active_modal().is_none(),
        "switching to protected Mg1 layer must auto-close mutating modal"
    );
    assert!(matches!(
        store.projection().inspector.body,
        InspectorBodyProjection::ProtectedLocked(_)
    ));
    assert!(store.projection().inspector.editable().is_none());
    assert!(store.projection().inspector.protected_lock().is_some());

    for forbidden_inspector in [
        InspectorAction::BindAppleFnKey,
        InspectorAction::SetSlotRole(KeycapRole::TaskKey),
        InspectorAction::ApplyKeycapIcon {
            keycap: CodexKeycapId::Mic,
            bind_default_action: true,
        },
        InspectorAction::StartShortcutRecording,
        InspectorAction::AssignCatalogAction("save".into()),
    ] {
        let err = store
            .dispatch_inspector_action(forbidden_inspector)
            .expect_err("protected layer must reject mutating InspectorAction");
        assert_eq!(err, WorkbenchError::ProtectedLayerLocked);
    }

    for forbidden_editor in [
        EditorAction::OpenMacroEditor { macro_id: None },
        EditorAction::OpenLightingEditor,
        EditorAction::OpenMultiEditor { multi_id: None },
        EditorAction::LightingBeginPreview,
    ] {
        let err = store
            .dispatch_editor_action(forbidden_editor)
            .expect_err("protected layer must reject mutating EditorAction");
        assert_eq!(err, WorkbenchError::ProtectedLayerLocked);
    }

    store
        .dispatch_editor_action(EditorAction::LightingEndPreview)
        .expect("stopping preview must remain allowed on protected layers");

    store
        .dispatch_inspector_action(InspectorAction::UnlockProtectedLayer)
        .expect("unlock by creating and switching to custom layer");
    assert!(!store.is_selected_layer_protected());
    assert!(store.projection().inspector.editable().is_some());
}

#[derive(Debug)]
struct FakeHandleRecord {
    updates: Mutex<Vec<(String, String)>>,
    replaces: Mutex<Vec<Lighting>>,
    phase: Mutex<LightingPreviewPhase>,
    end_calls: AtomicUsize,
    detach_calls: AtomicUsize,
    ending: Arc<std::sync::Barrier>,
    end_gate: Mutex<Option<Arc<tokio::sync::Notify>>>,
}

impl FakeHandleRecord {
    fn active() -> Arc<Self> {
        Arc::new(Self {
            updates: Mutex::new(Vec::new()),
            replaces: Mutex::new(Vec::new()),
            phase: Mutex::new(LightingPreviewPhase::Active),
            end_calls: AtomicUsize::new(0),
            detach_calls: AtomicUsize::new(0),
            ending: Arc::new(std::sync::Barrier::new(2)),
            end_gate: Mutex::new(None),
        })
    }

    fn set_phase(&self, phase: LightingPreviewPhase) {
        *self.phase.lock().unwrap() = phase;
    }

    fn set_end_gate(&self, gate: Option<Arc<tokio::sync::Notify>>) {
        *self.end_gate.lock().unwrap() = gate;
    }
}

#[derive(Debug)]
struct FakePreviewHandle {
    record: Arc<FakeHandleRecord>,
}

impl LightingPreviewHandle for FakePreviewHandle {
    fn update(&self, zone: LightingZone, edit: LightingEdit) -> Result<(), String> {
        let phase = self.record.phase.lock().unwrap().clone();
        if phase != LightingPreviewPhase::Active {
            return Err("preview has ended".into());
        }
        self.record
            .updates
            .lock()
            .unwrap()
            .push((zone.name().to_string(), format!("{edit:?}")));
        Ok(())
    }

    fn replace(&self, lights: Lighting) -> Result<(), String> {
        let phase = self.record.phase.lock().unwrap().clone();
        if phase != LightingPreviewPhase::Active {
            return Err("preview has ended".into());
        }
        self.record.replaces.lock().unwrap().push(lights);
        Ok(())
    }

    fn phase(&self) -> LightingPreviewPhase {
        self.record.phase.lock().unwrap().clone()
    }

    fn end_future(&self) -> Pin<Box<dyn Future<Output = LightingPreviewPhase> + Send + 'static>> {
        let record = Arc::clone(&self.record);
        Box::pin(async move {
            let gate = record.end_gate.lock().unwrap().clone();
            if let Some(gate) = gate {
                record.ending.wait();
                gate.notified().await;
            }
            record.end_calls.fetch_add(1, Ordering::AcqRel);
            *record.phase.lock().unwrap() = LightingPreviewPhase::Stopped;
            LightingPreviewPhase::Stopped
        })
    }

    fn detach_on_drop(&self) {
        self.record.detach_calls.fetch_add(1, Ordering::AcqRel);
    }
}

struct FakePreviewStarter {
    duration: Duration,
    start_count: AtomicUsize,
    started_lights: Mutex<Vec<Lighting>>,
    handles: Mutex<Vec<Arc<FakeHandleRecord>>>,
    next_gate: Mutex<Option<Arc<tokio::sync::Notify>>>,
    next_error: Mutex<Option<String>>,
}

impl FakePreviewStarter {
    fn new(duration: Duration) -> Arc<Self> {
        Arc::new(Self {
            duration,
            start_count: AtomicUsize::new(0),
            started_lights: Mutex::new(Vec::new()),
            handles: Mutex::new(Vec::new()),
            next_gate: Mutex::new(None),
            next_error: Mutex::new(None),
        })
    }

    fn arm_gate(&self) -> Arc<tokio::sync::Notify> {
        let notify = Arc::new(tokio::sync::Notify::new());
        *self.next_gate.lock().unwrap() = Some(Arc::clone(&notify));
        notify
    }

    fn last_handle(&self) -> Arc<FakeHandleRecord> {
        self.handles
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("fake preview handle")
    }
}

impl LightingPreviewStarter for FakePreviewStarter {
    fn requires_verified_session(&self) -> bool {
        false
    }

    fn preview_duration(&self) -> Duration {
        self.duration
    }

    fn begin_future(
        &self,
        _session: Option<Arc<mi_session::DeviceSession>>,
        lights: Lighting,
    ) -> Pin<
        Box<dyn Future<Output = Result<Box<dyn LightingPreviewHandle>, String>> + Send + 'static>,
    > {
        self.start_count.fetch_add(1, Ordering::AcqRel);
        self.started_lights.lock().unwrap().push(lights);
        let gate = self.next_gate.lock().unwrap().take();
        let next_err = self.next_error.lock().unwrap().take();
        let handle_record = FakeHandleRecord::active();
        if next_err.is_none() {
            self.handles
                .lock()
                .unwrap()
                .push(Arc::clone(&handle_record));
        }
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.notified().await;
            }
            if let Some(err) = next_err {
                return Err(err);
            }
            Ok(Box::new(FakePreviewHandle {
                record: handle_record,
            }) as Box<dyn LightingPreviewHandle>)
        })
    }
}

fn lighting_modal(store: &WorkbenchStore) -> mi_core::LightingEditorModalProjection {
    match store.active_modal() {
        Some(EditorModalProjection::LightingEditor(modal)) => modal.clone(),
        other => panic!("expected LightingEditor modal, got {other:?}"),
    }
}

#[test]
fn lighting_preview_fake_starter_lifecycle_edits_countdown_errors_and_teardowns() {
    let ws = TempWorkspace::new("lighting-fake-starter");
    let starter = FakePreviewStarter::new(Duration::from_secs(30));
    let mut cfg = WorkbenchStoreConfig::isolated(&ws.dir);
    cfg.lighting_preview_starter = Arc::clone(&starter) as Arc<dyn LightingPreviewStarter>;
    let mut store = WorkbenchStore::open(cfg).expect("open store with fake preview starter");

    store
        .dispatch_inspector_action(InspectorAction::CreateCustomLayer {
            name: "测试层 2".into(),
        })
        .expect("create second layer");
    let second_layer_id = store.selected_layer_id().unwrap().to_string();
    let first_layer_id = store.projection().canvas.layer_tabs[0].layer_id.clone();

    store
        .dispatch_editor_action(EditorAction::OpenLightingEditor)
        .expect("open lighting editor");
    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .expect("add default lighting");

    let gate = starter.arm_gate();
    let t0 = mi_test_support::epoch();
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t0,
        )
        .expect("async start returns immediately while gated");
    assert!(
        !lighting_modal(&store).preview_active,
        "Starting state must not falsely report preview_active before device ACK"
    );
    store.refresh_four_app_lighting();
    assert_eq!(
        store.lighting_arbiter.last_update_result,
        LightingUpdateResult::DeviceBusy
    );

    store
        .dispatch_editor_action(EditorAction::LightingEditColorHex {
            zone: LightingZone::Backlight,
            color_hex: "#123456".into(),
            all_layers: false,
        })
        .expect("edit arriving during Starting must be retained");
    gate.notify_one();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        lighting_modal(&store).preview_active
    });
    let h1 = starter.last_handle();
    assert_eq!(lighting_modal(&store).preview_remaining_secs, 30);
    assert_eq!(
        h1.replaces.lock().unwrap().len(),
        1,
        "dirty edit made during Starting must flush via replace upon Active"
    );
    assert_eq!(
        h1.replaces.lock().unwrap()[0].backlight["color"],
        json!(0x123456)
    );

    store
        .dispatch_editor_action(EditorAction::LightingEditBrightness {
            zone: LightingZone::Underglow,
            brightness_percent: 45,
            all_layers: false,
        })
        .expect("live edit while Active pushes update");
    assert_eq!(h1.updates.lock().unwrap().len(), 1);
    assert_eq!(h1.updates.lock().unwrap()[0].0, "underglow");

    let gen_before_tick = store.projection_generation();
    assert!(store.poll_at(t0 + Duration::from_secs(1)));
    assert!(store.projection_generation() > gen_before_tick);
    assert_eq!(lighting_modal(&store).preview_remaining_secs, 29);

    assert!(store.poll_at(t0 + Duration::from_millis(29_500)));
    assert_eq!(lighting_modal(&store).preview_remaining_secs, 1);

    assert!(store.poll_at(t0 + Duration::from_secs(30)));
    assert!(!lighting_modal(&store).preview_active);
    assert_eq!(lighting_modal(&store).preview_remaining_secs, 0);
    assert!(
        store.status_message().contains("未自动恢复"),
        "expiry status must remain honest about no automatic restoration"
    );
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0 + Duration::from_secs(30));
        h1.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0 + Duration::from_secs(30));
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    let cancel_gate = starter.arm_gate();
    let t1 = t0 + Duration::from_secs(31);
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t1,
        )
        .expect("start second preview to test early cancel during Starting");
    let (arrived, inbox) = std::sync::mpsc::channel();
    store.set_wake_callback(Some(Arc::new(move || {
        let _ = arrived.send(());
    })));
    cancel_gate.notify_one();
    inbox.recv_timeout(Duration::from_secs(3)).unwrap();
    let h_stale = starter.last_handle();
    store
        .dispatch_editor_action(EditorAction::LightingEndPreview)
        .expect("cancel while Starting before inbox event is drained");
    store.poll_at(t1 + Duration::from_millis(50));
    assert!(!lighting_modal(&store).preview_active);
    assert_eq!(
        h_stale.detach_calls.load(Ordering::Acquire),
        1,
        "stale handle arriving after early stop during Starting must be detached"
    );

    let t2 = t1 + Duration::from_secs(1);
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t2,
        )
        .expect("start preview for Unknown error test");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t2);
        lighting_modal(&store).preview_active
    });
    let h_err = starter.last_handle();
    let starts_before_err = starter.start_count.load(Ordering::Acquire);
    h_err.set_phase(LightingPreviewPhase::Unknown("transport timeout".into()));
    assert!(store.poll_at(t2 + Duration::from_millis(50)));
    let err_modal = lighting_modal(&store);
    assert!(!err_modal.preview_active);
    assert_eq!(err_modal.preview_remaining_secs, 0);
    assert!(err_modal
        .validation_error
        .as_deref()
        .is_some_and(|e| e.contains("未自动恢复") && e.contains("transport timeout")));
    assert_eq!(h_err.detach_calls.load(Ordering::Acquire), 1);
    assert_eq!(
        starter.start_count.load(Ordering::Acquire),
        starts_before_err,
        "Unknown preview failure must never auto-retry"
    );

    let t3 = t2 + Duration::from_secs(1);
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t3,
        )
        .expect("start preview before CloseModal");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        lighting_modal(&store).preview_active
    });
    let h_close = starter.last_handle();
    store
        .dispatch_editor_action(EditorAction::CloseModal)
        .expect("close modal stops preview");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        h_close.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    store
        .dispatch_editor_action(EditorAction::OpenLightingEditor)
        .expect("reopen lighting editor");
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t3,
        )
        .expect("start preview before SelectLayer");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        lighting_modal(&store).preview_active
    });
    let h_layer = starter.last_handle();
    store
        .dispatch_canvas_action(CanvasAction::SelectLayer(first_layer_id))
        .expect("switching layers must stop active preview");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        h_layer.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    store
        .dispatch_canvas_action(CanvasAction::SelectLayer(second_layer_id))
        .expect("return to layer with lighting");
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t3,
        )
        .expect("start preview before SelectProfile");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        lighting_modal(&store).preview_active
    });
    let h_profile = starter.last_handle();
    let dsh_id = store
        .find_canonical_profile_id(CanonicalAgent::DeepseekHarness)
        .expect("DSH profile");
    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(dsh_id))
        .expect("switching profile must stop active preview");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        h_profile.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    store
        .dispatch_editor_action(EditorAction::OpenLightingEditor)
        .expect("open lighting editor on DSH");
    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .expect("add lighting on DSH");
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t3,
        )
        .expect("start preview before LightingResetLayer removes lighting");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        lighting_modal(&store).preview_active
    });
    let h_reset = starter.last_handle();
    store
        .dispatch_editor_action(EditorAction::LightingResetLayer)
        .expect("resetting unsourced layer removes lighting and stops preview");
    assert!(!lighting_modal(&store).has_lighting);
    assert!(!lighting_modal(&store).preview_active);
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        h_reset.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .expect("re-add lighting before SystemWillSleep");
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t3,
        )
        .expect("start preview before sleep");
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t3);
        lighting_modal(&store).preview_active
    });
    let h_sleep = starter.last_handle();
    let end_gate = Arc::new(tokio::sync::Notify::new());
    h_sleep.set_end_gate(Some(Arc::clone(&end_gate)));
    let releaser = Arc::clone(&end_gate);
    let entered = h_sleep.ending.clone();
    std::thread::spawn(move || {
        entered.wait();
        releaser.notify_one();
    });
    store.system_will_sleep();
    assert_eq!(
        h_sleep.end_calls.load(Ordering::Acquire),
        1,
        "system_will_sleep must drain preview end_future synchronously before returning"
    );
    assert!(!lighting_modal(&store).preview_active);
}

#[test]
fn lighting_preview_context_switches_refresh_open_modal_or_close_on_protected_layer() {
    let ws = TempWorkspace::new("lighting-context-switch-modal");
    let starter = FakePreviewStarter::new(Duration::from_secs(30));
    let mut cfg = WorkbenchStoreConfig::isolated(&ws.dir);
    cfg.lighting_preview_starter = Arc::clone(&starter) as Arc<dyn LightingPreviewStarter>;
    let mut store = WorkbenchStore::open(cfg).expect("open store with fake preview starter");
    let t0 = mi_test_support::epoch();

    let ag_id = store
        .find_canonical_profile_id(CanonicalAgent::Antigravity)
        .expect("Antigravity profile");
    let dsh_id = store
        .find_canonical_profile_id(CanonicalAgent::DeepseekHarness)
        .expect("DSH profile");
    let codex_id = store
        .find_canonical_profile_id(CanonicalAgent::Codex)
        .expect("Codex protected profile");

    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(ag_id.clone()))
        .unwrap();
    let layer1_id = store.selected_layer_id().unwrap().to_string();
    store
        .dispatch_editor_action(EditorAction::OpenLightingEditor)
        .unwrap();
    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .unwrap();
    store
        .dispatch_editor_action(EditorAction::LightingEditColorHex {
            zone: LightingZone::Backlight,
            color_hex: "#112233".into(),
            all_layers: false,
        })
        .unwrap();

    store
        .dispatch_inspector_action(InspectorAction::CreateCustomLayer {
            name: "第二层".into(),
        })
        .unwrap();
    let layer2_id = store.selected_layer_id().unwrap().to_string();
    assert_eq!(lighting_modal(&store).layer_id, layer2_id);
    assert_eq!(lighting_modal(&store).layer_name, "第二层");
    assert!(!lighting_modal(&store).has_lighting);

    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .unwrap();
    store
        .dispatch_editor_action(EditorAction::LightingEditColorHex {
            zone: LightingZone::Backlight,
            color_hex: "#AABBCC".into(),
            all_layers: false,
        })
        .unwrap();
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t0,
        )
        .unwrap();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        lighting_modal(&store).preview_active
    });
    let h_select_layer = starter.last_handle();

    store
        .dispatch_canvas_action(CanvasAction::SelectLayer(layer1_id.clone()))
        .unwrap();
    let modal_after_layer = lighting_modal(&store);
    assert_eq!(modal_after_layer.profile_id, ag_id);
    assert_eq!(modal_after_layer.layer_id, layer1_id);
    assert!(!modal_after_layer.preview_active);
    assert_eq!(
        modal_after_layer
            .backlight
            .as_ref()
            .map(|z| z.color_hex.as_str()),
        Some("#112233")
    );
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        h_select_layer.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    store
        .dispatch_canvas_action(CanvasAction::SelectLayer(layer2_id.clone()))
        .unwrap();
    assert_eq!(lighting_modal(&store).layer_id, layer2_id);
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t0,
        )
        .unwrap();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        lighting_modal(&store).preview_active
    });
    let h_delete_layer = starter.last_handle();

    store
        .dispatch_inspector_action(InspectorAction::DeleteSelectedLayer)
        .unwrap();
    let modal_after_delete = lighting_modal(&store);
    assert_eq!(modal_after_delete.layer_id, layer1_id);
    assert!(!modal_after_delete.preview_active);
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        h_delete_layer.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t0,
        )
        .unwrap();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        lighting_modal(&store).preview_active
    });
    let h_switch_editable = starter.last_handle();

    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(dsh_id.clone()))
        .unwrap();
    let modal_after_dsh = lighting_modal(&store);
    assert_eq!(modal_after_dsh.profile_id, dsh_id);
    assert_eq!(
        Some(modal_after_dsh.layer_id.as_str()),
        store.selected_layer_id()
    );
    assert!(!modal_after_dsh.preview_active);
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        h_switch_editable.end_calls.load(Ordering::Acquire) == 1
    });
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        store.refresh_four_app_lighting();
        store.lighting_arbiter.last_update_result == LightingUpdateResult::Applied
    });

    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .unwrap();
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t0,
        )
        .unwrap();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        lighting_modal(&store).preview_active
    });
    let h_switch_protected = starter.last_handle();

    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(codex_id))
        .unwrap();
    assert!(store.is_selected_layer_protected());
    assert!(
        store.active_modal().is_none(),
        "switching to protected profile must close open LightingEditor"
    );
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        h_switch_protected.end_calls.load(Ordering::Acquire) == 1
    });

    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(dsh_id))
        .unwrap();
    store
        .dispatch_editor_action(EditorAction::OpenLightingEditor)
        .unwrap();
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t0,
        )
        .unwrap();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        lighting_modal(&store).preview_active
    });
    let h_snapshot = starter.last_handle();
    store
        .dispatch_device_workflow_action(mi_core::DeviceWorkflowAction::ReadSnapshot)
        .unwrap();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        h_snapshot.end_calls.load(Ordering::Acquire) == 1
    });
    if let Some(EditorModalProjection::LightingEditor(modal)) = store.active_modal() {
        assert_eq!(Some(modal.profile_id.as_str()), store.selected_profile_id());
        assert_eq!(Some(modal.layer_id.as_str()), store.selected_layer_id());
        assert!(!modal.preview_active);
    }
}

#[test]
fn lighting_preview_hiding_other_profiles_ends_preview_and_refreshes_open_modal() {
    let ws = TempWorkspace::new("lighting-hide-other-profiles");
    let starter = FakePreviewStarter::new(Duration::from_secs(30));
    let mut cfg = WorkbenchStoreConfig::isolated(&ws.dir);
    cfg.lighting_preview_starter = Arc::clone(&starter) as Arc<dyn LightingPreviewStarter>;
    let mut store = WorkbenchStore::open(cfg).expect("open store with fake preview starter");
    let t0 = mi_test_support::epoch();

    store
        .dispatch_sidebar_action(SidebarAction::Profile(mi_core::ProfileCommand::Create {
            name: "Custom Studio".into(),
        }))
        .unwrap();
    let custom_pid = store.selected_profile_id().unwrap().to_string();

    store
        .dispatch_editor_action(EditorAction::OpenLightingEditor)
        .unwrap();
    store
        .dispatch_editor_action(EditorAction::LightingAddDefault)
        .unwrap();
    store
        .dispatch_at(
            WorkbenchCommand::Editor(EditorAction::LightingBeginPreview),
            t0,
        )
        .unwrap();
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        lighting_modal(&store).preview_active
    });
    assert_eq!(lighting_modal(&store).profile_id, custom_pid);
    let handle = starter.last_handle();

    store
        .dispatch_sidebar_action(SidebarAction::SetShowOtherProfiles(false))
        .unwrap();
    assert_ne!(store.selected_profile_id(), Some(custom_pid.as_str()));
    let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
    wake.until(Duration::from_secs(3), || {
        store.poll_at(t0);
        handle.end_calls.load(Ordering::Acquire) == 1
    });

    if store.is_selected_layer_protected() {
        assert!(store.active_modal().is_none());
    } else {
        let refreshed = lighting_modal(&store);
        assert_eq!(
            Some(refreshed.profile_id.as_str()),
            store.selected_profile_id()
        );
        assert_eq!(Some(refreshed.layer_id.as_str()), store.selected_layer_id());
        assert!(!refreshed.preview_active);
    }
}
