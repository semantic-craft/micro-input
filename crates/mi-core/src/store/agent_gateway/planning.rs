use super::*;
impl WorkbenchStore {
    fn has_transactional_modal(&self) -> bool {
        matches!(
            self.active_modal(),
            Some(
                EditorModalProjection::ApplyPreparation(_)
                    | EditorModalProjection::ReconnectComparison(_)
            )
        )
    }

    fn resolve_target_profile_and_layer(
        &self,
        args: &Map<String, Value>,
        require_explicit_layer: bool,
    ) -> Result<(String, String), AgentRpcResponse> {
        let graph = &self.document_store.draft.document.editable.graph;
        let pid = match optional_str(args, "profile_id")? {
            Some(p) => p.to_string(),
            None => self
                .selected_profile_id()
                .map(str::to_owned)
                .ok_or_else(|| {
                    AgentRpcResponse::err(AgentErrorCode::NotFound, "no profile selected", None)
                })?,
        };
        let Some(profile) = graph.profiles.get(&pid) else {
            return Err(AgentRpcResponse::err(
                AgentErrorCode::NotFound,
                format!("profile not found: {pid}"),
                None,
            ));
        };
        let explicit_lid = if require_explicit_layer {
            Some(require_str(args, "layer_id")?.to_string())
        } else {
            optional_str(args, "layer_id")?.map(str::to_owned)
        };
        let lid = match explicit_lid {
            Some(l) => {
                self.check_layer(&pid, &l).map_err(map_workbench_error)?;
                l
            }
            None => if self.selected_profile_id() == Some(pid.as_str()) {
                self.selected_layer_id()
                    .map(str::to_owned)
                    .or_else(|| profile.layer_order.first().cloned())
            } else {
                profile.layer_order.first().cloned()
            }
            .ok_or_else(|| {
                AgentRpcResponse::err(AgentErrorCode::NotFound, "profile has no layers", None)
            })?,
        };
        Ok((pid, lid))
    }
}
fn validate_document_name(name: &str) -> Result<(), AgentRpcResponse> {
    crate::store::validate_document_name(name).map_err(map_workbench_error)
}

fn optional_document_name(
    args: &Map<String, Value>,
    key: &str,
) -> Result<Option<String>, AgentRpcResponse> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            validate_document_name(trimmed)?;
            Ok(Some(trimmed.to_string()))
        }
        Some(_) => Err(AgentRpcResponse::err(
            AgentErrorCode::InvalidRequest,
            format!("argument '{key}' must be a string"),
            None,
        )),
    }
}

impl WorkbenchStore {
    fn validate_layer_lighting_edits(
        &self,
        pid: &str,
        lid: &str,
        changes: &LightingChanges,
    ) -> Result<Lighting, AgentRpcResponse> {
        let doc = &self.document_store.draft.document;
        self.ensure_editable_target(pid, lid)
            .map_err(map_workbench_error)?;
        let profile = doc.editable.graph.profiles.get(pid).ok_or_else(|| {
            AgentRpcResponse::err(AgentErrorCode::NotFound, "profile not found", None)
        })?;
        let targets: Vec<&str> = if changes.all_layers {
            profile
                .layer_order
                .iter()
                .filter(|id| !doc.is_protected_oai_layer(id))
                .map(String::as_str)
                .collect()
        } else {
            vec![lid]
        };
        let mut target_lighting = None;
        for target_lid in targets {
            let mut simulated = doc
                .lighting(target_lid)
                .unwrap_or_else(|_| Lighting::creator_micro_2_defaults());
            for edit in &changes.edits {
                simulated
                    .edit(changes.zone, edit.clone())
                    .map_err(|e| map_workbench_error(WorkbenchError::InvalidInput(e)))?;
            }
            if target_lid == lid {
                target_lighting = Some(simulated);
            }
        }
        Ok(target_lighting.unwrap_or_else(Lighting::creator_micro_2_defaults))
    }

    pub(super) fn prepare_intent(
        &self,
        tier: AllowTier,
        intent: &str,
        args: &Map<String, Value>,
    ) -> Result<PreparedIntent, AgentRpcResponse> {
        self.ensure_controls_available()
            .map_err(map_workbench_error)?;
        let graph = &self.document_store.draft.document.editable.graph;
        match intent {
            "switch_profile" => {
                let profile_id = require_str(args, "profile_id")?.to_string();
                let Some(profile) = graph.profiles.get(&profile_id) else {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found: {profile_id}"),
                        None,
                    ));
                };
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("profile:{profile_id}"),
                    preview: json!({
                        "action": "switch_profile",
                        "profile_id": profile_id,
                        "profile_name": sanitize_external_text(&profile.name).0,
                    }),
                    plan: IntentPlan::SwitchProfile { profile_id },
                })
            }
            "browse_profile" => {
                let profile_id = require_str(args, "profile_id")?.to_string();
                let Some(profile) = graph.profiles.get(&profile_id) else {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found: {profile_id}"),
                        None,
                    ));
                };
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("profile:{profile_id}"),
                    preview: json!({
                        "action": "browse_profile",
                        "profile_id": profile_id,
                        "profile_name": sanitize_external_text(&profile.name).0,
                    }),
                    plan: IntentPlan::BrowseProfile { profile_id },
                })
            }
            "select_layer" => {
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, true)?;
                let layer_name = graph
                    .layers
                    .get(&layer_id)
                    .map(|l| sanitize_external_text(&l.name).0)
                    .unwrap_or_default();
                let switch_profile = optional_str(args, "profile_id")?.map(str::to_owned);
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("layer:{profile_id}:{layer_id}"),
                    preview: json!({
                        "action": "select_layer",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                        "layer_name": layer_name,
                    }),
                    plan: IntentPlan::SelectLayer {
                        profile_id: switch_profile,
                        layer_id,
                    },
                })
            }
            "select_slot" => {
                let slot = optional_u32(args, "slot")?;
                let surface_raw = optional_str(args, "surface")?;
                if slot.is_none() && surface_raw.is_none() {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        "select_slot requires 'slot' or 'surface'",
                        None,
                    ));
                }
                if let Some(s) = slot {
                    if s >= 20 {
                        return Err(AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("slot {s} out of range (0..20)"),
                            None,
                        ));
                    }
                }
                let surface = match surface_raw {
                    Some(raw) => Some(parse_surface(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("unknown control surface: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("slot:{slot:?}:{surface:?}"),
                    preview: json!({ "action": "select_slot", "slot": slot, "surface": surface }),
                    plan: IntentPlan::SelectSlot { slot, surface },
                })
            }
            "create_profile" => {
                let name = require_str(args, "name")?.to_string();
                validate_document_name(&name)?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("create_profile:{name}"),
                    preview: json!({ "action": "create_profile", "name": sanitize_external_text(&name).0 }),
                    plan: IntentPlan::CreateProfile { name },
                })
            }
            "rename_profile" => {
                let profile_id = require_str(args, "profile_id")?.to_string();
                let name = require_str(args, "name")?.to_string();
                validate_document_name(&name)?;
                if !graph.profiles.contains_key(&profile_id) {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found: {profile_id}"),
                        None,
                    ));
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("rename_profile:{profile_id}:{name}"),
                    preview: json!({
                        "action": "rename_profile",
                        "profile_id": profile_id,
                        "name": sanitize_external_text(&name).0,
                    }),
                    plan: IntentPlan::RenameProfile { profile_id, name },
                })
            }
            "duplicate_profile" => {
                let profile_id = require_str(args, "profile_id")?.to_string();
                let explicit_name = optional_document_name(args, "name")?;
                let Some(profile) = graph.profiles.get(&profile_id) else {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found: {profile_id}"),
                        None,
                    ));
                };
                let name = match explicit_name {
                    Some(n) => n,
                    None => {
                        let fallback = format!("{} Copy", profile.name);
                        validate_document_name(&fallback)?;
                        fallback
                    }
                };
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("duplicate_profile:{profile_id}:{name}"),
                    preview: json!({
                        "action": "duplicate_profile",
                        "profile_id": profile_id,
                        "name": sanitize_external_text(&name).0,
                    }),
                    plan: IntentPlan::DuplicateProfile { profile_id, name },
                })
            }
            "create_layer" => {
                let name = require_str(args, "name")?.to_string();
                validate_document_name(&name)?;
                let profile_id = optional_str(args, "profile_id")?.map(str::to_owned);
                if let Some(pid) = profile_id.as_deref() {
                    if !graph.profiles.contains_key(pid) {
                        return Err(AgentRpcResponse::err(
                            AgentErrorCode::NotFound,
                            format!("profile not found: {pid}"),
                            None,
                        ));
                    }
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("create_layer:{profile_id:?}:{name}"),
                    preview: json!({
                        "action": "create_layer",
                        "profile_id": profile_id.as_deref().or(self.selected_profile_id()),
                        "name": sanitize_external_text(&name).0,
                    }),
                    plan: IntentPlan::CreateLayer { profile_id, name },
                })
            }
            "rename_layer" => {
                let name = require_str(args, "name")?.to_string();
                validate_document_name(&name)?;
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, false)?;
                self.ensure_editable_target(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("rename_layer:{profile_id}:{layer_id}:{name}"),
                    preview: json!({
                        "action": "rename_layer",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                        "name": sanitize_external_text(&name).0,
                    }),
                    plan: IntentPlan::RenameLayer {
                        profile_id,
                        layer_id,
                        name,
                    },
                })
            }
            "duplicate_layer" => {
                let explicit_name = optional_document_name(args, "name")?;
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, false)?;
                self.ensure_editable_target(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                if explicit_name.is_none() {
                    let src_layer_name = graph
                        .layers
                        .get(&layer_id)
                        .map(|l| l.name.as_str())
                        .unwrap_or("默认层");
                    let fallback = format!("{src_layer_name} 副本");
                    validate_document_name(&fallback)?;
                }
                let name = explicit_name.unwrap_or_default();
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("duplicate_layer:{profile_id}:{layer_id}:{name}"),
                    preview: json!({
                        "action": "duplicate_layer",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                        "name": sanitize_external_text(&name).0,
                    }),
                    plan: IntentPlan::DuplicateLayer {
                        profile_id,
                        layer_id,
                        name,
                    },
                })
            }
            "bind_slot_action" => {
                let action_id = require_str(args, "action_id")?.to_string();
                let resolved = self
                    .resolve_action_by_id(&action_id)
                    .map_err(map_workbench_error)?;
                if is_denied_slot_action(&resolved) {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::PolicyDenied,
                        format!(
                        "binding action '{action_id}' is forbidden by Agent Gateway security policy"
                    ),
                        Some(json!({
                            "allow_tier": AllowTier::Denied,
                            "intent": "bind_slot_action",
                            "action_id": action_id,
                        })),
                    ));
                }
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, false)?;
                self.ensure_editable_target(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                let slot = optional_u32(args, "slot")?;
                if let Some(s) = slot {
                    if s >= 20 {
                        return Err(AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("slot {s} out of range (0..20)"),
                            None,
                        ));
                    }
                }
                let surface = match optional_str(args, "surface")? {
                    Some(raw) => Some(parse_surface(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("unknown control surface: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!(
                        "bind:{profile_id}:{layer_id}:{slot:?}:{surface:?}:{action_id}"
                    ),
                    preview: json!({
                        "action": "bind_slot_action",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                        "slot": self.resolve_slot_target(&layer_id,slot,surface).map_err(map_workbench_error)?.0,
                        "surface": surface,
                        "action_id": action_id,
                        "action_name": sanitize_external_text(&resolved.name).0,
                    }),
                    plan: IntentPlan::BindSlotAction {
                        profile_id,
                        layer_id,
                        slot,
                        surface,
                        action_id,
                    },
                })
            }
            "unbind_slot" => {
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, false)?;
                self.ensure_editable_target(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                let slot = optional_u32(args, "slot")?;
                if let Some(s) = slot {
                    if s >= 20 {
                        return Err(AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("slot {s} out of range (0..20)"),
                            None,
                        ));
                    }
                }
                let surface = match optional_str(args, "surface")? {
                    Some(raw) => Some(parse_surface(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("unknown control surface: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!(
                        "unbind:{profile_id}:{layer_id}:{slot:?}:{surface:?}"
                    ),
                    preview: json!({
                        "action": "unbind_slot",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                        "slot": self.resolve_slot_target(&layer_id,slot,surface).map_err(map_workbench_error)?.0,
                        "surface": surface,
                    }),
                    plan: IntentPlan::UnbindSlot {
                        profile_id,
                        layer_id,
                        slot,
                        surface,
                    },
                })
            }
            "set_lighting" => {
                let lighting_enabled = optional_bool(args, "lighting_enabled")?;
                let auto_session_color = optional_bool(args, "auto_session_color")?;
                let only_glow_on_attention_or_completed =
                    optional_bool(args, "only_glow_on_attention_or_completed")?;
                let glow_on_working = optional_bool(args, "glow_on_working")?;
                let session_sa_rgb_sync = optional_bool(args, "session_sa_rgb_sync")?;
                let ambient_color = match optional_str(args, "ambient_color")? {
                    Some(raw) => Some(parse_ambient_color(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("invalid ambient_color: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                let working_color = match optional_str(args, "working_color")? {
                    Some(raw) => Some(parse_ambient_color(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("invalid working_color: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                let brightness = match optional_str(args, "brightness")? {
                    Some(raw) => Some(parse_brightness_preset(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("invalid brightness preset: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                let timeout = match optional_str(args, "timeout")? {
                    Some(raw) => Some(parse_timeout_preset(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("invalid timeout preset: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                let zone = match optional_str(args, "zone")? {
                    Some(raw) => parse_lighting_zone(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("invalid lighting zone: {raw}"),
                            None,
                        )
                    })?,
                    None => LightingZone::Backlight,
                };
                let all_layers = optional_bool(args, "all_layers")?.unwrap_or(false);
                let effect = match optional_str(args, "effect")? {
                    Some(raw) => Some(parse_lighting_effect(raw).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            format!("invalid lighting effect: {raw}"),
                            None,
                        )
                    })?),
                    None => None,
                };
                let brightness_percent = optional_u8(args, "brightness_percent")?;
                let speed_percent = optional_u8(args, "speed_percent")?;
                let magic_percent = optional_u8(args, "magic_percent")?;
                let mut edits = Vec::new();
                if let Some(v) = effect {
                    edits.push(LightingEdit::Effect(v));
                }
                if let Some(v) = brightness_percent {
                    edits.push(LightingEdit::Brightness(v.min(100)));
                }
                if let Some(v) = speed_percent {
                    edits.push(LightingEdit::Speed(v.min(100)));
                }
                if let Some(v) = magic_percent {
                    edits.push(LightingEdit::Magic(v.min(100)));
                }
                if let Some(hex) = optional_str(args, "color_hex")? {
                    let color = color_from_hex(hex)
                        .map_err(|e| map_workbench_error(WorkbenchError::InvalidInput(e)))?;
                    edits.push(LightingEdit::Color(color));
                }
                let preview = match args.get("preview") {
                    None | Some(Value::Null) => None,
                    Some(v) => Some(parse_lighting_preview(v).ok_or_else(|| {
                        AgentRpcResponse::err(
                            AgentErrorCode::InvalidRequest,
                            "invalid lighting preview value",
                            None,
                        )
                    })?),
                };
                let any_change = lighting_enabled.is_some()
                    || auto_session_color.is_some()
                    || only_glow_on_attention_or_completed.is_some()
                    || glow_on_working.is_some()
                    || ambient_color.is_some()
                    || working_color.is_some()
                    || brightness.is_some()
                    || timeout.is_some()
                    || session_sa_rgb_sync.is_some()
                    || !edits.is_empty()
                    || preview.is_some();
                if !any_change {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        "set_lighting requires at least one lighting parameter",
                        None,
                    ));
                }
                let mut changes = LightingChanges {
                    target_profile_id: None,
                    target_layer_id: None,
                    lighting_enabled,
                    auto_session_color,
                    only_glow_on_attention_or_completed,
                    glow_on_working,
                    ambient_color,
                    working_color,
                    brightness,
                    timeout,
                    session_sa_rgb_sync,
                    zone,
                    all_layers,
                    edits,
                    preview,
                };
                self.ensure_lighting_available()
                    .map_err(map_workbench_error)?;
                let has_layer_edit = !changes.edits.is_empty();
                let wants_layer_preview =
                    matches!(changes.preview, Some(LightingPreviewArg::BeginLayer));
                if changes.session_sa_rgb_sync.is_some() {
                    self.document_store
                        .ensure_writable()
                        .map_err(map_workbench_error)?;
                    self.document_store
                        .host_store()
                        .favorite_actions()
                        .map_err(|e| map_workbench_error(WorkbenchError::Conflict(e)))?;
                }
                if (has_layer_edit || wants_layer_preview) && self.has_transactional_modal() {
                    return Err(AgentRpcResponse::err(
                    AgentErrorCode::Conflict,
                    "cannot edit or preview layer lighting while apply preparation or reconnect comparison modal is active",
                    None,
                ));
                }
                if has_layer_edit || wants_layer_preview {
                    let (pid, lid) = self.resolve_target_profile_and_layer(args, false)?;
                    let simulated_lighting = if has_layer_edit {
                        Some(self.validate_layer_lighting_edits(&pid, &lid, &changes)?)
                    } else {
                        None
                    };
                    if wants_layer_preview {
                        self.preflight_lighting_preview(&pid, &lid, simulated_lighting.as_ref())
                            .map_err(map_workbench_error)?;
                    }
                    changes.target_profile_id = Some(pid);
                    changes.target_layer_id = Some(lid);
                }
                if matches!(
                    changes.preview,
                    Some(LightingPreviewArg::TestPhase(_) | LightingPreviewArg::ClearAll)
                ) {
                    if self.is_active_lighting_protected()
                        || self.lighting_protected_at(
                            changes
                                .target_profile_id
                                .clone()
                                .or_else(|| self.selected_profile_id().map(str::to_owned)),
                            changes
                                .target_layer_id
                                .clone()
                                .or_else(|| self.selected_layer_id().map(str::to_owned)),
                        )
                    {
                        return Err(AgentRpcResponse::err(
                            AgentErrorCode::Conflict,
                            "protected native OAI layer lighting is locked for preview",
                            None,
                        ));
                    }
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("set_lighting:{}", Value::Object(args.clone())),
                    preview: json!({ "action": "set_lighting", "changes": args }),
                    plan: IntentPlan::SetLighting(changes),
                })
            }
            "toggle_execution" => {
                let enabled = require_bool(args, "enabled")?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("toggle_execution:{enabled}"),
                    preview: json!({ "action": "toggle_execution", "enabled": enabled }),
                    plan: IntentPlan::ToggleExecution { enabled },
                })
            }
            "set_profile_locked" => {
                let locked = require_bool(args, "locked")?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("set_profile_locked:{locked}"),
                    preview: json!({ "action": "set_profile_locked", "locked": locked }),
                    plan: IntentPlan::SetProfileLocked { locked },
                })
            }
            "set_ui_language" => {
                let raw = require_str(args, "preference")?;
                let preference = parse_ui_language(raw).ok_or_else(|| {
                    AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        format!("invalid ui language preference: {raw}"),
                        None,
                    )
                })?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("set_ui_language:{preference:?}"),
                    preview: json!({ "action": "set_ui_language", "preference": preference }),
                    plan: IntentPlan::SetUiLanguage { preference },
                })
            }
            "set_bottom_row_layout" => {
                let raw = require_str(args, "layout")?;
                let layout = parse_bottom_row_layout(raw).ok_or_else(|| {
                    AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        format!("invalid bottom_row_layout: {raw}"),
                        None,
                    )
                })?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("set_bottom_row_layout:{layout:?}"),
                    preview: json!({ "action": "set_bottom_row_layout", "layout": layout }),
                    plan: IntentPlan::SetBottomRowLayout { layout },
                })
            }
            "toggle_quick_switch_profile" => {
                let profile_id = require_str(args, "profile_id")?.to_string();
                if !graph.profiles.contains_key(&profile_id) {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found: {profile_id}"),
                        None,
                    ));
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("toggle_quick_switch:{profile_id}"),
                    preview: json!({ "action": "toggle_quick_switch_profile", "profile_id": profile_id }),
                    plan: IntentPlan::ToggleQuickSwitchProfile { profile_id },
                })
            }
            "acknowledge_sessions" => Ok(PreparedIntent {
                tier,
                target_fingerprint: "acknowledge_sessions".into(),
                preview: json!({ "action": "acknowledge_sessions" }),
                plan: IntentPlan::AcknowledgeSessions,
            }),
            "undo" => Ok(PreparedIntent {
                tier,
                target_fingerprint: "undo".into(),
                preview: json!({ "action": "undo", "can_undo": self.projection().header.can_undo }),
                plan: IntentPlan::Undo,
            }),
            "redo" => Ok(PreparedIntent {
                tier,
                target_fingerprint: "redo".into(),
                preview: json!({ "action": "redo", "can_redo": self.projection().header.can_redo }),
                plan: IntentPlan::Redo,
            }),
            "refresh_device" => Ok(PreparedIntent {
                tier,
                target_fingerprint: "refresh_device".into(),
                preview: json!({
                    "action": "refresh_device",
                    "v070_connected": matches!(self.device_refresh_command(),WorkbenchCommand::V070Hardware(_)),
                }),
                plan: IntentPlan::RefreshDevice,
            }),
            "export_diagnostics" => Ok(PreparedIntent {
                tier,
                target_fingerprint: "export_diagnostics".into(),
                preview: json!({ "action": "export_diagnostics" }),
                plan: IntentPlan::ExportDiagnostics,
            }),
            "delete_profile" => {
                let profile_id = require_str(args, "profile_id")?.to_string();
                let Some(profile) = graph.profiles.get(&profile_id) else {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("profile not found: {profile_id}"),
                        None,
                    ));
                };
                if self.selected_profile_id() == Some(&profile_id) && self.active_modal().is_some()
                {
                    return Err(map_workbench_error(WorkbenchError::Conflict(
                        "cannot delete an in-use profile".into(),
                    )));
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("delete_profile:{profile_id}"),
                    preview: json!({
                        "action": "delete_profile",
                        "profile_id": profile_id,
                        "profile_name": sanitize_external_text(&profile.name).0,
                        "layer_count": profile.layer_order.len(),
                    }),
                    plan: IntentPlan::DeleteProfile { profile_id },
                })
            }
            "delete_layer" => {
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, false)?;
                self.ensure_editable_target(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                let layer_name = graph
                    .layers
                    .get(&layer_id)
                    .map(|l| sanitize_external_text(&l.name).0)
                    .unwrap_or_default();
                if self.selected_layer_id() == Some(&layer_id) && self.active_modal().is_some() {
                    return Err(map_workbench_error(WorkbenchError::Conflict(
                        "cannot delete an in-use layer".into(),
                    )));
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("delete_layer:{profile_id}:{layer_id}"),
                    preview: json!({
                        "action": "delete_layer",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                        "layer_name": layer_name,
                    }),
                    plan: IntentPlan::DeleteLayer {
                        profile_id,
                        layer_id,
                    },
                })
            }
            "delete_macro" => {
                let macro_id = require_str(args, "macro_id")?.to_string();
                let found = self
                    .document_store
                    .draft
                    .macros()
                    .into_iter()
                    .find(|summary| summary.id == macro_id);
                let Some(summary) = found else {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("macro not found: {macro_id}"),
                        None,
                    ));
                };
                if !summary.references.is_empty()
                    || matches!(self.active_modal(),Some(EditorModalProjection::MacroEditor(m)) if m.macro_id.as_ref() == Some(&macro_id))
                {
                    return Err(map_workbench_error(WorkbenchError::Conflict(
                        "cannot delete an in-use macro".into(),
                    )));
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("delete_macro:{macro_id}"),
                    preview: json!({
                        "action": "delete_macro",
                        "macro_id": macro_id,
                        "name": sanitize_external_text(&summary.action.name).0,
                    }),
                    plan: IntentPlan::DeleteMacro { macro_id },
                })
            }
            "delete_multi" => {
                let multi_id = require_str(args, "multi_id")?.to_string();
                let found = self
                    .document_store
                    .draft
                    .multis()
                    .into_iter()
                    .find(|summary| summary.id == multi_id);
                let Some(summary) = found else {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        format!("multi not found: {multi_id}"),
                        None,
                    ));
                };
                if !summary.references.is_empty()
                    || matches!(self.active_modal(),Some(EditorModalProjection::MultiEditor(m)) if m.multi_id.as_ref() == Some(&multi_id))
                {
                    return Err(map_workbench_error(WorkbenchError::Conflict(
                        "cannot delete an in-use multi".into(),
                    )));
                }
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("delete_multi:{multi_id}"),
                    preview: json!({
                        "action": "delete_multi",
                        "multi_id": multi_id,
                        "name": sanitize_external_text(&summary.action.name).0,
                    }),
                    plan: IntentPlan::DeleteMulti { multi_id },
                })
            }
            "reset_board_layer_plan" => {
                let current_plan = self
                    .document_store
                    .board_layer_plan()
                    .cloned()
                    .unwrap_or_default();
                let plan_bytes = serde_json::to_vec(&current_plan).unwrap_or_default();
                let plan_digest = sha256_hex(&plan_bytes);
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("reset_board_layer_plan:{plan_digest}"),
                    preview: json!({
                        "action": "reset_board_layer_plan",
                        "current_plan_sha256": plan_digest,
                    }),
                    plan: IntentPlan::ResetBoardLayerPlan,
                })
            }
            "restore_default_layout" => {
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, false)?;
                self.ensure_editable_target(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("restore_default_layout:{profile_id}:{layer_id}"),
                    preview: json!({
                        "action": "restore_default_layout",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                    }),
                    plan: IntentPlan::RestoreDefaultLayout {
                        profile_id,
                        layer_id,
                    },
                })
            }
            "reset_layer_lighting" => {
                if self.has_transactional_modal() {
                    return Err(AgentRpcResponse::err(
                    AgentErrorCode::Conflict,
                    "cannot reset layer lighting while apply preparation or reconnect comparison modal is active",
                    None,
                ));
                }
                let (profile_id, layer_id) = self.resolve_target_profile_and_layer(args, false)?;
                self.ensure_editable_target(&profile_id, &layer_id)
                    .map_err(map_workbench_error)?;
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: format!("reset_layer_lighting:{profile_id}:{layer_id}"),
                    preview: json!({
                        "action": "reset_layer_lighting",
                        "profile_id": profile_id,
                        "layer_id": layer_id,
                    }),
                    plan: IntentPlan::ResetLayerLighting {
                        profile_id,
                        layer_id,
                    },
                })
            }
            "confirm_staged_preset_import" => {
                let Some(staged) = self.pending_preset_import.as_ref() else {
                    return Err(AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        "no staged preset import pending",
                        None,
                    ));
                };
                let content_sha256 = sha256_hex(staged.raw_text.as_bytes());
                let fingerprint = format!("confirm_staged_preset_import:{content_sha256}");
                Ok(PreparedIntent {
                    tier,
                    target_fingerprint: fingerprint,
                    preview: json!({
                        "action": "confirm_staged_preset_import",
                        "name": sanitize_external_text(&staged.name).0,
                        "scope": staged.scope,
                        "profile_count": staged.profile_count,
                        "layer_count": staged.layer_count,
                        "action_count": staged.action_count,
                        "content_sha256": content_sha256,
                    }),
                    plan: IntentPlan::ConfirmStagedPresetImport,
                })
            }
            _ => Err(AgentRpcResponse::err(
                AgentErrorCode::InvalidRequest,
                format!("unknown action intent: {intent}"),
                None,
            )),
        }
    }
}
