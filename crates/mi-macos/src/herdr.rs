use mi_ipc::{UnixJsonTransport, UnixTransportError};
use mi_model::navigation_history::{NavigationHistory, NavigationPlace};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const IPC_TIMEOUT: Duration = Duration::from_millis(650);
const MAX_REQUEST_BYTES: usize = 16 * 1024;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Default)]
pub(crate) struct HerdrControls {
    core_id: String,
    history: NavigationHistory,
    visited: HashSet<(String, u64)>,
    seen: HashMap<String, u64>,
    pending_draft: Option<ObservedTerminal>,
}

#[derive(Deserialize)]
struct Window {
    space: Option<String>,
    tab: Option<String>,
    focused_pane: Option<String>,
    agent: Option<String>,
    overlays: Vec<String>,
}

impl Window {
    fn has_input_overlay(&self) -> bool {
        self.overlays.iter().any(|overlay| overlay != "toast")
    }
}

#[derive(Deserialize)]
struct Layout {
    spaces: Vec<Space>,
}

#[derive(Deserialize)]
struct Space {
    id: String,
    machine: Option<String>,
    tabs: Vec<Tab>,
}

#[derive(Deserialize)]
struct Tab {
    id: String,
    terminals: Vec<Pane>,
}

#[derive(Deserialize)]
struct Pane {
    terminal: String,
    pane: String,
}

#[derive(Deserialize)]
struct CoreStatus {
    core: CoreIdentity,
}

#[derive(Deserialize)]
struct CoreIdentity {
    id: String,
}

#[derive(Deserialize)]
struct TerminalList {
    terminals: Vec<Terminal>,
}

#[derive(Deserialize)]
struct Terminal {
    address: String,
    created_ms: u64,
    pid: Option<u32>,
    foreground: Option<Foreground>,
    state: String,
    parent: Option<String>,
    status: Option<AgentStatus>,
    status_ms: Option<u64>,
    labels: HashMap<String, String>,
    submit: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
struct Foreground {
    pid: u32,
}

#[derive(Deserialize, PartialEq)]
struct AgentStatus {
    state: String,
    app: Option<String>,
}

#[derive(Deserialize, PartialEq, Serialize)]
struct ObservedTerminal {
    address: String,
    created_ms: u64,
    pid: Option<u32>,
    foreground: Option<Foreground>,
    status_ms: u64,
}

impl Terminal {
    fn observation(&self) -> Option<ObservedTerminal> {
        Some(ObservedTerminal {
            address: self.address.clone(),
            created_ms: self.created_ms,
            pid: self.pid,
            foreground: self.foreground.clone(),
            status_ms: self.status_ms?,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct StopTarget {
    core_id: String,
    terminal: ObservedTerminal,
}

struct Connection {
    app: PathBuf,
    core: PathBuf,
}

impl Connection {
    fn local() -> Result<Self, String> {
        let home = std::env::home_dir().ok_or("blocked:herdr_home_unavailable")?;
        let app = std::env::var_os("HERDR_APP_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config/herdr-app"))
            .join("herdr-app.sock");
        let core = if let Some(path) = std::env::var_os("HC_SOCKET").filter(|v| !v.is_empty()) {
            PathBuf::from(path)
        } else {
            let home = std::env::var_os("XDG_STATE_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local/state"));
            let session = std::env::var("HC_SESSION").unwrap_or_default();
            let session = if session.trim().is_empty() {
                "default"
            } else {
                session.trim()
            };
            if !session
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || session.len() > 32
            {
                return Err("blocked:herdr_core_unavailable".into());
            }
            home.join("herdr-core")
                .join(session)
                .join(format!("{session}.sock"))
        };
        Ok(Self { app, core })
    }

    fn request(path: &Path, message: Value, mutation: bool) -> Result<Value, String> {
        let timeout = if message["method"] == "terminal.interrupt" {
            Duration::from_millis(1600)
        } else {
            IPC_TIMEOUT
        };
        let error = if mutation {
            "unconfirmed:herdr_request_unconfirmed"
        } else {
            "blocked:herdr_read_unavailable"
        };
        let request = serde_json::to_vec(&message).map_err(|_| "blocked:herdr_bad_request")?;
        let response = UnixJsonTransport {
            path: path.to_path_buf(),
            request_limit: MAX_REQUEST_BYTES,
            response_limit: MAX_RESPONSE_BYTES,
            timeout,
        }
        .exchange_owner_writable_socket(&request)
        .map_err(|cause| match cause {
            UnixTransportError::InvalidPeer => "blocked:herdr_unexpected_peer",
            _ => error,
        })?;
        serde_json::from_slice(&response).map_err(|_| error.into())
    }

    fn app(&self, request: Value, mutation: bool) -> Result<Value, String> {
        let response = Self::request(&self.app, request, mutation)?;
        if response.get("error").is_some() {
            return Err(
                if response["error"] == "the window did not answer" && mutation {
                    "unconfirmed:herdr_request_unconfirmed"
                } else {
                    "blocked:herdr_window_rejected"
                }
                .into(),
            );
        }
        Ok(response)
    }

    fn call(
        &self,
        command: &str,
        args: Value,
        admitted: &dyn Fn() -> bool,
    ) -> Result<Value, String> {
        check_admission(admitted)?;
        let response = self.app(json!({"do": command, "args": args}), true)?;
        if response["ok"] != true {
            return Err("unconfirmed:herdr_request_unconfirmed".into());
        }
        Ok(response)
    }

    fn window(&self) -> Result<Window, String> {
        parse(self.app(json!({"status": true}), false)?)
    }

    fn layout(&self) -> Result<Layout, String> {
        parse(self.app(json!({"ls": true}), false)?)
    }

    fn core_status(&self) -> Result<CoreStatus, String> {
        parse(self.core("server.status", json!({}), false)?)
    }

    fn core(&self, method: &str, params: Value, mutation: bool) -> Result<Value, String> {
        let reply = Self::request(
            &self.core,
            json!({
                "jsonrpc": "2.0", "id": 1, "method": method, "params": params
            }),
            mutation,
        )?;
        if reply["id"] != 1 || reply["jsonrpc"] != "2.0" {
            return Err(if mutation {
                "unconfirmed:herdr_request_unconfirmed"
            } else {
                "blocked:herdr_read_unavailable"
            }
            .into());
        }
        if reply.get("error").is_some() {
            return Err("blocked:herdr_core_rejected".into());
        }
        reply.get("result").cloned().ok_or_else(|| {
            if mutation {
                "unconfirmed:herdr_request_unconfirmed"
            } else {
                "blocked:herdr_read_unavailable"
            }
            .into()
        })
    }

    fn focus(&self, layout: &Layout, id: &str, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        let (space, tab, pane) = layout
            .find_terminal(id)
            .ok_or("blocked:herdr_terminal_unavailable")?;
        self.call("agent.focus", json!({"terminal": id}), admitted)?;
        let window = self
            .window()
            .map_err(|_| "unconfirmed:herdr_focus_unconfirmed")?;
        if window.space.as_deref() != Some(&space.id)
            || window.tab.as_deref() != Some(&tab.id)
            || window.focused_pane.as_deref() != Some(&pane.pane)
            || window.agent.as_deref() != Some(id)
        {
            return Err("unconfirmed:herdr_focus_unconfirmed".into());
        }
        Ok(())
    }

    fn require_current(&self, terminal: &Terminal) -> Result<(), String> {
        let current: Terminal =
            parse(self.core("terminal.get", json!({"terminal": terminal.address}), false)?)?;
        if current.address != terminal.address
            || current.created_ms != terminal.created_ms
            || current.pid.is_none()
            || current.pid != terminal.pid
            || current.state != "live"
            || current.foreground.is_none()
            || current.foreground != terminal.foreground
            || ["herdr.space", "herdr.tab"]
                .iter()
                .any(|key| current.labels.get(*key) != terminal.labels.get(*key))
            || current.status != terminal.status
            || current.status_ms != terminal.status_ms
        {
            return Err("blocked:herdr_terminal_changed".into());
        }
        Ok(())
    }

    fn keys(
        &self,
        terminal: &Terminal,
        keys: Vec<String>,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        self.require_current(terminal)?;
        check_admission(admitted)?;
        let result = self.core(
            "terminal.keys",
            json!({"terminal": terminal.address, "keys": keys}),
            true,
        )?;
        if result["status"] != "idle" {
            return Err("unconfirmed:herdr_input_unconfirmed".into());
        }
        Ok(())
    }
}

impl Layout {
    fn local_panes(&self) -> impl Iterator<Item = (&Space, &Tab, &Pane)> {
        self.spaces
            .iter()
            .filter(|space| space.machine.is_none())
            .flat_map(|space| {
                space
                    .tabs
                    .iter()
                    .flat_map(move |tab| tab.terminals.iter().map(move |pane| (space, tab, pane)))
            })
    }

    fn find_terminal(&self, id: &str) -> Option<(&Space, &Tab, &Pane)> {
        self.local_panes().find(|(_, _, pane)| pane.terminal == id)
    }

    fn focused_agent(&self, window: &Window) -> Option<&str> {
        let terminal = self.focused_terminal(window)?;
        (window.agent.as_deref() == Some(terminal)).then_some(terminal)
    }

    fn focused_terminal(&self, window: &Window) -> Option<&str> {
        let pane_id = window.focused_pane.as_deref()?;
        self.local_panes()
            .find(|(space, tab, pane)| {
                window.space.as_deref() == Some(&space.id)
                    && window.tab.as_deref() == Some(&tab.id)
                    && pane.pane == pane_id
            })
            .map(|(_, _, pane)| pane.terminal.as_str())
    }

    fn has_terminal(&self, terminal: &Terminal) -> bool {
        self.find_terminal(&terminal.address)
            .is_some_and(|(space, tab, _)| {
                terminal.state == "live"
                    && terminal.labels.get("herdr.space") == Some(&space.id)
                    && terminal.labels.get("herdr.tab") == Some(&tab.id)
            })
    }
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|_| "blocked:herdr_read_unavailable".into())
}

fn check_admission(admitted: &dyn Fn() -> bool) -> Result<(), String> {
    admitted()
        .then_some(())
        .ok_or_else(|| "blocked:input_retired".into())
}

fn draft_keys(text: &str) -> Result<Vec<String>, String> {
    if text.is_empty() || text.len() > 256 {
        return Err("blocked:herdr_draft_unsupported".into());
    }
    text.chars()
        .map(|ch| match ch {
            'A'..='Z' => Ok(format!("shift+{}", ch.to_ascii_lowercase())),
            'a'..='z' | '0'..='9' | '.' | ',' | '-' | '\'' => Ok(ch.to_string()),
            ' ' => Ok("space".into()),
            _ => Err("blocked:herdr_draft_unsupported".into()),
        })
        .collect()
}

impl HerdrControls {
    pub(crate) fn stop_target() -> Option<String> {
        let connection = Connection::local().ok()?;
        let window = connection.window().ok()?;
        if window.has_input_overlay() {
            return None;
        }
        let layout = connection.layout().ok()?;
        let terminal_id = layout.focused_agent(&window)?;
        let identity = connection.core_status().ok()?;
        let terminal: Terminal = parse(
            connection
                .core("terminal.get", json!({"terminal": terminal_id}), false)
                .ok()?,
        )
        .ok()?;
        if terminal.address != terminal_id
            || !layout.has_terminal(&terminal)
            || terminal.status.as_ref()?.state != "working"
        {
            return None;
        }
        serde_json::to_string(&StopTarget {
            core_id: identity.core.id,
            terminal: terminal.observation()?,
        })
        .ok()
    }

    pub(crate) fn forget_draft(&mut self) {
        self.pending_draft = None;
    }

    fn observe_core(&mut self, status: CoreStatus) {
        if self.core_id != status.core.id {
            *self = Self {
                core_id: status.core.id,
                ..Self::default()
            };
        }
    }

    fn visit_navigation(&mut self, layout: &Layout, previous: Option<&Window>, current: &Window) {
        if let Some(destination) = layout.focused_agent(current) {
            if let Some(origin) = previous.and_then(|window| layout.focused_agent(window)) {
                if origin != destination {
                    self.history
                        .visit(NavigationPlace::session("herdr", origin));
                }
            }
            self.history
                .visit(NavigationPlace::session("herdr", destination));
        }
    }

    pub(crate) fn execute(
        &mut self,
        command: &str,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let connection = Connection::local()?;
        self.execute_on(&connection, command, admitted)
    }

    fn execute_on(
        &mut self,
        connection: &Connection,
        command: &str,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        check_admission(admitted)?;
        if command.starts_with("prompt:") {
            self.forget_draft();
        }
        match command {
            "approve-reserved" | "deny-reserved" => {
                return Err("blocked:herdr_permission_unavailable".into())
            }
            "dictation-reserved" => return Err("blocked:bound_dictation_unavailable".into()),
            "space-prev" | "space-next" | "tab-prev" | "tab-next" => {
                let route = command.replace('-', ".");
                let previous = connection.window().ok();
                self.forget_draft();
                connection.call(&route, Value::Null, admitted)?;
                if let (Ok(current), Ok(layout), Ok(status)) = (
                    connection.window(),
                    connection.layout(),
                    connection.core_status(),
                ) {
                    self.observe_core(status);
                    self.visit_navigation(&layout, previous.as_ref(), &current);
                }
                return Ok(());
            }
            "new-agent" => {
                self.forget_draft();
                return connection
                    .call("mod.open", json!({"name": "new-menu"}), admitted)
                    .map(|_| ());
            }
            _ => {}
        }
        let window = connection.window()?;
        let layout = connection.layout()?;
        let current = layout.focused_terminal(&window);
        if matches!(command, "scroll-up" | "scroll-down" | "scroll-to-bottom") {
            let terminal = current.ok_or("blocked:herdr_terminal_unavailable")?;
            let args = if command == "scroll-to-bottom" {
                json!({"terminal": terminal, "to": "bottom"})
            } else {
                json!({"terminal": terminal, "lines": if command == "scroll-up" { -3 } else { 3 }})
            };
            return connection
                .call("terminal.scroll", args, admitted)
                .map(|_| ());
        }
        self.observe_core(connection.core_status()?);
        let list: TerminalList = parse(connection.core("terminal.list", json!({}), false)?)?;
        let live: Vec<_> = list
            .terminals
            .iter()
            .filter(|term| layout.has_terminal(term))
            .collect();
        self.seen
            .retain(|id, _| live.iter().any(|term| term.address == *id));
        if let Some(focused) = live
            .iter()
            .find(|term| Some(term.address.as_str()) == current)
        {
            if focused
                .status
                .as_ref()
                .is_some_and(|status| status.state == "done")
            {
                if let Some(done_at) = focused.status_ms {
                    self.seen.insert(focused.address.clone(), done_at);
                }
            }
        }
        match command {
            "history-back" | "history-forward" => {
                let mut history = self.history.clone();
                let available = |place: &NavigationPlace| {
                    matches!(place, NavigationPlace::Session { session, .. }
                        if live.iter().any(|term| term.address == *session))
                };
                let next = if command == "history-back" {
                    history.back(available)
                } else {
                    history.forward(available)
                };
                let Some(NavigationPlace::Session { session, .. }) = next else {
                    return Err("blocked:herdr_history_empty".into());
                };
                self.forget_draft();
                connection.focus(&layout, &session, admitted)?;
                self.history = history;
                return Ok(());
            }
            "next-attention" => {
                let mut queued: Vec<_> = live
                    .iter()
                    .filter(|term| term.parent.is_none())
                    .filter_map(|term| {
                        let status = term.status.as_ref()?;
                        let at = term.status_ms?;
                        let waiting = matches!(status.state.as_str(), "blocked" | "error")
                            || (status.state == "done"
                                && current != Some(term.address.as_str())
                                && self.seen.get(&term.address).is_none_or(|seen| *seen < at));
                        waiting.then_some((term.address.as_str(), at))
                    })
                    .collect();
                queued.sort_by_key(|(id, at)| (*at, *id));
                self.visited
                    .retain(|(id, at)| queued.contains(&(id.as_str(), *at)));
                let (id, at) = queued
                    .iter()
                    .copied()
                    .find(|(id, at)| !self.visited.contains(&(id.to_string(), *at)))
                    .or_else(|| queued.first().copied())
                    .ok_or("blocked:herdr_attention_empty")?;
                self.forget_draft();
                connection.focus(&layout, id, admitted)?;
                if self.visited.contains(&(id.to_string(), at)) {
                    self.visited.clear();
                }
                self.visited.insert((id.to_string(), at));
                self.seen.insert(id.to_owned(), at);
                if let Some(previous) = layout.focused_agent(&window) {
                    self.history
                        .visit(NavigationPlace::session("herdr", previous));
                }
                self.history.visit(NavigationPlace::session("herdr", id));
                return Ok(());
            }
            _ => {}
        }
        if window.has_input_overlay() {
            return Err("blocked:herdr_input_unavailable".into());
        }
        let terminal = live
            .iter()
            .copied()
            .find(|term| Some(term.address.as_str()) == current)
            .ok_or("blocked:herdr_terminal_unavailable")?;
        let status = terminal
            .status
            .as_ref()
            .filter(|s| s.app.as_deref().is_some_and(|app| !app.is_empty()))
            .ok_or("blocked:herdr_input_unavailable")?;
        let observed = terminal
            .observation()
            .ok_or("blocked:herdr_input_unavailable")?;
        let latest = connection.window()?;
        if latest.has_input_overlay()
            || latest.focused_pane != window.focused_pane
            || latest.space != window.space
            || latest.tab != window.tab
            || latest.agent.as_deref() != Some(&terminal.address)
        {
            return Err("blocked:herdr_focus_changed".into());
        }
        if let Some(encoded) = command.strip_prefix("stop:") {
            let target: StopTarget =
                serde_json::from_str(encoded).map_err(|_| "blocked:herdr_terminal_changed")?;
            if target.core_id != self.core_id
                || target.terminal != observed
                || status.state != "working"
            {
                return Err("blocked:herdr_terminal_changed".into());
            }
            connection.require_current(terminal)?;
            check_admission(admitted)?;
            let result = connection.core(
                "terminal.interrupt",
                json!({"terminal": terminal.address, "timeout": 1}),
                true,
            )?;
            return match result["outcome"].as_str() {
                Some("stopped" | "exited") => Ok(()),
                _ => Err("unconfirmed:herdr_stop_unconfirmed".into()),
            };
        }
        if status.state != "idle" {
            return Err("blocked:herdr_input_unavailable".into());
        }
        if let Some(text) = command.strip_prefix("prompt:") {
            connection.keys(terminal, draft_keys(text)?, admitted)?;
            self.pending_draft = Some(observed);
            return Ok(());
        }
        if command == "submit" && self.pending_draft.take().as_ref() == Some(&observed) {
            let key = terminal.submit.as_deref().unwrap_or("enter");
            if !matches!(key, "enter" | "ctrl+enter" | "alt+enter") {
                return Err("blocked:herdr_submit_unavailable".into());
            }
            return connection.keys(terminal, vec![key.to_owned()], admitted);
        }
        Err("blocked:herdr_input_unavailable".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires two isolated Herdr terminals running the input fixture"]
    fn manual_herdr_two_terminals() {
        let fixture = PathBuf::from(std::env::var_os("MI_HERDR_FIXTURE").unwrap());
        let mut controls = HerdrControls::default();
        let act = |controls: &mut HerdrControls, command: &str| {
            controls
                .execute(command, &|| true)
                .unwrap_or_else(|error| panic!("{command}: {error}"));
        };
        act(&mut controls, "next-attention");
        act(&mut controls, "next-attention");
        act(&mut controls, "history-back");
        std::fs::write(fixture.join("idle"), b"").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        act(&mut controls, "scroll-to-bottom");
        act(&mut controls, "prompt:Test a.");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(std::fs::read(fixture.join("A")).unwrap(), b"Test a.");
        assert!(std::fs::read(fixture.join("B")).unwrap().is_empty());
        act(&mut controls, "submit");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(std::fs::read(fixture.join("A")).unwrap(), b"Test a.\r");
        assert!(std::fs::read(fixture.join("B")).unwrap().is_empty());
        assert!(controls.execute("submit", &|| true).is_err());
        act(&mut controls, "history-forward");
        act(&mut controls, "prompt:Review b.");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(std::fs::read(fixture.join("B")).unwrap(), b"Review b.");
        assert_eq!(std::fs::read(fixture.join("A")).unwrap(), b"Test a.\r");
        let connection = Connection::local().unwrap();
        let focused = || connection.window().unwrap().agent.unwrap();
        let second = focused();
        act(&mut controls, "tab-prev");
        let first = focused();
        assert_ne!(first, second);
        act(&mut controls, "history-back");
        assert_eq!(focused(), second);
        act(&mut controls, "history-forward");
        assert_eq!(focused(), first);
        println!(
            "Herdr attention, Tab and history navigation, scroll, isolated drafts and single submit passed"
        );
    }

    #[test]
    fn drafts_encode_only_literal_keys_without_a_submit() {
        assert_eq!(
            draft_keys("Test a.").unwrap(),
            ["shift+t", "e", "s", "t", "space", "a", "."]
        );
        assert_eq!(draft_keys("what's left").unwrap()[4], "'");
        for unsafe_text in ["Test\n", "Test\t", "Test\r", "Test\x1b"] {
            assert_eq!(
                draft_keys(unsafe_text).unwrap_err(),
                "blocked:herdr_draft_unsupported"
            );
        }
    }

    #[test]
    fn core_terminal_must_match_the_local_window_binding() {
        let layout: Layout = parse(json!({"spaces": [
            {"id": "local", "machine": null, "tabs": [{"id": "tab", "terminals": [{"terminal": "t1", "pane": "pane"}]}]},
            {"id": "remote", "machine": "remote", "tabs": [{"id": "tab", "terminals": [{"terminal": "t1", "pane": "other"}]}]}
        ]})).unwrap();
        let mut terminal: Terminal = parse(json!({
            "address": "t1", "created_ms": 1, "state": "live", "labels": {"herdr.space": "remote", "herdr.tab": "tab"}
        })).unwrap();
        assert!(!layout.has_terminal(&terminal));
        terminal.labels.insert("herdr.space".into(), "local".into());
        assert!(layout.has_terminal(&terminal));
        terminal.state = "finished".into();
        assert!(!layout.has_terminal(&terminal));
    }
}
