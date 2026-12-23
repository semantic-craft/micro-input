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
            .or_else(|| crate::executor::find_pid_for_bundle_id(REX_BUNDLE_ID));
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
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    struct StaticWindowGuard {
        observation: Mutex<WindowObservation>,
    }

    impl StaticWindowGuard {
        fn new(observation: WindowObservation) -> Self {
            Self {
                observation: Mutex::new(observation),
            }
        }

        fn set(&self, observation: WindowObservation) {
            *self.observation.lock().unwrap() = observation;
        }
    }

    impl RexWindowGuard for StaticWindowGuard {
        fn observe(&self, _pid: Option<i32>) -> WindowObservation {
            self.observation.lock().unwrap().clone()
        }
    }

    #[derive(Clone)]
    struct MockBlockState {
        records: Vec<Value>,
        foreground_pid: Option<u32>,
        last_exit: Option<Value>,
    }

    #[derive(Clone)]
    enum StopBehavior {
        TransitionToIdle,
        ChangeForegroundPid(u32),
        StayWorking,
    }

    #[derive(Clone)]
    struct MockSessionState {
        session_id: String,
        label: String,
        active_window_id: String,
        windows: Vec<(String, String, String, Vec<String>)>,
    }

    struct MockRexState {
        instance_id: String,
        api_revision: u32,
        remote_control_enabled: bool,
        app_attached_sessions: Vec<String>,
        inspect_actions: Vec<Value>,
        keymap_actions: Vec<Value>,
        unsolicited_events_before_response: usize,
        sessions: Vec<MockSessionState>,
        blocks: HashMap<(String, String), MockBlockState>,
        stop_behavior: StopBehavior,
        recorded_requests: Vec<(String, Value)>,
    }

    impl Default for MockRexState {
        fn default() -> Self {
            Self {
                instance_id: "inst-1".into(),
                api_revision: 24,
                remote_control_enabled: true,
                app_attached_sessions: vec!["session:1".into()],
                inspect_actions: vec![
                    json!({"name": "client.tab.new", "kind": "client"}),
                    json!({"name": "client.navigate.back", "kind": "client"}),
                    json!({"name": "session.select", "kind": "client"}),
                ],
                keymap_actions: Vec::new(),
                unsolicited_events_before_response: 0,
                sessions: vec![MockSessionState {
                    session_id: "session:1".into(),
                    label: "alpha".into(),
                    active_window_id: "window:1".into(),
                    windows: vec![(
                        "window:1".into(),
                        "main".into(),
                        "block:1".into(),
                        vec!["block:1".into()],
                    )],
                }],
                blocks: HashMap::from([(
                    ("session:1".into(), "block:1".into()),
                    MockBlockState {
                        records: vec![json!({
                            "state": "idle",
                            "effective_app": "claude",
                            "updated_at": "2026-12-01T10:00:00Z"
                        })],
                        foreground_pid: Some(4242),
                        last_exit: None,
                    },
                )]),
                stop_behavior: StopBehavior::TransitionToIdle,
                recorded_requests: Vec::new(),
            }
        }
    }

    struct MockRexServer {
        _dir: tempfile::TempDir,
        path: PathBuf,
        state: Arc<Mutex<MockRexState>>,
        stop_flag: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl MockRexServer {
        fn start(initial: MockRexState) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("server.sock");
            let listener = UnixListener::bind(&path).unwrap();
            listener.set_nonblocking(true).unwrap();
            let state = Arc::new(Mutex::new(initial));
            let stop_flag = Arc::new(AtomicBool::new(false));
            let thread_state = Arc::clone(&state);
            let thread_stop = Arc::clone(&stop_flag);
            let handle = std::thread::spawn(move || {
                while !thread_stop.load(AtomicOrdering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                            let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                            handle_mock_connection(&mut stream, &thread_state);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                _dir: dir,
                path,
                state,
                stop_flag,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockRexServer {
        fn drop(&mut self) {
            self.stop_flag.store(true, AtomicOrdering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn sha1_accept_for_test(sec_key: &str) -> String {
        let mut h0: u32 = 0x6745_2301;
        let mut h1: u32 = 0xEFCD_AB89;
        let mut h2: u32 = 0x98BA_DCFE;
        let mut h3: u32 = 0x1032_5476;
        let mut h4: u32 = 0xC3D2_E1F0;
        let mut input = sec_key.as_bytes().to_vec();
        input.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
        let bit_len = (input.len() as u64) * 8;
        input.push(0x80);
        while input.len() % 64 != 56 {
            input.push(0);
        }
        input.extend_from_slice(&bit_len.to_be_bytes());
        let mut w = [0u32; 80];
        for chunk in input.chunks_exact(64) {
            for (i, word) in chunk.chunks_exact(4).enumerate() {
                w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
            for (i, &word) in w.iter().enumerate() {
                let (f, k) = match i {
                    0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                    20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                    _ => (b ^ c ^ d, 0xCA62_C1D6u32),
                };
                let temp = a
                    .rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(word);
                e = d;
                d = c;
                c = b.rotate_left(30);
                b = a;
                a = temp;
            }
            h0 = h0.wrapping_add(a);
            h1 = h1.wrapping_add(b);
            h2 = h2.wrapping_add(c);
            h3 = h3.wrapping_add(d);
            h4 = h4.wrapping_add(e);
        }
        let mut digest = [0u8; 20];
        digest[0..4].copy_from_slice(&h0.to_be_bytes());
        digest[4..8].copy_from_slice(&h1.to_be_bytes());
        digest[8..12].copy_from_slice(&h2.to_be_bytes());
        digest[12..16].copy_from_slice(&h3.to_be_bytes());
        digest[16..20].copy_from_slice(&h4.to_be_bytes());
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in digest.chunks(3) {
            let b0 = chunk[0];
            let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
            let triple = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
            out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((triple >> 6) & 0x3F) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(triple & 0x3F) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    fn ws_read_text(stream: &mut UnixStream) -> Option<String> {
        let mut header = [0u8; 2];
        stream.read_exact(&mut header).ok()?;
        let opcode = header[0] & 0x0F;
        if opcode == 0x8 {
            return None;
        }
        let len_code = header[1] & 0x7F;
        let len = match len_code {
            0..=125 => len_code as usize,
            126 => {
                let mut ext = [0u8; 2];
                stream.read_exact(&mut ext).ok()?;
                u16::from_be_bytes(ext) as usize
            }
            127 => {
                let mut ext = [0u8; 8];
                stream.read_exact(&mut ext).ok()?;
                u64::from_be_bytes(ext) as usize
            }
            _ => return None,
        };
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask).ok()?;
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).ok()?;
        for (i, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[i & 3];
        }
        String::from_utf8(payload).ok()
    }

    fn ws_write_text(stream: &mut UnixStream, text: &str) {
        let bytes = text.as_bytes();
        let mut frame = Vec::with_capacity(10 + bytes.len());
        frame.push(0x81);
        if bytes.len() <= 125 {
            frame.push(bytes.len() as u8);
        } else if bytes.len() <= u16::MAX as usize {
            frame.push(126);
            frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        } else {
            frame.push(127);
            frame.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(bytes);
        let _ = stream.write_all(&frame);
        let _ = stream.flush();
    }

    fn handle_mock_connection(stream: &mut UnixStream, state: &Arc<Mutex<MockRexState>>) {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        let header_end = loop {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            let Ok(n) = stream.read(&mut chunk) else {
                return;
            };
            if n == 0 {
                return;
            }
            buf.extend_from_slice(&chunk[..n]);
        };
        let req = String::from_utf8_lossy(&buf[..header_end]);
        let key = req
            .split("\r\n")
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                k.eq_ignore_ascii_case("sec-websocket-key")
                    .then(|| v.trim().to_owned())
            })
            .unwrap();
        let accept = sha1_accept_for_test(&key);
        let upgrade = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: rex.control.v1\r\n\r\n"
        );
        if stream.write_all(upgrade.as_bytes()).is_err() {
            return;
        }
        let Some(hello_raw) = ws_read_text(stream) else {
            return;
        };
        let hello: Value = serde_json::from_str(&hello_raw).unwrap();
        assert_eq!(hello["type"], "hello");
        assert_eq!(hello["api_revision"], 24);
        assert_eq!(hello["api_min_revision"], 24);

        let rev = state.lock().unwrap().api_revision;
        let welcome = json!({
            "type": "welcome",
            "protocol": "rex.control.v1",
            "api_revision": rev,
            "limits": {"max_message_bytes": 1_048_576},
        });
        ws_write_text(stream, &welcome.to_string());

        let mut seq = 0u64;
        while let Some(msg_raw) = ws_read_text(stream) {
            let msg: Value = serde_json::from_str(&msg_raw).unwrap();
            let id = msg["id"].as_str().unwrap().to_owned();
            let method = msg["method"].as_str().unwrap().to_owned();
            let payload = msg.get("payload").cloned().unwrap_or(Value::Null);

            let (events_to_emit, response_body) = {
                let mut guard = state.lock().unwrap();
                guard
                    .recorded_requests
                    .push((method.clone(), payload.clone()));
                let emit = guard.unsolicited_events_before_response;
                let reply = dispatch_mock_rpc(&mut guard, &method, &payload);
                (emit, reply)
            };

            for _ in 0..events_to_emit {
                seq += 1;
                let event = json!({
                    "type": "event",
                    "seq": seq,
                    "payload": {"type": "session_view_changed", "payload": {"revision": seq}},
                });
                ws_write_text(stream, &event.to_string());
            }

            let resp = match response_body {
                Ok(result) => json!({
                    "type": "response",
                    "id": id,
                    "seq": seq,
                    "payload": result,
                }),
                Err((code, status, message)) => json!({
                    "type": "response",
                    "id": id,
                    "seq": seq,
                    "error": {
                        "code": code,
                        "status": status,
                        "message": message,
                    },
                }),
            };
            ws_write_text(stream, &resp.to_string());
        }
    }

    fn dispatch_mock_rpc(
        state: &mut MockRexState,
        method: &str,
        payload: &Value,
    ) -> Result<Value, (&'static str, u16, &'static str)> {
        let uid = current_uid();
        match method {
            "server.status" => Ok(json!({
                "pid": 999,
                "instance_id": state.instance_id,
                "started_at": "2026-12-01T09:00:00Z",
                "exit_empty": false,
                "session_count": state.sessions.len(),
                "config": {"generation": 1, "hash": ""},
            })),
            "client.list" => Ok(json!({
                "clients": [
                    {
                        "client_id": "client:rex-app",
                        "info": {
                            "kind": "app",
                            "platform": "macos",
                            "name": "Rex.app",
                            "version": "0.1.0",
                        },
                        "principal": {
                            "kind": "peer",
                            "transport": "unix",
                            "display": format!("uid {uid}"),
                            "uid": uid,
                            "pid": 12345,
                        },
                        "connected_at": "2026-12-01T09:00:00Z",
                        "connection_state": "connected",
                        "session_ids": state.app_attached_sessions,
                    }
                ]
            })),
            "client.inspect" => Ok(json!({
                "client": {"client_id": "client:rex-app"},
                "actions": state.inspect_actions,
            })),
            "client.keymap" => Ok(json!({
                "bindings": [],
                "diagnostics": [],
                "actions": state.keymap_actions,
                "config": {"path": "/tmp/init.lua", "exists": false, "generation": 1, "instance_id": state.instance_id, "hash": ""},
            })),
            "client.action" => Ok(json!({
                "result": {},
                "client_actions": [],
            })),
            "client.perform" => {
                if !state.remote_control_enabled {
                    return Err((
                        "refused",
                        403,
                        "Rex.app is not accepting actions. Turn on Remote Control in its Settings under General.",
                    ));
                }
                Ok(json!({"performed_by": "client:rex-app"}))
            }
            "session.attach_all" => {
                let sessions: Vec<Value> = state
                    .sessions
                    .iter()
                    .map(|s| json!({"session_id": s.session_id, "label": s.label}))
                    .collect();
                Ok(json!({"sessions": sessions}))
            }
            "session.view" => {
                let sid = payload["session_id"].as_str().unwrap_or("");
                let Some(session) = state.sessions.iter().find(|s| s.session_id == sid) else {
                    return Err(("session_not_found", 404, "session not found"));
                };
                let windows: Vec<Value> = session
                    .windows
                    .iter()
                    .map(|(wid, label, focused, block_ids)| {
                        let blocks: Vec<Value> = block_ids
                            .iter()
                            .map(|bid| {
                                json!({
                                    "block_id": bid,
                                    "creator_name": "com.superlogical.terminal",
                                })
                            })
                            .collect();
                        json!({
                            "window_id": wid,
                            "label": label,
                            "focused_block_id": focused,
                            "layers": [{
                                "layer_id": format!("layer:{wid}"),
                                "kind": "tiled",
                                "bounds": [0, 0, 1, 1],
                                "layout": null,
                                "blocks": blocks,
                            }],
                        })
                    })
                    .collect();
                Ok(json!({
                    "revision": 1,
                    "session_id": session.session_id,
                    "label": session.label,
                    "active_window_id": session.active_window_id,
                    "windows": windows,
                }))
            }
            "session.focus_block" => {
                let sid = payload["session_id"].as_str().unwrap_or("");
                let bid = payload["block_id"].as_str().unwrap_or("");
                let Some(session) = state.sessions.iter_mut().find(|s| s.session_id == sid) else {
                    return Err(("session_not_found", 404, "session not found"));
                };
                for (wid, _, focused, block_ids) in &mut session.windows {
                    if block_ids.iter().any(|candidate| candidate == bid) {
                        *focused = bid.to_owned();
                        session.active_window_id = wid.clone();
                        return Ok(json!({"revision": 2}));
                    }
                }
                Err(("not_found", 404, "block not found"))
            }
            "com.superlogical.terminal.program_status" => {
                let sid = payload["session_id"].as_str().unwrap_or("").to_owned();
                let bid = payload["block_id"].as_str().unwrap_or("").to_owned();
                let Some(block) = state.blocks.get(&(sid, bid)) else {
                    return Err(("not_found", 404, "block not found"));
                };
                Ok(json!({"records": block.records}))
            }
            "com.superlogical.terminal.process" => {
                let sid = payload["session_id"].as_str().unwrap_or("").to_owned();
                let bid = payload["block_id"].as_str().unwrap_or("").to_owned();
                let Some(block) = state.blocks.get(&(sid, bid)) else {
                    return Err(("not_found", 404, "block not found"));
                };
                Ok(json!({
                    "last_exit": block.last_exit,
                    "foreground": block.foreground_pid.map(|pid| json!({"pid": pid, "user_id": uid, "name": "claude"})),
                }))
            }
            "block.event" => {
                let sid = payload["session_id"].as_str().unwrap_or("").to_owned();
                let bid = payload["block_id"].as_str().unwrap_or("").to_owned();
                let ev_type = payload["event"]["type"].as_str().unwrap_or("");
                if ev_type == "key"
                    && payload["event"]["payload"]["key"] == "key_c"
                    && payload["event"]["payload"]["mods"] == "ctrl"
                    && payload["event"]["payload"]["action"] == "release"
                {
                    match state.stop_behavior {
                        StopBehavior::TransitionToIdle => {
                            if let Some(block) = state.blocks.get_mut(&(sid, bid)) {
                                block.records = vec![json!({
                                    "state": "idle",
                                    "effective_app": "claude",
                                    "updated_at": "2026-12-01T10:05:00Z"
                                })];
                            }
                        }
                        StopBehavior::ChangeForegroundPid(new_pid) => {
                            if let Some(block) = state.blocks.get_mut(&(sid, bid)) {
                                block.foreground_pid = Some(new_pid);
                            }
                        }
                        StopBehavior::StayWorking => {}
                    }
                }
                Ok(json!({}))
            }
            _ => Err(("method_not_found", 404, "unknown method")),
        }
    }

    #[test]
    fn socket_path_resolution_honors_unix_scheme_and_rejects_remote_schemes() {
        let home = Some(PathBuf::from("/tmp/fake-home"));
        assert_eq!(
            resolve_rex_socket_path_from(None, home.clone()).unwrap(),
            PathBuf::from("/tmp/fake-home/Library/Application Support/rex/server.sock")
        );
        assert_eq!(
            resolve_rex_socket_path_from(
                Some("unix:///tmp/Application%20Support/rex/server.sock"),
                home.clone()
            )
            .unwrap(),
            PathBuf::from("/tmp/Application Support/rex/server.sock")
        );
        assert_eq!(
            resolve_rex_socket_path_from(Some("/tmp/custom-rex.sock"), home.clone()).unwrap(),
            PathBuf::from("/tmp/custom-rex.sock")
        );
        for bad in [
            "http://127.0.0.1:7297",
            "https://rex.tailnet.ts.net",
            "ssh://host/rex",
            "unix://relative/path.sock",
            "unix:///tmp/bad%ZZ.sock",
            "relative/server.sock",
        ] {
            assert_eq!(
                resolve_rex_socket_path_from(Some(bad), home.clone()).unwrap_err(),
                "blocked:rex_connection_unavailable"
            );
        }
    }

    #[test]
    fn ax_window_classification_flags_overlays_and_settings() {
        assert_eq!(classify_ax_window(None), WindowObservation::Unavailable);
        assert_eq!(
            classify_ax_window(Some(PidFocusedWindow {
                role: Some("AXWindow".into()),
                subrole: Some("AXStandardWindow".into()),
                title: Some("alpha".into()),
                has_sheet: false,
            })),
            WindowObservation::StandardWindow {
                title: Some("alpha".into())
            }
        );
        for overlay in [
            PidFocusedWindow {
                role: Some("AXWindow".into()),
                subrole: Some("AXFloatingWindow".into()),
                title: Some("Command Palette".into()),
                has_sheet: false,
            },
            PidFocusedWindow {
                role: Some("AXWindow".into()),
                subrole: Some("AXDialog".into()),
                title: Some("Confirm".into()),
                has_sheet: false,
            },
            PidFocusedWindow {
                role: Some("AXWindow".into()),
                subrole: Some("AXStandardWindow".into()),
                title: Some("alpha".into()),
                has_sheet: true,
            },
            PidFocusedWindow {
                role: Some("AXWindow".into()),
                subrole: Some("AXStandardWindow".into()),
                title: Some("Settings".into()),
                has_sheet: false,
            },
        ] {
            assert_eq!(
                classify_ax_window(Some(overlay)),
                WindowObservation::OverlayActive
            );
        }
    }

    #[test]
    fn handshake_revision_check_unsolicited_events_and_refused_remote_control() {
        let mut wrong_rev = MockRexState::default();
        wrong_rev.api_revision = 23;
        let bad_server = MockRexServer::start(wrong_rev);
        let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        let mut controls = RexControls::default();
        assert_eq!(
            controls
                .execute_on(&bad_server.path, &guard, "history-back", &|| true)
                .unwrap_err(),
            "blocked:rex_protocol_unsupported"
        );

        let mut refused_state = MockRexState::default();
        refused_state.remote_control_enabled = false;
        refused_state.unsolicited_events_before_response = 2;
        let refused_server = MockRexServer::start(refused_state);
        assert_eq!(
            controls
                .execute_on(&refused_server.path, &guard, "history-back", &|| true)
                .unwrap_err(),
            "blocked:rex_remote_control_disabled"
        );

        refused_server.state.lock().unwrap().remote_control_enabled = true;
        controls
            .execute_on(&refused_server.path, &guard, "scroll-up", &|| true)
            .unwrap();
        let reqs = refused_server
            .state
            .lock()
            .unwrap()
            .recorded_requests
            .clone();
        assert!(reqs.iter().any(|(method, payload)| {
            method == "client.perform"
                && payload["action"] == "client.scroll.lines"
                && payload["args"]["count"] == -3
        }));
    }

    #[test]
    fn new_agent_uses_lua_action_when_declared_and_falls_back_to_new_tab() {
        let server = MockRexServer::start(MockRexState::default());
        let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        let mut controls = RexControls::default();

        controls
            .execute_on(&server.path, &guard, "new-agent", &|| true)
            .unwrap();
        {
            let reqs = &server.state.lock().unwrap().recorded_requests;
            assert!(reqs.iter().any(|(method, payload)| {
                method == "client.perform" && payload["action"] == "client.tab.new"
            }));
            assert!(!reqs.iter().any(|(method, _)| method == "client.action"));
        }

        {
            let mut st = server.state.lock().unwrap();
            st.recorded_requests.clear();
            st.inspect_actions
                .push(json!({"name": "new_agent", "kind": "lua"}));
        }
        controls
            .execute_on(&server.path, &guard, "new-agent", &|| true)
            .unwrap();
        {
            let reqs = &server.state.lock().unwrap().recorded_requests;
            assert!(reqs.iter().any(|(method, payload)| {
                method == "client.action"
                    && payload["action"] == "new_agent"
                    && payload["session_id"] == "session:1"
            }));
            assert!(!reqs.iter().any(|(method, payload)| {
                method == "client.perform" && payload["action"] == "client.tab.new"
            }));
        }

        {
            let mut st = server.state.lock().unwrap();
            st.recorded_requests.clear();
            st.inspect_actions
                .retain(|item| item["name"] != "new_agent");
            st.keymap_actions
                .push(json!({"name": "new_agent", "kind": "lua"}));
        }
        controls
            .execute_on(&server.path, &guard, "new-agent", &|| true)
            .unwrap();
        {
            let reqs = &server.state.lock().unwrap().recorded_requests;
            assert!(reqs.iter().any(|(method, payload)| {
                method == "client.action"
                    && payload["action"] == "new_agent"
                    && payload["session_id"] == "session:1"
            }));
        }
    }

    #[test]
    fn next_attention_rotates_oldest_first_skips_plain_shells_and_handles_empty() {
        let mut initial = MockRexState::default();
        initial.sessions = vec![MockSessionState {
            session_id: "session:1".into(),
            label: "alpha".into(),
            active_window_id: "window:1".into(),
            windows: vec![
                (
                    "window:1".into(),
                    "shell".into(),
                    "block:shell".into(),
                    vec!["block:shell".into()],
                ),
                (
                    "window:2".into(),
                    "agent-done".into(),
                    "block:done".into(),
                    vec!["block:done".into()],
                ),
                (
                    "window:3".into(),
                    "agent-blocked".into(),
                    "block:blocked".into(),
                    vec!["block:blocked".into()],
                ),
                (
                    "window:4".into(),
                    "agent-error".into(),
                    "block:error".into(),
                    vec!["block:error".into()],
                ),
            ],
        }];
        initial.blocks = HashMap::from([
            (
                ("session:1".into(), "block:shell".into()),
                MockBlockState {
                    records: vec![json!({
                        "state": "blocked",
                        "updated_at": "2026-12-01T09:00:00Z"
                    })],
                    foreground_pid: Some(1001),
                    last_exit: None,
                },
            ),
            (
                ("session:1".into(), "block:done".into()),
                MockBlockState {
                    records: vec![json!({
                        "state": "done",
                        "effective_app": "claude",
                        "updated_at": "2026-12-01T09:01:00Z"
                    })],
                    foreground_pid: Some(1002),
                    last_exit: None,
                },
            ),
            (
                ("session:1".into(), "block:blocked".into()),
                MockBlockState {
                    records: vec![json!({
                        "state": "blocked",
                        "effective_app": "codex",
                        "updated_at": "2026-12-01T09:02:00Z"
                    })],
                    foreground_pid: Some(1003),
                    last_exit: None,
                },
            ),
            (
                ("session:1".into(), "block:error".into()),
                MockBlockState {
                    records: vec![json!({
                        "state": "error",
                        "app": "opencode",
                        "updated_at": "2026-12-01T09:03:00Z"
                    })],
                    foreground_pid: Some(1004),
                    last_exit: None,
                },
            ),
        ]);
        initial.remote_control_enabled = false;
        let server = MockRexServer::start(initial);
        let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        let mut controls = RexControls::default();

        for expected_window in ["window:2", "window:3", "window:4", "window:3", "window:4"] {
            controls
                .execute_on(&server.path, &guard, "next-attention", &|| true)
                .unwrap();
            assert_eq!(
                server.state.lock().unwrap().sessions[0].active_window_id,
                expected_window
            );
        }

        {
            let mut st = server.state.lock().unwrap();
            for block in st.blocks.values_mut() {
                block.records = vec![json!({
                    "state": "idle",
                    "effective_app": "claude",
                    "updated_at": "2026-12-01T09:10:00Z"
                })];
            }
        }
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "next-attention", &|| true)
                .unwrap_err(),
            "blocked:rex_attention_empty"
        );
    }

    #[test]
    fn multi_session_ax_title_disambiguation_and_overlay_guard() {
        let mut initial = MockRexState::default();
        initial.app_attached_sessions = vec!["session:1".into(), "session:2".into()];
        initial.sessions = vec![
            MockSessionState {
                session_id: "session:1".into(),
                label: "alpha".into(),
                active_window_id: "window:1".into(),
                windows: vec![(
                    "window:1".into(),
                    "editor".into(),
                    "block:1".into(),
                    vec!["block:1".into()],
                )],
            },
            MockSessionState {
                session_id: "session:2".into(),
                label: "beta".into(),
                active_window_id: "window:2".into(),
                windows: vec![(
                    "window:2".into(),
                    "runner".into(),
                    "block:2".into(),
                    vec!["block:2".into()],
                )],
            },
        ];
        initial.blocks.insert(
            ("session:2".into(), "block:2".into()),
            MockBlockState {
                records: vec![json!({
                    "state": "idle",
                    "effective_app": "codex",
                    "updated_at": "2026-12-01T10:00:00Z"
                })],
                foreground_pid: Some(5252),
                last_exit: None,
            },
        );
        let server = MockRexServer::start(initial);
        let guard = StaticWindowGuard::new(WindowObservation::Unavailable);
        let mut controls = RexControls::default();

        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "prompt:Continue", &|| true)
                .unwrap_err(),
            "blocked:rex_focus_ambiguous"
        );

        guard.set(WindowObservation::OverlayActive);
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "prompt:Continue", &|| true)
                .unwrap_err(),
            "blocked:rex_overlay_active"
        );

        guard.set(WindowObservation::StandardWindow {
            title: Some("beta — runner".into()),
        });
        controls
            .execute_on(&server.path, &guard, "prompt:Continue", &|| true)
            .unwrap();
        let reqs = server.state.lock().unwrap().recorded_requests.clone();
        assert!(reqs.iter().any(|(method, payload)| {
            method == "block.event"
                && payload["session_id"] == "session:2"
                && payload["block_id"] == "block:2"
                && payload["event"]["type"] == "paste"
                && payload["event"]["payload"]["text"] == "Continue"
        }));
    }

    #[test]
    fn draft_validation_single_use_submit_and_changed_focus_or_pid_rejection() {
        let server = MockRexServer::start(MockRexState::default());
        let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        let mut controls = RexControls::default();

        for unsafe_prompt in [
            "prompt:",
            "prompt:Continue\n",
            "prompt:Continue\r",
            "prompt:Continue\t",
            "prompt:Continue\x1b",
        ] {
            assert_eq!(
                controls
                    .execute_on(&server.path, &guard, unsafe_prompt, &|| true)
                    .unwrap_err(),
                "blocked:rex_draft_unsupported"
            );
        }

        controls
            .execute_on(&server.path, &guard, "prompt:Review changes", &|| true)
            .unwrap();
        guard.set(WindowObservation::OverlayActive);
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "submit", &|| true)
                .unwrap_err(),
            "blocked:rex_overlay_active"
        );
        guard.set(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        controls
            .execute_on(&server.path, &guard, "submit", &|| true)
            .unwrap();
        {
            let reqs = &server.state.lock().unwrap().recorded_requests;
            let enter_actions: Vec<&str> = reqs
                .iter()
                .filter(|(method, payload)| {
                    method == "block.event"
                        && payload["event"]["type"] == "key"
                        && payload["event"]["payload"]["key"] == "enter"
                })
                .filter_map(|(_, payload)| payload["event"]["payload"]["action"].as_str())
                .collect();
            assert_eq!(enter_actions, vec!["press", "release"]);
        }

        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "submit", &|| true)
                .unwrap_err(),
            "blocked:rex_input_unavailable"
        );

        controls
            .execute_on(&server.path, &guard, "prompt:Commit", &|| true)
            .unwrap();
        server
            .state
            .lock()
            .unwrap()
            .blocks
            .get_mut(&("session:1".into(), "block:1".into()))
            .unwrap()
            .foreground_pid = Some(9999);
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "submit", &|| true)
                .unwrap_err(),
            "blocked:rex_block_changed"
        );

        controls
            .execute_on(&server.path, &guard, "prompt:Test", &|| true)
            .unwrap();
        {
            let mut st = server.state.lock().unwrap();
            st.sessions[0].windows[0].2 = "block:other".into();
            st.sessions[0].windows[0].3.push("block:other".into());
            st.blocks.insert(
                ("session:1".into(), "block:other".into()),
                MockBlockState {
                    records: vec![json!({
                        "state": "idle",
                        "effective_app": "claude",
                        "updated_at": "2026-12-01T10:00:00Z"
                    })],
                    foreground_pid: Some(9999),
                    last_exit: None,
                },
            );
        }
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "submit", &|| true)
                .unwrap_err(),
            "blocked:rex_block_changed"
        );
    }

    #[test]
    fn stop_target_capture_and_ctrl_c_confirmation_vs_timeout() {
        let mut initial = MockRexState::default();
        initial
            .blocks
            .get_mut(&("session:1".into(), "block:1".into()))
            .unwrap()
            .records = vec![json!({
            "state": "working",
            "effective_app": "claude",
            "updated_at": "2026-12-01T10:01:00Z"
        })];
        let server = MockRexServer::start(initial);
        let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        let mut controls = RexControls::default();

        guard.set(WindowObservation::OverlayActive);
        assert!(RexControls::stop_target_on(&server.path, &guard).is_none());

        guard.set(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        let encoded_target = RexControls::stop_target_on(&server.path, &guard).unwrap();
        controls
            .execute_on(
                &server.path,
                &guard,
                &format!("stop:{encoded_target}"),
                &|| true,
            )
            .unwrap();
        {
            let reqs = &server.state.lock().unwrap().recorded_requests;
            let ctrl_c_actions: Vec<&str> = reqs
                .iter()
                .filter(|(method, payload)| {
                    method == "block.event"
                        && payload["event"]["type"] == "key"
                        && payload["event"]["payload"]["key"] == "key_c"
                        && payload["event"]["payload"]["mods"] == "ctrl"
                })
                .filter_map(|(_, payload)| payload["event"]["payload"]["action"].as_str())
                .collect();
            assert_eq!(ctrl_c_actions, vec!["press", "release"]);
        }

        {
            let mut st = server.state.lock().unwrap();
            st.stop_behavior = StopBehavior::ChangeForegroundPid(8888);
            st.blocks
                .get_mut(&("session:1".into(), "block:1".into()))
                .unwrap()
                .records = vec![json!({
                "state": "working",
                "effective_app": "claude",
                "updated_at": "2026-12-01T10:01:30Z"
            })];
        }
        let encoded_pid_change = RexControls::stop_target_on(&server.path, &guard).unwrap();
        controls
            .execute_on(
                &server.path,
                &guard,
                &format!("stop:{encoded_pid_change}"),
                &|| true,
            )
            .unwrap();

        {
            let mut st = server.state.lock().unwrap();
            st.stop_behavior = StopBehavior::StayWorking;
            st.blocks
                .get_mut(&("session:1".into(), "block:1".into()))
                .unwrap()
                .records = vec![json!({
                "state": "working",
                "effective_app": "claude",
                "updated_at": "2026-12-01T10:02:00Z"
            })];
        }
        let encoded_stuck = RexControls::stop_target_on(&server.path, &guard).unwrap();
        assert_eq!(
            controls
                .execute_on(
                    &server.path,
                    &guard,
                    &format!("stop:{encoded_stuck}"),
                    &|| true,
                )
                .unwrap_err(),
            "unconfirmed:rex_stop_unconfirmed"
        );
    }

    #[test]
    fn reserved_actions_and_cross_session_refused_attention_fail_closed() {
        let mut initial = MockRexState::default();
        initial.remote_control_enabled = false;
        initial.app_attached_sessions = vec!["session:1".into(), "session:2".into()];
        initial.sessions = vec![
            MockSessionState {
                session_id: "session:1".into(),
                label: "alpha".into(),
                active_window_id: "window:1".into(),
                windows: vec![(
                    "window:1".into(),
                    "main".into(),
                    "block:1".into(),
                    vec!["block:1".into()],
                )],
            },
            MockSessionState {
                session_id: "session:2".into(),
                label: "beta".into(),
                active_window_id: "window:2".into(),
                windows: vec![(
                    "window:2".into(),
                    "agent".into(),
                    "block:2".into(),
                    vec!["block:2".into()],
                )],
            },
        ];
        initial.blocks.insert(
            ("session:2".into(), "block:2".into()),
            MockBlockState {
                records: vec![json!({
                    "state": "blocked",
                    "effective_app": "codex",
                    "updated_at": "2026-12-01T09:05:00Z"
                })],
                foreground_pid: Some(7777),
                last_exit: None,
            },
        );
        let server = MockRexServer::start(initial);
        let guard = StaticWindowGuard::new(WindowObservation::StandardWindow {
            title: Some("alpha".into()),
        });
        let mut controls = RexControls::default();

        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "approve-reserved", &|| true)
                .unwrap_err(),
            "blocked:rex_permission_unavailable"
        );
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "deny-reserved", &|| true)
                .unwrap_err(),
            "blocked:rex_permission_unavailable"
        );
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "dictation-reserved", &|| true)
                .unwrap_err(),
            "blocked:bound_dictation_unavailable"
        );
        assert_eq!(
            controls
                .execute_on(&server.path, &guard, "next-attention", &|| true)
                .unwrap_err(),
            "blocked:rex_remote_control_disabled"
        );
    }

    #[test]
    fn pure_command_parsing_rpc_error_classification_and_rfc3339_ordering() {
        assert_eq!(
            RexCommand::parse("history-back").unwrap(),
            RexCommand::NavigateBack
        );
        assert_eq!(
            RexCommand::parse("scroll-down").unwrap(),
            RexCommand::ScrollLines(3)
        );
        assert_eq!(
            RexCommand::parse("unknown-action").unwrap_err(),
            "blocked:rex_command_unsupported"
        );
        assert_eq!(
            classify_rex_rpc_error("refused", 403, true),
            "blocked:rex_remote_control_disabled"
        );
        assert_eq!(
            classify_rex_rpc_error("client_unavailable", 409, true),
            "blocked:rex_client_unavailable"
        );
        assert_eq!(
            classify_rex_rpc_error("timeout", 504, true),
            "unconfirmed:rex_request_unconfirmed"
        );
        assert_eq!(
            classify_rex_rpc_error("timeout", 504, false),
            "blocked:rex_read_unavailable"
        );

        let candidates = vec![
            AttentionCandidate {
                session_id: "s".into(),
                window_id: "w1".into(),
                block_id: "b-frac".into(),
                state: "blocked".into(),
                updated_at: "2026-12-01T10:00:00.5Z".into(),
            },
            AttentionCandidate {
                session_id: "s".into(),
                window_id: "w2".into(),
                block_id: "b-whole".into(),
                state: "blocked".into(),
                updated_at: "2026-12-01T10:00:00Z".into(),
            },
            AttentionCandidate {
                session_id: "s".into(),
                window_id: "w3".into(),
                block_id: "b-offset".into(),
                state: "blocked".into(),
                updated_at: "2026-12-01T17:59:59+08:00".into(),
            },
        ];
        let picked = select_next_attention(&candidates, None, &HashMap::new(), &HashSet::new());
        assert_eq!(picked.unwrap().block_id, "b-offset");
    }
}
