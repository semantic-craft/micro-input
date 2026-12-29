use super::*;
impl WorkbenchStore {
    pub(super) fn build_status_value(&self) -> Value {
        let proj = self.projection();
        json!({
            "mode": "live",
            "document_revision": self.document_store.draft.revision,
            "host_revision": self.document_store.host_revision(),
            "active_profile_id": self.resolved_active_profile_id(),
            "active_profile_name": sanitize_external_text(&self.active_profile_display_name()).0,
            "selected_profile_id": self.selected_profile_id(),
            "selected_layer_id": self.selected_layer_id(),
            "device_connected": self.device_session_connected(),
            "accessibility_trusted": proj.header.accessibility_trusted,
            "host_execution_enabled": self.document_store.host_execution_enabled(),
            "competing_input_app_running": proj.status_menu.competing_host_notice.is_some(),
            "unified_profile_mode": self.document_store.unified_profile_mode(),
            "is_profile_locked": proj.sidebar.is_profile_locked,
            "ui_language": proj.header.ui_language,
            "can_undo": proj.header.can_undo,
            "can_redo": proj.header.can_redo,
            "busy": proj.header.busy,
            "app_version": proj.header.engine_version,
        })
    }

    pub(super) fn build_profiles_section(&self) -> Value {
        let doc = &self.document_store.draft.document;
        let graph = &doc.editable.graph;
        let proj = self.projection();
        let active_id = self.resolved_active_profile_id();
        let selected_id = self.selected_profile_id();
        let quick_ids: BTreeSet<&str> = proj
            .sidebar
            .quick_switch_profile_ids
            .iter()
            .map(String::as_str)
            .collect();

        let profiles: Vec<Value> = graph
            .profile_order
            .iter()
            .filter_map(|pid| {
                let profile = graph.profiles.get(pid)?;
                let is_protected = self.is_protected_oai_profile(pid);
                let canonical = crate::sidebar::CanonicalAgent::from_profile_name(&profile.name);
                let display_name = canonical
                    .map(|a| a.display_name().to_string())
                    .unwrap_or_else(|| profile.name.clone());
                Some(json!({
                    "profile_id": pid,
                    "name": sanitize_external_text(&profile.name).0,
                    "display_name": sanitize_external_text(&display_name).0,
                    "canonical_agent": canonical,
                    "is_selected": selected_id == Some(pid.as_str()),
                    "is_active_host": active_id.as_deref() == Some(pid.as_str()),
                    "is_protected_oai": is_protected,
                    "is_quick_switch": quick_ids.contains(pid.as_str()),
                    "layer_count": profile.layer_order.len(),
                    "layer_ids": profile.layer_order,
                }))
            })
            .collect();

        json!({
            "selected_profile_id": selected_id,
            "active_host_profile_id": active_id,
            "unified_profile_mode": proj.sidebar.unified_profile_mode,
            "is_profile_locked": proj.sidebar.is_profile_locked,
            "locked_profile_id": proj.sidebar.locked_profile_id,
            "quick_switch_profile_ids": proj.sidebar.quick_switch_profile_ids,
            "profiles": profiles,
        })
    }

    pub(super) fn build_board_section(&self) -> Value {
        let proj = self.projection();
        let board = &proj.sidebar.board_layers;
        let canvas = &proj.canvas;

        let layers: Vec<Value> = board
            .layers
            .iter()
            .map(|layer| {
                json!({
                    "layer": layer.layer,
                    "leds": layer.leds,
                    "profile_id": layer.profile_id,
                    "display_name": sanitize_external_text(&layer.display_name).0,
                    "owner": layer.owner,
                    "is_preview_selected": layer.is_preview_selected,
                })
            })
            .collect();

        let layer_tabs: Vec<Value> = canvas
            .layer_tabs
            .iter()
            .map(|tab| {
                json!({
                    "layer_id": tab.layer_id,
                    "name": sanitize_external_text(&tab.name).0,
                    "is_selected": tab.is_selected,
                    "is_protected_oai": tab.is_protected_oai,
                })
            })
            .collect();

        let slots: Vec<Value> = canvas
            .keycap_cells
            .iter()
            .map(|cell| {
                json!({
                    "surface": cell.surface,
                    "primary_slot": cell.primary_slot,
                    "effective_slot": cell.effective_slot,
                    "binding_id": cell.binding_id,
                    "concise_caption": sanitize_external_text(&cell.concise_caption).0,
                    "is_session_slot": cell.is_session_slot,
                    "is_selected": cell.is_selected,
                    "is_available": cell.is_available,
                })
            })
            .collect();

        json!({
            "selected_profile_id": canvas.profile_id,
            "selected_layer_id": canvas.selected_layer_id,
            "selected_surface": canvas.selected_surface,
            "selected_logical_slot": canvas.selected_logical_slot,
            "bottom_row_layout": canvas.bottom_row_layout,
            "can_edit_bindings": canvas.can_edit_bindings,
            "usb_startup_profile_id": board.usb_startup_profile_id,
            "observed_layer": board.observed_layer,
            "runtime_ready": board.runtime_ready,
            "can_apply": board.can_apply,
            "board_layers": layers,
            "layer_tabs": layer_tabs,
            "slots": slots,
        })
    }

    pub(super) fn build_sessions_section(&self) -> Value {
        let strip = &self.projection().session_strip;
        let slots: Vec<Value> = strip
        .slots
        .iter()
        .map(|slot| {
            json!({
                "slot_index": slot.slot_index,
                "key_binding_id": slot.key_binding_id,
                "mode": slot.mode,
                "status": slot.status,
                "kind": slot.kind,
                "agent": slot.agent,
                "title": UntrustedExternalText::from_raw(&slot.title),
                "status_detail": slot.status_detail.as_deref().map(UntrustedExternalText::from_raw),
                "is_unread_blue_dot": slot.is_unread_blue_dot,
                "is_working_animated": slot.is_working_animated,
                "led_color_hex": slot.led_color_hex,
            })
        })
        .collect();

        let map_pills =
            |pills: &[crate::session_strip::SessionCapsulePillProjection]| -> Vec<Value> {
                pills
                    .iter()
                    .take(16)
                    .map(|pill| {
                        json!({
                            "agent": pill.agent,
                            "kind": pill.kind,
                            "title": UntrustedExternalText::from_raw(&pill.title),
                            "color_hex": pill.color_hex,
                        })
                    })
                    .collect()
            };

        json!({
            "attention_count": strip.attention_count,
            "unread_completed_count": strip.unread_completed_count,
            "working_count": strip.working_count,
            "top_six_bound_as_session_keys": strip.top_six_bound_as_session_keys,
            "slots": slots,
            "attention_pills": map_pills(&strip.attention_pills),
            "completed_blue_dot_pills": map_pills(&strip.completed_blue_dot_pills),
            "working_pills": map_pills(&strip.working_pills),
        })
    }

    pub(super) fn build_lighting_section(&self) -> Value {
        let lp = &self.projection().session_strip.lighting_popover;
        let selected_layer_lighting = self
            .selected_layer_id()
            .and_then(|lid| summarize_layer_lighting(&self.document_store.draft, lid));
        json!({
            "lighting_enabled": lp.lighting_enabled,
            "auto_session_color": lp.auto_session_color,
            "only_glow_on_attention_or_completed": lp.only_glow_on_attention_or_completed,
            "glow_on_working": lp.glow_on_working,
            "ambient_color": lp.ambient_color,
            "working_color": lp.working_color,
            "brightness": lp.brightness,
            "auto_off_timeout": lp.auto_off_timeout,
            "manual_preview_phase": lp.manual_preview_phase,
            "suspended_by_protected_layer": lp.suspended_by_protected_layer,
            "session_sa_rgb_sync_enabled": self.document_store.v070_session_sa_rgb_sync_enabled(),
            "selected_layer_lighting": selected_layer_lighting,
        })
    }

    pub(super) fn build_device_section(&self) -> Value {
        let proj = self.projection();
        let v070 = &proj.v070_hardware;
        let candidates: Vec<Value> = proj
        .header
        .candidate_devices
        .iter()
        .take(16)
        .map(|cand| {
            json!({
                "selector_key": redact_user_paths(&cand.selector_key),
                "product": UntrustedExternalText::from_raw(&cand.product),
                "serial_number": cand.serial_number.as_deref().map(UntrustedExternalText::from_raw),
                "display_label": UntrustedExternalText::from_raw(&cand.display_label),
                "is_connected": cand.is_connected,
                "is_preferred": cand.is_preferred,
            })
        })
        .collect();

        let device_name = (!v070.device_name.name.trim().is_empty())
            .then(|| UntrustedExternalText::from_raw(&v070.device_name.name));

        json!({
            "connected": self.device_session_connected(),
            "hardware_rpc_verified": self.hardware_rpc_verified,
            "summary": UntrustedExternalText::from_raw(&proj.device_summary),
            "firmware_version": self.observed_firmware_version().map(|v| sanitize_external_text(&v).0),
            "v070_supported": v070.supported,
            "v070_synced": v070.synced,
            "v070_busy": v070.busy,
            "active_profile": v070.active_profile,
            "active_layer": v070.active_layer,
            "active_joystick_mode": v070.active_joystick_mode,
            "battery_percent": v070.battery_percent,
            "is_charging": v070.is_charging,
            "device_name": device_name,
            "last_error": v070.last_error.as_deref().map(UntrustedExternalText::from_raw),
            "candidates": candidates,
        })
    }
}
pub(super) fn build_capabilities_section() -> Value {
    json!({
        "api_version": AGENT_API_VERSION,
        "transport": "unix_json_v2",
        "confirm_token_ttl_secs": CONFIRM_TOKEN_TTL.as_secs(),
        "sections": AgentSection::ALL.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        "query_targets": AgentQueryTarget::ALL.iter().map(|t| t.as_str()).collect::<Vec<_>>(),
        "safe_intents": SAFE_INTENTS,
        "confirm_required_intents": CONFIRM_REQUIRED_INTENTS,
        "denied_intents": DENIED_INTENTS,
    })
}

impl WorkbenchStore {
    pub(super) fn handle_query(&self, query: AgentQuery) -> AgentRpcResponse {
        let (limit, filter_lower) = query_options(query.limit, query.filter.as_deref());

        let draft = &self.document_store.draft;
        let cmd_exec_enabled = self.document_store.command_execution_enabled();

        match query.target {
            AgentQueryTarget::Profile => {
                if let Some(pid) = query.profile_id.as_deref() {
                    return match PROJECTION.profile(
                        draft,
                        pid,
                        self.selected_profile_id(),
                        self.resolved_active_profile_id().as_deref(),
                    ) {
                        Ok(value) => AgentRpcResponse::ok(value),
                        Err(err) => AgentRpcResponse::err(AgentErrorCode::NotFound, err, None),
                    };
                }
                let items = PROJECTION.profiles(draft, filter_lower.as_deref(), limit);
                AgentRpcResponse::ok(json!({ "limit": limit, "items": items }))
            }
            AgentQueryTarget::Layer | AgentQueryTarget::Slot => {
                let selected = self.selected_profile_id();
                let Some(pid) = query.profile_id.as_deref().or(selected) else {
                    return AgentRpcResponse::err(
                        AgentErrorCode::NotFound,
                        "no profile selected or specified",
                        None,
                    );
                };
                let lid = query.layer_id.as_deref().or_else(|| {
                    if selected == Some(pid) {
                        self.selected_layer_id()
                    } else {
                        None
                    }
                });
                let resolved = match resolve_layer(draft, pid, lid) {
                    Ok(resolved) => resolved,
                    Err(err) => return AgentRpcResponse::err(AgentErrorCode::NotFound, err, None),
                };
                if matches!(query.target, AgentQueryTarget::Layer) {
                    return AgentRpcResponse::ok(PROJECTION.layer(&resolved, cmd_exec_enabled));
                }
                let slot = query
                    .slot
                    .or_else(|| self.selected_binding_slot())
                    .unwrap_or(0);
                if slot >= 20 {
                    return AgentRpcResponse::err(
                        AgentErrorCode::InvalidRequest,
                        format!("slot {slot} out of range (expected 0..20)"),
                        None,
                    );
                }
                let layout = self.projection().canvas.bottom_row_layout;
                let surface = ControlSurfaceId::from_logical_slot(slot, layout);
                let mut value = PROJECTION.slot(&resolved, slot, cmd_exec_enabled);
                value["surface"] = json!(surface);
                value["binding_id"] = json!(surface.map(|s| s.binding_id()));
                AgentRpcResponse::ok(value)
            }
            AgentQueryTarget::Actions => AgentRpcResponse::ok(PROJECTION.actions(
                Some(draft),
                filter_lower.as_deref(),
                limit,
                cmd_exec_enabled,
            )),
            AgentQueryTarget::Sessions => {
                let strip = &self.projection().session_strip;
                let slots: Vec<Value> = strip
                .slots
                .iter()
                .filter(|slot| {
                    let Some(f) = filter_lower.as_deref() else {
                        return true;
                    };
                    slot.title.to_lowercase().contains(f)
                        || slot.key_binding_id.to_lowercase().contains(f)
                        || format!("{:?}", slot.kind).to_lowercase().contains(f)
                        || slot
                            .agent
                            .is_some_and(|a| a.display_name().to_lowercase().contains(f))
                })
                .take(limit)
                .map(|slot| {
                    json!({
                        "slot_index": slot.slot_index,
                        "key_binding_id": slot.key_binding_id,
                        "mode": slot.mode,
                        "status": slot.status,
                        "kind": slot.kind,
                        "agent": slot.agent,
                        "title": UntrustedExternalText::from_raw(&slot.title),
                        "status_detail": slot.status_detail.as_deref().map(UntrustedExternalText::from_raw),
                        "is_unread_blue_dot": slot.is_unread_blue_dot,
                        "is_working_animated": slot.is_working_animated,
                        "led_color_hex": slot.led_color_hex,
                    })
                })
                .collect();
                AgentRpcResponse::ok(json!({
                    "attention_count": strip.attention_count,
                    "unread_completed_count": strip.unread_completed_count,
                    "working_count": strip.working_count,
                    "limit": limit,
                    "slots": slots,
                }))
            }
            AgentQueryTarget::Device => AgentRpcResponse::ok(self.build_device_section()),
            AgentQueryTarget::DiagnosticsSummary => {
                let proj = self.projection();
                let last_diag = self.last_exported_diagnostics_path().map(|raw| {
                    let basename = Path::new(raw)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("diagnostic-report.json")
                        .to_string();
                    json!({
                        "basename": basename,
                        "redacted_path": redact_user_paths(raw),
                    })
                });
                AgentRpcResponse::ok(json!({
                    "document_revision": self.document_store.draft.revision,
                    "host_revision": self.document_store.host_revision(),
                    "device_connected": self.device_session_connected(),
                    "hardware_rpc_verified": self.hardware_rpc_verified,
                    "accessibility_trusted": proj.header.accessibility_trusted,
                    "host_execution_enabled": self.document_store.host_execution_enabled(),
                    "command_execution_enabled": self.document_store.command_execution_enabled(),
                    "competing_input_app_running": proj.status_menu.competing_host_notice.is_some(),
                    "firmware_version": self.observed_firmware_version().map(|v| sanitize_external_text(&v).0),
                    "status_message": sanitize_external_text(self.status_message()).0,
                    "last_exported_diagnostics": last_diag,
                    "runtime_perf": self.runtime_perf_report(),
                    "last_device_error": proj.v070_hardware.last_error.as_deref().map(UntrustedExternalText::from_raw),
                }))
            }
            AgentQueryTarget::Capabilities => AgentRpcResponse::ok(build_capabilities_section()),
        }
    }
}
