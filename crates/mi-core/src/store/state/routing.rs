use crate::six_layer_runtime;
use crate::store::*;

impl WorkbenchStore {
    pub(crate) fn compile_profile_twenty_slots(
        &self,
        profile_id: &str,
    ) -> Option<six_layer_runtime::PinnedProfilePlan> {
        let doc = &self.document_store.host_store().draft.document;
        let profile = doc.editable.graph.profiles.get(profile_id)?;
        mi_macos::perf::inc_six_layer_plan_compiles();
        let canonical = CanonicalAgent::from_profile_name(&profile.name);
        let bundle_id = canonical
            .map(CanonicalAgent::bundle_id)
            .filter(|bundle| *bundle != "*")
            .map(str::to_owned);
        let slots = mi_model::compile_profile_slots(
            doc,
            self.runtime_action_profile_id(profile_id),
            canonical,
            self.command_execution_enabled,
            self.bottom_row_layout,
            mi_model::UnsupportedActionPolicy::BestEffort,
        )
        .ok()?;
        Some(six_layer_runtime::PinnedProfilePlan {
            profile_id: profile_id.to_string(),
            bundle_id,
            actions: slots.actions,
            encoder_hold_action: slots.encoder_hold_action,
        })
    }

    pub fn current_six_layer_routing_mode(&self) -> six_layer_runtime::SixLayerRoutingMode {
        self.build_six_layer_routing_mode()
    }

    pub(crate) fn build_six_layer_routing_mode(&self) -> six_layer_runtime::SixLayerRoutingMode {
        let inputs = self.projection_inputs();
        let mut cache = inputs.six_layer_derivations();
        cache
            .routing
            .get_or_insert_with(|| self.derive_six_layer_routing_mode())
            .clone()
    }

    fn derive_six_layer_routing_mode(&self) -> six_layer_runtime::SixLayerRoutingMode {
        if self.effective_unified_inbox() {
            let fallback_profile_id = self
                .document_store
                .locked_profile_id()
                .or_else(|| self.document_store.host_active_profile_id())
                .or_else(|| self.find_canonical_profile_id(CanonicalAgent::Antigravity));
            let host_doc = &self.document_store.host_store().draft.document;
            let active_profile_agent = fallback_profile_id
                .as_deref()
                .and_then(|pid| host_doc.editable.graph.profiles.get(pid))
                .and_then(|p| CanonicalAgent::from_profile_name(&p.name))
                .unwrap_or(CanonicalAgent::Antigravity);
            let explicit_bound = self
                .session_navigation
                .unified_slot_table
                .intent_bound_agent();
            let bound_agent = explicit_bound.unwrap_or(active_profile_agent);
            let target_profile_id = if let Some(bound) = explicit_bound {
                self.default_host_profile_id(bound)
                    .or_else(|| self.find_canonical_profile_id(bound))
                    .or(fallback_profile_id)
            } else {
                fallback_profile_id
                    .or_else(|| self.default_host_profile_id(bound_agent))
                    .or_else(|| self.find_canonical_profile_id(bound_agent))
            };
            if let Some(mut plan) = target_profile_id
                .as_deref()
                .and_then(|pid| self.compile_profile_twenty_slots(pid))
            {
                if bound_agent != CanonicalAgent::OtherApps {
                    plan.bundle_id = Some(bound_agent.bundle_id().to_string());
                }
                for idx in 0..6usize {
                    plan.actions[idx] = Some(ResolvedHostAction::AgentCommand {
                        adapter: "unified-inbox".to_string(),
                        command: format!("slot-open:{idx}"),
                    });
                }
                if crate::agent_inbox_bus::AgentInboxBus::has_urgent(
                    self.session_navigation.unified_slot_table.candidates(),
                    self.lighting_arbiter.view().acknowledged_watermarks,
                ) {
                    plan.actions[6] = Some(ResolvedHostAction::AgentCommand {
                        adapter: "unified-inbox".to_string(),
                        command: "slot-open:0".to_string(),
                    });
                }
                return six_layer_runtime::SixLayerRoutingMode::Locked(Box::new(plan));
            }
        }
        if self.document_store.unified_profile_mode() {
            if let Some(active_id) = self
                .document_store
                .locked_profile_id()
                .or_else(|| self.document_store.host_active_profile_id())
                .or_else(|| self.find_canonical_profile_id(CanonicalAgent::Antigravity))
            {
                if let Some(plan) = self.compile_profile_twenty_slots(&active_id) {
                    return six_layer_runtime::SixLayerRoutingMode::Locked(Box::new(plan));
                }
            }
        }
        if let Some(locked_id) = self.document_store.locked_profile_id() {
            if let Some(plan) = self.compile_profile_twenty_slots(&locked_id) {
                return six_layer_runtime::SixLayerRoutingMode::Locked(Box::new(plan));
            }
        }
        if self.six_layer_user_pinned {
            if let Some(active_id) = self.document_store.host_active_profile_id() {
                if let Some(plan) = self.compile_profile_twenty_slots(&active_id) {
                    return six_layer_runtime::SixLayerRoutingMode::ManualPinned(Box::new(plan));
                }
            }
        }
        self.build_board_layers_routing_mode()
    }

    pub(crate) fn build_board_layers_routing_mode(&self) -> six_layer_runtime::SixLayerRoutingMode {
        let doc = &self.document_store.host_store().draft.document;
        let layer_one = doc
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
            .and_then(|(pid, _)| self.compile_profile_twenty_slots(pid))
            .filter(six_layer_runtime::PinnedProfilePlan::has_any_action)
            .map(Box::new);
        let resolve_board_host_layer =
            |board_layer: mi_model::board_layers::BoardLayer,
             host_idx: usize,
             canonical: CanonicalAgent|
             -> Option<Box<six_layer_runtime::PinnedProfilePlan>> {
                let pid = self
                    .document_store
                    .board_layer_plan()
                    .and_then(|plan| match plan.route(board_layer) {
                        mi_model::board_layers::BoardLayerRoute::HostProfile { profile_id } => {
                            Some(profile_id.clone())
                        }
                        _ => None,
                    })
                    .or_else(|| {
                        self.six_layer_state
                            .installation
                            .as_ref()
                            .and_then(|inst| inst.plan.hosts.get(host_idx))
                            .map(|h| h.profile_id.clone())
                    })
                    .or_else(|| self.find_canonical_profile_id(canonical))?;
                self.compile_profile_twenty_slots(&pid).map(Box::new)
            };
        let layer_two = resolve_board_host_layer(
            mi_model::board_layers::BoardLayer::ALL[1],
            0,
            CanonicalAgent::Antigravity,
        );
        let layer_three = resolve_board_host_layer(
            mi_model::board_layers::BoardLayer::ALL[2],
            1,
            CanonicalAgent::DeepseekHarness,
        );
        let layer_four = self
            .six_layer_state
            .installation
            .as_ref()
            .and_then(|installation| installation.plan.hosts.get(2))
            .and_then(|host| self.compile_profile_twenty_slots(&host.profile_id))
            .map(Box::new);
        six_layer_runtime::SixLayerRoutingMode::BoardLayers {
            layer_one,
            layer_two,
            layer_three,
            layer_four,
        }
    }

    pub(crate) fn sync_six_layer_routing_context(&mut self) {
        if self.six_layer_running.is_none() {
            return;
        }
        let mode = self.build_six_layer_routing_mode();
        let bundle = self.foreground_bundle_id.clone();
        if let Some(running) = &self.six_layer_running {
            running.set_routing_context(mode, bundle.as_deref());
        }
    }
}
