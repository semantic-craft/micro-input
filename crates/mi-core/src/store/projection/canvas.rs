use super::*;
impl ProjectionInputs<'_> {
    pub(in crate::store) fn build_canvas_projection(
        &self,
        can_edit_draft: bool,
    ) -> CanvasProjection {
        let locale = self.resolved_locale;
        let doc = &self.document_store.draft.document;
        let graph = &doc.editable.graph;
        let profile = self
            .selected_profile_id
            .as_ref()
            .and_then(|pid| graph.profiles.get(pid));
        let profile_display_name = profile
            .map(|p| {
                CanonicalAgent::from_profile_name(&p.name)
                    .map(|a| a.display_name_localized(locale).to_string())
                    .unwrap_or_else(|| mi_model::i18n::localize_profile_name(&p.name, locale))
            })
            .unwrap_or_default();

        let layer_tabs: Vec<CanvasLayerTab> = profile
            .map(|p| {
                p.layer_order
                    .iter()
                    .filter_map(|lid| {
                        let l = graph.layers.get(lid)?;
                        Some(CanvasLayerTab {
                            layer_id: lid.clone(),
                            name: mi_model::i18n::localize_layer_name(&l.name, locale),
                            is_selected: self.selected_layer_id.as_deref() == Some(lid.as_str()),
                            is_protected_oai: doc.is_protected_oai_layer(lid),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let layer = self
            .selected_layer_id
            .as_ref()
            .and_then(|lid| graph.layers.get(lid));
        let bottom_row_layout = self.current_bottom_row_layout();

        let is_protected = self.is_selected_layer_protected();
        let can_edit_bindings = can_edit_draft && layer.is_some() && !is_protected;
        let can_add_lighting = can_edit_draft && layer.is_some() && !is_protected;
        let can_export_or_copy_layer = layer.is_some() && !is_protected;
        let inspector_expanded = !is_protected;

        let protected_lock = if is_protected {
            let lid = self.selected_layer_id.clone().unwrap_or_default();
            let layer_name = layer
                .map(|l| mi_model::i18n::localize_layer_name(&l.name, locale))
                .unwrap_or_else(|| "ChatGPT".to_string());
            let owner_client_name = profile
                .map(|p| mi_model::i18n::localize_profile_name(&p.name, locale))
                .unwrap_or_else(|| "ChatGPT / Codex".to_string());
            Some(ProtectedLayerLockProjection {
                is_locked: true,
                layer_id: lid,
                layer_name,
                owner_client_name,
                lock_badge_text: crate::i18n::tr(
                    "只读保护层 · 保留原生映射 (KV_OAI_*)",
                    locale,
                )
                .to_string(),
                explanation_text: crate::i18n::tr(
                    "保留此层的 OAI 固件映射；USB 独占后由 Micro Input 当前方案处理输入。按键映射、预设覆盖与灯光编辑保持只读保护。",
                    locale,
                )
                .to_string(),
                unlock_button_title: crate::i18n::tr("新建并切换到自定义层", locale).to_string(),
            })
        } else {
            None
        };

        let step = KEY_1U_SIZE + KEY_GAP;
        let indexed_controls = index_layer_controls(layer);
        let encoder_bounds =
            CanvasRect::new(CANVAS_PADDING, CANVAS_PADDING, KEY_1U_SIZE, KEY_1U_SIZE);
        let (hold_full_title, hold_act) =
            resolve_encoder_hold_action_info_localized(doc, layer, locale);
        let hold_label = if hold_act.is_some() {
            format_concise_keycap_caption_localized(&hold_full_title, locale)
        } else {
            crate::i18n::tr("未绑定", locale).to_string()
        };
        let encoder = EncoderDialProjection {
            bounds: encoder_bounds,
            ccw_bounds: CanvasRect::new(CANVAS_PADDING, CANVAS_PADDING, 22.0, KEY_1U_SIZE),
            cw_bounds: CanvasRect::new(
                CANVAS_PADDING + KEY_1U_SIZE - 22.0,
                CANVAS_PADDING,
                22.0,
                KEY_1U_SIZE,
            ),
            press_bounds: CanvasRect::new(CANVAS_PADDING + 22.0, CANVAS_PADDING + 22.0, 24.0, 24.0),
            ccw_label: resolve_indexed_slot_localized(doc, &indexed_controls, 13, locale).0,
            cw_label: resolve_indexed_slot_localized(doc, &indexed_controls, 14, locale).0,
            press_label: format_concise_keycap_caption_localized(
                &resolve_indexed_slot_localized(doc, &indexed_controls, 15, locale).0,
                locale,
            ),
            hold_label,
            selected_slot: match self.selected_surface {
                ControlSurfaceId::EncoderCcw => Some(13),
                ControlSurfaceId::EncoderCw => Some(14),
                ControlSurfaceId::EncoderPress | ControlSurfaceId::EncoderHold => Some(15),
                _ => None,
            },
            ring_glow_hex: if is_protected {
                "#222222".to_string()
            } else {
                "#0088FF".to_string()
            },
        };

        let joy_x = CANVAS_PADDING + step * 3.0;
        let joy_y = CANVAS_PADDING;
        let joy_bounds = CanvasRect::new(joy_x, joy_y, KEY_1U_SIZE, KEY_1U_SIZE);
        let (jcx, jcy) = joy_bounds.center();
        let sectors: Vec<JoystickDirectionBadge> = JoystickDirection8::ALL
            .into_iter()
            .map(|dir| {
                let (ux, uy) = dir.unit_offset();
                let bx = jcx + ux * 24.0;
                let by = jcy + uy * 24.0;
                let logical_slot = dir.logical_sector_slot();
                let full_title =
                    resolve_indexed_slot_localized(doc, &indexed_controls, logical_slot, locale).0;
                JoystickDirectionBadge {
                    direction: dir,
                    logical_slot,
                    bounds: CanvasRect::new(bx - 6.0, by - 6.0, 12.0, 12.0),
                    concise_label: format_concise_keycap_caption_localized(&full_title, locale),
                    icon_token: Some(dir.label().to_string()),
                    is_selected: self.selected_surface == ControlSurfaceId::Joystick
                        && self.selected_joystick_direction == dir,
                }
            })
            .collect();

        let joystick_mode = layer
            .and_then(|l| l.control_settings.as_ref())
            .map(|s| JoystickControlMode::from_model_str(&s.joystick_mode));
        let (joystick_ui_mode, joystick_mode_label_zh) = match joystick_mode {
            Some(JoystickControlMode::Mouse) => ("mouse", "硬件指针"),
            Some(JoystickControlMode::Scroll) => ("scroll", "硬件滚轮"),
            Some(JoystickControlMode::LogicalSectors | JoystickControlMode::Source) | None => {
                ("logical_sectors", "8向摇杆")
            }
        };
        let joystick = JoystickPadProjection {
            bounds: joy_bounds,
            center_deadzone_radius: KEY_1U_SIZE * 0.20,
            mode: joystick_ui_mode.to_string(),
            mode_label: crate::i18n::tr(joystick_mode_label_zh, locale).to_string(),
            active_direction: self.selected_joystick_direction,
            sectors,
            is_selected: self.selected_surface == ControlSurfaceId::Joystick,
        };

        let key_surfaces = [
            (ControlSurfaceId::Key0, 0u8, 1u8),
            (ControlSurfaceId::Key1, 0, 2),
            (ControlSurfaceId::Key2, 1, 0),
            (ControlSurfaceId::Key3, 1, 1),
            (ControlSurfaceId::Key4, 1, 2),
            (ControlSurfaceId::Key5, 1, 3),
            (ControlSurfaceId::Key6, 2, 0),
            (ControlSurfaceId::Key7, 2, 1),
            (ControlSurfaceId::Key8, 2, 2),
            (ControlSurfaceId::Key9, 2, 3),
            (ControlSurfaceId::Key10, 3, 1),
            (ControlSurfaceId::Key11, 3, 2),
            (ControlSurfaceId::Key12, 3, 3),
        ];

        let mut keycap_cells = Vec::with_capacity(13);
        for (surface, row, col) in key_surfaces {
            if surface == ControlSurfaceId::Key11 && bottom_row_layout == BottomRowLayout::Merged {
                continue;
            }
            let span_cols = if surface == ControlSurfaceId::Key10
                && bottom_row_layout == BottomRowLayout::Merged
            {
                2u8
            } else {
                1u8
            };
            let width = if span_cols == 2 {
                KEY_2U_WIDTH
            } else {
                KEY_1U_SIZE
            };
            let x = CANVAS_PADDING + (col as f32) * step;
            let y = CANVAS_PADDING + (row as f32) * step;
            let primary_slot = surface.primary_logical_slot();
            let effective_slot = if surface == ControlSurfaceId::Key10
                && bottom_row_layout == BottomRowLayout::Merged
            {
                resolve_indexed_merged_bottom_slot(doc, &indexed_controls)
            } else {
                primary_slot
            };
            let (full_action_title, action_obj) =
                resolve_indexed_slot_localized(doc, &indexed_controls, effective_slot, locale);
            let override_keycap = if !self.keycap_overrides.is_empty() {
                self.selected_profile_id
                    .as_ref()
                    .and_then(|pid| self.keycap_overrides.get(&(pid.clone(), effective_slot)))
                    .copied()
            } else {
                None
            };
            let silkscreen_icon = Some(
                override_keycap
                    .map(|k| k.glyph_symbol().to_string())
                    .unwrap_or_else(|| {
                        if is_protected && action_obj.is_none() {
                            match effective_slot {
                                0..=5 => "💬".to_string(),
                                10 | 11 => "🎤".to_string(),
                                12 => "⏎".to_string(),
                                _ => "⌘".to_string(),
                            }
                        } else {
                            resolve_silkscreen_icon(effective_slot, action_obj)
                        }
                    }),
            );
            let concise_caption =
                format_concise_keycap_caption_localized(&full_action_title, locale);
            let is_session_slot = (0..6u32)
                .contains(&primary_slot)
                .then_some(primary_slot as usize)
                .filter(|&slot_idx| {
                    action_obj.is_some_and(|a| is_slot_open_action_for_slot(a, slot_idx))
                });
            let keycap_enum = override_keycap.unwrap_or_else(|| {
                if is_protected && action_obj.is_none() {
                    match effective_slot {
                        0..=5 => CodexKeycapId::Apps,
                        10 | 11 => CodexKeycapId::Mic,
                        12 => CodexKeycapId::Play,
                        _ => CodexKeycapId::Term,
                    }
                } else {
                    CodexKeycapId::infer_for_slot(effective_slot, action_obj)
                }
            });
            let keycap_id = format!("{keycap_enum:?}");
            let cell_role = if !(0..6u32).contains(&primary_slot) {
                KeycapRole::ActionKey
            } else if is_protected {
                KeycapRole::TaskKey
            } else if let Some(role) = self.selected_slot_role_override(primary_slot) {
                role
            } else if is_session_slot.is_some() {
                KeycapRole::TaskKey
            } else {
                KeycapRole::ActionKey
            };
            let slot_role = match cell_role {
                KeycapRole::TaskKey => "TaskKey".to_string(),
                KeycapRole::ActionKey => "ActionKey".to_string(),
            };
            let binding_id = surface.binding_id().to_string();
            let per_key_led_hex = if is_protected || !self.lighting.settings.lighting_enabled {
                "#000000".to_string()
            } else {
                self.lighting
                    .full_keypad_feedback
                    .iter()
                    .find(|item| item.binding_id == binding_id)
                    .map(|item| item.color.clone())
                    .unwrap_or_else(|| self.lighting.settings.ambient_color.hex().to_string())
            };

            keycap_cells.push(ControlCellProjection {
                surface,
                primary_slot,
                effective_slot,
                binding_id,
                row,
                col,
                span_cols,
                bounds: CanvasRect::new(x, y, width, KEY_1U_SIZE),
                silkscreen_icon,
                keycap_id,
                slot_role,
                concise_caption,
                full_action_title,
                is_session_slot,
                is_selected: self.selected_surface == surface,
                is_available: action_obj.is_some_and(|action| {
                    !mi_model::host_router::is_reserved_rex_action(&action.payload)
                }) || is_protected,
                per_key_led_hex,
            });
        }

        let underglow_hex = if is_protected || !self.lighting.settings.lighting_enabled {
            "#000000".to_string()
        } else {
            self.lighting
                .dual_zone_feedback
                .as_ref()
                .map(|d| d.underglow_color.clone())
                .unwrap_or_else(|| self.lighting.settings.ambient_color.hex().to_string())
        };

        let selected_logical_slot = self
            .selected_binding_slot
            .unwrap_or_else(|| self.selected_surface.primary_logical_slot());

        let board_preview_layer = match self.document_store.board_preview_selection() {
            BoardPreviewSelection::Layer(layer) => Some(layer),
            BoardPreviewSelection::UsbStartup => None,
        };
        let touch_led_states = board_preview_layer
            .map(|layer| layer.leds())
            .unwrap_or([false; 3]);
        let board_preview_label = board_preview_layer
            .map(|layer| {
                if locale == mi_model::ResolvedLocale::En {
                    format!("Slot {} Preview", layer.number())
                } else {
                    format!("档位 {} 预览", layer.number())
                }
            })
            .unwrap_or_else(|| crate::i18n::tr("USB 默认方案预览", locale).to_string());

        CanvasProjection {
            profile_id: self.selected_profile_id.clone(),
            profile_display_name,
            selected_layer_id: self.selected_layer_id.clone(),
            layer_tabs,
            selected_surface: self.selected_surface,
            selected_logical_slot,
            selected_joystick_direction: self.selected_joystick_direction,
            bottom_row_layout,
            show_keycap_icons: self.show_keycap_icons,
            show_keycap_labels: self.show_keycap_labels,
            encoder,
            joystick,
            keycap_cells,
            status_cluster_bounds: CanvasRect::new(
                CANVAS_PADDING,
                CANVAS_PADDING + step * 3.0,
                KEY_1U_SIZE,
                KEY_1U_SIZE,
            ),
            status_led_hex: underglow_hex.clone(),
            underglow_hex,
            board_preview_layer: board_preview_layer.map(|layer| layer.number()),
            touch_led_states,
            board_preview_label,
            protected_lock,
            can_edit_bindings,
            can_add_lighting,
            can_export_or_copy_layer,
            inspector_expanded,
        }
    }
}
