pub mod cli;
pub mod doctor;
pub mod manifest;
pub mod mcp;
pub mod offline;
pub mod sanitize;

use std::path::{Path, PathBuf};

use mi_ipc::agent_protocol::{
    agent_client_transport, agent_socket_path, call_agent_rpc, AgentActRequest, AgentErrorCode,
    AgentQuery, AgentQueryTarget, AgentRpcOp, AgentRpcRequest, AgentRpcResponse, AgentSection,
};
use mi_ipc::UnixTransportError;
use serde_json::json;

use crate::doctor::{run_doctor, DoctorOptions};
use crate::sanitize::redact_user_paths;

pub fn live_instance_lock_owner_pid(doc_dir: &Path) -> Option<i32> {
    mi_macos::DocumentInstanceLock::owner_pid(doc_dir)
        .filter(|&pid| pid > 0 && mi_macos::is_process_alive(pid))
}

pub fn default_doc_dir() -> PathBuf {
    if let Ok(raw) = std::env::var("MI_DOCUMENT_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("Library/Application Support/MicroInput");
        }
    }
    PathBuf::from("Library/Application Support/MicroInput")
}

pub const fn exit_code_for_error(code: AgentErrorCode) -> i32 {
    match code {
        AgentErrorCode::InvalidRequest | AgentErrorCode::UnsupportedVersion => 2,
        AgentErrorCode::AppNotRunning | AgentErrorCode::SocketUnavailable => 3,
        AgentErrorCode::PolicyDenied
        | AgentErrorCode::ConfirmRequired
        | AgentErrorCode::InvalidConfirmToken => 4,
        AgentErrorCode::Conflict | AgentErrorCode::StaleRevision | AgentErrorCode::Busy => 5,
        AgentErrorCode::NotFound | AgentErrorCode::RuntimeError | AgentErrorCode::HardwareError => {
            6
        }
    }
}

pub fn exit_code_for_response(resp: &AgentRpcResponse) -> i32 {
    if resp.ok {
        0
    } else {
        resp.error
            .as_ref()
            .map(|e| exit_code_for_error(e.code))
            .unwrap_or(6)
    }
}

pub fn parse_section(raw: &str) -> Result<AgentSection, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "status" => Ok(AgentSection::Status),
        "profiles" => Ok(AgentSection::Profiles),
        "board" => Ok(AgentSection::Board),
        "sessions" => Ok(AgentSection::Sessions),
        "lighting" => Ok(AgentSection::Lighting),
        "device" => Ok(AgentSection::Device),
        "capabilities" => Ok(AgentSection::Capabilities),
        other => Err(format!(
            "unknown section '{other}' (expected one of: status, profiles, board, sessions, lighting, device, capabilities)"
        )),
    }
}

pub fn parse_query_target(raw: &str) -> Result<AgentQueryTarget, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "profile" => Ok(AgentQueryTarget::Profile),
        "layer" => Ok(AgentQueryTarget::Layer),
        "slot" => Ok(AgentQueryTarget::Slot),
        "actions" => Ok(AgentQueryTarget::Actions),
        "sessions" => Ok(AgentQueryTarget::Sessions),
        "device" => Ok(AgentQueryTarget::Device),
        "diagnostics_summary" => Ok(AgentQueryTarget::DiagnosticsSummary),
        "capabilities" => Ok(AgentQueryTarget::Capabilities),
        other => Err(format!(
            "unknown query target '{other}' (expected one of: profile, layer, slot, actions, sessions, device, diagnostics_summary, capabilities)"
        )),
    }
}

fn socket_peer_error(doc_dir: &Path) -> AgentRpcResponse {
    AgentRpcResponse::err(
        AgentErrorCode::SocketUnavailable,
        "agent.sock failed owner/mode security check (expected 0600 socket in 0700 directory)",
        Some(json!({
            "socket_path": redact_user_paths(&agent_socket_path(doc_dir).display().to_string()),
        })),
    )
}

fn invalid_reply_error() -> AgentRpcResponse {
    AgentRpcResponse::err(
        AgentErrorCode::RuntimeError,
        "agent.sock returned an invalid or oversized reply",
        None,
    )
}

pub fn execute_status(doc_dir: &Path) -> AgentRpcResponse {
    let transport = agent_client_transport(doc_dir);
    match call_agent_rpc(&transport, &AgentRpcRequest::new(AgentRpcOp::Status)) {
        Ok(resp) => resp,
        Err(UnixTransportError::Unavailable) => offline::offline_status(doc_dir),
        Err(UnixTransportError::InvalidPeer) => socket_peer_error(doc_dir),
        Err(UnixTransportError::InvalidReply) => invalid_reply_error(),
    }
}

pub fn execute_snapshot(doc_dir: &Path, sections: Option<Vec<AgentSection>>) -> AgentRpcResponse {
    let transport = agent_client_transport(doc_dir);
    let req = AgentRpcRequest::new(AgentRpcOp::Snapshot {
        sections: sections.clone(),
    });
    match call_agent_rpc(&transport, &req) {
        Ok(resp) => resp,
        Err(UnixTransportError::Unavailable) => offline::offline_snapshot(doc_dir, sections),
        Err(UnixTransportError::InvalidPeer) => socket_peer_error(doc_dir),
        Err(UnixTransportError::InvalidReply) => invalid_reply_error(),
    }
}

pub fn execute_query(doc_dir: &Path, query: AgentQuery) -> AgentRpcResponse {
    if query.target == AgentQueryTarget::Slot {
        if let Some(slot) = query.slot {
            if slot >= 20 {
                return AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    format!("slot {slot} out of range (expected 0..20)"),
                    None,
                );
            }
        }
    }
    let transport = agent_client_transport(doc_dir);
    let req = AgentRpcRequest::new(AgentRpcOp::Query(query.clone()));
    match call_agent_rpc(&transport, &req) {
        Ok(resp) => resp,
        Err(UnixTransportError::Unavailable) => offline::offline_query(doc_dir, query),
        Err(UnixTransportError::InvalidPeer) => socket_peer_error(doc_dir),
        Err(UnixTransportError::InvalidReply) => invalid_reply_error(),
    }
}

pub fn execute_act(doc_dir: &Path, act: AgentActRequest) -> AgentRpcResponse {
    if act.intent.trim().is_empty() {
        return AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            "intent must not be empty",
            None,
        );
    }
    if !act.args.is_object() && !act.args.is_null() {
        return AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            "act args must be a JSON object",
            None,
        );
    }
    let transport = agent_client_transport(doc_dir);
    match call_agent_rpc(&transport, &AgentRpcRequest::new(AgentRpcOp::Act(act))) {
        Ok(resp) => resp,
        Err(UnixTransportError::Unavailable) => {
            let sock = redact_user_paths(&agent_socket_path(doc_dir).display().to_string());
            if let Some(owner_pid) = live_instance_lock_owner_pid(doc_dir) {
                AgentRpcResponse::err(
                    AgentErrorCode::SocketUnavailable,
                    "Micro Input is running, but its local agent socket is unavailable or timed out",
                    Some(json!({
                        "owner_pid": owner_pid,
                        "socket_path": sock,
                        "hint": "Run `mi doctor` to inspect agent.sock permissions, path length, or restart Micro Input.",
                    })),
                )
            } else {
                AgentRpcResponse::err(
                    AgentErrorCode::AppNotRunning,
                    "Micro Input is not running; open \"Micro Input\" and retry",
                    Some(json!({
                        "socket_path": sock,
                        "hint": "Launch \"Micro Input\" (e.g. `open -a \"Micro Input\"`) to enable live mutations.",
                    })),
                )
            }
        }
        Err(UnixTransportError::InvalidPeer) => socket_peer_error(doc_dir),
        Err(UnixTransportError::InvalidReply) => invalid_reply_error(),
    }
}

fn live_runtime_perf(transport: &mi_ipc::UnixJsonTransport) -> Option<serde_json::Value> {
    let query = AgentQuery {
        target: AgentQueryTarget::DiagnosticsSummary,
        profile_id: None,
        layer_id: None,
        slot: None,
        filter: None,
        limit: None,
    };
    let response =
        call_agent_rpc(transport, &AgentRpcRequest::new(AgentRpcOp::Query(query))).ok()?;
    if !response.ok {
        return None;
    }
    let mut result = response.result?;
    let perf = result.get_mut("runtime_perf")?;
    perf.is_object().then(|| perf.take())
}

pub fn execute_doctor(options: &DoctorOptions) -> AgentRpcResponse {
    run_doctor(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_mapping_matches_v2_contract() {
        assert_eq!(exit_code_for_error(AgentErrorCode::InvalidRequest), 2);
        assert_eq!(exit_code_for_error(AgentErrorCode::UnsupportedVersion), 2);
        assert_eq!(exit_code_for_error(AgentErrorCode::AppNotRunning), 3);
        assert_eq!(exit_code_for_error(AgentErrorCode::SocketUnavailable), 3);
        assert_eq!(exit_code_for_error(AgentErrorCode::PolicyDenied), 4);
        assert_eq!(exit_code_for_error(AgentErrorCode::ConfirmRequired), 4);
        assert_eq!(exit_code_for_error(AgentErrorCode::InvalidConfirmToken), 4);
        assert_eq!(exit_code_for_error(AgentErrorCode::Conflict), 5);
        assert_eq!(exit_code_for_error(AgentErrorCode::StaleRevision), 5);
        assert_eq!(exit_code_for_error(AgentErrorCode::Busy), 5);
        assert_eq!(exit_code_for_error(AgentErrorCode::NotFound), 6);
        assert_eq!(exit_code_for_error(AgentErrorCode::RuntimeError), 6);
        assert_eq!(exit_code_for_error(AgentErrorCode::HardwareError), 6);
    }
}
