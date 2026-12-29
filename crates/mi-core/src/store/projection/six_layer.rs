use super::*;
use crate::six_layer_runtime;
#[derive(PartialEq)]
struct SixLayerInputs {
    editor: (String, u64),
    host: (String, u64),
    host_revision: u64,
    board: Option<mi_model::board_layers::BoardLayerPlan>,
    installed_hosts: Vec<String>,
    locked: Option<String>,
    active: Option<String>,
    unified: bool,
    unified_inbox: bool,
    intent_bound_agent: Option<CanonicalAgent>,
    has_urgent_inbox: bool,
    pinned: bool,
    layout: BottomRowLayout,
    commands: bool,
    connected: bool,
    candidate: Option<mi_transport::HidCandidate>,
    firmware: Option<String>,
    connected_firmware: Option<String>,
    v070: bool,
}

#[derive(Default)]
pub(in crate::store) struct SixLayerCache {
    inputs: Option<SixLayerInputs>,
    pub(in crate::store) plan: Option<Result<AppliedSixLayerPlan, String>>,
    pub(in crate::store) routing: Option<six_layer_runtime::SixLayerRoutingMode>,
}

impl ProjectionInputs<'_> {
    pub(in crate::store) fn six_layer_derivations(&self) -> std::cell::RefMut<'_, SixLayerCache> {
        // Canonical fallback searches the editor, while action resolution uses the host.
        let editor = &self.document_store.draft;
        let host = &self.document_store.host_store().draft;
        let unified_inbox = self.effective_unified_inbox();
        let intent_bound_agent = if unified_inbox {
            self.slot_table.intent_bound_agent()
        } else {
            None
        };
        let has_urgent_inbox = unified_inbox
            && crate::agent_inbox_bus::AgentInboxBus::has_urgent(
                self.slot_table.candidates(),
                self.lighting.acknowledged_watermarks,
            );
        let inputs = SixLayerInputs {
            editor: (editor.document_id.clone(), editor.revision),
            host: (host.document_id.clone(), host.revision),
            host_revision: self.document_store.host_revision(),
            board: self.document_store.board_layer_plan().cloned(),
            installed_hosts: self
                .six_layer_state
                .installation
                .iter()
                .flat_map(|inst| inst.plan.hosts.iter().map(|h| h.profile_id.clone()))
                .collect(),
            locked: self.document_store.locked_profile_id(),
            active: self.document_store.host_active_profile_id(),
            unified: self.unified_profile_mode,
            unified_inbox,
            intent_bound_agent,
            has_urgent_inbox,
            pinned: self.six_layer_user_pinned,
            layout: self.bottom_row_layout,
            commands: self.command_execution_enabled,
            connected: self.device_connected,
            candidate: self.connected_candidate.clone(),
            firmware: self.observed_firmware.clone(),
            connected_firmware: self.connected_firmware.clone(),
            v070: self.v070_projection.supported,
        };
        let mut cache = self.six_layer_cache.borrow_mut();
        if cache.inputs.as_ref() != Some(&inputs) {
            *cache = SixLayerCache {
                inputs: Some(inputs),
                ..Default::default()
            };
        }
        cache
    }
}
