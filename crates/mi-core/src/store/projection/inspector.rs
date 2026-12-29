use super::*;
impl ProjectionInputs<'_> {
    pub(in crate::store) fn build_inspector_projection(
        &mut self,
        can_edit_draft: bool,
        canvas: &CanvasProjection,
    ) -> InspectorProjection {
        let locale = self.resolved_locale;
        let loc_idx = usize::from(locale == mi_model::ResolvedLocale::En);
        let doc = &self.document_store.draft.document;
        let graph = &doc.editable.graph;
        let layer = self
            .selected_layer_id
            .as_ref()
            .and_then(|lid| graph.layers.get(lid));
        let layer_name = layer
            .map(|l| mi_model::i18n::localize_layer_name(&l.name, locale))
            .unwrap_or_else(|| crate::i18n::tr("默认层", locale).to_string());
        let is_protected = self.is_selected_layer_protected();

        if let Some(lock) = &canvas.protected_lock {
            return InspectorProjection {
                width_px: INSPECTOR_WIDTH,
                profile_id: self.selected_profile_id.clone(),
                profile_display_name: canvas.profile_display_name.clone(),
                layer_id: self.selected_layer_id.clone(),
                layer_name,
                is_protected_layer: true,
                can_edit_draft,
                body: InspectorBodyProjection::ProtectedLocked(lock.clone()),
            };
        }

        let slot = self.current_selected_slot();
        let is_encoder_hold = self.selected_surface == ControlSurfaceId::EncoderHold;
        let supports_task_role = !is_encoder_hold && (0..6u32).contains(&slot);
        let (bound_action_name, action_obj, bound_graph_action_id) = if is_encoder_hold {
            let (title, act) = resolve_encoder_hold_action_info_localized(doc, layer, locale);
            let graph_aid = layer
                .and_then(|l| l.control_settings.as_ref())
                .and_then(|s| s.encoder_hold_action_id.clone());
            (title, act, graph_aid)
        } else {
            let (title, act) = resolve_slot_action_info_localized(doc, layer, slot, locale);
            let graph_aid = resolve_slot_graph_action_id(layer, slot);
            (title, act, graph_aid)
        };
        let bound_action_id = action_obj
            .map(|a| a.id.clone())
            .or_else(|| bound_graph_action_id.clone());
        let localized_bound_act = action_obj.map(|a| mi_model::i18n::localize_action(a, locale));
        let bound_action_category = localized_bound_act
            .as_ref()
            .map(|a| a.category.clone())
            .unwrap_or_default();
        let bound_action_detail = localized_bound_act
            .as_ref()
            .map(|a| a.summary.clone())
            .unwrap_or_default();
        let bound_capability = action_obj.map(|a| {
            action_library::capability_localized(a, self.command_execution_enabled, locale)
        });

        let is_session_action = supports_task_role
            && action_obj.is_some_and(|a| is_slot_open_action_for_slot(a, slot as usize));

        let slot_role = if !supports_task_role {
            KeycapRole::ActionKey
        } else if let Some(role) = self.selected_slot_role_override(slot) {
            role
        } else if is_session_action {
            KeycapRole::TaskKey
        } else {
            KeycapRole::ActionKey
        };

        let is_apple_fn_bound = action_obj.is_some_and(|a| {
            a.id == "apple-fn-key"
                || (a.payload.get("type").and_then(|v| v.as_str()) == Some("shortcut")
                    && a.payload
                        .get("key")
                        .and_then(|v| v.as_str())
                        .is_some_and(|k| k.eq_ignore_ascii_case("fn"))
                    && a.payload
                        .get("modifiers")
                        .and_then(|v| v.as_array())
                        .is_some_and(Vec::is_empty))
        });

        let selected_keycap = self.selected_keycap(slot);
        static ALL_KEYCAP_ITEMS: std::sync::OnceLock<[Vec<KeycapCatalogItemProjection>; 2]> =
            std::sync::OnceLock::new();
        let filtered_keycaps: Vec<KeycapCatalogItemProjection> =
            if let Some(mut rows) = self.reusable_catalogs.keycaps.take() {
                for row in &mut rows {
                    row.is_selected = row.id == selected_keycap;
                }
                rows
            } else if self.keycap_search_query.trim().is_empty() {
                let build_for_loc = |loc: mi_model::ResolvedLocale| {
                    CodexKeycapId::ALL_34
                        .into_iter()
                        .map(|k| KeycapCatalogItemProjection {
                            id: k,
                            silk_code: k.silk_code().to_string(),
                            short_label: k.short_label().to_string(),
                            chinese_hint: k.hint_localized(loc).to_string(),
                            glyph_symbol: k.glyph_symbol().to_string(),
                            default_action_id: k.default_action_id().map(str::to_string),
                            is_selected: false,
                        })
                        .collect()
                };
                let mut rows = ALL_KEYCAP_ITEMS.get_or_init(|| {
                    [
                        build_for_loc(mi_model::ResolvedLocale::ZhHans),
                        build_for_loc(mi_model::ResolvedLocale::En),
                    ]
                })[loc_idx]
                    .clone();
                for row in &mut rows {
                    if row.id == selected_keycap {
                        row.is_selected = true;
                        break;
                    }
                }
                rows
            } else {
                CodexKeycapId::ALL_34
                    .into_iter()
                    .filter(|k| k.matches_query(self.keycap_search_query))
                    .map(|k| KeycapCatalogItemProjection {
                        id: k,
                        silk_code: k.silk_code().to_string(),
                        short_label: k.short_label().to_string(),
                        chinese_hint: k.hint_localized(locale).to_string(),
                        glyph_symbol: k.glyph_symbol().to_string(),
                        default_action_id: k.default_action_id().map(str::to_string),
                        is_selected: k == selected_keycap,
                    })
                    .collect()
            };

        static AVAILABLE_CATEGORIES: std::sync::OnceLock<[Vec<String>; 2]> =
            std::sync::OnceLock::new();
        let available_categories = self.reusable_catalogs.categories.take().unwrap_or_else(|| {
            let build_cats = |loc: mi_model::ResolvedLocale| {
                let all_catalog = mi_model::draft::actions();
                let mut categories = vec![mi_model::i18n::all_category_label(loc).to_string()];
                for act in &all_catalog {
                    let cat = mi_model::i18n::localize_category(&act.category, loc);
                    if !categories.contains(&cat) {
                        categories.push(cat);
                    }
                }
                categories
            };
            AVAILABLE_CATEGORIES.get_or_init(|| {
                [
                    build_cats(mi_model::ResolvedLocale::ZhHans),
                    build_cats(mi_model::ResolvedLocale::En),
                ]
            })[loc_idx]
                .clone()
        });

        static DEFAULT_ACTION_ROWS: std::sync::OnceLock<
            [(
                Vec<ActionLibraryRowProjection>,
                Vec<ActionLibraryRowProjection>,
            ); 2],
        > = std::sync::OnceLock::new();
        let filtered_actions: Vec<ActionLibraryRowProjection> = if let Some(mut rows) =
            self.reusable_catalogs.actions.take()
        {
            for row in &mut rows {
                row.is_currently_bound = bound_action_id.as_deref() == Some(row.action_id.as_str());
            }
            rows
        } else if self.action_search_query.trim().is_empty()
            && mi_model::i18n::is_all_category_filter(self.action_category_filter)
            && !self.favorites_only
            && self.favorite_action_ids.is_empty()
        {
            let build_pair = |loc: mi_model::ResolvedLocale| {
                let empty_favs = BTreeSet::new();
                let all_lbl = mi_model::i18n::all_category_label(loc);
                let build_for = |exec_enabled: bool| {
                    action_library::search_localized(
                        "",
                        all_lbl,
                        false,
                        &empty_favs,
                        exec_enabled,
                        loc,
                    )
                    .into_iter()
                    .map(|entry| ActionLibraryRowProjection {
                        action_id: entry.action.id,
                        name: entry.action.name,
                        category: entry.action.category,
                        detail: entry.action.detail,
                        target_summary: entry.capability.target,
                        execution_available: entry.capability.execution_available,
                        unavailable_reason: entry.capability.unavailable_reason,
                        is_favorite: false,
                        is_currently_bound: false,
                    })
                    .collect()
                };
                (build_for(true), build_for(false))
            };
            let (enabled_rows, disabled_rows) = &DEFAULT_ACTION_ROWS.get_or_init(|| {
                [
                    build_pair(mi_model::ResolvedLocale::ZhHans),
                    build_pair(mi_model::ResolvedLocale::En),
                ]
            })[loc_idx];
            let mut rows = if self.command_execution_enabled {
                enabled_rows.clone()
            } else {
                disabled_rows.clone()
            };
            if let Some(bound_id) = bound_action_id.as_deref() {
                for row in &mut rows {
                    if row.action_id == bound_id {
                        row.is_currently_bound = true;
                        break;
                    }
                }
            }
            rows
        } else {
            let entries = action_library::search_localized(
                self.action_search_query,
                self.action_category_filter,
                self.favorites_only,
                self.favorite_action_ids,
                self.command_execution_enabled,
                locale,
            );
            entries
                .into_iter()
                .map(|entry| {
                    let is_currently_bound =
                        bound_action_id.as_deref() == Some(entry.action.id.as_str());
                    ActionLibraryRowProjection {
                        action_id: entry.action.id,
                        name: entry.action.name,
                        category: entry.action.category,
                        detail: entry.action.detail,
                        target_summary: entry.capability.target,
                        execution_available: entry.capability.execution_available,
                        unavailable_reason: entry.capability.unavailable_reason,
                        is_favorite: entry.favorite,
                        is_currently_bound,
                    }
                })
                .collect()
        };

        let mut has_local_macro = false;
        let mut has_local_multi = false;
        for act in graph.actions.values() {
            match act.payload.get("type").and_then(|v| v.as_str()) {
                Some("local_macro") => has_local_macro = true,
                Some("local_multi") => has_local_multi = true,
                _ => {}
            }
            if has_local_macro && has_local_multi {
                break;
            }
        }

        let macros: Vec<MacroLibraryRowProjection> = if !has_local_macro {
            Vec::new()
        } else {
            self.document_store
                .draft
                .macros()
                .into_iter()
                .map(|m| {
                    let is_currently_bound = bound_graph_action_id.as_deref()
                        == Some(m.id.as_str())
                        || bound_action_id.as_deref() == Some(m.id.as_str());
                    let event_count = m
                        .action
                        .payload
                        .get("macro_sequence")
                        .and_then(|s| s.get("events"))
                        .and_then(|e| e.as_array())
                        .map(Vec::len)
                        .unwrap_or(0);
                    let reference_count = m.references.len();
                    let reference_summary = format_macro_references(&m.references, locale);
                    let step_or_branch_summary = if locale == mi_model::ResolvedLocale::En {
                        if event_count == 1 {
                            "1 step".to_string()
                        } else {
                            format!("{event_count} steps")
                        }
                    } else {
                        format!("{event_count} 步")
                    };
                    MacroLibraryRowProjection {
                        id: m.id,
                        name: mi_model::i18n::localize_action(&m.action, locale).name,
                        is_multi: false,
                        step_or_branch_summary,
                        reference_count,
                        reference_summary,
                        is_currently_bound,
                    }
                })
                .collect()
        };

        let multis: Vec<MacroLibraryRowProjection> = if !has_local_multi {
            Vec::new()
        } else {
            self.document_store
                .draft
                .multis()
                .into_iter()
                .map(|m| {
                    let is_currently_bound = bound_graph_action_id.as_deref()
                        == Some(m.id.as_str())
                        || bound_action_id.as_deref() == Some(m.id.as_str());
                    let reference_count = m.references.len();
                    let reference_summary = format_macro_references(&m.references, locale);
                    MacroLibraryRowProjection {
                        id: m.id,
                        name: mi_model::i18n::localize_action(&m.action, locale).name,
                        is_multi: true,
                        step_or_branch_summary: crate::i18n::tr("四分支 Multi", locale).to_string(),
                        reference_count,
                        reference_summary,
                        is_currently_bound,
                    }
                })
                .collect()
        };

        let can_add_lighting = self
            .selected_layer_id
            .as_ref()
            .is_some_and(|lid| !doc.is_protected_oai_layer(lid));
        let has_layer_lighting = self
            .selected_layer_id
            .as_ref()
            .is_some_and(|lid| doc.lighting(lid).is_ok());

        let surface_display_name = match self.selected_surface {
            ControlSurfaceId::Joystick => {
                if locale == mi_model::ResolvedLocale::En {
                    format!("Joystick · {}", self.selected_joystick_direction.label())
                } else {
                    format!("摇杆 · {}", self.selected_joystick_direction.label())
                }
            }
            ControlSurfaceId::EncoderHold => {
                crate::i18n::tr("旋钮长按 (ENC_HOLD)", locale).to_string()
            }
            other => {
                if locale == mi_model::ResolvedLocale::En {
                    format!("Key {}", other.binding_id())
                } else {
                    format!("按键 {}", other.binding_id())
                }
            }
        };

        let joystick_mode = layer
            .and_then(|l| l.control_settings.as_ref())
            .map_or(JoystickControlMode::Source, |s| {
                JoystickControlMode::from_model_str(&s.joystick_mode)
            });
        let joystick_mode_summary_zh = match joystick_mode {
            JoystickControlMode::LogicalSectors => {
                "宿主 CGEvent（逻辑扇区）：即时生效、仅限当前 Mac、不写 Flash；支持为上下左右 4 个摇杆方向分别绑定动作。"
            }
            JoystickControlMode::Mouse => {
                if self.v070_hardware_mouse_supported {
                    "硬件 MOUSE 指针：需经配置审阅并应用到 /fs/keymap.json 生效；写入后跨主机脱机生效，不占用宿主摇杆方向槽位。"
                } else {
                    "硬件 MOUSE 指针：需固件 0.7.0-rc.16+ 并应用到 /fs/keymap.json 才能生效（当前设备固件暂不支持，建议改用「宿主逻辑扇区」或先升级固件）。"
                }
            }
            JoystickControlMode::Scroll => {
                if self.v070_hardware_mouse_supported {
                    "硬件 SCROLL 滚轮：需经配置审阅并应用到 /fs/keymap.json 生效；写入后跨主机脱机平滑滚动，不占用宿主摇杆方向槽位。"
                } else {
                    "硬件 SCROLL 滚轮：需固件 0.7.0-rc.16+ 并应用到 /fs/keymap.json 才能生效（当前设备固件暂不支持，建议改用「宿主逻辑扇区」或先升级固件）。"
                }
            }
            JoystickControlMode::Source => {
                "保留来源模式：保留固件原始摇杆定义，宿主不覆盖扇区动作（Mac 运行时不触发逻辑槽位）。"
            }
        };
        let joystick_mode_summary = crate::i18n::tr(joystick_mode_summary_zh, locale).to_string();

        let mut shortcut_recorder = self.shortcut_recorder.clone();
        if locale == mi_model::ResolvedLocale::En {
            shortcut_recorder.preview_badge =
                crate::i18n::tr(&shortcut_recorder.preview_badge, locale).to_string();
            if let Some(err) = &mut shortcut_recorder.validation_error {
                *err = crate::i18n::tr(err, locale).to_string();
            }
        }

        let editable = EditableSlotInspectorProjection {
            selected_surface: self.selected_surface,
            selected_logical_slot: slot,
            selected_binding_id: self.selected_surface.binding_id().to_string(),
            surface_display_name,
            joystick_direction: (self.selected_surface == ControlSurfaceId::Joystick)
                .then_some(self.selected_joystick_direction),
            joystick_mode,
            joystick_mode_summary,
            v070_hardware_mouse_supported: self.v070_hardware_mouse_supported,
            bottom_row_layout: self.current_bottom_row_layout(),
            supports_task_role,
            slot_role,
            bound_action_id,
            bound_action_name,
            bound_action_category,
            bound_action_detail,
            bound_capability,
            is_apple_fn_bound,
            selected_keycap,
            keycap_search_query: self.keycap_search_query.clone(),
            filtered_keycaps,
            bind_keycap_default_action_on_select: self.bind_keycap_default_action_on_select,
            shortcut_recorder,
            action_search_query: self.action_search_query.clone(),
            action_category_filter: self.action_category_filter.clone(),
            available_categories,
            favorites_only: self.favorites_only,
            filtered_actions,
            macros,
            multis,
            open_drawers: self.open_drawers.clone(),
            can_add_lighting,
            has_layer_lighting,
            command_execution_enabled: self.command_execution_enabled,
        };

        InspectorProjection {
            width_px: INSPECTOR_WIDTH,
            profile_id: self.selected_profile_id.clone(),
            profile_display_name: canvas.profile_display_name.clone(),
            layer_id: self.selected_layer_id.clone(),
            layer_name,
            is_protected_layer: is_protected,
            can_edit_draft,
            body: InspectorBodyProjection::Editable(Box::new(editable)),
        }
    }
}
