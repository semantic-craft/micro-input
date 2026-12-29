use super::*;
impl ProjectionInputs<'_> {
    pub(in crate::store) fn build_static_cheat_sheet_projection(&self) -> CheatSheetProjection {
        let locale = self.resolved_locale;
        let doc = &self.document_store.host_store().draft.document;
        let graph = &doc.editable.graph;
        let pid_opt = self.resolved_active_profile_id();
        let layer = pid_opt
            .as_ref()
            .and_then(|pid| runtime_action_profile_id(doc, pid))
            .and_then(|pid| graph.profiles.get(pid))
            .and_then(|p| p.layer_order.first())
            .and_then(|lid| graph.layers.get(lid));

        let is_split = self.current_bottom_row_layout() == BottomRowLayout::Split;
        let slot_defs: [(u32, &str, &str); 20] = [
            (0, "AG00", "左上键"),
            (1, "AG01", "右上键"),
            (2, "AG02", "按键 03"),
            (3, "AG03", "按键 04"),
            (4, "AG04", "按键 05"),
            (5, "AG05", "按键 06"),
            (6, "AG06", "按键 07"),
            (7, "AG07", "按键 08"),
            (8, "AG08", "按键 09"),
            (9, "AG09", "按键 10"),
            (
                10,
                "AG10",
                if is_split {
                    "底行左键"
                } else {
                    "底部宽键（2U）"
                },
            ),
            (11, "AG11", "底行中键"),
            (12, "AG12", "底行右键"),
            (13, "AG13", "旋钮左旋"),
            (14, "AG14", "旋钮右旋"),
            (15, "ENC_CLK", "旋钮按下"),
            (16, "AG15", "摇杆（上）"),
            (17, "AG16", "摇杆（左）"),
            (18, "AG17", "摇杆（下）"),
            (19, "AG18", "摇杆（右）"),
        ];

        let joystick_mode = layer
            .and_then(|l| l.control_settings.as_ref())
            .map(|s| JoystickControlMode::from_model_str(&s.joystick_mode));
        let joystick_ui_mode = match joystick_mode {
            Some(JoystickControlMode::Mouse) => "mouse",
            Some(JoystickControlMode::Scroll) => "scroll",
            Some(JoystickControlMode::LogicalSectors | JoystickControlMode::Source) | None => {
                "logical_sectors"
            }
        };
        let (_, hold_action_opt) = resolve_encoder_hold_action_info(doc, layer);

        let mut key_cells = Vec::with_capacity(20);
        for (slot, binding_id, control_name) in slot_defs {
            if slot == 11 && !is_split {
                continue;
            }
            let effective_slot = if !is_split && slot == 10 {
                resolve_merged_bottom_slot(doc, layer)
            } else {
                slot
            };
            let (raw_label, act_opt) = resolve_slot_action_info(doc, layer, effective_slot);
            let mut label = if locale == mi_model::ResolvedLocale::En {
                act_opt
                    .map(|a| mi_model::i18n::localize_action(a, locale).name)
                    .unwrap_or_else(|| crate::i18n::tr(&raw_label, locale).to_string())
            } else {
                raw_label.clone()
            };
            let mut control_name_out = crate::i18n::tr(control_name, locale).to_string();
            let mut short_label = if locale == mi_model::ResolvedLocale::En {
                if let Some(act) = act_opt {
                    let pres = mi_model::i18n::localize_action(act, locale);
                    mi_model::i18n::cheat_short_for_binding(&pres.cheat_short, binding_id, locale)
                } else {
                    let fallback = if raw_label == "未绑定" {
                        "Empty"
                    } else {
                        crate::i18n::tr(&raw_label, locale)
                    };
                    mi_model::i18n::cheat_short_for_binding(fallback, binding_id, locale)
                }
            } else {
                format_popover_cheat_label(&raw_label)
            };
            let mut available = act_opt.is_some();

            if slot == 15 {
                if let Some(hold_act) = hold_action_opt {
                    control_name_out = crate::i18n::tr("旋钮短按 / 长按", locale).to_string();
                    let same_tap_and_hold =
                        act_opt.is_some_and(|a| a.id == hold_act.id && a.name == hold_act.name);
                    if locale == mi_model::ResolvedLocale::En {
                        let hold_en = mi_model::i18n::localize_action(hold_act, locale).name;
                        if same_tap_and_hold {
                            if hold_act.id == "agent-search" {
                                short_label = "Search".to_string();
                            }
                        } else {
                            short_label = if hold_act.id == "agent-search"
                                && act_opt.is_some_and(|a| a.id == "agent-model-picker-open")
                            {
                                "Model/Search".to_string()
                            } else if hold_act.id == "agent-model-picker-open"
                                && act_opt.is_some_and(|a| a.id == "agent-model-picker-confirm")
                            {
                                "OK / Models".to_string()
                            } else if act_opt.is_some() {
                                "Tap / Hold".to_string()
                            } else if hold_act.id == "agent-model-picker-open" {
                                "Hold Models".to_string()
                            } else if hold_act.id == "agent-search" {
                                "Search".to_string()
                            } else {
                                "Hold Action".to_string()
                            };
                            label = if act_opt.is_some() {
                                format!("{label} · Hold: {hold_en}")
                            } else {
                                format!("Hold: {hold_en}")
                            };
                        }
                    } else if !same_tap_and_hold {
                        short_label = if hold_act.id == "agent-search"
                            && act_opt.is_some_and(|a| a.id == "agent-model-picker-open")
                        {
                            "模型/搜索".to_string()
                        } else if hold_act.id == "agent-model-picker-open"
                            && act_opt.is_some_and(|a| a.id == "agent-model-picker-confirm")
                        {
                            "确认/模型页".to_string()
                        } else if act_opt.is_some() {
                            format!(
                                "{}/{}",
                                short_label.chars().take(2).collect::<String>(),
                                format_concise_keycap_caption(&hold_act.name)
                                    .chars()
                                    .take(2)
                                    .collect::<String>()
                            )
                        } else {
                            format!("长按{}", format_concise_keycap_caption(&hold_act.name))
                        };
                        label = if act_opt.is_some() {
                            format!("{label} · 长按{}", hold_act.name)
                        } else {
                            format!("长按{}", hold_act.name)
                        };
                    }
                    available = true;
                }
            } else if (16..=19).contains(&slot) {
                match joystick_mode {
                    Some(JoystickControlMode::Mouse) => {
                        control_name_out = crate::i18n::tr("摇杆（硬件鼠标）", locale).to_string();
                        if slot == 16 {
                            label = crate::i18n::tr("硬件鼠标指针", locale).to_string();
                            short_label = crate::i18n::tr("鼠标指针", locale).to_string();
                            available = true;
                        } else {
                            label = crate::i18n::tr("硬件鼠标指针", locale).to_string();
                            short_label = "—".to_string();
                            available = false;
                        }
                    }
                    Some(JoystickControlMode::Scroll) => {
                        control_name_out = crate::i18n::tr("摇杆（硬件滚轮）", locale).to_string();
                        if slot == 16 {
                            label = crate::i18n::tr("硬件滚轮", locale).to_string();
                            short_label = crate::i18n::tr("硬件滚轮", locale).to_string();
                            available = true;
                        } else {
                            label = crate::i18n::tr("硬件滚轮", locale).to_string();
                            short_label = "—".to_string();
                            available = false;
                        }
                    }
                    _ => {}
                }
            }

            key_cells.push(CheatSheetKeyCellProjection {
                binding_id: binding_id.to_string(),
                control_name: control_name_out,
                label,
                short_label,
                available,
            });
        }

        CheatSheetProjection {
            profile_name: self.active_profile_display_name(),
            routing_summary: self.routing_mode_summary_label(),
            joystick_mode: joystick_ui_mode.to_string(),
            target_agent_card: None,
            key_cells,
        }
    }

    pub(in crate::store) fn build_cheat_sheet_projection(&self) -> CheatSheetProjection {
        let locale = self.resolved_locale;
        let mut sheet = self.build_static_cheat_sheet_projection();
        sheet.target_agent_card = self.active_desktop_agent_adapter().map(|adapter| {
            let agent_name = self
                .active_canonical_agent()
                .map(|a| a.display_name_localized(locale).to_string())
                .unwrap_or_else(|| adapter.clone());
            let acks = &self.lighting.acknowledged_watermarks;
            let phase = self.derive_live_lighting_phase(acks);
            let (phase_label_zh, phase_symbol) = match phase {
                FourAppAgentPhase::Idle => ("空闲就绪", "checkmark.circle"),
                FourAppAgentPhase::Thinking => ("正在运行", "sparkles"),
                FourAppAgentPhase::AwaitingInput => ("等待确认", "exclamationmark.Bubble"),
                FourAppAgentPhase::Completed => ("已完成待查看", "circle.fill"),
                FourAppAgentPhase::Error => ("执行异常", "xmark.octagon.fill"),
                FourAppAgentPhase::BackgroundActive => ("后台运行中", "clock.arrow.circlepath"),
            };
            let is_recording = self.ptt_active;
            let voice_summary = if is_recording {
                crate::i18n::tr("语音输入中", locale).to_string()
            } else {
                crate::i18n::tr("按住说话已就绪", locale).to_string()
            };
            TargetAgentStatusCardProjection {
                agent_name,
                adapter,
                phase_label: crate::i18n::tr(phase_label_zh, locale).to_string(),
                phase_symbol: phase_symbol.to_string(),
                is_recording,
                voice_summary,
                confirm_mode: self.radial_state.confirm_mode(),
            }
        });
        sheet
    }
}
