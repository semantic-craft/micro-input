//! Read-only workbench loading and document projections for agent clients.
//! Transport envelopes, live selection and runtime state stay with the caller.
use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{json, Value};

use crate::document::LayerNode;
use crate::draft::{Action, ActionKind, Draft};
use crate::lighting::Zone as LightingZone;
use crate::storage::DocumentStore;

pub const QUERY_DEFAULT_LIMIT: usize = 50;
pub const QUERY_MAX_LIMIT: usize = 200;

pub fn query_options(limit: Option<usize>, filter: Option<&str>) -> (usize, Option<String>) {
    let limit = limit
        .unwrap_or(QUERY_DEFAULT_LIMIT)
        .clamp(1, QUERY_MAX_LIMIT);
    let filter = filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    (limit, filter)
}

/// Persisted options available even if the selected document cannot be read.
pub struct SnapshotPreferences<'a> {
    pub host_execution_enabled: bool,
    pub command_execution_enabled: bool,
    pub unified_profile_mode: bool,
    pub ui_language: crate::UiLanguagePreference,
    pub quick_switch_profile_ids: &'a [String],
    pub board_layer_plan: Option<&'a crate::board_layers::BoardLayerPlan>,
    pub bottom_row_layout: crate::host_router::BottomRowLayout,
    pub usb_startup_profile_id: Option<&'a str>,
    pub v070_session_sa_rgb_sync_enabled: bool,
}

pub struct ReadOnlySnapshot {
    store: DocumentStore,
    loaded: Result<(), String>,
}

impl ReadOnlySnapshot {
    pub fn load(dir: &Path) -> Self {
        let mut store = DocumentStore::default();
        let loaded = store.open_snapshot(dir.join("workbench.json"));
        Self { store, loaded }
    }

    pub fn preferences(&self) -> SnapshotPreferences<'_> {
        SnapshotPreferences {
            host_execution_enabled: self.store.host_execution_enabled(),
            command_execution_enabled: self.store.command_execution_enabled(),
            unified_profile_mode: self.store.unified_profile_mode(),
            ui_language: self.store.ui_language(),
            quick_switch_profile_ids: self.store.quick_switch_profile_ids(),
            board_layer_plan: self.store.board_layer_plan(),
            bottom_row_layout: self.store.bottom_row_layout(),
            usb_startup_profile_id: self.store.usb_startup_profile_id(),
            v070_session_sa_rgb_sync_enabled: self.store.v070_session_sa_rgb_sync_enabled(),
        }
    }

    pub fn draft(&self) -> Option<&Draft> {
        self.loaded
            .as_ref()
            .ok()
            .and_then(|_| self.store.loaded_draft())
    }

    pub fn document_error(&self) -> Option<&str> {
        self.loaded.as_ref().err().map(String::as_str)
    }

    pub fn locked_profile_id(&self) -> Option<String> {
        self.draft()?;
        self.store.locked_profile_id()
    }

    pub fn active_profile_id(&self) -> Option<String> {
        let draft = self.draft()?;
        self.locked_profile_id()
            .or_else(|| {
                self.store
                    .host_active_profile_id()
                    .filter(|id| draft.profile(id).is_some())
            })
            .or_else(|| draft.ordered_profiles().next().map(|(id, _)| id.clone()))
    }

    pub fn selected_layer_id(&self) -> Option<&str> {
        let draft = self.draft()?;
        draft
            .profile(&self.active_profile_id()?)?
            .layer_order
            .first()
            .map(String::as_str)
    }
}

pub fn is_protected_oai_profile(draft: &Draft, profile_id: &str) -> bool {
    draft.profile(profile_id).is_some_and(|profile| {
        profile
            .layer_order
            .iter()
            .any(|lid| draft.is_protected_layer(lid))
    })
}

pub fn summarize_layer_lighting(draft: &Draft, layer_id: &str) -> Option<Value> {
    let lighting = draft.layer_lighting(layer_id)?;
    let summarize_zone = |zone: LightingZone| {
        let raw = lighting.zone(zone);
        json!({
            "effect": raw.get("effect"),
            "brightness": raw.get("brightness"),
            "speed": raw.get("speed"),
            "magic": raw.get("magic"),
            "color": raw
                .get("color")
                .and_then(Value::as_u64)
                .and_then(|c| crate::lighting::color_to_hex(c as u32).ok()),
        })
    };
    Some(json!({
        "backlight": summarize_zone(LightingZone::Backlight),
        "underglow": summarize_zone(LightingZone::Underglow),
    }))
}

pub fn resolve_slot_binding<'a>(
    draft: &'a Draft,
    layer: &'a LayerNode,
    slot: u32,
) -> (Option<String>, Option<&'a Action>) {
    let logical = format!("logical-{slot}");
    let Some(binding) = layer
        .controls
        .values()
        .find(|b| b.logical_control == logical)
    else {
        return (None, None);
    };
    let action = binding.action_id.as_ref().and_then(|aid| draft.action(aid));
    (binding.action_id.clone(), action)
}

pub struct ResolvedLayer<'a> {
    draft: &'a Draft,
    profile_id: &'a str,
    layer_id: &'a str,
    layer: &'a LayerNode,
}

/// The caller supplies the requested (or live selected) layer, if any.
pub fn resolve_layer<'a>(
    draft: &'a Draft,
    profile_id: &'a str,
    layer_id: Option<&'a str>,
) -> Result<ResolvedLayer<'a>, String> {
    let profile = draft
        .profile(profile_id)
        .ok_or_else(|| format!("profile not found: {profile_id}"))?;
    let layer_id = layer_id
        .or_else(|| profile.layer_order.first().map(String::as_str))
        .ok_or("profile has no layers")?;
    let layer = draft
        .layer(layer_id)
        .ok_or_else(|| format!("layer not found: {layer_id}"))?;
    Ok(ResolvedLayer {
        draft,
        profile_id,
        layer_id,
        layer,
    })
}

/// Both clients supply the IPC text policy so the model need not depend on IPC.
pub struct AgentProjection {
    sanitize_external_text: fn(&str) -> (String, bool),
    is_prompt_or_paste_command: fn(&str) -> bool,
}

impl AgentProjection {
    pub const fn new(
        sanitize_external_text: fn(&str) -> (String, bool),
        is_prompt_or_paste_command: fn(&str) -> bool,
    ) -> Self {
        Self {
            sanitize_external_text,
            is_prompt_or_paste_command,
        }
    }

    pub fn summarize_action_safe(&self, action: &Action, command_execution_enabled: bool) -> Value {
        let Self {
            sanitize_external_text,
            is_prompt_or_paste_command,
        } = self;
        let cap = crate::action_library::capability(action, command_execution_enabled);
        let (kind, has_redacted_body, detail_meta) =
            match serde_json::from_value::<ActionKind>(action.payload.clone()) {
                Ok(ActionKind::DeviceKey { token }) => {
                    ("device_key", false, json!({ "token": token }))
                }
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

    pub fn profile(
        &self,
        draft: &Draft,
        pid: &str,
        selected: Option<&str>,
        active: Option<&str>,
    ) -> Result<Value, String> {
        let profile = draft
            .profile(pid)
            .ok_or_else(|| format!("profile not found: {pid}"))?;
        let sanitize_external_text = self.sanitize_external_text;
        let layers: Vec<Value> = profile
            .layer_order
            .iter()
            .filter_map(|lid| {
                let layer = draft.layer(lid)?;
                Some(json!({
                    "layer_id": lid,
                    "name": sanitize_external_text(&layer.name).0,
                    "is_protected_oai": draft.is_protected_layer(lid),
                    "control_count": layer.controls.len(),
                    "has_lighting": layer.lighting.is_some(),
                }))
            })
            .collect();
        Ok(json!({
            "profile_id": pid,
            "name": sanitize_external_text(&profile.name).0,
            "is_protected_oai": is_protected_oai_profile(draft, pid),
            "is_selected": selected == Some(pid),
            "is_active_host": active == Some(pid),
            "layers": layers,
        }))
    }

    pub fn profiles(&self, draft: &Draft, filter: Option<&str>, limit: usize) -> Vec<Value> {
        let sanitize_external_text = self.sanitize_external_text;
        draft
            .ordered_profiles()
            .filter_map(|(pid, profile)| {
                if let Some(f) = filter {
                    if !pid.to_lowercase().contains(f) && !profile.name.to_lowercase().contains(f) {
                        return None;
                    }
                }
                Some(json!({
                    "profile_id": pid,
                    "name": sanitize_external_text(&profile.name).0,
                    "is_protected_oai": is_protected_oai_profile(draft, pid),
                    "layer_count": profile.layer_order.len(),
                }))
            })
            .take(limit)
            .collect()
    }

    pub fn slots(&self, draft: &Draft, layer: &LayerNode, enabled: bool) -> Vec<Value> {
        (0..20)
            .map(|slot| {
                let (graph_action_id, action) = resolve_slot_binding(draft, layer, slot);
                json!({
                    "slot": slot,
                    "graph_action_id": graph_action_id,
                    "action": action.map(|a| self.summarize_action_safe(a, enabled)),
                })
            })
            .collect()
    }

    pub fn layer(&self, resolved: &ResolvedLayer<'_>, enabled: bool) -> Value {
        let ResolvedLayer {
            draft,
            profile_id,
            layer_id,
            layer,
        } = *resolved;
        json!({
            "profile_id": profile_id,
            "layer_id": layer_id,
            "name": (self.sanitize_external_text)(&layer.name).0,
            "is_protected_oai": draft.is_protected_layer(layer_id),
            "lighting": summarize_layer_lighting(draft, layer_id),
            "control_settings": layer.control_settings.as_ref().map(|cs| json!({
                "joystick_mode": cs.joystick_mode,
                "active_sectors": cs.active_sectors,
                "encoder_hold_action_id": cs.encoder_hold_action_id,
            })),
            "slots": self.slots(draft, layer, enabled),
        })
    }

    pub fn slot(&self, resolved: &ResolvedLayer<'_>, slot: u32, enabled: bool) -> Value {
        let ResolvedLayer {
            draft,
            profile_id,
            layer_id,
            layer,
        } = *resolved;
        let (graph_action_id, action) = resolve_slot_binding(draft, layer, slot);
        json!({
            "profile_id": profile_id,
            "layer_id": layer_id,
            "slot": slot,
            "is_protected_layer": draft.is_protected_layer(layer_id),
            "graph_action_id": graph_action_id,
            "bound_action": action.map(|a| self.summarize_action_safe(a, enabled)),
        })
    }

    pub fn actions(
        &self,
        draft: Option<&Draft>,
        filter: Option<&str>,
        limit: usize,
        enabled: bool,
    ) -> Value {
        let catalog = crate::draft::actions();
        let mut by_id = BTreeMap::new();
        for action in &catalog {
            by_id.insert(&action.id, action);
        }
        if let Some(draft) = draft {
            draft.extend_action_catalog(&mut by_id);
        }
        let mut items = Vec::new();
        let mut total = 0;
        for action in by_id.into_values() {
            if let Some(f) = filter {
                if !action.id.to_lowercase().contains(f)
                    && !action.name.to_lowercase().contains(f)
                    && !action.category.to_lowercase().contains(f)
                {
                    continue;
                }
            }
            total += 1;
            if items.len() < limit {
                items.push(self.summarize_action_safe(action, enabled));
            }
        }
        json!({ "total": total, "limit": limit, "items": items })
    }
}

impl Draft {
    fn layer_lighting(&self, id: &str) -> Option<crate::lighting::Lighting> {
        self.document.lighting(id).ok()
    }

    fn extend_action_catalog<'a>(&'a self, by_id: &mut BTreeMap<&'a String, &'a Action>) {
        for (key, action) in &self.document.editable.graph.actions {
            by_id.entry(&action.id).or_insert(action);
            by_id.entry(key).or_insert(action);
        }
    }
}
