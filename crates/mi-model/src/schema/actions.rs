use super::tokens::DEVICE_KEY_TOKENS;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub const MAX_MULTI_TERM_MS: u32 = 60_000;
pub const MAX_MULTI_DEPTH: usize = 16;
pub const MAX_GRAPH_ACTIONS: usize = 4096;
pub const MAX_GRAPH_PROFILES: usize = 256;
pub const MAX_GRAPH_LAYERS: usize = 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LocalMulti {
    pub format_version: u32,
    pub term_ms: u32,
    pub tap: Option<ActionReference>,
    pub double_tap: Option<ActionReference>,
    pub hold: Option<ActionReference>,
    pub tap_hold: Option<ActionReference>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionReference {
    Macro { action_id: String },
    Action { action_id: String },
}
impl ActionReference {
    pub fn id(&self) -> &str {
        match self {
            Self::Macro { action_id } | Self::Action { action_id } => action_id,
        }
    }
}
impl LocalMulti {
    pub fn branches(&self) -> [(&str, Option<&ActionReference>); 4] {
        [
            ("单击", self.tap.as_ref()),
            ("双击", self.double_tap.as_ref()),
            ("长按", self.hold.as_ref()),
            ("点击后长按", self.tap_hold.as_ref()),
        ]
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.format_version != 1 || self.term_ms == 0 || self.term_ms > MAX_MULTI_TERM_MS {
            return Err(format!(
                "本地 Multi 版本不支持，或本地判定时长超出 1..={MAX_MULTI_TERM_MS} 毫秒范围；固件范围未知"
            ));
        }
        for (_, r) in self.branches() {
            if let Some(r) = r {
                uuid::Uuid::parse_str(r.id()).map_err(|_| "Multi 分支必须引用文档内动作 UUID")?;
            }
        }
        Ok(())
    }
}
pub fn is_local_multi(a: &Action) -> bool {
    a.payload["type"] == "local_multi"
}
pub fn local_multi(a: &Action) -> Option<LocalMulti> {
    match serde_json::from_value(a.payload.clone()).ok()? {
        ActionKind::LocalMulti { multi } if multi.format_version == 1 => Some(multi),
        _ => None,
    }
}
pub fn is_local_macro(action: &Action) -> bool {
    action.payload["type"] == "local_macro"
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionKind {
    DeviceKey {
        token: String,
    },
    LocalMulti {
        multi: LocalMulti,
    },
    LocalMacro {
        macro_sequence: crate::macro_sequence::LocalMacro,
    },
    Shortcut {
        key: String,
        modifiers: Vec<String>,
        target: String,
    },
    Text {
        text: String,
    },
    OpenUrl {
        url: String,
    },
    OpenApp {
        bundle_id: String,
    },
    ShellCommand {
        command: String,
        working_directory: String,
    },
    AgentCommand {
        adapter: String,
        command: String,
    },
    FocusSession {
        adapter: String,
        session: String,
    },
    SkillReference {
        adapter: String,
        skill: String,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Action {
    pub id: String,
    pub name: String,
    pub category: String,
    pub detail: String,
    pub payload: Value,
}
impl Action {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.name.len() > 256 {
            return Err("动作名称应为 1–256 字节".into());
        }
        let kind: ActionKind =
            serde_json::from_value(self.payload.clone()).map_err(|_| "动作参数未知或格式不正确")?;
        let bounded = |s: &str| !s.trim().is_empty() && s.len() <= 16384;
        let valid = match kind {
            ActionKind::DeviceKey { token } => DEVICE_KEY_TOKENS.contains(&token.as_str()),
            ActionKind::LocalMacro { macro_sequence } => return macro_sequence.validate(),
            ActionKind::LocalMulti { multi } => return multi.validate(),
            ActionKind::Shortcut {
                key,
                modifiers,
                target,
            } => {
                bounded(&key)
                    && (if target.contains('.') {
                        super::targets::is_valid_bundle_id(&target)
                    } else {
                        super::targets::is_valid_symbolic_shortcut_target(&target)
                    })
                    && modifiers.len() <= 8
                    && modifiers
                        .iter()
                        .all(|m| ["command", "shift", "option", "control"].contains(&m.as_str()))
            }
            ActionKind::Text { text } => bounded(&text),
            ActionKind::OpenUrl { url } => super::targets::validate_open_url(&url).is_ok(),
            ActionKind::OpenApp { bundle_id } => super::targets::is_valid_bundle_id(&bundle_id),
            ActionKind::ShellCommand {
                command,
                working_directory,
            } => {
                bounded(&command)
                    && !command.bytes().any(|b| b == 0)
                    && bounded(&working_directory)
                    && !working_directory.bytes().any(|b| b == 0)
                    && working_directory.starts_with('/')
            }
            ActionKind::AgentCommand { adapter, command } => bounded(&adapter) && bounded(&command),
            ActionKind::FocusSession { adapter, session } => bounded(&adapter) && bounded(&session),
            ActionKind::SkillReference { adapter, skill } => bounded(&adapter) && bounded(&skill),
        };
        if valid {
            Ok(())
        } else {
            Err("动作参数为空、过长或不合法".into())
        }
    }
}
