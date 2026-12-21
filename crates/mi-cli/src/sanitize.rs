pub use mi_ipc::{
    is_prompt_or_paste_command, redact_user_paths, sanitize_external_text, UntrustedExternalText,
    EXTERNAL_TEXT_MAX_CHARS, TRUST_UNTRUSTED_EXTERNAL,
};
use mi_model::draft::{Action, ActionKind};
use serde_json::{json, Value};

pub fn summarize_action_safe(action: &Action, command_execution_enabled: bool) -> Value {
    let cap = mi_model::action_library::capability(action, command_execution_enabled);
    let (kind, has_redacted_body, detail_meta) =
        match serde_json::from_value::<ActionKind>(action.payload.clone()) {
            Ok(ActionKind::DeviceKey { token }) => ("device_key", false, json!({ "token": token })),
            Ok(ActionKind::Shortcut {
                key,
                modifiers,
                target,
            }) => (
                "shortcut",
                false,
                json!({ "key": key, "modifiers": modifiers, "target": target }),
            ),
            Ok(ActionKind::Text { .. }) => ("text", true, json!({})),
            Ok(ActionKind::ShellCommand { .. }) => ("shell_command", true, json!({})),
            Ok(ActionKind::OpenUrl { .. }) => ("open_url", true, json!({})),
            Ok(ActionKind::OpenApp { bundle_id }) => (
                "open_app",
                false,
                json!({ "bundle_id": sanitize_external_text(&bundle_id).0 }),
            ),
            Ok(ActionKind::AgentCommand { adapter, command }) => {
                let safe_adapter = sanitize_external_text(&adapter).0;
                if is_prompt_or_paste_command(&command) {
                    (
                        "agent_command",
                        true,
                        json!({ "adapter": safe_adapter, "command_kind": "prompt_or_paste" }),
                    )
                } else {
                    (
                        "agent_command",
                        false,
                        json!({
                            "adapter": safe_adapter,
                            "command": sanitize_external_text(&command).0,
                        }),
                    )
                }
            }
            Ok(ActionKind::FocusSession { adapter, .. }) => (
                "focus_session",
                false,
                json!({ "adapter": sanitize_external_text(&adapter).0 }),
            ),
            Ok(ActionKind::SkillReference { adapter, skill }) => (
                "skill_reference",
                false,
                json!({
                    "adapter": sanitize_external_text(&adapter).0,
                    "skill": sanitize_external_text(&skill).0,
                }),
            ),
            Ok(ActionKind::LocalMacro { macro_sequence }) => (
                "local_macro",
                false,
                json!({ "step_count": macro_sequence.events.len() }),
            ),
            Ok(ActionKind::LocalMulti { multi }) => {
                ("local_multi", false, json!({ "term_ms": multi.term_ms }))
            }
            Err(_) => ("unknown", true, json!({})),
        };

    json!({
        "action_id": action.id,
        "name": sanitize_external_text(&action.name).0,
        "category": sanitize_external_text(&action.category).0,
        "kind": kind,
        "host_required": cap.host_required,
        "execution_available": cap.execution_available,
        "has_redacted_body": has_redacted_body,
        "meta": detail_meta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_action_safe_omits_sensitive_payload_bodies() {
        let sensitive = [
            Action {
                id: "a1".into(),
                name: "Paste secret".into(),
                category: "Text".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::Text {
                    text: "SUPER_SECRET_TOKEN".into(),
                })
                .unwrap(),
            },
            Action {
                id: "a2".into(),
                name: "Run shell".into(),
                category: "Shell".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::ShellCommand {
                    command: "curl -H 'Bearer xyz'".into(),
                    working_directory: "/tmp".into(),
                })
                .unwrap(),
            },
            Action {
                id: "a3".into(),
                name: "Open secret URL".into(),
                category: "Web".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::OpenUrl {
                    url: "https://example.invalid/?token=secret".into(),
                })
                .unwrap(),
            },
            Action {
                id: "a4".into(),
                name: "Send prompt".into(),
                category: "Agent".into(),
                detail: String::new(),
                payload: serde_json::to_value(ActionKind::AgentCommand {
                    adapter: "codex".into(),
                    command: "submit-prompt:PRIVATE_PROMPT".into(),
                })
                .unwrap(),
            },
        ];

        for action in &sensitive {
            let summary = summarize_action_safe(action, false);
            let encoded = summary.to_string();
            assert_eq!(summary["has_redacted_body"], true, "{summary}");
            assert_ne!(summary["kind"], "unknown", "{summary}");
            assert!(!encoded.contains("SUPER_SECRET_TOKEN"));
            assert!(!encoded.contains("Bearer xyz"));
            assert!(!encoded.contains("token=secret"));
            assert!(!encoded.contains("PRIVATE_PROMPT"));
        }
    }
}
