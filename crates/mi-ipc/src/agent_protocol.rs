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
