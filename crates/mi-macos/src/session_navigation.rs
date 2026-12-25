use std::path::{Path, PathBuf};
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

pub fn antigravity_process_id() -> Option<i32> {
    #[cfg(target_os = "macos")]
    {
        crate::executor::find_pid_for_bundle_id("com.google.antigravity")
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub fn frontmost_selected_antigravity_conversation_for_ports(
    pid: i32,
    ports: AntigravityUiPorts,
) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        crate::native_ax::frontmost_selected_antigravity_conversation_for_ports(pid, ports)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pid, ports);
        None
    }
}

pub fn frontmost_selected_antigravity_conversation(pid: i32, port: u16) -> Option<String> {
    frontmost_selected_antigravity_conversation_for_ports(pid, AntigravityUiPorts::single(port))
}

pub fn observe_antigravity_sidebar_conversations_for_ports(
    pid: i32,
    ports: AntigravityUiPorts,
) -> Result<Vec<SidebarConversationObservation>, String> {
    #[cfg(target_os = "macos")]
    {
        crate::native_ax::observe_antigravity_sidebar_conversations_for_ports(pid, ports)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pid, ports);
        Err("blocked:macos_required".into())
    }
}

pub fn observe_antigravity_sidebar_conversations(
    pid: i32,
    port: u16,
) -> Result<Vec<SidebarConversationObservation>, String> {
    observe_antigravity_sidebar_conversations_for_ports(pid, AntigravityUiPorts::single(port))
}

pub fn navigate_antigravity_session_for_ports(
    pid: i32,
    ports: AntigravityUiPorts,
    conversation: &str,
    workspace_path: &str,
    project_id: Option<&str>,
    validate_lease: impl FnMut() -> Result<(), String>,
    is_current: impl Fn() -> bool,
) -> Result<(), String> {
    navigate_session_for_ports(
        &mut crate::native_ax::NativeSessionNavigation::new_for_ports(
            ports,
            workspace_path,
            project_id,
        ),
        pid,
        ports,
        conversation,
        validate_lease,
        is_current,
    )
}

pub fn navigate_antigravity_session(
    pid: i32,
    port: u16,
    conversation: &str,
    workspace_path: &str,
    project_id: Option<&str>,
    validate_lease: impl FnMut() -> Result<(), String>,
    is_current: impl Fn() -> bool,
) -> Result<(), String> {
    navigate_antigravity_session_for_ports(
        pid,
        AntigravityUiPorts::single(port),
        conversation,
        workspace_path,
        project_id,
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

pub fn codex_process_id() -> Option<i32> {
    #[cfg(target_os = "macos")]
    {
        crate::executor::find_pid_for_bundle_id("com.openai.codex")
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub fn observe_codex_threads_live(
    limit: usize,
) -> Result<Vec<crate::codex_sessions::CodexThreadObservation>, String> {
    let codex_home =
        default_codex_home().ok_or_else(|| "blocked:codex_home_unavailable".to_string())?;
    crate::codex_sessions::observe_codex_threads(&codex_home, limit)
}

#[cfg(target_os = "macos")]
fn open_codex_deeplink(deeplink: &str) -> Result<(), String> {
    let status = std::process::Command::new("/usr/bin/open")
        .args(["-b", "com.openai.codex", deeplink])
        .status()
        .map_err(|error| format!("blocked:codex_open_failed:{error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("blocked:codex_open_exited:{status}"))
    }
}

fn is_fatal_codex_ax_error(error: &str) -> bool {
    matches!(
        error,
        "blocked:accessibility_untrusted" | "blocked:macos_required"
    )
}

struct CodexNavigationTarget<'a> {
    codex_home: &'a Path,
    thread_id: &'a str,
    host_id: &'a str,
    timeout: Duration,
    poll_interval: Duration,
}

fn navigate_codex_session_with(
    target: CodexNavigationTarget<'_>,
    mut validate_lease: impl FnMut() -> Result<(), String>,
    is_current: impl Fn() -> bool,
    mut open_deeplink: impl FnMut(&str) -> Result<(), String>,
    mut observe_window: impl FnMut() -> Result<crate::codex_sessions::CodexWindowSnapshot, String>,
) -> Result<(), String> {
    let CodexNavigationTarget {
        codex_home,
        thread_id,
        host_id,
        timeout,
        poll_interval,
    } = target;
    validate_lease()?;
    if !is_current() {
        return Err("blocked:session_navigation_retired".into());
    }
    let fingerprint =
        crate::codex_sessions::read_codex_thread_fingerprint(codex_home, thread_id, host_id)?;
    let deeplink = crate::codex_sessions::build_codex_thread_deeplink(thread_id, host_id)?;
    validate_lease()?;
    if !is_current() {
        return Err("blocked:session_navigation_retired".into());
    }
    open_deeplink(&deeplink)?;

    let deadline = Instant::now() + timeout;
    let mut backoff = poll_interval.min(Duration::from_millis(10));
    loop {
        if !is_current() {
            return Err("blocked:session_navigation_retired".into());
        }
        let last_error = match observe_window() {
            Ok(snapshot) => {
                match crate::codex_sessions::verify_codex_window_readback(&fingerprint, &snapshot) {
                    Ok(()) => {
                        validate_lease()?;
                        if !is_current() {
                            return Err("blocked:session_navigation_retired".into());
                        }
                        match observe_window() {
                            Ok(final_snapshot) => {
                                match crate::codex_sessions::verify_codex_window_readback(
                                    &fingerprint,
                                    &final_snapshot,
                                ) {
                                    Ok(()) => {
                                        if !is_current() {
                                            return Err("blocked:session_navigation_retired".into());
                                        }
                                        return Ok(());
                                    }
                                    Err(error) => error,
                                }
                            }
                            Err(error) => {
                                if is_fatal_codex_ax_error(&error) {
                                    return Err(error);
                                }
                                format!("unconfirmed:codex_final_readback:{error}")
                            }
                        }
                    }
                    Err(error) => error,
                }
            }
            Err(error) => {
                if is_fatal_codex_ax_error(&error) {
                    return Err(error);
                }
                error
            }
        };
        let now = Instant::now();
        if now >= deadline {
            return Err(last_error);
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(backoff));
        backoff = backoff.saturating_mul(2).min(poll_interval);
    }
}

pub fn navigate_codex_session(
    codex_home: &Path,
    thread_id: &str,
    host_id: &str,
    validate_lease: impl FnMut() -> Result<(), String>,
    is_current: impl Fn() -> bool,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        navigate_codex_session_with(
            CodexNavigationTarget {
                codex_home,
                thread_id,
                host_id,
                timeout: Duration::from_secs(4),
                poll_interval: Duration::from_millis(100),
            },
            validate_lease,
            is_current,
            open_codex_deeplink,
            crate::native_ax::observe_codex_window_state,
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (codex_home, thread_id, host_id, validate_lease, is_current);
        Err("blocked:macos_required".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake {
        readback: SessionNavigationWindow,
        presses: usize,
        reject: bool,
        selection_changed: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    }
    impl SessionNavigationProvider for Fake {
        fn capture(&mut self, _: i32) -> Result<SessionNavigationWindow, String> {
            Ok(self.readback.clone())
        }
        fn read(&mut self, _: &SessionNavigationWindow) -> Result<SessionNavigationWindow, String> {
            let mut readback = self.readback.clone();
            if self
                .selection_changed
                .as_ref()
                .is_some_and(|changed| changed.load(std::sync::atomic::Ordering::Acquire))
            {
                readback.selected_urls = vec!["https://127.0.0.1:4321/c/other".into()];
            }
            Ok(readback)
        }
        fn select_conversation(
            &mut self,
            _: &SessionNavigationWindow,
            _: &str,
            validate_lease: &mut dyn FnMut() -> Result<(), String>,
            is_current: &dyn Fn() -> bool,
        ) -> Result<(), String> {
            validate_lease()?;
            if !is_current() {
                return Err("retired".into());
            }
            self.presses += 1;
            if self.reject {
                Err("blocked:rejected".into())
            } else {
                Ok(())
            }
        }
    }
    fn fake() -> Fake {
        let url = "https://127.0.0.1:4321/c/target".to_string();
        Fake {
            readback: SessionNavigationWindow {
                pid: 12,
                window: 1,
                selected_urls: vec![url],
            },
            presses: 0,
            reject: false,
            selection_changed: None,
        }
    }
    #[test]
    fn selection_and_same_window_url_readback_are_required() {
        let mut p = fake();
        navigate_session(&mut p, 12, 4321, "target", || Ok(()), || true).unwrap();
        assert_eq!(p.presses, 1);
        let mut p = fake();
        p.reject = true;
        assert!(navigate_session(&mut p, 12, 4321, "target", || Ok(()), || true).is_err());
        let mut p = fake();
        p.readback.selected_urls.clear();
        assert!(
            navigate_session(&mut p, 12, 4321, "target", || Ok(()), || true)
                .unwrap_err()
                .contains("readback")
        );
        let mut p = fake();
        let mut checks = 0;
        assert!(navigate_session(
            &mut p,
            12,
            4321,
            "target",
            || {
                checks += 1;
                if checks == 3 {
                    Err("replaced".into())
                } else {
                    Ok(())
                }
            },
            || true
        )
        .is_err());
    }
    #[test]
    fn selection_ignores_background_documents_but_rejects_multiple_app_documents() {
        let mut p = fake();
        p.readback
            .selected_urls
            .insert(0, "data:text/html,background".into());
        navigate_session(&mut p, 12, 4321, "target", || Ok(()), || true).unwrap();
        let mut p = fake();
        p.readback
            .selected_urls
            .push(p.readback.selected_urls[0].clone());
        assert!(navigate_session(&mut p, 12, 4321, "target", || Ok(()), || true).is_err());
        let mut p = fake();
        assert!(navigate_session(&mut p, 12, 4321, "target", || Ok(()), || false).is_err());
        assert_eq!(p.presses, 0);
    }

    #[test]
    fn selection_change_during_catalog_validation_cannot_confirm_the_prior_session() {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        };
        let changed = Arc::new(AtomicBool::new(false));
        let mut p = fake();
        p.selection_changed = Some(changed.clone());
        let mut checks = 0;
        let result = navigate_session(
            &mut p,
            12,
            4321,
            "target",
            || {
                checks += 1;
                if checks == 3 {
                    changed.store(true, Ordering::Release);
                }
                Ok(())
            },
            || true,
        );
        assert_eq!(
            result.unwrap_err(),
            "unconfirmed:session_selection_changed_during_validation"
        );
        assert_eq!(p.presses, 1);
    }

    #[test]
    fn urls_cannot_match_another_origin_or_conversation_prefix() {
        for url in [
            "https://evil.test/c/a",
            "https://127.0.0.1:45/c/ab",
            "https://127.0.0.1:0/c/a",
        ] {
            let mut p = fake();
            p.readback.selected_urls = vec![url.into()];
            assert_ne!(selected_conversation(&p.readback, 45).as_deref(), Ok("a"));
        }
        let mut p = fake();
        p.readback.selected_urls = vec!["https://127.0.0.1:45/c/a?project=workspace".into()];
        assert_eq!(selected_conversation(&p.readback, 45).as_deref(), Ok("a"));
    }

    #[test]
    fn loopback_http_and_https_urls_parse_strictly_and_reject_non_loopback() {
        for (url, expected_path, expected_cid, expected_proj) in [
            (
                "http://127.0.0.1:61890/c/conv-http?project=proj-a#turn-1",
                "c/conv-http?project=proj-a#turn-1",
                Some("conv-http"),
                true,
            ),
            (
                "https://127.0.0.1:61890/c/conv-https?project=proj-a",
                "c/conv-https?project=proj-a",
                Some("conv-https"),
                true,
            ),
            (
                "http://localhost:61890/c/conv-local?project=proj-a",
                "c/conv-local?project=proj-a",
                Some("conv-local"),
                true,
            ),
            (
                "https://localhost:61890/?project=proj-a",
                "?project=proj-a",
                None,
                true,
            ),
        ] {
            assert_eq!(app_document_path(url, 61890), Some(expected_path), "{url}");
            assert_eq!(conversation_id_from_url(url, 61890), expected_cid, "{url}");
            assert_eq!(
                url_matches_project(url, 61890, "proj-a"),
                expected_proj,
                "{url}"
            );
        }

        for rejected in [
            "http://example.com/c/a?project=proj-a",
            "https://evil.com/c/a?project=proj-a",
            "http://127.0.0.1.evil.com:61890/c/a?project=proj-a",
            "https://localhost.evil.com:61890/c/a?project=proj-a",
            "http://127.0.0.1:61890@evil.com/c/a?project=proj-a",
            "http://user@127.0.0.1:61890/c/a?project=proj-a",
            "http://127.0.0.1:+61890/c/a?project=proj-a",
            "http://127.0.0.1:061890/c/a?project=proj-a",
            "http://127.0.0.1:0/c/a?project=proj-a",
            "http://127.0.0.1:70000/c/a?project=proj-a",
            "http://127.0.0.1/c/a?project=proj-a",
            "http://127.0.0.1:9999/c/a?project=proj-a",
            "file:///c/a?project=proj-a",
            "data:text/html,http://127.0.0.1:61890/c/a",
            "ws://127.0.0.1:61890/c/a",
            "javascript://127.0.0.1:61890/c/a",
        ] {
            assert_eq!(app_document_path(rejected, 61890), None, "{rejected}");
            assert_eq!(
                conversation_id_from_url(rejected, 61890),
                None,
                "{rejected}"
            );
            assert!(
                !url_matches_project(rejected, 61890, "proj-a"),
                "{rejected}"
            );
        }

        let dual = AntigravityUiPorts::new(61890, 61889);
        assert_eq!(
            conversation_id_from_url_for_ports("http://127.0.0.1:61890/c/http-cid", dual),
            Some("http-cid")
        );
        assert_eq!(
            conversation_id_from_url_for_ports("https://127.0.0.1:61889/c/https-cid", dual),
            Some("https-cid")
        );
        assert_eq!(
            conversation_id_from_url_for_ports("http://127.0.0.1:61889/c/cross-scheme", dual),
            None
        );
        assert_eq!(
            conversation_id_from_url_for_ports("https://127.0.0.1:61890/c/cross-scheme", dual),
            None
        );

        let http_only = AntigravityUiPorts::new(61890, 0);
        assert_eq!(
            conversation_id_from_url_for_ports("http://127.0.0.1:61890/c/http-only", http_only),
            Some("http-only")
        );
        assert_eq!(
            conversation_id_from_url_for_ports("https://127.0.0.1:61890/c/http-only", http_only),
            None
        );
        assert_eq!(
            conversation_id_from_url_for_ports("https://127.0.0.1:0/c/zero", http_only),
            None
        );

        let mut p = fake();
        p.readback.selected_urls = vec![
            "data:text/html,background".into(),
            "http://127.0.0.1:61890/c/target?project=proj-a".into(),
        ];
        navigate_session_for_ports(&mut p, 12, dual, "target", || Ok(()), || true).unwrap();
        assert_eq!(p.presses, 1);
    }

    #[test]
    fn codex_navigation_polls_until_verified_and_respects_lease_and_retirement() {
        use crate::codex_sessions::{test_support, CodexWindowSnapshot};
        let dir = tempfile::TempDir::new().unwrap();
        test_support::create_codex_fixture(dir.path());

        let mut opened = Vec::new();
        let mut polls = 0usize;
        navigate_codex_session_with(
            CodexNavigationTarget {
                codex_home: dir.path(),
                thread_id: test_support::UUID_A,
                host_id: "local",
                timeout: Duration::from_millis(200),
                poll_interval: Duration::from_millis(1),
            },
            || Ok(()),
            || true,
            |url| {
                opened.push(url.to_owned());
                Ok(())
            },
            || {
                polls += 1;
                if polls == 1 {
                    Ok(CodexWindowSnapshot {
                        window_title: "ChatGPT".into(),
                        toolbar_project: None,
                        active_sidebar_texts: vec![],
                        main_pane_texts: vec![],
                        web_area_urls: vec![],
                        has_resume_error: false,
                    })
                } else {
                    Ok(CodexWindowSnapshot {
                        window_title: "Same Title".into(),
                        toolbar_project: Some("micro-input".into()),
                        active_sidebar_texts: vec!["Same Title".into()],
                        main_pane_texts: vec!["Alpha unique reply from thread A".into()],
                        web_area_urls: vec![],
                        has_resume_error: false,
                    })
                }
            },
        )
        .unwrap();
        assert_eq!(
            opened,
            vec![format!("codex://threads/{}", test_support::UUID_A)]
        );
        assert_eq!(polls, 3);

        let mut opened_on_stale = false;
        let err = navigate_codex_session_with(
            CodexNavigationTarget {
                codex_home: dir.path(),
                thread_id: test_support::UUID_A,
                host_id: "local",
                timeout: Duration::from_millis(50),
                poll_interval: Duration::from_millis(1),
            },
            || Err("blocked:session_input_retired".into()),
            || true,
            |_| {
                opened_on_stale = true;
                Ok(())
            },
            || unreachable!("should not poll when lease fails"),
        )
        .unwrap_err();
        assert_eq!(err, "blocked:session_input_retired");
        assert!(!opened_on_stale);

        let err_sibling = navigate_codex_session_with(
            CodexNavigationTarget {
                codex_home: dir.path(),
                thread_id: test_support::UUID_A,
                host_id: "local",
                timeout: Duration::from_millis(20),
                poll_interval: Duration::from_millis(1),
            },
            || Ok(()),
            || true,
            |_| Ok(()),
            || {
                Ok(CodexWindowSnapshot {
                    window_title: "Same Title".into(),
                    toolbar_project: Some("micro-input".into()),
                    active_sidebar_texts: vec![],
                    main_pane_texts: vec!["Beta conflicting sibling reply".into()],
                    web_area_urls: vec![],
                    has_resume_error: false,
                })
            },
        )
        .unwrap_err();
        assert!(err_sibling.contains("codex_conflicting_sibling_detected"));
    }

    #[test]
    fn codex_navigation_retries_transient_second_readback_failure_before_deadline() {
        use crate::codex_sessions::{test_support, CodexWindowSnapshot};
        let dir = tempfile::TempDir::new().unwrap();
        test_support::create_codex_fixture(dir.path());

        let good = || CodexWindowSnapshot {
            window_title: "Same Title".into(),
            toolbar_project: Some("micro-input".into()),
            active_sidebar_texts: vec!["Same Title".into()],
            main_pane_texts: vec!["Alpha unique reply from thread A".into()],
            web_area_urls: vec![],
            has_resume_error: false,
        };
        let mut polls = 0usize;
        navigate_codex_session_with(
            CodexNavigationTarget {
                codex_home: dir.path(),
                thread_id: test_support::UUID_A,
                host_id: "local",
                timeout: Duration::from_millis(200),
                poll_interval: Duration::from_millis(1),
            },
            || Ok(()),
            || true,
            |_| Ok(()),
            || {
                polls += 1;
                if polls == 2 {
                    Err("blocked:ax_snapshot_timeout".into())
                } else {
                    Ok(good())
                }
            },
        )
        .unwrap();
        assert_eq!(polls, 4);
    }
}
