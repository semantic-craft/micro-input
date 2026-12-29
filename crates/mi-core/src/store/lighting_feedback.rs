use super::state::usb::sync_hardware_lighting_to_session;
use super::*;

impl WorkbenchStore {
    pub(crate) fn six_layer_slot_snapshots(
        &self,
        acks: &BTreeMap<String, String>,
    ) -> (
        [crate::lighting_arbiter::FourAppSlotSnapshot; SLOT_COUNT],
        [crate::lighting_arbiter::FourAppSlotSnapshot; SLOT_COUNT],
        [crate::lighting_arbiter::FourAppSlotSnapshot; SLOT_COUNT],
        u8,
    ) {
        let empty_snapshot = || crate::lighting_arbiter::FourAppSlotSnapshot {
            app: String::new(),
            title: String::new(),
            status: "idle".to_string(),
            place: None,
            watermark: String::new(),
        };
        let preferred_layer = self
            .six_layer_running
            .as_ref()
            .map(|r| r.observed_layer.load(Ordering::Acquire))
            .filter(|l| (1..=3).contains(l))
            .unwrap_or(2);
        let Some(plan) = self
            .six_layer_running
            .as_ref()
            .map(|r| &r.installation.plan)
            .or_else(|| self.six_layer_state.installation.as_ref().map(|i| &i.plan))
        else {
            return (
                std::array::from_fn(|_| empty_snapshot()),
                std::array::from_fn(|_| empty_snapshot()),
                std::array::from_fn(|_| empty_snapshot()),
                preferred_layer,
            );
        };
        let ctx = crate::six_layer_runtime::RoutingContext {
            mode: self.build_six_layer_routing_mode(),
            bundle_id: self.foreground_bundle_id.clone(),
        };
        let ag_snapshots = self.slot_table.lighting_snapshots(acks);
        let codex_snapshots = self.codex_slot_table.lighting_snapshots(acks);
        let unified_snapshots = self
            .session_navigation
            .unified_slot_table
            .lighting_snapshots(acks);
        let snapshots_for_layer = |control_layer: u8| {
            std::array::from_fn(|slot_idx| {
                let Some((profile_id, action)) = ctx.resolve_control(plan, control_layer, slot_idx)
                else {
                    return empty_snapshot();
                };
                let ResolvedHostAction::AgentCommand { adapter, command } = action else {
                    return empty_snapshot();
                };
                let Some(target_idx) = command
                    .strip_prefix("slot-open:")
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|&idx| idx < SLOT_COUNT)
                else {
                    return empty_snapshot();
                };
                if adapter == "unified-inbox" {
                    return unified_snapshots[target_idx].clone();
                }
                let source = if adapter == "codex" {
                    LiveSessionSource::Codex
                } else {
                    self.source_for_profile_id(profile_id)
                };
                match source {
                    LiveSessionSource::Codex => codex_snapshots[target_idx].clone(),
                    LiveSessionSource::Antigravity => ag_snapshots[target_idx].clone(),
                }
            })
        };
        (
            snapshots_for_layer(1),
            snapshots_for_layer(2),
            snapshots_for_layer(3),
            preferred_layer,
        )
    }

    pub fn refresh_four_app_lighting(&mut self) {
        let acks = self.lighting_arbiter.acknowledged_watermarks.clone();
        let radar = if self.effective_unified_inbox() {
            let (urgent_count, has_error, load_tier) =
                crate::agent_inbox_bus::AgentInboxBus::summarize_table(
                    &self.session_navigation.unified_slot_table,
                    &acks,
                );
            Some(crate::lighting_arbiter::UnifiedInboxRadarState {
                urgent_count,
                has_error,
                load_tier,
            })
        } else {
            None
        };
        self.lighting_arbiter.set_unified_inbox_radar(radar);
        let dictation_active =
            self.ptt_controller.is_active || self.live_executor.dictation_active();
        let snapshots = self.active_slot_table().lighting_snapshots(&acks);
        let live_phase = self.derive_live_lighting_phase(&acks);
        let is_protected = self.is_active_lighting_protected();
        let preview_busy = self.is_lighting_preview_busy();
        let is_split = self.current_bottom_row_layout() == BottomRowLayout::Split;
        let six_layer_mode =
            self.six_layer_state.installation.is_some() || self.six_layer_running.is_some();
        if six_layer_mode {
            let result = self.lighting_arbiter.recompute_feedback(
                live_phase,
                &snapshots,
                dictation_active,
                is_protected,
                preview_busy,
                is_split,
            );
            if result == LightingUpdateResult::DeviceBusy {
                self.lighting_arbiter.invalidate_hardware_cache();
            } else {
                let (l1_slots, l2_slots, l3_slots, preferred_layer) =
                    self.six_layer_slot_snapshots(&acks);
                let running = &self.six_layer_running;
                let _ = self.lighting_arbiter.sync_six_layer_hardware_for_layers(
                    &l1_slots,
                    &l2_slots,
                    &l3_slots,
                    preferred_layer,
                    |digest, entries| {
                        Ok(running
                            .as_ref()
                            .and_then(|r| r.queue_session_lighting(digest, entries)))
                    },
                );
            }
            self.sync_v070_session_sa_rgb();
            return;
        }
        let verified_session = self
            .device_session
            .as_ref()
            .filter(|_| self.hardware_rpc_verified)
            .filter(|s| !s.is_disconnected())
            .cloned();
        let connected_device_id = verified_session
            .as_ref()
            .and_then(|_| self.connected_candidate.as_ref().map(|c| c.path.clone()));
        let runtime_for_lighting = Arc::clone(&self.tokio_runtime);
        let result = self.lighting_arbiter.update_feedback(
            live_phase,
            &snapshots,
            dictation_active,
            is_protected,
            preview_busy,
            is_split,
            connected_device_id.as_deref(),
            |payload| {
                let Some(session) = verified_session.clone() else {
                    return Err("no_verified_device_session".to_string());
                };
                runtime_for_lighting.spawn(async move {
                    let _ = sync_hardware_lighting_to_session(&session, &payload).await;
                });
                Ok(true)
            },
        );
        if result == LightingUpdateResult::DeviceBusy {
            self.lighting_arbiter.invalidate_hardware_cache();
        }
        self.sync_v070_session_sa_rgb();
    }

    fn derive_live_lighting_phase(&self, acks: &BTreeMap<String, String>) -> FourAppAgentPhase {
        self.projection_inputs().derive_live_lighting_phase(acks)
    }
}
