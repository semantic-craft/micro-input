use super::projection::bundle_id_for_place;
use super::*;

impl WorkbenchStore {
    pub fn update_screen_context(
        &mut self,
        screen: ScreenGeometry,
        cursor: ScreenPoint,
        main_window_active: bool,
        now: Instant,
    ) {
        self.update_now = now;
        self.screen_geometry = screen;
        self.last_cursor_position = cursor;
        self.overlay_controller
            .set_main_workbench_window_active(main_window_active);
        self.overlay_controller.expire_notice_if_due(now);
        self.commit_runtime_update();
    }

    pub fn set_main_workbench_window_active(&mut self, active: bool) {
        let previous_visibility = self.overlay_controller.visibility().clone();
        self.overlay_controller
            .set_main_workbench_window_active(active);
        if self.overlay_controller.visibility() != &previous_visibility {
            self.commit_runtime_update();
        } else {
            self.commit_local_update();
        }
    }

    pub fn expire_overlay_if_due(&mut self, now: Instant) -> bool {
        self.update_now = now;
        let expired = self.overlay_controller.expire_notice_if_due(now);
        if expired {
            self.commit_runtime_update();
        }
        expired
    }

    pub fn set_radial_menu_enabled(&mut self, enabled: bool) {
        self.radial_state.set_enabled(enabled);
        self.commit_runtime_update();
    }

    pub fn set_radial_confirm_mode(&mut self, mode: RadialConfirmMode) {
        self.radial_state.set_confirm_mode(mode);
        self.commit_runtime_update();
    }

    pub fn set_radial_input_readiness(&mut self, readiness: RadialInputReadiness) {
        self.radial_readiness = readiness;
        if readiness != RadialInputReadiness::Ready {
            self.radial_state.cancel();
        }
        self.commit_runtime_update();
    }

    pub fn apply_radial_preset(&mut self, preset: RadialPresetKind) {
        self.radial_slot_configs = RadialSlotConfig::for_preset(preset);
        self.radial_state.cancel();
        self.commit_runtime_update();
    }

    pub fn set_radial_slot_configs(&mut self, configs: [RadialSlotConfig; RADIAL_SECTOR_COUNT]) {
        self.radial_slot_configs = configs;
        self.radial_state.cancel();
        self.commit_runtime_update();
    }

    pub fn set_radial_slot_config(&mut self, sector: SectorIndex, config: RadialSlotConfig) {
        self.radial_slot_configs[sector.as_usize()] = config;
        self.radial_state.cancel();
        self.commit_runtime_update();
    }

    pub fn resolve_current_radial_slots(&self) -> [RadialSlot; RADIAL_SECTOR_COUNT] {
        self.projection_inputs().resolve_current_radial_slots()
    }

    fn execute_radial_intent(
        &mut self,
        session: &RadialMenuSession,
        intent: &RadialIntent,
    ) -> HostActionReceipt {
        let executor = Arc::clone(&self.live_executor);
        let isolated = self.config.isolated;
        self.execute_radial_intent_using(session, intent, move |profile, action| {
            if isolated {
                mi_macos::SimulatedHostActionExecutor::new().execute(profile, "radial-menu", action)
            } else {
                executor.execute(profile, "radial-menu", action)
            }
        })
    }

    pub(super) fn execute_radial_intent_using(
        &mut self,
        session: &RadialMenuSession,
        intent: &RadialIntent,
        execute: impl FnOnce(&str, &ResolvedHostAction) -> HostActionReceipt,
    ) -> HostActionReceipt {
        let profile_id = session.route.profile_id.clone().unwrap_or_default();
        let local_receipt = |outcome: &str, detail: &str| HostActionReceipt {
            action_type: "cheat_sheet".into(),
            binding_id: "radial-menu".into(),
            detail: detail.into(),
            outcome: outcome.into(),
            profile_id: profile_id.clone(),
            target: "micro-input".into(),
            text_byte_len: None,
            timestamp_ms: 0,
        };
        let previous_history = self.navigation_history.clone();
        let active_rex = self.projection_inputs().is_rex_starter_active();
        let action = match intent {
            RadialIntent::CheatSheet => {
                let sheet = self.build_cheat_sheet_projection();
                self.overlay_controller.show_cheat_sheet(
                    sheet,
                    &self.screen_geometry,
                    self.last_cursor_position,
                );
                let receipt = local_receipt("executed", "已显示当前宿主配置的按键速查");
                self.update_host_caution_from_receipt(&receipt, self.update_now);
                self.record_host_action_receipt(receipt.clone());
                return receipt;
            }
            RadialIntent::OpenApp { bundle_id } => ResolvedHostAction::OpenApp {
                bundle_id: bundle_id.clone(),
            },
            RadialIntent::Prompt {
                text,
                adapter,
                submit,
            } => ResolvedHostAction::AgentCommand {
                adapter: adapter
                    .clone()
                    .or_else(|| self.active_desktop_agent_adapter())
                    .unwrap_or_else(|| "host".into()),
                command: format!(
                    "{}:{text}",
                    if *submit { "submit-prompt" } else { "prompt" }
                ),
            },
            RadialIntent::Stop { .. } if active_rex => {
                let Some(target) = &session.rex_stop_target else {
                    let receipt = local_receipt("blocked", "rex_block_unavailable");
                    self.update_host_caution_from_receipt(&receipt, self.update_now);
                    self.record_host_action_receipt(receipt.clone());
                    return receipt;
                };
                ResolvedHostAction::AgentCommand {
                    adapter: "rex".into(),
                    command: format!("stop:{target}"),
                }
            }
            RadialIntent::Submit { adapter } | RadialIntent::Stop { adapter } => {
                ResolvedHostAction::AgentCommand {
                    adapter: adapter
                        .clone()
                        .or_else(|| self.active_desktop_agent_adapter())
                        .unwrap_or_else(|| "host".into()),
                    command: if matches!(intent, RadialIntent::Submit { .. }) {
                        "submit"
                    } else {
                        "deny"
                    }
                    .into(),
                }
            }
            RadialIntent::NavigateBack | RadialIntent::NavigateForward if active_rex => {
                ResolvedHostAction::AgentCommand {
                    adapter: "rex".into(),
                    command: if matches!(intent, RadialIntent::NavigateBack) {
                        "history-back"
                    } else {
                        "history-forward"
                    }
                    .into(),
                }
            }
            RadialIntent::NavigateBack | RadialIntent::NavigateForward => {
                let applications = &self.applications;
                let available = |place: &NavigationPlace| {
                    applications
                        .get(bundle_id_for_place(place))
                        .copied()
                        .unwrap_or(false)
                };
                let entry = if matches!(intent, RadialIntent::NavigateBack) {
                    self.navigation_history.back(available)
                } else {
                    self.navigation_history.forward(available)
                };
                let Some(entry) = entry else {
                    let mut receipt = local_receipt("blocked", "没有可打开的历史目标");
                    receipt.action_type = "open_app".into();
                    receipt.target = "navigation".into();
                    self.update_host_caution_from_receipt(&receipt, self.update_now);
                    self.record_host_action_receipt(receipt.clone());
                    return receipt;
                };
                ResolvedHostAction::OpenApp {
                    bundle_id: bundle_id_for_place(&entry).into(),
                }
            }
        };
        let mut receipt = execute(&profile_id, &action);
        if matches!(intent, RadialIntent::Prompt { .. }) {
            receipt.action_type = "paste_text".into();
        }
        if !receipt.succeeded() {
            self.navigation_history = previous_history;
        }
        self.update_host_caution_from_receipt(&receipt, self.update_now);
        self.record_host_action_receipt(receipt.clone());
        receipt
    }

    pub fn consume_radial_input(
        &mut self,
        event: RadialInputEvent,
        now: Instant,
    ) -> RadialConsumeOutcome {
        self.update_now = now;
        if self.system_lifecycle != SystemLifecycle::Awake || !self.radial_state.enabled() {
            return RadialConsumeOutcome {
                consumed: false,
                confirmed_intent: None,
                dispatched_receipt: None,
            };
        }

        if let RadialInputEvent::EscapeKeyDown { key_code } = event {
            if key_code == ESCAPE_KEY_CODE && self.radial_state.session().is_some() {
                self.radial_state.cancel();
                self.commit_runtime_update();
                return RadialConsumeOutcome {
                    consumed: true,
                    confirmed_intent: None,
                    dispatched_receipt: None,
                };
            }
            return RadialConsumeOutcome {
                consumed: false,
                confirmed_intent: None,
                dispatched_receipt: None,
            };
        }

        let is_position = matches!(event, RadialInputEvent::Position { .. });
        let is_enc_clk = matches!(
            &event,
            RadialInputEvent::KeyPress { binding_id, .. } if binding_id == "ENC_CLK"
        );
        let captured_confirm = self.radial_state.captures_confirm() && is_enc_clk;

        let gates_ok = self.system_lifecycle == SystemLifecycle::Awake
            && self.document_store.host_execution_enabled()
            && self.live_executor.with_host_lease(|lease| {
                !lease.dictation_active() && !lease.has_unconfirmed_cleanup()
            })
            && self.radial_readiness == RadialInputReadiness::Ready
            && self.resolved_active_profile_id().is_some();

        if !gates_ok {
            self.radial_state.cancel();
            self.commit_runtime_update();
            return RadialConsumeOutcome {
                consumed: is_position || captured_confirm,
                confirmed_intent: None,
                dispatched_receipt: None,
            };
        }

        let current_route = self.current_radial_route_stamp();
        let event_session_id = match &event {
            RadialInputEvent::Position { session_id, .. }
            | RadialInputEvent::KeyPress { session_id, .. } => *session_id,
            RadialInputEvent::EscapeKeyDown { .. } => 0,
        };

        if let Some(active_session) = self.radial_state.session() {
            if active_session.input_session != event_session_id
                || active_session.route != current_route
            {
                self.radial_state.cancel();
                self.commit_runtime_update();
                if captured_confirm {
                    return RadialConsumeOutcome {
                        consumed: true,
                        confirmed_intent: None,
                        dispatched_receipt: None,
                    };
                }
            }
        }

        match event {
            RadialInputEvent::Position {
                session_id,
                sample,
                admitted,
                ..
            } => {
                if !admitted {
                    self.radial_state.cancel();
                    self.commit_runtime_update();
                    return RadialConsumeOutcome {
                        consumed: true,
                        confirmed_intent: None,
                        dispatched_receipt: None,
                    };
                }
                let mut slots = self.resolve_current_radial_slots();
                let locale = self.projection_inputs().resolved_locale;
                let rex_executor = self
                    .projection_inputs()
                    .is_rex_starter_active()
                    .then(|| Arc::clone(&self.live_executor));
                let anchor_frame = PassivePanelFrameSpec::for_radial(
                    self.last_cursor_position,
                    &self.screen_geometry,
                )
                .frame;
                let confirmed = self.radial_state.update(sample, now, || {
                    let rex_stop_target = rex_executor.and_then(|executor| {
                        slots[6].intent.as_ref()?;
                        let target = executor.capture_rex_stop_target();
                        if target.is_none() {
                            slots[6].intent = None;
                            slots[6].unavailable_reason =
                                Some(crate::i18n::tr("Rex 未确认正在工作的目标", locale).into());
                        }
                        target
                    });
                    Some(RadialMenuSession {
                        input_session: session_id,
                        route: current_route,
                        slots,
                        selected: None,
                        anchor_frame,
                        rex_stop_target,
                    })
                });
                if let Some((confirmed_session, intent)) = confirmed {
                    let receipt = self.execute_radial_intent(&confirmed_session, &intent);
                    self.commit_runtime_update();
                    return RadialConsumeOutcome {
                        consumed: true,
                        confirmed_intent: Some(intent),
                        dispatched_receipt: Some(receipt),
                    };
                }
                self.commit_runtime_update();
                RadialConsumeOutcome {
                    consumed: true,
                    confirmed_intent: None,
                    dispatched_receipt: None,
                }
            }
            RadialInputEvent::KeyPress {
                binding_id,
                admitted,
                ..
            } => {
                if binding_id == "ENC_CLK" && self.radial_state.captures_confirm() {
                    if admitted {
                        if let Some((confirmed_session, intent)) = self.radial_state.confirm() {
                            let receipt = self.execute_radial_intent(&confirmed_session, &intent);
                            self.commit_runtime_update();
                            return RadialConsumeOutcome {
                                consumed: true,
                                confirmed_intent: Some(intent),
                                dispatched_receipt: Some(receipt),
                            };
                        }
                    }
                    self.commit_runtime_update();
                    return RadialConsumeOutcome {
                        consumed: true,
                        confirmed_intent: None,
                        dispatched_receipt: None,
                    };
                }
                if self.radial_state.session().is_some() {
                    self.radial_state.cancel();
                    self.commit_runtime_update();
                }
                RadialConsumeOutcome {
                    consumed: false,
                    confirmed_intent: None,
                    dispatched_receipt: None,
                }
            }
            RadialInputEvent::EscapeKeyDown { .. } => RadialConsumeOutcome {
                consumed: false,
                confirmed_intent: None,
                dispatched_receipt: None,
            },
        }
    }

    pub fn dispatch_radial_overlay_action(
        &mut self,
        action: RadialOverlayAction,
    ) -> Result<Option<HostActionReceipt>, WorkbenchError> {
        self.require_awake()?;
        match action {
            RadialOverlayAction::CancelEscape => {
                self.radial_state.cancel();
                self.commit_runtime_update();
                Ok(None)
            }
            RadialOverlayAction::SelectSector(sector) => {
                self.radial_state
                    .select_sector_in_place(sector, self.update_now);
                self.commit_runtime_update();
                Ok(None)
            }
            RadialOverlayAction::ConfirmSelected => {
                let outcome = self
                    .radial_state
                    .confirm()
                    .map(|(session, intent)| self.execute_radial_intent(&session, &intent));
                self.commit_runtime_update();
                Ok(outcome)
            }
        }
    }

    pub fn dispatch_overlay_action(
        &mut self,
        action: HostOverlayAction,
    ) -> Result<(), WorkbenchError> {
        match action {
            HostOverlayAction::CloseCheatSheet => {
                self.overlay_controller.hide();
                self.commit_runtime_update();
                Ok(())
            }
            HostOverlayAction::ToggleCheatSheet => {
                let sheet = self.build_cheat_sheet_projection();
                self.overlay_controller.toggle_cheat_sheet(
                    sheet,
                    &self.screen_geometry,
                    self.last_cursor_position,
                );
                self.commit_runtime_update();
                Ok(())
            }
        }
    }
}
