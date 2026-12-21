use std::collections::BTreeSet;
use std::path::Path;

use mi_ipc::agent_protocol::{
    AgentErrorCode, AgentQuery, AgentQueryTarget, AgentRpcResponse, AgentSection, AGENT_API_VERSION,
};
use mi_ipc::{
    is_prompt_or_paste_command, sanitize_external_text, CONFIRM_REQUIRED_INTENTS, DENIED_INTENTS,
    SAFE_INTENTS,
};
use mi_model::agent_snapshot::{
    is_protected_oai_profile, query_options, resolve_layer, summarize_layer_lighting,
    AgentProjection, ReadOnlySnapshot,
};
use mi_model::board_layers::BoardLayer;
use mi_model::host_router::canonical_desktop_agent_rank;
use serde_json::{json, Map, Value};

use crate::manifest::CLI_VERSION;

const PROJECTION: AgentProjection =
    AgentProjection::new(sanitize_external_text, is_prompt_or_paste_command);

fn canonical_display_name(name: &str) -> String {
    match canonical_desktop_agent_rank(name) {
        Some(0) => "Antigravity".to_string(),
        Some(1) => "Codex".to_string(),
        Some(2) => "Deepseek Harness".to_string(),
        Some(3) => "Rex".to_string(),
        Some(4) => "Cursor".to_string(),
        Some(5) => "其他软件".to_string(),
        _ => name.to_string(),
    }
}

fn profile_display_name(state: &ReadOnlySnapshot, pid: &str) -> Option<String> {
    let profile = state.draft()?.document.editable.graph.profiles.get(pid)?;
    Some(sanitize_external_text(&canonical_display_name(&profile.name)).0)
}

fn build_offline_status_value(state: &ReadOnlySnapshot) -> Value {
    let active_pid = state.active_profile_id();
    let active_name = active_pid
        .as_deref()
        .and_then(|id| profile_display_name(state, id));
    let selected_lid = state.selected_layer_id();
    let locked_valid = state.locked_profile_id().is_some();

    let mut out = json!({
        "mode": "offline",
        "document_present": state.draft().is_some(),
        "document_revision": state.draft().map(|d| d.revision),
        "active_profile_id": active_pid,
        "active_profile_name": active_name,
        "selected_profile_id": active_pid,
        "selected_layer_id": selected_lid,
        "device_connected": false,
        "accessibility_trusted": Value::Null,
        "host_execution_enabled": state.store().host_execution_enabled(),
        "competing_input_app_running": mi_macos::is_bundle_running("com.worklouder.input"),
        "unified_profile_mode": state.store().unified_profile_mode(),
        "is_profile_locked": locked_valid,
        "ui_language": state.store().ui_language(),
        "can_undo": false,
        "can_redo": false,
        "busy": false,
        "cli_version": CLI_VERSION,
    });
    if let Some(err) = state.document_error() {
        out["document_error"] = json!(sanitize_external_text(err).0);
    }
    out
}

fn build_offline_profiles_section(state: &ReadOnlySnapshot) -> Value {
    let active_id = state.active_profile_id();
    let quick_ids: BTreeSet<&str> = state
        .store()
        .quick_switch_profile_ids()
        .iter()
        .map(String::as_str)
        .collect();
    let locked_id = state.locked_profile_id();

    let profiles: Vec<Value> = state
        .draft()
        .map(|draft| {
            let graph = &draft.document.editable.graph;
            graph
                .profile_order
                .iter()
                .filter_map(|pid| {
                    let profile = graph.profiles.get(pid)?;
                    let display_name = canonical_display_name(&profile.name);
                    Some(json!({
                        "profile_id": pid,
                        "name": sanitize_external_text(&profile.name).0,
                        "display_name": sanitize_external_text(&display_name).0,
                        "is_selected": active_id.as_deref() == Some(pid.as_str()),
                        "is_active_host": active_id.as_deref() == Some(pid.as_str()),
                        "is_protected_oai": is_protected_oai_profile(draft, pid),
                        "is_quick_switch": quick_ids.contains(pid.as_str()),
                        "layer_count": profile.layer_order.len(),
                        "layer_ids": profile.layer_order,
                    }))
                })
                .collect()
        })
        .unwrap_or_default();

    json!({
        "selected_profile_id": active_id,
        "active_host_profile_id": active_id,
        "unified_profile_mode": state.store().unified_profile_mode(),
        "is_profile_locked": locked_id.is_some(),
        "locked_profile_id": locked_id,
        "quick_switch_profile_ids": state.store().quick_switch_profile_ids(),
        "profiles": profiles,
    })
}

fn build_offline_board_section(state: &ReadOnlySnapshot) -> Value {
    let active_pid = state.active_profile_id();
    let selected_lid = state.selected_layer_id();

    let board_layers: Vec<Value> = state
        .store()
        .board_layer_plan()
        .map(|plan| {
            BoardLayer::ALL
                .into_iter()
                .map(|layer| {
                    let pid = plan.route(layer).profile_id();
                    let display_name = pid
                        .and_then(|id| profile_display_name(state, id))
                        .unwrap_or_default();
                    json!({
                        "layer": layer.number(),
                        "profile_id": pid,
                        "display_name": display_name,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let (layer_tabs, slots) = match (state.draft(), active_pid.as_deref(), selected_lid) {
        (Some(draft), Some(pid), Some(lid)) => {
            let graph = &draft.document.editable.graph;
            let tabs = graph
                .profiles
                .get(pid)
                .map(|profile| {
                    profile
                        .layer_order
                        .iter()
                        .filter_map(|layer_id| {
                            let layer = graph.layers.get(layer_id)?;
                            Some(json!({
                                "layer_id": layer_id,
                                "name": sanitize_external_text(&layer.name).0,
                                "is_selected": layer_id == lid,
                                "is_protected_oai": draft.document.is_protected_oai_layer(layer_id),
                            }))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let slot_rows = graph
                .layers
                .get(lid)
                .map(|layer| {
                    PROJECTION.slots(draft, layer, state.store().command_execution_enabled())
                })
                .unwrap_or_default();
            (tabs, slot_rows)
        }
        _ => (Vec::new(), Vec::new()),
    };

    json!({
        "selected_profile_id": active_pid,
        "selected_layer_id": selected_lid,
        "bottom_row_layout": state.store().bottom_row_layout(),
        "usb_startup_profile_id": state.store().usb_startup_profile_id(),
        "runtime_ready": false,
        "can_apply": false,
        "board_layers": board_layers,
        "layer_tabs": layer_tabs,
        "slots": slots,
    })
}

fn build_offline_sessions_section() -> Value {
    json!({
        "mode": "offline",
        "available": false,
        "attention_count": 0,
        "unread_completed_count": 0,
        "working_count": 0,
        "slots": [],
    })
}

fn build_offline_lighting_section(state: &ReadOnlySnapshot) -> Value {
    let selected_layer_lighting = state
        .draft()
        .and_then(|draft| summarize_layer_lighting(draft, state.selected_layer_id()?));
    json!({
        "mode": "offline",
        "session_sa_rgb_sync_enabled": state.store().v070_session_sa_rgb_sync_enabled(),
        "selected_layer_lighting": selected_layer_lighting,
    })
}

fn build_offline_device_section() -> Value {
    json!({
        "mode": "offline",
        "connected": false,
        "hardware_rpc_verified": false,
        "summary": "offline (Micro Input app not running)",
        "candidates": [],
    })
}

fn build_offline_capabilities_section() -> Value {
    json!({
        "mode": "offline",
        "api_version": AGENT_API_VERSION,
        "transport": "offline_read_only",
        "offline_read_only": true,
        "mutations_require_live_app": true,
        "sections": AgentSection::ALL.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        "query_targets": AgentQueryTarget::ALL.iter().map(|t| t.as_str()).collect::<Vec<_>>(),
        "safe_intents": SAFE_INTENTS,
        "confirm_required_intents": CONFIRM_REQUIRED_INTENTS,
        "denied_intents": DENIED_INTENTS,
    })
}

pub fn offline_status(doc_dir: &Path) -> AgentRpcResponse {
    let state = ReadOnlySnapshot::load(doc_dir);
    AgentRpcResponse::ok(build_offline_status_value(&state))
}

pub fn offline_snapshot(doc_dir: &Path, sections: Option<Vec<AgentSection>>) -> AgentRpcResponse {
    let state = ReadOnlySnapshot::load(doc_dir);
    let requested = sections.unwrap_or_else(|| AgentSection::DEFAULT_SNAPSHOT.to_vec());
    let mut out = Map::new();
    out.insert("mode".to_string(), json!("offline"));
    out.insert(
        "document_present".to_string(),
        json!(state.draft().is_some()),
    );
    let mut seen = BTreeSet::new();
    for section in requested {
        if !seen.insert(section.as_str()) {
            continue;
        }
        let value = match section {
            AgentSection::Status => build_offline_status_value(&state),
            AgentSection::Profiles => build_offline_profiles_section(&state),
            AgentSection::Board => build_offline_board_section(&state),
            AgentSection::Sessions => build_offline_sessions_section(),
            AgentSection::Lighting => build_offline_lighting_section(&state),
            AgentSection::Device => build_offline_device_section(),
            AgentSection::Capabilities => build_offline_capabilities_section(),
        };
        out.insert(section.as_str().to_string(), value);
    }
    AgentRpcResponse::ok(Value::Object(out))
}

fn offline_result(mut value: Value) -> AgentRpcResponse {
    value["mode"] = json!("offline");
    AgentRpcResponse::ok(value)
}

pub fn offline_query(doc_dir: &Path, query: AgentQuery) -> AgentRpcResponse {
    let state = ReadOnlySnapshot::load(doc_dir);
    let (limit, filter_lower) = query_options(query.limit, query.filter.as_deref());

    match query.target {
        AgentQueryTarget::Profile => {
            let Some(draft) = state.draft() else {
                if let Some(pid) = query.profile_id.as_deref() {
                    return AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found (offline document missing): {pid}"),
                        None,
                    );
                }
                return AgentRpcResponse::ok(json!({
                    "mode": "offline",
                    "document_present": false,
                    "limit": limit,
                    "items": [],
                }));
            };
            if let Some(pid) = query.profile_id.as_deref() {
                let active = state.active_profile_id();
                return match PROJECTION.profile(draft, pid, active.as_deref(), active.as_deref()) {
                    Ok(value) => offline_result(value),
                    Err(err) => AgentRpcResponse::err(AgentErrorCode::NotFound, err, None),
                };
            }
            AgentRpcResponse::ok(json!({
                "mode": "offline",
                "document_present": true,
                "limit": limit,
                "items": PROJECTION.profiles(draft, filter_lower.as_deref(), limit),
            }))
        }
        AgentQueryTarget::Layer | AgentQueryTarget::Slot => {
            let slot = query.slot.unwrap_or(0);
            if matches!(query.target, AgentQueryTarget::Slot) && slot >= 20 {
                return AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    format!("slot {slot} out of range (expected 0..20)"),
                    None,
                );
            }
            let Some(draft) = state.draft() else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "offline workbench document not found",
                    None,
                );
            };
            let Some(pid) = query.profile_id.or_else(|| state.active_profile_id()) else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "no profile available in offline document",
                    None,
                );
            };
            let resolved = match resolve_layer(draft, &pid, query.layer_id.as_deref()) {
                Ok(resolved) => resolved,
                Err(err) => return AgentRpcResponse::err(AgentErrorCode::NotFound, err, None),
            };
            let enabled = state.store().command_execution_enabled();
            offline_result(if matches!(query.target, AgentQueryTarget::Slot) {
                PROJECTION.slot(&resolved, slot, enabled)
            } else {
                PROJECTION.layer(&resolved, enabled)
            })
        }
        AgentQueryTarget::Actions => offline_result(PROJECTION.actions(
            state.draft(),
            filter_lower.as_deref(),
            limit,
            state.store().command_execution_enabled(),
        )),
        AgentQueryTarget::Sessions => AgentRpcResponse::ok(json!({
            "mode": "offline",
            "available": false,
            "attention_count": 0,
            "unread_completed_count": 0,
            "working_count": 0,
            "limit": limit,
            "slots": [],
        })),
        AgentQueryTarget::Device => AgentRpcResponse::ok(build_offline_device_section()),
        AgentQueryTarget::DiagnosticsSummary => AgentRpcResponse::ok(json!({
            "mode": "offline",
            "document_present": state.draft().is_some(),
            "document_revision": state.draft().map(|d| d.revision),
            "device_connected": false,
            "hardware_rpc_verified": false,
            "accessibility_trusted": Value::Null,
            "host_execution_enabled": state.store().host_execution_enabled(),
            "command_execution_enabled": state.store().command_execution_enabled(),
            "competing_input_app_running": mi_macos::is_bundle_running("com.worklouder.input"),
            "document_error": state.document_error().map(|err| sanitize_external_text(err).0),
        })),
        AgentQueryTarget::Capabilities => {
            AgentRpcResponse::ok(build_offline_capabilities_section())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mi_model::draft::{Action, ActionKind, Draft};
    use tempfile::TempDir;

    #[test]
    fn offline_fallback_on_missing_or_empty_dir_never_writes_lock_or_files() {
        let dir = TempDir::new().unwrap();
        let empty = dir.path().join("empty-doc-dir");
        std::fs::create_dir(&empty).unwrap();

        let status = offline_status(&empty);
        assert!(status.ok);
        let res = status.result.unwrap();
        assert_eq!(res["mode"], "offline");
        assert_eq!(res["document_present"], false);
        assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);

        let missing = dir.path().join("does-not-exist");
        let snap = offline_snapshot(&missing, None);
        assert!(snap.ok);
        assert_eq!(snap.result.as_ref().unwrap()["mode"], "offline");
        assert_eq!(snap.result.as_ref().unwrap()["document_present"], false);
        assert!(!missing.exists());

        let missing_profile = offline_query(
            &missing,
            AgentQuery {
                target: AgentQueryTarget::Profile,
                profile_id: Some("missing-id".into()),
                layer_id: None,
                slot: None,
                filter: None,
                limit: None,
            },
        );
        assert!(!missing_profile.ok);
        assert_eq!(
            missing_profile.error.unwrap().code,
            AgentErrorCode::NotFound
        );
    }

    #[test]
    fn offline_pointer_never_falls_back_to_an_unselected_draft() {
        let dir = TempDir::new().unwrap();
        let pointer = dir.path().join("workbench.active.json");
        let selected = format!("draft-{}.json", mi_model::document::new_id());
        let document = serde_json::to_vec(&Draft::default().document).unwrap();
        std::fs::write(dir.path().join("workbench.json"), &document).unwrap();
        std::fs::write(&pointer, json!(selected).to_string()).unwrap();
        let status = || offline_status(dir.path()).result.unwrap();
        let missing = status();
        assert_eq!(missing["document_present"], false);
        assert!(missing.get("document_error").is_none());
        std::fs::write(dir.path().join(&selected), document).unwrap();
        assert_eq!(status()["document_present"], true);
        std::fs::write(pointer, r#""../workbench.json""#).unwrap();
        let invalid = status();
        assert_eq!(invalid["document_present"], false);
        assert_eq!(
            invalid["document_error"],
            "invalid workbench.active.json target filename"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn offline_query_redacts_sensitive_actions_and_never_creates_lock_files() {
        let dir = TempDir::new().unwrap();
        let doc_dir = dir.path();
        let mut draft = Draft::default();
        let pid = draft.document.editable.graph.profile_order[0].clone();
        let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
        let secret_action = Action {
            id: mi_model::document::new_id(),
            name: "\x1b[31mSecret Paste\x1b[0m".into(),
            category: "Text".into(),
            detail: String::new(),
            payload: serde_json::to_value(ActionKind::Text {
                text: "TOP_SECRET_PASSPHRASE".into(),
            })
            .unwrap(),
        };
        let aid = secret_action.id.clone();
        draft
            .document
            .editable
            .graph
            .actions
            .insert(aid.clone(), secret_action);
        let first_ctrl = draft.document.editable.graph.layers[&lid].control_order[0].clone();
        draft
            .document
            .editable
            .graph
            .layers
            .get_mut(&lid)
            .unwrap()
            .controls
            .get_mut(&first_ctrl)
            .unwrap()
            .action_id = Some(aid);

        std::fs::write(
            doc_dir.join("workbench.json"),
            serde_json::to_vec(&draft.document).unwrap(),
        )
        .unwrap();

        let snap = offline_snapshot(
            doc_dir,
            Some(vec![AgentSection::Status, AgentSection::Board]),
        );
        assert!(snap.ok);
        let snap_text = serde_json::to_string(&snap).unwrap();
        assert!(!snap_text.contains("TOP_SECRET_PASSPHRASE"));
        assert!(!snap_text.contains('\x1b'));

        let slot_resp = offline_query(
            doc_dir,
            AgentQuery {
                target: AgentQueryTarget::Slot,
                profile_id: Some(pid),
                layer_id: Some(lid),
                slot: Some(0),
                filter: None,
                limit: None,
            },
        );
        assert!(slot_resp.ok);
        let slot_val = slot_resp.result.unwrap();
        assert_eq!(slot_val["mode"], "offline");
        assert_eq!(slot_val["bound_action"]["has_redacted_body"], true);
        assert_eq!(slot_val["bound_action"]["name"], "Secret Paste");
        assert!(!slot_val.to_string().contains("TOP_SECRET_PASSPHRASE"));

        assert!(!doc_dir.join("instance.lock").exists());
        assert!(!doc_dir.join("workbench.lock").exists());
    }

    #[test]
    fn summarize_action_safe_omits_sensitive_payload_bodies() {
        let sensitive = [
            Action {
                id: "a1".into(),
                name: "Paste secret".into(),
                category: "Text".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::Text {
                    text: "SUPER_SECRET_TOKEN".into(),
                })
                .unwrap(),
            },
            Action {
                id: "a2".into(),
                name: "Run shell".into(),
                category: "Shell".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::ShellCommand {
                    command: "curl -H 'Bearer xyz'".into(),
                    working_directory: "/tmp".into(),
                })
                .unwrap(),
            },
            Action {
                id: "a3".into(),
                name: "Open secret URL".into(),
                category: "Web".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::OpenUrl {
                    url: "https://example.invalid/?token=secret".into(),
                })
                .unwrap(),
            },
            Action {
                id: "a4".into(),
                name: "Send prompt".into(),
                category: "Agent".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::AgentCommand {
                    adapter: "codex".into(),
                    command: "submit-prompt:PRIVATE_PROMPT".into(),
                })
                .unwrap(),
            },
        ];

        for action in &sensitive {
            let summary = PROJECTION.summarize_action_safe(action, false);
            let encoded = summary.to_string();
            assert_eq!(summary["has_redacted_body"], true, "{summary}");
            assert_ne!(summary["kind"], "unknown", "{summary}");
            assert!(!encoded.contains("SUPER_SECRET_TOKEN"));
            assert!(!encoded.contains("Bearer xyz"));
            assert!(!encoded.contains("token=secret"));
            assert!(!encoded.contains("PRIVATE_PROMPT"));
        }
    }
}
