use super::*;
impl WorkbenchStore {
    pub fn open(config: WorkbenchStoreConfig) -> Result<Self, WorkbenchError> {
        let now = Instant::now();
        let perf_baseline = crate::perf_telemetry::PerfTelemetryBaseline::new(now);
        ensure_private_document_dir(&config.document_dir)?;
        let mut document_store = WorkbenchDocumentStore::default();
        let workbench_path = config.workbench_json_path();
        if !config.isolated || workbench_path.exists() {
            document_store
                .open(workbench_path)
                .map_err(WorkbenchError::Storage)?;
        }

        let preserve_saved_host_state = document_store.has_saved_host_preferences();
        let six_layer_state =
            crate::six_layer_runtime::load(&config.document_dir.join("six-layer-runtime.json"))
                .map_err(WorkbenchError::Storage)?;
        let app_cache = config.app_cache.clone();
        let tokio_runtime = if config.isolated {
            static ISOLATED_RUNTIME: std::sync::OnceLock<Arc<tokio::runtime::Runtime>> =
                std::sync::OnceLock::new();
            Arc::clone(ISOLATED_RUNTIME.get_or_init(|| {
                Arc::new(
                    tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(4)
                        .enable_all()
                        .build()
                        .expect("isolated tokio runtime"),
                )
            }))
        } else {
            Arc::new(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .map_err(|e| WorkbenchError::Storage(format!("创建异步运行时失败：{e}")))?,
            )
        };
        let hardware_event_tx = RuntimeInbox::default();
        let merge_wide_key = Arc::new(AtomicBool::new(false));

        let isolated = config.isolated;
        let initial_window_visible = config.workbench_window_visible;
        let mut store = Self {
            firmware_update: Default::default(),
            config,
            document_store,
            ptt_controller: DictationIndicator::default(),
            lighting_arbiter: FourAppLightingArbiter::new(),
            slot_table: FourAppSlotTable::new(),
            codex_slot_table: FourAppSlotTable::new(),
            app_cache,
            device_session: None,
            connected_candidate: None,
            available_usb_candidates: Vec::new(),
            hardware_rpc_verified: false,
            last_hardware_auto_acceptance: None,
            merge_wide_key,
            tokio_runtime,
            budget_registry: Arc::new(mi_transport::budget::DeviceBudgetRegistry::new()),
            hardware_event_tx,
            mac_watcher_transport: None,
            system_lifecycle: SystemLifecycle::Awake,
            lifecycle_epoch: Arc::new(AtomicU64::new(0)),
            lifecycle_cleanup: None,
            discovery_enabled: false,
            discovery_refresh_count: 0,
            resume_requires_explicit_connect: false,
            navigation_history: NavigationHistory::new(),
            session_navigation: SessionNavigation::default(),
            live_heartbeats: Arc::new(session_navigation::LiveHeartbeats::new(now)),
            live_session_source: Arc::new((
                Mutex::new(LiveSessionSourceState {
                    source: LiveSessionSource::Antigravity,
                    generation: 0,
                    codex_generation: 0,
                    codex_waker: None,
                }),
                Condvar::new(),
            )),
            radial_state: RadialMenuState::new(),
            radial_readiness: RadialInputReadiness::Ready,
            radial_slot_configs: RadialSlotConfig::default_app_launcher_slots(),
            overlay_controller: OverlayController::new(),
            last_cheat_sheet_notif: None,
            pinned_favorites: PinnedFavoritesGrid::default(),
            screen_geometry: ScreenGeometry::default(),
            last_cursor_position: ScreenPoint::default(),
            pending_preset_import: None,
            pending_preset_export_scope: None,
            preset_transfer_error: None,
            last_host_action_receipt: None,
            dispatched_receipts: Vec::new(),
            host_caution: None,
            live_executor: Arc::new(LiveHostActionExecutor::new(if isolated {
                MacOsSystemDriver::new_isolated()
            } else {
                MacOsSystemDriver::default()
            })),
            encoder_model_picker: crate::encoder_model_picker::EncoderModelPicker::new(),
            board_routing: BoardRouting::Legacy,
            board_decoder: Arc::new(AtomicBool::new(false)),
            board_admit_after: 0,
            six_layer_state,
            six_layer_running: None,
            six_layer_job: None,
            six_layer_auto_resume_attempts: 0,
            six_layer_next_auto_resume_at: None,
            six_layer_user_pinned: false,
            last_synced_six_layer_revs: (0, 0),
            six_layer_cache: Default::default(),
            last_validated_six_layer_health: None,
            v070_hardware: v070_hardware_store::V070HardwareController::default(),
            sa_rgb_coordinator: crate::v070_session_sa_rgb::SaRgbRuntimeCoordinator::new(),
            accessibility_trusted: true,
            accessibility_trusted_override: None,
            last_accessibility_check_at: now,
            ax_checked_receipts: 0,
            ax_cleanup_blocked: false,
            last_competing_app_check_at: now,
            foreground_bundle_id: None,
            shared_foreground_bundle_id: Arc::default(),
            perf_baseline,
            selected_profile_id: None,
            selected_layer_id: None,
            selected_binding_slot: Some(0),
            selected_surface: ControlSurfaceId::Key0,
            selected_joystick_direction: JoystickDirection8::North,
            bottom_row_layout: BottomRowLayout::Split,
            show_keycap_icons: true,
            show_keycap_labels: true,
            show_other_profiles: false,
            busy: false,
            status_message: "已就绪".to_string(),
            last_exported_preset: None,
            last_exported_diagnostics_path: None,
            banner_flash_count: 0,
            last_switch_duration: Duration::ZERO,
            keycap_overrides: BTreeMap::new(),
            slot_role_overrides: BTreeMap::new(),
            keycap_search_query: String::new(),
            bind_keycap_default_action_on_select: true,
            shortcut_recorder: ShortcutRecorderState::default(),
            action_search_query: String::new(),
            action_category_filter: "全部".to_string(),
            favorites_only: false,
            favorite_action_ids: BTreeSet::new(),
            open_drawers: Vec::new(),
            command_execution_enabled: false,
            lighting_apply_to_all_layers: false,
            lighting_preview_active: false,
            lighting_preview_remaining_secs: 0,
            lighting_preview_state: LightingPreviewState::Idle,
            lighting_preview_generation: 0,
            status_menu_open: false,
            active_modal: None,
            applications: BTreeMap::new(),
            radial_installations: None,
            six_layer_view: None,
            captured_app_cache_stamp: (0, 0),
            last_committed_stamp: None,
            last_committed_hot_hw_stamp: None,
            workbench_window_visible: initial_window_visible,
            force_full_projection: false,
            update_now: now,
            input_lost_session: None,
            projection_generation: 0,
            projection: WorkbenchProjection::default(),
            agent_confirm_tokens: agent_gateway::ConfirmTokenStore::default(),
            agent_server: None,
        };

        store.sync_routing_snapshot();
        store.prepare_desktop_profiles()?;
        let runtime_path = store.config.document_dir.join("six-layer-runtime.json");
        if store
            .six_layer_state
            .migrate_saved_encoder_defaults(&store.document_store.draft.document)
        {
            let _ = crate::six_layer_runtime::save(&runtime_path, &store.six_layer_state);
        }
        store.ensure_default_pinned_favorites();
        store.initialize_board_plan()?;
        store.initialize_selection(preserve_saved_host_state)?;
        store.status_message = "已就绪".to_string();
        if store.config.auto_connect_usb
            && env::var("MI_AUTO_HOST_READY").ok().as_deref() != Some("0")
        {
            store.initialize_auto_host_ready(preserve_saved_host_state);
            store.sync_live_session_source();
            store.start_mac_usb_discovery_watcher();
            store.start_antigravity_live_poller();
            let _ = store.connect_default_usb_with_execution(false);
        } else {
            store.sync_live_session_source();
        }
        if !store.config.isolated && !store.document_store.host_execution_enabled() {
            store.status_message = "已暂停软件按键映射".to_string();
        }
        store.last_synced_six_layer_revs = (
            store.document_store.draft.revision,
            store.document_store.host_revision(),
        );
        store.refresh_accessibility_trusted();
        store.refresh_competing_input_app_running(true);
        store.refresh_four_app_lighting();
        let initial_locale = store.effective_locale();
        if initial_locale != mi_model::ResolvedLocale::ZhHans {
            store.apply_locale_transition(initial_locale);
        }
        store.commit_runtime_update();
        store.agent_server = agent_gateway::start_agent_ipc_server(
            &store.config.document_dir,
            store.hardware_event_tx.clone(),
        );
        Ok(store)
    }
}
