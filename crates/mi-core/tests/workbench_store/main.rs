use mi_core::{
    BackupCommand, CanonicalAgent, HeaderAction, ProfileCommand, SidebarAction, WorkbenchStore,
};
use mi_model::board_layers::{BoardLayer, BoardLayerRoute, BoardPreviewSelection};
use std::time::{Duration, Instant};
use tempfile::TempDir;

fn legacy_store(temp: &TempDir) -> WorkbenchStore {
    let store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let doc = &store.document_store.draft.document;
    let find = |name: &str| {
        doc.editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
            .clone()
    };
    let ag = find("Antigravity");
    let preferences = serde_json::json!({
        "schema_version":1, "favorites":[], "host_active_profile_id":ag,
        "host_execution_enabled":true, "command_execution_enabled":true,
        "hardware_profile_slots":[ag, ag, find(mi_model::preset::LOCAL_CODEX_PROFILE_NAME), find("DeepSeek Coder (DSH)")],
        "active_hardware_slot":1
    });
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(doc).unwrap(),
    )
    .unwrap();
    std::fs::write(
        temp.path().join("workbench.preferences.json"),
        serde_json::to_vec(&preferences).unwrap(),
    )
    .unwrap();
    drop(store);
    WorkbenchStore::open_isolated(temp.path()).unwrap()
}

mod board_layers;
mod device_selection;
mod migration;
mod profiles;
mod usb_routing;

fn board_test_event(binding: &str, kind: mi_session::InputEventKind) -> mi_session::InputEvent {
    mi_session::InputEvent {
        session_id: 1,
        board_layer: None,
        sequence: 1,
        ingress_sequence: 1,
        radial_center: None,
        radial_position: None,
        timestamp_ms: 0,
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
