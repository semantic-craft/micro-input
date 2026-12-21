use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{UnixJsonTransport, UnixTransportError};

pub const AGENT_API_VERSION: u32 = 2;
pub const AGENT_SOCKET_FILENAME: &str = "agent.sock";
pub const AGENT_REQUEST_LIMIT: usize = 64 * 1024;
pub const AGENT_RESPONSE_LIMIT: usize = 1024 * 1024;
pub const AGENT_POLL_TIMEOUT: Duration = Duration::from_millis(1_500);
pub const AGENT_SOCKET_TIMEOUT: Duration = Duration::from_millis(3_500);

pub fn agent_socket_path(doc_dir: &Path) -> PathBuf {
    doc_dir.join(AGENT_SOCKET_FILENAME)
}

pub fn agent_client_transport(doc_dir: &Path) -> UnixJsonTransport {
    UnixJsonTransport {
        path: agent_socket_path(doc_dir),
        request_limit: AGENT_REQUEST_LIMIT,
        response_limit: AGENT_RESPONSE_LIMIT,
        timeout: AGENT_SOCKET_TIMEOUT,
    }
}

pub fn call_agent_rpc(
    transport: &UnixJsonTransport,
    request: &AgentRpcRequest,
) -> Result<AgentRpcResponse, UnixTransportError> {
    let encoded = serde_json::to_vec(request).map_err(|_| UnixTransportError::InvalidReply)?;
    let raw_reply = transport.exchange_concurrent(&encoded)?;
    serde_json::from_slice(&raw_reply).map_err(|_| UnixTransportError::InvalidReply)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentErrorCode {
    InvalidRequest,
    UnsupportedVersion,
    AppNotRunning,
    SocketUnavailable,
    PolicyDenied,
    ConfirmRequired,
    InvalidConfirmToken,
    Conflict,
    StaleRevision,
    NotFound,
    Busy,
    RuntimeError,
    HardwareError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllowTier {
    Safe,
    ConfirmRequired,
    Denied,
}

pub use AllowTier as IntentPolicy;

pub const SAFE_INTENTS: &[&str] = &[
    "switch_profile",
    "browse_profile",
    "select_layer",
    "select_slot",
    "create_profile",
    "rename_profile",
    "duplicate_profile",
    "create_layer",
    "rename_layer",
    "duplicate_layer",
    "bind_slot_action",
    "unbind_slot",
    "set_lighting",
    "toggle_execution",
    "set_profile_locked",
    "set_ui_language",
    "set_bottom_row_layout",
    "toggle_quick_switch_profile",
    "acknowledge_sessions",
    "undo",
    "redo",
    "refresh_device",
    "export_diagnostics",
];

pub const CONFIRM_REQUIRED_INTENTS: &[&str] = &[
    "delete_profile",
    "delete_layer",
    "delete_macro",
    "delete_multi",
    "reset_board_layer_plan",
    "restore_default_layout",
    "reset_layer_lighting",
    "confirm_staged_preset_import",
];

pub const DENIED_INTENTS: &[&str] = &[
    "firmware_install",
    "firmware_prepare",
    "firmware_download",
    "firmware_check",
    "enable_shell_execution",
    "set_command_execution_enabled",
    "raw_shell_command",
    "paste_text",
    "assign_custom_text",
    "simulate_key_press",
    "send_agent_prompt",
    "v070_write_config",
    "v070_rename_device",
    "v070_set_deadzone",
    "v070_set_pm",
    "v070_set_joystick_mode",
    "v070_apply_mouse_config",
    "v070_apply_mouse_preset",
    "v070_apply_sa_rgb",
    "provision_board_layers",
    "restore_board_layers",
    "take_prepared_candidate",
    "import_preset",
    "stage_preset_import",
];

pub fn classify_intent(intent: &str) -> Option<IntentPolicy> {
    if intent.starts_with("firmware_") || DENIED_INTENTS.contains(&intent) {
        return Some(AllowTier::Denied);
    }
    if SAFE_INTENTS.contains(&intent) {
        return Some(AllowTier::Safe);
    }
    if CONFIRM_REQUIRED_INTENTS.contains(&intent) {
        return Some(AllowTier::ConfirmRequired);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSection {
    Status,
    Profiles,
    Board,
    Sessions,
    Lighting,
    Device,
    Capabilities,
}

impl AgentSection {
    pub const DEFAULT_SNAPSHOT: [Self; 6] = [
        Self::Status,
        Self::Profiles,
        Self::Board,
        Self::Lighting,
        Self::Device,
        Self::Capabilities,
    ];

    pub const ALL: [Self; 7] = [
        Self::Status,
        Self::Profiles,
        Self::Board,
        Self::Sessions,
        Self::Lighting,
        Self::Device,
        Self::Capabilities,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Profiles => "profiles",
            Self::Board => "board",
            Self::Sessions => "sessions",
            Self::Lighting => "lighting",
            Self::Device => "device",
            Self::Capabilities => "capabilities",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentQueryTarget {
    Profile,
    Layer,
    Slot,
    Actions,
    Sessions,
    Device,
    DiagnosticsSummary,
    Capabilities,
}

impl AgentQueryTarget {
    pub const ALL: [Self; 8] = [
        Self::Profile,
        Self::Layer,
        Self::Slot,
        Self::Actions,
        Self::Sessions,
        Self::Device,
        Self::DiagnosticsSummary,
        Self::Capabilities,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Layer => "layer",
            Self::Slot => "slot",
            Self::Actions => "actions",
            Self::Sessions => "sessions",
            Self::Device => "device",
            Self::DiagnosticsSummary => "diagnostics_summary",
            Self::Capabilities => "capabilities",
        }
    }
}

pub fn parse_section(raw: &str) -> Result<AgentSection, String> {
    let name = raw.trim().to_ascii_lowercase();
    AgentSection::ALL
        .into_iter()
        .find(|section| section.as_str() == name)
        .ok_or_else(|| {
            format!(
                "unknown section '{name}' (expected one of: {})",
                AgentSection::ALL.map(AgentSection::as_str).join(", ")
            )
        })
}

pub fn parse_query_target(raw: &str) -> Result<AgentQueryTarget, String> {
    let name = raw.trim().to_ascii_lowercase();
    AgentQueryTarget::ALL
        .into_iter()
        .find(|target| target.as_str() == name)
        .ok_or_else(|| {
            format!(
                "unknown query target '{name}' (expected one of: {})",
                AgentQueryTarget::ALL
                    .map(AgentQueryTarget::as_str)
                    .join(", ")
            )
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentQuery {
    pub target: AgentQueryTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

fn default_args() -> Value {
    Value::Object(serde_json::Map::new())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentActRequest {
    pub intent: String,
    #[serde(default = "default_args")]
    pub args: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AgentRpcOp {
    Status,
    Snapshot {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sections: Option<Vec<AgentSection>>,
    },
    Query(AgentQuery),
    Act(AgentActRequest),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRpcRequest {
    pub api_version: u32,
    #[serde(flatten)]
    pub op: AgentRpcOp,
}

impl AgentRpcRequest {
    pub fn new(op: AgentRpcOp) -> Self {
        Self {
            api_version: AGENT_API_VERSION,
            op,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRpcError {
    pub code: AgentErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRpcResponse {
    pub api_version: u32,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<AgentRpcError>,
}

impl AgentRpcResponse {
    pub fn ok(result: Value) -> Self {
        Self {
            api_version: AGENT_API_VERSION,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(code: AgentErrorCode, message: impl Into<String>, details: Option<Value>) -> Self {
        Self {
            api_version: AGENT_API_VERSION,
            ok: false,
            result: None,
            error: Some(AgentRpcError {
                code,
                message: message.into(),
                details,
            }),
        }
    }
}

pub fn decode_agent_request(raw: &[u8]) -> Result<AgentRpcRequest, AgentRpcResponse> {
    let value: Value = serde_json::from_slice(raw).map_err(|_| {
        AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            "malformed JSON request",
            None,
        )
    })?;
    let Some(obj) = value.as_object() else {
        return Err(AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            "request must be a JSON object",
            None,
        ));
    };
    let Some(version) = obj.get("api_version").and_then(Value::as_u64) else {
        return Err(AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            "missing or non-integer api_version",
            None,
        ));
    };
    if version != u64::from(AGENT_API_VERSION) {
        return Err(AgentRpcResponse::err(
            AgentErrorCode::UnsupportedVersion,
            format!("unsupported api_version {version}; expected {AGENT_API_VERSION}"),
            Some(serde_json::json!({
                "requested_api_version": version,
                "supported_api_version": AGENT_API_VERSION,
            })),
        ));
    }
    serde_json::from_value::<AgentRpcRequest>(value).map_err(|err| {
        AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            format!("invalid request payload: {err}"),
            None,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn policy_classifier_denies_all_firmware_shell_injection_and_hardware_write_intents() {
        for denied in DENIED_INTENTS {
            assert_eq!(classify_intent(denied), Some(AllowTier::Denied), "{denied}");
        }
        assert_eq!(
            classify_intent("firmware_custom_flash"),
            Some(AllowTier::Denied)
        );
        for safe in SAFE_INTENTS {
            assert_eq!(classify_intent(safe), Some(AllowTier::Safe), "{safe}");
        }
        for confirm in CONFIRM_REQUIRED_INTENTS {
            assert_eq!(
                classify_intent(confirm),
                Some(AllowTier::ConfirmRequired),
                "{confirm}"
            );
        }
        assert_eq!(classify_intent("totally_unknown_op"), None);
    }

    #[test]
    fn parsers_accept_advertised_names_and_normalize_cli_input() {
        for section in AgentSection::ALL {
            let raw = format!(" {} ", section.as_str().to_ascii_uppercase());
            assert_eq!(parse_section(&raw), Ok(section));
            assert_eq!(serde_json::to_value(section).unwrap(), section.as_str());
        }
        for target in AgentQueryTarget::ALL {
            let raw = format!(" {} ", target.as_str().to_ascii_uppercase());
            assert_eq!(parse_query_target(&raw), Ok(target));
            assert_eq!(serde_json::to_value(target).unwrap(), target.as_str());
        }
        assert_eq!(parse_section(" PROFILE ").unwrap_err(),
            "unknown section 'profile' (expected one of: status, profiles, board, sessions, lighting, device, capabilities)");
        assert_eq!(parse_query_target(" Profiles ").unwrap_err(),
            "unknown query target 'profiles' (expected one of: profile, layer, slot, actions, sessions, device, diagnostics_summary, capabilities)");
    }

    #[test]
    fn intent_policy_distinguishes_known_tiers_from_unknown_intents() {
        assert_eq!(classify_intent("switch_profile"), Some(IntentPolicy::Safe));
        assert_eq!(
            classify_intent("delete_profile"),
            Some(IntentPolicy::ConfirmRequired)
        );
        assert_eq!(classify_intent("paste_text"), Some(IntentPolicy::Denied));
        assert_eq!(classify_intent(" SWITCH_PROFILE "), None);
    }

    #[test]
    fn wire_envelope_roundtrips_all_ops_and_rejects_bad_versions() {
        let requests = vec![
            AgentRpcRequest::new(AgentRpcOp::Status),
            AgentRpcRequest::new(AgentRpcOp::Snapshot {
                sections: Some(vec![AgentSection::Status, AgentSection::Board]),
            }),
            AgentRpcRequest::new(AgentRpcOp::Query(AgentQuery {
                target: AgentQueryTarget::Actions,
                profile_id: None,
                layer_id: None,
                slot: Some(3),
                filter: Some("copy".into()),
                limit: Some(25),
            })),
            AgentRpcRequest::new(AgentRpcOp::Act(AgentActRequest {
                intent: "switch_profile".into(),
                args: json!({"profile_id": "p1"}),
                expected_revision: Some(4),
                dry_run: true,
                confirm_token: None,
            })),
        ];

        for req in requests {
            let bytes = serde_json::to_vec(&req).unwrap();
            let decoded = decode_agent_request(&bytes).unwrap();
            assert_eq!(decoded, req);
        }

        let wrong_version =
            decode_agent_request(br#"{"api_version":1,"op":"status"}"#).unwrap_err();
        assert!(!wrong_version.ok);
        assert_eq!(
            wrong_version.error.as_ref().unwrap().code,
            AgentErrorCode::UnsupportedVersion
        );

        let bad_json = decode_agent_request(b"not-json").unwrap_err();
        assert_eq!(
            bad_json.error.as_ref().unwrap().code,
            AgentErrorCode::InvalidRequest
        );
    }

    #[test]
    fn error_codes_and_allow_tiers_serialize_as_snake_case() {
        assert_eq!(
            serde_json::to_value(AgentErrorCode::ConfirmRequired).unwrap(),
            json!("confirm_required")
        );
        assert_eq!(
            serde_json::to_value(AgentErrorCode::InvalidConfirmToken).unwrap(),
            json!("invalid_confirm_token")
        );
        assert_eq!(
            serde_json::to_value(AgentErrorCode::StaleRevision).unwrap(),
            json!("stale_revision")
        );
        assert_eq!(
            serde_json::to_value(AllowTier::ConfirmRequired).unwrap(),
            json!("confirm_required")
        );
        assert_eq!(
            agent_socket_path(Path::new("/tmp/doc")),
            PathBuf::from("/tmp/doc/agent.sock")
        );
    }
}
