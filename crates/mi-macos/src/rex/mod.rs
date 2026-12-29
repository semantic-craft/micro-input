use crate::native_ax::PidFocusedWindow;
use mi_ipc::{UnixTransportError, UnixWebSocketConfig, UnixWebSocketStream};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const REX_CONTROL_PATH: &str = "/api/control";
const REX_CONTROL_SUBPROTOCOL: &str = "rex.control.v1";
const REX_BUNDLE_ID: &str = mi_model::host_router::REX_BUNDLE_ID;
const REX_API_REVISION: u32 = 24;
const REX_MIN_API_REVISION: u32 = 24;
const IPC_TIMEOUT: Duration = Duration::from_millis(650);
const STOP_POLL_INTERVAL: Duration = Duration::from_millis(100);
const STOP_CONFIRM_TIMEOUT: Duration = Duration::from_millis(1200);
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const MIN_SERVER_MESSAGE_BYTES: usize = 65_536;
const MAX_SKIPPED_FRAMES_PER_CALL: usize = 512;
const MAX_DRAFT_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ObservedBlock {
    pub instance_id: String,
    pub session_id: String,
    pub window_id: String,
    pub block_id: String,
    pub foreground_pid: u32,
    pub status_updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WindowObservation {
    StandardWindow { title: Option<String> },
    OverlayActive,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RexCommand {
    NavigateBack,
    NavigateForward,
    SessionPrev,
    SessionNext,
    TabPrev,
    TabNext,
    NextAttention,
    NewAgent,
    ScrollLines(i32),
    ScrollToBottom,
    PromptDraft(String),
    SubmitDraft,
    Stop(ObservedBlock),
    ReservedPermission,
    ReservedDictation,
}

impl RexCommand {
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        if let Some(text) = raw.strip_prefix("prompt:") {
            validate_draft_text(text)?;
            return Ok(Self::PromptDraft(text.to_owned()));
        }
        if let Some(encoded) = raw.strip_prefix("stop:") {
            let target: ObservedBlock =
                serde_json::from_str(encoded).map_err(|_| "blocked:rex_block_changed")?;
            return Ok(Self::Stop(target));
        }
        match raw {
            "history-back" => Ok(Self::NavigateBack),
            "history-forward" => Ok(Self::NavigateForward),
            "session-prev" => Ok(Self::SessionPrev),
            "session-next" => Ok(Self::SessionNext),
            "tab-prev" => Ok(Self::TabPrev),
            "tab-next" => Ok(Self::TabNext),
            "next-attention" => Ok(Self::NextAttention),
            "new-agent" => Ok(Self::NewAgent),
            "scroll-up" => Ok(Self::ScrollLines(-3)),
            "scroll-down" => Ok(Self::ScrollLines(3)),
            "scroll-to-bottom" => Ok(Self::ScrollToBottom),
            "submit" => Ok(Self::SubmitDraft),
            "approve-reserved" | "deny-reserved" => Ok(Self::ReservedPermission),
            "dictation-reserved" => Ok(Self::ReservedDictation),
            _ => Err("blocked:rex_command_unsupported".into()),
        }
    }
}

pub(crate) trait RexWindowGuard {
    fn observe(&self, pid: Option<i32>) -> WindowObservation;
}

#[derive(Debug, Default)]
pub(crate) struct LiveAxWindowGuard;

impl RexWindowGuard for LiveAxWindowGuard {
    fn observe(&self, pid: Option<i32>) -> WindowObservation {
        let resolved_pid = pid
            .filter(|value| *value > 0)
            .or_else(|| crate::platform::find_pid_for_bundle_id(REX_BUNDLE_ID));
        let Some(pid) = resolved_pid.filter(|value| *value > 0) else {
            return WindowObservation::Unavailable;
        };
        classify_ax_window(crate::native_ax::observe_pid_focused_window(pid))
    }
}

pub(crate) fn classify_ax_window(window: Option<PidFocusedWindow>) -> WindowObservation {
    let Some(window) = window else {
        return WindowObservation::Unavailable;
    };
    if window.has_sheet {
        return WindowObservation::OverlayActive;
    }
    let Some(role) = window.role.as_deref() else {
        return WindowObservation::Unavailable;
    };
    if role != "AXWindow" {
        return WindowObservation::OverlayActive;
    }
    let Some(subrole) = window.subrole.as_deref() else {
        return WindowObservation::Unavailable;
    };
    if subrole != "AXStandardWindow" {
        return WindowObservation::OverlayActive;
    }
    if window
        .title
        .as_deref()
        .is_some_and(is_settings_window_title)
    {
        return WindowObservation::OverlayActive;
    }
    WindowObservation::StandardWindow {
        title: window.title,
    }
}

fn is_settings_window_title(title: &str) -> bool {
    matches!(
        title.trim(),
        "Settings" | "Rex Settings" | "Preferences" | "设置" | "偏好设置"
    )
}

pub(crate) fn validate_draft_text(text: &str) -> Result<&str, String> {
    if text.is_empty()
        || text.len() > MAX_DRAFT_BYTES
        || text.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
    {
        return Err("blocked:rex_draft_unsupported".into());
    }
    Ok(text)
}

pub(crate) fn resolve_rex_socket_path() -> Result<PathBuf, String> {
    let env_val = std::env::var("REX_SERVER").ok();
    resolve_rex_socket_path_from(env_val.as_deref(), std::env::home_dir())
}

pub(crate) fn resolve_rex_socket_path_from(
    rex_server_env: Option<&str>,
    home_dir: Option<PathBuf>,
) -> Result<PathBuf, String> {
    if let Some(raw) = rex_server_env.map(str::trim).filter(|val| !val.is_empty()) {
        if let Some(rest) = raw.strip_prefix("unix://") {
            let decoded = percent_decode_path(rest)
                .ok_or_else(|| "blocked:rex_connection_unavailable".to_string())?;
            if !decoded.starts_with('/') || decoded.contains('\0') {
                return Err("blocked:rex_connection_unavailable".into());
            }
            return Ok(PathBuf::from(decoded));
        }
        if raw.contains("://") {
            return Err("blocked:rex_connection_unavailable".into());
        }
        if !raw.starts_with('/') || raw.contains('\0') {
            return Err("blocked:rex_connection_unavailable".into());
        }
        return Ok(PathBuf::from(raw));
    }
    let home = home_dir.ok_or("blocked:rex_home_unavailable")?;
    Ok(home.join("Library/Application Support/rex/server.sock"))
}

fn percent_decode_path(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' {
            if idx + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_nibble(bytes[idx + 1])?;
            let lo = hex_nibble(bytes[idx + 2])?;
            out.push((hi << 4) | lo);
            idx += 3;
        } else {
            out.push(bytes[idx]);
            idx += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn classify_rex_rpc_error(code: &str, status: u16, mutation: bool) -> &'static str {
    match code {
        "refused" => "blocked:rex_remote_control_disabled",
        "client_unavailable" => "blocked:rex_client_unavailable",
        "not_supported" => "blocked:rex_action_unsupported",
        "session_not_found" | "not_found" => "blocked:rex_target_unavailable",
        "method_not_found" | "revision_too_low" => "blocked:rex_protocol_unsupported",
        "timeout" => {
            if mutation {
                "unconfirmed:rex_request_unconfirmed"
            } else {
                "blocked:rex_read_unavailable"
            }
        }
        "conflict" => "blocked:rex_target_conflict",
        "bad_request" | "too_large" => "blocked:rex_bad_request",
        _ => match status {
            403 => "blocked:rex_remote_control_disabled",
            404 => "blocked:rex_target_unavailable",
            409 => "blocked:rex_target_conflict",
            504 => {
                if mutation {
                    "unconfirmed:rex_request_unconfirmed"
                } else {
                    "blocked:rex_read_unavailable"
                }
            }
            _ => "blocked:rex_server_rejected",
        },
    }
}

fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Deserialize)]
struct WelcomeMessage {
    #[serde(rename = "type")]
    kind: String,
    protocol: String,
    limits: WelcomeLimits,
    #[serde(default)]
    api_revision: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct WelcomeLimits {
    max_message_bytes: usize,
}

#[derive(Debug, Deserialize)]
struct ControlFrameHeader {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Debug, Deserialize)]
struct ControlResponse {
    id: String,
    #[serde(default)]
    payload: Option<Value>,
    #[serde(default)]
    error: Option<ControlRpcError>,
}

#[derive(Debug, Deserialize)]
struct ControlRpcError {
    code: String,
    status: u16,
}

#[derive(Debug)]
enum RexRpcFailure {
    Transport(UnixTransportError),
    Protocol(&'static str),
    Rpc { code: String, status: u16 },
}

impl RexRpcFailure {
    fn into_error(self, mutation: bool) -> String {
        match self {
            Self::Transport(UnixTransportError::InvalidPeer) => {
                "blocked:rex_unexpected_peer".into()
            }
            Self::Transport(_) => if mutation {
                "unconfirmed:rex_request_unconfirmed"
            } else {
                "blocked:rex_read_unavailable"
            }
            .into(),
            Self::Protocol(code) => code.into(),
            Self::Rpc { code, status } => classify_rex_rpc_error(&code, status, mutation).into(),
        }
    }

    fn is_code(&self, expected: &str) -> bool {
        matches!(self, Self::Rpc { code, .. } if code == expected)
    }
}

#[derive(Debug, Clone, Deserialize)]
struct ServerStatusResult {
    instance_id: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ClientListResult {
    #[serde(default, deserialize_with = "null_as_default")]
    clients: Vec<RexClientInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RexClientInfo {
    pub client_id: String,
    #[serde(default)]
    pub info: Option<RexClientMeta>,
    pub principal: RexPrincipal,
    #[serde(default)]
    pub connection_state: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub session_ids: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RexClientMeta {
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RexPrincipal {
    pub kind: String,
    pub transport: String,
    #[serde(default)]
    pub uid: Option<u32>,
    #[serde(default)]
    pub pid: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
struct ClientInspectResult {
    #[serde(default, deserialize_with = "null_as_default")]
    actions: Vec<RexActionInfo>,
}

#[derive(Debug, Clone, Deserialize)]
struct ClientKeymapResult {
    #[serde(default, deserialize_with = "null_as_default")]
    actions: Vec<RexActionInfo>,
}

#[derive(Debug, Clone, Deserialize)]
struct RexActionInfo {
    name: String,
    #[serde(default)]
    kind: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct ClientActionResult {
    #[serde(default, deserialize_with = "null_as_default")]
    client_actions: Vec<QueuedClientAction>,
}

#[derive(Debug, Clone, Deserialize)]
struct QueuedClientAction {
    action: String,
    #[serde(default)]
    args: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
struct AttachAllResult {
    #[serde(default, deserialize_with = "null_as_default")]
    sessions: Vec<SessionSummary>,
}

#[derive(Debug, Clone, Deserialize)]
struct SessionSummary {
    session_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SessionView {
    pub session_id: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub label: String,
    #[serde(default)]
    pub active_window_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub windows: Vec<WindowView>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct WindowView {
    pub window_id: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub label: String,
    #[serde(default)]
    pub focused_block_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub layers: Vec<LayerView>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LayerView {
    #[serde(default, deserialize_with = "null_as_default")]
    pub blocks: Vec<BlockView>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct BlockView {
    pub block_id: String,
    #[serde(default)]
    pub creator_name: Option<String>,
}

impl SessionView {
    fn active_window(&self) -> Option<&WindowView> {
        let active_id = self.active_window_id.as_deref()?;
        self.windows
            .iter()
            .find(|window| window.window_id == active_id)
    }

    fn focused_terminal_block(&self) -> Option<(&WindowView, &BlockView)> {
        let window = self.active_window()?;
        let focused_id = window.focused_block_id.as_deref()?;
        let block = window
            .layers
            .iter()
            .flat_map(|layer| layer.blocks.iter())
            .find(|block| block.block_id == focused_id)?;
        is_terminal_block(block).then_some((window, block))
    }

    fn terminal_blocks(&self) -> impl Iterator<Item = (&WindowView, &BlockView)> {
        self.windows.iter().flat_map(|window| {
            window.layers.iter().flat_map(move |layer| {
                layer
                    .blocks
                    .iter()
                    .filter(|block| is_terminal_block(block))
                    .map(move |block| (window, block))
            })
        })
    }
}

fn is_terminal_block(block: &BlockView) -> bool {
    block
        .creator_name
        .as_deref()
        .is_none_or(|creator| creator == "com.superlogical.terminal")
}

#[derive(Debug, Clone, Deserialize)]
struct ProgramStatusResult {
    #[serde(default, deserialize_with = "null_as_default")]
    records: Vec<ProgramStatusRecord>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub(crate) struct ProgramStatusRecord {
    #[serde(default)]
    pub id: Option<String>,
    pub state: String,
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub effective_app: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
struct TerminalProcessResult {
    #[serde(default)]
    last_exit: Option<Value>,
    #[serde(default)]
    foreground: Option<TerminalProcessInfo>,
}

#[derive(Debug, Clone, Deserialize)]
struct TerminalProcessInfo {
    pid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AttentionCandidate {
    pub session_id: String,
    pub window_id: String,
    pub block_id: String,
    pub state: String,
    pub updated_at: String,
}

pub(crate) struct RexControlClient {
    ws: UnixWebSocketStream,
    max_message_bytes: usize,
    timeout: Duration,
    next_request_id: u64,
}

impl RexControlClient {
    pub(crate) fn connect(path: &Path, timeout: Duration) -> Result<Self, String> {
        let cfg = UnixWebSocketConfig {
            path: path.to_path_buf(),
            request_path: REX_CONTROL_PATH,
            subprotocol: REX_CONTROL_SUBPROTOCOL,
            max_message_bytes: MAX_MESSAGE_BYTES,
            timeout,
        };
        let mut ws = UnixWebSocketStream::connect_owner_writable(&cfg).map_err(|error| {
            match error {
                UnixTransportError::InvalidPeer => "blocked:rex_unexpected_peer",
                UnixTransportError::Unavailable | UnixTransportError::InvalidReply => {
                    "blocked:rex_connection_unavailable"
                }
            }
            .to_string()
        })?;
        let hello = json!({
            "type": "hello",
            "api_revision": REX_API_REVISION,
            "api_min_revision": REX_MIN_API_REVISION,
            "client": {
                "kind": "cli",
                "platform": "macos",
                "name": "micro-input",
                "version": env!("CARGO_PKG_VERSION"),
            }
        });
        let hello_text =
            serde_json::to_string(&hello).map_err(|_| "blocked:rex_bad_request".to_string())?;
        ws.send_text(&hello_text)
            .map_err(|_| "blocked:rex_connection_unavailable".to_string())?;
        let welcome_raw = ws
            .recv_text()
            .map_err(|_| "blocked:rex_connection_unavailable".to_string())?;
        let welcome: WelcomeMessage = serde_json::from_str(&welcome_raw)
            .map_err(|_| "blocked:rex_protocol_unsupported".to_string())?;
        if welcome.kind != "welcome"
            || welcome.protocol != REX_CONTROL_SUBPROTOCOL
            || welcome.limits.max_message_bytes < MIN_SERVER_MESSAGE_BYTES
            || welcome.api_revision.unwrap_or(0) != REX_API_REVISION
        {
            return Err("blocked:rex_protocol_unsupported".into());
        }
        Ok(Self {
            ws,
            max_message_bytes: welcome.limits.max_message_bytes.min(MAX_MESSAGE_BYTES),
            timeout,
            next_request_id: 1,
        })
    }

    fn call_raw(
        &mut self,
        method: &str,
        payload: Option<Value>,
        mutation: bool,
    ) -> Result<Value, RexRpcFailure> {
        let id = self.next_request_id.to_string();
        self.next_request_id = self.next_request_id.saturating_add(1);
        let request = match payload {
            Some(payload) => json!({
                "type": "request",
                "id": id,
                "method": method,
                "payload": payload,
            }),
            None => json!({
                "type": "request",
                "id": id,
                "method": method,
            }),
        };
        let encoded = serde_json::to_string(&request)
            .map_err(|_| RexRpcFailure::Protocol("blocked:rex_bad_request"))?;
        if encoded.len() > self.max_message_bytes {
            return Err(RexRpcFailure::Protocol("blocked:rex_bad_request"));
        }
        self.ws
            .send_text(&encoded)
            .map_err(RexRpcFailure::Transport)?;

        let deadline = Instant::now() + self.timeout;
        let mut skipped = 0usize;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|duration| !duration.is_zero())
                .ok_or(RexRpcFailure::Transport(UnixTransportError::Unavailable))?;
            let _ = self.ws.set_timeout(remaining.max(Duration::from_millis(1)));
            let raw = self.ws.recv_text().map_err(RexRpcFailure::Transport)?;
            let header: ControlFrameHeader = serde_json::from_str(&raw).map_err(|_| {
                RexRpcFailure::Protocol(if mutation {
                    "unconfirmed:rex_request_unconfirmed"
                } else {
                    "blocked:rex_read_unavailable"
                })
            })?;
            if header.kind != "response" {
                skipped += 1;
                if skipped > MAX_SKIPPED_FRAMES_PER_CALL {
                    return Err(RexRpcFailure::Transport(UnixTransportError::InvalidReply));
                }
                continue;
            }
            let response: ControlResponse = serde_json::from_str(&raw).map_err(|_| {
                RexRpcFailure::Protocol(if mutation {
                    "unconfirmed:rex_request_unconfirmed"
                } else {
                    "blocked:rex_read_unavailable"
                })
            })?;
            if response.id != id {
                return Err(RexRpcFailure::Protocol(if mutation {
                    "unconfirmed:rex_request_unconfirmed"
                } else {
                    "blocked:rex_read_unavailable"
                }));
            }
            if let Some(error) = response.error {
                return Err(RexRpcFailure::Rpc {
                    code: error.code,
                    status: error.status,
                });
            }
            return Ok(response.payload.unwrap_or(Value::Null));
        }
    }

    fn call(
        &mut self,
        method: &str,
        payload: Option<Value>,
        mutation: bool,
    ) -> Result<Value, String> {
        self.call_raw(method, payload, mutation)
            .map_err(|failure| failure.into_error(mutation))
    }

    fn server_status(&mut self) -> Result<ServerStatusResult, String> {
        parse_value(self.call("server.status", None, false)?)
    }

    fn list_app_clients(&mut self) -> Result<Vec<RexClientInfo>, String> {
        let result: ClientListResult =
            parse_value(self.call("client.list", Some(json!({"kinds": ["app"]})), false)?)?;
        Ok(result.clients)
    }

    fn inspect_client(&mut self, client_id: &str) -> Result<ClientInspectResult, String> {
        parse_value(self.call(
            "client.inspect",
            Some(json!({"client_id": client_id})),
            false,
        )?)
    }

    fn configured_server_actions(&mut self) -> Vec<RexActionInfo> {
        match self.call_raw(
            "client.keymap",
            Some(json!({"server_actions": "configured"})),
            false,
        ) {
            Ok(value) => serde_json::from_value::<ClientKeymapResult>(value)
                .map(|result| result.actions)
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    fn perform_raw(
        &mut self,
        client_id: &str,
        action: &str,
        args: Option<Value>,
    ) -> Result<Value, RexRpcFailure> {
        let payload = match args {
            Some(args) => json!({
                "client_id": client_id,
                "action": action,
                "args": args,
                "origin": "api",
            }),
            None => json!({
                "client_id": client_id,
                "action": action,
                "origin": "api",
            }),
        };
        self.call_raw("client.perform", Some(payload), true)
    }

    fn perform(
        &mut self,
        client_id: &str,
        action: &str,
        args: Option<Value>,
    ) -> Result<(), String> {
        self.perform_raw(client_id, action, args)
            .map(|_| ())
            .map_err(|failure| failure.into_error(true))
    }

    fn invoke_lua_action(
        &mut self,
        action: &str,
        session_id: Option<&str>,
    ) -> Result<ClientActionResult, String> {
        let payload = match session_id {
            Some(session_id) => json!({
                "action": action,
                "origin": "api",
                "session_id": session_id,
            }),
            None => json!({
                "action": action,
                "origin": "api",
            }),
        };
        parse_value(self.call("client.action", Some(payload), true)?)
    }

    fn attach_all_sessions(&mut self) -> Result<Vec<SessionSummary>, String> {
        let result: AttachAllResult = parse_value(self.call(
            "session.attach_all",
            Some(json!({"event_scope": "session"})),
            false,
        )?)?;
        Ok(result.sessions)
    }

    fn session_view(&mut self, session_id: &str) -> Result<SessionView, String> {
        parse_value(self.call(
            "session.view",
            Some(json!({"session_id": session_id})),
            false,
        )?)
    }

    fn load_session_views(&mut self) -> Result<Vec<SessionView>, String> {
        let summaries = self.attach_all_sessions()?;
        let mut views = Vec::with_capacity(summaries.len());
        for summary in summaries {
            match self.call_raw(
                "session.view",
                Some(json!({"session_id": summary.session_id})),
                false,
            ) {
                Ok(value) => views.push(parse_value(value)?),
                Err(failure) if failure.is_code("session_not_found") => continue,
                Err(failure) => return Err(failure.into_error(false)),
            }
        }
        Ok(views)
    }

    fn focus_block(&mut self, session_id: &str, block_id: &str) -> Result<(), String> {
        self.call(
            "session.focus_block",
            Some(json!({
                "session_id": session_id,
                "block_id": block_id,
            })),
            true,
        )
        .map(|_| ())
    }

    fn program_status_raw(
        &mut self,
        session_id: &str,
        block_id: &str,
    ) -> Result<ProgramStatusResult, RexRpcFailure> {
        let value = self.call_raw(
            "com.superlogical.terminal.program_status",
            Some(json!({
                "session_id": session_id,
                "block_id": block_id,
                "args": {},
            })),
            false,
        )?;
        serde_json::from_value(value)
            .map_err(|_| RexRpcFailure::Protocol("blocked:rex_read_unavailable"))
    }

    fn process_raw(
        &mut self,
        session_id: &str,
        block_id: &str,
    ) -> Result<TerminalProcessResult, RexRpcFailure> {
        let value = self.call_raw(
            "com.superlogical.terminal.process",
            Some(json!({
                "session_id": session_id,
                "block_id": block_id,
                "args": {},
            })),
            false,
        )?;
        serde_json::from_value(value)
            .map_err(|_| RexRpcFailure::Protocol("blocked:rex_read_unavailable"))
    }

    fn send_paste(&mut self, session_id: &str, block_id: &str, text: &str) -> Result<(), String> {
        self.call(
            "block.event",
            Some(json!({
                "session_id": session_id,
                "block_id": block_id,
                "event": {
                    "type": "paste",
                    "payload": {
                        "text": text,
                    }
                }
            })),
            true,
        )
        .map(|_| ())
    }

    fn send_key_press_release(
        &mut self,
        session_id: &str,
        block_id: &str,
        key: &str,
        mods: &str,
        unshifted_codepoint: u32,
    ) -> Result<(), String> {
        for action in ["press", "release"] {
            self.call(
                "block.event",
                Some(json!({
                    "session_id": session_id,
                    "block_id": block_id,
                    "event": {
                        "type": "key",
                        "payload": {
                            "key": key,
                            "mods": mods,
                            "consumed_mods": "",
                            "text": "",
                            "unshifted_codepoint": unshifted_codepoint,
                            "composing": false,
                            "action": action,
                        }
                    }
                })),
                true,
            )?;
        }
        Ok(())
    }
}

fn parse_value<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|_| "blocked:rex_read_unavailable".into())
}

fn current_uid() -> u32 {
    unsafe { libc::getuid() }
}

pub(crate) fn select_local_app_client(
    clients: &[RexClientInfo],
    local_uid: u32,
) -> Result<&RexClientInfo, String> {
    let matches: Vec<&RexClientInfo> = clients
        .iter()
        .filter(|client| {
            client.connection_state.as_deref() != Some("lost")
                && client.info.as_ref().and_then(|meta| meta.kind.as_deref()) == Some("app")
                && client
                    .info
                    .as_ref()
                    .and_then(|meta| meta.platform.as_deref())
                    .is_none_or(|platform| platform == "macos")
                && client.principal.kind == "peer"
                && client.principal.transport == "unix"
                && client.principal.uid == Some(local_uid)
        })
        .collect();
    matches
        .iter()
        .copied()
        .find(|client| {
            client
                .info
                .as_ref()
                .and_then(|meta| meta.name.as_deref())
                .is_some_and(|name| {
                    name.eq_ignore_ascii_case("Rex.app") || name.eq_ignore_ascii_case("Rex")
                })
        })
        .or_else(|| matches.first().copied())
        .ok_or_else(|| "blocked:rex_client_unavailable".into())
}

pub(crate) fn resolve_active_session<'a>(
    sessions: &'a [SessionView],
    attached_session_ids: &[String],
    window: &WindowObservation,
) -> Result<&'a SessionView, String> {
    if matches!(window, WindowObservation::OverlayActive) {
        return Err("blocked:rex_overlay_active".into());
    }
    let candidates: Vec<&SessionView> = if attached_session_ids.is_empty() {
        sessions.iter().collect()
    } else {
        sessions
            .iter()
            .filter(|session| {
                attached_session_ids
                    .iter()
                    .any(|id| id == &session.session_id)
            })
            .collect()
    };
    if candidates.is_empty() {
        return Err("blocked:rex_session_unavailable".into());
    }
    if candidates.len() == 1 {
        return Ok(candidates[0]);
    }
    let WindowObservation::StandardWindow {
        title: Some(raw_title),
    } = window
    else {
        return Err("blocked:rex_focus_ambiguous".into());
    };
    let title = raw_title.trim();
    if title.is_empty() {
        return Err("blocked:rex_focus_ambiguous".into());
    }

    let exact_matches: Vec<&SessionView> = candidates
        .iter()
        .copied()
        .filter(|session| session_matches_exact_title(session, title))
        .collect();
    if exact_matches.len() == 1 {
        return Ok(exact_matches[0]);
    }
    if exact_matches.len() > 1 {
        return Err("blocked:rex_focus_ambiguous".into());
    }

    let segments = split_title_segments(title);
    if segments.len() > 1 {
        let both_matches: Vec<&SessionView> = candidates
            .iter()
            .copied()
            .filter(|session| session_matches_both_segments(session, &segments))
            .collect();
        if both_matches.len() == 1 {
            return Ok(both_matches[0]);
        }
        if both_matches.len() > 1 {
            return Err("blocked:rex_focus_ambiguous".into());
        }

        let any_segment_matches: Vec<&SessionView> = candidates
            .iter()
            .copied()
            .filter(|session| session_matches_any_segment(session, &segments))
            .collect();
        if any_segment_matches.len() == 1 {
            return Ok(any_segment_matches[0]);
        }
    }
    Err("blocked:rex_focus_ambiguous".into())
}

fn session_matches_exact_title(session: &SessionView, title: &str) -> bool {
    let session_label = session.label.trim();
    if !session_label.is_empty() && session_label == title {
        return true;
    }
    session
        .active_window()
        .map(|window| window.label.trim())
        .is_some_and(|label| !label.is_empty() && label == title)
}

fn split_title_segments(title: &str) -> Vec<&str> {
    for sep in [" — ", " – ", " - ", " · ", " | ", ": "] {
        if title.contains(sep) {
            return title
                .split(sep)
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect();
        }
    }
    vec![title]
}

fn session_matches_both_segments(session: &SessionView, segments: &[&str]) -> bool {
    let session_label = session.label.trim();
    let window_label = session
        .active_window()
        .map(|window| window.label.trim())
        .unwrap_or("");
    !session_label.is_empty()
        && !window_label.is_empty()
        && segments.contains(&session_label)
        && segments.contains(&window_label)
}

fn session_matches_any_segment(session: &SessionView, segments: &[&str]) -> bool {
    let session_label = session.label.trim();
    if !session_label.is_empty() && segments.contains(&session_label) {
        return true;
    }
    session
        .active_window()
        .map(|window| window.label.trim())
        .is_some_and(|label| !label.is_empty() && segments.contains(&label))
}

fn record_app(record: &ProgramStatusRecord) -> Option<&str> {
    record
        .effective_app
        .as_deref()
        .filter(|app| !app.is_empty())
        .or_else(|| record.app.as_deref().filter(|app| !app.is_empty()))
}

pub(crate) fn effective_block_status(
    records: &[ProgramStatusRecord],
) -> Option<&ProgramStatusRecord> {
    let agent_records: Vec<&ProgramStatusRecord> = records
        .iter()
        .filter(|record| record_app(record).is_some())
        .collect();
    if agent_records.is_empty() {
        return None;
    }
    let root = agent_records
        .iter()
        .copied()
        .find(|record| record.id.is_none());
    let urgent = agent_records
        .iter()
        .copied()
        .filter(|record| matches!(record.state.as_str(), "blocked" | "error"))
        .min_by(|left, right| compare_rfc3339(&left.updated_at, &right.updated_at));
    if let Some(root_record) = root {
        if matches!(root_record.state.as_str(), "blocked" | "error") {
            return Some(root_record);
        }
        if let Some(urgent_child) = urgent {
            return Some(urgent_child);
        }
        if root_record.state == "working" {
            return Some(root_record);
        }
        if let Some(working_child) = agent_records
            .iter()
            .copied()
            .filter(|record| record.state == "working")
            .max_by(|left, right| compare_rfc3339(&left.updated_at, &right.updated_at))
        {
            return Some(working_child);
        }
        return Some(root_record);
    }
    if let Some(urgent_record) = urgent {
        return Some(urgent_record);
    }
    if let Some(working_record) = agent_records
        .iter()
        .copied()
        .filter(|record| record.state == "working")
        .max_by(|left, right| compare_rfc3339(&left.updated_at, &right.updated_at))
    {
        return Some(working_record);
    }
    if let Some(done_record) = agent_records
        .iter()
        .copied()
        .filter(|record| record.state == "done")
        .min_by(|left, right| compare_rfc3339(&left.updated_at, &right.updated_at))
    {
        return Some(done_record);
    }
    agent_records
        .into_iter()
        .max_by(|left, right| compare_rfc3339(&left.updated_at, &right.updated_at))
}

pub(crate) fn select_next_attention<'a>(
    candidates: &'a [AttentionCandidate],
    current_block_id: Option<&str>,
    seen_done: &HashMap<String, String>,
    visited_attention: &HashSet<(String, String)>,
) -> Option<&'a AttentionCandidate> {
    let mut queued: Vec<&AttentionCandidate> = candidates
        .iter()
        .filter(|candidate| match candidate.state.as_str() {
            "blocked" | "error" => true,
            "done" => {
                current_block_id != Some(candidate.block_id.as_str())
                    && seen_done.get(&candidate.block_id).is_none_or(|seen_at| {
                        compare_rfc3339(seen_at, &candidate.updated_at).is_lt()
                    })
            }
            _ => false,
        })
        .collect();
    queued.sort_by(|left, right| {
        compare_rfc3339(&left.updated_at, &right.updated_at)
            .then_with(|| left.block_id.cmp(&right.block_id))
    });
    queued
        .iter()
        .copied()
        .find(|candidate| {
            !visited_attention.contains(&(candidate.block_id.clone(), candidate.updated_at.clone()))
        })
        .or_else(|| queued.first().copied())
}

fn compare_rfc3339(left: &str, right: &str) -> Ordering {
    match (parse_rfc3339_nanos(left), parse_rfc3339_nanos(right)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => left.cmp(right),
    }
}

fn parse_rfc3339_nanos(raw: &str) -> Option<i128> {
    let bytes = raw.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year: i64 = raw.get(0..4)?.parse().ok()?;
    let month: i64 = raw.get(5..7)?.parse().ok()?;
    let day: i64 = raw.get(8..10)?.parse().ok()?;
    let hour: i64 = raw.get(11..13)?.parse().ok()?;
    let min: i64 = raw.get(14..16)?.parse().ok()?;
    let sec: i64 = raw.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let mut pos = 19;
    let mut nanos: i128 = 0;
    if bytes.get(pos) == Some(&b'.') {
        pos += 1;
        let frac_start = pos;
        let mut scale: i128 = 100_000_000;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            if scale > 0 {
                nanos += i128::from(bytes[pos] - b'0') * scale;
                scale /= 10;
            }
            pos += 1;
        }
        if pos == frac_start {
            return None;
        }
    }
    let tz_offset_secs: i64 = match *bytes.get(pos)? {
        b'Z' | b'z' => {
            if pos + 1 != bytes.len() {
                return None;
            }
            0
        }
        sign @ (b'+' | b'-') => {
            if pos + 6 != bytes.len() || bytes[pos + 3] != b':' {
                return None;
            }
            let tz_h: i64 = raw.get(pos + 1..pos + 3)?.parse().ok()?;
            let tz_m: i64 = raw.get(pos + 4..pos + 6)?.parse().ok()?;
            if tz_h > 23 || tz_m > 59 {
                return None;
            }
            let total = tz_h * 3600 + tz_m * 60;
            if sign == b'+' {
                total
            } else {
                -total
            }
        }
        _ => return None,
    };

    let mut y = year;
    if month <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = (if month > 2 { month - 3 } else { month + 9 }) as u64;
    let doy = (153 * mp + 2) / 5 + (day as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    let secs = days * 86_400 + hour * 3600 + min * 60 + sec - tz_offset_secs;
    Some(i128::from(secs) * 1_000_000_000 + nanos)
}

fn check_admission(admitted: &dyn Fn() -> bool) -> Result<(), String> {
    admitted()
        .then_some(())
        .ok_or_else(|| "blocked:input_retired".into())
}

#[derive(Default)]
pub(crate) struct RexControls {
    server_instance_id: String,
    visited_attention: HashSet<(String, String)>,
    seen_done: HashMap<String, String>,
    pending_draft: Option<ObservedBlock>,
}

impl RexControls {
    pub(crate) fn stop_target() -> Option<String> {
        let path = resolve_rex_socket_path().ok()?;
        let guard = LiveAxWindowGuard;
        Self::stop_target_on(&path, &guard)
    }

    pub(crate) fn stop_target_on(path: &Path, guard: &dyn RexWindowGuard) -> Option<String> {
        let mut client = RexControlClient::connect(path, IPC_TIMEOUT).ok()?;
        let status = client.server_status().ok()?;
        let clients = client.list_app_clients().ok()?;
        let app = select_local_app_client(&clients, current_uid()).ok();
        let app_pid = app.and_then(|info| info.principal.pid);
        let attached_ids = app.map(|info| info.session_ids.as_slice()).unwrap_or(&[]);
        let window = guard.observe(app_pid);
        if matches!(window, WindowObservation::OverlayActive) {
            return None;
        }
        let (observed, block_state) =
            observe_focused_agent_block(&mut client, &status.instance_id, attached_ids, &window)
                .ok()?;
        if block_state != "working" {
            return None;
        }
        serde_json::to_string(&observed).ok()
    }

    pub(crate) fn forget_draft(&mut self) {
        self.pending_draft = None;
    }

    fn observe_server_instance(&mut self, instance_id: String) {
        if self.server_instance_id != instance_id {
            *self = Self {
                server_instance_id: instance_id,
                ..Self::default()
            };
        }
    }

    pub(crate) fn execute(
        &mut self,
        command: &str,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let path = resolve_rex_socket_path()?;
        let guard = LiveAxWindowGuard;
        self.execute_on(&path, &guard, command, admitted)
    }

    pub(crate) fn execute_on(
        &mut self,
        path: &Path,
        guard: &dyn RexWindowGuard,
        command: &str,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        check_admission(admitted)?;
        if command.starts_with("prompt:") {
            self.forget_draft();
        }
        let parsed = RexCommand::parse(command)?;
        match parsed {
            RexCommand::ReservedPermission => {
                return Err("blocked:rex_permission_unavailable".into());
            }
            RexCommand::ReservedDictation => {
                return Err("blocked:bound_dictation_unavailable".into());
            }
            RexCommand::NavigateBack => {
                self.forget_draft();
                return perform_app_action(path, "client.navigate.back", None, admitted);
            }
            RexCommand::NavigateForward => {
                self.forget_draft();
                return perform_app_action(path, "client.navigate.forward", None, admitted);
            }
            RexCommand::SessionPrev => {
                self.forget_draft();
                return perform_app_action(path, "session.previous", None, admitted);
            }
            RexCommand::SessionNext => {
                self.forget_draft();
                return perform_app_action(path, "session.next", None, admitted);
            }
            RexCommand::TabPrev => {
                self.forget_draft();
                return perform_app_action(path, "client.tab.previous", None, admitted);
            }
            RexCommand::TabNext => {
                self.forget_draft();
                return perform_app_action(path, "client.tab.next", None, admitted);
            }
            RexCommand::ScrollLines(count) => {
                return perform_app_action(
                    path,
                    "client.scroll.lines",
                    Some(json!({"count": count})),
                    admitted,
                );
            }
            RexCommand::ScrollToBottom => {
                return perform_app_action(path, "client.scroll.bottom", None, admitted);
            }
            RexCommand::NewAgent => {
                self.forget_draft();
                return execute_new_agent(path, guard, admitted);
            }
            RexCommand::NextAttention => {
                return self.execute_next_attention(path, guard, admitted);
            }
            RexCommand::PromptDraft(text) => {
                return self.execute_prompt_draft(path, guard, &text, admitted);
            }
            RexCommand::SubmitDraft => {
                return self.execute_submit_draft(path, guard, admitted);
            }
            RexCommand::Stop(target) => {
                return self.execute_stop(path, guard, &target, admitted);
            }
        }
    }

    fn execute_next_attention(
        &mut self,
        path: &Path,
        guard: &dyn RexWindowGuard,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut client = RexControlClient::connect(path, IPC_TIMEOUT)?;
        let status = client.server_status()?;
        self.observe_server_instance(status.instance_id);
        let clients = client.list_app_clients()?;
        let app = select_local_app_client(&clients, current_uid())?.clone();
        let window = guard.observe(app.principal.pid);
        let views = client.load_session_views()?;
        let active_session = resolve_active_session(&views, &app.session_ids, &window).ok();
        let active_session_id = active_session.map(|session| session.session_id.clone());
        let current_block_id = active_session
            .and_then(|session| session.focused_terminal_block())
            .map(|(_, block)| block.block_id.clone());

        let mut live_block_ids = HashSet::new();
        let mut candidates = Vec::new();
        for view in &views {
            for (win, block) in view.terminal_blocks() {
                live_block_ids.insert(block.block_id.clone());
                let records = match client.program_status_raw(&view.session_id, &block.block_id) {
                    Ok(result) => result.records,
                    Err(failure)
                        if failure.is_code("not_found")
                            || failure.is_code("session_not_found")
                            || failure.is_code("method_not_found") =>
                    {
                        continue;
                    }
                    Err(failure) => return Err(failure.into_error(false)),
                };
                let Some(effective) = effective_block_status(&records) else {
                    continue;
                };
                if current_block_id.as_deref() == Some(block.block_id.as_str())
                    && effective.state == "done"
                {
                    self.seen_done
                        .insert(block.block_id.clone(), effective.updated_at.clone());
                }
                candidates.push(AttentionCandidate {
                    session_id: view.session_id.clone(),
                    window_id: win.window_id.clone(),
                    block_id: block.block_id.clone(),
                    state: effective.state.clone(),
                    updated_at: effective.updated_at.clone(),
                });
            }
        }
        self.seen_done.retain(|id, _| live_block_ids.contains(id));

        let waiting_keys: HashSet<(String, String)> = candidates
            .iter()
            .filter(|candidate| match candidate.state.as_str() {
                "blocked" | "error" => true,
                "done" => {
                    current_block_id.as_deref() != Some(candidate.block_id.as_str())
                        && self
                            .seen_done
                            .get(&candidate.block_id)
                            .is_none_or(|seen| compare_rfc3339(seen, &candidate.updated_at).is_lt())
                }
                _ => false,
            })
            .map(|candidate| (candidate.block_id.clone(), candidate.updated_at.clone()))
            .collect();
        self.visited_attention
            .retain(|key| waiting_keys.contains(key));

        let target = select_next_attention(
            &candidates,
            current_block_id.as_deref(),
            &self.seen_done,
            &self.visited_attention,
        )
        .cloned()
        .ok_or("blocked:rex_attention_empty")?;

        self.forget_draft();
        check_admission(admitted)?;
        client.focus_block(&target.session_id, &target.block_id)?;
        let readback = client
            .session_view(&target.session_id)
            .map_err(|_| "unconfirmed:rex_focus_unconfirmed".to_string())?;
        let confirmed = readback.active_window_id.as_deref() == Some(target.window_id.as_str())
            && readback
                .active_window()
                .and_then(|win| win.focused_block_id.as_deref())
                == Some(target.block_id.as_str());
        if !confirmed {
            return Err("unconfirmed:rex_focus_unconfirmed".into());
        }

        let already_in_active_session =
            active_session_id.as_deref() == Some(target.session_id.as_str());
        match client.perform_raw(
            &app.client_id,
            "session.select",
            Some(json!({
                "session_id": target.session_id,
                "window_id": target.window_id,
            })),
        ) {
            Ok(_) => {}
            Err(failure) if failure.is_code("refused") && already_in_active_session => {}
            Err(failure) => return Err(failure.into_error(true)),
        }

        let target_key = (target.block_id.clone(), target.updated_at.clone());
        if self.visited_attention.contains(&target_key) {
            self.visited_attention.clear();
        }
        self.visited_attention.insert(target_key);
        self.seen_done.insert(target.block_id, target.updated_at);
        Ok(())
    }

    fn execute_prompt_draft(
        &mut self,
        path: &Path,
        guard: &dyn RexWindowGuard,
        text: &str,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut client = RexControlClient::connect(path, IPC_TIMEOUT)?;
        let status = client.server_status()?;
        self.observe_server_instance(status.instance_id.clone());
        let clients = client.list_app_clients()?;
        let app = select_local_app_client(&clients, current_uid()).ok();
        let app_pid = app.and_then(|info| info.principal.pid);
        let attached_ids = app.map(|info| info.session_ids.as_slice()).unwrap_or(&[]);
        let window = guard.observe(app_pid);
        if matches!(window, WindowObservation::OverlayActive) {
            return Err("blocked:rex_overlay_active".into());
        }
        let (observed, state) =
            observe_focused_agent_block(&mut client, &status.instance_id, attached_ids, &window)?;
        if state != "idle" {
            return Err("blocked:rex_input_unavailable".into());
        }

        let latest_window = guard.observe(app_pid);
        if matches!(latest_window, WindowObservation::OverlayActive) {
            return Err("blocked:rex_overlay_active".into());
        }
        let latest_views = client.load_session_views()?;
        let latest_session = resolve_active_session(&latest_views, attached_ids, &latest_window)?;
        let Some((latest_win, latest_block)) = latest_session.focused_terminal_block() else {
            return Err("blocked:rex_focus_changed".into());
        };
        if latest_session.session_id != observed.session_id
            || latest_win.window_id != observed.window_id
            || latest_block.block_id != observed.block_id
        {
            return Err("blocked:rex_focus_changed".into());
        }
        verify_block_unchanged(&mut client, &observed, "idle")?;
        check_admission(admitted)?;
        client.send_paste(&observed.session_id, &observed.block_id, text)?;
        self.pending_draft = Some(observed);
        Ok(())
    }

    fn execute_submit_draft(
        &mut self,
        path: &Path,
        guard: &dyn RexWindowGuard,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut client = RexControlClient::connect(path, IPC_TIMEOUT)?;
        let status = client.server_status()?;
        self.observe_server_instance(status.instance_id.clone());
        let clients = client.list_app_clients()?;
        let app = select_local_app_client(&clients, current_uid()).ok();
        let app_pid = app.and_then(|info| info.principal.pid);
        let attached_ids = app.map(|info| info.session_ids.as_slice()).unwrap_or(&[]);
        let window = guard.observe(app_pid);
        if matches!(window, WindowObservation::OverlayActive) {
            return Err("blocked:rex_overlay_active".into());
        }
        let Some(expected) = self.pending_draft.clone() else {
            return Err("blocked:rex_input_unavailable".into());
        };
        let (observed, state) =
            observe_focused_agent_block(&mut client, &status.instance_id, attached_ids, &window)?;
        if observed != expected {
            self.forget_draft();
            return Err("blocked:rex_block_changed".into());
        }
        if state != "idle" {
            self.forget_draft();
            return Err("blocked:rex_input_unavailable".into());
        }
        check_admission(admitted)?;
        self.pending_draft = None;
        client.send_key_press_release(&observed.session_id, &observed.block_id, "enter", "", 0)
    }

    fn execute_stop(
        &mut self,
        path: &Path,
        guard: &dyn RexWindowGuard,
        target: &ObservedBlock,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut client = RexControlClient::connect(path, IPC_TIMEOUT)?;
        let status = client.server_status()?;
        self.observe_server_instance(status.instance_id.clone());
        let clients = client.list_app_clients()?;
        let app = select_local_app_client(&clients, current_uid()).ok();
        let app_pid = app.and_then(|info| info.principal.pid);
        let attached_ids = app.map(|info| info.session_ids.as_slice()).unwrap_or(&[]);
        let window = guard.observe(app_pid);
        if matches!(window, WindowObservation::OverlayActive) {
            return Err("blocked:rex_overlay_active".into());
        }
        let (observed, state) =
            observe_focused_agent_block(&mut client, &status.instance_id, attached_ids, &window)?;
        if &observed != target || state != "working" {
            return Err("blocked:rex_block_changed".into());
        }
        check_admission(admitted)?;
        client.send_key_press_release(
            &observed.session_id,
            &observed.block_id,
            "key_c",
            "ctrl",
            u32::from(b'c'),
        )?;

        let deadline = Instant::now() + STOP_CONFIRM_TIMEOUT;
        let mut backoff = Duration::from_millis(10).min(STOP_POLL_INTERVAL);
        loop {
            match client.program_status_raw(&observed.session_id, &observed.block_id) {
                Ok(result) => {
                    let still_working = effective_block_status(&result.records)
                        .is_some_and(|record| record.state == "working");
                    if !still_working {
                        return Ok(());
                    }
                }
                Err(failure)
                    if failure.is_code("not_found") || failure.is_code("session_not_found") =>
                {
                    return Ok(());
                }
                Err(_) => {}
            }
            match client.process_raw(&observed.session_id, &observed.block_id) {
                Ok(process) => {
                    let foreground_pid = process.foreground.map(|fg| fg.pid);
                    if process.last_exit.is_some()
                        || foreground_pid != Some(observed.foreground_pid)
                    {
                        return Ok(());
                    }
                }
                Err(failure)
                    if failure.is_code("not_found") || failure.is_code("session_not_found") =>
                {
                    return Ok(());
                }
                Err(_) => {}
            }
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return Err("unconfirmed:rex_stop_unconfirmed".into());
            };
            if remaining.is_zero() {
                return Err("unconfirmed:rex_stop_unconfirmed".into());
            }
            std::thread::sleep(remaining.min(backoff));
            backoff = backoff.saturating_mul(2).min(STOP_POLL_INTERVAL);
        }
    }
}

fn perform_app_action(
    path: &Path,
    action: &str,
    args: Option<Value>,
    admitted: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut client = RexControlClient::connect(path, IPC_TIMEOUT)?;
    let clients = client.list_app_clients()?;
    let app = select_local_app_client(&clients, current_uid())?.clone();
    check_admission(admitted)?;
    client.perform(&app.client_id, action, args)
}

fn execute_new_agent(
    path: &Path,
    guard: &dyn RexWindowGuard,
    admitted: &dyn Fn() -> bool,
) -> Result<(), String> {
    let mut client = RexControlClient::connect(path, IPC_TIMEOUT)?;
    let clients = client.list_app_clients()?;
    let app = select_local_app_client(&clients, current_uid())?.clone();
    let inspected = client.inspect_client(&app.client_id)?;
    let has_lua_new_agent = has_lua_action(&inspected.actions, "new_agent")
        || has_lua_action(&client.configured_server_actions(), "new_agent");
    if has_lua_new_agent {
        let active_session_id = client.load_session_views().ok().and_then(|views| {
            let window = guard.observe(app.principal.pid);
            resolve_active_session(&views, &app.session_ids, &window)
                .ok()
                .map(|session| session.session_id.clone())
        });
        check_admission(admitted)?;
        let result = client.invoke_lua_action("new_agent", active_session_id.as_deref())?;
        for queued in result.client_actions {
            check_admission(admitted)?;
            client.perform(&app.client_id, &queued.action, queued.args)?;
        }
        return Ok(());
    }
    check_admission(admitted)?;
    client.perform(&app.client_id, "client.tab.new", None)
}

fn has_lua_action(actions: &[RexActionInfo], name: &str) -> bool {
    actions
        .iter()
        .any(|action| action.name == name && action.kind.as_deref() == Some("lua"))
}

fn observe_focused_agent_block(
    client: &mut RexControlClient,
    instance_id: &str,
    attached_session_ids: &[String],
    window: &WindowObservation,
) -> Result<(ObservedBlock, String), String> {
    let views = client.load_session_views()?;
    let session = resolve_active_session(&views, attached_session_ids, window)?;
    let (active_window, block) = session
        .focused_terminal_block()
        .ok_or("blocked:rex_block_unavailable")?;
    let status_result = client
        .program_status_raw(&session.session_id, &block.block_id)
        .map_err(|failure| failure.into_error(false))?;
    let status =
        effective_block_status(&status_result.records).ok_or("blocked:rex_input_unavailable")?;
    let process = client
        .process_raw(&session.session_id, &block.block_id)
        .map_err(|failure| failure.into_error(false))?;
    if process.last_exit.is_some() {
        return Err("blocked:rex_input_unavailable".into());
    }
    let foreground_pid = process
        .foreground
        .map(|fg| fg.pid)
        .filter(|pid| *pid > 0)
        .ok_or("blocked:rex_input_unavailable")?;
    Ok((
        ObservedBlock {
            instance_id: instance_id.to_owned(),
            session_id: session.session_id.clone(),
            window_id: active_window.window_id.clone(),
            block_id: block.block_id.clone(),
            foreground_pid,
            status_updated_at: status.updated_at.clone(),
        },
        status.state.clone(),
    ))
}

fn verify_block_unchanged(
    client: &mut RexControlClient,
    expected: &ObservedBlock,
    expected_state: &str,
) -> Result<(), String> {
    let status_result = client
        .program_status_raw(&expected.session_id, &expected.block_id)
        .map_err(|failure| failure.into_error(false))?;
    let status =
        effective_block_status(&status_result.records).ok_or("blocked:rex_block_changed")?;
    let process = client
        .process_raw(&expected.session_id, &expected.block_id)
        .map_err(|failure| failure.into_error(false))?;
    let foreground_pid = process.foreground.map(|fg| fg.pid);
    if status.state != expected_state
        || status.updated_at != expected.status_updated_at
        || process.last_exit.is_some()
        || foreground_pid != Some(expected.foreground_pid)
    {
        return Err("blocked:rex_block_changed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
