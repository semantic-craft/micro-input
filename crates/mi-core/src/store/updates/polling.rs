use crate::store::*;
impl WorkbenchStore {
    pub fn set_wake_callback(&mut self, hook: Option<Arc<dyn Fn() + Send + Sync>>) {
        self.hardware_event_tx.set_wake_callback(hook);
    }

    pub fn next_poll_interval_ms(&self) -> u32 {
        self.next_poll_interval_ms_at(Instant::now())
    }

    pub fn next_poll_interval_ms_at(&self, now: Instant) -> u32 {
        const NO_POLL_MS: u32 = 0;
        const FAST_POLL_MS: u32 = 120;
        const ACCESSIBILITY_RETRY_POLL_MS: u32 = 1_000;
        const IDLE_POLL_MS: u32 = 5_000;

        if self.hardware_event_tx.has_pending()
            || self.firmware_update.is_active()
            || self.lifecycle_cleanup.is_some()
            || self.system_lifecycle == SystemLifecycle::Waking
            || self.six_layer_job.is_some()
            || self.session_navigation.is_pending()
            || self.encoder_model_picker.hold_state().is_some()
            || self.encoder_model_picker.active_session().is_some()
            || !matches!(self.lighting_preview_state, LightingPreviewState::Idle)
            || self.overlay_controller.has_expiring_notice()
            || self
                .host_caution
                .as_ref()
                .is_some_and(|c| !c.is_sticky_cleanup && c.expires_at.is_some())
            || self
                .six_layer_running
                .as_ref()
                .is_some_and(|running| running.vendor_bridge_needs_lighting_sync())
        {
            return FAST_POLL_MS;
        }

        if self.six_layer_running.is_none()
            && !self.config.isolated
            && self.config.auto_connect_usb
            && self.system_lifecycle == SystemLifecycle::Awake
            && !self.firmware_update.reserved()
        {
            if let Some(resume_at) = self.six_layer_next_auto_resume_at {
                let remaining_ms = resume_at
                    .saturating_duration_since(now)
                    .as_millis()
                    .min(u128::from(IDLE_POLL_MS)) as u32;
                return remaining_ms.clamp(FAST_POLL_MS, ACCESSIBILITY_RETRY_POLL_MS);
            }
        }

        if !self.accessibility_trusted && !self.config.isolated && self.config.auto_connect_usb {
            return ACCESSIBILITY_RETRY_POLL_MS;
        }

        if !self.workbench_window_visible {
            return NO_POLL_MS;
        }

        IDLE_POLL_MS
    }

    pub fn poll_hardware_events(&mut self) -> bool {
        self.poll_at(Instant::now())
    }

    pub fn poll_at(&mut self, now: Instant) -> bool {
        mi_macos::perf::inc_store_polls();
        self.hardware_event_tx.reset_wake_signal();
        self.update_now = now;
        let before_gen = self.projection_generation;
        let mut dirty = self.firmware_update.poll();
        let interval = Duration::from_secs(if self.accessibility_trusted { 30 } else { 2 });
        if now.saturating_duration_since(self.last_accessibility_check_at) >= interval {
            dirty |= self.refresh_accessibility_trusted();
        }
        dirty |= self.refresh_competing_input_app_running(false);
        self.poll_workspace_lifecycle();
        if self.system_lifecycle == SystemLifecycle::Awake && !self.firmware_update.reserved() {
            self.poll_six_layer_runtime();
        }
        let _ = self.sync_live_session_source();
        let _ = self.drain_pending_hardware_events(now);
        dirty |= self.poll_lighting_preview(now);
        dirty |= self.poll_encoder_model_picker(now);
        dirty |= self.poll_session_navigation_with_commit(false);
        dirty |= self.overlay_controller.expire_notice_if_due(now);
        if self
            .host_caution
            .as_ref()
            .is_some_and(|c| !c.is_sticky_cleanup && c.expires_at.is_some_and(|exp| now >= exp))
        {
            self.host_caution = None;
            dirty = true;
        }
        if dirty || self.runtime_projection_dirty() {
            self.commit_runtime_update();
        }
        self.drain_pending_agent_rpcs();
        self.projection_generation != before_gen
    }

    pub(super) fn with_hydrated_agent_projection<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        if self.should_build_editor_projection() {
            return f(self);
        }
        let before_light = self.projection.clone();
        let before_gen = self.projection_generation;
        self.force_full_projection = true;
        self.capture_runtime_view();
        self.commit_local_update();
        let result = f(self);
        self.force_full_projection = false;
        self.capture_runtime_view();
        self.commit_local_update();
        if self.projection == before_light {
            self.projection_generation = before_gen;
        } else {
            self.projection_generation = before_gen.wrapping_add(1);
        }
        result
    }

    pub(super) fn drain_pending_agent_rpcs(&mut self) {
        let rpcs = self.hardware_event_tx.take_agent_rpcs();
        if rpcs.is_empty() {
            return;
        }
        self.with_hydrated_agent_projection(|store| {
            for rpc in rpcs {
                if !rpc.try_claim() {
                    continue;
                }
                let response = store.process_agent_request(rpc.request, Instant::now());
                rpc.reply.send(response);
            }
            if store.runtime_projection_dirty() {
                store.commit_runtime_update();
            }
        });
    }

    pub fn agent_socket_path(&self) -> Option<PathBuf> {
        self.agent_server.as_ref().map(|s| s.path().to_path_buf())
    }

    pub fn handle_agent_rpc(
        &mut self,
        request: mi_ipc::agent_protocol::AgentRpcRequest,
    ) -> mi_ipc::agent_protocol::AgentRpcResponse {
        self.with_hydrated_agent_projection(|store| {
            store.process_agent_request(request, Instant::now())
        })
    }
}
