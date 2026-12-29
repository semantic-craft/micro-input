use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarRowVisualState {
    InProgress,
    UnreadIdle,
    ReadIdle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarConversationObservation {
    pub conversation_id: String,
    pub title: String,
    pub state: SidebarRowVisualState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionNavigationWindow {
    pub pid: i32,
    pub window: u64,
    pub selected_urls: Vec<String>,
}

pub trait SessionNavigationProvider {
    fn capture(&mut self, pid: i32) -> Result<SessionNavigationWindow, String>;
    fn read(&mut self, target: &SessionNavigationWindow)
        -> Result<SessionNavigationWindow, String>;
    fn select_conversation(
        &mut self,
        target: &SessionNavigationWindow,
        conversation: &str,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoopbackHttpScheme {
    Http,
    Https,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ParsedLoopbackHttpUrl<'a> {
    pub(crate) scheme: LoopbackHttpScheme,
    pub(crate) port: u16,
    pub(crate) path: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AntigravityUiPorts {
    pub http_port: u16,
    pub https_port: u16,
}

impl AntigravityUiPorts {
    pub const fn single(port: u16) -> Self {
        Self {
            http_port: port,
            https_port: port,
        }
    }

    pub const fn new(http_port: u16, https_port: u16) -> Self {
        Self {
            http_port,
            https_port,
        }
    }

    pub(crate) const fn any_nonzero(self) -> bool {
        self.http_port != 0 || self.https_port != 0
    }

    pub(crate) const fn matches(self, scheme: LoopbackHttpScheme, port: u16) -> bool {
        if port == 0 {
            return false;
        }
        match scheme {
            LoopbackHttpScheme::Http => self.http_port == port,
            LoopbackHttpScheme::Https => self.https_port == port,
        }
    }
}

pub(crate) fn parse_antigravity_loopback_url(url: &str) -> Option<ParsedLoopbackHttpUrl<'_>> {
    let trimmed = url.trim();
    let (scheme, rest) = if let Some(rest) = trimmed.strip_prefix("https://") {
        (LoopbackHttpScheme::Https, rest)
    } else {
        (LoopbackHttpScheme::Http, trimmed.strip_prefix("http://")?)
    };
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(idx) if rest.as_bytes()[idx] == b'/' => (&rest[..idx], Some(&rest[idx + 1..])),
        Some(idx) => (&rest[..idx], None),
        None => (rest, None),
    };
    let port_str = authority
        .strip_prefix("127.0.0.1:")
        .or_else(|| authority.strip_prefix("localhost:"))?;
    if port_str.is_empty()
        || port_str.starts_with('0')
        || !port_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let port = port_str.parse::<u16>().ok()?;
    Some(ParsedLoopbackHttpUrl { scheme, port, path })
}

pub(crate) fn app_document_path_for_ports(
    url: &str,
    expected_ports: AntigravityUiPorts,
) -> Option<&str> {
    let parsed = parse_antigravity_loopback_url(url)?;
    let path = parsed.path?;
    expected_ports
        .matches(parsed.scheme, parsed.port)
        .then_some(path)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn app_document_path(url: &str, expected_port: u16) -> Option<&str> {
    app_document_path_for_ports(url, AntigravityUiPorts::single(expected_port))
}

pub(crate) fn conversation_id_from_url_for_ports(
    url: &str,
    expected_ports: AntigravityUiPorts,
) -> Option<&str> {
    let path = app_document_path_for_ports(url, expected_ports)?;
    path.split(['?', '#'])
        .next()
        .and_then(|path| path.strip_prefix("c/"))
        .filter(|id| !id.is_empty() && !id.contains('/'))
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn conversation_id_from_url(url: &str, expected_port: u16) -> Option<&str> {
    conversation_id_from_url_for_ports(url, AntigravityUiPorts::single(expected_port))
}

fn percent_decode(raw: &str) -> Option<String> {
    let mut out = Vec::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else if bytes[index] == b'+' {
            out.push(b' ');
            index += 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub(crate) fn url_matches_project_for_ports(
    url: &str,
    expected_ports: AntigravityUiPorts,
    expected_project_id: &str,
) -> bool {
    if expected_project_id.is_empty() {
        return false;
    }
    let Some(path_and_query) = app_document_path_for_ports(url, expected_ports) else {
        return false;
    };
    let before_fragment = path_and_query.split('#').next().unwrap_or_default();
    let Some((_, query)) = before_fragment.split_once('?') else {
        return false;
    };
    query.split('&').any(|pair| {
        let Some((key, value)) = pair.split_once('=') else {
            return false;
        };
        key == "project"
            && (value == expected_project_id
                || percent_decode(value).as_deref() == Some(expected_project_id))
    })
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn url_matches_project(
    url: &str,
    expected_port: u16,
    expected_project_id: &str,
) -> bool {
    url_matches_project_for_ports(
        url,
        AntigravityUiPorts::single(expected_port),
        expected_project_id,
    )
}

pub(crate) fn selected_conversation_for_ports(
    window: &SessionNavigationWindow,
    ports: AntigravityUiPorts,
) -> Result<String, String> {
    let documents: Vec<_> = window
        .selected_urls
        .iter()
        .filter_map(|url| app_document_path_for_ports(url, ports))
        .collect();
    if documents.len() != 1 {
        return Err("unconfirmed:session_document_ambiguous".into());
    }
    let id = documents[0]
        .split(['?', '#'])
        .next()
        .and_then(|path| path.strip_prefix("c/"))
        .filter(|id| !id.is_empty() && !id.contains('/'))
        .ok_or("unconfirmed:session_document_not_selected")?;
    Ok(id.to_string())
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn selected_conversation(
    window: &SessionNavigationWindow,
    port: u16,
) -> Result<String, String> {
    selected_conversation_for_ports(window, AntigravityUiPorts::single(port))
}

pub fn navigate_session_for_ports(
    provider: &mut impl SessionNavigationProvider,
    pid: i32,
    ports: AntigravityUiPorts,
    conversation: &str,
    mut validate_lease: impl FnMut() -> Result<(), String>,
    is_current: impl Fn() -> bool,
) -> Result<(), String> {
    validate_lease()?;
    let window = provider.capture(pid)?;
    if window.pid != pid {
        return Err("blocked:session_process_changed".into());
    }
    provider.select_conversation(&window, conversation, &mut validate_lease, &is_current)?;
    let deadline = Instant::now() + Duration::from_millis(1500);
    let mut backoff_ms = 5u64;
    loop {
        let readback = provider
            .read(&window)
            .map_err(|error| format!("unconfirmed:session_readback:{error}"))?;
        if readback.pid != window.pid || readback.window != window.window {
            return Err("unconfirmed:session_window_changed".into());
        }
        if selected_conversation_for_ports(&readback, ports).as_deref() == Ok(conversation) {
            validate_lease()?;
            let final_readback = provider
                .read(&window)
                .map_err(|error| format!("unconfirmed:session_final_readback:{error}"))?;
            if final_readback.pid != pid
                || final_readback.window != window.window
                || selected_conversation_for_ports(&final_readback, ports).as_deref()
                    != Ok(conversation)
            {
                return Err("unconfirmed:session_selection_changed_during_validation".into());
            }
            if !is_current() {
                return Err("blocked:session_navigation_retired".into());
            }
            return Ok(());
        }
        let now = Instant::now();
        if now >= deadline {
            return Err("unconfirmed:session_readback_mismatch".into());
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
        backoff_ms = (backoff_ms * 2).min(50);
    }
}

pub fn navigate_session(
    provider: &mut impl SessionNavigationProvider,
    pid: i32,
    port: u16,
    conversation: &str,
    validate_lease: impl FnMut() -> Result<(), String>,
    is_current: impl Fn() -> bool,
) -> Result<(), String> {
    navigate_session_for_ports(
        provider,
        pid,
        AntigravityUiPorts::single(port),
        conversation,
        validate_lease,
        is_current,
    )
}

pub fn default_codex_home() -> Option<PathBuf> {
    if let Some(codex_home) = std::env::var_os("CODEX_HOME") {
        if !codex_home.is_empty() {
            return Some(PathBuf::from(codex_home));
        }
    }
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join(".codex"))
}
