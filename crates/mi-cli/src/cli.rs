use std::io::{self, Read, Write};
use std::path::PathBuf;

use mi_ipc::agent_protocol::{
    AgentActRequest, AgentErrorCode, AgentQuery, AgentRpcResponse, AgentSection,
};
use serde_json::{json, Map, Value};

use crate::doctor::DoctorOptions;
use crate::firmware_helper::{self, FirmwareHelperCommand};
use crate::manifest::{build_manifest, CLI_VERSION};
use crate::{
    default_doc_dir, execute_act, execute_doctor, execute_query, execute_snapshot, execute_status,
    exit_code_for_response, mcp, parse_query_target, parse_section,
};

const DRAFT_STDIN_LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum Command {
    Help,
    Version {
        json: bool,
    },
    Draft {
        args: Vec<String>,
    },
    Mcp {
        doc_dir: PathBuf,
    },
    Manifest {
        json: bool,
    },
    Status {
        doc_dir: PathBuf,
        json: bool,
    },
    Snapshot {
        doc_dir: PathBuf,
        sections: Option<Vec<AgentSection>>,
        json: bool,
    },
    Query {
        doc_dir: PathBuf,
        query: AgentQuery,
        json: bool,
    },
    Act {
        doc_dir: PathBuf,
        act: AgentActRequest,
        json: bool,
    },
    Doctor {
        options: DoctorOptions,
        json: bool,
    },
    InternalFirmware(FirmwareHelperCommand),
}

fn next_flag_value(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    if let Some((_, val)) = args[*idx].split_once('=') {
        return Ok(val.to_string());
    }
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn next_non_empty_path(args: &[String], idx: &mut usize, flag: &str) -> Result<PathBuf, String> {
    let val = next_flag_value(args, idx, flag)?;
    if val.trim().is_empty() {
        return Err(format!("value for {flag} must not be empty"));
    }
    Ok(PathBuf::from(val))
}

fn flag_name(arg: &str) -> &str {
    arg.split_once('=').map_or(arg, |(name, _)| name)
}

fn reject_boolean_flag_value(arg: &str, name: &str) -> Result<(), String> {
    if arg.starts_with(name) && arg.as_bytes().get(name.len()) == Some(&b'=') {
        return Err(format!("flag '{name}' does not accept a value"));
    }
    Ok(())
}

pub fn parse_args(args: &[String]) -> Result<Command, (String, bool)> {
    if args.first().map(String::as_str) == Some("draft") {
        return Ok(Command::Draft {
            args: args.to_vec(),
        });
    }

    let wants_json = args.iter().any(|a| a == "--json");
    if args.is_empty() {
        return Ok(Command::Help);
    }

    let mut doc_dir: Option<PathBuf> = None;
    let mut json_flag = false;
    let mut subcmd: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();

    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if subcmd.is_none() {
            if let Err(err) = reject_boolean_flag_value(arg, "--json") {
                return Err((err, wants_json));
            }
            match flag_name(arg) {
                "-h" | "--help" if arg == "-h" || arg == "--help" => return Ok(Command::Help),
                "-V" | "--version" if arg == "-V" || arg == "--version" => {
                    return Ok(Command::Version { json: wants_json });
                }
                "--json" => {
                    json_flag = true;
                    i += 1;
                    continue;
                }
                "--doc-dir" => {
                    let path = next_non_empty_path(args, &mut i, "--doc-dir")
                        .map_err(|e| (e, wants_json))?;
                    doc_dir = Some(path);
                    i += 1;
                    continue;
                }
                other if other.starts_with('-') => {
                    return Err((format!("unknown global flag '{arg}'"), wants_json));
                }
                _ => {
                    subcmd = Some(arg.clone());
                    i += 1;
                    continue;
                }
            }
        } else {
            rest.push(arg.clone());
            i += 1;
        }
    }

    let Some(subcmd) = subcmd else {
        return Ok(Command::Help);
    };

    if rest.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(Command::Help);
    }

    match subcmd.as_str() {
        "status" => {
            let mut idx = 0usize;
            while idx < rest.len() {
                if let Err(err) = reject_boolean_flag_value(&rest[idx], "--json") {
                    return Err((err, wants_json));
                }
                match flag_name(&rest[idx]) {
                    "--json" => json_flag = true,
                    "--doc-dir" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--doc-dir")
                            .map_err(|e| (e, wants_json))?;
                        doc_dir = Some(path);
                    }
                    other => {
                        return Err((
                            format!("unexpected argument '{other}' for status"),
                            wants_json,
                        ));
                    }
                }
                idx += 1;
            }
            Ok(Command::Status {
                doc_dir: doc_dir.unwrap_or_else(default_doc_dir),
                json: json_flag,
            })
        }
        "snapshot" => {
            let mut sections: Vec<AgentSection> = Vec::new();
            let mut has_sections = false;
            let mut idx = 0usize;
            while idx < rest.len() {
                if let Err(err) = reject_boolean_flag_value(&rest[idx], "--json") {
                    return Err((err, wants_json));
                }
                match flag_name(&rest[idx]) {
                    "--json" => json_flag = true,
                    "--doc-dir" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--doc-dir")
                            .map_err(|e| (e, wants_json))?;
                        doc_dir = Some(path);
                    }
                    "--sections" => {
                        let raw = next_flag_value(&rest, &mut idx, "--sections")
                            .map_err(|e| (e, wants_json))?;
                        has_sections = true;
                        for part in raw.split(',') {
                            let trimmed = part.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            let sec = parse_section(trimmed).map_err(|e| (e, wants_json))?;
                            sections.push(sec);
                        }
                    }
                    other => {
                        return Err((
                            format!("unexpected argument '{other}' for snapshot"),
                            wants_json,
                        ));
                    }
                }
                idx += 1;
            }
            if has_sections && sections.is_empty() {
                return Err((
                    "--sections requires at least one section name".to_string(),
                    wants_json,
                ));
            }
            Ok(Command::Snapshot {
                doc_dir: doc_dir.unwrap_or_else(default_doc_dir),
                sections: has_sections.then_some(sections),
                json: json_flag,
            })
        }
        "query" => {
            let mut target_raw: Option<String> = None;
            let mut profile_id: Option<String> = None;
            let mut layer_id: Option<String> = None;
            let mut slot: Option<u32> = None;
            let mut filter: Option<String> = None;
            let mut limit: Option<usize> = None;
            let mut idx = 0usize;
            while idx < rest.len() {
                if let Err(err) = reject_boolean_flag_value(&rest[idx], "--json") {
                    return Err((err, wants_json));
                }
                match flag_name(&rest[idx]) {
                    "--json" => json_flag = true,
                    "--doc-dir" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--doc-dir")
                            .map_err(|e| (e, wants_json))?;
                        doc_dir = Some(path);
                    }
                    "--profile" | "--profile-id" => {
                        let val = next_flag_value(&rest, &mut idx, "--profile")
                            .map_err(|e| (e, wants_json))?;
                        profile_id = Some(val);
                    }
                    "--layer" | "--layer-id" => {
                        let val = next_flag_value(&rest, &mut idx, "--layer")
                            .map_err(|e| (e, wants_json))?;
                        layer_id = Some(val);
                    }
                    "--slot" => {
                        let val = next_flag_value(&rest, &mut idx, "--slot")
                            .map_err(|e| (e, wants_json))?;
                        let parsed = val.parse::<u32>().map_err(|_| {
                            (format!("invalid integer for --slot: '{val}'"), wants_json)
                        })?;
                        slot = Some(parsed);
                    }
                    "--filter" => {
                        let val = next_flag_value(&rest, &mut idx, "--filter")
                            .map_err(|e| (e, wants_json))?;
                        filter = Some(val);
                    }
                    "--limit" => {
                        let val = next_flag_value(&rest, &mut idx, "--limit")
                            .map_err(|e| (e, wants_json))?;
                        let parsed = val.parse::<usize>().map_err(|_| {
                            (format!("invalid integer for --limit: '{val}'"), wants_json)
                        })?;
                        limit = Some(parsed);
                    }
                    other if other.starts_with('-') => {
                        return Err((format!("unknown flag '{other}' for query"), wants_json));
                    }
                    _ if target_raw.is_none() => {
                        target_raw = Some(rest[idx].clone());
                    }
                    other => {
                        return Err((
                            format!("unexpected positional argument '{other}' for query"),
                            wants_json,
                        ));
                    }
                }
                idx += 1;
            }
            let Some(target_str) = target_raw else {
                return Err((
                    "query requires <target> (profile|layer|slot|actions|sessions|device|diagnostics_summary|capabilities)".to_string(),
                    wants_json,
                ));
            };
            let target = parse_query_target(&target_str).map_err(|e| (e, wants_json))?;
            Ok(Command::Query {
                doc_dir: doc_dir.unwrap_or_else(default_doc_dir),
                query: AgentQuery {
                    target,
                    profile_id,
                    layer_id,
                    slot,
                    filter,
                    limit,
                },
                json: json_flag,
            })
        }
        "act" => {
            let mut intent: Option<String> = None;
            let mut args_raw: Option<String> = None;
            let mut dry_run = false;
            let mut confirm_token: Option<String> = None;
            let mut expected_revision: Option<u64> = None;
            let mut idx = 0usize;
            while idx < rest.len() {
                if let Err(err) = reject_boolean_flag_value(&rest[idx], "--json") {
                    return Err((err, wants_json));
                }
                if let Err(err) = reject_boolean_flag_value(&rest[idx], "--dry-run") {
                    return Err((err, wants_json));
                }
                match flag_name(&rest[idx]) {
                    "--json" => json_flag = true,
                    "--doc-dir" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--doc-dir")
                            .map_err(|e| (e, wants_json))?;
                        doc_dir = Some(path);
                    }
                    "--args-json" | "--params-json" => {
                        if args_raw.is_some() {
                            return Err((
                                "specify only one of --args-json or --params-json".to_string(),
                                wants_json,
                            ));
                        }
                        let flag = flag_name(&rest[idx]).to_string();
                        let val =
                            next_flag_value(&rest, &mut idx, &flag).map_err(|e| (e, wants_json))?;
                        args_raw = Some(val);
                    }
                    "--dry-run" => dry_run = true,
                    "--confirm-token" => {
                        let val = next_flag_value(&rest, &mut idx, "--confirm-token")
                            .map_err(|e| (e, wants_json))?;
                        confirm_token = Some(val);
                    }
                    "--expected-revision" => {
                        let val = next_flag_value(&rest, &mut idx, "--expected-revision")
                            .map_err(|e| (e, wants_json))?;
                        let parsed = val.parse::<u64>().map_err(|_| {
                            (
                                format!("invalid integer for --expected-revision: '{val}'"),
                                wants_json,
                            )
                        })?;
                        expected_revision = Some(parsed);
                    }
                    other if other.starts_with('-') => {
                        return Err((format!("unknown flag '{other}' for act"), wants_json));
                    }
                    _ if intent.is_none() => {
                        intent = Some(rest[idx].clone());
                    }
                    other => {
                        return Err((
                            format!("unexpected positional argument '{other}' for act"),
                            wants_json,
                        ));
                    }
                }
                idx += 1;
            }
            let Some(intent) = intent else {
                return Err(("act requires <intent>".to_string(), wants_json));
            };
            let parsed_args = match args_raw {
                None => Value::Object(Map::new()),
                Some(raw) => {
                    let v: Value = serde_json::from_str(&raw).map_err(|err| {
                        (format!("invalid JSON in --args-json: {err}"), wants_json)
                    })?;
                    if !v.is_object() {
                        return Err((
                            "--args-json must decode to a JSON object".to_string(),
                            wants_json,
                        ));
                    }
                    v
                }
            };
            Ok(Command::Act {
                doc_dir: doc_dir.unwrap_or_else(default_doc_dir),
                act: AgentActRequest {
                    intent,
                    args: parsed_args,
                    expected_revision,
                    dry_run,
                    confirm_token,
                },
                json: json_flag,
            })
        }
        "doctor" => {
            let mut app_path: Option<PathBuf> = None;
            let mut cli_link: Option<PathBuf> = None;
            let mut perf_window = None;
            let mut idx = 0usize;
            while idx < rest.len() {
                if let Err(err) = reject_boolean_flag_value(&rest[idx], "--json") {
                    return Err((err, wants_json));
                }
                match flag_name(&rest[idx]) {
                    "--json" => json_flag = true,
                    "--doc-dir" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--doc-dir")
                            .map_err(|e| (e, wants_json))?;
                        doc_dir = Some(path);
                    }
                    "--app-path" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--app-path")
                            .map_err(|e| (e, wants_json))?;
                        app_path = Some(path);
                    }
                    "--perf-window" => {
                        let raw = next_flag_value(&rest, &mut idx, "--perf-window")
                            .map_err(|e| (e, wants_json))?;
                        let seconds = raw
                            .parse::<u64>()
                            .ok()
                            .filter(|n| (1..=60).contains(n))
                            .ok_or_else(|| {
                                (
                                    "--perf-window must be an integer from 1 to 60".to_string(),
                                    wants_json,
                                )
                            })?;
                        perf_window = Some(seconds);
                    }
                    "--cli-link" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--cli-link")
                            .map_err(|e| (e, wants_json))?;
                        cli_link = Some(path);
                    }
                    other => {
                        return Err((
                            format!("unexpected argument '{other}' for doctor"),
                            wants_json,
                        ));
                    }
                }
                idx += 1;
            }
            let mut options = DoctorOptions::with_defaults(
                doc_dir.unwrap_or_else(default_doc_dir),
                app_path,
                cli_link,
            );
            options.perf_window = perf_window;
            Ok(Command::Doctor {
                options,
                json: json_flag,
            })
        }
        "manifest" => {
            for arg in &rest {
                if let Err(err) = reject_boolean_flag_value(arg, "--json") {
                    return Err((err, wants_json));
                }
                match arg.as_str() {
                    "--json" => json_flag = true,
                    other => {
                        return Err((
                            format!("unexpected argument '{other}' for manifest"),
                            wants_json,
                        ));
                    }
                }
            }
            Ok(Command::Manifest { json: json_flag })
        }
        "mcp" => {
            let mut idx = 0usize;
            while idx < rest.len() {
                match flag_name(&rest[idx]) {
                    "--doc-dir" => {
                        let path = next_non_empty_path(&rest, &mut idx, "--doc-dir")
                            .map_err(|e| (e, wants_json))?;
                        doc_dir = Some(path);
                    }
                    other => {
                        return Err((format!("unexpected argument '{other}' for mcp"), wants_json));
                    }
                }
                idx += 1;
            }
            Ok(Command::Mcp {
                doc_dir: doc_dir.unwrap_or_else(default_doc_dir),
            })
        }
        "_firmware" => {
            if json_flag || doc_dir.is_some() {
                return Err((
                    "unexpected global flag for internal _firmware command".to_string(),
                    wants_json,
                ));
            }
            let Some(action) = rest.first().map(String::as_str) else {
                return Err((
                    "internal _firmware requires scan|flash".to_string(),
                    wants_json,
                ));
            };
            match action {
                "scan" => {
                    if rest.len() > 1 {
                        return Err((
                            format!("unexpected argument '{}' for _firmware scan", rest[1]),
                            wants_json,
                        ));
                    }
                    Ok(Command::InternalFirmware(FirmwareHelperCommand::Scan))
                }
                "flash" => {
                    let mut request_json: Option<PathBuf> = None;
                    let mut idx = 1usize;
                    while idx < rest.len() {
                        match flag_name(&rest[idx]) {
                            "--request-json" => {
                                if request_json.is_some() {
                                    return Err((
                                        "duplicate --request-json flag for _firmware flash"
                                            .to_string(),
                                        wants_json,
                                    ));
                                }
                                let path = next_non_empty_path(&rest, &mut idx, "--request-json")
                                    .map_err(|e| (e, wants_json))?;
                                request_json = Some(path);
                            }
                            other => {
                                return Err((
                                    format!("unexpected argument '{other}' for _firmware flash"),
                                    wants_json,
                                ));
                            }
                        }
                        idx += 1;
                    }
                    Ok(Command::InternalFirmware(FirmwareHelperCommand::Flash {
                        request_json,
                    }))
                }
                other => Err((format!("unknown _firmware action '{other}'"), wants_json)),
            }
        }
        other => Err((
            format!("unknown subcommand '{other}'; run `mi --help` for usage"),
            wants_json,
        )),
    }
}

fn help_text() -> &'static str {
    concat!(
        "mi — Micro Input CLI & MCP server\n\n",
        "USAGE:\n",
        "  mi [GLOBAL OPTIONS] <SUBCOMMAND> [ARGS]\n\n",
        "GLOBAL OPTIONS:\n",
        "  --doc-dir <path>   Override Micro Input document directory (default: $MI_DOCUMENT_DIR or ~/Library/Application Support/MicroInput)\n",
        "  --json             Emit structured api_version=2 JSON envelope on stdout\n",
        "  -h, --help         Show this help text\n",
        "  -V, --version      Show CLI version\n\n",
        "SUBCOMMANDS:\n",
        "  status             Show live app status (falls back to offline read-only document state)\n",
        "  snapshot           Read bounded multi-section snapshot [--sections status,profiles,...]\n",
        "  query <target>     Query profile|layer|slot|actions|sessions|device|diagnostics_summary|capabilities\n",
        "  act <intent>       Execute high-level intent on live app [--args-json|--params-json] [--dry-run] [--confirm-token] [--expected-revision]\n",
        "  doctor             Inspect instance.lock, agent.sock, CLI symlink, competing Input app, versions and runtime performance [--perf-window <secs> (1-60)]\n",
        "  manifest           Emit machine-readable CLI and 4-tool MCP manifest JSON\n",
        "  mcp                Run 4-tool stdio JSON-RPC 2.0 MCP server\n",
        "  draft <cmd>        Legacy v1 stdin JSON draft tool (read|validate|patch)\n",
    )
}

fn run_legacy_draft(args: &[String]) -> i32 {
    let mut text = String::new();
    let response = if args.len() != 2 || args[0] != "draft" {
        Err(json!({
            "code": "invalid_request",
            "message": "使用 mi draft read/validate/patch，JSON 通过 stdin 传入"
        }))
    } else if let Err(e) = io::stdin()
        .take(DRAFT_STDIN_LIMIT + 1)
        .read_to_string(&mut text)
    {
        Err(json!({"code": "invalid_request", "message": e.to_string()}))
    } else {
        mi_model::storage::agent::execute(&args[1], &text)
            .map_err(|e| serde_json::to_value(e).unwrap())
    };
    let success = response.is_ok();
    let envelope = match response {
        Ok(result) => json!({"api_version": 1, "ok": true, "result": result}),
        Err(error) => json!({"api_version": 1, "ok": false, "error": error}),
    };
    let stdout = io::stdout();
    let mut out = stdout.lock();
    if serde_json::to_writer(&mut out, &envelope).is_err() || writeln!(out).is_err() {
        return 2;
    }
    if success {
        0
    } else {
        2
    }
}

fn emit_v2_response(resp: &AgentRpcResponse, json_mode: bool) -> i32 {
    let code = exit_code_for_response(resp);
    if json_mode {
        let stdout = io::stdout();
        let mut out = stdout.lock();
        if serde_json::to_writer(&mut out, resp).is_err() || writeln!(out).is_err() {
            return 6;
        }
        return code;
    }
    if resp.ok {
        let stdout = io::stdout();
        let mut out = stdout.lock();
        if let Some(result) = &resp.result {
            let _ = serde_json::to_writer_pretty(&mut out, result);
            let _ = writeln!(out);
        }
    } else if let Some(err) = &resp.error {
        let _ = writeln!(io::stderr(), "error ({:?}): {}", err.code, err.message);
        if let Some(hint) = err
            .details
            .as_ref()
            .and_then(|d| d.get("hint"))
            .and_then(Value::as_str)
        {
            let _ = writeln!(io::stderr(), "hint: {hint}");
        }
    }
    code
}

pub fn run(args: &[String]) -> i32 {
    let cmd = match parse_args(args) {
        Ok(cmd) => cmd,
        Err((msg, wants_json)) => {
            let resp = AgentRpcResponse::err(AgentErrorCode::InvalidRequest, msg, None);
            return emit_v2_response(&resp, wants_json);
        }
    };

    match cmd {
        Command::Help => {
            let _ = write!(io::stdout(), "{}", help_text());
            0
        }
        Command::Version { json } => {
            if json {
                let resp = AgentRpcResponse::ok(json!({
                    "name": "mi",
                    "version": CLI_VERSION,
                }));
                emit_v2_response(&resp, true)
            } else {
                let _ = writeln!(io::stdout(), "mi {CLI_VERSION}");
                0
            }
        }
        Command::Draft { args } => run_legacy_draft(&args),
        Command::Mcp { doc_dir } => {
            let stdin = io::stdin();
            let stdout = io::stdout();
            if let Err(err) = mcp::serve_stdio(&doc_dir, stdin.lock(), stdout.lock()) {
                let _ = writeln!(io::stderr(), "mi mcp error: {err}");
                return 6;
            }
            0
        }
        Command::Manifest { json } => {
            let manifest = build_manifest();
            if json {
                emit_v2_response(&AgentRpcResponse::ok(manifest), true)
            } else {
                let stdout = io::stdout();
                let mut out = stdout.lock();
                if serde_json::to_writer_pretty(&mut out, &manifest).is_err()
                    || writeln!(out).is_err()
                {
                    return 6;
                }
                0
            }
        }
        Command::Status { doc_dir, json } => emit_v2_response(&execute_status(&doc_dir), json),
        Command::Snapshot {
            doc_dir,
            sections,
            json,
        } => emit_v2_response(&execute_snapshot(&doc_dir, sections), json),
        Command::Query {
            doc_dir,
            query,
            json,
        } => emit_v2_response(&execute_query(&doc_dir, query), json),
        Command::Act { doc_dir, act, json } => emit_v2_response(&execute_act(&doc_dir, act), json),
        Command::Doctor { options, json } => emit_v2_response(&execute_doctor(&options), json),
        Command::InternalFirmware(cmd) => firmware_helper::run(&cmd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mi_ipc::agent_protocol::AgentQueryTarget;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_global_flags_before_and_after_subcommands() {
        let cmd = parse_args(&vec_s(&[
            "--doc-dir",
            "/tmp/d1",
            "snapshot",
            "--sections",
            "status,profiles",
            "--json",
        ]))
        .unwrap();
        match cmd {
            Command::Snapshot {
                doc_dir,
                sections,
                json,
            } => {
                assert_eq!(doc_dir, PathBuf::from("/tmp/d1"));
                assert_eq!(
                    sections,
                    Some(vec![AgentSection::Status, AgentSection::Profiles])
                );
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let cmd2 = parse_args(&vec_s(&[
            "query",
            "slot",
            "--profile",
            "p1",
            "--layer",
            "l1",
            "--slot",
            "4",
            "--limit=10",
            "--doc-dir=/tmp/d2",
            "--json",
        ]))
        .unwrap();
        match cmd2 {
            Command::Query {
                doc_dir,
                query,
                json,
            } => {
                assert_eq!(doc_dir, PathBuf::from("/tmp/d2"));
                assert_eq!(query.target, AgentQueryTarget::Slot);
                assert_eq!(query.profile_id.as_deref(), Some("p1"));
                assert_eq!(query.layer_id.as_deref(), Some("l1"));
                assert_eq!(query.slot, Some(4));
                assert_eq!(query.limit, Some(10));
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_act_with_args_or_params_json_and_rejects_both() {
        let ok_cmd = parse_args(&vec_s(&[
            "act",
            "switch_profile",
            "--params-json",
            r#"{"profile_id":"p1"}"#,
            "--dry-run",
            "--confirm-token",
            "cfm-123",
            "--expected-revision",
            "7",
            "--json",
        ]))
        .unwrap();
        match ok_cmd {
            Command::Act { act, json, .. } => {
                assert_eq!(act.intent, "switch_profile");
                assert_eq!(act.args["profile_id"], "p1");
                assert!(act.dry_run);
                assert_eq!(act.confirm_token.as_deref(), Some("cfm-123"));
                assert_eq!(act.expected_revision, Some(7));
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let err = parse_args(&vec_s(&[
            "act",
            "undo",
            "--args-json",
            "{}",
            "--params-json",
            "{}",
            "--json",
        ]))
        .unwrap_err();
        assert!(err.1);
        assert!(err.0.contains("only one"));
    }

    #[test]
    fn rejects_json_equals_value_and_empty_doc_dir() {
        for bad in [
            vec_s(&["--json=true", "status"]),
            vec_s(&["status", "--json=false"]),
            vec_s(&["snapshot", "--json=1"]),
            vec_s(&["query", "profile", "--json=yes"]),
            vec_s(&["act", "undo", "--json=no"]),
            vec_s(&["act", "undo", "--dry-run=true"]),
            vec_s(&["doctor", "--json=0"]),
            vec_s(&["manifest", "--json=true"]),
        ] {
            let err = parse_args(&bad).unwrap_err();
            assert!(
                err.0.contains("does not accept a value"),
                "unexpected err for {bad:?}: {err:?}"
            );
        }

        for bad in [
            vec_s(&["--doc-dir", "", "status"]),
            vec_s(&["--doc-dir=", "status"]),
            vec_s(&["status", "--doc-dir", "   "]),
            vec_s(&["snapshot", "--doc-dir="]),
            vec_s(&["query", "profile", "--doc-dir", ""]),
            vec_s(&["act", "undo", "--doc-dir", ""]),
            vec_s(&["doctor", "--doc-dir", ""]),
            vec_s(&["mcp", "--doc-dir="]),
        ] {
            let err = parse_args(&bad).unwrap_err();
            assert!(
                err.0.contains("must not be empty"),
                "unexpected err for {bad:?}: {err:?}"
            );
        }
    }

    #[test]
    fn parses_hidden_internal_firmware_subcommands_strictly() {
        assert!(matches!(
            parse_args(&vec_s(&["_firmware", "scan"])).unwrap(),
            Command::InternalFirmware(FirmwareHelperCommand::Scan)
        ));
        assert!(matches!(
            parse_args(&vec_s(&["_firmware", "flash"])).unwrap(),
            Command::InternalFirmware(FirmwareHelperCommand::Flash { request_json: None })
        ));
        match parse_args(&vec_s(&[
            "_firmware",
            "flash",
            "--request-json",
            "/tmp/req.json",
        ]))
        .unwrap()
        {
            Command::InternalFirmware(FirmwareHelperCommand::Flash { request_json }) => {
                assert_eq!(request_json, Some(PathBuf::from("/tmp/req.json")));
            }
            other => panic!("unexpected command: {other:?}"),
        }
        match parse_args(&vec_s(&[
            "_firmware",
            "flash",
            "--request-json=/tmp/a.json",
        ]))
        .unwrap()
        {
            Command::InternalFirmware(FirmwareHelperCommand::Flash { request_json }) => {
                assert_eq!(request_json, Some(PathBuf::from("/tmp/a.json")));
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(matches!(
            parse_args(&vec_s(&["_firmware", "--help"])).unwrap(),
            Command::Help
        ));
        for bad in [
            vec_s(&["_firmware"]),
            vec_s(&["_firmware", "bogus"]),
            vec_s(&["_firmware", "scan", "--extra"]),
            vec_s(&["--json", "_firmware", "scan"]),
            vec_s(&["--doc-dir", "/tmp/d", "_firmware", "scan"]),
            vec_s(&["_firmware", "flash", "--request-json", ""]),
            vec_s(&[
                "_firmware",
                "flash",
                "--request-json",
                "/tmp/a",
                "--request-json",
                "/tmp/b",
            ]),
        ] {
            assert!(parse_args(&bad).is_err(), "expected error for {bad:?}");
        }
        assert!(!help_text().contains("_firmware"));
    }
}
