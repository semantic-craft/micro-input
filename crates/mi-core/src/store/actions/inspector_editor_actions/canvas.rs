use super::*;
impl WorkbenchStore {
    pub fn dispatch_canvas_action(&mut self, action: CanvasAction) -> Result<(), WorkbenchError> {
        match action {
            CanvasAction::SelectSurface(mut surface) => {
                let layout = self.current_bottom_row_layout();
                if surface == ControlSurfaceId::Key11 && layout == BottomRowLayout::Merged {
                    surface = ControlSurfaceId::Key10;
                }
                self.selected_surface = surface;
                let slot = self.effective_slot_for_surface(surface);
                self.selected_binding_slot = Some(slot);
                self.commit_runtime_update();
                Ok(())
            }
            CanvasAction::SelectLogicalSlot(slot) => {
                let layout = self.current_bottom_row_layout();
                if let Some(surface) = ControlSurfaceId::from_logical_slot(slot, layout) {
                    self.selected_surface = surface;
                    self.selected_binding_slot = Some(slot);
                    if (16..=19).contains(&slot)
                        && self.selected_joystick_direction.logical_sector_slot() != slot
                    {
                        self.selected_joystick_direction = match slot {
                            16 => JoystickDirection8::North,
                            17 => JoystickDirection8::West,
                            18 => JoystickDirection8::South,
                            _ => JoystickDirection8::East,
                        };
                    }
                    self.commit_runtime_update();
                }
                Ok(())
            }
            CanvasAction::SelectJoystickDirection(dir) => {
                self.selected_surface = ControlSurfaceId::Joystick;
                self.selected_joystick_direction = dir;
                self.selected_binding_slot = Some(dir.logical_sector_slot());
                self.commit_runtime_update();
                Ok(())
            }
            CanvasAction::ClickCanvasPoint {
                x_milli_px,
                y_milli_px,
            } => {
                let px_x = x_milli_px as f32 / 1000.0;
                let px_y = y_milli_px as f32 / 1000.0;
                if let Some(dir) = self
                    .projection
                    .canvas
                    .hit_test_joystick_direction(px_x, px_y)
                {
                    self.selected_surface = ControlSurfaceId::Joystick;
                    self.selected_joystick_direction = dir;
                    self.selected_binding_slot = Some(dir.logical_sector_slot());
                    self.commit_runtime_update();
                    return Ok(());
                }
                if let Some(surface) = self.projection.canvas.hit_test_point(px_x, px_y) {
                    self.selected_surface = surface;
                    let slot = self.effective_slot_for_surface(surface);
                    self.selected_binding_slot = Some(slot);
                    self.commit_runtime_update();
                }
                Ok(())
            }
            CanvasAction::SelectLayer(layer_id) => {
                if self
                    .document_store
                    .draft
                    .document
                    .editable
                    .graph
                    .layers
                    .contains_key(&layer_id)
                {
                    let layer_changed =
                        self.selected_layer_id.as_deref() != Some(layer_id.as_str());
                    if layer_changed {
                        self.cancel_encoder_model_picker();
                    }
                    self.selected_layer_id = Some(layer_id);
                    self.v070_hardware.device_layer_override = None;
                    self.normalize_surface_for_current_layer();
                    if layer_changed {
                        self.sync_lighting_preview_after_document_change();
                    }
                    self.refresh_four_app_lighting();
                    self.commit_runtime_update();
                }
                Ok(())
            }
            CanvasAction::SetBottomRowLayout(layout) => {
                self.ensure_layer_editable()?;
                let _ = self.apply_routing_operation(RoutingOperation::BottomRowLayout { layout });
                self.bottom_row_layout = layout;
                self.merge_wide_key
                    .store(layout.is_merged(), Ordering::SeqCst);
                self.normalize_surface_for_current_layer();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            CanvasAction::MergeBottomRowAcrossLayers => {
                self.ensure_layer_editable()?;
                let pid = self
                    .selected_profile_id
                    .clone()
                    .ok_or_else(|| WorkbenchError::NotFound("未选择方案".to_string()))?;
                self.document_store
                    .update(|draft| {
                        draft.mutate(|doc| {
                            doc.merge_keys_across_layers(&pid, 10, 11, None)?;
                            Ok(())
                        })
                    })
                    .map_err(WorkbenchError::Storage)?;
                let _ = self.apply_routing_operation(RoutingOperation::BottomRowLayout {
                    layout: BottomRowLayout::Merged,
                });
                self.bottom_row_layout = BottomRowLayout::Merged;
                self.merge_wide_key.store(true, Ordering::SeqCst);
                self.normalize_surface_for_current_layer();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            CanvasAction::SetShowKeycapIcons(show) => {
                self.show_keycap_icons = show;
                self.commit_runtime_update();
                Ok(())
            }
            CanvasAction::SetShowKeycapLabels(show) => {
                self.show_keycap_labels = show;
                self.commit_runtime_update();
                Ok(())
            }
            CanvasAction::ApplyKnobJoystickPreset(preset) => {
                self.ensure_layer_editable()?;
                let (pid, lid) = self.require_selected_profile_and_layer()?;
                if !preset.is_universal() {
                    if let Some(profile) = self
                        .document_store
                        .draft
                        .document
                        .editable
                        .graph
                        .profiles
                        .get(&pid)
                    {
                        let agent = CanonicalAgent::from_profile_name(&profile.name);
                        if agent == Some(CanonicalAgent::Codex) && !preset.is_codex() {
                            return Err(WorkbenchError::Preset(
                                "Codex 方案不支持 Antigravity 旋钮与摇杆预设".into(),
                            ));
                        }
                        if agent == Some(CanonicalAgent::Antigravity) && preset.is_codex() {
                            return Err(WorkbenchError::Preset(
                                "Antigravity 方案不支持 Codex 旋钮预设".into(),
                            ));
                        }
                    }
                }
                let pairs: &[(u32, &str)] = match preset {
                    KnobJoystickPreset::ModelSelectionAndMouse => &[
                        (13, "agent-model-picker-prev"),
                        (14, "agent-model-picker-next"),
                        (15, "agent-search"),
                        (16, "agent-model-picker-prev"),
                        (17, "agent-model-picker-effort-left"),
                        (18, "agent-model-picker-next"),
                        (19, "agent-model-picker-effort-right"),
                    ],
                    KnobJoystickPreset::CycleWorkingAndBlueDot => &[
                        (13, "ag-cycle-attention-prev"),
                        (14, "ag-cycle-attention-next"),
                        (15, "four-app-attention"),
                        (16, "ag-cycle-working-prev"),
                        (17, "ag-cycle-completed-prev"),
                        (18, "ag-cycle-working-next"),
                        (19, "ag-cycle-completed-next"),
                    ],
                    KnobJoystickPreset::DualScrollProjectsAndChat => &[
                        (13, "ag-sidebar-scroll-up"),
                        (14, "ag-sidebar-scroll-down"),
                        (15, "agent-submit"),
                        (16, "ag-prev-conversation"),
                        (17, "ag-prev-project"),
                        (18, "ag-next-conversation"),
                        (19, "ag-next-project"),
                    ],
                    KnobJoystickPreset::CodexScrollChatAndBottom => &[
                        (13, "codex-scroll-up"),
                        (14, "codex-scroll-down"),
                        (15, "codex-scroll-to-bottom"),
                    ],
                    KnobJoystickPreset::CodexReasoningEffortAndSpeed => &[
                        (13, "codex-effort-down"),
                        (14, "codex-effort-up"),
                        (15, "codex-toggle-fast-mode"),
                    ],
                    KnobJoystickPreset::MousePointerAndScroll => &[
                        (13, "host-mouse-scroll-up"),
                        (14, "host-mouse-scroll-down"),
                        (15, "host-mouse-speed-cycle"),
                        (16, "host-mouse-move-up"),
                        (17, "host-mouse-move-left"),
                        (18, "host-mouse-move-down"),
                        (19, "host-mouse-move-right"),
                    ],
                };
                let v070_supported = self.v070_hardware.projection.supported;
                let catalog = mi_model::draft::actions();
                self.document_store
                    .update(|draft| {
                        match preset {
                            KnobJoystickPreset::ModelSelectionAndMouse => {
                                draft.set_control_settings(
                                    &pid,
                                    &lid,
                                    mi_model::control_settings::ControlSettings {
                                        joystick_mode: "mouse".into(),
                                        active_sectors: 0,
                                        encoder_hold_action_id: None,
                                    },
                                )?;
                                let search_action = catalog
                                    .iter()
                                    .find(|a| a.id == "agent-search")
                                    .cloned()
                                    .ok_or_else(|| "未找到内置动作 agent-search".to_string())?;
                                draft.assign_encoder_hold(
                                    &json!(pid),
                                    &json!(lid),
                                    search_action,
                                )?;
                            }
                            KnobJoystickPreset::MousePointerAndScroll => {
                                draft.unassign_encoder_hold(&json!(pid), &json!(lid))?;
                                let (joystick_mode, active_sectors) = if v070_supported {
                                    ("mouse", 0)
                                } else {
                                    ("logical_sectors", 4)
                                };
                                draft.set_control_settings(
                                    &pid,
                                    &lid,
                                    mi_model::control_settings::ControlSettings {
                                        joystick_mode: joystick_mode.into(),
                                        active_sectors,
                                        encoder_hold_action_id: None,
                                    },
                                )?;
                            }
                            _ => {
                                draft.unassign_encoder_hold(&json!(pid), &json!(lid))?;
                            }
                        }
                        for &(slot, action_id) in pairs {
                            let action = catalog
                                .iter()
                                .find(|a| a.id == action_id)
                                .cloned()
                                .ok_or_else(|| format!("未找到内置动作 {action_id}"))?;
                            draft.assign(&json!(pid), &json!(lid), slot, action)?;
                        }
                        Ok(())
                    })
                    .map_err(WorkbenchError::Storage)?;
                self.sync_six_layer_routing_context();
                let _ = self.maybe_sync_v070_active_profile_layer();
                self.sync_v070_session_sa_rgb();
                self.commit_runtime_update();
                Ok(())
            }
            CanvasAction::AssignSlotAction { slot, action_id } => {
                let (pid, lid) = self.require_selected_profile_and_layer()?;
                self.set_slot_action(&pid, &lid, Some(slot), None, Some(&action_id))
                    .map(|_| ())
            }
            CanvasAction::UnlockBySwitchingOrCreatingCustomLayer => {
                let pid = self
                    .selected_profile_id
                    .clone()
                    .ok_or_else(|| WorkbenchError::NotFound("未选择方案".to_string()))?;
                let existing_editable = self
                    .document_store
                    .draft
                    .document
                    .editable
                    .graph
                    .profiles
                    .get(&pid)
                    .and_then(|p| {
                        p.layer_order
                            .iter()
                            .find(|lid| {
                                !self
                                    .document_store
                                    .draft
                                    .document
                                    .is_protected_oai_layer(lid)
                            })
                            .cloned()
                    });
                let target_lid = if let Some(lid) = existing_editable {
                    lid
                } else {
                    return self.create_layer(&pid, true, "自定义层").map(|_| ());
                };
                self.selected_layer_id = Some(target_lid);
                self.v070_hardware.device_layer_override = None;
                self.normalize_surface_for_current_layer();
                self.sync_lighting_preview_after_document_change();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
        }
    }
}
