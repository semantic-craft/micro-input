use std::collections::{BTreeSet, VecDeque};
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use mi_ipc::agent_protocol::{
    agent_socket_path, decode_agent_request, AgentActRequest, AgentErrorCode, AgentQuery,
    AgentQueryTarget, AgentRpcOp, AgentRpcRequest, AgentRpcResponse, AgentSection, AllowTier,
    AGENT_API_VERSION, AGENT_POLL_TIMEOUT,
};
use mi_ipc::is_prompt_or_paste_command;
use mi_ipc::server::{UnixJsonServer, UnixServerConfig};
pub use mi_ipc::{
    classify_intent, redact_user_paths, sanitize_external_text, UntrustedExternalText,
    CONFIRM_REQUIRED_INTENTS, DENIED_INTENTS, EXTERNAL_TEXT_MAX_CHARS, SAFE_INTENTS,
    TRUST_UNTRUSTED_EXTERNAL,
};
use mi_model::agent_snapshot::{
    query_options, resolve_layer, summarize_layer_lighting, AgentProjection,
};
use mi_model::draft::{Action, ActionKind};
use mi_model::host_router::BottomRowLayout;
use mi_model::lighting::{
    color_from_hex, Edit as LightingEdit, Effect as LightingEffect, Lighting, Zone as LightingZone,
};
use mi_model::UiLanguagePreference;
use serde_json::{json, Map, Value};

use crate::canvas::{CanvasAction, ControlSurfaceId};
use crate::editors::{EditorAction, EditorModalProjection};
use crate::header::HeaderAction;
use crate::lighting_arbiter::{sha256_hex, FourAppAgentPhase};
use crate::runtime_inbox::{
    agent_reply_channel, AgentRpcClaim, AgentRpcEnqueueError, PendingAgentRpc, RuntimeInbox,
};
use crate::session_strip::{
    AmbientColorPreset, LightingBrightnessPreset, LightingTimeoutPreset, SessionStripAction,
};
use crate::sidebar::{ProfileCommand, SidebarAction};
use crate::status_menu::StatusMenuAction;
use crate::store::{DeviceWorkflowAction, WorkbenchCommand, WorkbenchError, WorkbenchStore};
use crate::v070_hardware::V070HardwareAction;

pub const CONFIRM_TOKEN_TTL: Duration = Duration::from_secs(60);
pub const CONFIRM_TOKEN_MAX_LIVE: usize = 32;
pub use mi_model::agent_snapshot::{QUERY_DEFAULT_LIMIT, QUERY_MAX_LIMIT};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmBinding {
    pub intent: String,
    pub target_fingerprint: String,
    pub document_revision: u64,
    pub active_profile_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmConsumeError {
    InvalidOrExpired,
    StaleRevision {
        token_revision: u64,
        current_revision: u64,
        token_active_profile_id: Option<String>,
        current_active_profile_id: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct ConfirmTokenEntry {
    token: String,
    binding: ConfirmBinding,
    expires_at: Instant,
}

#[derive(Debug, Default)]
pub struct ConfirmTokenStore {
    entries: VecDeque<ConfirmTokenEntry>,
}

impl ConfirmTokenStore {
    fn evict_expired(&mut self, now: Instant) {
        self.entries.retain(|entry| entry.expires_at > now);
    }

    pub fn issue(&mut self, binding: ConfirmBinding, now: Instant) -> String {
        self.evict_expired(now);
        while self.entries.len() >= CONFIRM_TOKEN_MAX_LIVE {
            self.entries.pop_front();
        }
        let token = format!("cfm-{}", mi_model::document::new_id());
        self.entries.push_back(ConfirmTokenEntry {
            token: token.clone(),
            binding,
            expires_at: now + CONFIRM_TOKEN_TTL,
        });
        token
    }

    pub fn consume(
        &mut self,
        token: &str,
        expected: &ConfirmBinding,
        now: Instant,
    ) -> Result<(), ConfirmConsumeError> {
        self.evict_expired(now);
        let Some(pos) = self.entries.iter().position(|entry| entry.token == token) else {
            return Err(ConfirmConsumeError::InvalidOrExpired);
        };
        let entry = self.entries.remove(pos).unwrap();
        if entry.binding.intent != expected.intent
            || entry.binding.target_fingerprint != expected.target_fingerprint
        {
            return Err(ConfirmConsumeError::InvalidOrExpired);
        }
        if entry.binding.document_revision != expected.document_revision
            || entry.binding.active_profile_id != expected.active_profile_id
        {
            return Err(ConfirmConsumeError::StaleRevision {
                token_revision: entry.binding.document_revision,
                current_revision: expected.document_revision,
                token_active_profile_id: entry.binding.active_profile_id,
                current_active_profile_id: expected.active_profile_id.clone(),
            });
        }
        Ok(())
    }

    pub fn live_len(&self) -> usize {
        self.entries.len()
    }
}

pub(crate) fn start_agent_ipc_server(
    doc_dir: &Path,
    inbox: RuntimeInbox,
) -> Option<UnixJsonServer> {
    let sock_path = agent_socket_path(doc_dir);
    let handler = move |raw: &[u8]| -> Vec<u8> {
        let request = match decode_agent_request(raw) {
            Ok(req) => req,
            Err(err_resp) => return serde_json::to_vec(&err_resp).unwrap_or_default(),
        };
        let (reply_tx, reply_rx) = agent_reply_channel();
        let claim = AgentRpcClaim::new();
        match inbox.send_agent_rpc(PendingAgentRpc {
            request,
            reply: reply_tx,
            claim: claim.clone(),
        }) {
            Ok(()) => {}
            Err(AgentRpcEnqueueError::Busy) => {
                let resp = AgentRpcResponse::err(
                    AgentErrorCode::Busy,
                    "agent RPC queue is full; retry shortly",
                    None,
                );
                return serde_json::to_vec(&resp).unwrap_or_default();
            }
            Err(AgentRpcEnqueueError::Closed) => {
                let resp = AgentRpcResponse::err(
                    AgentErrorCode::SocketUnavailable,
                    "Micro Input runtime is shutting down",
                    None,
                );
                return serde_json::to_vec(&resp).unwrap_or_default();
            }
        }
        let response = match reply_rx.recv_timeout(AGENT_POLL_TIMEOUT) {
            Ok(resp) => resp,
            Err(RecvTimeoutError::Timeout) => {
                if claim.try_cancel() {
                    AgentRpcResponse::err(
                        AgentErrorCode::RuntimeError,
                        "timed out waiting for WorkbenchStore poll",
                        None,
                    )
                } else {
                    match reply_rx.recv_timeout(Duration::from_millis(500)) {
                        Ok(resp) => resp,
                        Err(_) => AgentRpcResponse::err(
                            AgentErrorCode::RuntimeError,
                            "timed out waiting for WorkbenchStore poll",
                            None,
                        ),
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => AgentRpcResponse::err(
                AgentErrorCode::SocketUnavailable,
                "Micro Input runtime closed before replying",
                None,
            ),
        };
        serde_json::to_vec(&response).unwrap_or_default()
    };

    match UnixJsonServer::bind(sock_path.clone(), UnixServerConfig::default(), handler) {
        Ok(server) => Some(server),
        Err(err) => {
            let safe_path = redact_user_paths(&sock_path.display().to_string());
            let safe_err = redact_user_paths(&err.to_string());
            eprintln!("mi-core agent IPC server disabled ({safe_path}): {safe_err}");
            None
        }
    }
}

pub fn handle_request(store: &mut WorkbenchStore, request: AgentRpcRequest) -> AgentRpcResponse {
    handle_request_at(store, request, Instant::now())
}

pub fn handle_request_at(
    store: &mut WorkbenchStore,
    request: AgentRpcRequest,
    now: Instant,
) -> AgentRpcResponse {
    store.process_agent_request(request, now)
}
impl WorkbenchStore {
    pub(super) fn process_agent_request(
        &mut self,
        request: AgentRpcRequest,
        now: Instant,
    ) -> AgentRpcResponse {
        if request.api_version != AGENT_API_VERSION {
            return AgentRpcResponse::err(
                AgentErrorCode::UnsupportedVersion,
                format!(
                    "unsupported api_version {}; expected {AGENT_API_VERSION}",
                    request.api_version
                ),
                Some(json!({
                    "requested_api_version": request.api_version,
                    "supported_api_version": AGENT_API_VERSION,
                })),
            );
        }
        match request.op {
            AgentRpcOp::Status => AgentRpcResponse::ok(self.build_status_value()),
            AgentRpcOp::Snapshot { sections } => {
                let requested = sections.unwrap_or_else(|| AgentSection::DEFAULT_SNAPSHOT.to_vec());
                let mut out = Map::new();
                let mut seen = BTreeSet::new();
                for section in requested {
                    if !seen.insert(section.as_str()) {
                        continue;
                    }
                    let value = match section {
                        AgentSection::Status => self.build_status_value(),
                        AgentSection::Profiles => self.build_profiles_section(),
                        AgentSection::Board => self.build_board_section(),
                        AgentSection::Sessions => self.build_sessions_section(),
                        AgentSection::Lighting => self.build_lighting_section(),
                        AgentSection::Device => self.build_device_section(),
                        AgentSection::Capabilities => build_capabilities_section(),
                    };
                    out.insert(section.as_str().to_string(), value);
                }
                AgentRpcResponse::ok(Value::Object(out))
            }
            AgentRpcOp::Query(query) => self.handle_query(query),
            AgentRpcOp::Act(act) => self.handle_act(act, now),
        }
    }
}
mod query;
use query::build_capabilities_section;
mod planning;
fn is_denied_slot_action(action: &Action) -> bool {
    match serde_json::from_value::<ActionKind>(action.payload.clone()) {
        Ok(
            ActionKind::ShellCommand { .. } | ActionKind::Text { .. } | ActionKind::OpenUrl { .. },
        ) => true,
        Ok(ActionKind::AgentCommand { command, .. }) => is_prompt_or_paste_command(&command),
        Err(_) => true,
        Ok(_) => false,
    }
}

const PROJECTION: AgentProjection =
    AgentProjection::new(sanitize_external_text, is_prompt_or_paste_command);

fn args_object(args: &Value) -> Result<Map<String, Value>, AgentRpcResponse> {
    match args {
        Value::Null => Ok(Map::new()),
        Value::Object(map) => Ok(map.clone()),
        _ => Err(AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            "act args must be a JSON object",
            None,
        )),
    }
}

fn require_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, AgentRpcResponse> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AgentRpcResponse::err(
                AgentErrorCode::InvalidRequest,
                format!("missing or empty string argument '{key}'"),
                None,
            )
        })
}

fn optional_str<'a>(
    args: &'a Map<String, Value>,
    key: &str,
) -> Result<Option<&'a str>, AgentRpcResponse> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim()).filter(|v| !v.is_empty())),
        Some(_) => Err(AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            format!("argument '{key}' must be a string"),
            None,
        )),
    }
}

fn require_bool(args: &Map<String, Value>, key: &str) -> Result<bool, AgentRpcResponse> {
    args.get(key).and_then(Value::as_bool).ok_or_else(|| {
        AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            format!("missing boolean argument '{key}'"),
            None,
        )
    })
}

fn optional_bool(args: &Map<String, Value>, key: &str) -> Result<Option<bool>, AgentRpcResponse> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(v)) => Ok(Some(*v)),
        Some(_) => Err(AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            format!("argument '{key}' must be a boolean"),
            None,
        )),
    }
}

fn optional_u32(args: &Map<String, Value>, key: &str) -> Result<Option<u32>, AgentRpcResponse> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| {
                AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    format!("argument '{key}' must be an unsigned integer"),
                    None,
                )
            }),
    }
}

fn optional_u8(args: &Map<String, Value>, key: &str) -> Result<Option<u8>, AgentRpcResponse> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| {
                AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    format!("argument '{key}' must be an integer 0..=255"),
                    None,
                )
            }),
    }
}

fn parse_surface(raw: &str) -> Option<ControlSurfaceId> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "key0" | "key_0" | "ag00" => Some(ControlSurfaceId::Key0),
        "key1" | "key_1" | "ag01" => Some(ControlSurfaceId::Key1),
        "key2" | "key_2" | "ag02" => Some(ControlSurfaceId::Key2),
        "key3" | "key_3" | "ag03" => Some(ControlSurfaceId::Key3),
        "key4" | "key_4" | "ag04" => Some(ControlSurfaceId::Key4),
        "key5" | "key_5" | "ag05" => Some(ControlSurfaceId::Key5),
        "key6" | "key_6" | "ag06" => Some(ControlSurfaceId::Key6),
        "key7" | "key_7" | "ag07" => Some(ControlSurfaceId::Key7),
        "key8" | "key_8" | "ag08" => Some(ControlSurfaceId::Key8),
        "key9" | "key_9" | "ag09" => Some(ControlSurfaceId::Key9),
        "key10" | "key_10" | "ag10" => Some(ControlSurfaceId::Key10),
        "key11" | "key_11" | "ag11" => Some(ControlSurfaceId::Key11),
        "key12" | "key_12" | "ag12" => Some(ControlSurfaceId::Key12),
        "encoderccw" | "encoder_ccw" | "ag13" => Some(ControlSurfaceId::EncoderCcw),
        "encodercw" | "encoder_cw" | "ag14" => Some(ControlSurfaceId::EncoderCw),
        "encoderpress" | "encoder_press" | "enc_clk" => Some(ControlSurfaceId::EncoderPress),
        "encoderhold" | "encoder_hold" | "enc_hold" => Some(ControlSurfaceId::EncoderHold),
        "joystick" | "ag15" => Some(ControlSurfaceId::Joystick),
        _ => None,
    }
}

fn parse_ui_language(raw: &str) -> Option<UiLanguagePreference> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "system" => Some(UiLanguagePreference::System),
        "zh-hans" | "zh_hans" | "zhhans" | "zh" => Some(UiLanguagePreference::ZhHans),
        "en" | "english" => Some(UiLanguagePreference::En),
        _ => None,
    }
}

fn parse_bottom_row_layout(raw: &str) -> Option<BottomRowLayout> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "split" => Some(BottomRowLayout::Split),
        "merged" => Some(BottomRowLayout::Merged),
        _ => None,
    }
}

fn parse_ambient_color(raw: &str) -> Option<AmbientColorPreset> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pure_white" | "purewhite" | "white" => Some(AmbientColorPreset::PureWhite),
        "emerald_green" | "emeraldgreen" | "green" => Some(AmbientColorPreset::EmeraldGreen),
        "ocean_blue" | "oceanblue" | "blue" => Some(AmbientColorPreset::OceanBlue),
        "cyan_teal" | "cyanteal" | "cyan" | "teal" => Some(AmbientColorPreset::CyanTeal),
        "amber_gold" | "ambergold" | "amber" | "gold" => Some(AmbientColorPreset::AmberGold),
        _ => None,
    }
}

fn parse_brightness_preset(raw: &str) -> Option<LightingBrightnessPreset> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "soft" | "low" => Some(LightingBrightnessPreset::Soft),
        "standard" | "medium" => Some(LightingBrightnessPreset::Standard),
        "bright" | "high" => Some(LightingBrightnessPreset::Bright),
        _ => None,
    }
}

fn parse_timeout_preset(raw: &str) -> Option<LightingTimeoutPreset> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "one_minute" | "oneminute" | "1m" | "60s" => Some(LightingTimeoutPreset::OneMinute),
        "three_minutes" | "threeminutes" | "3m" | "180s" => {
            Some(LightingTimeoutPreset::ThreeMinutes)
        }
        "five_minutes" | "fiveminutes" | "5m" | "300s" => Some(LightingTimeoutPreset::FiveMinutes),
        "never" | "always_on" => Some(LightingTimeoutPreset::Never),
        _ => None,
    }
}

fn parse_lighting_zone(raw: &str) -> Option<LightingZone> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "backlight" => Some(LightingZone::Backlight),
        "underglow" => Some(LightingZone::Underglow),
        _ => None,
    }
}

fn parse_lighting_effect(raw: &str) -> Option<LightingEffect> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" => Some(LightingEffect::Off),
        "solid" => Some(LightingEffect::Solid),
        "snake" => Some(LightingEffect::Snake),
        "rainbow" => Some(LightingEffect::Rainbow),
        "breath" => Some(LightingEffect::Breath),
        "gradient" => Some(LightingEffect::Gradient),
        _ => None,
    }
}

enum LightingPreviewArg {
    BeginLayer,
    ClearAll,
    TestPhase(FourAppAgentPhase),
}

fn parse_lighting_preview(value: &Value) -> Option<LightingPreviewArg> {
    match value {
        Value::Bool(true) => Some(LightingPreviewArg::BeginLayer),
        Value::Bool(false) => Some(LightingPreviewArg::ClearAll),
        Value::String(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "stop" => Some(LightingPreviewArg::ClearAll),
            "layer" | "begin" => Some(LightingPreviewArg::BeginLayer),
            "idle" => Some(LightingPreviewArg::TestPhase(FourAppAgentPhase::Idle)),
            "thinking" | "working" => {
                Some(LightingPreviewArg::TestPhase(FourAppAgentPhase::Thinking))
            }
            "awaiting_input" | "attention" | "needs_attention" => Some(
                LightingPreviewArg::TestPhase(FourAppAgentPhase::AwaitingInput),
            ),
            "completed" | "blue_dot_completed" => {
                Some(LightingPreviewArg::TestPhase(FourAppAgentPhase::Completed))
            }
            "error" => Some(LightingPreviewArg::TestPhase(FourAppAgentPhase::Error)),
            "background_active" => Some(LightingPreviewArg::TestPhase(
                FourAppAgentPhase::BackgroundActive,
            )),
            _ => None,
        },
        _ => None,
    }
}

fn map_workbench_error(err: WorkbenchError) -> AgentRpcResponse {
    let code = match &err {
        WorkbenchError::NotFound(_) => AgentErrorCode::NotFound,
        WorkbenchError::Conflict(_) | WorkbenchError::ProtectedLayerLocked => {
            AgentErrorCode::Conflict
        }
        WorkbenchError::InvalidInput(_) => AgentErrorCode::InvalidRequest,
        WorkbenchError::HardwareUnavailable(_) => AgentErrorCode::HardwareError,
        WorkbenchError::Storage(_) | WorkbenchError::Routing(_) | WorkbenchError::Preset(_) => {
            AgentErrorCode::RuntimeError
        }
    };
    let message = match err {
        WorkbenchError::ProtectedLayerLocked => {
            "protected native OAI layer is locked for editing".into()
        }
        other => redact_user_paths(&other.to_string()),
    };
    AgentRpcResponse::err(code, message, None)
}

struct PreparedIntent {
    tier: AllowTier,
    target_fingerprint: String,
    preview: Value,
    plan: IntentPlan,
}

enum IntentPlan {
    SwitchProfile {
        profile_id: String,
    },
    BrowseProfile {
        profile_id: String,
    },
    SelectLayer {
        profile_id: Option<String>,
        layer_id: String,
    },
    SelectSlot {
        slot: Option<u32>,
        surface: Option<ControlSurfaceId>,
    },
    CreateProfile {
        name: String,
    },
    RenameProfile {
        profile_id: String,
        name: String,
    },
    DuplicateProfile {
        profile_id: String,
        name: String,
    },
    CreateLayer {
        profile_id: Option<String>,
        name: String,
    },
    RenameLayer {
        profile_id: String,
        layer_id: String,
        name: String,
    },
    DuplicateLayer {
        profile_id: String,
        layer_id: String,
        name: String,
    },
    BindSlotAction {
        profile_id: String,
        layer_id: String,
        slot: Option<u32>,
        surface: Option<ControlSurfaceId>,
        action_id: String,
    },
    UnbindSlot {
        profile_id: String,
        layer_id: String,
        slot: Option<u32>,
        surface: Option<ControlSurfaceId>,
    },
    SetLighting(LightingChanges),
    ToggleExecution {
        enabled: bool,
    },
    SetProfileLocked {
        locked: bool,
    },
    SetUiLanguage {
        preference: UiLanguagePreference,
    },
    SetBottomRowLayout {
        layout: BottomRowLayout,
    },
    ToggleQuickSwitchProfile {
        profile_id: String,
    },
    AcknowledgeSessions,
    Undo,
    Redo,
    RefreshDevice,
    ExportDiagnostics,
    DeleteProfile {
        profile_id: String,
    },
    DeleteLayer {
        profile_id: String,
        layer_id: String,
    },
    DeleteMacro {
        macro_id: String,
    },
    DeleteMulti {
        multi_id: String,
    },
    ResetBoardLayerPlan,
    RestoreDefaultLayout {
        profile_id: String,
        layer_id: String,
    },
    ResetLayerLighting {
        profile_id: String,
        layer_id: String,
    },
    ConfirmStagedPresetImport,
}

struct LightingChanges {
    target_profile_id: Option<String>,
    target_layer_id: Option<String>,
    lighting_enabled: Option<bool>,
    auto_session_color: Option<bool>,
    only_glow_on_attention_or_completed: Option<bool>,
    glow_on_working: Option<bool>,
    ambient_color: Option<AmbientColorPreset>,
    working_color: Option<AmbientColorPreset>,
    brightness: Option<LightingBrightnessPreset>,
    timeout: Option<LightingTimeoutPreset>,
    session_sa_rgb_sync: Option<bool>,
    zone: LightingZone,
    all_layers: bool,
    edits: Vec<LightingEdit>,
    preview: Option<LightingPreviewArg>,
}

impl WorkbenchStore {
    fn handle_act(&mut self, req: AgentActRequest, now: Instant) -> AgentRpcResponse {
        let intent = req.intent.trim().to_string();
        let Some(tier) = classify_intent(&intent) else {
            return AgentRpcResponse::err(
                AgentErrorCode::InvalidRequest,
                format!("unknown action intent: {intent}"),
                None,
            );
        };
        if tier == AllowTier::Denied {
            return AgentRpcResponse::err(
                AgentErrorCode::PolicyDenied,
                format!("intent '{intent}' is forbidden by Agent Gateway security policy"),
                Some(json!({
                    "allow_tier": AllowTier::Denied,
                    "intent": intent,
                })),
            );
        }

        let current_rev = self.document_store.draft.revision;
        if let Some(expected_rev) = req.expected_revision {
            if expected_rev != current_rev {
                return AgentRpcResponse::err(
                    AgentErrorCode::StaleRevision,
                    format!("expected document_revision {expected_rev}, current is {current_rev}"),
                    Some(json!({
                        "expected_revision": expected_rev,
                        "current_revision": current_rev,
                    })),
                );
            }
        }

        let args = match args_object(&req.args) {
            Ok(map) => map,
            Err(resp) => return resp,
        };
        let prepared = match self.prepare_intent(tier, &intent, &args) {
            Ok(p) => p,
            Err(resp) => return resp,
        };

        let active_profile_id = self.resolved_active_profile_id();
        if prepared.tier == AllowTier::ConfirmRequired {
            let binding = ConfirmBinding {
                intent: intent.clone(),
                target_fingerprint: prepared.target_fingerprint.clone(),
                document_revision: current_rev,
                active_profile_id: active_profile_id.clone(),
            };
            if req.dry_run {
                let token = self.agent_confirm_tokens.issue(binding, now);
                return AgentRpcResponse::ok(json!({
                    "dry_run": true,
                    "allow_tier": AllowTier::ConfirmRequired,
                    "intent": intent,
                    "preview": prepared.preview,
                    "confirm_token": token,
                    "expires_in_secs": CONFIRM_TOKEN_TTL.as_secs(),
                    "document_revision": current_rev,
                    "active_profile_id": active_profile_id,
                }));
            }
            let Some(token) = req
                .confirm_token
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
            else {
                return AgentRpcResponse::err(
                AgentErrorCode::ConfirmRequired,
                format!(
                    "intent '{intent}' requires confirmation; run with dry_run: true to obtain a confirm_token"
                ),
                Some(json!({
                    "allow_tier": AllowTier::ConfirmRequired,
                    "intent": intent,
                    "preview": prepared.preview,
                    "confirm_token_ttl_secs": CONFIRM_TOKEN_TTL.as_secs(),
                })),
            );
            };
            if let Err(err) = self.agent_confirm_tokens.consume(token, &binding, now) {
                return match err {
                    ConfirmConsumeError::StaleRevision {
                        token_revision,
                        current_revision,
                        token_active_profile_id,
                        current_active_profile_id,
                    } => AgentRpcResponse::err(
                        AgentErrorCode::StaleRevision,
                        "state changed after confirm_token was issued; re-run dry_run to reconfirm",
                        Some(json!({
                            "token_revision": token_revision,
                            "current_revision": current_revision,
                            "token_active_profile_id": token_active_profile_id,
                            "current_active_profile_id": current_active_profile_id,
                        })),
                    ),
                    ConfirmConsumeError::InvalidOrExpired => AgentRpcResponse::err(
                        AgentErrorCode::InvalidConfirmToken,
                        "confirm_token is invalid, expired, already consumed, or mismatched",
                        None,
                    ),
                };
            }
        } else if req.dry_run {
            return AgentRpcResponse::ok(json!({
                "dry_run": true,
                "allow_tier": AllowTier::Safe,
                "intent": intent,
                "preview": prepared.preview,
                "document_revision": current_rev,
                "host_revision": self.document_store.host_revision(),
            }));
        }

        match self.execute_plan(prepared.plan) {
            Ok(extra) => AgentRpcResponse::ok(json!({
                "dry_run": false,
                "allow_tier": prepared.tier,
                "intent": intent,
                "document_revision": self.document_store.draft.revision,
                "host_revision": self.document_store.host_revision(),
                "active_profile_id": self.resolved_active_profile_id(),
                "selected_profile_id": self.selected_profile_id(),
                "selected_layer_id": self.selected_layer_id(),
                "selected_binding_slot": self.selected_binding_slot(),
                "outcome": extra,
            })),
            Err(resp) => resp,
        }
    }

    fn create_profile(&mut self, command: ProfileCommand) -> Result<Value, AgentRpcResponse> {
        let id = self
            .mutate_profile(command, false)
            .map_err(map_workbench_error)?
            .ok_or_else(|| {
                AgentRpcResponse::err(
                    AgentErrorCode::RuntimeError,
                    "missing created profile",
                    None,
                )
            })?;
        let layer = self.document_store.draft.document.editable.graph.profiles[&id]
            .layer_order
            .first();
        Ok(json!({"created_profile_id":id,"created_layer_id":layer}))
    }

    fn execute_plan(&mut self, plan: IntentPlan) -> Result<Value, AgentRpcResponse> {
        match plan {
            IntentPlan::SwitchProfile { profile_id } => {
                self.dispatch_command(WorkbenchCommand::Sidebar(SidebarAction::SelectProfile(
                    profile_id.clone(),
                )))
                .map_err(map_workbench_error)?;
                Ok(json!({ "profile_id": profile_id }))
            }
            IntentPlan::BrowseProfile { profile_id } => {
                self.dispatch_command(WorkbenchCommand::Sidebar(SidebarAction::BrowseProfile(
                    profile_id.clone(),
                )))
                .map_err(map_workbench_error)?;
                Ok(json!({ "profile_id": profile_id }))
            }
            IntentPlan::SelectLayer {
                profile_id,
                layer_id,
            } => {
                if let Some(pid) = profile_id {
                    self.dispatch_command(WorkbenchCommand::Sidebar(SidebarAction::BrowseProfile(
                        pid,
                    )))
                    .map_err(map_workbench_error)?;
                }
                self.dispatch_command(WorkbenchCommand::Canvas(CanvasAction::SelectLayer(
                    layer_id.clone(),
                )))
                .map_err(map_workbench_error)?;
                Ok(json!({ "layer_id": layer_id }))
            }
            IntentPlan::SelectSlot { slot, surface } => {
                if let Some(action) = surface
                    .map(CanvasAction::SelectSurface)
                    .or_else(|| slot.map(CanvasAction::SelectLogicalSlot))
                {
                    self.dispatch_command(WorkbenchCommand::Canvas(action))
                        .map_err(map_workbench_error)?;
                }
                Ok(json!({
                    "selected_surface": self.projection().canvas.selected_surface,
                    "selected_slot": self.selected_binding_slot(),
                }))
            }
            IntentPlan::CreateProfile { name } => {
                self.create_profile(ProfileCommand::Create { name })
            }
            IntentPlan::DuplicateProfile { profile_id, name } => {
                self.create_profile(ProfileCommand::Duplicate { profile_id, name })
            }
            IntentPlan::RenameProfile { profile_id, name } => {
                self.mutate_profile(
                    ProfileCommand::Rename {
                        profile_id: profile_id.clone(),
                        name,
                    },
                    false,
                )
                .map_err(map_workbench_error)?;
                Ok(json!({"profile_id":profile_id}))
            }
            IntentPlan::CreateLayer { profile_id, name } => {
                let pid = profile_id
                    .or_else(|| self.selected_profile_id().map(str::to_owned))
                    .ok_or_else(|| {
                        map_workbench_error(WorkbenchError::NotFound("no profile selected".into()))
                    })?;
                let created = self
                    .create_layer(&pid, false, &name)
                    .map_err(map_workbench_error)?;
                Ok(json!({"created_layer_id":created}))
            }
            IntentPlan::RenameLayer {
                profile_id,
                layer_id,
                name,
            } => {
                self.rename_layer(&profile_id, &layer_id, &name)
                    .map_err(map_workbench_error)?;
                Ok(json!({"layer_id":layer_id}))
            }
            IntentPlan::DuplicateLayer {
                profile_id,
                layer_id,
                name,
            } => {
                let created = self
                    .duplicate_layer(&profile_id, false, &layer_id, &name)
                    .map_err(map_workbench_error)?;
                Ok(json!({"created_layer_id":created}))
            }
            IntentPlan::BindSlotAction {
                profile_id,
                layer_id,
                slot,
                surface,
                action_id,
            } => {
                let slot = self
                    .set_slot_action(&profile_id, &layer_id, slot, surface, Some(&action_id))
                    .map_err(map_workbench_error)?;
                Ok(json!({"action_id":action_id,"slot":slot}))
            }
            IntentPlan::UnbindSlot {
                profile_id,
                layer_id,
                slot,
                surface,
            } => {
                let slot = self
                    .set_slot_action(&profile_id, &layer_id, slot, surface, None)
                    .map_err(map_workbench_error)?;
                Ok(json!({"slot":slot}))
            }
            IntentPlan::SetLighting(changes) => {
                if let Some(enabled) = changes.session_sa_rgb_sync {
                    self.dispatch_command(WorkbenchCommand::V070Hardware(
                        V070HardwareAction::SetSessionSaRgbSync { enabled },
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(v) = changes.lighting_enabled {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetLightingEnabled(v),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(v) = changes.auto_session_color {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetAutoSessionColor(v),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(v) = changes.only_glow_on_attention_or_completed {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetOnlyGlowOnAttentionOrCompleted(v),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(v) = changes.glow_on_working {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetGlowOnWorking(v),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(preset) = changes.ambient_color {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetAmbientColor(preset),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(preset) = changes.working_color {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetWorkingColor(preset),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(preset) = changes.brightness {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetBrightnessPreset(preset),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let Some(preset) = changes.timeout {
                    self.dispatch_command(WorkbenchCommand::SessionStrip(
                        SessionStripAction::SetAutoOffTimeout(preset),
                    ))
                    .map_err(map_workbench_error)?;
                }
                if let (Some(pid), Some(lid)) =
                    (&changes.target_profile_id, &changes.target_layer_id)
                {
                    if !changes.edits.is_empty() {
                        self.edit_lighting(
                            pid,
                            lid,
                            changes.zone,
                            &changes.edits,
                            changes.all_layers,
                            false,
                        )
                        .map_err(map_workbench_error)?;
                    }
                    if matches!(changes.preview, Some(LightingPreviewArg::BeginLayer)) {
                        self.start_layer_preview(pid, lid, false)
                            .map_err(map_workbench_error)?;
                    }
                }
                if let Some(preview) = changes.preview {
                    match preview {
                        LightingPreviewArg::BeginLayer => {}
                        LightingPreviewArg::ClearAll => {
                            let _ = self.dispatch_command(WorkbenchCommand::Editor(
                                EditorAction::LightingEndPreview,
                            ));
                            self.dispatch_command(WorkbenchCommand::SessionStrip(
                                SessionStripAction::TriggerTestLighting(None),
                            ))
                            .map_err(map_workbench_error)?;
                        }
                        LightingPreviewArg::TestPhase(phase) => {
                            self.dispatch_command(WorkbenchCommand::SessionStrip(
                                SessionStripAction::TriggerTestLighting(Some(phase)),
                            ))
                            .map_err(map_workbench_error)?;
                        }
                    }
                }
                Ok(self.build_lighting_section())
            }
            IntentPlan::ToggleExecution { enabled } => {
                self.dispatch_command(WorkbenchCommand::Header(HeaderAction::SetExecutionEnabled(
                    enabled,
                )))
                .map_err(map_workbench_error)?;
                Ok(
                    json!({ "host_execution_enabled": self.document_store.host_execution_enabled() }),
                )
            }
            IntentPlan::SetProfileLocked { locked } => {
                self.dispatch_command(WorkbenchCommand::Sidebar(SidebarAction::SetProfileLocked(
                    locked,
                )))
                .map_err(map_workbench_error)?;
                Ok(json!({ "is_profile_locked": self.projection().sidebar.is_profile_locked }))
            }
            IntentPlan::SetUiLanguage { preference } => {
                self.dispatch_command(WorkbenchCommand::Header(HeaderAction::SetUiLanguage {
                    language: preference,
                }))
                .map_err(map_workbench_error)?;
                Ok(json!({ "ui_language": self.projection().header.ui_language }))
            }
            IntentPlan::SetBottomRowLayout { layout } => {
                self.dispatch_command(WorkbenchCommand::Canvas(CanvasAction::SetBottomRowLayout(
                    layout,
                )))
                .map_err(map_workbench_error)?;
                Ok(json!({ "bottom_row_layout": self.projection().canvas.bottom_row_layout }))
            }
            IntentPlan::ToggleQuickSwitchProfile { profile_id } => {
                self.dispatch_command(WorkbenchCommand::Sidebar(
                    SidebarAction::ToggleQuickSwitchProfile(profile_id),
                ))
                .map_err(map_workbench_error)?;
                Ok(json!({
                    "quick_switch_profile_ids": self.projection().sidebar.quick_switch_profile_ids,
                }))
            }
            IntentPlan::AcknowledgeSessions => {
                self.dispatch_command(WorkbenchCommand::SessionStrip(
                    SessionStripAction::AcknowledgeAllCompleted,
                ))
                .map_err(map_workbench_error)?;
                Ok(json!({
                    "unread_completed_count": self.projection().session_strip.unread_completed_count,
                }))
            }
            IntentPlan::Undo => {
                self.dispatch_command(WorkbenchCommand::Header(HeaderAction::Undo))
                    .map_err(map_workbench_error)?;
                Ok(json!({
                    "can_undo": self.projection().header.can_undo,
                    "can_redo": self.projection().header.can_redo,
                }))
            }
            IntentPlan::Redo => {
                self.dispatch_command(WorkbenchCommand::Header(HeaderAction::Redo))
                    .map_err(map_workbench_error)?;
                Ok(json!({
                    "can_undo": self.projection().header.can_undo,
                    "can_redo": self.projection().header.can_redo,
                }))
            }
            IntentPlan::RefreshDevice => {
                self.dispatch_command(self.device_refresh_command())
                    .map_err(map_workbench_error)?;
                Ok(self.build_device_section())
            }
            IntentPlan::ExportDiagnostics => {
                self.dispatch_command(WorkbenchCommand::Device(
                    DeviceWorkflowAction::ExportDiagnostics,
                ))
                .map_err(map_workbench_error)?;
                let raw = self.last_exported_diagnostics_path().unwrap_or_default();
                let basename = Path::new(raw)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("diagnostic-report.json");
                Ok(json!({
                    "basename": basename,
                    "redacted_path": redact_user_paths(raw),
                    "device_connected": self.device_session_connected(),
                }))
            }
            IntentPlan::DeleteProfile { profile_id } => {
                self.dispatch_command(WorkbenchCommand::Sidebar(SidebarAction::Profile(
                    ProfileCommand::Delete {
                        profile_id: profile_id.clone(),
                    },
                )))
                .map_err(map_workbench_error)?;
                Ok(json!({ "deleted_profile_id": profile_id }))
            }
            IntentPlan::DeleteLayer {
                profile_id,
                layer_id,
            } => {
                self.delete_layer(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                Ok(json!({ "deleted_layer_id": layer_id }))
            }
            IntentPlan::DeleteMacro { macro_id } => {
                self.dispatch_command(WorkbenchCommand::Editor(EditorAction::MacroDelete {
                    macro_id: macro_id.clone(),
                }))
                .map_err(map_workbench_error)?;
                Ok(json!({ "deleted_macro_id": macro_id }))
            }
            IntentPlan::DeleteMulti { multi_id } => {
                self.dispatch_command(WorkbenchCommand::Editor(EditorAction::MultiDelete {
                    multi_id: multi_id.clone(),
                }))
                .map_err(map_workbench_error)?;
                Ok(json!({ "deleted_multi_id": multi_id }))
            }
            IntentPlan::ResetBoardLayerPlan => {
                self.dispatch_command(WorkbenchCommand::Sidebar(
                    SidebarAction::ResetBoardLayerPlan,
                ))
                .map_err(map_workbench_error)?;
                Ok(json!({ "reset": true }))
            }
            IntentPlan::RestoreDefaultLayout {
                profile_id,
                layer_id,
            } => {
                self.restore_default_layout(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                Ok(json!({ "restored_layer_id": layer_id }))
            }
            IntentPlan::ResetLayerLighting {
                profile_id,
                layer_id,
            } => {
                self.reset_layer_lighting(&profile_id, &layer_id, false)
                    .map_err(map_workbench_error)?;
                Ok(json!({ "reset_layer_id": layer_id }))
            }
            IntentPlan::ConfirmStagedPresetImport => {
                self.dispatch_command(WorkbenchCommand::StatusMenu(
                    StatusMenuAction::ConfirmStagedPresetImport,
                ))
                .map_err(map_workbench_error)?;
                Ok(json!({ "imported": true }))
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_mapping_ignores_error_message_contents() {
        for (error, code) in [
            (
                WorkbenchError::NotFound("conflict".into()),
                AgentErrorCode::NotFound,
            ),
            (
                WorkbenchError::Conflict("不存在".into()),
                AgentErrorCode::Conflict,
            ),
            (
                WorkbenchError::InvalidInput("固件更新".into()),
                AgentErrorCode::InvalidRequest,
            ),
            (
                WorkbenchError::HardwareUnavailable("未知".into()),
                AgentErrorCode::HardwareError,
            ),
            (
                WorkbenchError::Storage("无法撤销".into()),
                AgentErrorCode::RuntimeError,
            ),
            (
                WorkbenchError::Routing("受保护".into()),
                AgentErrorCode::RuntimeError,
            ),
            (
                WorkbenchError::Preset("最后一个".into()),
                AgentErrorCode::RuntimeError,
            ),
            (
                WorkbenchError::ProtectedLayerLocked,
                AgentErrorCode::Conflict,
            ),
        ] {
            assert_eq!(map_workbench_error(error).error.unwrap().code, code);
        }
    }

    #[test]
    fn confirm_token_store_enforces_ttl_single_use_revision_binding_and_capacity() {
        let mut store = ConfirmTokenStore::default();
        let t0 = mi_test_support::epoch();
        let binding = ConfirmBinding {
            intent: "delete_profile".into(),
            target_fingerprint: "delete_profile:p1".into(),
            document_revision: 5,
            active_profile_id: Some("p0".into()),
        };

        let tok = store.issue(binding.clone(), t0);
        assert!(tok.starts_with("cfm-"));
        assert_eq!(
            store.consume(&tok, &binding, t0 + Duration::from_secs(10)),
            Ok(())
        );
        assert_eq!(
            store.consume(&tok, &binding, t0 + Duration::from_secs(11)),
            Err(ConfirmConsumeError::InvalidOrExpired)
        );

        let tok_exp = store.issue(binding.clone(), t0);
        assert_eq!(
            store.consume(&tok_exp, &binding, t0 + CONFIRM_TOKEN_TTL),
            Err(ConfirmConsumeError::InvalidOrExpired)
        );

        let tok_stale = store.issue(binding.clone(), t0);
        let bumped = ConfirmBinding {
            document_revision: 6,
            ..binding.clone()
        };
        assert!(matches!(
            store.consume(&tok_stale, &bumped, t0 + Duration::from_secs(1)),
            Err(ConfirmConsumeError::StaleRevision {
                token_revision: 5,
                current_revision: 6,
                ..
            })
        ));

        let first = store.issue(binding.clone(), t0);
        for _ in 0..CONFIRM_TOKEN_MAX_LIVE {
            store.issue(binding.clone(), t0);
        }
        assert_eq!(store.live_len(), CONFIRM_TOKEN_MAX_LIVE);
        assert_eq!(
            store.consume(&first, &binding, t0),
            Err(ConfirmConsumeError::InvalidOrExpired)
        );
    }
}
