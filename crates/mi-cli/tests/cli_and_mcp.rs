use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output, Stdio};

use mi_ipc::agent_protocol::{
    agent_socket_path, decode_agent_request, AgentErrorCode, AgentRpcOp, AgentRpcResponse,
};
use mi_ipc::server::{UnixJsonServer, UnixServerConfig};
use mi_macos::DocumentInstanceLock;
use mi_model::draft::{Action, ActionKind, Draft};
use serde_json::{json, Value};
use tempfile::TempDir;

fn run_mi(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mi"))
        .args(args)
        .output()
        .unwrap()
}

fn run_mi_with_stdin(args: &[&str], stdin_bytes: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mi"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin_bytes).unwrap();
    child.wait_with_output().unwrap()
}

fn make_short_tempdir() -> TempDir {
    tempfile::Builder::new()
        .prefix("mi")
        .tempdir_in("/tmp")
        .unwrap()
}

fn make_private_doc_dir(root: &TempDir) -> std::path::PathBuf {
    let doc_dir = root.path().join("d");
    std::fs::create_dir(&doc_dir).unwrap();
    std::fs::set_permissions(&doc_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    doc_dir
}

#[test]
fn manifest_advertises_doctor_perf_window() {
    let out = run_mi(&["manifest", "--json"]);
    assert!(out.status.success());
    let manifest: Value = serde_json::from_slice(&out.stdout).unwrap();
    let doctor = manifest["result"]["subcommands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|cmd| cmd["name"] == "doctor")
        .unwrap();
    assert!(doctor["flags"]
        .as_array()
        .unwrap()
        .contains(&json!("--perf-window <secs>")));
}

#[test]
fn offline_snapshot_migrates_v1_preferences_without_writing() {
    let tmp = make_short_tempdir();
    let dir = make_private_doc_dir(&tmp);
    let draft = Draft::default();
    let pid = &draft.document.editable.graph.profile_order[0];
    let document = serde_json::to_vec(&draft.document).unwrap();
    let preferences = serde_json::to_vec(&json!({
        "schema_version": 1,
        "favorites": [],
        "host_active_profile_id": pid,
        "host_execution_enabled": true,
        "hardware_profile_slots": ["startup", pid, null, "third"],
        "active_hardware_slot": 3,
    }))
    .unwrap();
    let doc_path = dir.join("workbench.json");
    let prefs_path = dir.join("workbench.preferences.json");
    std::fs::write(&doc_path, &document).unwrap();
    std::fs::write(&prefs_path, &preferences).unwrap();
    let modified = prefs_path.metadata().unwrap().modified().unwrap();

    let out = run_mi(&[
        "snapshot",
        "--doc-dir",
        dir.to_str().unwrap(),
        "--sections",
        "status,board,lighting",
        "--json",
    ]);
    assert!(out.status.success(), "{out:?}");
    let response: Value = serde_json::from_slice(&out.stdout).unwrap();
    let result = &response["result"];
    assert_eq!(result["mode"], "offline");
    assert_eq!(result["status"]["host_execution_enabled"], true);
    assert_eq!(result["status"]["unified_profile_mode"], true);
    assert_eq!(result["lighting"]["session_sa_rgb_sync_enabled"], false);
    let board = &result["board"];
    assert_eq!(board["usb_startup_profile_id"], "startup");
    let routes: Vec<_> = board["board_layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| json!([row["layer"], row["profile_id"]]))
        .collect();
    assert_eq!(
        json!(routes),
        json!([
            [1, pid],
            [2, null],
            [3, "third"],
            [4, null],
            [5, null],
            [6, null]
        ])
    );
    assert_eq!(std::fs::read(&prefs_path).unwrap(), preferences);
    assert_eq!(prefs_path.metadata().unwrap().modified().unwrap(), modified);
    assert_eq!(std::fs::read(&doc_path).unwrap(), document);
    // No instance/document lock, migration backup, or other sidecar.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
}

#[test]
fn offline_status_snapshot_query_and_act_exit_codes_are_deterministic() {
    let tmp = TempDir::new().unwrap();
    let doc_dir = make_private_doc_dir(&tmp);
    let doc_str = doc_dir.to_str().unwrap();

    let mut draft = Draft::default();
    let pid = draft.document.editable.graph.profile_order[0].clone();
    let lid = draft.document.editable.graph.profiles[&pid].layer_order[0].clone();
    let shell_action = Action {
        id: mi_model::document::new_id(),
        name: "Secret Shell".into(),
        category: "Shell".into(),
        detail: String::new(),
        payload: serde_json::to_value(ActionKind::ShellCommand {
            command: "echo SECRET_SHELL_BODY".into(),
            working_directory: "/tmp".into(),
        })
        .unwrap(),
    };
    let aid = shell_action.id.clone();
    draft
        .document
        .editable
        .graph
        .actions
        .insert(aid.clone(), shell_action);
    let ctrl = draft.document.editable.graph.layers[&lid].control_order[0].clone();
    draft
        .document
        .editable
        .graph
        .layers
        .get_mut(&lid)
        .unwrap()
        .controls
        .get_mut(&ctrl)
        .unwrap()
        .action_id = Some(aid);
    std::fs::write(
        doc_dir.join("workbench.json"),
        serde_json::to_vec(&draft.document).unwrap(),
    )
    .unwrap();

    let status_out = run_mi(&["status", "--doc-dir", doc_str, "--json"]);
    assert_eq!(status_out.status.code(), Some(0));
    let status_json: Value = serde_json::from_slice(&status_out.stdout).unwrap();
    assert_eq!(status_json["api_version"], 2);
    assert_eq!(status_json["ok"], true);
    assert_eq!(status_json["result"]["mode"], "offline");
    assert_eq!(status_json["result"]["document_present"], true);

    let snap_out = run_mi(&[
        "snapshot",
        "--doc-dir",
        doc_str,
        "--sections",
        "status,profiles,board",
        "--json",
    ]);
    assert_eq!(snap_out.status.code(), Some(0));
    let snap_text = String::from_utf8(snap_out.stdout).unwrap();
    assert!(!snap_text.contains("SECRET_SHELL_BODY"));
    let snap_json: Value = serde_json::from_str(&snap_text).unwrap();
    assert_eq!(snap_json["result"]["mode"], "offline");
    assert!(snap_json["result"]["profiles"]["profiles"].is_array());

    let query_slot = run_mi(&[
        "query",
        "slot",
        "--doc-dir",
        doc_str,
        "--profile",
        &pid,
        "--layer",
        &lid,
        "--slot",
        "0",
        "--json",
    ]);
    assert_eq!(query_slot.status.code(), Some(0));
    let slot_json: Value = serde_json::from_slice(&query_slot.stdout).unwrap();
    assert_eq!(
        slot_json["result"]["bound_action"]["has_redacted_body"],
        true
    );
    assert!(!slot_json.to_string().contains("SECRET_SHELL_BODY"));

    let bad_arg = run_mi(&["query", "bogus", "--doc-dir", doc_str, "--json"]);
    assert_eq!(bad_arg.status.code(), Some(2));
    let bad_arg_json: Value = serde_json::from_slice(&bad_arg.stdout).unwrap();
    assert_eq!(bad_arg_json["error"]["code"], "invalid_request");

    let missing_profile = run_mi(&[
        "query",
        "profile",
        "--doc-dir",
        doc_str,
        "--profile",
        "nonexistent-id",
        "--json",
    ]);
    assert_eq!(missing_profile.status.code(), Some(6));
    let missing_json: Value = serde_json::from_slice(&missing_profile.stdout).unwrap();
    assert_eq!(missing_json["error"]["code"], "not_found");

    let offline_act = run_mi(&["act", "undo", "--doc-dir", doc_str, "--json"]);
    assert_eq!(offline_act.status.code(), Some(3));
    let act_json: Value = serde_json::from_slice(&offline_act.stdout).unwrap();
    assert_eq!(act_json["ok"], false);
    assert_eq!(act_json["error"]["code"], "app_not_running");
    assert!(act_json["error"]["details"]["hint"]
        .as_str()
        .unwrap()
        .contains("Micro Input"));

    assert!(!doc_dir.join("instance.lock").exists());
    assert!(!doc_dir.join("workbench.lock").exists());
}

#[test]
fn live_ipc_roundtrips_status_act_error_exit_codes_doctor_and_mcp() {
    let tmp = make_short_tempdir();
    let doc_dir = make_private_doc_dir(&tmp);
    let doc_str = doc_dir.to_str().unwrap();

    let _lock = DocumentInstanceLock::acquire_with_pid(&doc_dir, std::process::id() as i32)
        .unwrap()
        .unwrap();

    let _server = UnixJsonServer::bind(
        agent_socket_path(&doc_dir),
        UnixServerConfig::default(),
        |raw| {
            let req = match decode_agent_request(raw) {
                Ok(r) => r,
                Err(err_resp) => return serde_json::to_vec(&err_resp).unwrap(),
            };
            let resp = match req.op {
                AgentRpcOp::Status => AgentRpcResponse::ok(json!({
                    "mode": "live",
                    "document_revision": 7,
                    "accessibility_trusted": true,
                    "competing_input_app_running": false,
                    "app_version": "0.13.0",
                })),
                AgentRpcOp::Snapshot { .. } => AgentRpcResponse::ok(json!({
                    "status": { "mode": "live", "document_revision": 7 }
                })),
                AgentRpcOp::Query(q) => AgentRpcResponse::ok(json!({
                    "mode": "live",
                    "target": q.target,
                })),
                AgentRpcOp::Act(act) => match act.intent.as_str() {
                    "firmware_install" => AgentRpcResponse::err(
                        AgentErrorCode::PolicyDenied,
                        "firmware_install is denied",
                        None,
                    ),
                    "delete_profile" if act.confirm_token.is_none() => AgentRpcResponse::err(
                        AgentErrorCode::ConfirmRequired,
                        "confirm required",
                        Some(json!({"confirm_token": "cfm-test-1"})),
                    ),
                    "delete_profile" if act.confirm_token.as_deref() == Some("cfm-test-1") => {
                        AgentRpcResponse::ok(json!({"deleted": true}))
                    }
                    "rename_profile" if act.expected_revision == Some(1) => {
                        AgentRpcResponse::err(AgentErrorCode::StaleRevision, "stale revision", None)
                    }
                    _ => AgentRpcResponse::ok(json!({
                        "intent": act.intent,
                        "dry_run": act.dry_run,
                    })),
                },
            };
            serde_json::to_vec(&resp).unwrap()
        },
    )
    .unwrap();

    let live_status = run_mi(&["status", "--doc-dir", doc_str, "--json"]);
    assert_eq!(live_status.status.code(), Some(0));
    let live_status_json: Value = serde_json::from_slice(&live_status.stdout).unwrap();
    assert_eq!(live_status_json["result"]["mode"], "live");
    assert_eq!(live_status_json["result"]["document_revision"], 7);

    let denied = run_mi(&["act", "firmware_install", "--doc-dir", doc_str, "--json"]);
    assert_eq!(denied.status.code(), Some(4));

    let confirm_step1 = run_mi(&[
        "act",
        "delete_profile",
        "--args-json",
        r#"{"profile_id":"p1"}"#,
        "--doc-dir",
        doc_str,
        "--json",
    ]);
    assert_eq!(confirm_step1.status.code(), Some(4));
    let step1_json: Value = serde_json::from_slice(&confirm_step1.stdout).unwrap();
    let token = step1_json["error"]["details"]["confirm_token"]
        .as_str()
        .unwrap();

    let confirm_step2 = run_mi(&[
        "act",
        "delete_profile",
        "--args-json",
        r#"{"profile_id":"p1"}"#,
        "--confirm-token",
        token,
        "--doc-dir",
        doc_str,
        "--json",
    ]);
    assert_eq!(confirm_step2.status.code(), Some(0));

    let stale = run_mi(&[
        "act",
        "rename_profile",
        "--args-json",
        r#"{"profile_id":"p1","name":"X"}"#,
        "--expected-revision",
        "1",
        "--doc-dir",
        doc_str,
        "--json",
    ]);
    assert_eq!(stale.status.code(), Some(5));

    let doctor = run_mi(&["doctor", "--doc-dir", doc_str, "--json"]);
    assert_eq!(doctor.status.code(), Some(0));
    let doctor_json: Value = serde_json::from_slice(&doctor.stdout).unwrap();
    assert_eq!(doctor_json["result"]["mode"], "live");
    assert_eq!(doctor_json["result"]["instance_lock"]["state"], "held");
    assert_eq!(doctor_json["result"]["agent_socket"]["live_ping"], "ok");

    let manifest = run_mi(&["manifest", "--json"]);
    assert_eq!(manifest.status.code(), Some(0));
    let manifest_json: Value = serde_json::from_slice(&manifest.stdout).unwrap();
    assert_eq!(
        manifest_json["result"]["mcp"]["command"],
        json!(["mi", "mcp"])
    );
    assert_eq!(
        manifest_json["result"]["mcp"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        4
    );

    let mcp_input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"mi_snapshot","arguments":{"sections":["status"]}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"mi_act","arguments":{"intent":"undo","dry_run":true}}}"#,
        "\n",
    );
    let mcp_out = run_mi_with_stdin(&["mcp", "--doc-dir", doc_str], mcp_input.as_bytes());
    assert_eq!(mcp_out.status.code(), Some(0));
    assert!(
        mcp_out.stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&mcp_out.stderr)
    );
    let replies: Vec<Value> = String::from_utf8(mcp_out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 4);
    assert!(serde_json::to_vec(&replies[1]["result"]).unwrap().len() < 6 * 1024);
    assert_eq!(
        replies[2]["result"]["structuredContent"]["result"]["status"]["mode"],
        "live"
    );
    assert_eq!(replies[3]["result"]["isError"], false);
    assert_eq!(
        replies[3]["result"]["structuredContent"]["result"]["dry_run"],
        true
    );
}

#[test]
fn held_instance_lock_without_socket_and_non_private_doc_dir_report_socket_unavailable() {
    let tmp = make_short_tempdir();
    let doc_dir = make_private_doc_dir(&tmp);
    let doc_str = doc_dir.to_str().unwrap();

    let _lock = DocumentInstanceLock::acquire_with_pid(&doc_dir, std::process::id() as i32)
        .unwrap()
        .unwrap();

    let act_out = run_mi(&["act", "undo", "--doc-dir", doc_str, "--json"]);
    assert_eq!(act_out.status.code(), Some(3));
    let act_json: Value = serde_json::from_slice(&act_out.stdout).unwrap();
    assert_eq!(act_json["ok"], false);
    assert_eq!(act_json["error"]["code"], "socket_unavailable");
    assert_eq!(
        act_json["error"]["details"]["owner_pid"],
        json!(std::process::id() as i32)
    );

    let doctor_out = run_mi(&["doctor", "--doc-dir", doc_str, "--json"]);
    assert_eq!(doctor_out.status.code(), Some(0));
    let doctor_json: Value = serde_json::from_slice(&doctor_out.stdout).unwrap();
    assert_eq!(doctor_json["result"]["instance_lock"]["state"], "held");
    assert_eq!(doctor_json["result"]["instance_lock"]["owner_alive"], true);
    assert_eq!(
        doctor_json["result"]["agent_socket"]["live_ping"],
        "socket_unavailable"
    );
    let issues: Vec<&str> = doctor_json["result"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        !issues.iter().any(|msg| msg.contains("not running")),
        "held instance.lock must not claim app is not running: {issues:?}"
    );
    assert!(
        issues.iter().any(|msg| msg.contains("agent.sock")),
        "expected socket issue in {issues:?}"
    );

    let wide_dir = tmp.path().join("w");
    std::fs::create_dir(&wide_dir).unwrap();
    std::fs::set_permissions(&wide_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let sock_path = agent_socket_path(&wide_dir);
    let _listener = std::os::unix::net::UnixListener::bind(&sock_path).unwrap();
    std::fs::set_permissions(&sock_path, std::fs::Permissions::from_mode(0o600)).unwrap();

    let wide_doc_str = wide_dir.to_str().unwrap();
    let wide_doctor = run_mi(&["doctor", "--doc-dir", wide_doc_str, "--json"]);
    assert_eq!(wide_doctor.status.code(), Some(0));
    let wide_json: Value = serde_json::from_slice(&wide_doctor.stdout).unwrap();
    assert_eq!(wide_json["result"]["doc_dir"]["private_ok"], false);
    assert_eq!(wide_json["result"]["doc_dir"]["mode"], "0755");
    assert_eq!(
        wide_json["result"]["agent_socket"]["live_ping"],
        "socket_unavailable"
    );
    let wide_issues: Vec<&str> = wide_json["result"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        !wide_issues.iter().any(|msg| msg.contains("not running")),
        "0755 doc_dir must not claim app is not running: {wide_issues:?}"
    );
    assert!(
        wide_issues.iter().any(|msg| msg.contains("0700")),
        "expected 0700 doc_dir permission issue in {wide_issues:?}"
    );

    let bad_json_flag = run_mi(&["status", "--json=false"]);
    assert_eq!(bad_json_flag.status.code(), Some(2));
    let empty_doc_dir = run_mi(&["--doc-dir", "", "status", "--json"]);
    assert_eq!(empty_doc_dir.status.code(), Some(2));
    let empty_json: Value = serde_json::from_slice(&empty_doc_dir.stdout).unwrap();
    assert_eq!(empty_json["error"]["code"], "invalid_request");
}

#[test]
fn doctor_validates_perf_window_even_offline() {
    let tmp = make_short_tempdir();
    let doc = make_private_doc_dir(&tmp);
    for value in ["0", "61", "-1", "1.5", "abc", "60"] {
        let out = run_mi(&[
            "doctor",
            "--doc-dir",
            doc.to_str().unwrap(),
            "--json",
            "--perf-window",
            value,
        ]);
        assert_eq!(out.status.success(), value == "60", "{value}");
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        if value == "60" {
            assert_eq!(reply["result"]["mode"], "offline");
            assert!(reply["result"]["runtime_perf"].is_null());
        } else {
            assert!(reply["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--perf-window"));
        }
    }
}

#[test]
fn doctor_reports_live_perf_and_reclassifies_window_deltas() {
    use mi_ipc::agent_protocol::AgentQueryTarget;
    use mi_macos::perf::{PerfCounterSnapshot, ProcessTaskInfoSnapshot};
    use std::sync::atomic::{AtomicU64, Ordering};

    let tmp = make_short_tempdir();
    let doc = make_private_doc_dir(&tmp);
    let count = AtomicU64::new(0);
    let _server = UnixJsonServer::bind(agent_socket_path(&doc), UnixServerConfig::default(), move |raw| {
        let result = match decode_agent_request(raw).unwrap().op {
            AgentRpcOp::Status => json!({"competing_input_app_running": false}),
            AgentRpcOp::Query(q) if q.target == AgentQueryTarget::DiagnosticsSummary => {
                let n = count.fetch_add(1, Ordering::SeqCst);
                let task = ProcessTaskInfoSnapshot {
                    user_time_ns: 500_000_000 + n * 20_000_000,
                    system_time_ns: n * 10_000_000,
                    syscalls_mach: 100 + n * 20, syscalls_unix: n * 30,
                    faults: n * 40, csw: n * 50, messages_sent: n * 60,
                    resident_bytes: 2_097_152, thread_num: 4, ..Default::default()
                };
                let counters = PerfCounterSnapshot { codex_db_opens: 900 + n * 40, store_polls: 50 - n, ..Default::default() };
                json!({"runtime_perf": {
                    "pid": if n == 4 { 456 } else { 123 }, "uptime_secs": 100+n, "window_secs": 100+n,
                    "task_info": task, "counters": counters, "rates": {"cpu_percent": 70.0},
                    "perf_health": if n == 0 { "critical" } else { "ok" }, "top_culprit": "poller", "perf_anomalies": ["poller_ticks_per_sec"]
                }})
            }
            _ => panic!("unexpected doctor request"),
        };
        serde_json::to_vec(&AgentRpcResponse::ok(result)).unwrap()
    }).unwrap();
    let args = ["doctor", "--doc-dir", doc.to_str().unwrap(), "--json"];
    let single: Value = serde_json::from_slice(&run_mi(&args).stdout).unwrap();
    let result = &single["result"];
    assert_eq!(result["runtime_perf"]["rates"]["cpu_percent"], 70.0);
    assert!(result["issues"].as_array().unwrap().iter().any(|v| {
        let msg = v.as_str().unwrap();
        msg.contains("critical") && msg.contains("poller") && msg.contains("poller_ticks_per_sec")
    }));

    let out = run_mi(&[&args[..], &["--perf-window", "1"]].concat());
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    let perf = &reply["result"]["runtime_perf"];
    let elapsed = perf["window_secs"].as_f64().unwrap();
    assert!(elapsed >= 1.0);
    assert_eq!(perf["counters"]["codex_db_opens"], 980);
    assert_eq!(perf["perf_health"], "critical");
    assert_eq!(perf["top_culprit"], "codex_sqlite");
    assert_eq!(perf["perf_anomalies"], json!(["codex_db_opens_per_sec"]));
    let rates = &perf["rates"];
    for (key, delta) in [
        ("cpu_percent", 3.),
        ("mach_syscalls_per_sec", 20.),
        ("unix_syscalls_per_sec", 30.),
        ("faults_per_sec", 40.),
        ("csw_per_sec", 50.),
        ("mach_msg_sent_per_sec", 60.),
        ("codex_db_opens_per_sec", 40.),
        ("store_polls_per_sec", 0.),
    ] {
        assert!(
            (rates[key].as_f64().unwrap() * elapsed - delta).abs() < 1e-6,
            "{key}"
        );
    }
    assert_eq!(rates["rss_mb"], 2.0);
    assert_eq!(rates["threads"], 4);
    assert!(reply["result"]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|issue| issue.as_str().unwrap().contains("codex_sqlite")));

    let restarted = run_mi(&[&args[..], &["--perf-window=1"]].concat());
    let reply: Value = serde_json::from_slice(&restarted.stdout).unwrap();
    let result = &reply["result"];
    assert!(result["runtime_perf"].is_null());
    assert_eq!(result["healthy"], false);
    assert!(result["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|issue| issue.as_str().unwrap().contains("window")));
}

#[test]
fn offline_profiles_preserve_raw_names_and_use_sidebar_display_names() {
    let tmp = TempDir::new().unwrap();
    let dir = make_private_doc_dir(&tmp);
    let mut draft = Draft::default();
    let graph = &draft.document.editable.graph;
    let pid = graph.profile_order[0].clone();
    for (raw, display) in [
        ("Codex · Micro Input", "Codex"),
        ("DeepSeek Harness", "Deepseek Harness"),
        ("Custom", "Custom"),
    ] {
        draft
            .document
            .editable
            .graph
            .profiles
            .get_mut(&pid)
            .unwrap()
            .name = raw.into();
        std::fs::write(
            dir.join("workbench.json"),
            serde_json::to_vec(&draft.document).unwrap(),
        )
        .unwrap();
        let out = run_mi(&[
            "snapshot",
            "--doc-dir",
            dir.to_str().unwrap(),
            "--sections",
            "profiles",
            "--json",
        ]);
        assert!(out.status.success());
        let snapshot: Value = serde_json::from_slice(&out.stdout).unwrap();
        let row = &snapshot["result"]["profiles"]["profiles"][0];
        assert_eq!(row["name"], raw);
        assert_eq!(row["display_name"], display);
    }
}

#[test]
fn internal_firmware_subcommand_stays_hidden_and_enforces_safety_gates() {
    let help = run_mi(&["--help"]);
    assert!(help.status.success());
    let help_text = String::from_utf8(help.stdout).unwrap();
    assert!(!help_text.contains("_firmware"));

    let internal_help = run_mi(&["_firmware", "--help"]);
    assert!(internal_help.status.success());
    assert!(!String::from_utf8(internal_help.stdout)
        .unwrap()
        .contains("_firmware"));

    let manifest = run_mi(&["manifest", "--json"]);
    assert!(manifest.status.success());
    let manifest_text = String::from_utf8(manifest.stdout).unwrap();
    assert!(!manifest_text.contains("_firmware"));

    let scan = run_mi(&["_firmware", "scan"]);
    assert_eq!(
        scan.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&scan.stderr)
    );
    let ports: Vec<mi_session::firmware_flash::BootloaderPort> =
        serde_json::from_slice(&scan.stdout).unwrap();
    for port in &ports {
        assert_eq!(port.vid, 0x303a);
        assert_eq!(port.pid, 0x1001);
        assert_eq!(port.manufacturer.as_deref(), Some("Espressif"));
    }

    let tmp = TempDir::new().unwrap();
    let fw_path = tmp.path().join("fw.bin");
    let mut fw_bytes = vec![0u8; 24];
    fw_bytes[0] = 0xe9;
    fw_bytes[12] = 9;
    std::fs::write(&fw_path, &fw_bytes).unwrap();
    let backup_root = tmp.path().join("backups");

    // 1. Unconfirmed authorization via stdin must be rejected before opening port or creating backup dir.
    let unconfirmed_req = json!({
        "schema_version": 1,
        "port": {
            "path": "/dev/cu.usbmodem-test-nonexistent",
            "vid": 0x303a,
            "pid": 0x1001,
            "serial_number": "AABBCC112233",
            "manufacturer": "Espressif",
            "product": "USB JTAG"
        },
        "model_and_port_confirmed": false,
        "hid_sessions_suspended": true,
        "firmware": {
            "path": fw_path,
            "sha256": "deadbeef",
            "digest_verified": true,
            "size": 24
        },
        "backup_root": backup_root
    });
    let out = run_mi_with_stdin(
        &["_firmware", "flash"],
        serde_json::to_vec(&unconfirmed_req).unwrap().as_slice(),
    );
    assert_eq!(out.status.code(), Some(2));
    let ev: Value = serde_json::from_str(String::from_utf8(out.stdout).unwrap().trim()).unwrap();
    assert_eq!(ev["event"], "error");
    assert!(ev["message"].as_str().unwrap().contains("确认"));
    assert!(!backup_root.exists());

    // 2. Unverified digest via --request-json file must be rejected before opening port.
    let unverified_req_path = tmp.path().join("unverified.json");
    let mut unverified_req = unconfirmed_req.clone();
    unverified_req["model_and_port_confirmed"] = json!(true);
    unverified_req["firmware"]["digest_verified"] = json!(false);
    std::fs::write(
        &unverified_req_path,
        serde_json::to_vec(&unverified_req).unwrap(),
    )
    .unwrap();
    let out = run_mi(&[
        "_firmware",
        "flash",
        "--request-json",
        unverified_req_path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(6));
    let ev: Value = serde_json::from_str(String::from_utf8(out.stdout).unwrap().trim()).unwrap();
    assert_eq!(ev["event"], "error");
    assert!(ev["message"].as_str().unwrap().contains("SHA-256"));
    assert!(!backup_root.exists());

    // 3. Symlink --request-json must be rejected.
    let symlink_req = tmp.path().join("link.json");
    std::os::unix::fs::symlink(&unverified_req_path, &symlink_req).unwrap();
    let out = run_mi(&[
        "_firmware",
        "flash",
        "--request-json",
        symlink_req.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    let ev: Value = serde_json::from_str(String::from_utf8(out.stdout).unwrap().trim()).unwrap();
    assert_eq!(ev["event"], "error");
    assert!(!backup_root.exists());

    // 4. Tampered firmware digest must be rejected before opening port.
    let mut tampered_req = unconfirmed_req;
    tampered_req["model_and_port_confirmed"] = json!(true);
    tampered_req["firmware"]["digest_verified"] = json!(true);
    tampered_req["firmware"]["sha256"] = json!("0".repeat(64));
    let out = run_mi_with_stdin(
        &["_firmware", "flash"],
        serde_json::to_vec(&tampered_req).unwrap().as_slice(),
    );
    assert_eq!(out.status.code(), Some(6));
    let ev: Value = serde_json::from_str(String::from_utf8(out.stdout).unwrap().trim()).unwrap();
    assert_eq!(ev["event"], "error");
    assert!(ev["message"].as_str().unwrap().contains("已变化"));
    assert!(!backup_root.exists());
}
