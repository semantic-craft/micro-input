use super::*;

impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    fn active_picker_state(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
        identity: &ManagedWindowIdentity,
    ) -> Option<bool> {
        let Ok(mut guard) = self.active_picker_target.lock() else {
            return None;
        };
        let active = guard.as_ref()?;
        if active.updated_at.elapsed() >= MODEL_PICKER_FALLBACK_TTL {
            *guard = None;
            return None;
        }
        (active.kind == kind
            && active.adapter == adapter
            && active.container == identity.container())
        .then_some(active.ax_open_confirmed)
    }

    fn effective_popup_state(
        &self,
        window: &ManagedWindow,
        adapter: ManagedAdapter,
    ) -> Result<ObservedModelPickerPopupState, String> {
        match observe_model_picker_popup_state(window, adapter)? {
            ObservedModelPickerPopupState::Open => Ok(ObservedModelPickerPopupState::Open),
            ObservedModelPickerPopupState::Closed => {
                let has_focused_editable = window.controls.iter().any(|c| c.editable && c.focused);
                if adapter == ManagedAdapter::Codex
                    && self.active_picker_state(ActivePickerKind::Model, adapter, &window.identity)
                        == Some(false)
                    && !has_focused_editable
                {
                    Ok(ObservedModelPickerPopupState::Unknown)
                } else {
                    Ok(ObservedModelPickerPopupState::Closed)
                }
            }
            ObservedModelPickerPopupState::Unknown => Ok(ObservedModelPickerPopupState::Unknown),
        }
    }

    fn active_picker_trigger(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
    ) -> Option<(ManagedWindowIdentity, u64)> {
        let Ok(mut guard) = self.active_picker_target.lock() else {
            return None;
        };
        let active = guard.as_ref()?;
        if active.updated_at.elapsed() >= MODEL_PICKER_FALLBACK_TTL {
            *guard = None;
            return None;
        }
        if active.kind == kind && active.adapter == adapter && active.ax_open_confirmed {
            active.trigger_id.map(|id| (active.target.clone(), id))
        } else {
            None
        }
    }

    fn refresh_active_picker_target(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
        identity: &ManagedWindowIdentity,
    ) {
        if let Ok(mut guard) = self.active_picker_target.lock() {
            if let Some(active) = guard.as_mut() {
                if active.updated_at.elapsed() >= MODEL_PICKER_FALLBACK_TTL {
                    *guard = None;
                } else if active.kind == kind
                    && active.adapter == adapter
                    && active.container == identity.container()
                {
                    active.updated_at = Instant::now();
                }
            }
        }
    }

    fn record_active_picker_target(
        &self,
        kind: ActivePickerKind,
        adapter: ManagedAdapter,
        identity: &ManagedWindowIdentity,
        ax_open_confirmed: bool,
        trigger_id: Option<u64>,
    ) {
        if let Ok(mut guard) = self.active_picker_target.lock() {
            *guard = Some(ActivePickerTarget {
                kind,
                adapter,
                target: identity.clone(),
                container: identity.container(),
                updated_at: Instant::now(),
                ax_open_confirmed,
                trigger_id,
            });
        }
    }

    fn clear_active_picker_target(&self) {
        if let Ok(mut guard) = self.active_picker_target.lock() {
            *guard = None;
        }
    }

    fn press_subagent_trigger_in_window(
        provider: &mut P,
        window: &ManagedWindow,
        trigger: &ManagedControl,
    ) -> Result<(ManagedWindowIdentity, bool, Option<u64>), String> {
        let trigger_id = trigger.id;
        let initial_expanded = trigger.expanded;
        let is_popup = trigger.role == "AXPopUpButton";
        provider.activate_window(&window.identity)?;
        let confirmed = if initial_expanded == Some(true) {
            true
        } else {
            provider.press(&window.identity, trigger_id)?;
            if is_popup && initial_expanded == Some(false) {
                confirm_popup_expansion_with_reason(
                    provider,
                    &window.identity,
                    trigger_id,
                    Duration::from_millis(250),
                    "subagent_picker_open_readback",
                )?
            } else {
                false
            }
        };
        Ok((
            window.identity.clone(),
            confirmed,
            is_popup.then_some(trigger_id),
        ))
    }

    fn open_subagent_picker_in_window(
        &self,
        provider: &mut P,
        adapter: ManagedAdapter,
        window: ManagedWindow,
    ) -> Result<(ManagedWindowIdentity, bool, Option<u64>, SubagentOpenResult), String> {
        match adapter {
            ManagedAdapter::Antigravity => {
                if let Some(trigger) =
                    select_latest_subagent_trigger(&window, ag::is_subagent_popup_trigger, None)
                {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                let full_window = if window.identity.scope_id == 0 {
                    window
                } else {
                    capture(
                        provider,
                        adapter,
                        CaptureScope::FullWindow,
                        InteractiveBringToFront,
                    )?
                };
                if let Some(trigger) = select_latest_subagent_trigger(
                    &full_window,
                    ag::is_subagent_popup_trigger,
                    None,
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &full_window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                if let Some(overview_btn) = full_window.controls.iter().rfind(|c| {
                    c.enabled
                        && c.pressable
                        && c.role == "AXButton"
                        && ag::is_overview_subagents_button(&c.label)
                }) {
                    provider.activate_window(&full_window.identity)?;
                    provider.press(&full_window.identity, overview_btn.id)?;
                    return Ok((
                        full_window.identity,
                        false,
                        None,
                        SubagentOpenResult::OpenedDirectly,
                    ));
                }
                if let Some(open_btn) = full_window.controls.iter().rfind(|c| {
                    c.enabled
                        && c.pressable
                        && c.role == "AXButton"
                        && ag::is_open_subagent_button(&c.label)
                }) {
                    provider.activate_window(&full_window.identity)?;
                    provider.press(&full_window.identity, open_btn.id)?;
                    return Ok((
                        full_window.identity,
                        false,
                        None,
                        SubagentOpenResult::OpenedDirectly,
                    ));
                }
                Err(blocked("subagent_picker_unavailable"))
            }
            ManagedAdapter::Dsh => {
                if let Some(trigger) = select_latest_subagent_trigger(
                    &window,
                    is_dsh_subagent_picker_trigger,
                    Some(is_dsh_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                if window.identity.scope_id == 0 {
                    return Err(blocked("subagent_picker_unavailable"));
                }
                let full_window = capture(
                    provider,
                    adapter,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?;
                if let Some(trigger) = select_latest_subagent_trigger(
                    &full_window,
                    is_dsh_subagent_picker_trigger,
                    Some(is_dsh_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &full_window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                Err(blocked("subagent_picker_unavailable"))
            }
            ManagedAdapter::Codex => {
                if let Some(trigger) = select_latest_subagent_trigger(
                    &window,
                    is_codex_subagent_picker_trigger,
                    Some(is_codex_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                if window.identity.scope_id == 0 {
                    return Err(blocked("subagent_picker_unavailable"));
                }
                let full_window = capture(
                    provider,
                    adapter,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?;
                if let Some(trigger) = select_latest_subagent_trigger(
                    &full_window,
                    is_codex_subagent_picker_trigger,
                    Some(is_codex_subagent_picker_trigger),
                ) {
                    let (id, confirmed, trigger_id) =
                        Self::press_subagent_trigger_in_window(provider, &full_window, trigger)?;
                    return Ok((id, confirmed, trigger_id, SubagentOpenResult::PopupOpened));
                }
                Err(blocked("subagent_picker_unavailable"))
            }
            ManagedAdapter::GrokBot => Err(blocked("subagent_picker_unavailable")),
        }
    }

    fn open_model_picker_in_window(
        &self,
        provider: &mut P,
        adapter: ManagedAdapter,
        window: ManagedWindow,
    ) -> Result<(ManagedWindowIdentity, bool, Option<u64>), String> {
        match adapter {
            ManagedAdapter::Antigravity => {
                if let Some(trigger) =
                    select_unique_model_trigger(&window, ag::is_model_picker_trigger)?
                {
                    let trigger_id = trigger.id;
                    let is_popup = trigger.role == "AXPopUpButton";
                    let initial_expanded = trigger.expanded;
                    provider.activate_window(&window.identity)?;
                    let confirmed = if initial_expanded == Some(true) {
                        true
                    } else {
                        provider.press(&window.identity, trigger_id)?;
                        if initial_expanded == Some(false) {
                            confirm_popup_expansion(
                                provider,
                                &window.identity,
                                trigger_id,
                                Duration::from_millis(250),
                            )?
                        } else {
                            false
                        }
                    };
                    return Ok((window.identity, confirmed, is_popup.then_some(trigger_id)));
                }
                let fallback_window = if window.identity.scope_id == 0
                    && window
                        .controls
                        .iter()
                        .filter(|c| c.role == "AXTextArea" && c.enabled && c.editable)
                        .count()
                        == 1
                {
                    window
                } else {
                    capture(
                        provider,
                        adapter,
                        CaptureScope::FocusedPane,
                        InteractiveBringToFront,
                    )?
                };
                let control =
                    focus_in_window(provider, &fallback_window.identity, self.readback_timeout)?;
                let cmd = vec!["command".to_string()];
                provider.shortcut(&fallback_window.identity, control, 0x2C, &cmd)?;
                Ok((fallback_window.identity, false, None))
            }
            ManagedAdapter::Codex => {
                provider.activate_window(&window.identity)?;
                let expanded_popup_id = unique_codex_model_trigger(&window)
                    .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                    .map(|c| c.id);
                if is_codex_model_popover_visible(&window) {
                    return Ok((window.identity, true, expanded_popup_id));
                }
                let observable_popup_id = unique_codex_model_trigger(&window)
                    .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(false))
                    .map(|c| c.id);
                let ctrl_shift = vec!["control".to_string(), "shift".to_string()];
                if provider
                    .send_window_key(&window.identity, 0x2E, &ctrl_shift)
                    .is_ok()
                {
                    let (confirmed, tracked_trigger) = if let Some(trigger_id) = observable_popup_id
                    {
                        if poll_optional_popup_expansion(
                            provider,
                            &window.identity,
                            trigger_id,
                            Duration::from_millis(60),
                        ) {
                            (true, Some(trigger_id))
                        } else {
                            (
                                read(provider, &window.identity)
                                    .is_ok_and(|updated| is_codex_model_popover_visible(&updated)),
                                None,
                            )
                        }
                    } else {
                        (false, None)
                    };
                    return Ok((window.identity, confirmed, tracked_trigger));
                }
                let trigger = unique_codex_model_trigger(&window)
                    .ok_or_else(|| blocked("model_picker_control_unavailable"))?;
                let trigger_id = trigger.id;
                let was_collapsed_popup =
                    trigger.role == "AXPopUpButton" && trigger.expanded == Some(false);
                provider.press(&window.identity, trigger_id)?;
                let popup_expanded = if was_collapsed_popup {
                    poll_optional_popup_expansion(
                        provider,
                        &window.identity,
                        trigger_id,
                        Duration::from_millis(60),
                    )
                } else {
                    false
                };
                let mut confirmed = popup_expanded;
                if let Ok(updated) = read(provider, &window.identity) {
                    if is_codex_model_popover_visible(&updated) {
                        confirmed = true;
                    }
                    let select_model_items: Vec<&ManagedControl> = updated
                        .controls
                        .iter()
                        .filter(|c| {
                            c.enabled
                                && c.pressable
                                && c.role == "AXMenuItem"
                                && c.label.trim().eq_ignore_ascii_case("select model")
                        })
                        .collect();
                    if let [item] = select_model_items.as_slice() {
                        let _ = provider.press(&window.identity, item.id);
                    }
                }
                Ok((
                    window.identity,
                    confirmed,
                    popup_expanded.then_some(trigger_id),
                ))
            }
            ManagedAdapter::Dsh => {
                provider.activate_window(&window.identity)?;
                if let Some(trigger) =
                    select_unique_model_trigger(&window, is_dsh_model_picker_trigger)?
                {
                    let trigger_id = trigger.id;
                    let is_popup = trigger.role == "AXPopUpButton";
                    let initial_expanded = trigger.expanded;
                    let confirmed = if initial_expanded == Some(true) {
                        true
                    } else {
                        provider.press(&window.identity, trigger_id)?;
                        if initial_expanded == Some(false) {
                            confirm_popup_expansion(
                                provider,
                                &window.identity,
                                trigger_id,
                                Duration::from_millis(250),
                            )?
                        } else {
                            false
                        }
                    };
                    return Ok((window.identity, confirmed, is_popup.then_some(trigger_id)));
                }
                let cmd = vec!["command".to_string()];
                if let Ok(control) =
                    focus_in_window(provider, &window.identity, self.readback_timeout)
                {
                    provider.shortcut(&window.identity, control, 0x2C, &cmd)?;
                } else {
                    provider.send_window_key(&window.identity, 0x2C, &cmd)?;
                }
                Ok((window.identity, false, None))
            }
            ManagedAdapter::GrokBot => Err(blocked("model_picker_control_unavailable")),
        }
    }

    pub fn open_model_picker(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = match adapter {
            ManagedAdapter::Antigravity => provider
                .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
                .and_then(|(w, _)| {
                    (validate_target(&w.identity, adapter.bundle_id()).is_ok()
                        && matches!(
                            select_unique_model_trigger(&w, ag::is_model_picker_trigger),
                            Ok(Some(_))
                        ))
                    .then_some(w)
                }),
            ManagedAdapter::Dsh => provider
                .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
                .and_then(|(w, _)| {
                    (validate_target(&w.identity, adapter.bundle_id()).is_ok()
                        && matches!(
                            select_unique_model_trigger(&w, is_dsh_model_picker_trigger),
                            Ok(Some(_))
                        ))
                    .then_some(w)
                }),
            ManagedAdapter::Codex | ManagedAdapter::GrokBot => None,
        };
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::WindowKey,
                InteractiveBringToFront,
            )?,
        };
        let (target_identity, ax_open_confirmed, trigger_id) =
            self.open_model_picker_in_window(&mut *provider, adapter, window)?;
        self.record_active_picker_target(
            ActivePickerKind::Model,
            adapter,
            &target_identity,
            ax_open_confirmed,
            trigger_id,
        );
        Ok(())
    }

    pub fn step_model_picker(&self, adapter: &str, key_code: u16) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Model, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    provider.send_window_key(&target, key_code, &[])?;
                    self.record_active_picker_target(
                        ActivePickerKind::Model,
                        adapter,
                        &target,
                        true,
                        Some(trigger_id),
                    );
                    return Ok(());
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let prior_ax_confirmed =
            self.active_picker_state(ActivePickerKind::Model, adapter, &window.identity);
        let observed = self.effective_popup_state(&window, adapter)?;
        let is_open = match observed {
            ObservedModelPickerPopupState::Open => true,
            ObservedModelPickerPopupState::Closed => false,
            ObservedModelPickerPopupState::Unknown => prior_ax_confirmed.is_some(),
        };
        let (target_identity, ax_open_confirmed, trigger_id) = if is_open {
            let observed_trigger_id = if observed == ObservedModelPickerPopupState::Open {
                match adapter {
                    ManagedAdapter::Antigravity => {
                        select_unique_model_trigger(&window, ag::is_model_picker_trigger)
                            .ok()
                            .flatten()
                            .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                            .map(|c| c.id)
                    }
                    ManagedAdapter::Dsh => {
                        select_unique_model_trigger(&window, is_dsh_model_picker_trigger)
                            .ok()
                            .flatten()
                            .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                            .map(|c| c.id)
                    }
                    ManagedAdapter::Codex => unique_codex_model_trigger(&window)
                        .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                        .map(|c| c.id),
                    ManagedAdapter::GrokBot => None,
                }
            } else {
                None
            };
            (
                window.identity,
                observed == ObservedModelPickerPopupState::Open
                    || prior_ax_confirmed.unwrap_or(false),
                observed_trigger_id,
            )
        } else {
            self.open_model_picker_in_window(&mut *provider, adapter, window)?
        };
        provider.send_window_key(&target_identity, key_code, &[])?;
        self.record_active_picker_target(
            ActivePickerKind::Model,
            adapter,
            &target_identity,
            ax_open_confirmed,
            trigger_id,
        );
        Ok(())
    }

    pub fn confirm_model_picker(&self, adapter: &str) -> Result<ModelPickerConfirmResult, String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Model, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    self.clear_active_picker_target();
                    provider.send_window_key(&target, 0x24, &[])?;
                    return Ok(ModelPickerConfirmResult::Confirmed);
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        match self.effective_popup_state(&window, adapter)? {
            ObservedModelPickerPopupState::Closed => {
                self.clear_active_picker_target();
                Ok(ModelPickerConfirmResult::PopupAlreadyClosed)
            }
            ObservedModelPickerPopupState::Open | ObservedModelPickerPopupState::Unknown => {
                self.clear_active_picker_target();
                provider.send_window_key(&window.identity, 0x24, &[])?;
                Ok(ModelPickerConfirmResult::Confirmed)
            }
        }
    }

    pub fn open_subagent_picker(&self, adapter: &str) -> Result<SubagentOpenResult, String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let (target_identity, ax_open_confirmed, trigger_id, mode) =
            self.open_subagent_picker_in_window(&mut *provider, adapter, window)?;
        match mode {
            SubagentOpenResult::PopupOpened => {
                self.record_active_picker_target(
                    ActivePickerKind::Subagent,
                    adapter,
                    &target_identity,
                    ax_open_confirmed,
                    trigger_id,
                );
            }
            SubagentOpenResult::OpenedDirectly => {
                self.clear_active_picker_target();
            }
        }
        Ok(mode)
    }

    pub fn step_subagent_picker(&self, adapter: &str, key_code: u16) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Subagent, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    provider.send_window_key(&target, key_code, &[])?;
                    self.record_active_picker_target(
                        ActivePickerKind::Subagent,
                        adapter,
                        &target,
                        true,
                        Some(trigger_id),
                    );
                    return Ok(());
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let mut resolved_window = window.clone();
        let mut prior_ax_confirmed =
            self.active_picker_state(ActivePickerKind::Subagent, adapter, &window.identity);
        let mut observed = observe_subagent_picker_popup_state(&window, adapter);
        if observed == ObservedModelPickerPopupState::Unknown && window.identity.scope_id != 0 {
            if let Ok(full_window) = capture(
                &mut *provider,
                adapter,
                CaptureScope::FullWindow,
                InteractiveBringToFront,
            ) {
                let full_observed = observe_subagent_picker_popup_state(&full_window, adapter);
                let full_prior = self.active_picker_state(
                    ActivePickerKind::Subagent,
                    adapter,
                    &full_window.identity,
                );
                if full_observed != ObservedModelPickerPopupState::Unknown || full_prior.is_some() {
                    resolved_window = full_window;
                    observed = full_observed;
                    prior_ax_confirmed = full_prior;
                }
            }
        }
        let is_open = match observed {
            ObservedModelPickerPopupState::Open => true,
            ObservedModelPickerPopupState::Closed => false,
            ObservedModelPickerPopupState::Unknown => prior_ax_confirmed.is_some(),
        };
        let (target_identity, ax_open_confirmed, trigger_id) = if is_open {
            let observed_trigger_id = if observed == ObservedModelPickerPopupState::Open {
                let matcher: fn(&str) -> bool = match adapter {
                    ManagedAdapter::Antigravity => ag::is_subagent_popup_trigger,
                    ManagedAdapter::Dsh => is_dsh_subagent_picker_trigger,
                    ManagedAdapter::Codex => is_codex_subagent_picker_trigger,
                    ManagedAdapter::GrokBot => |_| false,
                };
                select_latest_subagent_trigger(&resolved_window, matcher, None)
                    .filter(|c| c.role == "AXPopUpButton" && c.expanded == Some(true))
                    .map(|c| c.id)
            } else {
                None
            };
            (
                resolved_window.identity,
                observed == ObservedModelPickerPopupState::Open
                    || prior_ax_confirmed.unwrap_or(false),
                observed_trigger_id,
            )
        } else {
            let (id, confirmed, trigger_id, mode) =
                self.open_subagent_picker_in_window(&mut *provider, adapter, window)?;
            if mode == SubagentOpenResult::OpenedDirectly {
                self.clear_active_picker_target();
                return Ok(());
            }
            (id, confirmed, trigger_id)
        };
        provider.send_window_key(&target_identity, key_code, &[])?;
        self.record_active_picker_target(
            ActivePickerKind::Subagent,
            adapter,
            &target_identity,
            ax_open_confirmed,
            trigger_id,
        );
        Ok(())
    }

    pub fn confirm_subagent_picker(
        &self,
        adapter: &str,
    ) -> Result<ModelPickerConfirmResult, String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((target, trigger_id)) =
            self.active_picker_trigger(ActivePickerKind::Subagent, adapter)
        {
            if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                adapter.bundle_id(),
                &target,
                trigger_id,
                InteractiveBringToFront,
            ) {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    self.clear_active_picker_target();
                    provider.send_window_key(&target, 0x24, &[])?;
                    return Ok(ModelPickerConfirmResult::Confirmed);
                }
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::WindowKey,
            InteractiveBringToFront,
        )?;
        let mut target_identity = window.identity.clone();
        let mut prior_ax_confirmed =
            self.active_picker_state(ActivePickerKind::Subagent, adapter, &window.identity);
        let mut observed = observe_subagent_picker_popup_state(&window, adapter);
        if observed == ObservedModelPickerPopupState::Unknown && window.identity.scope_id != 0 {
            if let Ok(full_window) = capture(
                &mut *provider,
                adapter,
                CaptureScope::FullWindow,
                InteractiveBringToFront,
            ) {
                let full_observed = observe_subagent_picker_popup_state(&full_window, adapter);
                let full_prior = self.active_picker_state(
                    ActivePickerKind::Subagent,
                    adapter,
                    &full_window.identity,
                );
                if full_observed != ObservedModelPickerPopupState::Unknown || full_prior.is_some() {
                    target_identity = full_window.identity;
                    observed = full_observed;
                    prior_ax_confirmed = full_prior;
                }
            }
        }
        match observed {
            ObservedModelPickerPopupState::Closed => {
                self.clear_active_picker_target();
                Ok(ModelPickerConfirmResult::PopupAlreadyClosed)
            }
            ObservedModelPickerPopupState::Unknown if prior_ax_confirmed.is_none() => {
                self.clear_active_picker_target();
                Ok(ModelPickerConfirmResult::PopupAlreadyClosed)
            }
            ObservedModelPickerPopupState::Open | ObservedModelPickerPopupState::Unknown => {
                self.clear_active_picker_target();
                provider.send_window_key(&target_identity, 0x24, &[])?;
                Ok(ModelPickerConfirmResult::Confirmed)
            }
        }
    }

    pub fn send_model_picker_key(&self, adapter: &str, key_code: u16) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if adapter == ManagedAdapter::Codex {
            let _ = self.begin_codex_reasoning_turn();
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if matches!(key_code, 0x7B | 0x7C) {
            if let Some((target, trigger_id)) =
                self.active_picker_trigger(ActivePickerKind::Model, adapter)
            {
                if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                    adapter.bundle_id(),
                    &target,
                    trigger_id,
                    InteractiveBringToFront,
                ) {
                    if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                        provider.send_window_key(&target, key_code, &[])?;
                        self.refresh_active_picker_target(
                            ActivePickerKind::Model,
                            adapter,
                            &target,
                        );
                        return Ok(());
                    }
                }
            }
        }
        let identity =
            provider.capture_window_identity(adapter.bundle_id(), InteractiveBringToFront)?;
        validate_target(&identity, adapter.bundle_id())?;
        if key_code == 0x35 {
            self.clear_active_picker_target();
        } else if matches!(key_code, 0x7B | 0x7C) {
            self.refresh_active_picker_target(ActivePickerKind::Model, adapter, &identity);
        }
        provider.send_window_key(&identity, key_code, &[])
    }
}
