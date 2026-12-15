use std::{
    collections::BTreeMap,
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Output, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use mi_ipc::agent_protocol::agent_socket_path;
use mi_macos::{
    ensure_private_dir, verify_existing_private_dir, write_private_json, DocumentInstanceLock,
};
use mi_model::draft::Draft;
use mi_model::private_fs::{open_private_file, PrivateOpenMode};
use serde_json::{json, Value};

use crate::store::WorkbenchStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntheticScenario9 {
    HostExecution,
    DshNavigation,
    AntigravityStatus,
    ConfigWrite,
    LightingControl,
    DiagnosticExport,
    AgentGateway,
}

impl SyntheticScenario9 {
    pub const ALL: [Self; 7] = [
        Self::HostExecution,
        Self::DshNavigation,
        Self::AntigravityStatus,
        Self::ConfigWrite,
        Self::LightingControl,
        Self::DiagnosticExport,
        Self::AgentGateway,
    ];

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "host-execution" => Ok(Self::HostExecution),
            "dsh-navigation" => Ok(Self::DshNavigation),
            "antigravity-status" => Ok(Self::AntigravityStatus),
            "config-write" => Ok(Self::ConfigWrite),
            "lighting-control" => Ok(Self::LightingControl),
            "diagnostic-export" => Ok(Self::DiagnosticExport),
            "agent-gateway" => Ok(Self::AgentGateway),
            other => Err(format!("unknown synthetic scenario: {other}")),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::HostExecution => "host-execution",
            Self::DshNavigation => "dsh-navigation",
            Self::AntigravityStatus => "antigravity-status",
            Self::ConfigWrite => "config-write",
            Self::LightingControl => "lighting-control",
            Self::DiagnosticExport => "diagnostic-export",
            Self::AgentGateway => "agent-gateway",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QaLaunchEnv {
    pub document_dir: PathBuf,
    pub audit_log_path: Option<PathBuf>,
    pub run_dir: Option<PathBuf>,
    pub diagnostic_evidence_path: Option<PathBuf>,
    pub scenario: Option<SyntheticScenario9>,
}

fn non_empty_path(raw: Option<&str>) -> Option<PathBuf> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn anchor_path(path: &Path) -> Option<PathBuf> {
    if path.is_relative() {
        Some(env::current_dir().ok()?.join(path))
    } else {
        Some(path.to_path_buf())
    }
}

fn canonicalize_with_tail(path: &Path) -> PathBuf {
    resolve_with_tail(path, 0)
}

fn resolve_with_tail(path: &Path, depth: u8) -> PathBuf {
    let components: Vec<_> = path.components().collect();
    for split in (1..=components.len()).rev() {
        let prefix: PathBuf = components[..split].iter().collect();
        if let Ok(canon) = fs::canonicalize(&prefix) {
            let mut resolved = canon;
            for component in &components[split..] {
                resolved.push(component.as_os_str());
            }
            return normalize_lexical(&resolved);
        }
        if depth < 16
            && fs::symlink_metadata(&prefix)
                .map(|meta| meta.file_type().is_symlink())
                .unwrap_or(false)
        {
            if let Ok(target) = fs::read_link(&prefix) {
                let mut expanded = if target.is_absolute() {
                    target
                } else {
                    prefix.parent().unwrap_or(Path::new("/")).join(target)
                };
                for component in &components[split..] {
                    expanded.push(component.as_os_str());
                }
                return resolve_with_tail(&expanded, depth + 1);
            }
        }
    }
    normalize_lexical(path)
}

fn components_equal(a: std::path::Component<'_>, b: std::path::Component<'_>) -> bool {
    match (a, b) {
        (std::path::Component::Normal(sa), std::path::Component::Normal(sb)) => {
            #[cfg(target_os = "macos")]
            {
                sa.to_string_lossy().to_lowercase() == sb.to_string_lossy().to_lowercase()
            }
            #[cfg(not(target_os = "macos"))]
            {
                sa == sb
            }
        }
        _ => a == b,
    }
}

fn path_starts_with_components(candidate: &Path, base: &Path) -> bool {
    let mut cand_iter = candidate.components();
    for base_comp in base.components() {
        let Some(cand_comp) = cand_iter.next() else {
            return false;
        };
        if !components_equal(cand_comp, base_comp) {
            return false;
        }
    }
    true
}

fn is_inside_production_document_dir(path: &Path) -> bool {
    let Some(home) = env::var_os("HOME").filter(|h| !h.is_empty()) else {
        return false;
    };
    let prod_raw = PathBuf::from(home).join("Library/Application Support/MicroInput");
    let Some(prod_anchored) = anchor_path(&prod_raw) else {
        return false;
    };
    let Some(candidate_anchored) = anchor_path(path) else {
        return false;
    };
    let prod_lex = normalize_lexical(&prod_anchored);
    let candidate_lex = normalize_lexical(&candidate_anchored);
    let prod_canon = canonicalize_with_tail(&prod_anchored);
    let candidate_canon = canonicalize_with_tail(&candidate_anchored);
    let candidate_lex_canon = canonicalize_with_tail(&candidate_lex);
    path_starts_with_components(&candidate_lex, &prod_lex)
        || path_starts_with_components(&candidate_canon, &prod_canon)
        || path_starts_with_components(&candidate_canon, &prod_lex)
        || path_starts_with_components(&candidate_lex, &prod_canon)
        || path_starts_with_components(&candidate_lex_canon, &prod_canon)
        || path_starts_with_components(&candidate_lex_canon, &prod_lex)
}

impl QaLaunchEnv {
    pub fn from_env() -> Result<Self, String> {
        let doc_dir = env::var("MI_DOCUMENT_DIR").ok();
        let audit_log = env::var("MI_HOST_AUDIT_LOG").ok();
        let qa_run_dir = env::var("MI_QA_RUN_DIR").ok();
        let diagnostic_path = env::var("MI_DIAGNOSTIC_EVIDENCE_PATH").ok();
        let scenario = env::var("MI_SYNTHETIC_SCENARIO").ok();
        Self::from_pairs(
            doc_dir.as_deref(),
            audit_log.as_deref(),
            qa_run_dir.as_deref(),
            diagnostic_path.as_deref(),
            scenario.as_deref(),
        )
    }

    pub fn from_pairs(
        doc_dir: Option<&str>,
        audit_log: Option<&str>,
        qa_run_dir: Option<&str>,
        diagnostic_path: Option<&str>,
        scenario_raw: Option<&str>,
    ) -> Result<Self, String> {
        let scenario = match scenario_raw.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => Some(SyntheticScenario9::parse(raw)?),
            None => None,
        };
        let document_dir = match scenario {
            Some(_) => {
                let explicit = non_empty_path(doc_dir).ok_or_else(|| {
                    "synthetic QA scenario requires non-empty MI_DOCUMENT_DIR".to_string()
                })?;
                if is_inside_production_document_dir(&explicit) {
                    return Err(
                        "synthetic QA scenario cannot target production document directory"
                            .to_string(),
                    );
                }
                explicit
            }
            None => non_empty_path(doc_dir)
                .or_else(|| {
                    env::var_os("HOME").map(|home| {
                        PathBuf::from(home).join("Library/Application Support/MicroInput")
                    })
                })
                .unwrap_or_else(|| PathBuf::from(".micro-input")),
        };
        let audit_log_path = non_empty_path(audit_log);
        let run_dir = non_empty_path(qa_run_dir)
            .or_else(|| {
                audit_log_path
                    .as_deref()
                    .and_then(Path::parent)
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
            })
            .or_else(|| document_dir.parent().map(Path::to_path_buf));
        let diagnostic_evidence_path = non_empty_path(diagnostic_path).or_else(|| {
            run_dir
                .as_ref()
                .map(|d| d.join("evidence/diagnostic-report.json"))
        });
        if scenario.is_some() {
            if audit_log_path
                .as_deref()
                .is_some_and(is_inside_production_document_dir)
            {
                return Err(
                    "synthetic QA scenario cannot target production document directory via MI_HOST_AUDIT_LOG"
                        .to_string(),
                );
            }
            if run_dir
                .as_deref()
                .is_some_and(is_inside_production_document_dir)
            {
                return Err(
                    "synthetic QA scenario cannot target production document directory via MI_QA_RUN_DIR"
                        .to_string(),
                );
            }
            if diagnostic_evidence_path
                .as_deref()
                .is_some_and(is_inside_production_document_dir)
            {
                return Err(
                    "synthetic QA scenario cannot target production document directory via MI_DIAGNOSTIC_EVIDENCE_PATH"
                        .to_string(),
                );
            }
        }
        Ok(Self {
            document_dir,
            audit_log_path,
            run_dir,
            diagnostic_evidence_path,
            scenario,
        })
    }

    pub fn resolved_run_dir(&self) -> Result<PathBuf, String> {
        self.run_dir
            .clone()
            .ok_or_else(|| "missing QA run directory".to_string())
    }

    pub fn resolved_audit_log_path(&self) -> Result<PathBuf, String> {
        if let Some(path) = &self.audit_log_path {
            return Ok(path.clone());
        }
        Ok(self.resolved_run_dir()?.join("evidence/audit.jsonl"))
    }

    pub fn resolved_diagnostic_report_path(&self) -> Result<PathBuf, String> {
        if let Some(path) = &self.diagnostic_evidence_path {
            return Ok(path.clone());
        }
        Ok(self
            .resolved_run_dir()?
            .join("evidence/diagnostic-report.json"))
    }
}

pub fn run_synthetic_scenario(
    env: &QaLaunchEnv,
    scenario: SyntheticScenario9,
) -> Result<(), String> {
    match scenario {
        SyntheticScenario9::HostExecution => {
            let run_dir = env.resolved_run_dir()?;
            let summary = mi_macos::run_host_execution_scenario(&run_dir)?;
            if summary.status != "PASS" {
                return Err(format!(
                    "host-execution scenario returned status {}",
                    summary.status
                ));
            }
            Ok(())
        }
        SyntheticScenario9::DshNavigation => {
            let audit_path = env.resolved_audit_log_path()?;
            let report = mi_bridge::run_dsh_navigation_scenario(Some(&audit_path))?;
            if report.status != "PASS" {
                return Err(format!(
                    "dsh-navigation scenario returned status {}",
                    report.status
                ));
            }
            Ok(())
        }
        SyntheticScenario9::AntigravityStatus => {
            let audit_path = env.resolved_audit_log_path()?;
            let report = mi_bridge::run_antigravity_status_scenario(Some(&audit_path))?;
            if report.status != "PASS" {
                return Err(format!(
                    "antigravity-status scenario returned status {}",
                    report.status
                ));
            }
            Ok(())
        }
        SyntheticScenario9::ConfigWrite => {
            let run_dir = env.resolved_run_dir()?;
            let summary = mi_macos::run_config_write_scenario(&run_dir)?;
            let _ = fs::remove_dir_all(run_dir.join("workspace"));
            if summary.status != "PASS" {
                return Err(format!(
                    "config-write scenario returned status {}",
                    summary.status
                ));
            }
            Ok(())
        }
        SyntheticScenario9::LightingControl => {
            let run_dir = env.resolved_run_dir()?;
            let summary = mi_macos::run_lighting_control_scenario(&run_dir)?;
            let _ = fs::remove_dir_all(run_dir.join("workspace"));
            if summary.status != "PASS" {
                return Err(format!(
                    "lighting-control scenario returned status {}",
                    summary.status
                ));
            }
            Ok(())
        }
        SyntheticScenario9::DiagnosticExport => {
            let run_dir = env.resolved_run_dir()?;
            let report_path = env.resolved_diagnostic_report_path()?;
            let summary = mi_macos::run_diagnostic_export_scenario(&run_dir, &report_path)?;
            if summary.status != "PASS" {
                return Err(format!(
                    "diagnostic-export scenario returned status {}",
                    summary.status
                ));
            }
            Ok(())
        }
        SyntheticScenario9::AgentGateway => run_agent_gateway_scenario(env),
    }
}

const MAX_SHORT_SOCKET_PATH_BYTES: usize = 85;
const MAX_MCP_TOOLS_LIST_BYTES: usize = 6144;
const MI_CHILD_TIMEOUT: Duration = Duration::from_secs(10);
static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct PrivateTempDir {
    path: PathBuf,
}

impl PrivateTempDir {
    fn create(prefix: &str, max_socket_bytes: Option<usize>) -> Result<Self, String> {
        let pid = std::process::id();
        let mut roots = vec![env::temp_dir()];
        let fallback_tmp = PathBuf::from("/tmp");
        if roots[0] != fallback_tmp {
            roots.push(fallback_tmp);
        }

        for _ in 0..64 {
            let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let name = if seq == 0 {
                format!("{prefix}-{pid}")
            } else {
                format!("{prefix}-{pid}-{seq}")
            };
            let selected_root = roots
                .iter()
                .find(|root| match max_socket_bytes {
                    Some(limit) => agent_socket_path(&root.join(&name)).as_os_str().len() < limit,
                    None => true,
                })
                .ok_or_else(|| {
                    format!("unable to construct short socket directory path for {name}")
                })?;
            let candidate = selected_root.join(&name);

            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&candidate) {
                Ok(()) => {
                    verify_existing_private_dir(&candidate).map_err(|err| {
                        let _ = fs::remove_dir_all(&candidate);
                        format!(
                            "private temp dir verification failed for {}: {err:?}",
                            candidate.display()
                        )
                    })?;
                    return Ok(Self { path: candidate });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(format!(
                        "failed to create private temp dir {}: {err}",
                        candidate.display()
                    ));
                }
            }
        }
        Err(format!(
            "exhausted private temp dir candidates for {prefix}"
        ))
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct PollSignal {
    woken: bool,
    stop: bool,
}

struct LiveStoreRunner {
    signal: Arc<(Mutex<PollSignal>, Condvar)>,
    handle: Option<thread::JoinHandle<()>>,
}

impl LiveStoreRunner {
    fn start(doc_dir: PathBuf) -> Result<Self, String> {
        let signal = Arc::new((
            Mutex::new(PollSignal {
                woken: false,
                stop: false,
            }),
            Condvar::new(),
        ));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
        let thread_signal = Arc::clone(&signal);
        let handle = thread::Builder::new()
            .name("mi-qa-agent-gateway".to_string())
            .spawn(move || {
                let lock = match DocumentInstanceLock::acquire(&doc_dir) {
                    Ok(Some(lock)) => lock,
                    Ok(None) => {
                        let _ =
                            ready_tx.send(Err("failed to acquire isolated instance lock".into()));
                        return;
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(format!("isolated instance lock error: {err}")));
                        return;
                    }
                };
                let mut store = match WorkbenchStore::open_isolated(&doc_dir) {
                    Ok(store) => store,
                    Err(err) => {
                        drop(lock);
                        let _ = ready_tx.send(Err(format!("open_isolated failed: {err}")));
                        return;
                    }
                };
                if store.agent_socket_path().is_none() {
                    drop(store);
                    drop(lock);
                    let _ = ready_tx.send(Err("agent IPC server failed to bind".into()));
                    return;
                }
                let wake_signal = Arc::clone(&thread_signal);
                store.set_wake_callback(Some(Arc::new(move || {
                    let (mutex, cvar) = &*wake_signal;
                    let mut state = mutex.lock().unwrap_or_else(|e| e.into_inner());
                    state.woken = true;
                    cvar.notify_one();
                })));
                let _ = ready_tx.send(Ok(()));

                let (mutex, cvar) = &*thread_signal;
                loop {
                    store.poll_hardware_events();
                    let mut state = mutex.lock().unwrap_or_else(|e| e.into_inner());
                    if !state.woken && !state.stop {
                        let (next_state, _) = cvar
                            .wait_timeout(state, Duration::from_secs(1))
                            .unwrap_or_else(|e| e.into_inner());
                        state = next_state;
                    }
                    let stopping = state.stop;
                    state.woken = false;
                    drop(state);
                    if stopping {
                        break;
                    }
                }
                drop(store);
                drop(lock);
            })
            .map_err(|err| format!("failed to spawn agent-gateway poll thread: {err}"))?;

        match ready_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => Ok(Self {
                signal,
                handle: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let (mutex, cvar) = &*signal;
                let mut state = mutex.lock().unwrap_or_else(|e| e.into_inner());
                state.stop = true;
                cvar.notify_one();
                drop(state);
                let _ = handle.join();
                Err("timed out waiting for agent-gateway store startup".to_string())
            }
        }
    }

    fn stop(mut self) -> Result<(), String> {
        self.stop_inner()
    }

    fn stop_inner(&mut self) -> Result<(), String> {
        let (mutex, cvar) = &*self.signal;
        {
            let mut state = mutex.lock().unwrap_or_else(|e| e.into_inner());
            state.stop = true;
            cvar.notify_one();
        }
        if let Some(handle) = self.handle.take() {
            handle
                .join()
                .map_err(|_| "agent-gateway poll thread panicked".to_string())?;
        }
        Ok(())
    }
}

impl Drop for LiveStoreRunner {
    fn drop(&mut self) {
        let _ = self.stop_inner();
    }
}

fn resolve_bundled_mi_helper() -> Result<PathBuf, String> {
    let exe = env::current_exe().map_err(|e| format!("failed to resolve current_exe: {e}"))?;
    let contents_dir = exe
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "unable to resolve app bundle Contents directory".to_string())?;
    let helper = contents_dir.join("Helpers/mi");
    if !helper.is_file() {
        return Err(format!("bundled mi helper missing at {}", helper.display()));
    }
    Ok(helper)
}

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn pid(&self) -> Option<u32> {
        self.0.as_ref().map(Child::id)
    }

    fn child_mut(&mut self) -> Option<&mut Child> {
        self.0.as_mut()
    }

    fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        let Some(child) = self.0.as_mut() else {
            return Ok(None);
        };
        let status = child.try_wait()?;
        if status.is_some() {
            self.0 = None;
        }
        Ok(status)
    }

    fn kill_and_wait(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        self.kill_and_wait();
    }
}

fn run_command_bounded(
    exe: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    timeout: Duration,
) -> Result<Output, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env_remove("MI_DOCUMENT_DIR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn {}: {e}", exe.display()))?;
    let mut guard = ChildGuard::new(child);
    let pid = guard.pid().unwrap_or(0);

    let mut stdout_pipe = guard
        .child_mut()
        .and_then(|c| c.stdout.take())
        .ok_or_else(|| "failed to open child stdout pipe".to_string())?;
    let mut stderr_pipe = guard
        .child_mut()
        .and_then(|c| c.stderr.take())
        .ok_or_else(|| "failed to open child stderr pipe".to_string())?;

    let stdout_reader = thread::spawn(move || -> Result<Vec<u8>, String> {
        let mut buf = Vec::new();
        stdout_pipe
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed reading child stdout: {e}"))?;
        Ok(buf)
    });
    let stderr_reader = thread::spawn(move || -> Result<Vec<u8>, String> {
        let mut buf = Vec::new();
        stderr_pipe
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed reading child stderr: {e}"))?;
        Ok(buf)
    });

    if let Some(bytes) = stdin_bytes {
        let Some(mut stdin) = guard.child_mut().and_then(|c| c.stdin.take()) else {
            guard.kill_and_wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err("failed to open child stdin pipe".to_string());
        };
        if let Err(err) = stdin.write_all(bytes) {
            drop(stdin);
            guard.kill_and_wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err(format!("failed to write child stdin: {err}"));
        }
        drop(stdin);
    }

    let deadline = Instant::now() + timeout;
    let status = loop {
        match guard.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    guard.kill_and_wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(format!(
                        "{} (pid={pid}) timed out after {}ms",
                        exe.display(),
                        timeout.as_millis()
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                guard.kill_and_wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(format!(
                    "failed polling child {} (pid={pid}): {err}",
                    exe.display()
                ));
            }
        }
    };

    let stdout = stdout_reader
        .join()
        .map_err(|_| "child stdout reader thread panicked".to_string())??;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "child stderr reader thread panicked".to_string())??;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn run_mi(helper: &Path, args: &[&str], stdin_bytes: Option<&[u8]>) -> Result<Output, String> {
    run_command_bounded(helper, args, stdin_bytes, MI_CHILD_TIMEOUT)
}

fn run_mi_json(
    helper: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    label: &str,
) -> Result<(Option<i32>, Value, String), String> {
    let out = run_mi(helper, args, stdin_bytes)?;
    let stdout_text =
        String::from_utf8(out.stdout).map_err(|e| format!("{label}: non-UTF8 stdout ({e})"))?;
    let json = serde_json::from_str(&stdout_text).map_err(|err| {
        format!(
            "{label}: invalid JSON stdout ({err}); stderr={}",
            String::from_utf8_lossy(&out.stderr)
        )
    })?;
    Ok((out.status.code(), json, stdout_text))
}

fn contains_raw_user_home_path(text: &str) -> bool {
    if let Ok(home) = env::var("HOME") {
        let trimmed = home.trim_end_matches('/');
        if !trimmed.is_empty() && trimmed != "/" && text.contains(trimmed) {
            return true;
        }
    }
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 7 < bytes.len() {
        if bytes[i..i + 7].eq_ignore_ascii_case(b"/users/") {
            let start = i + 7;
            let mut end = start;
            while end < bytes.len()
                && !matches!(
                    bytes[end],
                    b'/' | b'"' | b'\'' | b' ' | b'\t' | b'\n' | b'\r' | b',' | b'}' | b']' | b')'
                )
            {
                end += 1;
            }
            let seg = &text[start..end];
            if !seg.is_empty()
                && !matches!(
                    seg.to_ascii_lowercase().as_str(),
                    "shared" | "example" | "test" | "private"
                )
            {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn verify_socket_permissions(doc_dir: &Path, sock_path: &Path) -> Result<bool, String> {
    if sock_path.as_os_str().len() >= MAX_SHORT_SOCKET_PATH_BYTES {
        return Err(format!(
            "socket path exceeds short SUN_LEN budget: {} bytes",
            sock_path.as_os_str().len()
        ));
    }
    verify_existing_private_dir(doc_dir)
        .map_err(|err| format!("short_doc_dir failed private check: {err:?}"))?;
    let dir_meta = fs::symlink_metadata(doc_dir).map_err(|e| e.to_string())?;
    let sock_meta = fs::symlink_metadata(sock_path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        let dir_ok = !dir_meta.file_type().is_symlink()
            && dir_meta.is_dir()
            && (dir_meta.mode() & 0o777) == 0o700;
        let sock_ok = !sock_meta.file_type().is_symlink()
            && sock_meta.file_type().is_socket()
            && sock_meta.uid() == dir_meta.uid()
            && (sock_meta.mode() & 0o777) == 0o600;
        if !dir_ok || !sock_ok {
            return Err(format!(
                "unexpected permissions: dir_mode={:04o} sock_mode={:04o}",
                dir_meta.mode() & 0o777,
                sock_meta.mode() & 0o777
            ));
        }
    }
    Ok(true)
}

fn run_agent_gateway_scenario(launch_env: &QaLaunchEnv) -> Result<(), String> {
    let run_dir = launch_env.resolved_run_dir()?;
    let evidence_dir = run_dir.join("evidence");
    ensure_private_dir(&evidence_dir)?;

    let helper = resolve_bundled_mi_helper()?;
    // macOS sockaddr_un.sun_path caps Unix socket paths at 104 bytes; keep QA doc_dir short.
    let short_dir = PrivateTempDir::create("mi-ag-qa", Some(MAX_SHORT_SOCKET_PATH_BYTES))?;
    let short_doc_dir = short_dir.path().to_path_buf();
    let short_doc_str = short_doc_dir
        .to_str()
        .ok_or_else(|| "short_doc_dir is not valid UTF-8".to_string())?;
    let sock_path = agent_socket_path(&short_doc_dir);

    let live_runner = LiveStoreRunner::start(short_doc_dir.clone())?;
    let mut checks = BTreeMap::<&'static str, bool>::new();

    let perm_ok = verify_socket_permissions(&short_doc_dir, &sock_path)?;
    checks.insert("socket_permissions_0600", perm_ok);

    let (status_code, status_json, _) = run_mi_json(
        &helper,
        &["status", "--json", "--doc-dir", short_doc_str],
        None,
        "cli_status_live",
    )?;
    if status_code != Some(0)
        || status_json["api_version"] != 2
        || status_json["ok"] != true
        || status_json["result"]["mode"] != "live"
    {
        return Err(format!(
            "cli_status_live failed: exit={status_code:?} body={status_json}"
        ));
    }
    checks.insert("cli_status_live", true);

    let (snap_code, snap_json, snap_text) = run_mi_json(
        &helper,
        &[
            "snapshot",
            "--sections",
            "status,profiles,capabilities",
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_snapshot_sanitized",
    )?;
    if snap_code != Some(0)
        || snap_json["api_version"] != 2
        || snap_json["ok"] != true
        || snap_text.len() >= 1024 * 1024
        || contains_raw_user_home_path(&snap_text)
        || snap_json["result"]["status"]["mode"] != "live"
        || !snap_json["result"]["profiles"]["profiles"].is_array()
        || !snap_json["result"]["capabilities"]["safe_intents"].is_array()
    {
        return Err(format!(
            "cli_snapshot_sanitized failed: exit={snap_code:?} bytes={}",
            snap_text.len()
        ));
    }
    checks.insert("cli_snapshot_sanitized", true);

    let (query_code, query_json, _) = run_mi_json(
        &helper,
        &[
            "query",
            "actions",
            "--filter",
            "save",
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_query_actions",
    )?;
    let has_save = query_json["result"]["items"]
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["action_id"] == "save"));
    if query_code != Some(0)
        || query_json["api_version"] != 2
        || query_json["ok"] != true
        || !has_save
    {
        return Err(format!(
            "cli_query_actions failed: exit={query_code:?} body={query_json}"
        ));
    }
    checks.insert("cli_query_actions", true);

    let (create_code, create_json, _) = run_mi_json(
        &helper,
        &[
            "act",
            "create_profile",
            "--args-json",
            r#"{"name":"QA Live Profile"}"#,
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_act_create_profile",
    )?;
    if create_code != Some(0) || create_json["ok"] != true {
        return Err(format!(
            "cli_act_reversible_and_undo create failed: exit={create_code:?} body={create_json}"
        ));
    }
    let created_id = create_json["result"]["outcome"]["created_profile_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            format!("cli_act_reversible_and_undo missing created_profile_id: {create_json}")
        })?
        .to_string();
    let (undo_code, undo_json, _) = run_mi_json(
        &helper,
        &["act", "undo", "--json", "--doc-dir", short_doc_str],
        None,
        "cli_act_undo",
    )?;
    let (gone_code, gone_json, _) = run_mi_json(
        &helper,
        &[
            "query",
            "profile",
            "--profile",
            &created_id,
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_query_profile_after_undo",
    )?;
    if undo_code != Some(0)
        || undo_json["ok"] != true
        || gone_code != Some(6)
        || gone_json["error"]["code"] != "not_found"
    {
        return Err(format!(
            "cli_act_reversible_and_undo failed: undo={undo_code:?} gone={gone_code:?} body={gone_json}"
        ));
    }
    checks.insert("cli_act_reversible_and_undo", true);

    let (throwaway_code, throwaway_json, _) = run_mi_json(
        &helper,
        &[
            "act",
            "create_profile",
            "--args-json",
            r#"{"name":"QA Throwaway Profile"}"#,
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_act_create_throwaway",
    )?;
    if throwaway_code != Some(0) || throwaway_json["ok"] != true {
        return Err(format!(
            "cli_act_confirm_two_step create failed: exit={throwaway_code:?} body={throwaway_json}"
        ));
    }
    let throwaway_id = throwaway_json["result"]["outcome"]["created_profile_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("cli_act_confirm_two_step missing throwaway id: {throwaway_json}"))?
        .to_string();
    let delete_args = json!({ "profile_id": throwaway_id }).to_string();

    let (no_token_code, no_token_json, _) = run_mi_json(
        &helper,
        &[
            "act",
            "delete_profile",
            "--args-json",
            &delete_args,
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_act_delete_no_token",
    )?;
    if no_token_code != Some(4)
        || no_token_json["ok"] != false
        || no_token_json["error"]["code"] != "confirm_required"
    {
        return Err(format!(
            "cli_act_confirm_two_step step1 failed: exit={no_token_code:?} body={no_token_json}"
        ));
    }

    let (dry_run_code, dry_run_json, _) = run_mi_json(
        &helper,
        &[
            "act",
            "delete_profile",
            "--args-json",
            &delete_args,
            "--dry-run",
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_act_delete_dry_run",
    )?;
    if dry_run_code != Some(0) || dry_run_json["ok"] != true {
        return Err(format!(
            "cli_act_confirm_two_step dry_run failed: exit={dry_run_code:?} body={dry_run_json}"
        ));
    }
    let confirm_token = dry_run_json["result"]["confirm_token"]
        .as_str()
        .filter(|t| t.starts_with("cfm-"))
        .ok_or_else(|| format!("cli_act_confirm_two_step missing cfm- token: {dry_run_json}"))?
        .to_string();

    let (confirmed_code, confirmed_json, _) = run_mi_json(
        &helper,
        &[
            "act",
            "delete_profile",
            "--args-json",
            &delete_args,
            "--confirm-token",
            &confirm_token,
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_act_delete_confirmed",
    )?;
    if confirmed_code != Some(0) || confirmed_json["ok"] != true {
        return Err(format!(
            "cli_act_confirm_two_step confirm failed: exit={confirmed_code:?} body={confirmed_json}"
        ));
    }

    // Undo the delete so prepare_intent finds the profile again and exercises token replay rejection.
    let undo_del = run_mi(
        &helper,
        &["act", "undo", "--json", "--doc-dir", short_doc_str],
        None,
    )?;
    if undo_del.status.code() != Some(0) {
        return Err(format!(
            "cli_act_confirm_two_step undo before replay failed: exit={:?}",
            undo_del.status.code()
        ));
    }
    let (replay_code, replay_json, _) = run_mi_json(
        &helper,
        &[
            "act",
            "delete_profile",
            "--args-json",
            &delete_args,
            "--confirm-token",
            &confirm_token,
            "--json",
            "--doc-dir",
            short_doc_str,
        ],
        None,
        "cli_act_delete_replay",
    )?;
    if replay_code != Some(4)
        || replay_json["ok"] != false
        || replay_json["error"]["code"] != "invalid_confirm_token"
    {
        return Err(format!(
            "cli_act_confirm_two_step replay failed: exit={replay_code:?} body={replay_json}"
        ));
    }
    let redo_del = run_mi(
        &helper,
        &["act", "redo", "--json", "--doc-dir", short_doc_str],
        None,
    )?;
    if redo_del.status.code() != Some(0) {
        return Err(format!(
            "cli_act_confirm_two_step redo cleanup failed: exit={:?}",
            redo_del.status.code()
        ));
    }
    checks.insert("cli_act_confirm_two_step", true);

    let denied_cases: &[(&str, Option<&str>)] = &[
        ("firmware_install", None),
        ("enable_shell_execution", None),
        ("v070_write_config", None),
        (
            "bind_slot_action",
            Some(r#"{"slot":0,"action_id":"shell-command"}"#),
        ),
    ];
    for (intent, args_json) in denied_cases {
        let mut argv = vec!["act", intent, "--json", "--doc-dir", short_doc_str];
        if let Some(payload) = args_json {
            argv.push("--args-json");
            argv.push(payload);
        }
        let (code, body, _) = run_mi_json(&helper, &argv, None, intent)?;
        if code != Some(4) || body["ok"] != false || body["error"]["code"] != "policy_denied" {
            return Err(format!(
                "cli_act_policy_denied failed for {intent}: exit={code:?} body={body}"
            ));
        }
    }
    checks.insert("cli_act_policy_denied", true);

    let (doctor_code, doctor_json, _) = run_mi_json(
        &helper,
        &["doctor", "--json", "--doc-dir", short_doc_str],
        None,
        "cli_doctor",
    )?;
    let (manifest_code, manifest_json, _) =
        run_mi_json(&helper, &["manifest", "--json"], None, "cli_manifest")?;
    let manifest_tools_len = manifest_json["result"]["mcp"]["tools"]
        .as_array()
        .map(Vec::len);
    if doctor_code != Some(0)
        || doctor_json["ok"] != true
        || doctor_json["result"]["agent_socket"]["live_ping"] != "ok"
        || manifest_code != Some(0)
        || manifest_json["api_version"] != 2
        || manifest_json["ok"] != true
        || manifest_json["result"]["api_version"] != 2
        || manifest_tools_len != Some(4)
    {
        return Err(format!(
            "cli_doctor_and_manifest failed: doctor_exit={doctor_code:?} manifest_exit={manifest_code:?}"
        ));
    }
    checks.insert("cli_doctor_and_manifest", true);

    let mcp_input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"mi_snapshot","arguments":{"sections":["status"]}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"mi_query","arguments":{"target":"actions","filter":"save","limit":5}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"mi_act","arguments":{"intent":"create_profile","args":{"name":"QA MCP Profile"}}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"mi_act","arguments":{"intent":"undo"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"mi_doctor","arguments":{}}}"#,
        "\n",
    );
    let mcp_out = run_mi(
        &helper,
        &["mcp", "--doc-dir", short_doc_str],
        Some(mcp_input.as_bytes()),
    )?;
    if mcp_out.status.code() != Some(0) || !mcp_out.stderr.is_empty() {
        return Err(format!(
            "mcp_four_tools_roundtrip failed: exit={:?} stderr={}",
            mcp_out.status.code(),
            String::from_utf8_lossy(&mcp_out.stderr)
        ));
    }
    let mcp_stdout =
        String::from_utf8(mcp_out.stdout).map_err(|e| format!("mcp stdout invalid UTF-8: {e}"))?;
    let raw_lines: Vec<&str> = mcp_stdout.lines().collect();
    if raw_lines.len() != 7 {
        return Err(format!(
            "mcp_four_tools_roundtrip expected 7 replies, got {}",
            raw_lines.len()
        ));
    }
    let replies: Vec<Value> = raw_lines
        .iter()
        .enumerate()
        .map(|(idx, line)| {
            serde_json::from_str(line).map_err(|e| format!("mcp reply {idx} invalid JSON: {e}"))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mcp_tools_list_bytes = raw_lines[1].len();
    let mcp_tools = replies[1]["result"]["tools"]
        .as_array()
        .ok_or_else(|| "mcp tools/list missing tools array".to_string())?;
    let mcp_tool_count = mcp_tools.len();
    let tool_names: Vec<&str> = mcp_tools
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    let mcp_ok = replies[0]["result"]["serverInfo"]["name"] == "micro-input"
        && mcp_tool_count == 4
        && tool_names == vec!["mi_snapshot", "mi_query", "mi_act", "mi_doctor"]
        && mcp_tools_list_bytes < MAX_MCP_TOOLS_LIST_BYTES
        && replies[2]["result"]["isError"] == false
        && replies[2]["result"]["structuredContent"]["result"]["status"]["mode"] == "live"
        && replies[3]["result"]["isError"] == false
        && replies[3]["result"]["structuredContent"]["result"]["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
        && replies[4]["result"]["isError"] == false
        && replies[4]["result"]["structuredContent"]["result"]["outcome"]["created_profile_id"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
        && replies[5]["result"]["isError"] == false
        && replies[5]["result"]["structuredContent"]["ok"] == true
        && replies[6]["result"]["isError"] == false
        && replies[6]["result"]["structuredContent"]["result"]["agent_socket"]["live_ping"] == "ok";
    if !mcp_ok {
        return Err(format!(
            "mcp_four_tools_roundtrip assertion failed (tools={mcp_tool_count}, bytes={mcp_tools_list_bytes})"
        ));
    }
    checks.insert("mcp_four_tools_roundtrip", true);

    let offline_dir = PrivateTempDir::create("mi-ag-off", None)?;
    let offline_doc_str = offline_dir
        .path()
        .to_str()
        .ok_or_else(|| "offline_dir is not valid UTF-8".to_string())?;
    let workbench_path = offline_dir.path().join("workbench.json");
    let seeded_draft = Draft::default();
    let seeded_bytes = serde_json::to_vec(&seeded_draft.document).map_err(|e| e.to_string())?;
    {
        let mut file = open_private_file(&workbench_path, PrivateOpenMode::Truncate)?;
        file.write_all(&seeded_bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }

    let (off_snap_code, off_snap_json, _) = run_mi_json(
        &helper,
        &["snapshot", "--json", "--doc-dir", offline_doc_str],
        None,
        "offline_snapshot",
    )?;
    let (off_act_code, off_act_json, _) = run_mi_json(
        &helper,
        &["act", "undo", "--json", "--doc-dir", offline_doc_str],
        None,
        "offline_act_undo",
    )?;
    let has_lock_files = fs::read_dir(offline_dir.path())
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.ends_with(".lock"))
        });
    if off_snap_code != Some(0)
        || off_snap_json["ok"] != true
        || off_snap_json["result"]["mode"] != "offline"
        || off_act_code != Some(3)
        || off_act_json["ok"] != false
        || off_act_json["error"]["code"] != "app_not_running"
        || has_lock_files
    {
        return Err(format!(
            "offline_readonly_and_act_refused failed: snap={off_snap_code:?} act={off_act_code:?} has_lock_files={has_lock_files}"
        ));
    }
    checks.insert("offline_readonly_and_act_refused", true);

    let draft_req = json!({
        "api_version": 1,
        "workbench": workbench_path,
    })
    .to_string();
    let (draft_code, draft_json, _) = run_mi_json(
        &helper,
        &["draft", "read"],
        Some(draft_req.as_bytes()),
        "legacy_draft_compat",
    )?;
    if draft_code != Some(0) || draft_json["api_version"] != 1 || draft_json["ok"] != true {
        return Err(format!(
            "legacy_draft_compat failed: exit={draft_code:?} body={draft_json}"
        ));
    }
    checks.insert("legacy_draft_compat", true);

    live_runner.stop()?;
    if sock_path.exists() || fs::symlink_metadata(&sock_path).is_ok() {
        return Err(format!(
            "shutdown_unlinks_socket failed: {} still exists after store drop",
            sock_path.display()
        ));
    }
    checks.insert("shutdown_unlinks_socket", true);

    let evidence = json!({
        "status": "PASS",
        "checks": checks,
        "mcp_tool_count": mcp_tool_count,
        "mcp_tools_list_bytes": mcp_tools_list_bytes,
        "physical_key": "NOT_RUN",
        "lighting_visual": "NOT_RUN",
    });
    write_private_json(&evidence_dir.join("agent-gateway.json"), &evidence)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qa_launch_env_requires_non_empty_isolated_document_dir_when_scenario_set() {
        assert!(
            QaLaunchEnv::from_pairs(None, None, None, None, Some("host-execution")).is_err(),
            "synthetic scenario without MI_DOCUMENT_DIR must fail instead of falling back to production"
        );
        assert!(
            QaLaunchEnv::from_pairs(Some("   "), None, None, None, Some("host-execution")).is_err(),
            "synthetic scenario with whitespace MI_DOCUMENT_DIR must fail"
        );
        if let Some(home) = env::var_os("HOME") {
            let prod_doc = PathBuf::from(home).join("Library/Application Support/MicroInput");
            assert!(
                QaLaunchEnv::from_pairs(
                    prod_doc.to_str(),
                    None,
                    None,
                    None,
                    Some("host-execution")
                )
                .is_err(),
                "synthetic scenario targeting production document dir must fail"
            );
            let prod_sub = prod_doc.join("nested");
            assert!(
                QaLaunchEnv::from_pairs(
                    prod_sub.to_str(),
                    None,
                    None,
                    None,
                    Some("host-execution")
                )
                .is_err(),
                "synthetic scenario inside production document dir must fail"
            );
        }
        assert!(
            QaLaunchEnv::from_pairs(None, None, None, None, None).is_ok(),
            "non-QA launch without scenario must remain permitted"
        );
    }

    #[test]
    fn qa_launch_env_blocks_case_relative_and_symlink_production_bypasses() {
        if let Some(raw_home) = env::var_os("HOME").filter(|h| !h.is_empty()) {
            #[cfg(target_os = "macos")]
            {
                let mixed_case =
                    PathBuf::from(&raw_home).join("library/application support/microinput/nested");
                assert!(
                    QaLaunchEnv::from_pairs(
                        mixed_case.to_str(),
                        None,
                        None,
                        None,
                        Some("host-execution")
                    )
                    .is_err(),
                    "case-folded production path on macOS must be rejected"
                );
            }
        }

        if env::var_os("MI_QA_GUARD_CHILD").is_some() {
            let res = QaLaunchEnv::from_env();
            assert!(
                res.is_err(),
                "child probe expected production guard rejection, got {res:?}"
            );
            return;
        }

        let temp = tempfile::tempdir().unwrap();
        let fake_home = temp.path().join("home");
        let app_support = fake_home.join("Library/Application Support");
        let prod_dir = app_support.join("MicroInput");
        fs::create_dir_all(&app_support).unwrap();

        let exe = env::current_exe().unwrap();
        let run_probe = |cwd: &Path, doc_dir: &Path| {
            let out = std::process::Command::new(&exe)
                .args([
                    "--exact",
                    "qa_runner::tests::qa_launch_env_blocks_case_relative_and_symlink_production_bypasses",
                ])
                .current_dir(cwd)
                .env("MI_QA_GUARD_CHILD", "1")
                .env("HOME", &fake_home)
                .env("MI_DOCUMENT_DIR", doc_dir)
                .env("MI_SYNTHETIC_SCENARIO", "host-execution")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "child probe failed for cwd={} doc_dir={}: stderr={}",
                cwd.display(),
                doc_dir.display(),
                String::from_utf8_lossy(&out.stderr)
            );
        };

        run_probe(
            &fake_home,
            Path::new("Library/Application Support/MicroInput/sub"),
        );

        let link_to_prod = temp.path().join("alias_prod");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&prod_dir, &link_to_prod).unwrap();
        #[cfg(unix)]
        run_probe(temp.path(), &link_to_prod.join("documents"));

        fs::create_dir_all(&prod_dir).unwrap();
        #[cfg(unix)]
        run_probe(temp.path(), &link_to_prod.join("nonexistent-child"));
        #[cfg(unix)]
        run_probe(
            temp.path(),
            &temp
                .path()
                .join("nonexistent-dir/../alias_prod/report.json"),
        );
    }

    #[test]
    fn qa_launch_env_rejects_production_dir_in_run_dir_audit_log_and_diagnostic_path() {
        let Some(home) = env::var_os("HOME").filter(|h| !h.is_empty()) else {
            return;
        };
        let temp = tempfile::tempdir().unwrap();
        let isolated_doc = temp.path().join("isolated-doc");
        let isolated_run = temp.path().join("isolated-run");
        let prod_doc = PathBuf::from(home).join("Library/Application Support/MicroInput");

        let err = QaLaunchEnv::from_pairs(
            isolated_doc.to_str(),
            None,
            prod_doc.to_str(),
            None,
            Some("config-write"),
        )
        .unwrap_err();
        assert!(err.contains("MI_QA_RUN_DIR"), "{err}");

        let prod_audit = prod_doc.join("evidence/audit.jsonl");
        let err = QaLaunchEnv::from_pairs(
            isolated_doc.to_str(),
            prod_audit.to_str(),
            None,
            None,
            Some("host-execution"),
        )
        .unwrap_err();
        assert!(err.contains("MI_HOST_AUDIT_LOG"), "{err}");

        let prod_report = prod_doc.join("workbench.json");
        let err = QaLaunchEnv::from_pairs(
            isolated_doc.to_str(),
            None,
            isolated_run.to_str(),
            prod_report.to_str(),
            Some("diagnostic-export"),
        )
        .unwrap_err();
        assert!(err.contains("MI_DIAGNOSTIC_EVIDENCE_PATH"), "{err}");

        let ok = QaLaunchEnv::from_pairs(
            isolated_doc.to_str(),
            isolated_run.join("evidence/audit.jsonl").to_str(),
            isolated_run.to_str(),
            isolated_run
                .join("evidence/diagnostic-report.json")
                .to_str(),
            Some("diagnostic-export"),
        );
        assert!(ok.is_ok(), "isolated QA paths should succeed: {ok:?}");
    }

    #[test]
    fn agent_gateway_short_temp_dir_stays_under_sun_len_and_cleans_up_on_drop() {
        let dir = PrivateTempDir::create("mi-ag-qa", Some(MAX_SHORT_SOCKET_PATH_BYTES))
            .expect("short private temp dir");
        let path = dir.path().to_path_buf();
        assert!(path.is_dir());
        assert!(agent_socket_path(&path).as_os_str().len() < MAX_SHORT_SOCKET_PATH_BYTES);
        drop(dir);
        assert!(!path.exists());
    }

    #[test]
    fn agent_gateway_path_leak_detector_catches_raw_user_segments() {
        let leaked = format!("{{\"path\":\"/{}s/alice/Library\"}}", "User");
        assert!(contains_raw_user_home_path(&leaked));
        assert!(!contains_raw_user_home_path(
            r#"{"path":"~/Library/Application Support/MicroInput"}"#
        ));
    }

    #[test]
    fn run_command_bounded_kills_and_reaps_timed_out_child() {
        let started = Instant::now();
        let err = run_command_bounded(
            Path::new("/bin/sleep"),
            &["30"],
            None,
            Duration::from_millis(150),
        )
        .expect_err("long-running child must time out");
        let elapsed = started.elapsed();
        assert!(
            err.contains("timed out"),
            "expected timeout error, got: {err}"
        );
        assert!(
            elapsed < Duration::from_secs(2),
            "timeout should abort quickly, elapsed={elapsed:?}"
        );
        let pid: i32 = err
            .split("pid=")
            .nth(1)
            .and_then(|rest| rest.split(')').next())
            .and_then(|digits| digits.parse().ok())
            .expect("timeout error must include child pid");
        assert!(
            !mi_macos::is_process_alive(pid),
            "timed-out child pid {pid} must be terminated and reaped"
        );
    }

    #[test]
    fn child_guard_drop_kills_and_reaps_unawaited_child() {
        let child = Command::new("/bin/sleep")
            .arg("30")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn /bin/sleep");
        let pid = i32::try_from(child.id()).expect("pid fits i32");
        let guard = ChildGuard::new(child);
        assert!(mi_macos::is_process_alive(pid));
        drop(guard);
        assert!(
            !mi_macos::is_process_alive(pid),
            "ChildGuard drop must kill and reap pid {pid}"
        );
    }
}
