use super::*;

impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    pub fn inspect(&self, adapter: &str) -> Result<ManagedControlReadiness, String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            PreserveFocus,
        )?;
        Ok(ManagedControlReadiness {
            editable_inputs: window
                .controls
                .iter()
                .filter(|control| {
                    control.enabled && control.editable && control.role == "AXTextArea"
                })
                .count(),
            dictation: dictation_control(&window, adapter).map(|(state, _)| state),
        })
    }

    pub fn toggle_dictation(&self, adapter: &str) -> Result<ObservedDictationState, String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = provider
            .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
            .and_then(|(w, _)| {
                (w.identity.bundle_id == adapter.bundle_id()
                    && dictation_control(&w, adapter).is_ok())
                .then_some(w)
            });
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::FocusedPane,
                InteractiveBringToFront,
            )?,
        };
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
        let (state, control) = dictation_control(&window, adapter)?;
        let desired = match state {
            ObservedDictationState::Idle => ObservedDictationState::Recording,
            ObservedDictationState::Recording => ObservedDictationState::Idle,
        };
        let result = press_and_confirm(
            &mut *provider,
            &window.identity,
            adapter,
            control,
            desired,
            self.readback_timeout,
        );
        if result.is_ok() && desired == ObservedDictationState::Idle {
            leases.release_claim(&mut *provider, &window.identity.bundle_id);
        } else if result.is_ok()
            || result
                .as_ref()
                .is_err_and(|error| error.starts_with("unconfirmed:"))
        {
            leases.retain_claim(&mut *provider, &window.identity)?;
        }
        result?;
        Ok(desired)
    }

    pub fn toggle_live_voice(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        if !matches!(
            adapter,
            ManagedAdapter::Antigravity | ManagedAdapter::GrokBot
        ) {
            return Err(blocked("unsupported_live_voice_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        match adapter {
            ManagedAdapter::Antigravity => {
                let composer_window = provider
                    .try_capture_focused_composer(
                        ManagedAdapter::Antigravity.bundle_id(),
                        InteractiveBringToFront,
                    )?
                    .and_then(|(w, _)| {
                        (w.identity.bundle_id == ManagedAdapter::Antigravity.bundle_id()
                            && live_voice_control(&w).is_ok())
                        .then_some(w)
                    });
                let window = match composer_window {
                    Some(window) => window,
                    None => capture(
                        &mut *provider,
                        ManagedAdapter::Antigravity,
                        CaptureScope::FocusedPane,
                        InteractiveBringToFront,
                    )?,
                };
                let (active, control) = live_voice_control(&window)?;
                provider.press(&window.identity, control)?;
                let deadline = Instant::now() + self.readback_timeout;
                let mut backoff_ms = 2u64;
                loop {
                    let current = read_composer(&mut *provider, &window.identity)
                        .map_err(|error| format!("unconfirmed:{error}"))?;
                    if live_voice_control(&current)
                        .is_ok_and(|(now_active, _)| now_active != active)
                    {
                        return Ok(());
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        return Err("unconfirmed:live_voice_readback".into());
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                }
            }
            ManagedAdapter::GrokBot => {
                let window = capture(
                    &mut *provider,
                    ManagedAdapter::GrokBot,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?;
                let (active, control) = grokbot_live_voice_control(&window)?;
                provider.press(&window.identity, control)?;
                let deadline = Instant::now() + self.readback_timeout;
                let mut backoff_ms = 2u64;
                loop {
                    let current = read(&mut *provider, &window.identity)
                        .map_err(|error| format!("unconfirmed:{error}"))?;
                    let has_hangup = current
                        .controls
                        .iter()
                        .any(|c| is_grokbot_voice_chat_end(&c.label));
                    if (!active && has_hangup) || (active && !has_hangup) {
                        return Ok(());
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        return Err("unconfirmed:live_voice_readback".into());
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                }
            }
            _ => unreachable!(),
        }
    }

    pub fn stop_dictation(&self, adapter: &str) -> Result<bool, String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = provider
            .try_capture_focused_composer(adapter.bundle_id(), PreserveFocus)?
            .and_then(|(w, _)| {
                (w.identity.bundle_id == adapter.bundle_id()
                    && w.controls
                        .iter()
                        .any(|control| adapter.matches_dictation_label(&control.label)))
                .then_some(w)
            });
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::FocusedPane,
                PreserveFocus,
            )?,
        };
        self.stop_in_window(&mut *provider, &window, adapter)
    }

    pub fn start_dictation(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_window = provider
            .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
            .and_then(|(w, _)| {
                (w.identity.bundle_id == adapter.bundle_id()
                    && dictation_control(&w, adapter).is_ok())
                .then_some(w)
            });
        let window = match composer_window {
            Some(window) => window,
            None => capture(
                &mut *provider,
                adapter,
                CaptureScope::FocusedPane,
                InteractiveBringToFront,
            )?,
        };
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
        let (state, control) = dictation_control(&window, adapter)?;
        if state != ObservedDictationState::Idle {
            return Err(blocked("dictation_already_recording"));
        }
        let result = press_and_confirm(
            &mut *provider,
            &window.identity,
            adapter,
            control,
            ObservedDictationState::Recording,
            self.readback_timeout,
        );
        if result.is_ok()
            || result
                .as_ref()
                .is_err_and(|error| error.starts_with("unconfirmed:"))
        {
            leases.retain_claim(&mut *provider, &window.identity)?;
        }
        result
    }

    pub(crate) fn retains_dictation_target(&self, adapter: &str) -> bool {
        managed_adapter(adapter).is_ok_and(|adapter| {
            self.dictation_leases
                .lock()
                .map_or(true, |leases| leases.has_claim(adapter.bundle_id()))
        })
    }

    pub fn stop_owned_dictations(&self) -> Result<(), String> {
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.stop_all_owned(&mut *provider, self.readback_timeout)
    }

    pub(super) fn stop_in_window(
        &self,
        provider: &mut P,
        window: &ManagedWindow,
        adapter: ManagedAdapter,
    ) -> Result<bool, String> {
        self.stop_in_window_with_snapshot(provider, window, adapter, false)
            .map(|(stopped, _)| stopped)
    }

    pub(super) fn stop_in_window_with_snapshot(
        &self,
        provider: &mut P,
        window: &ManagedWindow,
        adapter: ManagedAdapter,
        reuse_captured_snapshot: bool,
    ) -> Result<(bool, ManagedWindow), String> {
        let mut leases = self
            .dictation_leases
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        leases.reconcile_for_captured_window(provider, window, adapter)?;
        let allow_absent = !leases.has_claim(&window.identity.bundle_id);
        let result = stop_in_window_with_snapshot(
            provider,
            window,
            adapter,
            self.readback_timeout,
            allow_absent,
            reuse_captured_snapshot && allow_absent,
        );
        if result.is_ok() {
            leases.release_claim(provider, &window.identity.bundle_id);
        } else if result
            .as_ref()
            .is_err_and(|error| error.starts_with("unconfirmed:"))
        {
            leases.retain_claim(provider, &window.identity)?;
        }
        result
    }
}
fn live_voice_control(window: &ManagedWindow) -> Result<(bool, u64), String> {
    let controls: Vec<_> = window
        .controls
        .iter()
        .filter_map(|control| {
            let active = if ag::is_live_voice_start(&control.label) {
                false
            } else if ag::is_live_voice_end(&control.label) {
                true
            } else {
                return None;
            };
            Some((active, control))
        })
        .collect();
    let [(active, control)] = controls.as_slice() else {
        return Err(blocked("ambiguous_or_missing_live_voice_control"));
    };
    if !control.enabled || !control.pressable {
        return Err(blocked("live_voice_control_unavailable"));
    }
    Ok((*active, control.id))
}

fn grokbot_live_voice_control(window: &ManagedWindow) -> Result<(bool, u64), String> {
    let end_controls: Vec<_> = window
        .controls
        .iter()
        .filter(|control| is_grokbot_voice_chat_end(&control.label))
        .collect();
    if !end_controls.is_empty() {
        let [control] = end_controls.as_slice() else {
            return Err(blocked("ambiguous_or_missing_live_voice_control"));
        };
        if !control.enabled || !control.pressable {
            return Err(blocked("live_voice_control_unavailable"));
        }
        return Ok((true, control.id));
    }
    let start_controls: Vec<_> = window
        .controls
        .iter()
        .filter(|control| is_grokbot_voice_chat_start(&control.label))
        .collect();
    let [control] = start_controls.as_slice() else {
        return Err(blocked("ambiguous_or_missing_live_voice_control"));
    };
    if !control.enabled || !control.pressable {
        return Err(blocked("live_voice_control_unavailable"));
    }
    Ok((false, control.id))
}

pub(super) fn unique_grokbot_send_button(window: &ManagedWindow) -> Option<u64> {
    let buttons: Vec<_> = window
        .controls
        .iter()
        .filter(|control| {
            control.enabled && control.pressable && ag::is_send_message(&control.label)
        })
        .collect();
    match buttons.as_slice() {
        [button] => Some(button.id),
        _ => None,
    }
}

pub(super) fn unique_submit_button(window: &ManagedWindow) -> Option<u64> {
    let buttons: Vec<_> = window
        .controls
        .iter()
        .filter(|control| {
            control.enabled && control.pressable && ag::is_submit_message(&control.label)
        })
        .collect();
    match buttons.as_slice() {
        [button] => Some(button.id),
        _ => None,
    }
}

fn dictation_control(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> Result<(ObservedDictationState, u64), String> {
    if window
        .controls
        .iter()
        .any(|control| adapter.matches_finishing_label(&control.label))
    {
        return Err(blocked("dictation_finishing"));
    }
    let controls: Vec<_> = window
        .controls
        .iter()
        .filter_map(|control| {
            let state = if adapter.matches_start_label(&control.label) {
                ObservedDictationState::Idle
            } else if adapter.matches_stop_label(&control.label) {
                ObservedDictationState::Recording
            } else {
                return None;
            };
            Some((state, control))
        })
        .collect();
    let [(state, control)] = controls.as_slice() else {
        return Err(blocked("ambiguous_or_missing_dictation_control"));
    };
    if !control.enabled || !control.pressable {
        return Err(blocked("dictation_control_unavailable"));
    }
    Ok((*state, control.id))
}

pub(crate) fn validate_codex_submit(window: &ManagedWindow) -> Result<(), String> {
    let Some(adapter @ (ManagedAdapter::Codex | ManagedAdapter::GrokBot)) =
        ManagedAdapter::from_bundle_id(&window.identity.bundle_id)
    else {
        return Ok(());
    };
    if !window
        .controls
        .iter()
        .any(|control| adapter.matches_dictation_label(&control.label))
    {
        return Ok(());
    }
    match dictation_control(window, adapter)? {
        (ObservedDictationState::Idle, _) => Ok(()),
        _ => Err(blocked("dictation_still_recording")),
    }
}

fn press_and_confirm<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    adapter: ManagedAdapter,
    control: u64,
    desired: ObservedDictationState,
    timeout: Duration,
) -> Result<(), String> {
    let before = read_composer(provider, target)?;
    let (state, current_control) = dictation_control(&before, adapter)?;
    if current_control != control || state == desired {
        return Err(blocked("dictation_changed_before_press"));
    }
    provider.press(target, control)?;
    confirm_dictation_state(provider, target, adapter, desired, timeout)
}

fn confirm_dictation_state<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    adapter: ManagedAdapter,
    desired: ObservedDictationState,
    timeout: Duration,
) -> Result<(), String> {
    let start = provider.readback_now();
    let mut deadline = start + timeout;
    let finishing_deadline = if timeout >= Duration::from_millis(100) {
        start + timeout.max(Duration::from_millis(3500))
    } else {
        deadline
    };
    let mut backoff_ms = 2u64;
    loop {
        let current =
            read_composer(provider, target).map_err(|error| format!("unconfirmed:{error}"))?;
        if let Ok((state, _)) = dictation_control(&current, adapter) {
            if state == desired {
                return Ok(());
            }
        } else if desired == ObservedDictationState::Idle
            && current.controls.iter().any(|control| {
                adapter.matches_finishing_label(&control.label)
                    || (adapter.matches_start_label(&control.label)
                        && (!control.enabled || !control.pressable))
            })
        {
            deadline = finishing_deadline;
        }
        let now = provider.readback_now();
        if now >= deadline {
            return Err("unconfirmed:dictation_readback".into());
        }
        let remaining = deadline.saturating_duration_since(now);
        provider.wait_for_readback(remaining.min(Duration::from_millis(backoff_ms)));
        backoff_ms = next_readback_backoff_ms(backoff_ms);
    }
}

pub(super) fn stop_in_window<P: provider::ManagedAxProvider>(
    provider: &mut P,
    window: &ManagedWindow,
    adapter: ManagedAdapter,
    timeout: Duration,
    allow_absent: bool,
) -> Result<bool, String> {
    stop_in_window_with_snapshot(provider, window, adapter, timeout, allow_absent, false)
        .map(|(stopped, _)| stopped)
}

pub(super) fn stop_in_window_with_snapshot<P: provider::ManagedAxProvider>(
    provider: &mut P,
    window: &ManagedWindow,
    adapter: ManagedAdapter,
    timeout: Duration,
    allow_absent: bool,
    reuse_captured_snapshot: bool,
) -> Result<(bool, ManagedWindow), String> {
    let current = if reuse_captured_snapshot {
        window.clone()
    } else {
        read_composer(provider, &window.identity)?
    };
    let has_dictation = current.controls.iter().any(|control| {
        adapter.matches_start_label(&control.label)
            || adapter.matches_stop_label(&control.label)
            || adapter.matches_finishing_label(&control.label)
    });
    if matches!(adapter, ManagedAdapter::Codex | ManagedAdapter::GrokBot)
        && !has_dictation
        && !allow_absent
    {
        return Err("unconfirmed:dictation_readback".into());
    }
    let has_stop = current
        .controls
        .iter()
        .any(|control| adapter.matches_stop_label(&control.label));
    let has_finishing = current
        .controls
        .iter()
        .any(|control| adapter.matches_finishing_label(&control.label));
    let has_enabled_start = current.controls.iter().any(|control| {
        adapter.matches_start_label(&control.label) && control.enabled && control.pressable
    });
    let has_disabled_start = current.controls.iter().any(|control| {
        adapter.matches_start_label(&control.label) && (!control.enabled || !control.pressable)
    });
    if has_finishing
        || (adapter == ManagedAdapter::Antigravity
            && !allow_absent
            && !has_stop
            && has_disabled_start)
    {
        confirm_dictation_state(
            provider,
            &window.identity,
            adapter,
            ObservedDictationState::Idle,
            timeout,
        )?;
        return Ok((true, current));
    }
    if allow_absent
        && (!has_dictation
            || (adapter == ManagedAdapter::Antigravity
                && !has_stop
                && !has_finishing
                && has_disabled_start
                && !has_enabled_start))
    {
        return Ok((false, current));
    }
    let (state, control) = dictation_control(&current, adapter)?;
    if state == ObservedDictationState::Idle {
        return Ok((false, current));
    }
    press_and_confirm(
        provider,
        &window.identity,
        adapter,
        control,
        ObservedDictationState::Idle,
        timeout,
    )?;
    Ok((true, current))
}

pub(crate) fn observe_container_dictation(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> ObservedContainerDictation {
    if window
        .controls
        .iter()
        .any(|control| adapter.matches_finishing_label(&control.label))
    {
        return ObservedContainerDictation::Finishing;
    }
    match dictation_control(window, adapter) {
        Ok((ObservedDictationState::Idle, _)) => ObservedContainerDictation::Idle,
        Ok((ObservedDictationState::Recording, _)) => ObservedContainerDictation::Recording,
        Err(_) => ObservedContainerDictation::Indeterminate,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DictationLease {
    pub(super) container: ContainerIdentity,
    captured_title: String,
}

impl DictationLease {
    fn from_identity(identity: &ManagedWindowIdentity) -> Self {
        Self {
            container: identity.container(),
            captured_title: identity.title.clone(),
        }
    }

    fn as_window_identity(&self) -> ManagedWindowIdentity {
        ManagedWindowIdentity {
            bundle_id: self.container.bundle_id.clone(),
            pid: self.container.pid,
            window_id: self.container.window_id,
            scope_id: self.container.scope_id,
            title: self.captured_title.clone(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct DictationLeaseRegistry {
    claims: BTreeMap<String, DictationLease>,
}

impl DictationLeaseRegistry {
    pub(crate) fn reconcile_for_captured_window<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        captured: &ManagedWindow,
        adapter: ManagedAdapter,
    ) -> Result<(), String> {
        let Some(owned) = self.claims.get(&captured.identity.bundle_id).cloned() else {
            return Ok(());
        };
        let captured_container = captured.identity.container();
        if owned.container == captured_container && owned.captured_title == captured.identity.title
        {
            return Ok(());
        }
        if provider.process_has_exited(owned.container.pid) {
            self.release_claim(provider, &owned.container.bundle_id);
            return Ok(());
        }
        if owned.container == captured_container
            && observe_container_dictation(captured, adapter) == ObservedContainerDictation::Idle
        {
            self.release_claim(provider, &owned.container.bundle_id);
            return Ok(());
        }
        Err(blocked("uncleared_dictation_target_changed"))
    }

    pub(crate) fn retain_claim<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        identity: &ManagedWindowIdentity,
    ) -> Result<(), String> {
        provider.retain_target(identity)?;
        let lease = DictationLease::from_identity(identity);
        if let Some(prev) = self
            .claims
            .insert(lease.container.bundle_id.clone(), lease.clone())
        {
            if prev.container != lease.container || prev.captured_title != lease.captured_title {
                provider.release_target(&prev.as_window_identity());
            }
        }
        Ok(())
    }

    pub(crate) fn release_claim<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        bundle_id: &str,
    ) {
        if let Some(prev) = self.claims.remove(bundle_id) {
            provider.release_target(&prev.as_window_identity());
        }
    }

    pub(crate) fn has_claim(&self, bundle_id: &str) -> bool {
        self.claims.contains_key(bundle_id)
    }

    pub(crate) fn stop_all_owned<P: provider::ManagedAxProvider>(
        &mut self,
        provider: &mut P,
        readback_timeout: Duration,
    ) -> Result<(), String> {
        let mut failures = Vec::new();
        for owned in self.claims.values().cloned().collect::<Vec<_>>() {
            if provider.process_has_exited(owned.container.pid) {
                self.release_claim(provider, &owned.container.bundle_id);
                continue;
            }
            let Some(adapter) = ManagedAdapter::from_bundle_id(&owned.container.bundle_id) else {
                failures.push(blocked("unsupported_dictation_target"));
                continue;
            };
            let owned_identity = owned.as_window_identity();
            let result = provider.read_container(&owned_identity).and_then(|live| {
                if live.identity.container() != owned.container {
                    return Err("unconfirmed:dictation_target_changed".into());
                }
                if live.identity.title != owned.captured_title {
                    if observe_container_dictation(&live, adapter)
                        == ObservedContainerDictation::Idle
                    {
                        Ok(false)
                    } else {
                        Err("unconfirmed:dictation_target_changed".into())
                    }
                } else {
                    stop_in_window(provider, &live, adapter, readback_timeout, false)
                }
            });
            match result {
                Ok(_) => self.release_claim(provider, &owned.container.bundle_id),
                Err(error) => failures.push(error),
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("; "))
        }
    }
}
