use std::io::{self, BufRead, Write};
use std::path::Path;

use mi_ipc::agent_protocol::{AgentActRequest, AgentErrorCode, AgentQuery, AgentRpcResponse};
use serde_json::{json, Map, Value};

use crate::doctor::DoctorOptions;
use crate::manifest::{mcp_tools, CLI_VERSION};
use crate::{
    execute_act, execute_doctor, execute_query, execute_snapshot, parse_query_target, parse_section,
};

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
pub const MCP_MAX_LINE_BYTES: usize = 256 * 1024;

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];

enum LineRead {
    Eof,
    Line(Vec<u8>),
    TooLong,
}

fn read_bounded_line<R: BufRead>(reader: &mut R, limit: usize) -> io::Result<LineRead> {
    let mut out = Vec::new();
    let mut exceeded = false;

    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            if exceeded {
                return Ok(LineRead::TooLong);
            }
            if out.is_empty() {
                return Ok(LineRead::Eof);
            }
            if out.last() == Some(&b'\r') {
                out.pop();
            }
            return Ok(LineRead::Line(out));
        }

        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            if !exceeded {
                if out.len() + pos > limit {
                    exceeded = true;
                } else {
                    out.extend_from_slice(&buf[..pos]);
                }
            }
            reader.consume(pos + 1);
            if exceeded {
                return Ok(LineRead::TooLong);
            }
            if out.last() == Some(&b'\r') {
                out.pop();
            }
            return Ok(LineRead::Line(out));
        }

        let len = buf.len();
        if !exceeded {
            if out.len() + len > limit {
                exceeded = true;
                out.clear();
                out.shrink_to_fit();
            } else {
                out.extend_from_slice(buf);
            }
        }
        reader.consume(len);
    }
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn jsonrpc_err(id: Value, code: i32, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        },
    })
}

fn tool_result(envelope: AgentRpcResponse) -> Value {
    let structured = serde_json::to_value(&envelope).unwrap_or(Value::Null);
    let text = serde_json::to_string(&structured).unwrap_or_else(|_| "{}".to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": structured,
        "isError": !envelope.ok,
    })
}

fn optional_str_arg(args: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_string()))
            }
        }
        Some(_) => Err(format!("argument '{key}' must be a string")),
    }
}

fn optional_u32_arg(args: &Map<String, Value>, key: &str) -> Result<Option<u32>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| format!("argument '{key}' must be a non-negative integer")),
    }
}

fn optional_u64_arg(args: &Map<String, Value>, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("argument '{key}' must be a non-negative integer")),
    }
}

fn optional_usize_arg(args: &Map<String, Value>, key: &str) -> Result<Option<usize>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| format!("argument '{key}' must be a non-negative integer")),
    }
}

fn optional_bool_arg(args: &Map<String, Value>, key: &str) -> Result<Option<bool>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("argument '{key}' must be a boolean")),
    }
}

fn reject_unknown_keys(args: &Map<String, Value>, allowed: &[&str]) -> Result<(), String> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unexpected argument '{key}'"));
        }
    }
    Ok(())
}

fn handle_tool_call(
    doc_dir: &Path,
    name: &str,
    args: &Map<String, Value>,
) -> Result<Value, String> {
    match name {
        "mi_snapshot" => {
            if let Err(msg) = reject_unknown_keys(args, &["sections"]) {
                return Ok(tool_result(AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    msg,
                    None,
                )));
            }
            let sections = match args.get("sections") {
                None | Some(Value::Null) => None,
                Some(Value::Array(items)) => {
                    let mut parsed = Vec::with_capacity(items.len());
                    for item in items {
                        let Some(raw) = item.as_str() else {
                            return Ok(tool_result(AgentRpcResponse::err(
                                AgentErrorCode::InvalidRequest,
                                "sections entries must be strings",
                                None,
                            )));
                        };
                        match parse_section(raw) {
                            Ok(sec) => parsed.push(sec),
                            Err(msg) => {
                                return Ok(tool_result(AgentRpcResponse::err(
                                    AgentErrorCode::InvalidRequest,
                                    msg,
                                    None,
                                )));
                            }
                        }
                    }
                    Some(parsed)
                }
                Some(_) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        "argument 'sections' must be an array of section names",
                        None,
                    )));
                }
            };
            Ok(tool_result(execute_snapshot(doc_dir, sections)))
        }
        "mi_query" => {
            if let Err(msg) = reject_unknown_keys(
                args,
                &[
                    "target",
                    "profile_id",
                    "layer_id",
                    "slot",
                    "filter",
                    "limit",
                ],
            ) {
                return Ok(tool_result(AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    msg,
                    None,
                )));
            }
            let target_raw = match optional_str_arg(args, "target") {
                Ok(Some(v)) => v,
                Ok(None) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        "missing required string argument 'target'",
                        None,
                    )));
                }
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let target = match parse_query_target(&target_raw) {
                Ok(t) => t,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let profile_id = match optional_str_arg(args, "profile_id") {
                Ok(v) => v,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let layer_id = match optional_str_arg(args, "layer_id") {
                Ok(v) => v,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let slot = match optional_u32_arg(args, "slot") {
                Ok(v) => v,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let filter = match optional_str_arg(args, "filter") {
                Ok(v) => v,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let limit = match optional_usize_arg(args, "limit") {
                Ok(v) => v,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            Ok(tool_result(execute_query(
                doc_dir,
                AgentQuery {
                    target,
                    profile_id,
                    layer_id,
                    slot,
                    filter,
                    limit,
                },
            )))
        }
        "mi_act" => {
            if let Err(msg) = reject_unknown_keys(
                args,
                &[
                    "intent",
                    "args",
                    "dry_run",
                    "confirm_token",
                    "expected_revision",
                ],
            ) {
                return Ok(tool_result(AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    msg,
                    None,
                )));
            }
            let intent = match optional_str_arg(args, "intent") {
                Ok(Some(v)) => v,
                Ok(None) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        "missing required string argument 'intent'",
                        None,
                    )));
                }
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let intent_args = match args.get("args") {
                None | Some(Value::Null) => Value::Object(Map::new()),
                Some(Value::Object(map)) => Value::Object(map.clone()),
                Some(_) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        "argument 'args' must be a JSON object",
                        None,
                    )));
                }
            };
            let dry_run = match optional_bool_arg(args, "dry_run") {
                Ok(v) => v.unwrap_or(false),
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let confirm_token = match optional_str_arg(args, "confirm_token") {
                Ok(v) => v,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            let expected_revision = match optional_u64_arg(args, "expected_revision") {
                Ok(v) => v,
                Err(msg) => {
                    return Ok(tool_result(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        msg,
                        None,
                    )));
                }
            };
            Ok(tool_result(execute_act(
                doc_dir,
                AgentActRequest {
                    intent,
                    args: intent_args,
                    expected_revision,
                    dry_run,
                    confirm_token,
                },
            )))
        }
        "mi_doctor" => {
            if let Err(msg) = reject_unknown_keys(args, &[]) {
                return Ok(tool_result(AgentRpcResponse::err(
                    AgentErrorCode::InvalidRequest,
                    msg,
                    None,
                )));
            }
            let opts = DoctorOptions::with_defaults(doc_dir.to_path_buf(), None, None);
            Ok(tool_result(execute_doctor(&opts)))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

pub fn handle_mcp_message(doc_dir: &Path, raw: &[u8]) -> Option<Value> {
    let trimmed = raw
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|start| {
            let end = raw
                .iter()
                .rposition(|b| !b.is_ascii_whitespace())
                .map_or(start, |p| p + 1);
            &raw[start..end]
        })
        .unwrap_or(&[]);
    if trimmed.is_empty() {
        return None;
    }

    let value: Value = match serde_json::from_slice(trimmed) {
        Ok(v) => v,
        Err(_) => return Some(jsonrpc_err(Value::Null, -32700, "Parse error")),
    };
    let Some(obj) = value.as_object() else {
        return Some(jsonrpc_err(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON object",
        ));
    };

    let id_opt = obj.get("id").cloned();
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(jsonrpc_err(
            id_opt.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: jsonrpc must be \"2.0\"",
        ));
    }

    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(jsonrpc_err(
            id_opt.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: missing string method",
        ));
    };

    let Some(id) = id_opt else {
        return None;
    };

    let params = obj.get("params");

    match method {
        "initialize" => {
            let requested = params
                .and_then(Value::as_object)
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str);
            let negotiated = requested
                .filter(|v| SUPPORTED_PROTOCOL_VERSIONS.contains(v))
                .unwrap_or(MCP_PROTOCOL_VERSION);
            Some(jsonrpc_ok(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "micro-input",
                        "version": CLI_VERSION,
                    },
                }),
            ))
        }
        "ping" => Some(jsonrpc_ok(id, json!({}))),
        "tools/list" => Some(jsonrpc_ok(id, json!({ "tools": mcp_tools() }))),
        "tools/call" => {
            let Some(params_obj) = params.and_then(Value::as_object) else {
                return Some(jsonrpc_err(id, -32602, "Invalid params: expected object"));
            };
            let Some(tool_name) = params_obj.get("name").and_then(Value::as_str) else {
                return Some(jsonrpc_err(
                    id,
                    -32602,
                    "Invalid params: missing tool 'name'",
                ));
            };
            let empty_map = Map::new();
            let tool_args = match params_obj.get("arguments") {
                None | Some(Value::Null) => &empty_map,
                Some(Value::Object(map)) => map,
                Some(_) => {
                    return Some(jsonrpc_err(
                        id,
                        -32602,
                        "Invalid params: 'arguments' must be a JSON object",
                    ));
                }
            };
            match handle_tool_call(doc_dir, tool_name, tool_args) {
                Ok(result) => Some(jsonrpc_ok(id, result)),
                Err(msg) => Some(jsonrpc_err(id, -32602, msg)),
            }
        }
        other => Some(jsonrpc_err(
            id,
            -32601,
            format!("Method not found: {other}"),
        )),
    }
}

pub fn serve_stdio<R: BufRead, W: Write>(
    doc_dir: &Path,
    mut reader: R,
    mut writer: W,
) -> io::Result<()> {
    loop {
        match read_bounded_line(&mut reader, MCP_MAX_LINE_BYTES)? {
            LineRead::Eof => break,
            LineRead::TooLong => {
                let err = jsonrpc_err(
                    Value::Null,
                    -32600,
                    format!("Invalid Request: frame exceeds {MCP_MAX_LINE_BYTES} byte limit"),
                );
                serde_json::to_writer(&mut writer, &err)?;
                writer.write_all(b"\n")?;
                writer.flush()?;
            }
            LineRead::Line(bytes) => {
                if let Some(reply) = handle_mcp_message(doc_dir, &bytes) {
                    serde_json::to_writer(&mut writer, &reply)?;
                    writer.write_all(b"\n")?;
                    writer.flush()?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tempfile::TempDir;

    #[test]
    fn mcp_stdio_handles_initialize_notifications_tools_list_calls_and_oversized_frames() {
        let dir = TempDir::new().unwrap();
        let oversized = "x".repeat(MCP_MAX_LINE_BYTES + 128);
        let input = format!(
            concat!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2024-11-05"}}}}"#,
                "\n",
                r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#,
                "\n",
                r#"{{"jsonrpc":"2.0","id":2,"method":"ping"}}"#,
                "\n",
                r#"{{"jsonrpc":"2.0","id":3,"method":"tools/list"}}"#,
                "\n",
                r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"mi_snapshot","arguments":{{"sections":["status"]}}}}}}"#,
                "\n",
                r#"{{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{{"name":"mi_act","arguments":{{"intent":"undo"}}}}}}"#,
                "\n",
                r#"not-json"#,
                "\n",
                "{oversized}\n",
                r#"{{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{{"name":"mi_doctor","arguments":{{}}}}}}"#,
                "\n"
            ),
            oversized = oversized
        );

        let mut out = Vec::new();
        serve_stdio(dir.path(), Cursor::new(input.as_bytes()), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();

        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[0]["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(lines[0]["result"]["serverInfo"]["name"], "micro-input");

        assert_eq!(lines[1]["id"], 2);
        assert_eq!(lines[1]["result"], json!({}));

        assert_eq!(lines[2]["id"], 3);
        let tools_raw = serde_json::to_vec(&lines[2]["result"]).unwrap();
        assert_eq!(lines[2]["result"]["tools"].as_array().unwrap().len(), 4);
        assert!(tools_raw.len() < 6 * 1024);

        assert_eq!(lines[3]["id"], 4);
        assert_eq!(lines[3]["result"]["isError"], false);
        assert_eq!(
            lines[3]["result"]["structuredContent"]["result"]["mode"],
            "offline"
        );

        assert_eq!(lines[4]["id"], 5);
        assert_eq!(lines[4]["result"]["isError"], true);
        assert_eq!(
            lines[4]["result"]["structuredContent"]["error"]["code"],
            "app_not_running"
        );

        assert_eq!(lines[5]["error"]["code"], -32700);
        assert_eq!(lines[6]["error"]["code"], -32600);

        assert_eq!(lines[7]["id"], 6);
        assert_eq!(lines[7]["result"]["isError"], false);
        assert_eq!(
            lines[7]["result"]["structuredContent"]["result"]["mode"],
            "offline"
        );
    }
}
