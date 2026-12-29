mod six_layer;
pub(super) use six_layer::SixLayerCache;
mod bindings;
use super::*;
use crate::six_layer_runtime::InstallationStatus;
use crate::{format_concise_keycap_caption_localized, ActiveHudContent};
pub(super) use bindings::*;
use mi_model::apply::AppliedSixLayerPlan;

pub(super) struct SixLayerView {
    pub configuration_observed: bool,
    pub keyboard_grabbed: bool,
    pub first_event_verified: bool,
    pub armed: bool,
    pub observed_layer: u8,
    pub failure: Option<String>,
    pub effective_profile_id: Option<String>,
}

pub(super) struct ReusableInspectorCatalogs {
    pub keycaps: Option<Vec<KeycapCatalogItemProjection>>,
    pub categories: Option<Vec<String>>,
    pub actions: Option<Vec<ActionLibraryRowProjection>>,
}

pub(super) struct ProjectionInputs<'a> {
    pub six_layer_cache: &'a std::cell::RefCell<SixLayerCache>,
    pub observed_firmware: Option<String>,
    pub connected_firmware: Option<String>,
    pub accessibility_trusted: bool,
    pub reusable_catalogs: ReusableInspectorCatalogs,
    pub action_category_filter: &'a String,
    pub action_search_query: &'a String,
    pub active_modal: &'a Option<EditorModalProjection>,
    pub applications: &'a BTreeMap<String, bool>,
    pub available_usb_candidates: &'a [mi_transport::HidCandidate],
    pub banner_flash_count: usize,
    pub bind_keycap_default_action_on_select: bool,
    pub board_routing: BoardRouting,
    pub bottom_row_layout: BottomRowLayout,
    pub busy: bool,
    pub can_retry_host_cleanup: bool,
    pub command_execution_enabled: bool,
    pub competing_input_app_running: bool,
    pub connected_candidate: &'a Option<mi_transport::HidCandidate>,
    pub device_connected: bool,
    pub document_store: &'a DocumentStore,
    pub favorite_action_ids: &'a BTreeSet<String>,
    pub favorites_only: bool,
    pub hardware_rpc_verified: bool,
    pub host_caution: &'a Option<HostActionCaution>,
    pub isolated: bool,
    pub keycap_overrides: &'a BTreeMap<(String, u32), CodexKeycapId>,
    pub keycap_search_query: &'a String,
    pub last_cursor_position: ScreenPoint,
    pub last_exported_diagnostics_path: &'a Option<String>,
    pub last_exported_preset: &'a Option<String>,
    pub last_switch_duration: Duration,
    pub lighting: crate::lighting_arbiter::LightingView<'a>,
    pub navigation_history: &'a NavigationHistory,
    pub open_drawers: &'a Vec<InspectorDrawer>,
    pub overlay_controller: &'a OverlayController,
    pub pending_preset_export_scope: Option<PresetExportScope>,
    pub pending_preset_import: &'a Option<PendingPresetImportPreview>,
    pub pinned_favorites: &'a PinnedFavoritesGrid,
    pub preferred_device_serial: Option<String>,
    pub preset_transfer_error: &'a Option<String>,
    pub ptt_active: bool,
    pub radial_readiness: &'a RadialInputReadiness,
    pub radial_slot_configs: &'a [RadialSlotConfig; RADIAL_SECTOR_COUNT],
    pub radial_state: &'a RadialMenuState,
    pub resolved_locale: mi_model::ResolvedLocale,
    pub screen_geometry: &'a ScreenGeometry,
    pub selected_binding_slot: Option<u32>,
    pub selected_joystick_direction: JoystickDirection8,
    pub selected_layer_id: &'a Option<String>,
    pub selected_profile_id: &'a Option<String>,
    pub selected_surface: ControlSurfaceId,
    pub shortcut_recorder: &'a ShortcutRecorderState,
    pub show_keycap_icons: bool,
    pub show_keycap_labels: bool,
    pub show_other_profiles: bool,
    pub silent_at_login: bool,
    pub six_layer_busy: bool,
    pub six_layer_running_present: bool,
    pub six_layer_state: &'a crate::six_layer_runtime::SavedSixLayerState,
    pub six_layer_user_pinned: bool,
    pub six_layer_view: &'a Option<SixLayerView>,
    pub slot_role_overrides: &'a BTreeMap<(String, String, u32), KeycapRole>,
    pub slot_table: &'a FourAppSlotTable,
    pub status_menu_open: bool,
    pub status_message: &'a String,
    pub ui_language: mi_model::UiLanguagePreference,
    pub unified_profile_mode: bool,
    pub side_button_behavior: &'a str,
    pub quick_switch_profile_ids: Vec<String>,
    pub scroll_channel_available: bool,
    pub v070_layer_sync_in_flight: bool,
    pub v070_auto_layer_sync_enabled: bool,
    pub v070_hardware_mouse_supported: bool,
    pub v070_projection: &'a crate::v070_hardware::V070HardwareProjection,
    pub v070_session_sa_rgb_sync_enabled: bool,
    pub include_editor_slices: bool,
}

impl ProjectionInputs<'_> {
    fn build_candidate_devices_projection(&self) -> Vec<CandidateDevice> {
        let mut list: Vec<mi_transport::HidCandidate> = self.available_usb_candidates.to_vec();
        if let Some(connected) = self.connected_candidate {
            if !list.iter().any(|c| c.path == connected.path) {
                list.push(connected.clone());
            }
        }
        list.sort_by(|a, b| {
            (
                a.serial_number.is_none(),
                a.serial_number.as_deref().unwrap_or(""),
                a.path.as_str(),
            )
                .cmp(&(
                    b.serial_number.is_none(),
                    b.serial_number.as_deref().unwrap_or(""),
                    b.path.as_str(),
                ))
        });
        let preferred = self
            .preferred_device_serial
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        list.into_iter()
            .map(|c| {
                let serial = c
                    .serial_number
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let is_connected = self.device_connected
                    && self
                        .connected_candidate
                        .as_ref()
                        .is_some_and(|cur| cur.path == c.path);
                let is_preferred = preferred.is_some() && serial.as_deref() == preferred;
                let suffix = serial
                    .as_deref()
                    .map(|s| format!("#{s}"))
                    .unwrap_or_else(|| {
                        c.path
                            .strip_prefix("DevSrvsID:")
                            .map(|id| format!("#{id}"))
                            .unwrap_or_else(|| c.path.clone())
                    });
                let display_label = format!("{} ({})", c.product, suffix);
                CandidateDevice::new(
                    c.path,
                    c.product,
                    serial,
                    display_label,
                    is_connected,
                    is_preferred,
                )
            })
            .collect()
    }
    pub(super) fn effective_unified_inbox(&self) -> bool {
        self.unified_profile_mode && self.document_store.unified_inbox_mode()
    }

    pub(super) fn active_canonical_agent(&self) -> Option<CanonicalAgent> {
        if self.effective_unified_inbox() {
            if let Some(bound) = self.slot_table.intent_bound_agent() {
                return Some(bound);
            }
        }
        let pid = self.resolved_active_profile_id()?;
        let profile = self
            .document_store
            .host_store()
            .draft
            .document
            .editable
            .graph
            .profiles
            .get(&pid)?;
        CanonicalAgent::from_profile_name(&profile.name)
    }

    pub(super) fn active_desktop_agent_adapter(&self) -> Option<String> {
        let agent = self.active_canonical_agent()?;
        match agent {
            CanonicalAgent::Antigravity => Some("antigravity".to_string()),
            CanonicalAgent::Codex => Some("codex".to_string()),
            CanonicalAgent::DeepseekHarness => Some("dsh-desktop".to_string()),
            CanonicalAgent::Rex => Some("rex".to_string()),
            CanonicalAgent::Cursor => Some("cursor".into()),
            CanonicalAgent::OtherApps => None,
        }
    }

    pub(super) fn active_profile_display_name(&self) -> String {
        self.active_profile_display_name_for(self.resolved_locale)
    }

    fn active_profile_display_name_for(&self, locale: mi_model::ResolvedLocale) -> String {
        let Some(pid) = self.resolved_active_profile_id() else {
            return crate::i18n::tr("未选择方案", locale).to_string();
        };
        let Some(profile) = self
            .document_store
            .host_store()
            .draft
            .document
            .editable
            .graph
            .profiles
            .get(&pid)
        else {
            return crate::i18n::tr("未选择方案", locale).to_string();
        };
        CanonicalAgent::from_profile_name(&profile.name)
            .map(|a| a.display_name_localized(locale).to_string())
            .unwrap_or_else(|| mi_model::i18n::localize_profile_name(&profile.name, locale))
    }

    pub(super) fn build_board_layers_projection(&self) -> BoardLayersProjection {
        let locale = self.resolved_locale;
        let doc = &self.document_store.host_store().draft.document;
        let plan = self
            .document_store
            .board_layer_plan()
            .cloned()
            .unwrap_or_default();
        let preview = self.document_store.board_preview_selection();
        let mut result = BoardLayersProjection::default();
        if locale == mi_model::ResolvedLocale::En {
            result.observed_status = crate::i18n::tr(&result.observed_status, locale).to_string();
            result.apply_block_reason =
                crate::i18n::tr(&result.apply_block_reason, locale).to_string();
        }
        result.layers = std::array::from_fn(|i| {
            let layer = BoardLayer::ALL[i];
            let route = plan.route(layer);
            let id = route.profile_id();
            let profile = id.and_then(|id| doc.editable.graph.profiles.get(id));
            let issue = match route {
                BoardLayerRoute::Unassigned => None,
                _ if profile.is_none() => {
                    Some(crate::i18n::tr("方案不存在，原引用已保留", locale).to_string())
                }
                _ if id.and_then(|id| self.route_for_profile(id).ok()).as_ref() != Some(route) => {
                    Some(
                        crate::i18n::tr("方案归属与保存的意图不一致，不能执行", locale).to_string(),
                    )
                }
                BoardLayerRoute::Native { .. } => Some(
                    crate::i18n::tr("未接管时保留原厂按键；接管后按当前方案执行", locale)
                        .to_string(),
                ),
                _ => None,
            };
            BoardLayerProjection {
                layer: layer.number(),
                leds: layer.leds(),
                profile_id: id.map(str::to_owned),
                display_name: profile
                    .map(|p| mi_model::i18n::localize_profile_name(&p.name, locale))
                    .unwrap_or_else(|| {
                        if id.is_some() {
                            crate::i18n::tr("缺失的方案", locale).to_string()
                        } else {
                            crate::i18n::tr("未分配", locale).to_string()
                        }
                    }),
                owner: match route {
                    BoardLayerRoute::Unassigned => "Unassigned",
                    BoardLayerRoute::HostProfile { .. } => "MicroInput",
                    BoardLayerRoute::Native {
                        owner: NativeLayerOwner::Codex,
                        ..
                    } => "Codex",
                    BoardLayerRoute::Native {
                        owner: NativeLayerOwner::Retired,
                        ..
                    } => "Unavailable",
                }
                .into(),
                is_preview_selected: preview == BoardPreviewSelection::Layer(layer),
                assignment_issue: issue,
            }
        });
        result.profile_choices = doc
            .editable
            .graph
            .profile_order
            .iter()
            .filter_map(|id| {
                self.route_for_profile(id).ok()?;
                let raw_name = &doc.editable.graph.profiles.get(id)?.name;
                Some(BoardProfileChoice {
                    profile_id: id.clone(),
                    display_name: mi_model::i18n::localize_profile_name(raw_name, locale),
                })
            })
            .collect();
        result.usb_startup_profile_id = self
            .document_store
            .usb_startup_profile_id()
            .map(str::to_owned);
        result.usb_startup_display_name = result
            .usb_startup_profile_id
            .as_ref()
            .map(|id| {
                doc.editable
                    .graph
                    .profiles
                    .get(id)
                    .map(|p| mi_model::i18n::localize_profile_name(&p.name, locale))
                    .unwrap_or_else(|| {
                        crate::i18n::tr("缺失的方案（原引用保留）", locale).to_string()
                    })
            })
            .unwrap_or_else(|| crate::i18n::tr("未分配", locale).to_string());
        result.usb_preview_selected = preview == BoardPreviewSelection::UsbStartup;
        if let BoardRouting::Managed { layer } = self.board_routing {
            if self.device_connected && self.hardware_rpc_verified {
                result.observed_layer = Some(layer);
                result.observed_profile_kind = Some("legacy_three".into());
                result.observed_status = if locale == mi_model::ResolvedLocale::En {
                    format!("Verified legacy 3-layer, Layer {layer}")
                } else {
                    format!("已确认旧三层，第 {layer} 层")
                };
                if self.legacy_host_profile_id(layer).is_none() {
                    result.observed_status.push_str(crate::i18n::tr(
                        " · 绑定缺失或属于原生应用，按键已暂停",
                        locale,
                    ));
                }
            }
        }
        self.project_six_layer_runtime(&mut result);
        result
    }

    fn selected_slot_role_override(&self, slot: u32) -> Option<KeycapRole> {
        if self.slot_role_overrides.is_empty() {
            return None;
        }
        let pid = self.selected_profile_id.as_ref()?;
        let lid = self.selected_layer_id.as_ref()?;
        self.slot_role_overrides
            .get(&(pid.clone(), lid.clone(), slot))
            .copied()
    }

    pub(super) fn build_radial_projection(&self) -> RadialOverlayProjection {
        let locale = self.resolved_locale;
        let mut visible_session = self.radial_state.session().cloned();
        if locale == mi_model::ResolvedLocale::En {
            if let Some(session) = &mut visible_session {
                session.route.profile_name =
                    mi_model::i18n::localize_profile_name(&session.route.profile_name, locale);
                for slot in &mut session.slots {
                    slot.label = crate::i18n::tr(&slot.label, locale).to_string();
                    if let Some(reason) = &mut slot.unavailable_reason {
                        *reason = crate::i18n::tr(reason, locale).to_string();
                    }
                }
            }
        }
        let panel_spec = visible_session.as_ref().map(|session| {
            PassivePanelFrameSpec::for_radial_frame_localized(session.anchor_frame, locale)
        });
        RadialOverlayProjection {
            enabled: self.radial_state.enabled(),
            readiness: *self.radial_readiness,
            confirm_mode: self.radial_state.confirm_mode(),
            visible_session,
            panel_spec,
        }
    }

    pub(super) fn build_session_strip_projection(
        &self,
        can_edit_draft: bool,
    ) -> SessionStripProjection {
        let locale = self.resolved_locale;
        let doc = &self.document_store.draft.document;
        let graph = &doc.editable.graph;
        let layer = self
            .selected_layer_id
            .as_ref()
            .and_then(|lid| graph.layers.get(lid));
        let is_selected_protected = self.is_selected_layer_protected();
        let is_lighting_protected = self.is_active_lighting_protected();
        let effective_unified_inbox = self.effective_unified_inbox();
        let acks = &self.lighting.acknowledged_watermarks;

        let mut completed_blue_dot_pills = Vec::new();
        let mut working_pills = Vec::new();
        let mut attention_pills = Vec::new();

        for cand in self.slot_table.candidates() {
            let eff_kind = cand.effective_kind(acks);
            if eff_kind == FourAppSessionKind::Idle {
                continue;
            }
            let agent = agent_for_place(&cand.place);
            let pill = SessionCapsulePillProjection {
                place: cand.place.clone(),
                agent,
                agent_monogram: agent.badge_monogram_localized(locale).to_string(),
                title: crate::i18n::localize_session_title(&cand.title, locale),
                kind: eff_kind,
                badge_text: eff_kind.badge_prefix().to_string(),
                color_hex: eff_kind.capsule_hex().to_string(),
                watermark: cand.watermark.clone(),
            };
            match eff_kind {
                FourAppSessionKind::NeedsAttention | FourAppSessionKind::Error => {
                    attention_pills.push(pill);
                }
                FourAppSessionKind::BlueDotCompleted => {
                    completed_blue_dot_pills.push(pill);
                }
                FourAppSessionKind::Working => {
                    working_pills.push(pill);
                }
                FourAppSessionKind::Idle => {}
            }
        }

        let attention_count = attention_pills.len();
        let unread_completed_count = completed_blue_dot_pills.len();
        let working_count = working_pills.len();

        let indexed_controls = index_layer_controls(layer);
        let top_six_bound_as_session_keys = effective_unified_inbox
            || (0..6u32).all(|slot| {
                resolve_indexed_slot(doc, &indexed_controls, slot)
                    .1
                    .is_some_and(|a| is_slot_open_action_for_slot(a, slot as usize))
            });

        let binding_ids = ["AG00", "AG01", "AG02", "AG03", "AG04", "AG05"];

        let slots: [SessionSlotCardProjection; SLOT_COUNT] = std::array::from_fn(|idx| {
            let slot = &self.slot_table.slot_table().slots()[idx];
            let cand = slot
                .place
                .as_ref()
                .and_then(|p| self.slot_table.find_candidate(p));
            let kind = cand
                .map(|c| c.effective_kind(acks))
                .unwrap_or(FourAppSessionKind::Idle);
            let agent = slot.place.as_ref().map(agent_for_place);
            let agent_monogram = agent
                .map(|a| a.badge_monogram_localized(locale).to_string())
                .unwrap_or_default();
            let agent_badge = agent
                .map(crate::agent_inbox_bus::agent_badge)
                .unwrap_or_default()
                .to_string();
            let is_unread_blue_dot = cand.is_some_and(|c| c.is_unread_blue_dot(acks));
            let is_working_animated = kind == FourAppSessionKind::Working;
            let is_bound_to_top_key = effective_unified_inbox
                || resolve_indexed_slot(doc, &indexed_controls, idx as u32)
                    .1
                    .is_some_and(|a| is_slot_open_action_for_slot(a, idx));
            let led_color_hex = if is_lighting_protected || !self.lighting.settings.lighting_enabled
            {
                "#000000".to_string()
            } else {
                self.lighting
                    .full_keypad_feedback
                    .iter()
                    .find(|item| item.binding_id == binding_ids[idx])
                    .map(|item| item.color.clone())
                    .unwrap_or_else(|| "#222222".to_string())
            };
            let subtitle_zh = match kind {
                FourAppSessionKind::NeedsAttention => "待处理审批/输入",
                FourAppSessionKind::BlueDotCompleted => "● 已完成待查看",
                FourAppSessionKind::Working => ":: 正在运行",
                FourAppSessionKind::Error => "执行异常",
                FourAppSessionKind::Idle => "空闲已读",
            };
            let subtitle = crate::i18n::tr(subtitle_zh, locale).to_string();
            let title = crate::i18n::localize_session_title(&slot.title, locale);
            let status_detail = cand
                .and_then(|c| c.effective_status_detail(acks))
                .map(|detail| crate::i18n::localize_session_status_detail(&detail, locale));

            SessionSlotCardProjection {
                slot_index: idx,
                key_binding_id: binding_ids[idx].to_string(),
                mode: slot.mode,
                status: slot.status,
                kind,
                agent,
                agent_monogram,
                agent_badge,
                title,
                subtitle,
                place: slot.place.clone(),
                watermark: cand.map(|c| c.watermark.clone()).unwrap_or_default(),
                is_unread_blue_dot,
                is_working_animated,
                is_bound_to_top_key,
                led_color_hex,
                status_detail,
            }
        });

        let settings = self.lighting.settings;
        let lighting_popover = SimpleLightingPopoverProjection {
            is_open: settings.is_open,
            lighting_enabled: settings.lighting_enabled,
            auto_session_color: settings.session_lighting_linked,
            only_glow_on_attention_or_completed: settings.only_glow_on_attention_or_completed,
            glow_on_working: settings.glow_on_working_sessions,
            ambient_color: settings.ambient_color,
            working_color: settings.working_color,
            brightness: settings.brightness(),
            auto_off_timeout: settings.auto_off_timeout,
            manual_preview_phase: settings.manual_preview_phase,
            suspended_by_protected_layer: is_lighting_protected,
        };

        let intent_bound_agent = if effective_unified_inbox {
            self.slot_table
                .intent_bound_agent()
                .and_then(crate::agent_inbox_bus::canonical_agent_slug)
                .map(str::to_owned)
        } else {
            None
        };
        let inbox_urgent_count = if effective_unified_inbox {
            crate::agent_inbox_bus::AgentInboxBus::count_urgent(self.slot_table.candidates(), acks)
        } else {
            0
        };

        SessionStripProjection {
            slots,
            completed_blue_dot_pills,
            working_pills,
            attention_pills,
            attention_count,
            unread_completed_count,
            working_count,
            top_six_bound_as_session_keys,
            can_mutate_layout: can_edit_draft && !is_selected_protected,
            lighting_popover,
            unified_inbox_mode: effective_unified_inbox,
            intent_bound_agent,
            inbox_urgent_count,
        }
    }

    fn localized_host_caution_notice(&self) -> Option<String> {
        let locale = self.resolved_locale;
        if let Some(caution) = self.host_caution {
            let localized =
                crate::i18n::localize_managed_error_detail(&caution.detail_code, locale);
            if !localized.trim().is_empty() {
                return Some(localized);
            }
        }
        if self.can_retry_host_cleanup {
            return Some(crate::i18n::tr("宿主动作清理未确认，输入已暂停", locale).to_string());
        }
        self.unassigned_hardware_layer_caution_notice()
    }

    fn unassigned_hardware_layer_caution_notice(&self) -> Option<String> {
        if !self.document_store.host_execution_enabled() {
            return None;
        }
        if self.v070_layer_sync_in_flight {
            return None;
        }
        if self
            .six_layer_view
            .as_ref()
            .is_some_and(|view| view.failure.is_some())
        {
            return None;
        }
        let observed_layer = self
            .v070_projection
            .active_layer
            .filter(|_| self.v070_projection.supported)
            .or_else(|| self.six_layer_view.as_ref().map(|view| view.observed_layer))?;
        let board_layer = BoardLayer::try_from(observed_layer).ok()?;
        let plan = self.document_store.board_layer_plan()?;
        if plan.route(board_layer) != &BoardLayerRoute::Unassigned {
            return None;
        }
        let assigned_range = format_assigned_slot_range(plan);
        let auto_sync = self.unified_profile_mode || self.v070_auto_layer_sync_enabled;
        let notice = match (self.resolved_locale, auto_sync) {
            (mi_model::ResolvedLocale::En, false) => format!(
                "Keypad is on unassigned Slot {observed_layer} (no key output); switch to Slots {assigned_range} or enable Sync Keypad Slot on Switch"
            ),
            (mi_model::ResolvedLocale::En, true) => format!(
                "Keypad is on unassigned Slot {observed_layer} (no key output); switch back to Slots {assigned_range}"
            ),
            (mi_model::ResolvedLocale::ZhHans, false) => format!(
                "小键盘当前位于未分配档位 {observed_layer}（无按键输出），请切回档位 {assigned_range} 或开启「同步切换小键盘档位」"
            ),
            (mi_model::ResolvedLocale::ZhHans, true) => format!(
                "小键盘当前位于未分配档位 {observed_layer}（无按键输出），请切回档位 {assigned_range}"
            ),
        };
        Some(notice)
    }

    pub(super) fn build_status_menu_projection(
        &self,
        can_edit_draft: bool,
        power_status: Option<PowerStatusBadgeProjection>,
        candidate_devices: Vec<CandidateDevice>,
        host_caution_notice: Option<String>,
    ) -> StatusMenuProjection {
        let locale = self.resolved_locale;
        let profiles = &self
            .document_store
            .host_store()
            .draft
            .document
            .editable
            .graph
            .profiles;
        let active_pid = self.resolved_active_profile_id();
        let favorites_2x2: [FavoriteSlotCardProjection; FAVORITE_SLOT_COUNT] =
            std::array::from_fn(|idx| {
                let slot = FavoriteSlotIndex::ALL[idx];
                let pid_opt = self.pinned_favorites.slots[idx].clone();
                let title = pid_opt
                    .as_ref()
                    .and_then(|pid| profiles.get(pid))
                    .map(|p| {
                        CanonicalAgent::from_profile_name(&p.name)
                            .map(|a| a.display_name_localized(locale).to_string())
                            .unwrap_or_else(|| {
                                mi_model::i18n::localize_profile_name(&p.name, locale)
                            })
                    })
                    .unwrap_or_else(|| crate::i18n::tr("未绑定", locale).to_string());
                let is_active = pid_opt.is_some() && pid_opt == active_pid;
                FavoriteSlotCardProjection {
                    slot,
                    profile_id: pid_opt,
                    title,
                    is_active,
                }
            });

        let is_protected = self.is_selected_layer_protected();
        let cheat_sheet_preview = active_pid
            .as_ref()
            .map(|_| self.build_static_cheat_sheet_projection());
        let locked_profile_id = self.document_store.locked_profile_id();
        let is_profile_locked = locked_profile_id.is_some();
        let competing_host_notice = self.competing_input_app_running.then(|| {
            let zh = if self.unified_profile_mode {
                "检测到原版 Input 正在后台运行，已由单方案模式隔离干扰"
            } else if is_profile_locked {
                "检测到原版 Input 正在后台运行，已由方案锁定隔离干扰"
            } else {
                "检测到原版 Input 正在后台抢占层切换，建议开启「锁定当前方案」"
            };
            crate::i18n::tr(zh, locale).to_string()
        });
        StatusMenuProjection {
            icon: StatusItemIconSpec::canonical_localized(locale),
            active_profile_id: active_pid,
            active_profile_name: self.active_profile_display_name(),
            routing_mode_summary: self.routing_mode_summary_label(),
            unified_profile_mode: self.unified_profile_mode,
            favorites_2x2,
            host_execution_enabled: self.document_store.host_execution_enabled(),
            is_profile_locked,
            locked_profile_id,
            accessibility_trusted: self.accessibility_trusted,
            competing_host_notice,
            host_caution_notice,
            can_retry_host_cleanup: self.can_retry_host_cleanup,
            radial_menu_enabled: self.radial_state.enabled(),
            radial_confirm_mode: self.radial_state.confirm_mode(),
            lighting_enabled: self.lighting.settings.lighting_enabled,
            cheat_sheet_preview,
            cheat_sheet_visible: self.overlay_controller.is_cheat_sheet_visible(),
            can_export_profile: can_edit_draft && self.selected_profile_id.is_some(),
            can_export_layer: can_edit_draft && !is_protected && self.selected_layer_id.is_some(),
            pending_import: self.pending_preset_import.clone(),
            pending_export_scope: self.pending_preset_export_scope,
            preset_error: self.preset_transfer_error.clone(),
            power_status,
            candidate_devices,
            preferred_device_serial: self.preferred_device_serial.clone(),
        }
    }

    pub(super) fn compute_sidebar_rows(&self) -> Vec<SidebarProfileRow> {
        let locale = self.resolved_locale;
        let doc = &self.document_store.draft.document;
        let graph = &doc.editable.graph;
        let active_host_id = self.document_store.host_active_profile_id();
        let selected_id = self.selected_profile_id.as_deref();

        let mut canonical_rows: Vec<(CanonicalAgent, SidebarProfileRow)> = Vec::with_capacity(8);
        let mut custom_rows: Vec<SidebarProfileRow> = Vec::new();

        for pid in &graph.profile_order {
            let Some(profile) = graph.profiles.get(pid) else {
                continue;
            };
            let is_protected_oai = profile
                .layer_order
                .first()
                .is_some_and(|lid| doc.is_protected_oai_layer(lid));
            let canonical_agent = CanonicalAgent::from_profile_name(&profile.name);
            if canonical_agent.is_none() && !self.show_other_profiles {
                continue;
            }
            let display_name = canonical_agent
                .map(|a| a.display_name_localized(locale).to_string())
                .unwrap_or_else(|| mi_model::i18n::localize_profile_name(&profile.name, locale));
            let badge_monogram = canonical_agent
                .map(|a| a.badge_monogram_localized(locale).to_string())
                .unwrap_or_else(|| custom_monogram_localized(&profile.name, locale));
            let app_installed = canonical_agent
                .map(|a| {
                    self.applications
                        .get(a.bundle_id())
                        .copied()
                        .unwrap_or(false)
                })
                .unwrap_or(true);
            let is_manual_fallback =
                canonical_agent.is_some_and(CanonicalAgent::is_manual_fallback);

            let row = SidebarProfileRow {
                profile_id: pid.clone(),
                raw_name: profile.name.clone(),
                display_name,
                badge_monogram,
                canonical_agent,
                is_selected: selected_id == Some(pid.as_str()),
                is_active_host: active_host_id.as_deref() == Some(pid.as_str()),
                is_protected_oai,
                app_installed,
                is_manual_fallback,
            };

            if let Some(agent) = canonical_agent {
                if let Some((_, existing)) = canonical_rows
                    .iter_mut()
                    .find(|(existing, _)| *existing == agent)
                {
                    if profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME {
                        let mut original = std::mem::replace(existing, row);
                        original.display_name = crate::i18n::tr("Codex · 原生", locale).to_string();
                        if self.show_other_profiles {
                            custom_rows.push(original);
                        }
                    } else if self.show_other_profiles {
                        custom_rows.push(row);
                    }
                } else {
                    canonical_rows.push((agent, row));
                }
            } else {
                custom_rows.push(row);
            }
        }

        canonical_rows.sort_by_key(|(agent, _)| agent.rank());
        let mut rows: Vec<SidebarProfileRow> =
            canonical_rows.into_iter().map(|(_, row)| row).collect();
        rows.extend(custom_rows);
        rows
    }

    pub(super) fn current_bottom_row_layout(&self) -> BottomRowLayout {
        self.bottom_row_layout
    }

    pub(super) fn current_selected_slot(&self) -> u32 {
        self.selected_binding_slot
            .unwrap_or_else(|| self.selected_surface.primary_logical_slot())
    }

    pub(super) fn derive_live_lighting_phase(
        &self,
        acks: &BTreeMap<String, String>,
    ) -> FourAppAgentPhase {
        let mut has_completed = false;
        let mut has_working = false;
        let mut has_error = false;
        let mut newest_completed_ms = 0u64;
        let mut newest_working_ms = 0u64;
        for cand in self.slot_table.candidates() {
            match cand.effective_kind(acks) {
                FourAppSessionKind::NeedsAttention => return FourAppAgentPhase::AwaitingInput,
                FourAppSessionKind::Error => has_error = true,
                FourAppSessionKind::BlueDotCompleted => {
                    has_completed = true;
                    newest_completed_ms = newest_completed_ms.max(cand.last_modified_ms);
                }
                FourAppSessionKind::Working => {
                    has_working = true;
                    newest_working_ms = newest_working_ms.max(cand.last_modified_ms);
                }
                FourAppSessionKind::Idle => {}
            }
        }
        if has_error {
            FourAppAgentPhase::Error
        } else if has_completed && (!has_working || newest_completed_ms >= newest_working_ms) {
            FourAppAgentPhase::Completed
        } else if has_working {
            FourAppAgentPhase::Thinking
        } else if has_completed {
            FourAppAgentPhase::Completed
        } else {
            FourAppAgentPhase::Idle
        }
    }

    pub(super) fn is_protected_oai_profile(&self, profile_id: &str) -> bool {
        let doc = &self.document_store.draft.document;
        doc.editable
            .graph
            .profiles
            .get(profile_id)
            .is_some_and(|p| {
                p.layer_order
                    .iter()
                    .any(|lid| doc.is_protected_oai_layer(lid))
            })
    }

    pub(super) fn is_selected_layer_protected(&self) -> bool {
        let doc = &self.document_store.draft.document;
        if let Some(lid) = &self.selected_layer_id {
            return doc.is_protected_oai_layer(lid);
        }
        self.selected_profile_id
            .as_deref()
            .is_some_and(|pid| self.is_protected_oai_profile(pid))
    }

    pub(super) fn is_active_lighting_protected(&self) -> bool {
        if self.six_layer_state.installation.is_some() || self.six_layer_running_present {
            return false;
        }
        let Some(active_pid) = self.resolved_active_profile_id() else {
            return false;
        };
        let doc = &self.document_store.draft.document;
        let Some(profile) = doc.editable.graph.profiles.get(&active_pid) else {
            return false;
        };
        if self.selected_profile_id.as_deref() == Some(active_pid.as_str()) {
            if let Some(lid) = &self.selected_layer_id {
                if profile.layer_order.iter().any(|id| id == lid) {
                    return doc.is_protected_oai_layer(lid);
                }
            }
        }
        profile
            .layer_order
            .first()
            .is_some_and(|lid| doc.is_protected_oai_layer(lid))
    }

    pub(super) fn legacy_host_profile_id(&self, layer: u8) -> Option<String> {
        let index = layer.checked_sub(1)? as usize;
        let id = self
            .document_store
            .legacy_three_bindings()?
            .0
            .get(index)?
            .as_ref()?;
        let doc = &self.document_store.host_store().draft.document;
        let profile = doc.editable.graph.profiles.get(id)?;
        if profile
            .layer_order
            .iter()
            .any(|lid| doc.is_protected_oai_layer(lid))
        {
            return None;
        }
        Some(id.clone())
    }

    pub(super) fn project(mut self) -> WorkbenchProjection {
        let locale = self.resolved_locale;
        let include_editor_slices = self.include_editor_slices;
        let active_host_id = self.document_store.host_active_profile_id();
        let is_protected_active = active_host_id
            .as_deref()
            .or(self.selected_profile_id.as_deref())
            .is_some_and(|pid| self.is_protected_oai_profile(pid));

        let locked_profile_id = self.document_store.locked_profile_id();
        let is_profile_locked = locked_profile_id.is_some();
        let host_execution_enabled = self.document_store.host_execution_enabled();
        let untrusted_exec = !self.accessibility_trusted && host_execution_enabled;
        let can_retry_host_cleanup = self.can_retry_host_cleanup;
        let host_caution_notice = self.localized_host_caution_notice();

        let ownership_banner = if untrusted_exec {
            OwnershipBannerState::Caution {
                reason: crate::i18n::tr(
                    "缺少 macOS 辅助功能权限，按键动作已被系统拦截，请打开辅助功能设置授权",
                    locale,
                )
                .to_string(),
            }
        } else if can_retry_host_cleanup {
            OwnershipBannerState::Caution {
                reason: host_caution_notice.clone().unwrap_or_else(|| {
                    crate::i18n::tr("宿主动作清理未确认，输入已暂停", locale).to_string()
                }),
            }
        } else if self.six_layer_state.installation.is_some() || self.six_layer_view.is_some() {
            if let Some(reason) = self
                .six_layer_view
                .as_ref()
                .and_then(|running| running.failure.clone())
            {
                OwnershipBannerState::Caution {
                    reason: crate::i18n::tr(&reason, locale).to_string(),
                }
            } else if self.device_connected {
                OwnershipBannerState::Ready {
                    summary: crate::i18n::tr("小键盘档位输入已连接", locale).to_string(),
                }
            } else {
                OwnershipBannerState::Caution {
                    reason: crate::i18n::tr("小键盘档位输入尚未连接", locale).to_string(),
                }
            }
        } else if is_protected_active {
            OwnershipBannerState::NativeHeld {
                summary: crate::i18n::tr("原生受保护方案", locale).to_string(),
            }
        } else {
            OwnershipBannerState::Ready {
                summary: crate::i18n::tr("就绪", locale).to_string(),
            }
        };
        let editing_device = self.document_store.editing_device();
        let can_edit_draft =
            !self.document_store.draft.read_only && self.document_store.draft.loaded_format == 2;

        let ready_state = if editing_device {
            HeaderReadyState::ModeNotice {
                text: crate::i18n::tr("硬件布局草稿模式 · 返回后继续管理软件方案", locale)
                    .to_string(),
            }
        } else if untrusted_exec {
            HeaderReadyState::Caution {
                text: crate::i18n::tr("待授权辅助功能", locale).to_string(),
            }
        } else if ownership_banner.is_caution() {
            HeaderReadyState::Caution {
                text: ownership_banner.text().to_string(),
            }
        } else if self.device_connected {
            HeaderReadyState::Ready {
                text: crate::i18n::tr("小键盘已连接", locale).to_string(),
            }
        } else {
            HeaderReadyState::Ready {
                text: crate::i18n::tr("已就绪", locale).to_string(),
            }
        };

        let power_status = PowerStatusBadgeProjection::from_v070_localized(
            self.v070_projection,
            self.device_connected,
            locale,
        );
        let candidate_devices = self.build_candidate_devices_projection();

        let header = HeaderProjection {
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
            ready_state,
            banner: ownership_banner.clone(),
            show_connect_button: !self.device_connected,
            show_return_to_host_button: editing_device,
            host_execution_enabled,
            accessibility_trusted: self.accessibility_trusted,
            can_retry_host_cleanup,
            can_edit_draft,
            can_undo: self.document_store.draft.can_undo,
            can_redo: self.document_store.draft.can_redo,
            busy: self.busy,
            power_status: power_status.clone(),
            candidate_devices: candidate_devices.clone(),
            preferred_device_serial: self.preferred_device_serial.clone(),
            ui_language: self.ui_language,
            resolved_locale: locale,
            silent_at_login: self.silent_at_login,
        };

        let (sidebar, canvas, inspector, v070_hardware, active_modal) = if include_editor_slices {
            let rows = self.compute_sidebar_rows();
            let order = &self
                .document_store
                .draft
                .document
                .editable
                .graph
                .profile_order;
            let selected_pos = self
                .selected_profile_id
                .as_ref()
                .and_then(|pid| order.iter().position(|id| id == pid));
            let can_move_up = selected_pos.is_some_and(|pos| pos > 0);
            let can_move_down = selected_pos.is_some_and(|pos| pos + 1 < order.len());
            let can_delete = order.len() > 1 && self.selected_profile_id.is_some();

            let selected_display_name = rows
                .iter()
                .find(|row| row.is_selected)
                .map(|row| row.display_name.clone())
                .or_else(|| {
                    self.selected_profile_id.as_ref().and_then(|id| {
                        self.document_store
                            .draft
                            .document
                            .editable
                            .graph
                            .profiles
                            .get(id)
                            .map(|profile| {
                                mi_model::i18n::localize_profile_name(&profile.name, locale)
                            })
                    })
                });

            let sidebar = SidebarProjection {
                section_title: crate::i18n::tr("常用软件方案", locale).to_string(),
                rows,
                board_layers: self.build_board_layers_projection(),
                selected_profile_id: self.selected_profile_id.clone(),
                selected_display_name,
                active_host_profile_id: active_host_id,
                is_profile_locked,
                locked_profile_id,
                accessibility_trusted: self.accessibility_trusted,
                show_other_profiles: self.show_other_profiles,
                can_edit_draft,
                editing_device,
                can_move_up,
                can_move_down,
                can_delete,
                busy: self.busy,
                ownership_banner: ownership_banner.clone(),
                footer_status_text: ownership_banner.text().to_string(),
                footer_limit_text: crate::i18n::tr("长按说话上限 120 秒，响应超时 8 秒", locale)
                    .to_string(),
                unified_profile_mode: self.unified_profile_mode,
                side_button_behavior: self.side_button_behavior.to_string(),
                quick_switch_profile_ids: self.quick_switch_profile_ids.clone(),
                active_profile_display_name: self.active_profile_display_name(),
                scroll_channel_available: self.scroll_channel_available,
            };

            let canvas = self.build_canvas_projection(can_edit_draft);
            let inspector = self.build_inspector_projection(can_edit_draft, &canvas);

            let mut v070_hardware = self.v070_projection.clone();
            v070_hardware.auto_layer_sync_enabled = self.v070_auto_layer_sync_enabled;
            v070_hardware.session_sa_rgb_sync_enabled = self.v070_session_sa_rgb_sync_enabled;
            v070_hardware.preferred_device_serial = self.preferred_device_serial.clone();
            v070_hardware.status_message =
                crate::i18n::localize_v070_status_message(&v070_hardware.status_message, locale);
            v070_hardware.last_error = v070_hardware
                .last_error
                .as_deref()
                .map(|e| crate::i18n::localize_v070_status_message(e, locale));

            let mut active_modal = self.active_modal.clone();
            if locale == mi_model::ResolvedLocale::En {
                if let Some(modal) = &mut active_modal {
                    localize_editor_modal_in_place(modal, locale);
                }
            }

            (sidebar, canvas, inspector, v070_hardware, active_modal)
        } else {
            // Preserve the two scalar fields read by poll_six_layer_runtime() while
            // skipping heavy editor-only projection builders (rows, 6-layer plan,
            // canvas 13/34 keycaps, inspector action library, modals, v070 details).
            let mut sidebar = SidebarProjection::default();
            if let Some(running) = &self.six_layer_view {
                sidebar.board_layers.observed_layer = Some(running.observed_layer);
                sidebar.board_layers.first_event_verified = running.first_event_verified;
            } else if let BoardRouting::Managed { layer } = self.board_routing {
                if self.device_connected && self.hardware_rpc_verified {
                    sidebar.board_layers.observed_layer = Some(layer);
                }
            }
            (
                sidebar,
                CanvasProjection::default(),
                InspectorProjection::default(),
                crate::v070_hardware::V070HardwareProjection::default(),
                None,
            )
        };

        let session_strip = self.build_session_strip_projection(can_edit_draft);

        let mut overlay = self.overlay_controller.project_localized(
            self.screen_geometry,
            self.last_cursor_position,
            locale,
        );
        if locale == mi_model::ResolvedLocale::En {
            if let ActiveHudContent::PassiveToast {
                profile_name,
                mode_summary,
            } = &mut overlay.content
            {
                *profile_name = mi_model::i18n::localize_profile_name(profile_name, locale);
                *mode_summary = crate::i18n::tr(mode_summary, locale).to_string();
            }
        }

        let radial = self.build_radial_projection();

        let status_menu = self.build_status_menu_projection(
            can_edit_draft,
            power_status,
            candidate_devices,
            host_caution_notice,
        );
        let (device_connected, device_summary) = if let Some(cand) = &self.connected_candidate {
            (
                self.device_connected,
                if locale == mi_model::ResolvedLocale::En {
                    format!(
                        "{} ({:04X}:{:04X}) · USB HID Read-Only Guard Active",
                        cand.product, cand.vid, cand.pid
                    )
                } else {
                    format!(
                        "{} ({:04X}:{:04X}) · USB HID 只读保护已启用",
                        cand.product, cand.vid, cand.pid
                    )
                },
            )
        } else {
            (
                false,
                crate::i18n::tr("Creator Micro 2 (303A:8298) · 离线草稿模式", locale).to_string(),
            )
        };

        let mut radial_slot_configs = self.radial_slot_configs.clone();
        if locale == mi_model::ResolvedLocale::En {
            for cfg in &mut radial_slot_configs {
                cfg.label = crate::i18n::tr(&cfg.label, locale).to_string();
            }
        }

        let status_message = crate::i18n::relocalize_status_message(self.status_message, locale);

        WorkbenchProjection {
            firmware: Default::default(),
            v070_hardware,
            header,
            sidebar,
            canvas,
            session_strip,
            inspector,
            radial,
            radial_slot_configs,
            overlay,
            status_menu,
            status_menu_open: self.status_menu_open,
            active_modal,
            selected_profile_id: self.selected_profile_id.clone(),
            selected_layer_id: self.selected_layer_id.clone(),
            selected_binding_slot: self.selected_binding_slot,
            status_message,
            last_exported_preset: self.last_exported_preset.clone(),
            last_exported_diagnostics_path: self.last_exported_diagnostics_path.clone(),
            device_connected,
            device_summary,
            document_revision: self.document_store.draft.revision,
            host_revision: self.document_store.host_revision(),
            banner_flash_count: self.banner_flash_count,
            last_switch_duration: self.last_switch_duration,
        }
    }

    pub(super) fn is_rex_starter_active(&self) -> bool {
        let doc = &self.document_store.host_store().draft.document;
        mi_model::preset::rex_starter_profile_id(doc)
            .is_some_and(|id| self.resolved_active_profile_id().as_deref() == Some(id))
    }

    pub(super) fn resolve_current_radial_slots(&self) -> [RadialSlot; RADIAL_SECTOR_COUNT] {
        let locale = self.resolved_locale;
        let active_agent = self.active_canonical_agent();
        let active_session_preview = active_agent.and_then(|agent| {
            self.slot_table
                .candidates()
                .iter()
                .find(|c| agent_for_place(&c.place) == agent)
                .map(|c| c.title.clone())
        });
        let ctx = RadialSlotResolutionContext {
            has_active_profile: self.resolved_active_profile_id().is_some(),
            active_adapter: self.active_desktop_agent_adapter(),
            active_agent_display_name: active_agent
                .map(|a| a.display_name_localized(locale).to_string()),
            active_session_preview,
            can_navigate_back: self.navigation_history.can_go_back(|_| true),
            can_navigate_forward: self.navigation_history.can_go_forward(|_| true),
        };
        if self.is_rex_starter_active() {
            let ctx = RadialSlotResolutionContext {
                can_navigate_back: true,
                can_navigate_forward: true,
                ..ctx
            };
            let mut slots = crate::radial::resolve_radial_slots_localized(
                &RadialSlotConfig::four_app_engineering_slots(),
                &ctx,
                |_| false,
                locale,
            );
            if self.radial_state.confirm_mode() != crate::radial::RadialConfirmMode::EncoderPress {
                slots[6].intent = None;
                slots[6].unavailable_reason =
                    Some(crate::i18n::tr("停止需要旋钮确认", locale).into());
            }
            return slots;
        }
        crate::radial::resolve_radial_slots_localized(
            self.radial_slot_configs,
            &ctx,
            |bundle_id| self.applications.get(bundle_id).copied().unwrap_or(false),
            locale,
        )
    }

    pub(super) fn resolved_active_profile_id(&self) -> Option<String> {
        let profiles = &self
            .document_store
            .host_store()
            .draft
            .document
            .editable
            .graph
            .profiles;
        if let Some(locked) = self
            .document_store
            .locked_profile_id()
            .filter(|pid| profiles.contains_key(pid))
        {
            return Some(locked);
        }
        if let Some(profile) = self
            .six_layer_view
            .as_ref()
            .and_then(|running| running.effective_profile_id.clone())
        {
            return Some(profile);
        }
        self.document_store
            .host_active_profile_id()
            .filter(|pid| profiles.contains_key(pid))
    }

    pub(super) fn route_for_profile(
        &self,
        profile_id: &str,
    ) -> Result<BoardLayerRoute, WorkbenchError> {
        let doc = &self.document_store.host_store().draft.document;
        let profile = doc
            .editable
            .graph
            .profiles
            .get(profile_id)
            .ok_or_else(|| WorkbenchError::Routing("所选方案不存在".into()))?;
        if let Some(owner) = mi_model::board_layers::native_owner(doc, profile_id) {
            return Ok(BoardLayerRoute::Native {
                owner,
                profile_id: profile_id.into(),
            });
        }
        if profile
            .layer_order
            .iter()
            .any(|lid| doc.is_protected_oai_layer(lid))
        {
            return Err(WorkbenchError::Routing(
                "受保护方案的原生所有者未确认".into(),
            ));
        }
        Ok(BoardLayerRoute::HostProfile {
            profile_id: profile_id.into(),
        })
    }

    pub(super) fn routing_mode_summary_label(&self) -> String {
        let locale = self.resolved_locale;
        if self.unified_profile_mode {
            let zh = if self.document_store.host_execution_enabled() {
                "按键映射已启用"
            } else {
                "已暂停软件按键映射"
            };
            return crate::i18n::tr(zh, locale).to_string();
        }
        if self.document_store.locked_profile_id().is_some() {
            return crate::i18n::tr("已锁定 · 忽略前台切换与外部干扰", locale).to_string();
        }
        if !self.document_store.host_execution_enabled() {
            return crate::i18n::tr("已暂停软件按键映射", locale).to_string();
        }
        let mode_zh = if self.six_layer_view.is_some() && !self.six_layer_user_pinned {
            "小键盘档位路由"
        } else {
            "手动选择方案"
        };
        let mode = crate::i18n::tr(mode_zh, locale);
        if locale == mi_model::ResolvedLocale::En {
            format!("{mode} · Key Mapping Active")
        } else {
            format!("{mode} · 按键映射已启用")
        }
    }

    pub(super) fn selected_keycap(&self, slot: u32) -> CodexKeycapId {
        if let Some(pid) = &self.selected_profile_id {
            if let Some(&override_id) = self.keycap_overrides.get(&(pid.clone(), slot)) {
                return override_id;
            }
        }
        let doc = &self.document_store.draft.document;
        let layer = self
            .selected_layer_id
            .as_ref()
            .and_then(|lid| doc.editable.graph.layers.get(lid));
        let (_, action_obj) = resolve_slot_action_info(doc, layer, slot);
        CodexKeycapId::infer_for_slot(slot, action_obj)
    }

    pub(super) fn project_six_layer_runtime(&self, result: &mut BoardLayersProjection) {
        let locale = self.resolved_locale;
        result.restore_available =
            self.six_layer_state.installation.is_some() && !self.six_layer_busy;
        result.apply_block_reason = if self.six_layer_busy {
            crate::i18n::tr("档位同步正在进行", locale).to_string()
        } else if self
            .six_layer_state
            .installation
            .as_ref()
            .is_some_and(|installation| installation.status != InstallationStatus::Applied)
        {
            crate::i18n::tr("档位恢复记录尚未处理，请先恢复原键盘配置", locale).to_string()
        } else if self
            .six_layer_state
            .installation
            .as_ref()
            .is_some_and(|installation| installation.plan.validate_current().is_err())
        {
            crate::i18n::tr("旧版档位配置已暂停，请先恢复原键盘配置", locale).to_string()
        } else if self.isolated {
            crate::i18n::tr("隔离工作台不能写入实体小键盘档位", locale).to_string()
        } else {
            self.compiled_six_layer_plan()
                .err()
                .map(|e| crate::i18n::tr(&e, locale).to_string())
                .unwrap_or_default()
        };
        result.can_apply = result.apply_block_reason.is_empty();
        if let Some(running) = &self.six_layer_view {
            result.configuration_observed = running.configuration_observed;
            result.keyboard_grabbed = running.keyboard_grabbed && running.failure.is_none();
            result.first_event_verified = running.first_event_verified;
            result.runtime_ready = running.armed
                && running.failure.is_none()
                && self.document_store.host_execution_enabled();
            result.observed_layer = Some(running.observed_layer);
            result.observed_profile_kind = Some("six_layer_direct".into());
            result.observed_status = running
                .failure
                .as_ref()
                .map(|f| crate::i18n::tr(f, locale).to_string())
                .unwrap_or_else(|| {
                    let tail = if running.first_event_verified {
                        crate::i18n::tr("实体输入已验证", locale)
                    } else {
                        crate::i18n::tr("等待首次实体输入", locale)
                    };
                    if locale == mi_model::ResolvedLocale::En {
                        format!(
                            "Slot config verified · Last confirmed Slot {} · {tail}",
                            running.observed_layer
                        )
                    } else {
                        format!(
                            "档位配置已核验 · 最近确认档位 {} · {tail}",
                            running.observed_layer
                        )
                    }
                });
        } else if let Some(installation) = &self.six_layer_state.installation {
            result.observed_layer = None;
            let status_zh = if installation.status == InstallationStatus::Applied {
                "档位配置已保存，输入连接尚未确认"
            } else {
                "档位恢复待处理，吞键规则保留"
            };
            result.observed_status = crate::i18n::tr(status_zh, locale).to_string();
        }
    }

    pub(super) fn compiled_six_layer_plan(&self) -> Result<AppliedSixLayerPlan, String> {
        let board = self
            .document_store
            .board_layer_plan()
            .ok_or("六层方案尚未建立")?;
        let mut cache = self.six_layer_derivations();
        cache
            .plan
            .get_or_insert_with(|| {
                mi_macos::perf::inc_six_layer_plan_compiles();
                AppliedSixLayerPlan::compile(
                    board,
                    &self.document_store.host_store().draft.document,
                    self.current_bottom_row_layout(),
                    self.command_execution_enabled,
                )
            })
            .clone()
    }
}

fn strip_popover_parens(mut s: &str) -> &str {
    loop {
        s = s.trim();
        let Some(first) = s.chars().next() else {
            return "";
        };
        if first != '(' && first != '（' {
            let base = s.split(['(', '（']).next().unwrap_or(s).trim();
            return if base.is_empty() { s } else { base };
        }

        let mut depth = 0usize;
        let mut close_end = None;
        for (idx, ch) in s.char_indices() {
            match ch {
                '(' | '（' => depth += 1,
                ')' | '）' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        close_end = Some(idx + ch.len_utf8());
                        break;
                    }
                }
                _ => {}
            }
        }

        match close_end {
            Some(end) if end < s.len() => {
                let after = s[end..].trim();
                if !after.is_empty() {
                    s = after;
                    continue;
                }
                return s;
            }
            Some(end) => {
                let last_len = s.chars().next_back().map_or(0, char::len_utf8);
                s = &s[first.len_utf8()..end.saturating_sub(last_len)];
            }
            None => {
                let rest = s[first.len_utf8()..].trim();
                return if rest.is_empty() { s } else { rest };
            }
        }
    }
}

pub fn format_popover_cheat_label(raw_label: &str) -> String {
    let trimmed = raw_label.trim();
    if trimmed.is_empty() {
        return "未绑定".to_string();
    }

    let dot_selected = if let Some((left, right)) = trimmed.split_once('·') {
        let left_trim = left.trim();
        let right_trim = right.trim();
        if right_trim.starts_with("松开停止")
            || right_trim.starts_with("AG")
            || right_trim == "ENC_CLK"
            || right_trim.is_empty()
        {
            left_trim
        } else if left_trim.is_empty()
            || left_trim == "粘贴文本"
            || left_trim == "命令"
            || left_trim == "Codex"
            || left_trim == "Antigravity"
        {
            right_trim
        } else {
            trimmed
        }
    } else {
        trimmed
    };

    let segment = strip_popover_parens(dot_selected);
    if segment.is_empty() {
        return "未绑定".to_string();
    }

    let stripped = if let Some(rest) = segment
        .strip_prefix("打开 ")
        .map(str::trim)
        .filter(|r| !r.is_empty() && !r.starts_with('/'))
    {
        rest
    } else {
        segment
    };

    let normalized = if let Some(alias) = crate::canvas::concise_dial_caption_alias(stripped) {
        alias
    } else {
        match stripped {
            "打开 / 聚焦应用" => "聚焦应用",
            "不可用 / 未配置" => "未配置",
            "聚焦当前输入框" => "聚焦输入框",
            "在项目中向上滚动" => "项目上滚",
            "在项目中向下滚动" => "项目下滚",
            "显示 / 隐藏侧栏" => "显隐侧栏",
            "选择 Space / Tab" => "Space/Tab",
            "选项目 / 新建项目" => "选/建项目",
            "项目工作区快切" => "工作区快切",
            "停止听写并提交" => "停止提交",
            "快速向右分栏" => "向右分栏",
            "Side Question" => "Side Q",
            "内置浏览器 · 布局" => "浏览器/布局",
            "打开内置浏览器" => "内置浏览器",
            "打开终端面板" => "终端面板",
            "新建 Tab / 终端" => "新建 Tab",
            "放大 / 还原面板" => "缩放面板",
            "聚焦上方面板" => "上方面板",
            "聚焦下方面板" => "下方面板",
            "聚焦左方面板" => "左方面板",
            "聚焦右方面板" => "右方面板",
            "向上切分屏焦点" | "北向分屏焦点" => "上方分屏",
            "向下切分屏焦点" | "南向分屏焦点" => "下方分屏",
            "向左切分屏焦点" | "西向分屏焦点" => "左方分屏",
            "向右切分屏焦点" | "东向分屏焦点" => "右方分屏",
            other => other,
        }
    };

    if normalized.is_empty() {
        return "未绑定".to_string();
    }

    let width_units: usize = normalized
        .chars()
        .map(|c| if c.is_ascii() { 1 } else { 2 })
        .sum();
    if width_units <= 16 {
        return normalized.to_string();
    }

    let mut acc = String::new();
    let mut used = 0usize;
    for ch in normalized.chars() {
        let w = if ch.is_ascii() { 1 } else { 2 };
        if used + w > 14 {
            break;
        }
        acc.push(ch);
        used += w;
    }
    let compact = acc.trim_end();
    if compact.is_empty() {
        "未绑定".to_string()
    } else {
        format!("{compact}…")
    }
}

fn index_layer_controls(
    layer: Option<&LayerNode>,
) -> [Option<&mi_model::document::BindingNode>; 20] {
    let mut slots = [None; 20];
    let Some(layer) = layer else {
        return slots;
    };
    for binding in layer.controls.values() {
        if let Some(idx) = binding
            .logical_control
            .strip_prefix("logical-")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&idx| idx < 20)
        {
            slots[idx] = Some(binding);
        }
    }
    slots
}

fn resolve_indexed_slot<'a>(
    doc: &'a LocalDocumentV2,
    indexed: &[Option<&'a mi_model::document::BindingNode>; 20],
    slot: u32,
) -> (String, Option<&'a Action>) {
    let Some(binding) = indexed.get(slot as usize).and_then(|b| *b) else {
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

fn resolve_encoder_hold_action_info<'a>(
    doc: &'a LocalDocumentV2,
    layer: Option<&'a LayerNode>,
) -> (String, Option<&'a Action>) {
    let Some(aid) = layer
        .and_then(|l| l.control_settings.as_ref())
        .and_then(|s| s.encoder_hold_action_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return ("未绑定".to_string(), None);
    };
    if let Some(action) = doc.editable.graph.actions.get(aid) {
        return (action.name.clone(), Some(action));
    }
    if let Some(action) = doc.editable.graph.actions.values().find(|a| a.id == aid) {
        return (action.name.clone(), Some(action));
    }
    ("未绑定".to_string(), None)
}

fn resolve_indexed_merged_bottom_slot(
    doc: &LocalDocumentV2,
    indexed: &[Option<&mi_model::document::BindingNode>; 20],
) -> u32 {
    let (_, act10) = resolve_indexed_slot(doc, indexed, 10);
    let (_, act11) = resolve_indexed_slot(doc, indexed, 11);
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

fn resolve_indexed_slot_localized<'a>(
    doc: &'a LocalDocumentV2,
    indexed: &[Option<&'a mi_model::document::BindingNode>; 20],
    slot: u32,
    locale: mi_model::ResolvedLocale,
) -> (String, Option<&'a Action>) {
    let (raw_title, act) = resolve_indexed_slot(doc, indexed, slot);
    if locale == mi_model::ResolvedLocale::En {
        let localized = act
            .map(|a| mi_model::i18n::localize_action(a, locale).name)
            .unwrap_or_else(|| crate::i18n::tr(&raw_title, locale).to_string());
        (localized, act)
    } else {
        (raw_title, act)
    }
}

fn resolve_slot_action_info_localized<'a>(
    doc: &'a LocalDocumentV2,
    layer: Option<&'a LayerNode>,
    slot: u32,
    locale: mi_model::ResolvedLocale,
) -> (String, Option<&'a Action>) {
    let (raw_title, act) = resolve_slot_action_info(doc, layer, slot);
    if locale == mi_model::ResolvedLocale::En {
        let localized = act
            .map(|a| mi_model::i18n::localize_action(a, locale).name)
            .unwrap_or_else(|| crate::i18n::tr(&raw_title, locale).to_string());
        (localized, act)
    } else {
        (raw_title, act)
    }
}

fn resolve_encoder_hold_action_info_localized<'a>(
    doc: &'a LocalDocumentV2,
    layer: Option<&'a LayerNode>,
    locale: mi_model::ResolvedLocale,
) -> (String, Option<&'a Action>) {
    let (raw_title, act) = resolve_encoder_hold_action_info(doc, layer);
    if locale == mi_model::ResolvedLocale::En {
        let localized = act
            .map(|a| mi_model::i18n::localize_action(a, locale).name)
            .unwrap_or_else(|| crate::i18n::tr(&raw_title, locale).to_string());
        (localized, act)
    } else {
        (raw_title, act)
    }
}

fn custom_monogram_localized(name: &str, locale: mi_model::ResolvedLocale) -> String {
    let mono = custom_monogram(name);
    if locale == mi_model::ResolvedLocale::En && mono == "方案" {
        "PR".to_string()
    } else {
        mono
    }
}

fn localize_editor_modal_in_place(
    modal: &mut EditorModalProjection,
    locale: mi_model::ResolvedLocale,
) {
    match modal {
        EditorModalProjection::MacroEditor(m) => {
            if m.name == "新建宏" {
                m.name = crate::i18n::tr("新建宏", locale).to_string();
            }
            for step in &mut m.steps {
                if let Some(key) = step.summary_label.strip_prefix("按下 ") {
                    step.summary_label = format!("Press {key}");
                } else if let Some(key) = step.summary_label.strip_prefix("释放 ") {
                    step.summary_label = format!("Release {key}");
                } else if let Some(ms) = step
                    .summary_label
                    .strip_prefix("等待 ")
                    .and_then(|s| s.strip_suffix(" ms"))
                {
                    step.summary_label = format!("Wait {ms} ms");
                }
            }
            for summary in &mut m.reference_summaries {
                *summary = crate::i18n::localize_macro_reference_entry(summary, locale);
            }
            if let Some(err) = &mut m.validation_error {
                *err = crate::i18n::tr(err, locale).to_string();
            }
        }
        EditorModalProjection::LightingEditor(l) => {
            l.layer_name = mi_model::i18n::localize_layer_name(&l.layer_name, locale);
            if let Some(z) = &mut l.backlight {
                z.zone_title = crate::i18n::tr(&z.zone_title, locale).to_string();
            }
            if let Some(z) = &mut l.underglow {
                z.zone_title = crate::i18n::tr(&z.zone_title, locale).to_string();
            }
            if let Some(err) = &mut l.validation_error {
                *err = crate::i18n::localize_lighting_preview_message(err, locale);
            }
        }
        EditorModalProjection::MultiEditor(m) => {
            if m.name == "新建 Multi" {
                m.name = crate::i18n::tr("新建 Multi", locale).to_string();
            }
            for branch in &mut m.branches {
                branch.title = branch.branch.title_localized(locale).to_string();
                branch.target_display_name = if branch.target_display_name == "未设置" {
                    crate::i18n::tr("未设置", locale).to_string()
                } else {
                    mi_model::i18n::localize_action_label(&branch.target_display_name, locale)
                };
            }
            for opt in &mut m.available_actions {
                opt.label = mi_model::i18n::localize_action_label(&opt.label, locale);
            }
            for opt in &mut m.available_macros {
                opt.label = mi_model::i18n::localize_action_label(&opt.label, locale);
            }
            for summary in &mut m.reference_summaries {
                *summary = crate::i18n::localize_macro_reference_entry(summary, locale);
            }
            if let Some(err) = &mut m.validation_error {
                *err = crate::i18n::tr(err, locale).to_string();
            }
        }
        EditorModalProjection::ReconnectComparison(c) => {
            crate::i18n::localize_comparison_modal(c, locale);
        }
        EditorModalProjection::ApplyPreparation(a) => {
            crate::i18n::localize_apply_modal(a, locale);
        }
    }
}

pub(super) fn is_slot_open_action_for_slot(action: &Action, slot_idx: usize) -> bool {
    const SLOT_OPEN_IDS: [&str; 6] = [
        "slot-open-0",
        "slot-open-1",
        "slot-open-2",
        "slot-open-3",
        "slot-open-4",
        "slot-open-5",
    ];
    const COCKPIT_SLOT_IDS: [&str; 6] = [
        "cockpit-slot-0",
        "cockpit-slot-1",
        "cockpit-slot-2",
        "cockpit-slot-3",
        "cockpit-slot-4",
        "cockpit-slot-5",
    ];
    const SLOT_OPEN_CMDS: [&str; 6] = [
        "slot-open:0",
        "slot-open:1",
        "slot-open:2",
        "slot-open:3",
        "slot-open:4",
        "slot-open:5",
    ];
    let Some(&open_id) = SLOT_OPEN_IDS.get(slot_idx) else {
        return false;
    };
    action.id == open_id
        || action.id == COCKPIT_SLOT_IDS[slot_idx]
        || action.payload.get("command").and_then(|v| v.as_str()) == Some(SLOT_OPEN_CMDS[slot_idx])
}

fn format_assigned_slot_range(plan: &BoardLayerPlan) -> String {
    let assigned: Vec<u8> = BoardLayer::ALL
        .into_iter()
        .filter(|&layer| plan.route(layer) != &BoardLayerRoute::Unassigned)
        .map(BoardLayer::number)
        .collect();
    if assigned.is_empty() {
        return "1–4".to_string();
    }
    let first = assigned[0];
    let last = assigned[assigned.len() - 1];
    if assigned.len() == 1 {
        first.to_string()
    } else if assigned.len() == usize::from(last - first + 1) {
        format!("{first}–{last}")
    } else {
        assigned
            .into_iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("/")
    }
}

// Keep legacy unit-test field reads pointed at the actual projection.
#[cfg(test)]
impl std::ops::Deref for WorkbenchStore {
    type Target = SessionStripProjection;
    fn deref(&self) -> &Self::Target {
        &self.projection().session_strip
    }
}

mod canvas;
mod cheat_sheet;
mod inspector;
