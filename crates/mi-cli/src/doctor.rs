use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mi_ipc::agent_protocol::{
    agent_client_transport, agent_socket_path, call_agent_rpc, AgentRpcOp, AgentRpcRequest,
    AgentRpcResponse,
};
use mi_ipc::UnixTransportError;
use mi_macos::perf::{PerfCounterSnapshot, ProcessTaskInfoSnapshot};
use mi_macos::DocumentInstanceLock;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::manifest::CLI_VERSION;
use crate::sanitize::{redact_user_paths, sanitize_external_text};

const MAX_INFO_PLIST_BYTES: u64 = 128 * 1024;
const COMPETING_INPUT_BUNDLE_ID: &str = "com.worklouder.input";

#[derive(Debug, Clone)]
pub struct DoctorOptions {
    pub doc_dir: PathBuf,
    pub app_path: PathBuf,
    pub cli_link: PathBuf,
    pub perf_window: Option<u64>,
}

impl DoctorOptions {
    pub fn with_defaults(
        doc_dir: PathBuf,
        app_path: Option<PathBuf>,
        cli_link: Option<PathBuf>,
    ) -> Self {
        Self {
            doc_dir,
            app_path: app_path.unwrap_or_else(|| PathBuf::from("/Applications/Micro Input.app")),
            perf_window: None,
            cli_link: cli_link.unwrap_or_else(default_cli_link_path),
        }
    }
}

pub fn default_cli_link_path() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".local/bin/mi");
        }
    }
    PathBuf::from(".local/bin/mi")
}

fn read_plist_string_key(xml: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let start = xml.find(&needle)? + needle.len();
    let rest = &xml[start..];
    let str_open = rest.find("<string>")? + "<string>".len();
    let after_open = &rest[str_open..];
    let str_close = after_open.find("</string>")?;
    let val = after_open[..str_close].trim();
    if val.is_empty() {
        None
    } else {
        Some(sanitize_external_text(val).0)
    }
}

fn read_bundle_versions(app_path: &Path) -> (Option<String>, Option<String>) {
    let plist_path = app_path.join("Contents/Info.plist");
    let mut options = OpenOptions::new();
    options.read(true);
    options.custom_flags(mi_macos::regular_file_nofollow_open_flags());
    let Ok(file) = options.open(&plist_path) else {
        return (None, None);
    };
    let Ok(meta) = file.metadata() else {
        return (None, None);
    };
    if !meta.file_type().is_file() {
        return (None, None);
    }
    let mut bytes = Vec::new();
    if file
        .take(MAX_INFO_PLIST_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > MAX_INFO_PLIST_BYTES
    {
        return (None, None);
    }
    let Ok(xml) = std::str::from_utf8(&bytes) else {
        return (None, None);
    };
    (
        read_plist_string_key(xml, "CFBundleShortVersionString"),
        read_plist_string_key(xml, "CFBundleVersion"),
    )
}

fn path_dir_in_env_path(dir: &Path) -> bool {
    let Ok(path_var) = std::env::var("PATH") else {
        return false;
    };
    let target_canon = std::fs::canonicalize(dir).ok();
    for entry in std::env::split_paths(&path_var) {
        if entry == dir {
            return true;
        }
        if let (Some(tc), Ok(ec)) = (&target_canon, std::fs::canonicalize(&entry)) {
            if tc == &ec {
                return true;
            }
        }
    }
    false
}

fn inspect_doc_dir(doc_dir: &Path, uid: libc::uid_t) -> Value {
    match std::fs::symlink_metadata(doc_dir) {
        Ok(meta) => {
            let mode = meta.mode() & 0o777;
            let private_ok = !meta.file_type().is_symlink()
                && meta.is_dir()
                && meta.uid() == uid
                && (mode & 0o077) == 0;
            json!({
                "path": redact_user_paths(&doc_dir.display().to_string()),
                "exists": true,
                "is_dir": meta.is_dir(),
                "is_symlink": meta.file_type().is_symlink(),
                "mode": format!("{mode:04o}"),
                "private_ok": private_ok,
            })
        }
        Err(_) => json!({
            "path": redact_user_paths(&doc_dir.display().to_string()),
            "exists": false,
            "is_dir": false,
            "is_symlink": false,
            "mode": Value::Null,
            "private_ok": false,
        }),
    }
}

fn inspect_instance_lock(doc_dir: &Path, uid: libc::uid_t) -> Value {
    let lock_path = doc_dir.join("instance.lock");
    let redacted_path = redact_user_paths(&lock_path.display().to_string());
    match std::fs::symlink_metadata(&lock_path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => json!({
            "path": redacted_path,
            "state": "missing",
            "owner_pid": Value::Null,
            "owner_alive": Value::Null,
            "mode": Value::Null,
        }),
        Err(_) => json!({
            "path": redacted_path,
            "state": "unsafe",
            "owner_pid": Value::Null,
            "owner_alive": Value::Null,
            "mode": Value::Null,
        }),
        Ok(meta) => {
            let mode = meta.mode() & 0o777;
            let safe = !meta.file_type().is_symlink()
                && meta.file_type().is_file()
                && meta.uid() == uid
                && (mode & 0o077) == 0;
            if !safe {
                return json!({
                    "path": redacted_path,
                    "state": "unsafe",
                    "owner_pid": Value::Null,
                    "owner_alive": Value::Null,
                    "mode": format!("{mode:04o}"),
                });
            }
            match DocumentInstanceLock::owner_pid(doc_dir) {
                Some(pid) => {
                    let valid_pid = (pid > 0).then_some(pid);
                    let alive = valid_pid.map(mi_macos::is_process_alive);
                    json!({
                        "path": redacted_path,
                        "state": "held",
                        "owner_pid": valid_pid,
                        "owner_alive": alive,
                        "mode": format!("{mode:04o}"),
                    })
                }
                None => json!({
                    "path": redacted_path,
                    "state": "unlocked",
                    "owner_pid": Value::Null,
                    "owner_alive": Value::Null,
                    "mode": format!("{mode:04o}"),
                }),
            }
        }
    }
}

fn inspect_cli_link(cli_link: &Path, app_path: &Path) -> Value {
    let expected_helper = app_path.join("Contents/Helpers/mi");
    let expected_canon = std::fs::canonicalize(&expected_helper).ok();
    let on_path = cli_link.parent().is_some_and(path_dir_in_env_path);
    let redacted_path = redact_user_paths(&cli_link.display().to_string());

    match std::fs::symlink_metadata(cli_link) {
        Err(_) => json!({
            "path": redacted_path,
            "exists": false,
            "is_symlink": false,
            "target": Value::Null,
            "resolved_target": Value::Null,
            "target_exists": false,
            "matches_app_helper": false,
            "on_path": on_path,
        }),
        Ok(meta) => {
            let is_symlink = meta.file_type().is_symlink();
            let raw_target = if is_symlink {
                std::fs::read_link(cli_link)
                    .ok()
                    .map(|p| redact_user_paths(&p.display().to_string()))
            } else {
                None
            };
            let resolved_canon = std::fs::canonicalize(cli_link).ok();
            let target_exists = if is_symlink {
                cli_link.exists()
            } else {
                meta.is_file()
            };
            let matches_app_helper = match (&resolved_canon, &expected_canon) {
                (Some(actual), Some(expected)) => actual == expected,
                _ => false,
            };
            json!({
                "path": redacted_path,
                "exists": true,
                "is_symlink": is_symlink,
                "target": raw_target,
                "resolved_target": resolved_canon.map(|p| redact_user_paths(&p.display().to_string())),
                "target_exists": target_exists,
                "matches_app_helper": matches_app_helper,
                "on_path": on_path,
            })
        }
    }
}

#[derive(Deserialize)]
struct PerfSnapshot {
    pid: u32,
    uptime_secs: f64,
    task_info: Option<ProcessTaskInfoSnapshot>,
    counters: PerfCounterSnapshot,
}

fn window_report(first: &Value, mut last: Value, seconds: f64) -> Option<Value> {
    let start = PerfSnapshot::deserialize(first).ok()?;
    let end = PerfSnapshot::deserialize(&last).ok()?;
    if start.pid != end.pid || end.uptime_secs < start.uptime_secs {
        return None;
    }
    let task = end.task_info.unwrap_or_default();
    let before = start.task_info.unwrap_or(task);
    let diff = |a: u64, b: u64| a.saturating_sub(b) as f64 / seconds;
    let cpu = (diff(task.user_time_ns, before.user_time_ns)
        + diff(task.system_time_ns, before.system_time_ns))
        / 10_000_000.0;
    let delta = end.counters.saturating_delta_since(&start.counters);
    let mut rates =
        json!({"rss_mb": task.resident_bytes as f64 / 1_048_576.0, "threads": task.thread_num});
    let mut anomalies = Vec::new();
    let mut peak = 0.0_f64;
    let mut top = None;
    let mut top_ratio = 0.0;
    // Keep budgets and tie handling aligned with mi-core's perf_telemetry::classify.
    // Kernel pressure affects severity but cannot identify a subsystem.
    let mut record = |metric: &'static str, rate: f64, limit: f64, source: Option<&'static str>| {
        rates[metric] = json!(rate);
        let ratio = rate / limit;
        if ratio <= 1.0 {
            return;
        }
        anomalies.push(metric);
        peak = peak.max(ratio);
        if source.is_some() && ratio > top_ratio {
            top_ratio = ratio;
            top = source;
        } else if source.is_some() && ratio == top_ratio {
            top = None;
        }
    };
    record("cpu_percent", cpu, 10.0, None);
    for (metric, rate, limit) in [
        (
            "mach_syscalls_per_sec",
            diff(task.syscalls_mach, before.syscalls_mach),
            5000.0,
        ),
        (
            "unix_syscalls_per_sec",
            diff(task.syscalls_unix, before.syscalls_unix),
            5000.0,
        ),
        ("faults_per_sec", diff(task.faults, before.faults), 1000.0),
        ("csw_per_sec", diff(task.csw, before.csw), 500.0),
        (
            "mach_msg_sent_per_sec",
            diff(task.messages_sent, before.messages_sent),
            1000.0,
        ),
    ] {
        record(metric, rate, limit, None);
    }
    macro_rules! counter {
        ($field:ident, $limit:expr, $source:literal) => {
            record(
                concat!(stringify!($field), "_per_sec"),
                delta.$field as f64 / seconds,
                $limit,
                Some($source),
            )
        };
    }
    counter!(codex_db_opens, 2.0, "codex_sqlite");
    counter!(codex_stamp_file_reads, 10.0, "codex_stamp");
    counter!(codex_priority_scans, 2.0, "codex_priority");
    counter!(codex_ax_crawls, 1.0, "codex_ax");
    counter!(ag_http_requests, 5.0, "antigravity_http");
    counter!(ag_ax_crawls, 1.0, "antigravity_ax");
    counter!(ag_keepalive_emits, 2.0, "antigravity_keepalive");
    counter!(keymap_joystick_parses, 10.0, "keymap_parse");
    counter!(six_layer_plan_compiles, 5.0, "six_layer_compile");
    counter!(lighting_reconcile_hashes, 30.0, "lighting_reconcile");
    counter!(ffi_projection_serializes, 30.0, "ffi_projection");
    counter!(store_polls, 60.0, "store_poll");
    counter!(store_commits, 30.0, "store_commit");
    counter!(poller_ticks, 30.0, "poller");

    last["window_secs"] = json!(seconds);
    last["rates"] = rates;
    last["perf_health"] = json!(if peak >= 5.0 {
        "critical"
    } else if peak > 1.0 {
        "degraded"
    } else {
        "ok"
    });
    last["top_culprit"] = json!((peak > 1.0).then(|| top.unwrap_or("unknown")));
    last["perf_anomalies"] = json!(anomalies);
    Some(last)
}

pub fn run_doctor(options: &DoctorOptions) -> AgentRpcResponse {
    let uid = unsafe { libc::getuid() };
    let doc_dir_info = inspect_doc_dir(&options.doc_dir, uid);
    let lock_info = inspect_instance_lock(&options.doc_dir, uid);

    let sock_path = agent_socket_path(&options.doc_dir);
    let sock_redacted = redact_user_paths(&sock_path.display().to_string());
    let (sock_exists, sock_is_socket, sock_mode, sock_mode_ok) =
        match std::fs::symlink_metadata(&sock_path) {
            Ok(meta) => {
                let mode = meta.mode() & 0o777;
                let is_sock = !meta.file_type().is_symlink() && meta.file_type().is_socket();
                let mode_ok = is_sock && meta.uid() == uid && (mode & 0o077) == 0;
                (true, is_sock, Some(format!("{mode:04o}")), mode_ok)
            }
            Err(_) => (false, false, None, false),
        };

    let transport = agent_client_transport(&options.doc_dir);
    let started = Instant::now();
    let ping_res = call_agent_rpc(&transport, &AgentRpcRequest::new(AgentRpcOp::Status));
    let elapsed_ms = started.elapsed().as_millis() as u64;

    let lock_owner_alive = lock_info["owner_alive"].as_bool() == Some(true);
    let doc_dir_exists = doc_dir_info["exists"].as_bool() == Some(true);
    let doc_dir_private_ok = doc_dir_info["private_ok"].as_bool() == Some(true);

    let (mode, live_ping, latency_ms, live_error, live_status) = match ping_res {
        Ok(resp) if resp.ok => ("live", "ok", Some(elapsed_ms), None, resp.result),
        Ok(resp) => {
            let msg = resp
                .error
                .map(|e| sanitize_external_text(&e.message).0)
                .unwrap_or_else(|| "live status returned error".to_string());
            ("offline", "error", Some(elapsed_ms), Some(msg), None)
        }
        Err(UnixTransportError::Unavailable) if lock_owner_alive => (
            "offline",
            "socket_unavailable",
            None,
            Some(
                "Micro Input holds instance.lock, but local agent.sock is unavailable or timed out"
                    .to_string(),
            ),
            None,
        ),
        Err(UnixTransportError::Unavailable) => ("offline", "app_not_running", None, None, None),
        Err(UnixTransportError::InvalidPeer) => (
            "offline",
            "socket_unavailable",
            None,
            Some(
                "agent.sock or document directory failed owner/mode (0600 socket in 0700 dir) security check"
                    .to_string(),
            ),
            None,
        ),
        Err(UnixTransportError::InvalidReply) => (
            "offline",
            "error",
            Some(elapsed_ms),
            Some("agent.sock returned invalid or oversized reply".to_string()),
            None,
        ),
    };

    let competing_running = live_status
        .as_ref()
        .and_then(|s| s.get("competing_input_app_running"))
        .and_then(Value::as_bool)
        .unwrap_or_else(|| mi_macos::is_bundle_running(COMPETING_INPUT_BUNDLE_ID));
    let accessibility_trusted = live_status
        .as_ref()
        .and_then(|s| s.get("accessibility_trusted"))
        .and_then(Value::as_bool);

    let (bundle_version, build_version) = read_bundle_versions(&options.app_path);
    let app_exists = options.app_path.is_dir();
    let helper_path = options.app_path.join("Contents/Helpers/mi");
    let helper_cli_exists = helper_path.is_file();
    let live_app_version = live_status
        .as_ref()
        .and_then(|s| s.get("app_version"))
        .and_then(Value::as_str)
        .map(|v| sanitize_external_text(v).0);
    let effective_app_version = live_app_version.clone().or_else(|| bundle_version.clone());

    let cli_link_info = inspect_cli_link(&options.cli_link, &options.app_path);

    let mut issues: Vec<String> = Vec::new();
    match live_ping {
        "app_not_running" => issues.push(
            "Micro Input app is not running (live IPC unavailable; read-only offline mode active)"
                .to_string(),
        ),
        "socket_unavailable" => issues.push(
            live_error
                .clone()
                .unwrap_or_else(|| "Local agent.sock is unavailable".to_string()),
        ),
        "error" => issues.push(
            live_error
                .clone()
                .unwrap_or_else(|| "Live agent.sock status ping failed".to_string()),
        ),
        _ => {}
    }
    if doc_dir_exists && !doc_dir_private_ok {
        let mode_str = doc_dir_info["mode"].as_str().unwrap_or("unknown");
        issues.push(format!(
            "Document directory permissions failed 0700 owner-only security check (mode={mode_str})"
        ));
    }
    if sock_exists && !sock_mode_ok {
        issues.push("agent.sock permissions or ownership failed 0600 security check".to_string());
    }
    if lock_info["state"] == "unsafe" {
        issues
            .push("instance.lock permissions or ownership failed 0600 security check".to_string());
    }
    if competing_running {
        issues
            .push("Competing Work Louder Input app (com.worklouder.input) is running".to_string());
    }
    if accessibility_trusted == Some(false) {
        issues.push("Accessibility permission is not granted to Micro Input".to_string());
    }
    if let Some(live_ver) = live_app_version.as_deref() {
        if live_ver != CLI_VERSION {
            issues.push(format!(
                "CLI version ({CLI_VERSION}) differs from live Micro Input engine version ({live_ver})"
            ));
        }
    }
    if !cli_link_info["exists"].as_bool().unwrap_or(false) {
        issues.push(format!(
            "CLI symlink missing at {}",
            cli_link_info["path"].as_str().unwrap_or("~/.local/bin/mi")
        ));
    } else if cli_link_info["is_symlink"].as_bool().unwrap_or(false)
        && !cli_link_info["target_exists"].as_bool().unwrap_or(false)
    {
        issues.push("CLI symlink target does not exist".to_string());
    } else if helper_cli_exists
        && !cli_link_info["matches_app_helper"]
            .as_bool()
            .unwrap_or(false)
    {
        issues.push(format!(
            "CLI symlink at {} does not point to {}/Contents/Helpers/mi",
            cli_link_info["path"].as_str().unwrap_or("~/.local/bin/mi"),
            redact_user_paths(&options.app_path.display().to_string()),
        ));
    }

    let mut perf = if mode == "live" {
        crate::live_runtime_perf(&transport)
    } else {
        None
    };
    let mut perf_ok = true;
    if let (Some(first), Some(seconds)) = (&perf, options.perf_window) {
        let started = Instant::now();
        std::thread::sleep(Duration::from_secs(seconds));
        perf = crate::live_runtime_perf(&transport)
            .and_then(|last| window_report(first, last, started.elapsed().as_secs_f64()));
        if perf.is_none() {
            perf_ok = false;
            issues.push("Performance window interrupted: missing or inconsistent snapshots".into());
        }
    }
    if let Some(report) = perf.as_ref().filter(|p| p["perf_health"] == "critical") {
        perf_ok = false;
        let culprit = report["top_culprit"].as_str().unwrap_or("unknown");
        let anomalies = report["perf_anomalies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(3)
            .collect::<Vec<_>>()
            .join(", ");
        issues.push(
            sanitize_external_text(&format!(
                "Runtime performance critical (top_culprit={culprit}, anomalies=[{anomalies}])"
            ))
            .0,
        );
    }
    let healthy = mode == "live"
        && perf_ok
        && doc_dir_private_ok
        && sock_mode_ok
        && !competing_running
        && accessibility_trusted != Some(false)
        && lock_info["state"] != "unsafe";

    AgentRpcResponse::ok(json!({
        "mode": mode,
        "healthy": healthy,
        "cli_version": CLI_VERSION,
        "app_version": effective_app_version,
        "app_bundle": {
            "path": redact_user_paths(&options.app_path.display().to_string()),
            "exists": app_exists,
            "helper_cli_exists": helper_cli_exists,
            "bundle_version": bundle_version,
            "build_version": build_version,
        },
        "doc_dir": doc_dir_info,
        "instance_lock": lock_info,
        "agent_socket": {
            "path": sock_redacted,
            "exists": sock_exists,
            "is_socket": sock_is_socket,
            "mode": sock_mode,
            "mode_ok": sock_mode_ok,
            "live_ping": live_ping,
            "latency_ms": latency_ms,
            "live_error": live_error,
        },
        "cli_link": cli_link_info,
        "competing_input_app_running": competing_running,
        "accessibility_trusted": accessibility_trusted,
        "live_status": live_status,
        "runtime_perf": perf,
        "issues": issues,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mi_ipc::server::{UnixJsonServer, UnixServerConfig};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn doctor_reports_offline_and_live_socket_lock_symlink_and_versions() {
        let dir = tempfile::Builder::new()
            .prefix("mi")
            .tempdir_in("/tmp")
            .unwrap();
        let doc_dir = dir.path().join("d");
        std::fs::create_dir(&doc_dir).unwrap();
        std::fs::set_permissions(&doc_dir, std::fs::Permissions::from_mode(0o700)).unwrap();

        let app_dir = dir.path().join("Micro Input.app");
        std::fs::create_dir_all(app_dir.join("Contents/Helpers")).unwrap();
        std::fs::write(
            app_dir.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleShortVersionString</key><string>0.13.0</string><key>CFBundleVersion</key><string>26</string></dict></plist>"#,
        )
        .unwrap();
        let helper = app_dir.join("Contents/Helpers/mi");
        std::fs::write(&helper, b"stub").unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();

        let bin_dir = dir.path().join("bin");
        std::fs::create_dir(&bin_dir).unwrap();
        let cli_link = bin_dir.join("mi");
        std::os::unix::fs::symlink(&helper, &cli_link).unwrap();

        let opts = DoctorOptions {
            doc_dir: doc_dir.clone(),
            app_path: app_dir.clone(),
            perf_window: None,
            cli_link: cli_link.clone(),
        };

        let offline = run_doctor(&opts);
        assert!(offline.ok);
        let off = offline.result.unwrap();
        assert_eq!(off["mode"], "offline");
        assert_eq!(off["instance_lock"]["state"], "missing");
        assert_eq!(off["agent_socket"]["exists"], false);
        assert_eq!(off["agent_socket"]["live_ping"], "app_not_running");
        assert_eq!(off["app_bundle"]["bundle_version"], "0.13.0");
        assert_eq!(off["app_bundle"]["helper_cli_exists"], true);
        assert_eq!(off["cli_link"]["matches_app_helper"], true);
        assert!(!doc_dir.join("instance.lock").exists());

        let _lock = DocumentInstanceLock::acquire_with_pid(&doc_dir, std::process::id() as i32)
            .unwrap()
            .unwrap();
        let _server = UnixJsonServer::bind(
            agent_socket_path(&doc_dir),
            UnixServerConfig::default(),
            |_raw| {
                serde_json::to_vec(&AgentRpcResponse::ok(json!({
                    "mode": "live",
                    "app_version": CLI_VERSION,
                    "accessibility_trusted": true,
                    "competing_input_app_running": false,
                })))
                .unwrap()
            },
        )
        .unwrap();

        let live = run_doctor(&opts);
        assert!(live.ok);
        let lv = live.result.unwrap();
        assert_eq!(lv["mode"], "live");
        assert_eq!(lv["healthy"], true);
        assert_eq!(lv["instance_lock"]["state"], "held");
        assert_eq!(lv["instance_lock"]["owner_alive"], true);
        assert_eq!(lv["agent_socket"]["mode"], "0600");
        assert_eq!(lv["agent_socket"]["mode_ok"], true);
        assert_eq!(lv["agent_socket"]["live_ping"], "ok");
        assert_eq!(lv["accessibility_trusted"], true);
        assert_eq!(lv["app_version"], CLI_VERSION);
        assert_eq!(lv["issues"], json!([]));

        let other_target = dir.path().join("other-mi");
        std::fs::write(&other_target, b"other").unwrap();
        std::fs::remove_file(&cli_link).unwrap();
        std::os::unix::fs::symlink(&other_target, &cli_link).unwrap();
        let mismatch = run_doctor(&opts).result.unwrap();
        let mismatch_issues: Vec<&str> = mismatch["issues"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(
            mismatch_issues
                .iter()
                .any(|m| m.contains("does not point to")),
            "expected symlink target mismatch issue: {mismatch_issues:?}"
        );
    }
}
