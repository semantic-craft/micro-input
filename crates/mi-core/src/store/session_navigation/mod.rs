use super::projection::bundle_id_for_place;
pub(super) use super::state::sessions::*;
use super::*;
use mi_macos::HostOsDriver;
use std::sync::mpsc;
impl WorkbenchStore {
    pub fn activate_slot_with_revision(&mut self, slot_index: usize, revision: u64, binding: &str) {
        self.request_navigation_command(
            NavigationCommand::Slot(slot_index),
            Some(revision),
            None,
            "unified-inbox".into(),
            binding.into(),
        );
    }

    fn navigation_input_valid(&self, lease: &NavigationInputLease) -> bool {
        if !self.document_store.host_execution_enabled() {
            return false;
        }
        match lease {
            NavigationInputLease::SixLayer(generation, admission) => {
                self.six_layer_running.as_ref().is_some_and(|r| {
                    r.receiver.generation() == generation
                        && r.receiver.failure().is_none()
                        && r.admits_navigation(*admission)
                })
            }
            NavigationInputLease::Vendor(id) => self
                .device_session
                .as_ref()
                .is_some_and(|s| s.id == *id && !s.is_disconnected()),
        }
    }

    pub(super) fn navigation_foreground_changed(&mut self, bundle: Option<&str>) {
        if self.document_store.locked_profile_id().is_some()
            || self.foreground_bundle_id.as_deref() == bundle
            || (self.effective_unified_inbox() && self.session_navigation.pending.is_none())
        {
            return;
        }
        let expected = self
            .session_navigation
            .pending
            .as_ref()
            .is_some_and(|p| Some(bundle_id_for_place(&p.place)) == bundle);
        if !expected {
            self.cancel_session_navigation();
        }
    }

    #[cfg(test)]
    pub(super) fn update_navigation_catalog(&mut self, catalog: Option<NavigationCatalog>) {
        let source = catalog
            .as_ref()
            .map(|c| c.instance.source())
            .unwrap_or_else(|| self.desired_live_session_source());
        self.update_navigation_catalog_for_source(source, catalog);
    }

    pub(super) fn update_navigation_catalog_for_source(
        &mut self,
        source: LiveSessionSource,
        catalog: Option<NavigationCatalog>,
    ) {
        let changed_instance = self
            .session_navigation
            .catalog_for_source(source)
            .map(|c| &c.instance)
            != catalog.as_ref().map(|c| &c.instance);
        if changed_instance {
            self.cancel_session_navigation_for_source(source);
        }
        let mut ack_changed = false;
        if let Some((place, watermark)) = catalog
            .as_ref()
            .and_then(|c| c.frontmost_acknowledged.as_ref())
        {
            let target_in_flight = self
                .session_navigation
                .pending
                .as_ref()
                .is_some_and(|p| &p.place == place);
            if !target_in_flight
                && !watermark.is_empty()
                && self.lighting_arbiter.acknowledged_at(&place) != Some(watermark)
            {
                self.lighting_arbiter
                    .acknowledge_slot(place, watermark.clone());
                ack_changed = true;
            }
        }
        let acks_for_sort = self.lighting_arbiter.view().acknowledged_watermarks.clone();
        let candidates = catalog.as_ref().map(|c| {
            let mut ordered = c.candidates.clone();
            ordered.sort_by(|a, b| {
                a.effective_kind(&acks_for_sort)
                    .cmp(&b.effective_kind(&acks_for_sort))
                    .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
                    .then_with(|| a.place.target_id().cmp(&b.place.target_id()))
            });
            let pinned_slots = self.slot_table_for_source(source).slot_table().slots();
            ordered
                .into_iter()
                .enumerate()
                .filter(|(index, candidate)| {
                    *index < 24
                        || pinned_slots.iter().any(|slot| {
                            slot.mode == mi_model::slot_table::SlotMode::Pinned
                                && slot.place.as_ref() == Some(&candidate.place)
                        })
                })
                .map(|(_, candidate)| candidate)
                .collect::<Vec<_>>()
        });
        match source {
            LiveSessionSource::Antigravity => self.session_navigation.antigravity_catalog = catalog,
            LiveSessionSource::Codex => self.session_navigation.codex_catalog = catalog,
        }
        self.sync_active_navigation_catalog_mirror();
        if let Some(candidates) = candidates {
            if self.slot_table_for_source(source).candidates() != candidates.as_slice() {
                self.ingest_candidates_for_source(source, candidates);
            } else if ack_changed {
                let acks = self.lighting_arbiter.view().acknowledged_watermarks.clone();
                self.slot_table_for_source_mut(source)
                    .refresh_with_watermarks(&acks);
                if self.effective_unified_inbox() {
                    self.rebuild_unified_inbox_table();
                    self.sync_six_layer_routing_context();
                }
                self.refresh_navigation_revision();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
            } else {
                self.refresh_navigation_revision();
            }
        } else if !self.slot_table_for_source(source).candidates().is_empty()
            || self
                .slot_table_for_source(source)
                .slot_table()
                .slots()
                .iter()
                .any(|s| s.place.is_some() && s.mode != mi_model::slot_table::SlotMode::Pinned)
        {
            self.ingest_candidates_for_source(source, Vec::new());
        } else if ack_changed {
            let acks = self.lighting_arbiter.view().acknowledged_watermarks.clone();
            self.slot_table_for_source_mut(source)
                .refresh_with_watermarks(&acks);
            if self.effective_unified_inbox() {
                self.rebuild_unified_inbox_table();
                self.sync_six_layer_routing_context();
            }
            self.refresh_navigation_revision();
            self.refresh_four_app_lighting();
            self.commit_runtime_update();
        } else {
            self.refresh_navigation_revision();
        }
    }

    fn navigation_available(&self, place: &NavigationPlace) -> bool {
        if matches!(place, NavigationPlace::App { .. }) {
            return self.app_cache.resolve(bundle_id_for_place(place)).installed;
        }
        self.session_navigation
            .catalog_for_place(place)
            .is_some_and(|c| {
                !self.live_heartbeats.expired(c, false)
                    && matches!(
                        place,
                        NavigationPlace::Antigravity { .. } | NavigationPlace::Codex { .. }
                    )
                    && c.candidates.iter().any(|row| &row.place == place)
            })
    }

    pub(super) fn request_navigation_command(
        &mut self,
        command: NavigationCommand,
        revision: Option<u64>,
        input_generation: Option<NavigationInputLease>,
        profile: String,
        binding: String,
    ) {
        self.request_navigation_command_with_commit(
            command,
            revision,
            input_generation,
            profile,
            binding,
            true,
        );
    }

    pub(super) fn request_navigation_command_with_commit(
        &mut self,
        command: NavigationCommand,
        revision: Option<u64>,
        input_generation: Option<NavigationInputLease>,
        profile: String,
        binding: String,
        commit: bool,
    ) {
        self.request_navigation_command_for_source_with_commit(NavigationCommandRequest {
            command,
            intent_source: None,
            revision,
            input_generation,
            profile,
            binding,
            commit,
        });
    }

    pub(super) fn request_navigation_command_for_source_with_commit(
        &mut self,
        req: NavigationCommandRequest,
    ) {
        let NavigationCommandRequest {
            command,
            intent_source,
            revision,
            input_generation,
            profile,
            binding,
            commit,
        } = req;
        let unified_active = self.effective_unified_inbox();
        let target_source = intent_source.unwrap_or_else(|| self.source_for_profile_id(&profile));
        if !matches!(
            command,
            NavigationCommand::Back | NavigationCommand::Forward
        ) && revision.is_some_and(|rev| {
            let slots = self.session_navigation.dispatch.slots.lock().unwrap();
            let expected = if unified_active {
                slots.unified_revision
            } else {
                match intent_source {
                    Some(src) => slots.revision_for_source(src),
                    None => slots.revision,
                }
            };
            rev != expected
        }) {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_slots_changed",
                commit,
            );
            return;
        }
        let mut history = self.navigation_history.clone();
        let place = match command {
            NavigationCommand::Slot(index) if unified_active => self
                .session_navigation
                .unified_slot_table
                .slot_table()
                .slots()
                .get(index)
                .and_then(|s| s.place.clone()),
            NavigationCommand::Slot(index) => self
                .slot_table_for_source(target_source)
                .slot_table()
                .slots()
                .get(index)
                .and_then(|s| s.place.clone())
                .or_else(|| {
                    if self.config.isolated || target_source == LiveSessionSource::Codex {
                        return None;
                    }
                    let agent = self.projection_inputs().active_canonical_agent()?;
                    match agent {
                        CanonicalAgent::Antigravity
                        | CanonicalAgent::DeepseekHarness
                        | CanonicalAgent::Rex
                        | CanonicalAgent::Cursor => {
                            Some(NavigationPlace::app(agent.bundle_id().to_string()))
                        }
                        _ => None,
                    }
                }),
            NavigationCommand::Back => history.back(|p| self.navigation_available(p)),
            NavigationCommand::Forward => history.forward(|p| self.navigation_available(p)),
        };
        let Some(place) = place else {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_target_unavailable",
                commit,
            );
            return;
        };
        if unified_active && matches!(command, NavigationCommand::Slot(_)) {
            if self.session_navigation.pending.is_some() {
                self.navigation_rejected_with_commit(
                    &profile,
                    &binding,
                    "blocked:session_navigation_busy",
                    commit,
                );
                return;
            }
            if input_generation
                .as_ref()
                .is_some_and(|lease| !self.navigation_input_valid(lease))
            {
                self.navigation_rejected_with_commit(
                    &profile,
                    &binding,
                    "blocked:session_input_retired",
                    commit,
                );
                return;
            }
            if self.live_executor.has_unconfirmed_cleanup() {
                self.navigation_rejected_with_commit(
                    &profile,
                    &binding,
                    self.live_executor
                        .cleanup_reason()
                        .unwrap_or("宿主动作清理未确认"),
                    commit,
                );
                return;
            }
            let target_agent = crate::session_strip::agent_for_place(&place);
            self.session_navigation
                .unified_slot_table
                .set_intent_bound_agent(Some(target_agent));
            self.sync_six_layer_routing_context();
            self.cancel_encoder_model_picker();
        }
        if matches!(command, NavigationCommand::Slot(_)) {
            history.visit(place.clone());
        }
        self.begin_session_navigation_with_commit(
            place,
            history,
            input_generation,
            profile,
            binding,
            commit,
        );
    }

    pub(super) fn request_session_navigation(&mut self, place: NavigationPlace) {
        if self.effective_unified_inbox() {
            let target_agent = crate::session_strip::agent_for_place(&place);
            self.session_navigation
                .unified_slot_table
                .set_intent_bound_agent(Some(target_agent));
            self.sync_six_layer_routing_context();
            self.cancel_encoder_model_picker();
        }
        let mut history = self.navigation_history.clone();
        history.visit(place.clone());
        self.begin_session_navigation_with_commit(
            place,
            history,
            None,
            "workbench".into(),
            "session-strip".into(),
            true,
        );
    }

    fn navigation_rejected_with_commit(
        &mut self,
        profile: &str,
        binding: &str,
        detail: &str,
        commit: bool,
    ) {
        let localized =
            crate::i18n::localize_managed_error_detail(detail, mi_model::ResolvedLocale::ZhHans);
        self.status_message = format!("会话未切换 · {localized}");
        let receipt = navigation_receipt(profile, binding, "", "blocked", detail);
        self.update_host_caution_from_receipt(&receipt, self.update_now);
        self.record_host_action_receipt(receipt);
        if commit {
            self.commit_runtime_update();
        }
    }

    fn begin_session_navigation_with_commit(
        &mut self,
        place: NavigationPlace,
        history: NavigationHistory,
        input_generation: Option<NavigationInputLease>,
        profile: String,
        binding: String,
        commit: bool,
    ) {
        if self.config.isolated && !self.has_navigation_test_worker() {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:isolated_navigation_unavailable",
                commit,
            );
            return;
        }
        if self.session_navigation.pending.is_some() {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_navigation_busy",
                commit,
            );
            return;
        }
        if !self.navigation_available(&place) {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_target_stale_or_unsupported",
                commit,
            );
            return;
        }
        if input_generation
            .as_ref()
            .is_some_and(|lease| !self.navigation_input_valid(lease))
        {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_input_retired",
                commit,
            );
            return;
        }
        if self.live_executor.has_unconfirmed_cleanup() {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                self.live_executor
                    .cleanup_reason()
                    .unwrap_or("宿主动作清理未确认"),
                commit,
            );
            return;
        }
        let target_catalog = self.session_navigation.catalog_for_place(&place);
        let watermark = target_catalog
            .and_then(|catalog| catalog.candidates.iter().find(|row| row.place == place))
            .map(|c| c.watermark.clone())
            .unwrap_or_default();
        let instance = target_catalog.map(|c| c.instance.clone());
        let project_id = match &place {
            NavigationPlace::Antigravity {
                conversation_id, ..
            } => target_catalog
                .and_then(|c| c.project_ids.get(conversation_id))
                .cloned(),
            _ => None,
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let (tx, result) = mpsc::sync_channel(1);
        self.session_navigation.pending = Some(PendingNavigation {
            place: place.clone(),
            acknowledged_at_request: self.lighting_arbiter.acknowledged_at(&place).cloned(),
            watermark,
            instance: instance.clone(),
            history,
            history_base: self.navigation_history.clone(),
            input_generation,
            cancelled: cancelled.clone(),
            result,
            profile,
            binding,
        });
        #[cfg(test)]
        if let Some(worker) = self.session_navigation.test_worker.take() {
            worker(place, tx);
            return;
        }
        let executor = Arc::clone(&self.live_executor);
        let wake_inbox = self.hardware_event_tx.clone();
        std::thread::spawn(move || {
            let result = executor.with_serialized_host_effect(
                || !cancelled.load(Ordering::Acquire),
                |driver| {
                    execute_navigation(
                        driver,
                        &place,
                        instance.as_ref(),
                        project_id.as_deref(),
                        &cancelled,
                    )
                    .map(|()| place.clone())
                },
            );
            let _ = tx.send(result);
            wake_inbox.notify_wake();
        });
        self.status_message = "正在切换会话，等待目标回读…".into();
        if commit {
            self.commit_runtime_update();
        }
    }

    fn has_navigation_test_worker(&self) -> bool {
        #[cfg(test)]
        {
            self.session_navigation.test_worker.is_some()
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    #[cfg(test)]
    pub(super) fn poll_session_navigation(&mut self) -> bool {
        self.poll_session_navigation_with_commit(true)
    }

    pub(super) fn poll_session_navigation_with_commit(&mut self, commit: bool) -> bool {
        let mut dirty = false;
        for source in [LiveSessionSource::Antigravity, LiveSessionSource::Codex] {
            if self
                .session_navigation
                .catalog_for_source(source)
                .is_some_and(|c| self.live_heartbeats.expired(c, true))
            {
                self.update_navigation_catalog_for_source(source, None);
                dirty = true;
            }
        }
        while let Ok(intent) = self.session_navigation.intents.try_recv() {
            self.session_navigation.queued_intents.push_back(intent);
        }
        let intents: Vec<_> = std::mem::take(&mut self.session_navigation.queued_intents)
            .into_iter()
            .collect();
        for intent in intents {
            let current_input = self.six_layer_running.as_ref().is_some_and(|r| {
                r.receiver.generation() == intent.input_generation
                    && r.receiver.failure().is_none()
                    && r.admits_navigation(intent.admission)
            });
            if current_input
                && intent.received_at.elapsed() < Duration::from_secs(2)
                && self.system_lifecycle == SystemLifecycle::Awake
            {
                self.request_navigation_command_for_source_with_commit(NavigationCommandRequest {
                    command: intent.command,
                    intent_source: intent.source,
                    revision: Some(intent.revision),
                    input_generation: Some(NavigationInputLease::SixLayer(
                        intent.input_generation,
                        intent.admission,
                    )),
                    profile: intent.profile,
                    binding: intent.binding,
                    commit: false,
                });
                dirty = true;
            }
        }
        let invalid_input = self
            .session_navigation
            .pending
            .as_ref()
            .and_then(|p| p.input_generation.as_ref())
            .is_some_and(|lease| !self.navigation_input_valid(lease));
        if invalid_input {
            self.cancel_session_navigation();
            dirty = true;
        }
        let result =
            self.session_navigation
                .pending
                .as_ref()
                .and_then(|p| match p.result.try_recv() {
                    Ok(result) => Some(result),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Some(Err("unconfirmed:session_worker_ended".into()))
                    }
                    Err(mpsc::TryRecvError::Empty) => None,
                });
        if let Some(result) = result {
            let pending = self.session_navigation.pending.take().unwrap();
            let current_instance = self
                .session_navigation
                .catalog_for_place(&pending.place)
                .map(|c| &c.instance);
            let confirmed = self.navigation_history == pending.history_base
                && !pending.cancelled.load(Ordering::Acquire)
                && self.system_lifecycle == SystemLifecycle::Awake
                && result
                    .as_ref()
                    .is_ok_and(|selected| selected == &pending.place)
                && (matches!(pending.place, NavigationPlace::App { .. })
                    || (current_instance == pending.instance.as_ref()
                        && self.navigation_available(&pending.place)));
            let (outcome, detail) = if confirmed {
                if !pending.watermark.is_empty()
                    && self.lighting_arbiter.acknowledged_at(&pending.place)
                        == pending.acknowledged_at_request.as_ref()
                {
                    self.lighting_arbiter
                        .acknowledge_slot(&pending.place, pending.watermark);
                }
                self.navigation_history = pending.history;
                let acks = self.lighting_arbiter.view().acknowledged_watermarks.clone();
                self.slot_table.refresh_with_watermarks(&acks);
                self.codex_slot_table.refresh_with_watermarks(&acks);
                if self.effective_unified_inbox() {
                    self.rebuild_unified_inbox_table();
                    self.sync_six_layer_routing_context();
                }
                self.refresh_navigation_revision();
                self.refresh_four_app_lighting();
                (
                    if self.config.isolated {
                        "simulated"
                    } else {
                        "executed"
                    },
                    "session_selection_confirmed".to_string(),
                )
            } else {
                (
                    "unconfirmed",
                    result
                        .err()
                        .unwrap_or_else(|| "session_navigation_retired".into()),
                )
            };
            let localized = crate::i18n::localize_managed_error_detail(
                &detail,
                mi_model::ResolvedLocale::ZhHans,
            );
            self.status_message = format!(
                "{} · {localized}",
                if confirmed {
                    "已切换会话"
                } else {
                    "会话未确认"
                }
            );
            let receipt = navigation_receipt(
                &pending.profile,
                &pending.binding,
                &pending.place.target_id(),
                outcome,
                &detail,
            );
            self.update_host_caution_from_receipt(&receipt, self.update_now);
            self.record_host_action_receipt(receipt);
            dirty = true;
        }
        if dirty && commit {
            self.commit_runtime_update();
            return false;
        }
        dirty
    }
}

fn navigation_receipt(
    profile: &str,
    binding: &str,
    target: &str,
    outcome: &str,
    detail: &str,
) -> HostActionReceipt {
    HostActionReceipt {
        action_type: "session_navigation".into(),
        profile_id: profile.into(),
        binding_id: binding.into(),
        target: target.into(),
        outcome: outcome.into(),
        detail: detail.into(),
        text_byte_len: None,
        timestamp_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
    }
}

fn execute_navigation(
    driver: &impl HostOsDriver,
    place: &NavigationPlace,
    instance: Option<&CatalogInstance>,
    project_id: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("blocked:session_navigation_retired".into());
    }
    match place {
        NavigationPlace::App { bundle_id } => driver.open_application(bundle_id),
        NavigationPlace::Antigravity {
            conversation_id,
            workspace_path,
        } => {
            let Some(CatalogInstance::Antigravity(instance)) = instance else {
                return Err("blocked:session_catalog_unavailable".into());
            };
            let validate = || {
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                let catalog = poll_antigravity_daemon_candidates_with_frontmost(
                    &mut BTreeSet::new(),
                    &mut BTreeMap::new(),
                    false,
                )
                .ok_or("blocked:session_catalog_unavailable")?;
                if catalog.instance != CatalogInstance::Antigravity(instance.clone())
                    || !catalog.candidates.iter().any(|row| &row.place == place)
                {
                    return Err("blocked:session_instance_or_workspace_changed".into());
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                Ok(())
            };
            if !driver
                .frontmost_bundle_id()
                .is_some_and(|front| front.eq_ignore_ascii_case("com.google.antigravity"))
            {
                validate()?;
                driver.open_application("com.google.antigravity")?;
            }
            mi_macos::session_navigation::navigate_antigravity_session_for_ports(
                instance.pid,
                instance.ui_ports(),
                conversation_id,
                workspace_path,
                project_id,
                validate,
                || !cancelled.load(Ordering::Acquire),
            )
        }
        NavigationPlace::Codex {
            thread_id, host_id, ..
        } => {
            let _ = driver;
            let Some(CatalogInstance::Codex { codex_home }) = instance else {
                return Err("blocked:session_catalog_unavailable".into());
            };
            let validate = || {
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                let observations = mi_macos::observe_codex_threads(codex_home, 64)
                    .map_err(|err| format!("blocked:session_catalog_unavailable:{err}"))?;
                let catalog = codex_observations_to_catalog(codex_home.clone(), &observations);
                if !catalog.candidates.iter().any(|row| &row.place == place) {
                    return Err("blocked:session_instance_or_workspace_changed".into());
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                Ok(())
            };
            mi_macos::navigate_codex_session(codex_home, thread_id, host_id, validate, || {
                !cancelled.load(Ordering::Acquire)
            })
        }
        _ => Err("blocked:session_navigation_unsupported".into()),
    }
}

#[cfg(test)]
pub(super) fn workspace_from_summary(summary: &Value) -> Option<String> {
    let metadata = summary.get("trajectoryMetadata");
    let mut workspaces = BTreeSet::new();
    for source in [
        summary.get("workspaces"),
        metadata.and_then(|m| m.get("workspaces")),
    ]
    .into_iter()
    .flatten()
    {
        for workspace in source.as_array()? {
            let fields: Vec<_> = ["workspaceFolderAbsolutePath", "workspaceFolderAbsoluteUri"]
                .into_iter()
                .filter_map(|key| workspace.get(key).and_then(Value::as_str))
                .collect();
            if fields.is_empty() {
                return None;
            }
            for raw in fields {
                workspaces.insert(normalize_workspace_path(raw)?);
            }
        }
    }
    if let Some(uris) = metadata.and_then(|m| m.get("workspaceUris")) {
        for uri in uris.as_array()? {
            workspaces.insert(normalize_workspace_path(uri.as_str()?)?);
        }
    }
    if workspaces.len() == 1 {
        workspaces.into_iter().next()
    } else {
        None
    }
}

#[cfg(test)]
mod tests;

impl WorkbenchStore {
    pub(crate) fn sync_live_session_source(&mut self) -> bool {
        let desired = self.desired_live_session_source();
        let (changed, codex_waker) = {
            let (lock, cvar) = &*self.live_session_source;
            let mut guard = lock.lock().unwrap();
            if guard.source == desired {
                (false, None)
            } else {
                guard.source = desired;
                guard.generation = guard.generation.wrapping_add(1);
                cvar.notify_all();
                (true, guard.codex_waker.clone())
            }
        };
        if let Some(waker) = codex_waker {
            let _ = waker.wake();
        }
        if !changed {
            return false;
        }
        self.sync_active_navigation_catalog_mirror();
        self.refresh_navigation_revision();
        self.refresh_four_app_lighting();
        self.commit_runtime_update();
        true
    }

    pub fn ingest_inbox_feed(
        &mut self,
        agent: CanonicalAgent,
        candidates: Vec<FourAppLiveCandidate>,
    ) {
        match agent {
            CanonicalAgent::Antigravity => {
                self.ingest_candidates_for_source(LiveSessionSource::Antigravity, candidates);
            }
            CanonicalAgent::Codex => {
                self.ingest_candidates_for_source(LiveSessionSource::Codex, candidates);
            }
            other => {
                if candidates.is_empty() {
                    self.session_navigation.extra_inbox_feeds.remove(&other);
                } else {
                    self.session_navigation
                        .extra_inbox_feeds
                        .insert(other, candidates);
                }
                if self.effective_unified_inbox() {
                    self.rebuild_unified_inbox_table();
                    self.sync_six_layer_routing_context();
                    self.refresh_navigation_revision();
                    self.refresh_four_app_lighting();
                    self.commit_runtime_update();
                }
            }
        }
    }

    pub fn ingest_candidates_for_source(
        &mut self,
        source: LiveSessionSource,
        candidates: Vec<FourAppLiveCandidate>,
    ) {
        let acks = self.lighting_arbiter.view().acknowledged_watermarks.clone();
        self.slot_table_for_source_mut(source)
            .update_candidates(candidates, &acks);
        if self.effective_unified_inbox() {
            self.rebuild_unified_inbox_table();
            self.sync_six_layer_routing_context();
        }
        self.refresh_navigation_revision();
        self.refresh_four_app_lighting();
        self.commit_runtime_update();
    }

    pub fn ingest_four_app_candidates(&mut self, candidates: Vec<FourAppLiveCandidate>) {
        let default_source = self.desired_live_session_source();
        if candidates.is_empty() {
            self.ingest_candidates_for_source(default_source, candidates);
            return;
        }
        let source_for = |place: &NavigationPlace| match place {
            NavigationPlace::Codex { .. } => LiveSessionSource::Codex,
            NavigationPlace::Antigravity { .. } => LiveSessionSource::Antigravity,
            _ => default_source,
        };
        let all_codex = candidates
            .iter()
            .all(|c| source_for(&c.place) == LiveSessionSource::Codex);
        let none_codex = candidates
            .iter()
            .all(|c| source_for(&c.place) != LiveSessionSource::Codex);
        if all_codex {
            self.ingest_candidates_for_source(LiveSessionSource::Codex, candidates);
        } else if none_codex {
            self.ingest_candidates_for_source(LiveSessionSource::Antigravity, candidates);
        } else {
            let (codex_cands, ag_cands): (Vec<_>, Vec<_>) = candidates
                .into_iter()
                .partition(|c| source_for(&c.place) == LiveSessionSource::Codex);
            let acks = self.lighting_arbiter.view().acknowledged_watermarks.clone();
            self.codex_slot_table.update_candidates(codex_cands, &acks);
            self.slot_table.update_candidates(ag_cands, &acks);
            if self.effective_unified_inbox() {
                self.rebuild_unified_inbox_table();
                self.sync_six_layer_routing_context();
            }
            self.refresh_navigation_revision();
            self.refresh_four_app_lighting();
            self.commit_runtime_update();
        }
    }
}
