use super::*;
pub(super) fn layer_matches_starter_assignments(
    doc: &LocalDocumentV2,
    layer: &crate::document::LayerNode,
    assignments: &[AgentAssignment],
) -> bool {
    let hold_ok = layer.control_settings.as_ref().is_none_or(|settings| {
        match &settings.encoder_hold_action_id {
            None => true,
            Some(aid) => doc.editable.graph.actions.get(aid).is_some_and(|a| {
                (a.id == "agent-model-picker-open"
                    && a.payload.get("command").and_then(Value::as_str)
                        == Some("model-picker-open"))
                    || (a.id == "agent-search"
                        && a.payload.get("command").and_then(Value::as_str) == Some("search"))
            }),
        }
    });
    hold_ok
        && layer.lighting.is_none()
        && layer.control_settings.as_ref().is_some_and(|settings| {
            (settings.joystick_mode == "mouse" && settings.active_sectors == 0)
                || (settings.joystick_mode == "logical_sectors" && settings.active_sectors == 4)
        })
        && layer
            .controls
            .values()
            .filter(|b| b.action_id.is_some())
            .count()
            == assignments.len()
        && assignments
            .iter()
            .all(|(slot, id, name, category, detail, kind)| {
                layer
                    .controls
                    .values()
                    .find(|b| b.logical_control == format!("logical-{slot}"))
                    .and_then(|b| b.action_id.as_ref())
                    .and_then(|aid| doc.editable.graph.actions.get(aid))
                    .is_some_and(|action| {
                        action.id == *id
                            && action.name == *name
                            && action.category == *category
                            && action.detail == *detail
                            && serde_json::to_value(kind).ok().as_ref() == Some(&action.payload)
                    })
            })
}

pub(super) fn local_codex_profile_needs_starter_slot_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
) -> bool {
    let Some(profile) = doc.editable.graph.profiles.get(profile_id) else {
        return false;
    };
    if profile.name != LOCAL_CODEX_PROFILE_NAME || profile.layer_order.len() != 1 {
        return false;
    }
    let lid = &profile.layer_order[0];
    let Some(layer) = doc.editable.graph.layers.get(lid) else {
        return false;
    };
    let (specs, legacy_specs) = agent_starter_specs();
    let already_current = layer_has_expected_starter_joystick(LOCAL_CODEX_PROFILE_NAME, layer)
        && specs
            .iter()
            .filter(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
            .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments));
    if layer.name != "基础层" || already_current {
        return false;
    }
    if local_codex_layer_needs_joystick_migration(doc, profile_id, lid) {
        let mut pre_joystick: Vec<_> = specs
            .iter()
            .find(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
            .map(|(_, a)| a.clone())
            .unwrap_or_default();
        pre_joystick.retain(|(slot, ..)| *slot < 16);
        if layer_matches_starter_assignments(doc, layer, &pre_joystick) {
            return true;
        }
    }
    legacy_specs
        .iter()
        .filter(|(name, _)| *name == LOCAL_CODEX_PROFILE_NAME)
        .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments))
}

pub(super) fn starter_joystick_defaults(profile_name: &str) -> (&'static str, u32) {
    if matches!(
        profile_name,
        "Antigravity" | "Cursor" | "Rex" | LOCAL_CODEX_PROFILE_NAME
    ) {
        ("logical_sectors", 4)
    } else {
        ("mouse", 0)
    }
}

pub(super) fn layer_has_expected_starter_joystick(
    profile_name: &str,
    layer: &crate::document::LayerNode,
) -> bool {
    let (mode, sectors) = starter_joystick_defaults(profile_name);
    layer.control_settings.as_ref().is_some_and(|settings| {
        settings.joystick_mode == mode && settings.active_sectors == sectors
    })
}

pub(super) fn starter_profile_needs_hardware_mouse_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
) -> bool {
    let Some(profile) = doc.editable.graph.profiles.get(profile_id) else {
        return false;
    };
    if profile.name == "Codex"
        || starter_joystick_defaults(&profile.name).0 != "mouse"
        || profile.layer_order.len() != 1
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(&profile.layer_order[0]) else {
        return false;
    };
    if !layer
        .control_settings
        .as_ref()
        .is_some_and(|cs| cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4)
    {
        return false;
    }
    let (specs, legacy_specs) = agent_starter_specs();
    specs
        .iter()
        .chain(legacy_specs.iter())
        .filter(|(name, _)| *name == profile.name)
        .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments))
}

pub(super) fn starter_profile_needs_legacy_spec_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
) -> bool {
    let Some(profile) = doc.editable.graph.profiles.get(profile_id) else {
        return false;
    };
    if profile.name == "Codex" || profile.layer_order.len() != 1 {
        return false;
    }
    let lid = &profile.layer_order[0];
    let Some(layer) = doc.editable.graph.layers.get(lid) else {
        return false;
    };
    if layer.name != "基础层" {
        return false;
    }
    if coding_agent_layer_needs_cockpit_top_six_migration(doc, &profile.name, lid) {
        return true;
    }
    if profile.name == "Antigravity"
        && (antigravity_layer_needs_session_top_six_migration(doc, lid)
            || antigravity_layer_needs_side_panel_joystick_migration(doc, lid)
            || antigravity_layer_needs_sidebar_scroll_joystick_migration(doc, lid)
            || has_explicit_stale_antigravity_starter_version(doc, profile_id))
    {
        return true;
    }
    if profile.name == LOCAL_CODEX_PROFILE_NAME {
        return local_codex_profile_needs_starter_slot_migration(doc, profile_id)
            || local_codex_layer_needs_copy_deeplink_slot7_migration(doc, profile_id, lid)
            || has_explicit_stale_codex_starter_version(doc, profile_id)
            || local_codex_layer_needs_joystick_migration(doc, profile_id, lid);
    }
    let (specs, legacy_specs) = agent_starter_specs();
    let already_current = layer_has_expected_starter_joystick(&profile.name, layer)
        && specs
            .iter()
            .filter(|(name, _)| *name == profile.name)
            .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments));
    !already_current
        && legacy_specs
            .iter()
            .filter(|(name, _)| *name == profile.name)
            .any(|(_, assignments)| layer_matches_starter_assignments(doc, layer, assignments))
}

pub(super) fn rebind_starter_slot_action(
    doc: &mut LocalDocumentV2,
    layer_id: &str,
    logical_control: &str,
    new_action: crate::draft::Action,
) {
    let new_action_id = crate::document::new_id();
    let rebound = doc
        .editable
        .graph
        .layers
        .get_mut(layer_id)
        .and_then(|layer| {
            layer
                .controls
                .values_mut()
                .find(|b| b.logical_control == logical_control)
        })
        .map(|binding| {
            let old = binding.action_id.replace(new_action_id.clone());
            (old, new_action_id)
        });
    if let Some((old, new_action_id)) = rebound {
        doc.editable.graph.actions.insert(new_action_id, new_action);
        if let Some(old) = old {
            if !doc.editable.graph.actions.get(&old).is_some_and(|a| {
                crate::macro_library::is_local_macro(a) || crate::multi::is_local_multi(a)
            }) && crate::multi::parent_references(doc, &old).is_empty()
                && !doc.layer_references_action(&old)
            {
                doc.editable.graph.actions.remove(&old);
                doc.editable.source_refs.remove(&old);
            }
        }
    }
}

pub(super) fn antigravity_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> u64 {
    doc.editable
        .source_refs
        .get(profile_id)
        .filter(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("antigravity")
        })
        .and_then(|source| source.get("version").and_then(Value::as_u64))
        .unwrap_or(0)
}

fn antigravity_profile_id_for_layer<'a>(
    doc: &'a LocalDocumentV2,
    layer_id: &str,
) -> Option<&'a str> {
    doc.editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| {
            p.name == "Antigravity" && p.layer_order.first().map(String::as_str) == Some(layer_id)
        })
        .map(|(id, _)| id.as_str())
}

pub(super) fn has_explicit_stale_antigravity_starter_version(
    doc: &LocalDocumentV2,
    profile_id: &str,
) -> bool {
    doc.editable
        .source_refs
        .get(profile_id)
        .is_some_and(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("antigravity")
                && source.get("version").and_then(Value::as_u64).unwrap_or(0)
                    < ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK
        })
}

pub(super) fn stamp_antigravity_starter_version(doc: &mut LocalDocumentV2, profile_id: &str) {
    doc.editable.source_refs.insert(
        profile_id.to_owned(),
        json!({
            "kind": "starter-profile",
            "preset": "antigravity",
            "version": ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK,
        }),
    );
}

fn codex_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> u64 {
    doc.editable
        .source_refs
        .get(profile_id)
        .filter(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("codex")
        })
        .and_then(|source| source.get("version").and_then(Value::as_u64))
        .unwrap_or(0)
}

pub(super) fn has_explicit_stale_codex_starter_version(
    doc: &LocalDocumentV2,
    profile_id: &str,
) -> bool {
    doc.editable
        .source_refs
        .get(profile_id)
        .is_some_and(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && source.get("preset").and_then(Value::as_str) == Some("codex")
                && source
                    .get("version")
                    .and_then(Value::as_u64)
                    .is_some_and(|v| v < CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7)
        })
}

pub(super) fn stamp_codex_starter_version(doc: &mut LocalDocumentV2, profile_id: &str) {
    let entry = doc
        .editable
        .source_refs
        .entry(profile_id.to_owned())
        .or_insert_with(|| {
            json!({
                "kind": "starter-profile",
                "preset": "codex",
            })
        });
    if !entry.is_object() {
        *entry = json!({
            "kind": "starter-profile",
            "preset": "codex",
        });
    }
    if let Some(obj) = entry.as_object_mut() {
        obj.entry("kind".to_owned())
            .or_insert_with(|| json!("starter-profile"));
        obj.entry("preset".to_owned())
            .or_insert_with(|| json!("codex"));
        obj.insert(
            "version".to_owned(),
            json!(CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7),
        );
    }
}

fn is_unmodified_codex_focus_input_slot7(action: &crate::draft::Action) -> bool {
    action.id == "desktop-input"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("codex")
        && action.payload.get("command").and_then(Value::as_str) == Some("focus-input")
}

pub(super) fn local_codex_layer_needs_copy_deeplink_slot7_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    if codex_starter_version(doc, profile_id) >= CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7 {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" {
        return false;
    }
    layer
        .controls
        .values()
        .find(|b| b.logical_control == "logical-7")
        .and_then(|b| b.action_id.as_ref())
        .and_then(|aid| doc.editable.graph.actions.get(aid))
        .is_some_and(is_unmodified_codex_focus_input_slot7)
}

const LOCAL_CODEX_STARTER_VERSION_JOYSTICK: u64 = 1;

fn local_codex_starter_version(doc: &LocalDocumentV2, profile_id: &str) -> u64 {
    doc.editable
        .source_refs
        .get(profile_id)
        .filter(|source| {
            source.get("kind").and_then(Value::as_str) == Some("starter-profile")
                && matches!(
                    source.get("preset").and_then(Value::as_str),
                    Some("codex" | "local-codex")
                )
        })
        .and_then(|source| source.get("joystick_version").and_then(Value::as_u64))
        .unwrap_or(0)
}

pub(super) fn stamp_local_codex_starter_version(doc: &mut LocalDocumentV2, profile_id: &str) {
    let entry = doc
        .editable
        .source_refs
        .entry(profile_id.to_owned())
        .or_insert_with(|| {
            json!({
                "kind": "starter-profile",
                "preset": "codex",
            })
        });
    if !entry.is_object() {
        *entry = json!({
            "kind": "starter-profile",
            "preset": "codex",
        });
    }
    if let Some(obj) = entry.as_object_mut() {
        obj.entry("kind".to_owned())
            .or_insert_with(|| json!("starter-profile"));
        obj.entry("preset".to_owned())
            .or_insert_with(|| json!("codex"));
        obj.insert(
            "joystick_version".to_owned(),
            json!(LOCAL_CODEX_STARTER_VERSION_JOYSTICK),
        );
    }
}

pub(super) fn local_codex_layer_needs_joystick_migration(
    doc: &LocalDocumentV2,
    profile_id: &str,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id)
        || local_codex_starter_version(doc, profile_id) >= LOCAL_CODEX_STARTER_VERSION_JOYSTICK
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let Some(cs) = layer.control_settings.as_ref() else {
        return false;
    };
    if !(cs.joystick_mode == "mouse" && cs.active_sectors == 0) {
        return false;
    }
    (16..=19u32).all(|slot| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == format!("logical-{slot}"))
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
            .is_none_or(|a| a.id.starts_with("agent-model-picker-"))
    })
}

pub(super) fn is_unmodified_antigravity_focus_input_slot7(action: &crate::draft::Action) -> bool {
    action.id == "desktop-input"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("focus-input")
}

pub(super) fn is_unmodified_antigravity_archive_slot7(action: &crate::draft::Action) -> bool {
    action.id == "ag-archive-conversation"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("archive-conversation")
}

pub(super) fn is_unmodified_antigravity_scroll_up_slot16(action: &crate::draft::Action) -> bool {
    action.id == "desktop-scroll-up"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("scroll-up")
}

pub(super) fn is_unmodified_antigravity_scroll_down_slot18(action: &crate::draft::Action) -> bool {
    action.id == "desktop-scroll-down"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("scroll-down")
}

pub(super) fn is_unmodified_antigravity_sidebar_scroll_up_slot16(
    action: &crate::draft::Action,
) -> bool {
    action.id == "ag-sidebar-scroll-up"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("sidebar-scroll-up")
}

pub(super) fn is_unmodified_antigravity_sidebar_scroll_down_slot18(
    action: &crate::draft::Action,
) -> bool {
    action.id == "ag-sidebar-scroll-down"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("sidebar-scroll-down")
}

pub(super) fn is_unmodified_antigravity_terminal_slot8(action: &crate::draft::Action) -> bool {
    action.id == "desktop-terminal"
        && action.name == "打开终端面板"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("terminal")
}

pub(super) fn is_unmodified_antigravity_split_slot9(action: &crate::draft::Action) -> bool {
    action.id == "desktop-split"
        && action.name == "快速向右分栏"
        && action.payload.get("adapter").and_then(Value::as_str) == Some("antigravity")
        && action.payload.get("command").and_then(Value::as_str) == Some("split-right")
}

pub(super) fn antigravity_layer_needs_starter_slot_migration(
    doc: &LocalDocumentV2,
    layer_id: &str,
) -> bool {
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let a7 = slot_action("logical-7");
    let a8 = slot_action("logical-8");
    let a9 = slot_action("logical-9");
    let a10 = slot_action("logical-10");
    let a11 = slot_action("logical-11");
    let is_cmd =
        |action: Option<&crate::draft::Action>, expected_id: &str, cmds: &[&str]| -> bool {
            action.is_some_and(|a| {
                a.id == expected_id
                    && a.payload
                        .get("command")
                        .and_then(Value::as_str)
                        .is_some_and(|c| cmds.contains(&c))
            })
        };
    let legacy_2u_dictation = is_cmd(a10, "desktop-dictation", &["push-to-talk", "dictation"])
        && is_cmd(a11, "desktop-dictation-r", &["push-to-talk", "dictation"]);
    let is_base_layer = !doc.is_protected_oai_layer(layer_id) && layer.name == "基础层";
    let slot7_archive_migration_pending = antigravity_profile_id_for_layer(doc, layer_id)
        .is_none_or(|pid| {
            antigravity_starter_version(doc, pid) < ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7
        });
    let previous_starter_slots = is_cmd(a7, "desktop-browser", &["browser"])
        || (is_base_layer && a7.is_some_and(is_unmodified_antigravity_focus_input_slot7))
        || (is_base_layer
            && slot7_archive_migration_pending
            && a7.is_some_and(is_unmodified_antigravity_archive_slot7))
        || a8.is_some_and(is_unmodified_antigravity_terminal_slot8)
        || (is_cmd(a10, "desktop-input", &["focus-input"])
            && is_cmd(a11, "desktop-dictation", &["push-to-talk", "dictation"]))
        || a9.is_some_and(is_unmodified_antigravity_split_slot9);
    legacy_2u_dictation || previous_starter_slots
}

pub(super) fn antigravity_layer_needs_session_top_six_migration(
    doc: &LocalDocumentV2,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let is_cmd = |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str| -> bool {
        action.is_some_and(|a| {
            a.id == expected_id && a.payload.get("command").and_then(Value::as_str) == Some(cmd)
        })
    };
    is_cmd(slot_action("logical-0"), "agent-subagent", "subagent")
        && is_cmd(
            slot_action("logical-1"),
            "host-mouse-click-left",
            "mouse-click:left",
        )
        && (2..=5u32).all(|slot| slot_action(&format!("logical-{slot}")).is_none())
}

pub(super) fn antigravity_layer_needs_side_panel_joystick_migration(
    doc: &LocalDocumentV2,
    layer_id: &str,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let Some(cs) = layer.control_settings.as_ref() else {
        return false;
    };
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    if cs.joystick_mode == "mouse" && cs.active_sectors == 0 {
        return (16..=19u32).all(|slot| {
            slot_action(&format!("logical-{slot}"))
                .is_none_or(|a| a.id.starts_with("agent-model-picker-"))
        });
    }
    if cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4 {
        let is_cmd =
            |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str| -> bool {
                action.is_some_and(|a| {
                    a.id == expected_id
                        && a.payload.get("command").and_then(Value::as_str) == Some(cmd)
                })
            };
        let is_legacy_nav =
            |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str, key: &str| {
                action.is_some_and(|a| {
                    a.id == expected_id
                        && (a.payload.get("command").and_then(Value::as_str) == Some(cmd)
                            || (a.payload.get("type").and_then(Value::as_str) == Some("shortcut")
                                && a.payload.get("key").and_then(Value::as_str) == Some(key)))
                })
            };
        return (is_cmd(slot_action("logical-16"), "desktop-scroll-up", "scroll-up")
            || is_cmd(
                slot_action("logical-16"),
                "ag-sidebar-scroll-up",
                "sidebar-scroll-up",
            )
            || is_cmd(
                slot_action("logical-16"),
                "ag-sidebar-group-by-status",
                "sidebar-group-by-status",
            ))
            && is_legacy_nav(
                slot_action("logical-17"),
                "desktop-nav-back",
                "nav-back",
                "[",
            )
            && (is_cmd(
                slot_action("logical-18"),
                "desktop-scroll-down",
                "scroll-down",
            ) || is_cmd(
                slot_action("logical-18"),
                "ag-sidebar-scroll-down",
                "sidebar-scroll-down",
            ) || is_cmd(
                slot_action("logical-18"),
                "ag-sidebar-group-by-project",
                "sidebar-group-by-project",
            ))
            && is_legacy_nav(
                slot_action("logical-19"),
                "desktop-nav-forward",
                "nav-forward",
                "]",
            );
    }
    false
}

pub(super) fn antigravity_layer_needs_sidebar_scroll_joystick_migration_with_pending(
    doc: &LocalDocumentV2,
    layer_id: &str,
    grouping_migration_pending: bool,
) -> bool {
    if doc.is_protected_oai_layer(layer_id) {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" {
        return false;
    }
    if !layer
        .control_settings
        .as_ref()
        .is_some_and(|cs| cs.joystick_mode == "logical_sectors" && cs.active_sectors == 4)
    {
        return false;
    }
    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let a16 = slot_action("logical-16");
    let a18 = slot_action("logical-18");
    a16.is_some_and(is_unmodified_antigravity_scroll_up_slot16)
        || a18.is_some_and(is_unmodified_antigravity_scroll_down_slot18)
        || (grouping_migration_pending
            && (a16.is_some_and(is_unmodified_antigravity_sidebar_scroll_up_slot16)
                || a18.is_some_and(is_unmodified_antigravity_sidebar_scroll_down_slot18)))
}

pub(super) fn antigravity_layer_needs_sidebar_scroll_joystick_migration(
    doc: &LocalDocumentV2,
    layer_id: &str,
) -> bool {
    let grouping_migration_pending =
        antigravity_profile_id_for_layer(doc, layer_id).is_none_or(|pid| {
            antigravity_starter_version(doc, pid)
                < ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK
        });
    antigravity_layer_needs_sidebar_scroll_joystick_migration_with_pending(
        doc,
        layer_id,
        grouping_migration_pending,
    )
}

pub(super) fn coding_agent_layer_needs_encoder_migration(
    doc: &LocalDocumentV2,
    profile_name: &str,
    layer_id: &str,
) -> bool {
    if !is_coding_agent_model_picker_starter_profile(profile_name)
        || doc.is_protected_oai_layer(layer_id)
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    let hold_action = layer
        .control_settings
        .as_ref()
        .and_then(|cs| cs.encoder_hold_action_id.as_ref())
        .and_then(|aid| doc.editable.graph.actions.get(aid));

    let slot_action = |slot: &str| {
        layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|id| doc.editable.graph.actions.get(id))
    };
    let is_cmd = |action: Option<&crate::draft::Action>, expected_id: &str, cmd: &str| -> bool {
        action.is_some_and(|a| {
            a.id == expected_id && a.payload.get("command").and_then(Value::as_str) == Some(cmd)
        })
    };
    let a13 = slot_action("logical-13");
    let a14 = slot_action("logical-14");
    let a15 = slot_action("logical-15");
    let legacy_scroll_trio = is_cmd(a13, "desktop-scroll-up", "scroll-up")
        && is_cmd(a14, "desktop-scroll-down", "scroll-down")
        && is_cmd(a15, "desktop-scroll-bottom", "scroll-to-bottom");
    let legacy_ag_chat_trio = profile_name.trim() == "Antigravity"
        && is_cmd(a13, "desktop-prev-chat", "prev-conversation")
        && is_cmd(a14, "desktop-next-chat", "next-conversation")
        && is_cmd(a15, "desktop-search", "search");

    let pre_v080 = hold_action.is_none() && (legacy_scroll_trio || legacy_ag_chat_trio);
    let unmodified_v080 = is_cmd(a13, "agent-model-picker-prev", "model-picker-prev")
        && is_cmd(a14, "agent-model-picker-next", "model-picker-next")
        && is_cmd(a15, "agent-model-picker-confirm", "model-picker-confirm")
        && is_cmd(hold_action, "agent-model-picker-open", "model-picker-open");
    let unmodified_v090 = is_cmd(a13, "agent-model-picker-prev", "model-picker-prev")
        && is_cmd(a14, "agent-model-picker-next", "model-picker-next")
        && is_cmd(a15, "agent-model-picker-open", "model-picker-open")
        && is_cmd(hold_action, "agent-search", "search");

    pre_v080 || unmodified_v080 || unmodified_v090
}

pub(super) fn coding_agent_layer_needs_cockpit_top_six_migration(
    doc: &LocalDocumentV2,
    profile_name: &str,
    layer_id: &str,
) -> bool {
    if !matches!(
        profile_name.trim(),
        "DeepSeek Coder (DSH)" | LOCAL_CODEX_PROFILE_NAME
    ) || doc.is_protected_oai_layer(layer_id)
    {
        return false;
    }
    let Some(layer) = doc.editable.graph.layers.get(layer_id) else {
        return false;
    };
    if layer.name != "基础层" || layer.lighting.is_some() {
        return false;
    }
    let mut has_legacy_session_marker = false;
    for slot in 0..6u32 {
        let logical = format!("logical-{slot}");
        let Some(action) = layer
            .controls
            .values()
            .find(|b| b.logical_control == logical)
            .and_then(|b| b.action_id.as_ref())
            .and_then(|aid| doc.editable.graph.actions.get(aid))
        else {
            return false;
        };
        let expected_cmd = format!("slot-open:{slot}");
        if action.payload.get("command").and_then(Value::as_str) != Some(expected_cmd.as_str()) {
            return false;
        }
        if action.id.starts_with("cockpit-slot-") {
            has_legacy_session_marker = true;
        }
    }
    has_legacy_session_marker
}
