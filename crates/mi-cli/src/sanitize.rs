use mi_model::draft::{Action, ActionKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const EXTERNAL_TEXT_MAX_CHARS: usize = 120;
pub const TRUST_UNTRUSTED_EXTERNAL: &str = "untrusted_external";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UntrustedExternalText {
    pub text: String,
    pub untrusted_external_text: bool,
    pub trust: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

impl UntrustedExternalText {
    pub fn from_raw(raw: &str) -> Self {
        let (text, truncated) = sanitize_external_text(raw);
        Self {
            text,
            untrusted_external_text: true,
            trust: TRUST_UNTRUSTED_EXTERNAL.to_string(),
            truncated,
        }
    }
}

pub fn redact_user_paths(raw: &str) -> String {
    let home = std::env::var("HOME").ok();
    redact_user_paths_with_home(raw, home.as_deref())
}

pub(crate) fn redact_user_paths_with_home(raw: &str, home: Option<&str>) -> String {
    let after_home = if let Some(home_dir) = home
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| !h.is_empty() && *h != "/")
    {
        replace_home_prefix_occurrences(raw, home_dir)
    } else {
        raw.to_string()
    };
    replace_users_segment_occurrences(&after_home)
}

fn is_path_boundary(b: u8) -> bool {
    b == b'/'
        || b.is_ascii_whitespace()
        || b < 0x20
        || b == 0x7F
        || matches!(
            b,
            b'"' | b'\''
                | b','
                | b';'
                | b':'
                | b')'
                | b'('
                | b'['
                | b']'
                | b'{'
                | b'}'
                | b'>'
                | b'<'
                | b'='
        )
}

fn replace_home_prefix_occurrences(input: &str, home_dir: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(home_dir) {
        out.push_str(&rest[..idx]);
        let after_idx = idx + home_dir.len();
        let at_boundary = after_idx == rest.len() || is_path_boundary(rest.as_bytes()[after_idx]);
        if at_boundary {
            out.push('~');
        } else {
            out.push_str(home_dir);
        }
        rest = &rest[after_idx..];
    }
    out.push_str(rest);
    out
}

fn replace_users_segment_occurrences(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let rem = &input[i..];
        let matches_users = rem.len() >= 7
            && rem.as_bytes()[..7].eq_ignore_ascii_case(b"/users/")
            && (i == 0
                || is_path_boundary(bytes[i - 1])
                || bytes[i - 1] == b'('
                || bytes[i - 1] == b'=');
        if matches_users {
            let user_start = i + 7;
            let mut user_end = user_start;
            while user_end < bytes.len() && !is_path_boundary(bytes[user_end]) {
                user_end += 1;
            }
            let username = &input[user_start..user_end];
            if !username.is_empty() && !username.eq_ignore_ascii_case("shared") {
                out.push('~');
                i = user_end;
                continue;
            }
        }
        let ch = rem.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_ansi_sequences(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1B {
            if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                i += 2;
                while i < bytes.len() && (0x20..=0x3F).contains(&bytes[i]) {
                    i += 1;
                }
                if i < bytes.len() && (0x40..=0x7E).contains(&bytes[i]) {
                    i += 1;
                }
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1] == b']' {
                i += 2;
                while i < bytes.len() {
                    if bytes[i] == 0x07 {
                        i += 1;
                        break;
                    }
                    if bytes[i] == 0x1B && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            i += 1;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn sanitize_external_text(raw: &str) -> (String, bool) {
    let stripped = strip_ansi_sequences(raw);
    let mut normalized = String::with_capacity(stripped.len());
    let mut prev_space = true;
    for ch in stripped.chars() {
        if matches!(ch, '\n' | '\r' | '\t') || ch.is_whitespace() {
            if !prev_space {
                normalized.push(' ');
                prev_space = true;
            }
        } else if (ch as u32) < 0x20 || ch == '\x7F' || ch.is_control() {
            continue;
        } else {
            normalized.push(ch);
            prev_space = false;
        }
    }
    let redacted = redact_user_paths(normalized.trim_end());
    let mut out = String::new();
    let mut truncated = false;
    for (count, ch) in redacted.chars().enumerate() {
        if count >= EXTERNAL_TEXT_MAX_CHARS {
            truncated = true;
            break;
        }
        out.push(ch);
    }
    (out, truncated)
}

pub fn is_prompt_or_paste_command(command: &str) -> bool {
    let lower = command.trim().to_ascii_lowercase();
    lower.starts_with("prompt:")
        || lower.starts_with("submit-prompt:")
        || lower.starts_with("paste:")
}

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
    fn sanitize_strips_ansi_control_chars_redacts_paths_and_caps_length() {
        let user_path = concat!("/Us", "ers/alice/secret/file.txt");
        let raw = format!("\x1b[31mHello\x1b[0m\x07\t\n{user_path}   world");
        let (clean, truncated) = sanitize_external_text(&raw);
        assert!(!truncated);
        assert_eq!(clean, "Hello ~/secret/file.txt world");
        assert!(!clean.contains("alice"));

        let long = "a".repeat(200);
        let (capped, was_truncated) = sanitize_external_text(&long);
        assert!(was_truncated);
        assert_eq!(capped.chars().count(), EXTERNAL_TEXT_MAX_CHARS);
    }

    #[test]
    fn redact_user_paths_preserves_shared_and_redacts_custom_home() {
        let input = "/Users/Shared/data and /custom/home/docs and /custom/home_other";
        let redacted = redact_user_paths_with_home(input, Some("/custom/home"));
        assert_eq!(
            redacted,
            "/Users/Shared/data and ~/docs and /custom/home_other"
        );
    }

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
