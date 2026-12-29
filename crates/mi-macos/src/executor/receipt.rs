use super::*;

pub(super) fn now_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostActionReceipt {
    pub action_type: String,
    pub binding_id: String,
    pub detail: String,
    pub outcome: String,
    pub profile_id: String,
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_byte_len: Option<usize>,
    pub timestamp_ms: u64,
}

impl HostActionReceipt {
    pub fn succeeded(&self) -> bool {
        matches!(
            self.outcome.as_str(),
            "executed" | "simulated" | "delivered"
        )
    }

    pub fn append_to_audit_log(&self, path: &Path) -> io::Result<()> {
        let mut line = serde_json::to_string(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        line.push('\n');
        let mut file =
            crate::private_fs::open_private_file(path, crate::private_fs::PrivateOpenMode::Append)
                .map_err(io::Error::other)?;
        file.write_all(line.as_bytes())
    }
}

pub(crate) struct ActionDescriptor {
    pub action_type: String,
    pub target: String,
    pub detail: String,
    pub text_byte_len: Option<usize>,
}

pub(crate) fn describe_resolved_action(action: &ResolvedHostAction) -> ActionDescriptor {
    match action {
        ResolvedHostAction::Shortcut {
            key,
            modifiers,
            target_bundle_id,
            ..
        } => {
            let detail = if modifiers.is_empty() {
                key.clone()
            } else {
                format!("{}+{}", modifiers.join("+"), key)
            };
            ActionDescriptor {
                action_type: "shortcut".to_string(),
                target: target_bundle_id
                    .clone()
                    .unwrap_or_else(|| "frontmost-editor".to_string()),
                detail,
                text_byte_len: None,
            }
        }
        ResolvedHostAction::PasteText {
            text,
            target_bundle_id,
            adapter,
            no_newline,
            submit,
        } => {
            let sanitized = if *no_newline {
                text.trim_end_matches(['\r', '\n'])
            } else {
                text.as_str()
            };
            let byte_len = sanitized.len();
            let target = adapter
                .clone()
                .or_else(|| target_bundle_id.clone())
                .unwrap_or_else(|| "frontmost-editor".to_string());
            let detail = if *submit {
                format!("submit=true (bytes={byte_len})")
            } else {
                format!("no_newline={no_newline} (bytes={byte_len})")
            };
            ActionDescriptor {
                action_type: "paste_text".to_string(),
                target,
                detail,
                text_byte_len: Some(byte_len),
            }
        }
        ResolvedHostAction::OpenApp { bundle_id } => ActionDescriptor {
            action_type: "open_app".to_string(),
            target: bundle_id.clone(),
            detail: bundle_id.clone(),
            text_byte_len: None,
        },
        ResolvedHostAction::ShellCommand {
            command,
            working_directory,
        } => ActionDescriptor {
            action_type: "shell_command".to_string(),
            target: redact_home_path(working_directory),
            detail: format!("sh ({}B)", command.len()),
            text_byte_len: Some(command.len()),
        },
        ResolvedHostAction::OpenUrl { url } => {
            let host = url
                .split("://")
                .nth(1)
                .and_then(|rest| rest.split('/').next())
                .filter(|h| !h.is_empty())
                .unwrap_or("url")
                .to_string();
            ActionDescriptor {
                action_type: "open_url".to_string(),
                target: "default-browser".to_string(),
                detail: host,
                text_byte_len: Some(url.len()),
            }
        }
        ResolvedHostAction::AgentCommand { adapter, command } => {
            if adapter == "rex" && command.starts_with("stop:") {
                return ActionDescriptor {
                    action_type: "agent_command".into(),
                    target: "rex".into(),
                    detail: "rex/stop".into(),
                    text_byte_len: None,
                };
            }
            if let Some(prompt) = command.strip_prefix("prompt:") {
                let sanitized = prompt.trim_end_matches(['\r', '\n']);
                ActionDescriptor {
                    action_type: "agent_command".to_string(),
                    target: adapter.clone(),
                    detail: format!("{adapter}/prompt (bytes={})", sanitized.len()),
                    text_byte_len: Some(sanitized.len()),
                }
            } else if let Some(prompt) = command.strip_prefix("submit-prompt:") {
                let sanitized = prompt.trim_end_matches(['\r', '\n']);
                ActionDescriptor {
                    action_type: "agent_command".to_string(),
                    target: adapter.clone(),
                    detail: format!("{adapter}/submit-prompt (bytes={})", sanitized.len()),
                    text_byte_len: Some(sanitized.len()),
                }
            } else {
                ActionDescriptor {
                    action_type: "agent_command".to_string(),
                    target: adapter.clone(),
                    detail: format!("{adapter}/{command}"),
                    text_byte_len: None,
                }
            }
        }
        ResolvedHostAction::FocusSession { adapter, session } => ActionDescriptor {
            action_type: "focus_session".to_string(),
            target: adapter.clone(),
            detail: format!("{adapter}:{session}"),
            text_byte_len: None,
        },
        ResolvedHostAction::MacroSequence { events } => {
            let key_events = events
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        ResolvedMacroEvent::Press { .. } | ResolvedMacroEvent::Release { .. }
                    )
                })
                .count();
            let delay_events = events.len() - key_events;
            ActionDescriptor {
                action_type: "macro_sequence".to_string(),
                target: "frontmost-editor".to_string(),
                detail: format!(
                    "steps={} keys={} delays={}",
                    events.len(),
                    key_events,
                    delay_events
                ),
                text_byte_len: None,
            }
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct SimulatedHostActionExecutor;

impl SimulatedHostActionExecutor {
    pub fn new() -> Self {
        Self
    }

    pub fn execute(
        &self,
        profile_id: &str,
        binding_id: &str,
        action: &ResolvedHostAction,
    ) -> HostActionReceipt {
        let desc = describe_resolved_action(action);
        HostActionReceipt {
            action_type: desc.action_type,
            binding_id: binding_id.to_string(),
            detail: desc.detail,
            outcome: "simulated".to_string(),
            profile_id: profile_id.to_string(),
            target: desc.target,
            text_byte_len: desc.text_byte_len,
            timestamp_ms: now_timestamp_ms(),
        }
    }

    pub fn execute_and_record(
        &self,
        profile_id: &str,
        binding_id: &str,
        action: &ResolvedHostAction,
        audit_log_path: &Path,
    ) -> io::Result<HostActionReceipt> {
        let receipt = self.execute(profile_id, binding_id, action);
        receipt.append_to_audit_log(audit_log_path)?;
        Ok(receipt)
    }
}
