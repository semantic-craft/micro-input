use super::inspector_editor_actions::fallback_unbridged_oai_action;
use super::*;
use crate::encoder_model_picker::{
    is_closed_confirmation, EncoderResult, EncoderRoute, EncoderStep, OverlayTransition,
};

impl WorkbenchStore {
    pub(super) fn route_board_input(
        &mut self,
        event: InputEvent,
        now: Instant,
    ) -> Option<HostActionReceipt> {
        if event.kind == InputEventKind::InputStreamGap {
            self.input_lost_session = Some(event.session_id);
            self.release_board_inputs(now);
            self.status_message = "输入流有缺口，已停止原目标动作，请重新连接".into();
            self.commit_runtime_update();
            return None;
        }
        if event.kind == InputEventKind::Released {
            return self.consume_physical_input_event(event, now);
        }
        if self.input_lost_session == Some(event.session_id)
            || self.hardware_event_tx.source_closed(event.session_id)
        {
            return None;
        }
        if self.six_layer_job.is_some() || self.six_layer_running.is_some() {
            return None;
        }
        if self.six_layer_state.installation.is_some() {
            if self.document_store.locked_profile_id().is_some() && event.action_eligible {
                return self.consume_physical_input_event(event, now);
            }
            return None;
        }
        if self.board_routing == BoardRouting::WaitingForFirstLayer {
            if event.ingress_sequence <= self.board_admit_after
                || !event.action_eligible
                || event.board_layer != Some(1)
                || event.kind != InputEventKind::Pressed
            {
                return None;
            }
            self.enter_board_first_layer();
        }
        match self.board_routing {
            BoardRouting::Legacy if event.board_layer.is_none() => {
                return self.consume_physical_input_event(event, now);
            }
            BoardRouting::Managed { layer } => {
                if event.ingress_sequence <= self.board_admit_after || !event.action_eligible {
                    return None;
                }
                let next = event.board_layer.filter(|value| (1..=3).contains(value))?;
                if event.kind == InputEventKind::Pressed {
                    if layer != next {
                        self.release_board_inputs(now);
                    }
                    self.board_routing = BoardRouting::Managed { layer: next };
                    let Some(target) = self
                        .legacy_host_profile_id(next)
                        .filter(|id| !self.is_protected_oai_profile(id))
                    else {
                        self.set_status_message("旧三层绑定缺失或属于原生应用，按键已暂停");
                        return None;
                    };
                    if layer != next
                        || self.resolved_active_profile_id().as_deref() != Some(target.as_str())
                    {
                        self.status_message = format!("板载三层已就绪 · 第 {next} 层");
                        if let Err(error) =
                            self.activate_legacy_board_layer(next, now, layer != next)
                        {
                            self.set_status_message(error.to_string());
                            return None;
                        }
                    }
                } else {
                    return None;
                }
                return self.consume_physical_input_event(event, now);
            }
            _ => {}
        }
        None
    }

    pub(super) fn release_board_inputs(&mut self, now: Instant) {
        self.update_now = now;
        self.cancel_physical_session_navigation();
        self.cancel_encoder_model_picker();
        self.radial_state.cancel();
        let stopped = self.live_executor.stop_owned_actions();
        let _ = self.finish_host_cleanup(stopped);
    }

    pub(crate) fn can_retry_host_cleanup(&self) -> bool {
        !self.ptt_controller.cleanup_confirmed
            || self.live_executor.has_unconfirmed_apple_fn_release()
            || matches!(self.system_lifecycle, SystemLifecycle::CleanupFailed(_))
    }

    pub(super) fn finalize_recovered_host_cleanup(&mut self) {
        if self.can_retry_host_cleanup() {
            return;
        }
        if self
            .six_layer_running
            .as_ref()
            .is_some_and(|running| running.is_retired())
        {
            self.six_layer_running = None;
            self.six_layer_view = None;
        }
        self.six_layer_auto_resume_attempts = 0;
        self.six_layer_next_auto_resume_at = None;
        self.try_auto_resume_six_layer(self.update_now);
    }

    pub fn retry_host_cleanup(&mut self) {
        let had_held_dictation = self.held_dictation.is_some();
        let stopped = self.live_executor.stop_owned_actions();
        let ok = self.finish_host_cleanup(stopped).is_ok();
        if ok && !had_held_dictation {
            self.status_message = "已完成宿主动作清理".to_string();
        }
        self.finalize_recovered_host_cleanup();
        self.commit_runtime_update();
    }

    pub(super) fn update_host_caution_from_receipt(
        &mut self,
        receipt: &HostActionReceipt,
        now: Instant,
    ) {
        if receipt.succeeded() {
            if self
                .host_caution
                .as_ref()
                .is_some_and(|c| !c.is_sticky_cleanup)
            {
                self.host_caution = None;
            }
        } else if receipt.outcome != "simulated" {
            let sticky_active = self
                .host_caution
                .as_ref()
                .is_some_and(|c| c.is_sticky_cleanup);
            if !sticky_active {
                self.host_caution = Some(HostActionCaution {
                    detail_code: receipt.detail.clone(),
                    is_sticky_cleanup: false,
                    expires_at: Some(now + HOST_CAUTION_TTL),
                });
            }
        }
    }

    pub(super) fn apply_host_action_receipt(
        &mut self,
        receipt: HostActionReceipt,
        binding_prefix: Option<&str>,
        now: Instant,
    ) {
        let localized_detail = crate::i18n::localize_managed_error_detail(
            &receipt.detail,
            mi_model::ResolvedLocale::ZhHans,
        );
        self.status_message = if let Some(binding_id) = binding_prefix {
            if receipt.succeeded() {
                format!("已触发 {binding_id} · {localized_detail}")
            } else {
                format!("未执行 {binding_id} · {localized_detail}")
            }
        } else {
            format!(
                "{} · {}",
                match receipt.outcome.as_str() {
                    "unconfirmed" => "动作读回未确认",
                    _ if receipt.succeeded() => "已执行",
                    _ => "未执行",
                },
                localized_detail
            )
        };
        self.update_host_caution_from_receipt(&receipt, now);
        self.record_host_action_receipt(receipt);
    }

    pub(super) fn finish_host_cleanup(
        &mut self,
        stopped: Result<(), String>,
    ) -> Result<(), String> {
        if self.held_dictation.is_some() {
            self.finish_dictation(stopped.clone());
        } else {
            self.ptt_controller.cancel();
            self.ptt_controller.cleanup_confirmed = stopped.is_ok();
        }
        match &stopped {
            Ok(()) => {
                if self.lifecycle_cleanup.is_none()
                    && !self.live_executor.has_unconfirmed_apple_fn_release()
                    && matches!(self.system_lifecycle, SystemLifecycle::CleanupFailed(_))
                {
                    self.lifecycle_epoch.fetch_add(1, Ordering::AcqRel);
                    self.system_lifecycle = SystemLifecycle::Awake;
                    self.v070_hardware.set_host_sleep_status("awake");
                }
                if !self.can_retry_host_cleanup()
                    && self
                        .host_caution
                        .as_ref()
                        .is_some_and(|c| c.is_sticky_cleanup)
                {
                    self.host_caution = None;
                }
            }
            Err(error) => {
                self.host_caution = Some(HostActionCaution {
                    detail_code: error.clone(),
                    is_sticky_cleanup: true,
                    expires_at: None,
                });
                let localized = crate::i18n::localize_managed_error_detail(
                    error,
                    mi_model::ResolvedLocale::ZhHans,
                );
                self.status_message = format!("原目标释放未确认 · {localized}");
            }
        }
        stopped
    }

    pub(super) fn finish_dictation(
        &mut self,
        stopped: Result<(), String>,
    ) -> Option<HostActionReceipt> {
        let held = self.held_dictation.as_ref()?.clone();
        self.ptt_controller.cancel();
        self.ptt_controller.cleanup_confirmed = stopped.is_ok();
        let (outcome, detail, status_message) = match stopped {
            Ok(()) => {
                self.held_dictation = None;
                if !self.can_retry_host_cleanup()
                    && self
                        .host_caution
                        .as_ref()
                        .is_some_and(|c| c.is_sticky_cleanup)
                {
                    self.host_caution = None;
                }
                let msg = format!(
                    "已结束原目标听写 ({}, {})",
                    held.input.binding_id, held.adapter
                );
                ("executed", msg.clone(), msg)
            }
            Err(error) => {
                self.host_caution = Some(HostActionCaution {
                    detail_code: error.clone(),
                    is_sticky_cleanup: true,
                    expires_at: None,
                });
                let localized = crate::i18n::localize_managed_error_detail(
                    &error,
                    mi_model::ResolvedLocale::ZhHans,
                );
                (
                    "unconfirmed",
                    format!("原目标听写停止未确认 · {error}"),
                    format!("原目标听写停止未确认 · {localized}"),
                )
            }
        };
        let receipt = HostActionReceipt {
            action_type: "agent_command".into(),
            binding_id: held.input.binding_id,
            profile_id: held.profile_id,
            target: held.adapter,
            outcome: outcome.into(),
            detail,
            text_byte_len: None,
            timestamp_ms: 0,
        };
        self.status_message = status_message;
        self.record_host_action_receipt(receipt.clone());
        self.commit_runtime_update();
        Some(receipt)
    }

    pub(super) fn record_host_action_receipt(&mut self, receipt: HostActionReceipt) {
        if let Some(audit_path) = env::var_os("MI_HOST_AUDIT_LOG") {
            let path = PathBuf::from(audit_path);
            let _ = receipt.append_to_audit_log(&path);
        }
        self.last_host_action_receipt = Some(receipt.clone());
        self.dispatched_receipts.push(receipt);
    }

    fn surface_for_binding(&self, binding_id: &str) -> Option<ControlSurfaceId> {
        let layout = self.current_bottom_row_layout();
        match binding_id {
            "AG00" => Some(ControlSurfaceId::Key0),
            "AG01" => Some(ControlSurfaceId::Key1),
            "AG02" => Some(ControlSurfaceId::Key2),
            "AG03" => Some(ControlSurfaceId::Key3),
            "AG04" => Some(ControlSurfaceId::Key4),
            "AG05" => Some(ControlSurfaceId::Key5),
            "AG06" | "ACT06" => Some(ControlSurfaceId::Key6),
            "AG07" | "ACT07" => Some(ControlSurfaceId::Key7),
            "AG08" | "ACT08" => Some(ControlSurfaceId::Key8),
            "AG09" | "ACT09" => Some(ControlSurfaceId::Key9),
            "AG10" | "ACT10" => Some(ControlSurfaceId::Key10),
            "AG11" | "ACT11" => Some(if layout.is_merged() {
                ControlSurfaceId::Key10
            } else {
                ControlSurfaceId::Key11
            }),
            "AG12" | "ACT12" => Some(ControlSurfaceId::Key12),
            "AG13" | "ENC_CC" => Some(ControlSurfaceId::EncoderCcw),
            "AG14" | "ENC_CW" => Some(ControlSurfaceId::EncoderCw),
            "ENC_CLK" => Some(ControlSurfaceId::EncoderPress),
            "AG15" | "AG16" | "AG17" | "AG18" => Some(ControlSurfaceId::Joystick),
            _ => None,
        }
    }

    fn resolve_physical_action(
        &self,
        profile_id: &str,
        binding_id: &str,
        layout: BottomRowLayout,
    ) -> Option<ResolvedHostAction> {
        let source_id = self.runtime_action_profile_id(profile_id)?;
        let doc = &self.document_store.host_store().draft.document;
        if let Some(resolved) = resolve_host_action_with_layout(
            doc,
            Some(source_id),
            binding_id,
            true,
            self.command_execution_enabled,
            layout,
        ) {
            return Some(resolved);
        }
        if source_id != profile_id {
            return None;
        }
        let profile = doc.editable.graph.profiles.get(source_id)?;
        fallback_unbridged_oai_action(&profile.name, binding_id, layout)
    }

    fn resolve_encoder_hold_physical_action(&self, profile_id: &str) -> Option<ResolvedHostAction> {
        let source_id = self.runtime_action_profile_id(profile_id)?;
        let doc = &self.document_store.host_store().draft.document;
        if let Some(resolved) = mi_model::resolve_encoder_hold_action(
            doc,
            Some(source_id),
            self.command_execution_enabled,
        ) {
            return Some(resolved);
        }
        if source_id != profile_id {
            return None;
        }
        let profile = doc.editable.graph.profiles.get(source_id)?;
        if profile.name.eq_ignore_ascii_case("Codex")
            && profile
                .layer_order
                .iter()
                .any(|lid| doc.is_protected_oai_layer(lid))
        {
            return Some(ResolvedHostAction::AgentCommand {
                adapter: "codex".to_string(),
                command: "search".to_string(),
            });
        }
        None
    }

    fn resolve_model_picker_target_adapter(
        &self,
        profile_id: &str,
        hold_action: Option<&ResolvedHostAction>,
    ) -> Option<String> {
        if let Some(ResolvedHostAction::AgentCommand { adapter, .. }) = hold_action {
            if matches!(adapter.as_str(), "antigravity" | "codex" | "dsh-desktop") {
                return Some(adapter.clone());
            }
        }
        let doc = &self.document_store.host_store().draft.document;
        if let Some(source_id) = self.runtime_action_profile_id(profile_id) {
            if let Some(profile) = doc.editable.graph.profiles.get(source_id) {
                if let Some(agent) = CanonicalAgent::from_profile_name(&profile.name) {
                    let mapped = match agent {
                        CanonicalAgent::Antigravity => Some("antigravity"),
                        CanonicalAgent::Codex => Some("codex"),
                        CanonicalAgent::DeepseekHarness => Some("dsh-desktop"),
                        _ => None,
                    };
                    if let Some(a) = mapped {
                        return Some(a.to_string());
                    }
                }
            }
        }
        if let Some(adapter) = self.active_desktop_agent_adapter() {
            if matches!(adapter.as_str(), "antigravity" | "codex" | "dsh-desktop") {
                return Some(adapter);
            }
        }
        if let Some(bundle) = self.foreground_bundle_id.as_deref() {
            if bundle == "com.google.antigravity" {
                return Some("antigravity".to_string());
            }
            if bundle == "com.openai.codex" {
                return Some("codex".to_string());
            }
            if bundle.starts_with("com.deepseek.dsh") {
                return Some("dsh-desktop".to_string());
            }
        }
        if hold_action.is_some_and(
            crate::encoder_model_picker::ModelPickerCommand::is_open_model_picker_action,
        ) {
            return Some("antigravity".to_string());
        }
        None
    }

    pub(super) fn fire_due_encoder_hold(
        &mut self,
        session_id: u64,
        hold_generation: u64,
        now: Instant,
    ) -> Option<HostActionReceipt> {
        self.fire_due_encoder_hold_with_commit(session_id, hold_generation, now, true)
            .0
    }

    pub(super) fn fire_due_encoder_hold_with_commit(
        &mut self,
        session_id: u64,
        hold_generation: u64,
        now: Instant,
        commit: bool,
    ) -> (Option<HostActionReceipt>, bool) {
        if self.system_lifecycle != SystemLifecycle::Awake
            || !self.document_store.host_execution_enabled()
        {
            return (None, false);
        }
        let Some(current) = self.encoder_model_picker.hold_state() else {
            return (None, false);
        };
        if current.session_id != session_id || current.hold_generation != hold_generation {
            return (None, false);
        }
        if self
            .device_session
            .as_ref()
            .is_some_and(|s| s.id != session_id || s.is_disconnected())
            || self.encoder_profile_changed(self.resolved_active_profile_id().as_deref())
        {
            self.cancel_encoder_model_picker();
            if commit {
                self.commit_runtime_update();
            }
            return (None, !commit);
        }
        let step = self.encoder_model_picker.timer(now);
        if matches!(step, EncoderStep::Consumed) {
            return (None, false);
        }
        (
            self.run_encoder_step(step, "", "ENC_CLK", session_id, now, commit),
            !commit,
        )
    }

    fn encoder_profile_changed(&self, current: Option<&str>) -> bool {
        self.encoder_model_picker
            .hold_route()
            .is_some_and(|route| current.is_some_and(|id| !id.is_empty() && id != route.profile_id))
    }

    fn format_overlay_status_message(
        kind: crate::encoder_model_picker::EncoderOverlayKind,
        detail: &str,
    ) -> String {
        match kind {
            crate::encoder_model_picker::EncoderOverlayKind::ModelPicker => {
                format!("已弹出模型选择页 · 左右旋转选模型，短按确认 ({detail})")
            }
            crate::encoder_model_picker::EncoderOverlayKind::SearchConversations => {
                format!("已打开搜索会话 · 上下旋转选择会话，短按确认 ({detail})")
            }
            crate::encoder_model_picker::EncoderOverlayKind::SubagentPicker => {
                format!("已打开 Subagent 选择 · 上下旋转选择，短按打开 ({detail})")
            }
        }
    }

    pub(super) fn run_encoder_step(
        &mut self,
        step: EncoderStep,
        profile: &str,
        binding: &str,
        session_id: u64,
        now: Instant,
        commit: bool,
    ) -> Option<HostActionReceipt> {
        // The executor borrows the store. Restore the picker before publishing the update.
        let mut picker = std::mem::take(&mut self.encoder_model_picker);
        let result = picker.run(step, now, |profile, action| {
            self.execute_resolved_physical_action_with_session_commit(
                profile,
                binding,
                session_id,
                action.clone(),
                false,
            )
        });
        let (receipt, transition) = match result {
            EncoderResult::Slot => {
                let layout = self.current_bottom_row_layout();
                if let Some(action) = self.resolve_physical_action(profile, binding, layout) {
                    if picker.is_active(now) {
                        picker.cancel();
                    }
                    let adapter = self
                        .resolve_model_picker_target_adapter(profile, Some(&action))
                        .or_else(|| self.active_desktop_agent_adapter());
                    picker.run_slot(
                        EncoderRoute {
                            profile_id: profile.into(),
                            layer: 0,
                            bundle_id: None,
                        },
                        binding,
                        action,
                        adapter.as_deref(),
                        now,
                        |action| {
                            self.execute_resolved_physical_action_with_session_commit(
                                profile,
                                binding,
                                session_id,
                                action.clone(),
                                false,
                            )
                        },
                    )
                } else {
                    self.status_message = format!("已按下 {binding}（当前槽位未绑定动作）");
                    (None, OverlayTransition::None)
                }
            }
            EncoderResult::Handled(receipt, transition) => (receipt, transition),
        };
        self.encoder_model_picker = picker;
        if let (OverlayTransition::Entered(kind), Some(r)) = (transition, &receipt) {
            self.status_message = Self::format_overlay_status_message(kind, &r.detail);
        }
        if commit {
            self.commit_runtime_update();
        }
        receipt
    }

    pub fn consume_physical_input_event(
        &mut self,
        event: InputEvent,
        now: Instant,
    ) -> Option<HostActionReceipt> {
        if self.system_lifecycle != SystemLifecycle::Awake {
            return None;
        }
        self.update_now = now;
        if event.kind == InputEventKind::InputStreamGap {
            self.input_lost_session = Some(event.session_id);
            self.release_board_inputs(now);
            self.commit_runtime_update();
            return None;
        }
        if event.kind != InputEventKind::Released
            && (self.input_lost_session == Some(event.session_id)
                || self.hardware_event_tx.source_closed(event.session_id))
        {
            return None;
        }
        let profile_id = self.resolved_active_profile_id();
        if event.kind != InputEventKind::Released
            && profile_id
                .as_ref()
                .is_none_or(|id| self.runtime_action_profile_id(id).is_none())
        {
            return None;
        }
        if let Some(pos) = event.radial_position {
            if self.radial_state.enabled() {
                let outcome = self.consume_radial_input(
                    RadialInputEvent::Position {
                        session_id: event.session_id,
                        ingress_seq: event.ingress_sequence,
                        sample: RadialPositionSample {
                            angle_turns: pos.angle_turns,
                            distance: pos.distance,
                        },
                        admitted: true,
                    },
                    now,
                );
                if outcome.consumed && event.kind == InputEventKind::UnknownNotification {
                    return outcome.dispatched_receipt;
                }
                if let Some(receipt) = outcome.dispatched_receipt {
                    return Some(receipt);
                }
            }
        }

        let binding_id = event.binding_id.clone()?;
        if event.kind != InputEventKind::Released
            && (!event.action_eligible
                || self.input_lost_session == Some(event.session_id)
                || self.live_executor.has_unconfirmed_apple_fn_release()
                || !self.ptt_controller.cleanup_confirmed)
        {
            return None;
        }

        let profile_id = profile_id.unwrap_or_default();

        match event.kind {
            InputEventKind::Released => {
                if binding_id == "ENC_CLK" {
                    let deferred = self.encoder_model_picker.hold_state().is_some();
                    if deferred
                        && (!self.document_store.host_execution_enabled()
                            || self.encoder_profile_changed(Some(&profile_id)))
                    {
                        self.cancel_encoder_model_picker();
                        self.commit_runtime_update();
                        return None;
                    }
                    let step = self.encoder_model_picker.release(event.session_id, now);
                    if deferred {
                        return self.run_encoder_step(
                            step,
                            &profile_id,
                            &binding_id,
                            event.session_id,
                            now,
                            true,
                        );
                    }
                }
                let input = HeldInputId {
                    session_id: event.session_id,
                    binding_id: binding_id.clone(),
                };
                if let Some(receipt) = self.live_executor.handle_apple_fn_release(&input) {
                    let localized_detail = crate::i18n::localize_managed_error_detail(
                        &receipt.detail,
                        mi_model::ResolvedLocale::ZhHans,
                    );
                    self.status_message = format!("已释放 {binding_id} · {localized_detail}");
                    if self.live_executor.has_unconfirmed_apple_fn_release() {
                        self.host_caution = Some(HostActionCaution {
                            detail_code: "blocked:unconfirmed_apple_fn_release".into(),
                            is_sticky_cleanup: true,
                            expires_at: None,
                        });
                    } else {
                        self.update_host_caution_from_receipt(&receipt, now);
                    }
                    self.record_host_action_receipt(receipt.clone());
                    self.commit_runtime_update();
                    return Some(receipt);
                }
                if self
                    .held_dictation
                    .as_ref()
                    .is_some_and(|held| held.input == input)
                {
                    let stopped = if self.config.isolated {
                        Ok(())
                    } else {
                        self.live_executor.stop_owned_dictations()
                    };
                    return self.finish_dictation(stopped);
                }
                None
            }
            InputEventKind::Pressed => {
                if self.radial_state.enabled() {
                    let radial_outcome = self.consume_radial_input(
                        RadialInputEvent::KeyPress {
                            session_id: event.session_id,
                            ingress_seq: event.ingress_sequence,
                            binding_id: binding_id.clone(),
                            admitted: true,
                        },
                        now,
                    );
                    if radial_outcome.consumed {
                        return radial_outcome.dispatched_receipt;
                    }
                }

                let inspector_search_active = !self.action_search_query.trim().is_empty()
                    || !self.keycap_search_query.trim().is_empty()
                    || self.shortcut_recorder.is_recording;
                if !inspector_search_active {
                    if let Some(surface) = self.surface_for_binding(&binding_id) {
                        self.selected_surface = surface;
                        let slot = self.effective_slot_for_surface(surface);
                        self.selected_binding_slot = Some(slot);
                    }
                    match binding_id.as_str() {
                        "AG15" => self.selected_joystick_direction = JoystickDirection8::North,
                        "AG16" => self.selected_joystick_direction = JoystickDirection8::West,
                        "AG17" => self.selected_joystick_direction = JoystickDirection8::South,
                        "AG18" => self.selected_joystick_direction = JoystickDirection8::East,
                        _ => {}
                    }
                }

                if !self.document_store.host_execution_enabled() {
                    self.status_message = format!("已按下 {binding_id}（已暂停软件按键映射）");
                    self.commit_runtime_update();
                    return None;
                }

                self.encoder_model_picker.expire_if_idle(now);

                let step = if binding_id == "ENC_CLK" {
                    let hold_action = self.resolve_encoder_hold_physical_action(&profile_id);
                    let adapter =
                        self.resolve_model_picker_target_adapter(&profile_id, hold_action.as_ref());
                    let timed = hold_action.is_some();
                    let step = self.encoder_model_picker.press(
                        event.session_id,
                        now,
                        EncoderRoute {
                            profile_id: profile_id.clone(),
                            layer: 0,
                            bundle_id: None,
                        },
                        hold_action,
                        adapter.as_deref(),
                        (),
                    );
                    if timed {
                        let tx = self.hardware_event_tx.clone();
                        let session_id = event.session_id;
                        let hold_generation = self
                            .encoder_model_picker
                            .hold_state()
                            .unwrap()
                            .hold_generation;
                        self.tokio_runtime.spawn(async move {
                            tokio::time::sleep(crate::encoder_model_picker::ENCODER_HOLD_THRESHOLD)
                                .await;
                            let _ = tx.send(HardwareLoopEvent::EncoderHoldTimer {
                                session_id,
                                hold_generation,
                            });
                        });
                    }
                    step
                } else if matches!(
                    binding_id.as_str(),
                    "AG13" | "ENC_CC" | "ENC_CCW" | "AG14" | "ENC_CW"
                ) {
                    let adapter = self
                        .resolve_model_picker_target_adapter(&profile_id, None)
                        .or_else(|| self.active_desktop_agent_adapter());
                    self.encoder_model_picker.turn(
                        matches!(binding_id.as_str(), "AG14" | "ENC_CW"),
                        now,
                        &profile_id,
                        adapter.as_deref().unwrap_or("antigravity"),
                    )
                } else {
                    if !matches!(binding_id.as_str(), "AG15" | "AG16" | "AG17" | "AG18")
                        && self.encoder_model_picker.is_active(now)
                    {
                        self.cancel_encoder_model_picker();
                    }
                    EncoderStep::Slot
                };
                self.run_encoder_step(step, &profile_id, &binding_id, event.session_id, now, true)
            }
            _ => None,
        }
    }

    pub(super) fn execute_resolved_physical_action_with_session_commit(
        &mut self,
        profile_id: &str,
        binding_id: &str,
        session_id: u64,
        mut action: ResolvedHostAction,
        commit: bool,
    ) -> Option<HostActionReceipt> {
        if let ResolvedHostAction::Shortcut {
            key_code,
            modifiers,
            target_bundle_id,
            ..
        } = &action
        {
            if *key_code == APPLE_FN_KEY_CODE && modifiers.is_empty() {
                let target = target_bundle_id.as_deref().unwrap_or("frontmost-editor");
                if let Some(receipt) = self.live_executor.handle_apple_fn_press(
                    &HeldInputId {
                        session_id,
                        binding_id: binding_id.to_string(),
                    },
                    profile_id,
                    target,
                ) {
                    let now = self.update_now;
                    self.apply_host_action_receipt(receipt.clone(), Some(binding_id), now);
                    if commit {
                        self.commit_runtime_update();
                    }
                    return Some(receipt);
                }
                return None;
            }
        }

        if let ResolvedHostAction::AgentCommand { adapter, command } = &mut action {
            if matches!(adapter.as_str(), "host" | "active-agent")
                && !mi_model::is_host_mouse_command(command)
            {
                *adapter = if command.starts_with("model-picker")
                    || command.starts_with("search-")
                    || command == "model"
                    || command == "search"
                {
                    self.resolve_model_picker_target_adapter(profile_id, None)
                        .or_else(|| self.active_desktop_agent_adapter())
                        .unwrap_or_else(|| "antigravity".to_string())
                } else {
                    self.active_desktop_agent_adapter()
                        .unwrap_or_else(|| "antigravity".to_string())
                };
            }
            if let Some(command) =
                NavigationCommand::from_action(&ResolvedHostAction::AgentCommand {
                    adapter: adapter.clone(),
                    command: command.clone(),
                })
            {
                self.request_navigation_command_with_commit(
                    command,
                    None,
                    Some(NavigationInputLease::Vendor(session_id)),
                    profile_id.to_string(),
                    binding_id.to_string(),
                    commit,
                );
                return None;
            }
            if command == "push-to-talk" {
                let resolved_adapter = adapter.clone();
                if self.held_dictation.is_some() {
                    return None;
                }
                let started = if self.config.isolated {
                    Ok(())
                } else {
                    self.live_executor.start_owned_dictation(&resolved_adapter)
                };
                let uncertain = started
                    .as_ref()
                    .is_err_and(|error| error.starts_with("unconfirmed:"));
                self.ptt_controller.is_active = started.is_ok();
                self.ptt_controller.cleanup_confirmed = !uncertain;
                if started.is_ok() || uncertain {
                    self.held_dictation = Some(HeldDictation {
                        input: HeldInputId {
                            session_id,
                            binding_id: binding_id.to_string(),
                        },
                        profile_id: profile_id.to_string(),
                        adapter: resolved_adapter.clone(),
                    });
                }
                let (outcome, detail) = match started {
                    Ok(()) => (
                        if self.config.isolated {
                            "simulated"
                        } else {
                            "executed"
                        },
                        format!("{resolved_adapter}/push-to-talk"),
                    ),
                    Err(error) => (if uncertain { "unconfirmed" } else { "blocked" }, error),
                };
                let receipt = HostActionReceipt {
                    action_type: "agent_command".into(),
                    binding_id: binding_id.to_string(),
                    detail: detail.clone(),
                    outcome: outcome.into(),
                    profile_id: profile_id.to_string(),
                    target: resolved_adapter,
                    text_byte_len: None,
                    timestamp_ms: 0,
                };
                let localized_detail = crate::i18n::localize_managed_error_detail(
                    &detail,
                    mi_model::ResolvedLocale::ZhHans,
                );
                self.status_message = if self.ptt_controller.is_active {
                    format!("正在按住语音 ({binding_id})…")
                } else {
                    format!("听写未启动 · {localized_detail}")
                };
                if uncertain {
                    self.host_caution = Some(HostActionCaution {
                        detail_code: receipt.detail.clone(),
                        is_sticky_cleanup: true,
                        expires_at: None,
                    });
                } else {
                    self.update_host_caution_from_receipt(&receipt, self.update_now);
                }
                self.record_host_action_receipt(receipt.clone());
                if commit {
                    self.commit_runtime_update();
                }
                return Some(receipt);
            }
        }

        let receipt = if self.config.isolated {
            mi_macos::SimulatedHostActionExecutor::new().execute(profile_id, binding_id, &action)
        } else {
            self.live_executor.execute(profile_id, binding_id, &action)
        };
        if is_closed_confirmation(&receipt) {
            return Some(receipt);
        }

        if let ResolvedHostAction::OpenApp { bundle_id } = &action {
            if receipt.succeeded() {
                self.navigation_history
                    .visit(NavigationPlace::app(bundle_id.clone()));
            }
        }

        let now = self.update_now;
        self.apply_host_action_receipt(receipt.clone(), Some(binding_id), now);
        if commit {
            self.commit_runtime_update();
        }
        Some(receipt)
    }
}
