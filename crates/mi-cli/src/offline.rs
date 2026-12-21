use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use mi_ipc::agent_protocol::{
    AgentErrorCode, AgentQuery, AgentQueryTarget, AgentRpcResponse, AgentSection, AGENT_API_VERSION,
};
use mi_ipc::{
    redact_user_paths, sanitize_external_text, CONFIRM_REQUIRED_INTENTS, DENIED_INTENTS,
    SAFE_INTENTS,
};
use mi_model::board_layers::{BoardLayer, BoardLayerPlan};
use mi_model::document::LayerNode;
use mi_model::draft::{Action, Draft};
use mi_model::host_router::{canonical_desktop_agent_rank, BottomRowLayout};
use mi_model::lighting::Zone as LightingZone;
use serde_json::{json, Map, Value};

use crate::manifest::CLI_VERSION;
use crate::sanitize::summarize_action_safe;

const MAX_OFFLINE_FILE_BYTES: u64 = 4 * 1024 * 1024;
const QUERY_DEFAULT_LIMIT: usize = 50;
const QUERY_MAX_LIMIT: usize = 200;

#[derive(Debug, Clone)]
struct OfflinePreferences {
    host_active_profile_id: Option<String>,
    locked_profile_id: Option<String>,
    host_execution_enabled: bool,
    command_execution_enabled: bool,
    bottom_row_layout: BottomRowLayout,
    usb_startup_profile_id: Option<String>,
    board_layer_plan: Option<BoardLayerPlan>,
    v070_session_sa_rgb_sync_enabled: bool,
    ui_language: String,
    unified_profile_mode: bool,
    quick_switch_profile_ids: Vec<String>,
}

impl Default for OfflinePreferences {
    fn default() -> Self {
        Self {
            host_active_profile_id: None,
            locked_profile_id: None,
            host_execution_enabled: false,
            command_execution_enabled: false,
            bottom_row_layout: BottomRowLayout::Split,
            usb_startup_profile_id: None,
            board_layer_plan: None,
            v070_session_sa_rgb_sync_enabled: false,
            ui_language: "system".to_string(),
            unified_profile_mode: true,
            quick_switch_profile_ids: Vec::new(),
        }
    }
}

struct OfflineState {
    document_present: bool,
    draft: Option<Draft>,
    document_error: Option<String>,
    prefs: OfflinePreferences,
    competing_input_app_running: bool,
}

fn read_regular_file_bounded(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    options.custom_flags(mi_macos::regular_file_nofollow_open_flags());
    let file = match options.open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(redact_user_paths(&err.to_string())),
    };
    let meta = file
        .metadata()
        .map_err(|err| redact_user_paths(&err.to_string()))?;
    if !meta.file_type().is_file() {
        return Err("target path is not a regular file".to_string());
    }
    let mut bytes = Vec::new();
    file.take(MAX_OFFLINE_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| redact_user_paths(&err.to_string()))?;
    if bytes.len() as u64 > MAX_OFFLINE_FILE_BYTES {
        return Err("file exceeds 4 MiB safety limit".to_string());
    }
    Ok(Some(bytes))
}

fn is_valid_draft_filename(name: &str) -> bool {
    if name.contains('/') || name.contains('\\') {
        return false;
    }
    let Some(stem) = name
        .strip_prefix("draft-")
        .and_then(|s| s.strip_suffix(".json"))
    else {
        return false;
    };
    let bytes = stem.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(idx, &b)| {
        if matches!(idx, 8 | 13 | 18 | 23) {
            b == b'-'
        } else {
            b.is_ascii_hexdigit()
        }
    })
}

fn resolve_active_document_path(doc_dir: &Path) -> Result<PathBuf, String> {
    let default_path = doc_dir.join("workbench.json");
    let active_pointer_path = doc_dir.join("workbench.active.json");
    let Some(pointer_bytes) = read_regular_file_bounded(&active_pointer_path)? else {
        return Ok(default_path);
    };
    let name: String = serde_json::from_slice(&pointer_bytes)
        .map_err(|_| "corrupt workbench.active.json pointer".to_string())?;
    if !is_valid_draft_filename(&name) {
        return Err("invalid workbench.active.json target filename".to_string());
    }
    Ok(doc_dir.join(name))
}

fn parse_preferences(doc_dir: &Path) -> OfflinePreferences {
    let path = doc_dir.join("workbench.preferences.json");
    let Ok(Some(bytes)) = read_regular_file_bounded(&path) else {
        return OfflinePreferences::default();
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return OfflinePreferences::default();
    };
    let Some(obj) = value.as_object() else {
        return OfflinePreferences::default();
    };
    let mut prefs = OfflinePreferences::default();
    prefs.host_active_profile_id = obj
        .get("host_active_profile_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    prefs.locked_profile_id = obj
        .get("locked_profile_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if let Some(v) = obj.get("host_execution_enabled").and_then(Value::as_bool) {
        prefs.host_execution_enabled = v;
    }
    if let Some(v) = obj
        .get("command_execution_enabled")
        .and_then(Value::as_bool)
    {
        prefs.command_execution_enabled = v;
    }
    if let Some(v) = obj
        .get("bottom_row_layout")
        .and_then(|raw| serde_json::from_value::<BottomRowLayout>(raw.clone()).ok())
    {
        prefs.bottom_row_layout = v;
    }
    prefs.usb_startup_profile_id = obj
        .get("usb_startup_profile_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if let Some(v) = obj
        .get("board_layer_plan")
        .and_then(|raw| serde_json::from_value::<BoardLayerPlan>(raw.clone()).ok())
    {
        prefs.board_layer_plan = Some(v);
    }
    if let Some(v) = obj
        .get("v070_session_sa_rgb_sync_enabled")
        .and_then(Value::as_bool)
    {
        prefs.v070_session_sa_rgb_sync_enabled = v;
    }
    if let Some(v) = obj.get("ui_language").and_then(Value::as_str) {
        prefs.ui_language = sanitize_external_text(v).0;
    }
    if let Some(v) = obj.get("unified_profile_mode").and_then(Value::as_bool) {
        prefs.unified_profile_mode = v;
    }
    if let Some(arr) = obj
        .get("quick_switch_profile_ids")
        .and_then(Value::as_array)
    {
        prefs.quick_switch_profile_ids = arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
    }
    prefs
}

fn load_offline_state(doc_dir: &Path) -> OfflineState {
    let prefs = parse_preferences(doc_dir);
    let competing_input_app_running = mi_macos::is_bundle_running("com.worklouder.input");
    let doc_path = match resolve_active_document_path(doc_dir) {
        Ok(path) => path,
        Err(err) => {
            return OfflineState {
                document_present: false,
                draft: None,
                document_error: Some(sanitize_external_text(&err).0),
                prefs,
                competing_input_app_running,
            };
        }
    };
    match read_regular_file_bounded(&doc_path) {
        Ok(Some(bytes)) => match Draft::from_bytes(&bytes) {
            Ok(draft) => OfflineState {
                document_present: true,
                draft: Some(draft),
                document_error: None,
                prefs,
                competing_input_app_running,
            },
            Err(err) => OfflineState {
                document_present: false,
                draft: None,
                document_error: Some(sanitize_external_text(&err).0),
                prefs,
                competing_input_app_running,
            },
        },
        Ok(None) => OfflineState {
            document_present: false,
            draft: None,
            document_error: None,
            prefs,
            competing_input_app_running,
        },
        Err(err) => OfflineState {
            document_present: false,
            draft: None,
            document_error: Some(sanitize_external_text(&err).0),
            prefs,
            competing_input_app_running,
        },
    }
}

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

fn is_protected_oai_profile(draft: &Draft, profile_id: &str) -> bool {
    let doc = &draft.document;
    doc.editable
        .graph
        .profiles
        .get(profile_id)
        .is_some_and(|profile| {
            profile
                .layer_order
                .iter()
                .any(|lid| doc.is_protected_oai_layer(lid))
        })
}

fn resolved_active_profile_id(state: &OfflineState) -> Option<String> {
    let draft = state.draft.as_ref()?;
    let graph = &draft.document.editable.graph;
    if let Some(locked) = state
        .prefs
        .locked_profile_id
        .as_ref()
        .filter(|id| graph.profiles.contains_key(*id))
    {
        return Some(locked.clone());
    }
    if let Some(active) = state
        .prefs
        .host_active_profile_id
        .as_ref()
        .filter(|id| graph.profiles.contains_key(*id))
    {
        return Some(active.clone());
    }
    graph.profile_order.first().cloned()
}

fn resolved_selected_layer_id(draft: &Draft, profile_id: Option<&str>) -> Option<String> {
    let pid = profile_id?;
    draft
        .document
        .editable
        .graph
        .profiles
        .get(pid)?
        .layer_order
        .first()
        .cloned()
}

fn summarize_layer_lighting(draft: &Draft, layer_id: &str) -> Option<Value> {
    let lighting = draft.document.lighting(layer_id).ok()?;
    let summarize_zone = |zone: LightingZone| {
        let raw = lighting.zone(zone);
        json!({
            "effect": raw.get("effect"),
            "brightness": raw.get("brightness"),
            "speed": raw.get("speed"),
            "magic": raw.get("magic"),
            "color": raw
                .get("color")
                .and_then(Value::as_u64)
                .and_then(|c| mi_model::lighting::color_to_hex(c as u32).ok()),
        })
    };
    Some(json!({
        "backlight": summarize_zone(LightingZone::Backlight),
        "underglow": summarize_zone(LightingZone::Underglow),
    }))
}

fn resolve_slot_binding<'a>(
    draft: &'a Draft,
    layer: &'a LayerNode,
    slot: u32,
) -> (Option<String>, Option<&'a Action>) {
    let logical = format!("logical-{slot}");
    let Some(binding) = layer
        .controls
        .values()
        .find(|b| b.logical_control == logical)
    else {
        return (None, None);
    };
    let action = binding
        .action_id
        .as_ref()
        .and_then(|aid| draft.document.editable.graph.actions.get(aid));
    (binding.action_id.clone(), action)
}

fn build_offline_status_value(state: &OfflineState) -> Value {
    let active_pid = resolved_active_profile_id(state);
    let active_name = state.draft.as_ref().and_then(|draft| {
        let pid = active_pid.as_deref()?;
        let profile = draft.document.editable.graph.profiles.get(pid)?;
        Some(sanitize_external_text(&canonical_display_name(&profile.name)).0)
    });
    let selected_lid = state
        .draft
        .as_ref()
        .and_then(|draft| resolved_selected_layer_id(draft, active_pid.as_deref()));
    let locked_valid = state.draft.as_ref().is_some_and(|draft| {
        state
            .prefs
            .locked_profile_id
            .as_ref()
            .is_some_and(|id| draft.document.editable.graph.profiles.contains_key(id))
    });

    let mut out = json!({
        "mode": "offline",
        "document_present": state.document_present,
        "document_revision": state.draft.as_ref().map(|d| d.revision),
        "active_profile_id": active_pid,
        "active_profile_name": active_name,
        "selected_profile_id": active_pid,
        "selected_layer_id": selected_lid,
        "device_connected": false,
        "accessibility_trusted": Value::Null,
        "host_execution_enabled": state.prefs.host_execution_enabled,
        "competing_input_app_running": state.competing_input_app_running,
        "unified_profile_mode": state.prefs.unified_profile_mode,
        "is_profile_locked": locked_valid,
        "ui_language": state.prefs.ui_language,
        "can_undo": false,
        "can_redo": false,
        "busy": false,
        "cli_version": CLI_VERSION,
    });
    if let Some(err) = &state.document_error {
        out["document_error"] = json!(err);
    }
    out
}

fn build_offline_profiles_section(state: &OfflineState) -> Value {
    let active_id = resolved_active_profile_id(state);
    let quick_ids: BTreeSet<&str> = state
        .prefs
        .quick_switch_profile_ids
        .iter()
        .map(String::as_str)
        .collect();
    let locked_id = state.draft.as_ref().and_then(|draft| {
        state
            .prefs
            .locked_profile_id
            .as_ref()
            .filter(|id| draft.document.editable.graph.profiles.contains_key(*id))
            .cloned()
    });

    let profiles: Vec<Value> = state
        .draft
        .as_ref()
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
        "unified_profile_mode": state.prefs.unified_profile_mode,
        "is_profile_locked": locked_id.is_some(),
        "locked_profile_id": locked_id,
        "quick_switch_profile_ids": state.prefs.quick_switch_profile_ids,
        "profiles": profiles,
    })
}

fn build_offline_board_section(state: &OfflineState) -> Value {
    let active_pid = resolved_active_profile_id(state);
    let selected_lid = state
        .draft
        .as_ref()
        .and_then(|draft| resolved_selected_layer_id(draft, active_pid.as_deref()));

    let board_layers: Vec<Value> = state
        .prefs
        .board_layer_plan
        .as_ref()
        .map(|plan| {
            BoardLayer::ALL
                .into_iter()
                .map(|layer| {
                    let route = plan.route(layer);
                    let pid = route.profile_id().map(str::to_owned);
                    let display_name = pid
                        .as_deref()
                        .and_then(|id| {
                            state
                                .draft
                                .as_ref()?
                                .document
                                .editable
                                .graph
                                .profiles
                                .get(id)
                                .map(|p| sanitize_external_text(&canonical_display_name(&p.name)).0)
                        })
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

    let (layer_tabs, slots) = match (&state.draft, active_pid.as_deref(), selected_lid.as_deref()) {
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
                    (0..20u32)
                        .map(|slot| {
                            let (graph_action_id, action) =
                                resolve_slot_binding(draft, layer, slot);
                            json!({
                                "slot": slot,
                                "graph_action_id": graph_action_id,
                                "action": action.map(|a| summarize_action_safe(a, state.prefs.command_execution_enabled)),
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            (tabs, slot_rows)
        }
        _ => (Vec::new(), Vec::new()),
    };

    json!({
        "selected_profile_id": active_pid,
        "selected_layer_id": selected_lid,
        "bottom_row_layout": state.prefs.bottom_row_layout,
        "usb_startup_profile_id": state.prefs.usb_startup_profile_id,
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

fn build_offline_lighting_section(state: &OfflineState) -> Value {
    let active_pid = resolved_active_profile_id(state);
    let selected_layer_lighting = state.draft.as_ref().and_then(|draft| {
        let lid = resolved_selected_layer_id(draft, active_pid.as_deref())?;
        summarize_layer_lighting(draft, &lid)
    });
    json!({
        "mode": "offline",
        "session_sa_rgb_sync_enabled": state.prefs.v070_session_sa_rgb_sync_enabled,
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
    let state = load_offline_state(doc_dir);
    AgentRpcResponse::ok(build_offline_status_value(&state))
}

pub fn offline_snapshot(doc_dir: &Path, sections: Option<Vec<AgentSection>>) -> AgentRpcResponse {
    let state = load_offline_state(doc_dir);
    let requested = sections.unwrap_or_else(|| AgentSection::DEFAULT_SNAPSHOT.to_vec());
    let mut out = Map::new();
    out.insert("mode".to_string(), json!("offline"));
    out.insert(
        "document_present".to_string(),
        json!(state.document_present),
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

pub fn offline_query(doc_dir: &Path, query: AgentQuery) -> AgentRpcResponse {
    let state = load_offline_state(doc_dir);
    let limit = query
        .limit
        .unwrap_or(QUERY_DEFAULT_LIMIT)
        .clamp(1, QUERY_MAX_LIMIT);
    let filter_lower = query
        .filter
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    match query.target {
        AgentQueryTarget::Profile => {
            let Some(draft) = state.draft.as_ref() else {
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
            let doc = &draft.document;
            let graph = &doc.editable.graph;
            let active_id = resolved_active_profile_id(&state);

            if let Some(pid) = query.profile_id.as_deref() {
                let Some(profile) = graph.profiles.get(pid) else {
                    return AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found: {pid}"),
                        None,
                    );
                };
                let layers: Vec<Value> = profile
                    .layer_order
                    .iter()
                    .filter_map(|lid| {
                        let layer = graph.layers.get(lid)?;
                        Some(json!({
                            "layer_id": lid,
                            "name": sanitize_external_text(&layer.name).0,
                            "is_protected_oai": doc.is_protected_oai_layer(lid),
                            "control_count": layer.controls.len(),
                            "has_lighting": layer.lighting.is_some(),
                        }))
                    })
                    .collect();
                return AgentRpcResponse::ok(json!({
                    "mode": "offline",
                    "profile_id": pid,
                    "name": sanitize_external_text(&profile.name).0,
                    "is_protected_oai": is_protected_oai_profile(draft, pid),
                    "is_selected": active_id.as_deref() == Some(pid),
                    "is_active_host": active_id.as_deref() == Some(pid),
                    "layers": layers,
                }));
            }

            let items: Vec<Value> = graph
                .profile_order
                .iter()
                .filter_map(|pid| {
                    let profile = graph.profiles.get(pid)?;
                    if let Some(f) = filter_lower.as_deref() {
                        if !pid.to_lowercase().contains(f)
                            && !profile.name.to_lowercase().contains(f)
                        {
                            return None;
                        }
                    }
                    Some(json!({
                        "profile_id": pid,
                        "name": sanitize_external_text(&profile.name).0,
                        "is_protected_oai": is_protected_oai_profile(draft, pid),
                        "layer_count": profile.layer_order.len(),
                    }))
                })
                .take(limit)
                .collect();
            AgentRpcResponse::ok(json!({
                "mode": "offline",
                "document_present": true,
                "limit": limit,
                "items": items,
            }))
        }
        AgentQueryTarget::Layer => {
            let Some(draft) = state.draft.as_ref() else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "offline workbench document not found",
                    None,
                );
            };
            let doc = &draft.document;
            let graph = &doc.editable.graph;
            let Some(pid) = query
                .profile_id
                .or_else(|| resolved_active_profile_id(&state))
            else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "no profile available in offline document",
                    None,
                );
            };
            let Some(profile) = graph.profiles.get(&pid) else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    format!("profile not found: {pid}"),
                    None,
                );
            };
            let Some(lid) = query
                .layer_id
                .or_else(|| profile.layer_order.first().cloned())
            else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "profile has no layers",
                    None,
                );
            };
            let Some(layer) = graph.layers.get(&lid) else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    format!("layer not found: {lid}"),
                    None,
                );
            };
            let mut slots = Vec::with_capacity(20);
            for slot in 0..20u32 {
                let (graph_action_id, action) = resolve_slot_binding(draft, layer, slot);
                slots.push(json!({
                    "slot": slot,
                    "graph_action_id": graph_action_id,
                    "action": action.map(|a| summarize_action_safe(a, state.prefs.command_execution_enabled)),
                }));
            }
            AgentRpcResponse::ok(json!({
                "mode": "offline",
                "profile_id": pid,
                "layer_id": lid,
                "name": sanitize_external_text(&layer.name).0,
                "is_protected_oai": doc.is_protected_oai_layer(&lid),
                "lighting": summarize_layer_lighting(draft, &lid),
                "control_settings": layer.control_settings.as_ref().map(|cs| json!({
                    "joystick_mode": cs.joystick_mode,
                    "active_sectors": cs.active_sectors,
                    "encoder_hold_action_id": cs.encoder_hold_action_id,
                })),
                "slots": slots,
            }))
        }
        AgentQueryTarget::Slot => {
            let slot = query.slot.unwrap_or(0);
            if slot >= 20 {
                return AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    format!("slot {slot} out of range (expected 0..20)"),
                    None,
                );
            }
            let Some(draft) = state.draft.as_ref() else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "offline workbench document not found",
                    None,
                );
            };
            let doc = &draft.document;
            let graph = &doc.editable.graph;
            let Some(pid) = query
                .profile_id
                .or_else(|| resolved_active_profile_id(&state))
            else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "no profile available in offline document",
                    None,
                );
            };
            let Some(profile) = graph.profiles.get(&pid) else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    format!("profile not found: {pid}"),
                    None,
                );
            };
            let Some(lid) = query
                .layer_id
                .or_else(|| profile.layer_order.first().cloned())
            else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    "profile has no layers",
                    None,
                );
            };
            let Some(layer) = graph.layers.get(&lid) else {
                return AgentRpcResponse::err(
                    AgentErrorCode::NotFound,
                    format!("layer not found: {lid}"),
                    None,
                );
            };
            let (graph_action_id, action) = resolve_slot_binding(draft, layer, slot);
            AgentRpcResponse::ok(json!({
                "mode": "offline",
                "profile_id": pid,
                "layer_id": lid,
                "slot": slot,
                "is_protected_layer": doc.is_protected_oai_layer(&lid),
                "graph_action_id": graph_action_id,
                "bound_action": action.map(|a| summarize_action_safe(a, state.prefs.command_execution_enabled)),
            }))
        }
        AgentQueryTarget::Actions => {
            let mut by_id = BTreeMap::<String, Action>::new();
            for action in mi_model::draft::actions() {
                by_id.insert(action.id.clone(), action);
            }
            if let Some(draft) = state.draft.as_ref() {
                for (graph_key, action) in &draft.document.editable.graph.actions {
                    by_id
                        .entry(action.id.clone())
                        .or_insert_with(|| action.clone());
                    if graph_key != &action.id {
                        by_id
                            .entry(graph_key.clone())
                            .or_insert_with(|| action.clone());
                    }
                }
            }
            let matching: Vec<Value> = by_id
                .values()
                .filter(|action| {
                    let Some(f) = filter_lower.as_deref() else {
                        return true;
                    };
                    action.id.to_lowercase().contains(f)
                        || action.name.to_lowercase().contains(f)
                        || action.category.to_lowercase().contains(f)
                })
                .map(|action| summarize_action_safe(action, state.prefs.command_execution_enabled))
                .collect();
            let total = matching.len();
            let items: Vec<Value> = matching.into_iter().take(limit).collect();
            AgentRpcResponse::ok(json!({
                "mode": "offline",
                "total": total,
                "limit": limit,
                "items": items,
            }))
        }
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
            "document_present": state.document_present,
            "document_revision": state.draft.as_ref().map(|d| d.revision),
            "device_connected": false,
            "hardware_rpc_verified": false,
            "accessibility_trusted": Value::Null,
            "host_execution_enabled": state.prefs.host_execution_enabled,
            "command_execution_enabled": state.prefs.command_execution_enabled,
            "competing_input_app_running": state.competing_input_app_running,
            "document_error": state.document_error,
        })),
        AgentQueryTarget::Capabilities => {
            AgentRpcResponse::ok(build_offline_capabilities_section())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mi_model::draft::ActionKind;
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
}
