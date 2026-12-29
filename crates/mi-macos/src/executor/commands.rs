use super::*;

pub fn submit_modifiers_for_adapter(adapter: &str) -> Vec<String> {
    if adapter.trim().eq_ignore_ascii_case("antigravity") {
        vec!["command".to_string()]
    } else {
        Vec::new()
    }
}

pub fn bundle_id_for_adapter(adapter: &str) -> Option<&'static str> {
    match adapter.trim().to_ascii_lowercase().as_str() {
        "antigravity" => Some("com.google.antigravity"),
        "cursor" => Some(mi_model::host_router::CURSOR_BUNDLE_ID),
        "codex" => Some("com.openai.codex"),
        "chatgpt" => Some("com.openai.atlas"),
        "dsh-desktop" | "dsh" | "deepseek" => Some("com.deepseek.dsh"),
        "grokbot" | "grok-bot" | "grok_bot" => Some("com.anysphere.sand"),
        _ => None,
    }
}

pub fn model_picker_navigation_key_code(command: &str) -> Option<u16> {
    match command.trim() {
        "model-picker-prev" | "search-prev" | "subagent-prev" => Some(0x7E),
        "model-picker-next" | "search-next" | "subagent-next" => Some(0x7D),
        "model-picker-effort-right" => Some(0x7C),
        "model-picker-effort-left" => Some(0x7B),
        "model-picker-confirm" | "search-confirm" | "subagent-confirm" => Some(KEY_CODE_RETURN),
        "model-picker-cancel" | "subagent-cancel" => Some(0x35),
        _ => None,
    }
}

pub fn native_shortcut_for_agent_command(
    adapter: &str,
    command: &str,
) -> Option<(u16, Vec<String>)> {
    let canonical = match adapter.trim().to_ascii_lowercase().as_str() {
        "dsh" | "deepseek" => "dsh-desktop".to_string(),
        other => other.to_string(),
    };
    let mods = |items: &[&str]| items.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
    match (canonical.as_str(), command.trim()) {
        ("antigravity", "focus-input") => Some((0x25, mods(&["command"]))),
        ("antigravity", "search") => Some((0x28, mods(&["command"]))),
        ("antigravity", "new-chat" | "new-or-stop") => Some((0x2D, mods(&["command"]))),
        ("antigravity", "model" | "effort" | "model-picker-open") => {
            Some((0x2C, mods(&["command"])))
        }
        ("antigravity", "project" | "prev-project" | "next-project") => {
            Some((0x29, mods(&["command"])))
        }
        ("antigravity", "terminal") => Some((0x26, mods(&["command"]))),
        ("antigravity", "dictation" | "push-to-talk") => Some((0x2E, mods(&["control"]))),
        ("antigravity", "split-right") => Some((0x02, mods(&["command"]))),
        (
            "antigravity" | "dsh-desktop",
            "prev-conversation" | "working-prev" | "completed-prev" | "attention-prev",
        ) => Some((0x7E, mods(&["option"]))),
        (
            "antigravity" | "dsh-desktop",
            "next-conversation" | "working-next" | "completed-next" | "attention-next",
        ) => Some((0x7D, mods(&["option"]))),
        ("dsh-desktop", "new-chat" | "new-or-stop") => Some((0x2D, mods(&["command"]))),
        ("dsh-desktop", "search" | "focus-input") => Some((0x28, mods(&["command"]))),
        ("dsh-desktop", "model" | "effort" | "model-picker-open") => {
            Some((0x2C, mods(&["command"])))
        }
        ("dsh-desktop", "project" | "prev-project" | "next-project") => {
            Some((0x1F, mods(&["command"])))
        }
        ("dsh-desktop", "terminal") => Some((0x32, mods(&["control"]))),
        ("dsh-desktop", "browser") => Some((0x11, mods(&["command"]))),
        ("codex", "new-chat" | "new-or-stop") => Some((0x2D, mods(&["command"]))),
        ("codex", "search") => Some((0x28, mods(&["command"]))),
        ("codex", "model" | "effort" | "model-picker-open") => {
            Some((0x2E, mods(&["control", "shift"])))
        }
        ("cursor", "model" | "effort" | "model-picker-open") => Some((0x2C, mods(&["command"]))),
        ("codex", "live-voice") => Some((0x09, mods(&["control", "shift"]))),
        ("codex", "new-tab") => Some((0x11, mods(&["command"]))),
        ("codex", "side-chat") => Some((0x01, mods(&["command", "option"]))),
        ("codex", "terminal") => Some((0x32, mods(&["control"]))),
        ("codex", "cycle-workspace-layout") => Some((0x0B, mods(&["command", "shift"]))),
        ("chatgpt", "new-chat") => Some((0x2D, mods(&["command"]))),
        ("chatgpt", "search") => Some((0x03, mods(&["command"]))),
        ("chatgpt", "model") => Some((0x30, mods(&["shift"]))),
        (_, "approve") => Some((KEY_CODE_RETURN, mods(&["command"]))),
        (_, "deny") => Some((0x35, Vec::new())),
        _ => None,
    }
}

pub fn parse_dial_scroll_command(adapter: &str, command: &str) -> Option<DialScrollRequest> {
    let target_bundle_id = bundle_id_for_adapter(adapter)
        .unwrap_or("frontmost-editor")
        .to_string();
    let trimmed = command.trim();
    match trimmed {
        "scroll-up" => Some(DialScrollRequest {
            target_bundle_id,
            delta_lines: -4,
            jump_to_bottom: false,
            sidebar: false,
        }),
        "scroll-down" => Some(DialScrollRequest {
            target_bundle_id,
            delta_lines: 4,
            jump_to_bottom: false,
            sidebar: false,
        }),
        "scroll-up-fast" => Some(DialScrollRequest {
            target_bundle_id,
            delta_lines: -12,
            jump_to_bottom: false,
            sidebar: false,
        }),
        "scroll-down-fast" => Some(DialScrollRequest {
            target_bundle_id,
            delta_lines: 12,
            jump_to_bottom: false,
            sidebar: false,
        }),
        "sidebar-scroll-up" => Some(DialScrollRequest {
            target_bundle_id,
            delta_lines: -4,
            jump_to_bottom: false,
            sidebar: true,
        }),
        "sidebar-scroll-down" => Some(DialScrollRequest {
            target_bundle_id,
            delta_lines: 4,
            jump_to_bottom: false,
            sidebar: true,
        }),
        "scroll-to-bottom" | "jump-to-bottom" => Some(DialScrollRequest {
            target_bundle_id,
            delta_lines: 120,
            jump_to_bottom: true,
            sidebar: false,
        }),
        other => {
            let lines = other.strip_prefix("scroll-lines:")?.parse::<i32>().ok()?;
            if lines == 0 {
                return None;
            }
            Some(DialScrollRequest {
                target_bundle_id,
                delta_lines: lines.clamp(-20, 20),
                jump_to_bottom: false,
                sidebar: false,
            })
        }
    }
}

// Resolve before checking accessibility so unsupported commands have no OS effects.
pub(super) enum AgentEffect<'a> {
    PickerKey(&'a str, u16),
    Scroll(DialScrollRequest),
    Submit(Option<&'a str>),
    Insert(&'a str),
    Model,
    Subagent,
    Dictation,
    Focus,
    NewConversation,
    SideQuestion,
    Browser,
    SidePanel(bool),
    Grouping(AntigravitySidebarGrouping),
    CodexSidebar(crate::managed_controls::CodexSidebarView),
    Archive,
    CopyId,
    CopyCodexDeeplink,
    Reasoning(CodexReasoningAction),
    LiveVoice,
    Shortcut(u16, Vec<String>),
    PulseFn,
}

impl<'a> AgentEffect<'a> {
    pub(super) fn resolve(adapter: &str, command: &'a str) -> Option<Self> {
        use AgentEffect::*;
        if let Some(key) = model_picker_navigation_key_code(command) {
            return Some(PickerKey(command.trim(), key));
        }
        if let Some(prompt) = command.strip_prefix("submit-prompt:") {
            return Some(Submit(Some(prompt.trim_end_matches(['\r', '\n']))));
        }
        if let Some(prompt) = command.strip_prefix("prompt:") {
            return Some(Insert(prompt.trim_end_matches(['\r', '\n'])));
        }
        Some(match (adapter, command) {
            (_, "submit") => Submit(None),
            (_, "model" | "model-picker-open") if is_managed_adapter(adapter) => Model,
            (_, "subagent" | "subagent-open") => Subagent,
            (_, "toggle-dictation") => Dictation,
            (_, "focus-input") => Focus,
            (_, "new-conversation-in-project") => NewConversation,
            ("antigravity", "side-question") => SideQuestion,
            ("antigravity", "browser") => Browser,
            ("antigravity" | "codex", "open-side-panel" | "close-side-panel") => {
                SidePanel(command == "open-side-panel")
            }
            ("antigravity", "sidebar-group-by-status") => {
                Grouping(AntigravitySidebarGrouping::Status)
            }
            ("antigravity", "sidebar-group-by-project") => {
                Grouping(AntigravitySidebarGrouping::Project)
            }
            ("codex", "sidebar-activity-view") => {
                CodexSidebar(crate::managed_controls::CodexSidebarView::Activity)
            }
            ("codex", "sidebar-project-view") => {
                CodexSidebar(crate::managed_controls::CodexSidebarView::Project)
            }
            ("antigravity", "archive-conversation") => Archive,
            ("antigravity", "copy-conversation-id") => CopyId,
            ("codex", "copy-deeplink") => CopyCodexDeeplink,
            ("codex", "effort-down") => Reasoning(CodexReasoningAction::DecreaseEffort),
            ("codex", "effort-up") => Reasoning(CodexReasoningAction::IncreaseEffort),
            ("codex", "toggle-fast-mode") => Reasoning(CodexReasoningAction::ToggleFastMode),
            (_, "live-voice") if adapter != "codex" => LiveVoice,
            _ => {
                if let Some(request) = parse_dial_scroll_command(adapter, command) {
                    Scroll(request)
                } else if let Some((key, modifiers)) =
                    native_shortcut_for_agent_command(adapter, command)
                {
                    Shortcut(key, modifiers)
                } else if matches!(command, "dictation" | "push-to-talk") {
                    PulseFn
                } else {
                    return None;
                }
            }
        })
    }
}

pub(super) fn infer_managed_adapter_from_profile_id(profile_id: &str) -> Option<&'static str> {
    let lower = profile_id.trim().to_ascii_lowercase();
    if lower.contains("codex") {
        Some("codex")
    } else if lower.contains("dsh") || lower.contains("deepseek") {
        Some("dsh-desktop")
    } else if lower.contains("antigravity") {
        Some("antigravity")
    } else {
        None
    }
}

pub(super) fn is_managed_adapter(adapter: &str) -> bool {
    crate::managed_controls::managed_adapter(adapter).is_ok()
}

pub(super) fn is_composer_shortcut_adapter(adapter: &str) -> bool {
    matches!(
        crate::ax_catalog::ManagedAdapter::parse(adapter),
        Some(
            crate::ax_catalog::ManagedAdapter::Antigravity | crate::ax_catalog::ManagedAdapter::Dsh
        )
    )
}

pub(super) fn managed_adapter_for_bundle(bundle: &str) -> Option<&'static str> {
    match bundle {
        "com.google.antigravity" => Some("antigravity"),
        "com.deepseek.dsh" => Some("dsh-desktop"),
        "com.openai.codex" => Some("codex"),
        "com.anysphere.sand" => Some("grokbot"),
        _ => None,
    }
}
