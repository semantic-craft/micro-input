use mi_ipc::agent_protocol::{AgentQueryTarget, AgentSection, AGENT_API_VERSION};
use serde_json::{json, Value};

pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const SAFE_INTENTS: &[&str] = &[
    "switch_profile",
    "browse_profile",
    "select_layer",
    "select_slot",
    "create_profile",
    "rename_profile",
    "duplicate_profile",
    "create_layer",
    "rename_layer",
    "duplicate_layer",
    "bind_slot_action",
    "unbind_slot",
    "set_lighting",
    "toggle_execution",
    "set_profile_locked",
    "set_ui_language",
    "set_bottom_row_layout",
    "toggle_quick_switch_profile",
    "acknowledge_sessions",
    "undo",
    "redo",
    "refresh_device",
    "export_diagnostics",
];

pub const CONFIRM_REQUIRED_INTENTS: &[&str] = &[
    "delete_profile",
    "delete_layer",
    "delete_macro",
    "delete_multi",
    "reset_board_layer_plan",
    "restore_default_layout",
    "reset_layer_lighting",
    "confirm_staged_preset_import",
];

pub const DENIED_INTENTS: &[&str] = &[
    "firmware_install",
    "firmware_prepare",
    "firmware_download",
    "firmware_check",
    "enable_shell_execution",
    "set_command_execution_enabled",
    "raw_shell_command",
    "paste_text",
    "assign_custom_text",
    "simulate_key_press",
    "send_agent_prompt",
    "v070_write_config",
    "v070_rename_device",
    "v070_set_deadzone",
    "v070_set_pm",
    "v070_set_joystick_mode",
    "v070_apply_mouse_config",
    "v070_apply_mouse_preset",
    "v070_apply_sa_rgb",
    "provision_board_layers",
    "restore_board_layers",
    "take_prepared_candidate",
    "import_preset",
    "stage_preset_import",
];

pub fn mcp_tools() -> Vec<Value> {
    let sections: Vec<&str> = AgentSection::ALL.iter().map(|s| s.as_str()).collect();
    let targets: Vec<&str> = AgentQueryTarget::ALL.iter().map(|t| t.as_str()).collect();

    vec![
        json!({
            "name": "mi_snapshot",
            "description": "Read a bounded snapshot of Micro Input state (live over IPC, or read-only offline fallback).",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "sections": {
                        "type": "array",
                        "items": { "type": "string", "enum": sections },
                        "description": "Optional subset of sections to include."
                    }
                }
            }
        }),
        json!({
            "name": "mi_query",
            "description": "Query a Micro Input profile, layer, slot, action catalog, session strip, device, diagnostics summary, or capabilities.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["target"],
                "properties": {
                    "target": { "type": "string", "enum": targets },
                    "profile_id": { "type": "string" },
                    "layer_id": { "type": "string" },
                    "slot": { "type": "integer", "minimum": 0, "maximum": 19 },
                    "filter": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                }
            }
        }),
        json!({
            "name": "mi_act",
            "description": "Execute a high-level intent on the running Micro Input app with dry_run, expected_revision, and 2-step confirm_token support.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["intent"],
                "properties": {
                    "intent": { "type": "string", "description": "Intent name from capabilities." },
                    "args": { "type": "object", "description": "Intent-specific JSON arguments." },
                    "dry_run": { "type": "boolean", "default": false },
                    "confirm_token": { "type": "string", "description": "One-time token issued by a dry_run call for a confirm_required intent." },
                    "expected_revision": { "type": "integer", "minimum": 0 }
                }
            }
        }),
        json!({
            "name": "mi_doctor",
            "description": "Check Micro Input instance lock, agent socket, CLI PATH symlink, competing Input app, and version health.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {}
            }
        }),
    ]
}

pub fn build_manifest() -> Value {
    let sections: Vec<&str> = AgentSection::ALL.iter().map(|s| s.as_str()).collect();
    let targets: Vec<&str> = AgentQueryTarget::ALL.iter().map(|t| t.as_str()).collect();

    json!({
        "name": "mi",
        "cli_version": CLI_VERSION,
        "api_version": AGENT_API_VERSION,
        "global_flags": [
            "--doc-dir <path>",
            "--json",
            "--help",
            "-h",
            "--version",
            "-V"
        ],
        "exit_codes": {
            "0": "ok",
            "2": "invalid_request | unsupported_version | cli_arg_error",
            "3": "app_not_running | socket_unavailable",
            "4": "policy_denied | confirm_required | invalid_confirm_token",
            "5": "conflict | stale_revision | busy",
            "6": "not_found | runtime_error | hardware_error"
        },
        "subcommands": [
            {
                "name": "status",
                "description": "Show live app status or offline read-only document status.",
                "flags": ["--doc-dir <path>", "--json"]
            },
            {
                "name": "snapshot",
                "description": "Read a bounded multi-section snapshot (live or offline read-only).",
                "flags": ["--sections <csv>", "--doc-dir <path>", "--json"],
                "sections": sections
            },
            {
                "name": "query",
                "description": "Query a single target entity or filtered list (live or offline read-only).",
                "args": ["<target>"],
                "targets": targets,
                "flags": ["--profile <id>", "--layer <id>", "--slot <n>", "--filter <text>", "--limit <n>", "--doc-dir <path>", "--json"]
            },
            {
                "name": "act",
                "description": "Execute a high-level intent on the running Micro Input app (live only).",
                "args": ["<intent>"],
                "flags": ["--args-json <json>", "--params-json <json>", "--dry-run", "--confirm-token <token>", "--expected-revision <u64>", "--doc-dir <path>", "--json"]
            },
            {
                "name": "doctor",
                "description": "Run local diagnostics on instance.lock, agent.sock, CLI symlink, and versions.",
                "flags": ["--doc-dir <path>", "--app-path <path>", "--cli-link <path>", "--json"]
            },
            {
                "name": "manifest",
                "description": "Emit machine-readable CLI and MCP capability manifest.",
                "flags": ["--json"]
            },
            {
                "name": "mcp",
                "description": "Start the 4-tool stdio JSON-RPC 2.0 MCP server.",
                "flags": ["--doc-dir <path>"]
            },
            {
                "name": "draft",
                "description": "Legacy v1 local draft proposal interface (read | validate | patch via stdin JSON).",
                "args": ["read|validate|patch"]
            }
        ],
        "mcp": {
            "transport": "stdio",
            "protocol": "jsonrpc-2.0",
            "command": ["mi", "mcp"],
            "tools": mcp_tools()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_tool_surface_is_exactly_four_tools_and_under_six_kilobytes() {
        let tools = mcp_tools();
        assert_eq!(tools.len(), 4);
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            vec!["mi_snapshot", "mi_query", "mi_act", "mi_doctor"]
        );

        let list_payload = serde_json::to_vec(&json!({ "tools": tools })).unwrap();
        assert!(
            list_payload.len() < 6 * 1024,
            "tools/list payload {} bytes exceeded 6 KiB cap",
            list_payload.len()
        );
    }

    #[test]
    fn manifest_includes_mcp_command_and_four_tools() {
        let manifest = build_manifest();
        assert_eq!(manifest["api_version"], AGENT_API_VERSION);
        assert_eq!(manifest["mcp"]["command"], json!(["mi", "mcp"]));
        assert_eq!(manifest["mcp"]["tools"].as_array().unwrap().len(), 4);
    }
}
