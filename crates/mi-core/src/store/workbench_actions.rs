use super::*;

impl WorkbenchStore {
    fn recommended_board_plan(&self) -> Result<BoardLayerPlan, WorkbenchError> {
        let required = |id: Option<String>| {
            id.ok_or_else(|| WorkbenchError::Preset("默认六层所需的软件方案未就绪".into()))
        };
        let mut plan = BoardLayerPlan::recommended(
            required(self.find_canonical_profile_id(CanonicalAgent::Codex))?,
            required(self.find_canonical_profile_id(CanonicalAgent::Antigravity))?,
            required(self.find_canonical_profile_id(CanonicalAgent::DeepseekHarness))?,
        );
        let profile_id = required(self.find_canonical_profile_id(CanonicalAgent::Cursor))?;
        plan.replace(
            BoardLayer::ALL[3],
            BoardLayerRoute::HostProfile { profile_id },
        );
        Ok(plan)
    }

    pub(super) fn initialize_board_plan(&mut self) -> Result<(), WorkbenchError> {
        if self.document_store.board_layer_plan().is_none() {
            let plan = self.recommended_board_plan()?;
            self.document_store.initialize_board_plan_if_absent(plan);
        }
        Ok(())
    }

    fn route_for_profile(&self, profile_id: &str) -> Result<BoardLayerRoute, WorkbenchError> {
        self.projection_inputs().route_for_profile(profile_id)
    }

    fn save_board_plan(
        &mut self,
        plan: BoardLayerPlan,
        preview: BoardPreviewSelection,
        usb: Option<String>,
    ) -> Result<(), WorkbenchError> {
        self.document_store
            .save_board_configuration(plan, preview, usb)
            .map_err(WorkbenchError::Storage)?;
        self.sync_six_layer_routing_context();
        self.refresh_four_app_lighting();
        self.commit_local_update();
        Ok(())
    }

    pub fn preview_board_layer(&mut self, layer: BoardLayer) -> Result<(), WorkbenchError> {
        if self.document_store.editing_device() {
            return Err(WorkbenchError::Storage(
                "请先返回软件方案，再查看键盘层".into(),
            ));
        }
        let profile_id = self
            .document_store
            .board_layer_plan()
            .and_then(|plan| plan.route(layer).profile_id())
            .filter(|id| {
                self.document_store
                    .draft
                    .document
                    .editable
                    .graph
                    .profiles
                    .contains_key(*id)
            })
            .map(str::to_owned);
        self.preview_board_selection(BoardPreviewSelection::Layer(layer))?;
        self.set_browsed_profile(profile_id);
        self.commit_local_update();
        Ok(())
    }

    fn preview_board_selection(
        &mut self,
        preview: BoardPreviewSelection,
    ) -> Result<(), WorkbenchError> {
        self.save_board_plan(
            self.document_store
                .board_layer_plan()
                .cloned()
                .unwrap_or_default(),
            preview,
            self.document_store
                .usb_startup_profile_id()
                .map(str::to_owned),
        )
    }

    pub fn assign_board_layer(
        &mut self,
        layer: BoardLayer,
        profile_id: Option<String>,
    ) -> Result<(), WorkbenchError> {
        let route = profile_id
            .as_deref()
            .map(|id| self.route_for_profile(id))
            .transpose()?
            .unwrap_or_default();
        let mut plan = self
            .document_store
            .board_layer_plan()
            .cloned()
            .unwrap_or_default();
        plan.replace(layer, route);
        self.save_board_plan(
            plan,
            self.document_store.board_preview_selection(),
            self.document_store
                .usb_startup_profile_id()
                .map(str::to_owned),
        )
    }

    pub fn set_usb_startup_profile(
        &mut self,
        profile_id: Option<String>,
    ) -> Result<(), WorkbenchError> {
        if let Some(id) = &profile_id {
            self.route_for_profile(id)?;
        }
        self.save_board_plan(
            self.document_store
                .board_layer_plan()
                .cloned()
                .unwrap_or_default(),
            self.document_store.board_preview_selection(),
            profile_id,
        )
    }

    pub fn reset_board_layer_plan(&mut self) -> Result<(), WorkbenchError> {
        let plan = self.recommended_board_plan()?;
        self.save_board_plan(
            plan,
            self.document_store.board_preview_selection(),
            self.document_store
                .usb_startup_profile_id()
                .map(str::to_owned),
        )
    }

    pub fn browse_profile(&mut self, profile_id: &str) -> Result<(), WorkbenchError> {
        if !self
            .document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .contains_key(profile_id)
        {
            return Err(WorkbenchError::NotFound("方案不存在".into()));
        }
        self.set_browsed_profile(Some(profile_id.to_owned()));
        self.commit_local_update();
        Ok(())
    }

    fn set_browsed_profile(&mut self, profile_id: Option<String>) {
        if self.selected_profile_id == profile_id {
            return;
        }
        self.selected_layer_id = profile_id.as_ref().and_then(|id| {
            self.document_store
                .draft
                .document
                .editable
                .graph
                .profiles
                .get(id)
                .and_then(|profile| profile.layer_order.first().cloned())
        });
        self.selected_profile_id = profile_id;
        self.normalize_surface_for_current_layer();
        self.sync_lighting_preview_after_document_change();
    }

    pub fn select_and_activate_profile(&mut self, profile_id: &str) -> Result<(), WorkbenchError> {
        let started = Instant::now();
        let result = self.select_and_activate_profile_at(profile_id, started, true);
        let elapsed = started.elapsed();
        self.last_switch_duration = elapsed;
        self.projection.last_switch_duration = elapsed;
        result
    }

    pub fn select_and_activate_profile_at(
        &mut self,
        profile_id: &str,
        now: Instant,
        emit_hud_notice: bool,
    ) -> Result<(), WorkbenchError> {
        self.update_now = now;
        let first_layer_id = self
            .document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .get(profile_id)
            .ok_or_else(|| WorkbenchError::NotFound("Profile 不存在".to_string()))?
            .layer_order
            .first()
            .cloned();

        self.apply_routing_operation(RoutingOperation::Select {
            profile_id: profile_id.to_string(),
        })?;
        if self.document_store.unified_profile_mode()
            && !self.is_protected_oai_profile(profile_id)
            && self.document_store.board_preview_selection() != BoardPreviewSelection::UsbStartup
        {
            self.save_usb_startup_preview();
        }
        self.cancel_encoder_model_picker();
        let context_changed = self.selected_profile_id.as_deref() != Some(profile_id)
            || self.selected_layer_id != first_layer_id;
        self.selected_profile_id = Some(profile_id.to_string());
        self.selected_layer_id = first_layer_id;
        self.v070_hardware.device_layer_override = None;
        self.v070_hardware.pending_auto_layer_sync = None;
        self.six_layer_user_pinned = true;
        self.normalize_surface_for_current_layer();
        if context_changed {
            self.sync_lighting_preview_after_document_change();
        }
        if self.effective_unified_inbox() {
            let explicit_agent = self
                .document_store
                .host_store()
                .draft
                .document
                .editable
                .graph
                .profiles
                .get(profile_id)
                .and_then(|p| CanonicalAgent::from_profile_name(&p.name))
                .filter(|a| *a != CanonicalAgent::OtherApps);
            self.session_navigation
                .unified_slot_table
                .set_intent_bound_agent(explicit_agent);
        }
        self.sync_six_layer_routing_context();
        let _ = self.maybe_sync_v070_active_profile_layer();
        self.sync_live_session_source();
        self.refresh_four_app_lighting();
        if emit_hud_notice && !self.overlay_controller.is_cheat_sheet_visible() {
            let profile_name = self.active_profile_display_name();
            let mode_summary = self.routing_mode_summary_label();
            let empty_sheet = CheatSheetProjection::default();
            self.overlay_controller.request_profile_switch_notice(
                profile_name,
                mode_summary,
                &empty_sheet,
                &self.screen_geometry,
                self.last_cursor_position,
                now,
            );
        }
        self.commit_runtime_update();
        if self.projection.header.banner.is_caution() {
            self.banner_flash_count += 1;
            self.projection.banner_flash_count = self.banner_flash_count;
            self.projection_generation = self.projection_generation.wrapping_add(1);
            self.last_committed_stamp = Some(self.current_runtime_stamp());
        }
        Ok(())
    }

    pub fn foreground_changed(&mut self, bundle_id: Option<&str>) -> bool {
        let changed = self.apply_foreground_changed_routing(bundle_id);
        let source_changed = self.sync_live_session_source();
        if !source_changed {
            match bundle_id.map(str::trim) {
                Some(id) if id.eq_ignore_ascii_case("com.openai.codex") => {
                    self.wake_codex_poller();
                }
                Some(id) if id.eq_ignore_ascii_case("com.google.antigravity") => {
                    self.wake_live_session_poller();
                }
                _ => {}
            }
        }
        changed
    }

    fn apply_foreground_changed_routing(&mut self, bundle_id: Option<&str>) -> bool {
        let bundle_id = bundle_id
            .map(str::trim)
            .filter(|bundle| !bundle.is_empty() && *bundle != "*");
        let before_gen = self.projection_generation;
        let mut env_dirty = self.refresh_accessibility_trusted();
        if bundle_id == Some("com.worklouder.input") {
            env_dirty |= self
                .applications
                .insert("com.worklouder.input".to_string(), true)
                != Some(true);
        } else {
            env_dirty |= self.refresh_competing_input_app_running(false);
        }
        self.navigation_foreground_changed(bundle_id);
        let bundle_changed = self.foreground_bundle_id.as_deref() != bundle_id;
        if bundle_changed {
            self.cancel_encoder_model_picker();
            self.foreground_bundle_id = bundle_id.map(str::to_owned);
            *self
                .shared_foreground_bundle_id()
                .write()
                .unwrap_or_else(|err| err.into_inner()) = self.foreground_bundle_id.clone();
        }
        let unlocked = self.document_store.locked_profile_id().is_none();
        let updated = if let Some(running) = &self.six_layer_running {
            let running_updated = running.foreground_changed(bundle_id);
            if bundle_changed && unlocked {
                self.sync_v070_session_sa_rgb();
                self.commit_runtime_update();
                running_updated
            } else {
                if bundle_id == Some("com.worklouder.input") {
                    self.commit_runtime_update();
                }
                false
            }
        } else {
            if unlocked && bundle_changed {
                self.sync_v070_session_sa_rgb();
            }
            if bundle_id == Some("com.worklouder.input") {
                self.commit_runtime_update();
            }
            false
        };
        if env_dirty && self.projection_generation == before_gen {
            self.commit_runtime_update();
        }
        updated
    }

    pub fn set_host_execution_enabled(&mut self, enabled: bool) -> Result<(), WorkbenchError> {
        self.apply_routing_operation(RoutingOperation::Execution { enabled })?;
        if let Some(running) = &self.six_layer_running {
            running.set_execution_policy(enabled, self.command_execution_enabled, self.update_now);
        }
        if enabled {
            let retired_cleanup_fence = self.six_layer_running.as_ref().is_some_and(|running| {
                running.is_retired()
                    && running.receiver.failure().as_deref()
                        == Some("宿主动作清理未确认，输入已暂停")
            });
            if self.can_retry_host_cleanup() {
                let stopped = host_execution::HostCleanup::run(&self.live_executor, Ok(()));
                let _ = self.finish_host_cleanup(stopped);
                self.finalize_recovered_host_cleanup();
            } else if retired_cleanup_fence {
                self.finalize_recovered_host_cleanup();
            }
            if self.status_message == "已暂停软件按键映射"
                || (!self.can_retry_host_cleanup()
                    && (self.status_message.starts_with("原目标释放未确认 · ")
                        || self.status_message.starts_with("宿主动作清理未确认")
                        || self.status_message.starts_with("原目标听写停止未确认 · ")
                        || self.status_message.starts_with("旧会话清理未确认")
                        || self.status_message.starts_with("清理任务已中断")))
            {
                self.status_message = "已启用软件按键映射".to_string();
            }
            let _ = self.maybe_sync_v070_active_profile_layer();
        } else {
            self.status_message = "已暂停软件按键映射".to_string();
            self.v070_hardware.pending_auto_layer_sync = None;
            self.release_board_inputs(self.update_now);
        }
        self.commit_runtime_update();
        Ok(())
    }

    pub fn set_show_other_profiles(&mut self, show: bool) {
        self.show_other_profiles = show;
        self.ensure_selected_profile_visible();
        self.commit_runtime_update();
    }

    pub fn set_unified_profile_mode(&mut self, enabled: bool) -> Result<(), WorkbenchError> {
        self.document_store
            .set_unified_profile_mode(enabled)
            .map_err(WorkbenchError::Storage)?;
        if enabled {
            if self.document_store.board_preview_selection() != BoardPreviewSelection::UsbStartup {
                self.save_usb_startup_preview();
            }
            if self.effective_unified_inbox() {
                self.rebuild_unified_inbox_table();
            }
            self.sync_six_layer_routing_context();
            self.sync_live_session_source();
            self.refresh_navigation_revision();
            self.refresh_four_app_lighting();
            let _ = self.maybe_sync_v070_active_profile_layer();
            self.status_message = "已启用单方案自动切层模式".to_string();
        } else {
            self.six_layer_user_pinned = false;
            self.v070_hardware.pending_auto_layer_sync = None;
            self.session_navigation
                .unified_slot_table
                .set_intent_bound_agent(None);
            self.sync_six_layer_routing_context();
            self.sync_live_session_source();
            self.refresh_navigation_revision();
            self.refresh_four_app_lighting();
            self.status_message = "已切换至传统六层板载档位模式".to_string();
        }
        self.commit_runtime_update();
        Ok(())
    }

    pub fn set_side_button_behavior(&mut self, behavior: &str) -> Result<(), WorkbenchError> {
        self.document_store
            .set_side_button_behavior(behavior)
            .map_err(WorkbenchError::Routing)?;
        self.status_message = if self.document_store.side_button_behavior()
            == mi_model::storage::SIDE_BUTTON_BEHAVIOR_IGNORE
        {
            "侧键行为已设为忽略物理侧键".to_string()
        } else {
            "侧键行为已设为轮切常用方案".to_string()
        };
        self.commit_runtime_update();
        Ok(())
    }

    pub fn toggle_quick_switch_profile(&mut self, profile_id: &str) -> Result<(), WorkbenchError> {
        let doc = &self.document_store.host_store().draft.document;
        let Some(profile) = doc.editable.graph.profiles.get(profile_id) else {
            return Err(WorkbenchError::NotFound("Profile 不存在".to_string()));
        };
        if profile
            .layer_order
            .iter()
            .any(|lid| doc.is_protected_oai_layer(lid))
        {
            return Err(WorkbenchError::Conflict(
                "受保护原生方案不支持加入常用快切".to_string(),
            ));
        }
        let mut list = self.effective_quick_switch_profile_ids();
        if let Some(pos) = list.iter().position(|id| id == profile_id) {
            if list.len() <= 1 {
                self.status_message = "至少保留一个常用快切方案".to_string();
                self.commit_runtime_update();
                return Ok(());
            }
            list.remove(pos);
        } else {
            list.push(profile_id.to_string());
        }
        self.document_store
            .set_quick_switch_profile_ids(list)
            .map_err(WorkbenchError::Storage)?;
        self.status_message = "已更新常用快切方案列表".to_string();
        self.commit_runtime_update();
        Ok(())
    }

    pub fn undo_draft(&mut self, redo: bool) -> Result<(), WorkbenchError> {
        let draft = &self.document_store.draft;
        if !(if redo { draft.can_redo } else { draft.can_undo }) {
            return Err(WorkbenchError::Conflict(
                if redo {
                    "nothing to redo"
                } else {
                    "nothing to undo"
                }
                .into(),
            ));
        }
        self.document_store
            .update(|draft| draft.undo(redo))
            .map_err(WorkbenchError::Storage)?;
        self.slot_role_overrides.clear();
        self.ensure_selected_profile_visible();
        self.normalize_surface_for_current_layer();
        self.sync_lighting_preview_after_document_change();
        self.sync_six_layer_routing_context();
        let _ = self.maybe_sync_v070_active_profile_layer();
        self.sync_v070_session_sa_rgb();
        self.commit_runtime_update();
        Ok(())
    }

    pub fn apply_profile_command(&mut self, cmd: ProfileCommand) -> Result<(), WorkbenchError> {
        self.mutate_profile(cmd, true).map(|_| ())
    }

    pub(crate) fn mutate_profile(
        &mut self,
        cmd: ProfileCommand,
        focus_created: bool,
    ) -> Result<Option<String>, WorkbenchError> {
        let graph = &self.document_store.draft.document.editable.graph;
        match &cmd {
            ProfileCommand::Create { name } => validate_document_name(name)?,
            ProfileCommand::InstallCodingAgentPresets => {}
            ProfileCommand::Rename { profile_id, .. }
            | ProfileCommand::Duplicate { profile_id, .. }
            | ProfileCommand::Delete { profile_id }
            | ProfileCommand::MoveUp { profile_id }
            | ProfileCommand::MoveDown { profile_id } => {
                if !graph.profiles.contains_key(profile_id) {
                    return Err(WorkbenchError::NotFound(format!(
                        "profile not found: {profile_id}"
                    )));
                }
            }
        }
        let mut created = None;
        let mut needs_lighting_refresh = false;
        match cmd {
            ProfileCommand::Create { name } => {
                let mut created_id = String::new();
                self.document_store
                    .update(|draft| {
                        created_id = draft.create_profile(&name)?;
                        Ok(())
                    })
                    .map_err(WorkbenchError::Storage)?;
                created = Some(created_id);
                self.status_message = format!("已新建方案「{name}」");
            }
            ProfileCommand::Rename { profile_id, name } => {
                validate_document_name(&name)?;
                self.document_store
                    .update(|draft| draft.rename_profile(&profile_id, &name))
                    .map_err(WorkbenchError::Storage)?;
                self.status_message = format!("已重命名为「{name}」");
            }
            ProfileCommand::Duplicate { profile_id, name } => {
                let resolved_name = if name.trim().is_empty() {
                    let src_name = self
                        .document_store
                        .draft
                        .document
                        .editable
                        .graph
                        .profiles
                        .get(&profile_id)
                        .map(|p| p.name.as_str())
                        .unwrap_or("新建方案");
                    format!("{src_name} 副本")
                } else {
                    name
                };
                validate_document_name(&resolved_name)?;
                let mut duplicated_id = String::new();
                self.document_store
                    .update(|draft| {
                        duplicated_id = draft.duplicate_profile(&profile_id, &resolved_name)?;
                        Ok(())
                    })
                    .map_err(WorkbenchError::Storage)?;
                created = Some(duplicated_id);
                self.status_message = format!("已复制方案「{resolved_name}」");
            }
            ProfileCommand::MoveUp { profile_id } => {
                let order = &self
                    .document_store
                    .draft
                    .document
                    .editable
                    .graph
                    .profile_order;
                if let Some(pos) = order.iter().position(|id| id == &profile_id) {
                    if pos > 0 {
                        self.document_store
                            .update(|draft| draft.move_profile(&profile_id, pos - 1))
                            .map_err(WorkbenchError::Storage)?;
                    }
                }
            }
            ProfileCommand::MoveDown { profile_id } => {
                let order = &self
                    .document_store
                    .draft
                    .document
                    .editable
                    .graph
                    .profile_order;
                let len = order.len();
                if let Some(pos) = order.iter().position(|id| id == &profile_id) {
                    if pos + 1 < len {
                        self.document_store
                            .update(|draft| draft.move_profile(&profile_id, pos + 1))
                            .map_err(WorkbenchError::Storage)?;
                    }
                }
            }
            ProfileCommand::Delete { profile_id } => {
                let deleted_selected =
                    self.selected_profile_id.as_deref() == Some(profile_id.as_str());
                let deleted_active = self.document_store.host_active_profile_id().as_deref()
                    == Some(profile_id.as_str());
                let deleted_locked =
                    self.document_store.locked_profile_id().as_deref() == Some(profile_id.as_str());
                self.document_store
                    .update(|draft| draft.delete_profile(&profile_id))
                    .map_err(WorkbenchError::Storage)?;
                self.slot_role_overrides
                    .retain(|(p, _, _), _| p != &profile_id);
                self.stop_removed_preview();
                let removed_from_host = !self
                    .document_store
                    .host_store()
                    .draft
                    .document
                    .editable
                    .graph
                    .profiles
                    .contains_key(&profile_id);
                if deleted_selected {
                    self.selected_profile_id = None;
                    self.selected_layer_id = None;
                }
                if removed_from_host && deleted_locked {
                    let _ = self.apply_routing_operation(RoutingOperation::LockProfile {
                        profile_id: None,
                    });
                }
                if removed_from_host && deleted_active {
                    let fallback = self
                        .find_canonical_profile_id(CanonicalAgent::Antigravity)
                        .or_else(|| {
                            self.document_store
                                .host_store()
                                .draft
                                .document
                                .editable
                                .graph
                                .profile_order
                                .first()
                                .cloned()
                        });
                    let _ = self.document_store.set_host_active_profile(fallback);
                    needs_lighting_refresh = true;
                }
                self.sync_routing_snapshot();
                if deleted_selected {
                    self.ensure_selected_profile_visible();
                    self.normalize_surface_for_current_layer();
                    self.sync_lighting_preview_after_document_change();
                }
                self.status_message = "已删除方案".to_string();
            }
            ProfileCommand::InstallCodingAgentPresets => {
                self.document_store
                    .update(|draft| {
                        mi_model::preset::install_agent_starter_profiles(draft).map(|_| ())
                    })
                    .map_err(WorkbenchError::Preset)?;
                self.status_message = "已恢复默认软件方案".to_string();
            }
        }
        if let Some(id) = created.as_ref().filter(|_| focus_created) {
            let profile = &self.document_store.draft.document.editable.graph.profiles[id];
            if CanonicalAgent::from_profile_name(&profile.name).is_none() {
                self.show_other_profiles = true;
            }
            self.selected_profile_id = Some(id.clone());
            self.selected_layer_id = profile.layer_order.first().cloned();
            self.normalize_surface_for_current_layer();
            self.sync_lighting_preview_after_document_change();
        }
        self.sync_six_layer_routing_context();
        let source_changed = self.sync_live_session_source();
        if needs_lighting_refresh && !source_changed {
            self.refresh_four_app_lighting();
        }
        self.sync_v070_session_sa_rgb();
        self.commit_runtime_update();
        Ok(created)
    }

    pub fn apply_backup_command(
        &mut self,
        cmd: BackupCommand,
    ) -> Result<Option<String>, WorkbenchError> {
        match cmd {
            BackupCommand::ExportPreset {
                profile_id,
                layer_id,
            } => {
                let exported = mi_model::preset::export(
                    &self.document_store.draft,
                    profile_id.as_deref(),
                    layer_id.as_deref(),
                )
                .map_err(WorkbenchError::Preset)?;
                self.last_exported_preset = Some(exported.clone());
                self.status_message = "已导出方案预设".to_string();
                self.commit_runtime_update();
                Ok(Some(exported))
            }
            BackupCommand::ImportPreset { text } => {
                let mut imported =
                    mi_model::preset::import(&text).map_err(WorkbenchError::Preset)?;
                imported.revision = self.document_store.draft.revision + 1;
                self.document_store
                    .update(|draft| {
                        *draft = imported;
                        Ok(())
                    })
                    .map_err(WorkbenchError::Storage)?;
                self.slot_role_overrides.clear();
                self.end_lighting_preview(LightingPreviewStopReason::ContextChanged);
                self.sync_routing_snapshot();
                self.prepare_desktop_profiles()?;
                self.show_other_profiles = true;
                self.v070_hardware.device_layer_override = None;
                self.ensure_selected_profile_visible();
                self.normalize_surface_for_current_layer();
                self.sync_lighting_preview_after_document_change();
                self.sync_v070_session_sa_rgb();
                self.status_message = "已导入方案预设".to_string();
                self.commit_runtime_update();
                Ok(None)
            }
            BackupCommand::ReturnToHostDocument => {
                self.document_store.return_to_host();
                self.slot_role_overrides.clear();
                self.sync_routing_snapshot();
                self.v070_hardware.device_layer_override = None;
                self.ensure_selected_profile_visible();
                self.normalize_surface_for_current_layer();
                self.sync_modal_for_layer_protection();
                self.end_lighting_preview(LightingPreviewStopReason::ContextChanged);
                self.sync_lighting_preview_after_document_change();
                self.sync_v070_session_sa_rgb();
                self.status_message = "已返回常用软件方案".to_string();
                self.commit_runtime_update();
                Ok(None)
            }
        }
    }

    pub(super) fn apply_locale_transition(&mut self, next_locale: mi_model::ResolvedLocale) {
        if let InspectorBodyProjection::Editable(prev) = &mut self.projection.inspector.body {
            prev.filtered_keycaps.clear();
            prev.available_categories.clear();
            prev.filtered_actions.clear();
        }
        self.action_category_filter =
            if mi_model::i18n::is_all_category_filter(&self.action_category_filter) {
                mi_model::i18n::all_category_label(next_locale).to_string()
            } else {
                mi_model::i18n::localize_category(&self.action_category_filter, next_locale)
            };
        self.radial_state.cancel();
    }

    pub fn dispatch_header_action(&mut self, action: HeaderAction) -> Result<(), WorkbenchError> {
        match action {
            HeaderAction::ConnectKeyboard => {
                if self.config.isolated {
                    self.status_message = "正在检测小键盘连接…".to_string();
                    self.commit_runtime_update();
                } else {
                    self.start_mac_usb_discovery_watcher();
                    if let Err(err) = self.connect_default_usb() {
                        self.status_message = err.to_string();
                        self.commit_runtime_update();
                    }
                }
                Ok(())
            }
            HeaderAction::ReturnToHostDocument => self
                .apply_backup_command(BackupCommand::ReturnToHostDocument)
                .map(|_| ()),
            HeaderAction::SetExecutionEnabled(enabled) => self.set_host_execution_enabled(enabled),
            HeaderAction::Undo => self.undo_draft(false),
            HeaderAction::Redo => self.undo_draft(true),
            HeaderAction::OpenAccessibilitySettings => {
                self.open_accessibility_settings();
                Ok(())
            }
            HeaderAction::RetryHostCleanup => {
                self.retry_host_cleanup();
                Ok(())
            }
            HeaderAction::OpenSettings => {
                self.refresh_accessibility_trusted();
                self.refresh_competing_input_app_running(true);
                self.status_menu_open = !self.status_menu_open;
                self.status_message = if self.status_menu_open {
                    "已打开高级设置".to_string()
                } else {
                    "已关闭高级设置".to_string()
                };
                self.commit_runtime_update();
                Ok(())
            }
            HeaderAction::SelectCandidateDevice { selector } => {
                self.select_candidate_device_from_ui(&selector)
            }
            HeaderAction::SetUiLanguage { language } => {
                let prev_locale = self.effective_locale();
                self.document_store
                    .set_ui_language(language)
                    .map_err(WorkbenchError::Storage)?;
                let next_locale = self.effective_locale();
                if next_locale != prev_locale {
                    self.apply_locale_transition(next_locale);
                }
                self.commit_runtime_update();
                Ok(())
            }
            HeaderAction::SyncSystemLocale {
                preferred_languages,
            } => {
                let prev_locale = self.effective_locale();
                self.config.system_locale =
                    mi_model::ResolvedLocale::from_bcp47_tags(&preferred_languages);
                let next_locale = self.effective_locale();
                if next_locale != prev_locale {
                    self.apply_locale_transition(next_locale);
                }
                self.commit_runtime_update();
                Ok(())
            }
            HeaderAction::SetSilentAtLogin { silent } => {
                self.document_store
                    .set_silent_at_login(silent)
                    .map_err(WorkbenchError::Storage)?;
                self.commit_runtime_update();
                Ok(())
            }
        }
    }

    pub fn dispatch_sidebar_action(&mut self, action: SidebarAction) -> Result<(), WorkbenchError> {
        match action {
            SidebarAction::SelectProfile(profile_id) => {
                self.select_and_activate_profile_at(&profile_id, self.update_now, true)
            }
            SidebarAction::BrowseProfile(profile_id) => self.browse_profile(&profile_id),
            SidebarAction::PreviewBoardLayer(layer) => self.preview_board_layer(layer),
            SidebarAction::PreviewUsbStartup => {
                self.preview_board_selection(BoardPreviewSelection::UsbStartup)
            }
            SidebarAction::ProvisionBoardLayers => self.provision_board_layers(),
            SidebarAction::RestoreBoardLayers => self.start_six_layer_restore(),
            SidebarAction::SetBoardLayerProfile { layer, profile_id } => {
                self.assign_board_layer(layer, profile_id)
            }
            SidebarAction::SetUsbStartupProfile(profile_id) => {
                self.set_usb_startup_profile(profile_id)
            }
            SidebarAction::ResetBoardLayerPlan => self.reset_board_layer_plan(),
            SidebarAction::SetProfileLocked(locked) => self.set_profile_locked(locked, true),
            SidebarAction::SetShowOtherProfiles(show) => {
                self.set_show_other_profiles(show);
                Ok(())
            }
            SidebarAction::SetUnifiedProfileMode(enabled) => self.set_unified_profile_mode(enabled),
            SidebarAction::SetSideButtonBehavior(behavior) => {
                self.set_side_button_behavior(&behavior)
            }
            SidebarAction::ToggleQuickSwitchProfile(profile_id) => {
                self.toggle_quick_switch_profile(&profile_id)
            }
            SidebarAction::Profile(cmd) => self.apply_profile_command(cmd),
            SidebarAction::Backup(cmd) => self.apply_backup_command(cmd).map(|_| ()),
        }
    }

    pub(crate) fn restore_default_layout(
        &mut self,
        pid: &str,
        lid: &str,
    ) -> Result<(), WorkbenchError> {
        self.require_awake()?;
        self.ensure_editable_target(pid, lid)?;
        let profile_name = &self.document_store.draft.document.editable.graph.profiles[pid].name;
        let mut template = Draft::default();
        mi_model::preset::install_agent_starter_profiles(&mut template)
            .map_err(WorkbenchError::Preset)?;

        let graph = &template.document.editable.graph;
        let template_layer = graph
            .profiles
            .values()
            .find(|p| &p.name == profile_name)
            .and_then(|p| p.layer_order.first())
            .and_then(|id| graph.layers.get(id));

        // A new custom layer has empty bindings and may lack joystick sectors.
        // Reset only controls that actually belong to this layer.
        self.document_store
            .update(|draft| {
                for slot in 0..20u32 {
                    let logical = format!("logical-{slot}");
                    if !draft.document.editable.graph.layers[lid]
                        .controls
                        .values()
                        .any(|b| b.logical_control == logical)
                    {
                        continue;
                    }
                    let action = template_layer
                        .and_then(|layer| {
                            layer
                                .controls
                                .values()
                                .find(|b| b.logical_control == logical)
                        })
                        .and_then(|b| b.action_id.as_ref())
                        .and_then(|id| graph.actions.get(id));
                    if let Some(action) = action {
                        draft.assign(&json!(pid), &json!(lid), slot, action.clone())?;
                    } else {
                        draft.unassign(&json!(pid), &json!(lid), slot)?;
                    }
                }
                let settings = template_layer.and_then(|layer| layer.control_settings.as_ref());
                if let Some(cs) = settings {
                    draft.set_control_settings(
                        pid,
                        lid,
                        mi_model::control_settings::ControlSettings {
                            joystick_mode: cs.joystick_mode.clone(),
                            active_sectors: cs.active_sectors,
                            encoder_hold_action_id: None,
                        },
                    )?;
                }
                if let Some(hold) = settings
                    .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                    .and_then(|id| graph.actions.get(id))
                {
                    draft.assign_encoder_hold(&json!(pid), &json!(lid), hold.clone())?;
                } else {
                    draft.unassign_encoder_hold(&json!(pid), &json!(lid))?;
                }
                Ok(())
            })
            .map_err(WorkbenchError::Storage)?;
        self.slot_role_overrides
            .retain(|(p, l, _), _| p != pid || l != lid);
        if self.selected_layer_id() == Some(lid) {
            let _ = self.apply_routing_operation(RoutingOperation::BottomRowLayout {
                layout: BottomRowLayout::Split,
            });
            self.keycap_overrides.retain(|(p, _), _| p != pid);
            self.bottom_row_layout = BottomRowLayout::Split;
            self.merge_wide_key.store(false, Ordering::SeqCst);
            self.normalize_surface_for_current_layer();
        }
        self.sync_six_layer_routing_context();
        let _ = self.maybe_sync_v070_active_profile_layer();
        self.refresh_four_app_lighting();
        self.commit_runtime_update();
        Ok(())
    }

    pub fn dispatch_session_strip_action(
        &mut self,
        action: SessionStripAction,
    ) -> Result<(), WorkbenchError> {
        self.require_awake()?;
        match action {
            SessionStripAction::ActivateSlot(slot_index) => {
                self.request_navigation_command(
                    NavigationCommand::Slot(slot_index),
                    None,
                    None,
                    "workbench".into(),
                    "session-strip".into(),
                );
                Ok(())
            }
            SessionStripAction::TogglePinSlot(slot_index) => {
                if slot_index >= SLOT_COUNT {
                    return Ok(());
                }
                let slot = self.active_slot_table().slot_table().slots()[slot_index].clone();
                let acks = self.lighting_arbiter.acknowledged_watermarks.clone();
                if slot.mode == mi_model::slot_table::SlotMode::Pinned {
                    self.active_slot_table_mut()
                        .unpin_slot(slot_index, &acks)
                        .map_err(WorkbenchError::Storage)?;
                } else if let Some(place) = slot.place {
                    self.active_slot_table_mut()
                        .pin_slot(
                            slot_index,
                            place,
                            slot.title,
                            slot.updated_at.unwrap_or(0),
                            &acks,
                        )
                        .map_err(WorkbenchError::Storage)?;
                }
                self.refresh_navigation_revision();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::JumpToSession(place) => {
                self.request_session_navigation(place);
                Ok(())
            }
            SessionStripAction::AcknowledgeAllCompleted => {
                let acks_before = &self.lighting_arbiter.acknowledged_watermarks;
                let to_ack: Vec<_> = self
                    .slot_table
                    .candidates()
                    .iter()
                    .chain(self.codex_slot_table.candidates().iter())
                    .chain(
                        self.session_navigation
                            .unified_slot_table
                            .candidates()
                            .iter(),
                    )
                    .chain(
                        self.session_navigation
                            .extra_inbox_feeds
                            .values()
                            .flat_map(|feed| feed.iter()),
                    )
                    .filter(|c| c.is_unacknowledged(acks_before) && !c.watermark.is_empty())
                    .map(|c| (c.place.clone(), c.watermark.clone()))
                    .collect();
                for (place, wm) in to_ack {
                    self.lighting_arbiter.acknowledge_slot(&place, wm);
                }
                let acks = self.lighting_arbiter.acknowledged_watermarks.clone();
                self.slot_table.refresh_with_watermarks(&acks);
                self.codex_slot_table.refresh_with_watermarks(&acks);
                if self.effective_unified_inbox() {
                    self.rebuild_unified_inbox_table();
                    self.sync_six_layer_routing_context();
                }
                self.refresh_navigation_revision();
                self.lighting_arbiter.settings_mut().manual_preview_phase = None;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::BindTopSixAsSessionKeys => {
                self.ensure_layer_editable()?;
                let (pid, lid) = self.require_selected_profile_and_layer()?;
                let catalog = mi_model::draft::actions();
                self.document_store
                    .update(|draft| {
                        for slot in 0..6u32 {
                            let target_id = format!("slot-open-{slot}");
                            let action = catalog
                                .iter()
                                .find(|a| a.id == target_id)
                                .cloned()
                                .ok_or_else(|| format!("未找到动作 {target_id}"))?;
                            draft.assign(&json!(pid), &json!(lid), slot, action)?;
                        }
                        Ok(())
                    })
                    .map_err(WorkbenchError::Storage)?;
                for slot in 0..6u32 {
                    self.slot_role_overrides
                        .remove(&(pid.clone(), lid.clone(), slot));
                    self.keycap_overrides.remove(&(pid.clone(), slot));
                }
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::RestoreDefaultLayout => {
                let (pid, lid) = self.require_selected_profile_and_layer()?;
                self.restore_default_layout(&pid, &lid)
            }
            SessionStripAction::ToggleLightingPopover => {
                let settings = self.lighting_arbiter.settings_mut();
                settings.is_open = !settings.is_open;
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetLightingEnabled(enabled) => {
                self.lighting_arbiter.settings_mut().lighting_enabled = enabled;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetAutoSessionColor(auto_col) => {
                self.lighting_arbiter.settings_mut().session_lighting_linked = auto_col;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetOnlyGlowOnAttentionOrCompleted(only_done) => {
                self.lighting_arbiter
                    .settings_mut()
                    .only_glow_on_attention_or_completed = only_done;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetGlowOnWorking(glow_working) => {
                self.lighting_arbiter
                    .settings_mut()
                    .glow_on_working_sessions = glow_working;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetAmbientColor(preset) => {
                self.lighting_arbiter.settings_mut().ambient_color = preset;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetWorkingColor(preset) => {
                self.lighting_arbiter.settings_mut().working_color = preset;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetBrightnessPreset(preset) => {
                self.lighting_arbiter.settings_mut().set_brightness(preset);
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetAutoOffTimeout(preset) => {
                self.lighting_arbiter.settings_mut().auto_off_timeout = preset;
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::TriggerTestLighting(phase) => {
                if self.is_active_lighting_protected() {
                    return Err(WorkbenchError::ProtectedLayerLocked);
                }
                self.lighting_arbiter.settings_mut().manual_preview_phase = phase;
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetUnifiedInboxMode(enabled) => {
                self.document_store
                    .set_unified_inbox_mode(enabled)
                    .map_err(WorkbenchError::Storage)?;
                if enabled && self.effective_unified_inbox() {
                    self.rebuild_unified_inbox_table();
                    self.status_message = "已启用跨应用统一收件箱模式".to_string();
                } else if !enabled {
                    self.session_navigation
                        .unified_slot_table
                        .set_intent_bound_agent(None);
                    self.cancel_encoder_model_picker();
                    self.status_message = "已关闭跨应用统一收件箱模式".to_string();
                } else {
                    self.status_message =
                        "已保存统一收件箱偏好（单方案模式启用后生效）".to_string();
                }
                self.sync_six_layer_routing_context();
                self.sync_live_session_source();
                self.refresh_navigation_revision();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
            SessionStripAction::SetIntentBoundAgent(slug_opt) => {
                let parsed = match slug_opt.as_deref() {
                    None => None,
                    Some(raw) => Some(
                        crate::agent_inbox_bus::parse_canonical_agent_slug(raw).ok_or_else(
                            || WorkbenchError::Routing(format!("未知的目标代理标识：{raw}")),
                        )?,
                    ),
                };
                self.session_navigation
                    .unified_slot_table
                    .set_intent_bound_agent(parsed);
                self.cancel_encoder_model_picker();
                self.sync_six_layer_routing_context();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
                Ok(())
            }
        }
    }

    pub fn dispatch_status_menu_action(
        &mut self,
        action: StatusMenuAction,
    ) -> Result<(), WorkbenchError> {
        match action {
            StatusMenuAction::ActivateFavoriteSlot(slot) => {
                let pid = self
                    .pinned_favorites
                    .slot(slot)
                    .map(str::to_string)
                    .ok_or_else(|| WorkbenchError::Routing("该常用格未绑定方案".to_string()))?;
                self.select_and_activate_profile_at(&pid, self.update_now, true)
            }
            StatusMenuAction::PinFavoriteSlot { slot, profile_id } => {
                if !self
                    .document_store
                    .draft
                    .document
                    .editable
                    .graph
                    .profiles
                    .contains_key(&profile_id)
                {
                    return Err(WorkbenchError::NotFound("Profile 不存在".to_string()));
                }
                self.pinned_favorites.assign_or_swap(slot, profile_id);
                self.commit_runtime_update();
                Ok(())
            }
            StatusMenuAction::SelectProfile(profile_id) => {
                self.select_and_activate_profile_at(&profile_id, self.update_now, true)
            }
            StatusMenuAction::SelectCandidateDevice { selector } => {
                self.select_candidate_device_from_ui(&selector)
            }
            StatusMenuAction::SetHostExecutionEnabled(enabled) => {
                self.set_host_execution_enabled(enabled)
            }
            StatusMenuAction::SetProfileLocked(locked) => self.set_profile_locked(locked, false),
            StatusMenuAction::OpenAccessibilitySettings => {
                self.open_accessibility_settings();
                Ok(())
            }
            StatusMenuAction::RetryHostCleanup => {
                self.retry_host_cleanup();
                Ok(())
            }
            StatusMenuAction::SetRadialMenuEnabled(enabled) => {
                self.set_radial_menu_enabled(enabled);
                Ok(())
            }
            StatusMenuAction::SetRadialConfirmMode(mode) => {
                self.set_radial_confirm_mode(mode);
                Ok(())
            }
            StatusMenuAction::ApplyRadialPreset(preset) => {
                self.apply_radial_preset(preset);
                Ok(())
            }
            StatusMenuAction::ToggleCheatSheet => {
                self.dispatch_overlay_action(HostOverlayAction::ToggleCheatSheet)
            }
            StatusMenuAction::StagePresetImportBytes(bytes) => {
                let envelope = match PresetFileEnvelope::from_bytes(&bytes) {
                    Ok(env) => env,
                    Err(msg) => {
                        self.status_message = msg.clone();
                        self.preset_transfer_error = Some(msg.clone());
                        self.pending_preset_import = None;
                        self.commit_runtime_update();
                        return Err(WorkbenchError::Preset(msg));
                    }
                };
                let parsed = match mi_model::preset::import(&envelope.raw_utf8) {
                    Ok(draft) => draft,
                    Err(msg) => {
                        self.status_message = msg.clone();
                        self.preset_transfer_error = Some(msg.clone());
                        self.pending_preset_import = None;
                        self.commit_runtime_update();
                        return Err(WorkbenchError::Preset(msg));
                    }
                };
                let graph = &parsed.document.editable.graph;
                let name = graph
                    .profile_order
                    .first()
                    .and_then(|pid| graph.profiles.get(pid))
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "预设方案".to_string());
                let scope = parsed
                    .document
                    .origin
                    .get("preset_scope")
                    .and_then(|v| v.as_str())
                    .unwrap_or("document")
                    .to_string();
                let contains_complete_archive = parsed
                    .document
                    .origin
                    .get("preset_metadata")
                    .and_then(|m| m.get("source_archive"))
                    .and_then(|v| v.as_str())
                    == Some("complete");
                self.pending_preset_import = Some(PendingPresetImportPreview {
                    raw_text: envelope.raw_utf8,
                    name,
                    scope,
                    contains_complete_archive,
                    profile_count: graph.profiles.len(),
                    layer_count: graph.layers.len(),
                    action_count: graph.actions.len(),
                });
                self.preset_transfer_error = None;
                self.commit_runtime_update();
                Ok(())
            }
            StatusMenuAction::ConfirmStagedPresetImport => {
                let Some(staged) = self.pending_preset_import.take() else {
                    let msg = "没有待确认的预设导入".to_string();
                    self.preset_transfer_error = Some(msg.clone());
                    self.commit_runtime_update();
                    return Err(WorkbenchError::Preset(msg));
                };
                self.preset_transfer_error = None;
                self.apply_backup_command(BackupCommand::ImportPreset {
                    text: staged.raw_text,
                })?;
                Ok(())
            }
            StatusMenuAction::CancelStagedPresetImport => {
                self.pending_preset_import = None;
                self.preset_transfer_error = None;
                self.commit_runtime_update();
                Ok(())
            }
            StatusMenuAction::RequestPresetExport(scope) => {
                self.pending_preset_export_scope = Some(scope);
                self.preset_transfer_error = None;
                self.commit_runtime_update();
                Ok(())
            }
            StatusMenuAction::ConfirmPresetExport => {
                let Some(scope) = self.pending_preset_export_scope.take() else {
                    let msg = "没有待确认的预设导出范围".to_string();
                    self.preset_transfer_error = Some(msg.clone());
                    self.commit_runtime_update();
                    return Err(WorkbenchError::Preset(msg));
                };
                let (profile_id, layer_id) = match scope {
                    PresetExportScope::Document => (None, None),
                    PresetExportScope::Profile => (self.selected_profile_id.clone(), None),
                    PresetExportScope::Layer => (
                        self.selected_profile_id.clone(),
                        self.selected_layer_id.clone(),
                    ),
                };
                self.preset_transfer_error = None;
                self.apply_backup_command(BackupCommand::ExportPreset {
                    profile_id,
                    layer_id,
                })?;
                Ok(())
            }
            StatusMenuAction::CancelPresetExport => {
                self.pending_preset_export_scope = None;
                self.preset_transfer_error = None;
                self.commit_runtime_update();
                Ok(())
            }
            StatusMenuAction::OpenMainWorkbenchWindow => {
                self.workbench_window_visible = true;
                self.set_main_workbench_window_active(true);
                self.status_message = "已打开主工作台窗口".to_string();
                self.commit_runtime_update();
                Ok(())
            }
        }
    }

    pub fn hud_visibility(&self) -> &HudVisibilityState {
        self.overlay_controller.visibility()
    }

    pub fn favorites_grid(&self) -> &PinnedFavoritesGrid {
        &self.pinned_favorites
    }

    pub fn radial_state(&self) -> &RadialMenuState {
        &self.radial_state
    }

    pub fn last_host_action_receipt(&self) -> Option<&HostActionReceipt> {
        self.last_host_action_receipt.as_ref()
    }

    pub fn dispatched_receipts(&self) -> &[HostActionReceipt] {
        &self.dispatched_receipts
    }
}
