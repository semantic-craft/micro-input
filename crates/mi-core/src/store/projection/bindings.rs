use super::*;
pub(in crate::store) fn matches_logical_slot(logical_control: &str, slot: u32) -> bool {
    logical_control
        .strip_prefix("logical-")
        .and_then(|s| s.parse::<u32>().ok())
        == Some(slot)
}

pub(in crate::store) fn resolve_slot_graph_action_id(
    layer: Option<&LayerNode>,
    slot: u32,
) -> Option<String> {
    let layer = layer?;
    layer
        .controls
        .values()
        .find(|b| matches_logical_slot(&b.logical_control, slot))
        .and_then(|b| b.action_id.clone())
}

pub(crate) fn format_macro_references(
    refs: &[mi_model::macro_library::MacroReference],
    locale: mi_model::ResolvedLocale,
) -> String {
    if refs.is_empty() {
        return locale.select("未绑定", "Unbound").to_string();
    }
    let sep = locale.select("、", ", ");
    refs.iter()
        .map(|r| {
            format!(
                "{} / {} · {}",
                mi_model::i18n::localize_profile_name(&r.profile_name, locale),
                mi_model::i18n::localize_layer_name(&r.layer_name, locale),
                r.logical_control
            )
        })
        .collect::<Vec<_>>()
        .join(sep)
}

pub(in crate::store) fn resolve_slot_action_info<'a>(
    doc: &'a LocalDocumentV2,
    layer: Option<&'a LayerNode>,
    slot: u32,
) -> (String, Option<&'a Action>) {
    let Some(layer) = layer else {
        return ("未绑定".to_string(), None);
    };
    let Some(binding) = layer
        .controls
        .values()
        .find(|b| matches_logical_slot(&b.logical_control, slot))
    else {
        return ("未绑定".to_string(), None);
    };
    if let Some(aid) = &binding.action_id {
        if let Some(action) = doc.editable.graph.actions.get(aid) {
            return (action.name.clone(), Some(action));
        }
    }
    if let Some(raw_token) = binding.original.as_str() {
        if raw_token != "Empty" && !raw_token.is_empty() {
            return (raw_token.to_string(), None);
        }
    }
    ("未绑定".to_string(), None)
}

pub(in crate::store) fn resolve_merged_bottom_slot(
    doc: &LocalDocumentV2,
    layer: Option<&LayerNode>,
) -> u32 {
    let (_, act10) = resolve_slot_action_info(doc, layer, 10);
    let (_, act11) = resolve_slot_action_info(doc, layer, 11);
    let cmd10 = act10.and_then(|a| a.payload.get("command").and_then(|v| v.as_str()));
    let cmd11 = act11.and_then(|a| a.payload.get("command").and_then(|v| v.as_str()));
    if matches!(cmd10, Some("focus-input" | "new-conversation-in-project"))
        && matches!(cmd11, Some("push-to-talk" | "dictation"))
    {
        return 11;
    }
    if act10.is_some() {
        return 10;
    }
    if act11.is_some() {
        return 11;
    }
    10
}

pub(in crate::store) fn resolve_silkscreen_icon(slot: u32, action: Option<&Action>) -> String {
    let Some(a) = action else {
        return "□".to_string();
    };
    let cmd = a.payload.get("command").and_then(|v| v.as_str());
    if a.id == "agent-subagent"
        || a.id.contains("subagent")
        || matches!(cmd, Some("subagent" | "subagent-open"))
    {
        return "⑃".to_string();
    }
    if a.id.starts_with("host-mouse-click") || cmd.is_some_and(|c| c.starts_with("mouse-click:")) {
        return "🖱".to_string();
    }
    if a.id == "ag-live-voice" || a.id == "desktop-live-voice" || cmd == Some("live-voice") {
        return "🎙".to_string();
    }
    if cmd == Some("new-conversation-in-project") {
        return "＋".to_string();
    }
    if a.id.contains("dictation")
        || a.id.contains("ptt")
        || a.id == "apple-fn-key"
        || cmd == Some("push-to-talk")
    {
        return "🎤".to_string();
    }
    if a.id.contains("submit") {
        return "⏎".to_string();
    }
    if a.id.contains("copy-conversation-id") || cmd == Some("copy-conversation-id") {
        return "📋".to_string();
    }
    if a.id.contains("copy-deeplink")
        || a.id.contains("insert-codex-deeplink")
        || matches!(cmd, Some("copy-deeplink" | "insert-codex-deeplink"))
    {
        return "🔗".to_string();
    }
    if a.id.contains("archive") || cmd == Some("archive-conversation") {
        return "🗄".to_string();
    }
    if a.id.contains("side-panel")
        || a.id.contains("side-chat")
        || matches!(
            cmd,
            Some("open-side-panel" | "close-side-panel" | "side-chat")
        )
    {
        return "◫".to_string();
    }
    if a.id.contains("sidebar-group-by-status")
        || a.id.contains("sidebar-activity-view")
        || matches!(
            cmd,
            Some("sidebar-group-by-status" | "sidebar-activity-view")
        )
    {
        return "☰".to_string();
    }
    if a.id.contains("sidebar-group-by-project")
        || a.id.contains("sidebar-project-view")
        || matches!(
            cmd,
            Some("sidebar-group-by-project" | "sidebar-project-view")
        )
    {
        return "📁".to_string();
    }
    if a.id.contains("slot-open") || a.id.contains("cockpit-slot") {
        return "💬".to_string();
    }
    match slot {
        0..=5 => "💬".to_string(),
        10 | 11 => "🎤".to_string(),
        12 => "⏎".to_string(),
        _ => "⌘".to_string(),
    }
}

pub(in crate::store) fn custom_monogram(name: &str) -> String {
    let trimmed = name.trim();
    let mut chars = trimmed.chars();
    match (chars.next(), chars.next()) {
        (Some(a), Some(b)) => format!("{}{}", a.to_uppercase(), b.to_uppercase()),
        (Some(a), None) => a.to_uppercase().to_string(),
        _ => "方案".to_string(),
    }
}

pub(in crate::store) fn bundle_id_for_place(place: &NavigationPlace) -> &str {
    match place {
        NavigationPlace::App { bundle_id } => bundle_id.as_str(),
        other => agent_for_place(other).bundle_id(),
    }
}

pub(in crate::store) fn fallback_unbridged_oai_action(
    profile_name: &str,
    binding_id: &str,
    layout: BottomRowLayout,
) -> Option<ResolvedHostAction> {
    let normalized = binding_id.trim().to_ascii_uppercase();
    let effective = if layout == BottomRowLayout::Merged && normalized == "AG11" {
        "AG10"
    } else {
        normalized.as_str()
    };
    let (adapter, bundle_id) = if profile_name.eq_ignore_ascii_case("Codex") {
        ("codex", "com.openai.codex")
    } else if profile_name.eq_ignore_ascii_case("ChatGPT") {
        ("chatgpt", "com.openai.atlas")
    } else {
        return None;
    };
    match effective {
        "AG00" => Some(ResolvedHostAction::OpenApp {
            bundle_id: bundle_id.to_string(),
        }),
        "AG01" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: "new-chat".to_string(),
        }),
        "AG02" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: "search".to_string(),
        }),
        "AG03" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: if adapter == "codex" {
                "effort".to_string()
            } else {
                "model".to_string()
            },
        }),
        "AG05" if adapter == "codex" => Some(ResolvedHostAction::AgentCommand {
            adapter: "codex".to_string(),
            command: "terminal".to_string(),
        }),
        "AG10" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: if layout == BottomRowLayout::Merged {
                "push-to-talk".to_string()
            } else {
                "focus-input".to_string()
            },
        }),
        "AG11" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: "push-to-talk".to_string(),
        }),
        "AG12" | "JS_CLK" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: "submit".to_string(),
        }),
        "AG13" | "ENC_CCW" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: "scroll-up".to_string(),
        }),
        "AG14" | "ENC_CW" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: "scroll-down".to_string(),
        }),
        "ENC_CLK" => Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.to_string(),
            command: if adapter == "codex" {
                "model-picker-open".to_string()
            } else {
                "scroll-to-bottom".to_string()
            },
        }),
        _ => None,
    }
}
pub(in crate::store) fn runtime_action_profile_id<'a>(
    doc: &'a LocalDocumentV2,
    profile_id: &'a str,
) -> Option<&'a str> {
    let profile = doc.editable.graph.profiles.get(profile_id)?;
    let protected = |profile: &mi_model::document::ProfileNode| {
        profile
            .layer_order
            .iter()
            .any(|id| doc.is_protected_oai_layer(id))
    };
    if !protected(profile) {
        Some(profile_id)
    } else if mi_model::board_layers::native_owner(doc, profile_id)
        == Some(mi_model::board_layers::NativeLayerOwner::Codex)
    {
        doc.editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| {
                profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME && !protected(profile)
            })
            .map(|(id, _)| id.as_str())
    } else {
        None
    }
}
