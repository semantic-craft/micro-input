use super::*;

impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    pub fn focus_input(&self, adapter: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((identity, control)) =
            provider.try_capture_focused_input(adapter.bundle_id(), InteractiveBringToFront)?
        {
            if identity.bundle_id == adapter.bundle_id()
                && control.role == "AXTextArea"
                && control.enabled
                && control.editable
                && control.focused
            {
                return confirm_focused_input(
                    &mut *provider,
                    &identity,
                    control.id,
                    self.readback_timeout,
                )
                .map(|_| ());
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;
        focus_in_window(&mut *provider, &window.identity, self.readback_timeout).map(|_| ())
    }
}
impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    pub fn scroll(&self, request: &DialScrollRequest) -> Result<(), String> {
        let Some(
            adapter @ (ManagedAdapter::Antigravity | ManagedAdapter::Dsh | ManagedAdapter::Codex),
        ) = ManagedAdapter::from_bundle_id(&request.target_bundle_id)
        else {
            return Err(blocked("unsupported_scroll_target"));
        };
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if request.sidebar && adapter == ManagedAdapter::Antigravity {
            let direction = if request.delta_lines < 0 {
                SidebarStepDirection::Previous
            } else {
                SidebarStepDirection::Next
            };
            let identity = match provider
                .try_capture_window_identity(adapter.bundle_id(), InteractiveBringToFront)?
            {
                Some(identity) => {
                    validate_target(&identity, adapter.bundle_id())?;
                    identity
                }
                None => {
                    capture(
                        &mut *provider,
                        adapter,
                        CaptureScope::FullWindow,
                        InteractiveBringToFront,
                    )?
                    .identity
                }
            };
            return provider.step_sidebar_conversation(&identity, direction);
        }
        if !request.jump_to_bottom {
            if let Some(result) =
                provider.try_fast_scroll(adapter.bundle_id(), request, InteractiveBringToFront)
            {
                return result;
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::Scroll,
            InteractiveBringToFront,
        )?;
        provider.scroll(&window.identity, request)?;
        if request.jump_to_bottom {
            focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
        }
        Ok(())
    }

    pub fn submit(&self, adapter: &str, prompt: Option<&str>) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let composer_hit = provider
            .try_capture_focused_composer(adapter.bundle_id(), InteractiveBringToFront)?
            .filter(|(w, _)| w.identity.bundle_id == adapter.bundle_id());
        let (window, fast_focused_input) = match composer_hit {
            Some((w, focused_id)) => (w, Some(focused_id)),
            None => (
                capture(
                    &mut *provider,
                    adapter,
                    CaptureScope::FocusedPane,
                    InteractiveBringToFront,
                )?,
                None,
            ),
        };
        if adapter == ManagedAdapter::GrokBot && prompt.is_none() {
            let has_claim = {
                let mut leases = self
                    .dictation_leases
                    .lock()
                    .map_err(|_| blocked("ax_lock_poisoned"))?;
                leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
                leases.has_claim(&window.identity.bundle_id)
            };
            let current = if fast_focused_input.is_some() && !has_claim {
                window.clone()
            } else {
                read_composer(&mut *provider, &window.identity)?
            };
            let is_recording = current
                .controls
                .iter()
                .any(|c| adapter.matches_stop_label(&c.label));
            let is_finishing = current
                .controls
                .iter()
                .any(|c| adapter.matches_finishing_label(&c.label));
            if is_recording {
                if let Some(send_id) = unique_grokbot_send_button(&current) {
                    provider.press(&window.identity, send_id)?;
                    let deadline = Instant::now() + self.readback_timeout;
                    let mut backoff_ms = 2u64;
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    loop {
                        let polled = match read_composer(&mut *provider, &window.identity) {
                            Ok(snapshot) => snapshot,
                            Err(error) => {
                                leases.retain_claim(&mut *provider, &window.identity)?;
                                return Err(format!("unconfirmed:{error}"));
                            }
                        };
                        if !polled
                            .controls
                            .iter()
                            .any(|c| adapter.matches_stop_label(&c.label))
                        {
                            leases.release_claim(&mut *provider, &window.identity.bundle_id);
                            return Ok(());
                        }
                        let now = Instant::now();
                        if now >= deadline {
                            leases.retain_claim(&mut *provider, &window.identity)?;
                            return Err("unconfirmed:dictation_submit_readback".into());
                        }
                        let remaining = deadline.saturating_duration_since(now);
                        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                        backoff_ms = next_readback_backoff_ms(backoff_ms);
                    }
                }
            } else if is_finishing {
                self.stop_in_window(&mut *provider, &window, adapter)?;
                let deadline = Instant::now() + self.readback_timeout;
                let mut backoff_ms = 2u64;
                loop {
                    let polled = read_composer(&mut *provider, &window.identity)?;
                    if let Some(send_id) = unique_grokbot_send_button(&polled) {
                        return provider.press(&window.identity, send_id);
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                }
                let control =
                    focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
                self.stop_in_window(&mut *provider, &window, adapter)?;
                return provider.submit(&window.identity, control);
            } else if let Some(send_id) = unique_grokbot_send_button(&current) {
                {
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    leases.release_claim(&mut *provider, &window.identity.bundle_id);
                }
                return provider.press(&window.identity, send_id);
            }
        }
        if adapter == ManagedAdapter::Antigravity && prompt.is_none() {
            let is_recording = window
                .controls
                .iter()
                .any(|c| adapter.matches_stop_label(&c.label));
            let is_finishing = window
                .controls
                .iter()
                .any(|c| adapter.matches_finishing_label(&c.label));
            if is_recording || is_finishing {
                {
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    leases.reconcile_for_captured_window(&mut *provider, &window, adapter)?;
                }
                if let Some(send_id) = unique_submit_button(&window) {
                    provider.press(&window.identity, send_id)?;
                    if !is_recording {
                        let mut leases = self
                            .dictation_leases
                            .lock()
                            .map_err(|_| blocked("ax_lock_poisoned"))?;
                        leases.release_claim(&mut *provider, &window.identity.bundle_id);
                        return Ok(());
                    }
                    let start = provider.readback_now();
                    let mut deadline = start + self.readback_timeout;
                    let finishing_deadline = if self.readback_timeout >= Duration::from_millis(100)
                    {
                        start + self.readback_timeout.max(Duration::from_millis(3500))
                    } else {
                        deadline
                    };
                    let mut backoff_ms = 2u64;
                    let mut leases = self
                        .dictation_leases
                        .lock()
                        .map_err(|_| blocked("ax_lock_poisoned"))?;
                    loop {
                        let polled = match read_composer(&mut *provider, &window.identity) {
                            Ok(snapshot) => snapshot,
                            Err(error) => {
                                leases.retain_claim(&mut *provider, &window.identity)?;
                                return Err(format!("unconfirmed:{error}"));
                            }
                        };
                        let still_recording = polled
                            .controls
                            .iter()
                            .any(|c| adapter.matches_stop_label(&c.label));
                        let still_finishing = polled
                            .controls
                            .iter()
                            .any(|c| adapter.matches_finishing_label(&c.label));
                        if !still_recording && !still_finishing {
                            leases.release_claim(&mut *provider, &window.identity.bundle_id);
                            return Ok(());
                        }
                        if still_finishing {
                            deadline = finishing_deadline;
                        }
                        let now = provider.readback_now();
                        if now >= deadline {
                            leases.retain_claim(&mut *provider, &window.identity)?;
                            return Err("unconfirmed:dictation_submit_readback".into());
                        }
                        let remaining = deadline.saturating_duration_since(now);
                        provider
                            .wait_for_readback(remaining.min(Duration::from_millis(backoff_ms)));
                        backoff_ms = next_readback_backoff_ms(backoff_ms);
                    }
                }
            }
        }
        let (stopped, post_stop_window) = self.stop_in_window_with_snapshot(
            &mut *provider,
            &window,
            adapter,
            fast_focused_input.is_some(),
        )?;
        let control = match fast_focused_input {
            Some(id)
                if !stopped
                    && post_stop_window.controls.iter().any(|c| {
                        c.id == id && c.role == "AXTextArea" && c.enabled && c.editable && c.focused
                    }) =>
            {
                id
            }
            Some(id)
                if !stopped
                    && post_stop_window.controls.iter().any(|c| {
                        c.id == id && c.role == "AXTextArea" && c.enabled && c.editable
                    }) =>
            {
                confirm_focused_input(&mut *provider, &window.identity, id, self.readback_timeout)?
            }
            _ => focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?,
        };
        if let Some(prompt) = prompt {
            provider.insert_text(&window.identity, control, prompt)?;
            self.stop_in_window(&mut *provider, &window, adapter)?;
        }
        provider.submit(&window.identity, control)
    }
    pub fn shortcut(&self, adapter: &str, key: u16, modifiers: &[String]) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((identity, control)) =
            provider.try_capture_focused_input(adapter.bundle_id(), InteractiveBringToFront)?
        {
            if identity.bundle_id == adapter.bundle_id()
                && control.role == "AXTextArea"
                && control.enabled
                && control.editable
                && control.focused
            {
                return provider.shortcut(&identity, control.id, key, modifiers);
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;
        let control = focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
        provider.shortcut(&window.identity, control, key, modifiers)
    }

    pub fn insert_prompt(&self, adapter: &str, prompt: &str) -> Result<(), String> {
        let adapter = managed_adapter(adapter)?;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if let Some((identity, control)) =
            provider.try_capture_focused_input(adapter.bundle_id(), InteractiveBringToFront)?
        {
            if identity.bundle_id == adapter.bundle_id()
                && control.role == "AXTextArea"
                && control.enabled
                && control.editable
                && control.focused
            {
                return provider.insert_text(&identity, control.id, prompt);
            }
        }
        let window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;
        let control = focus_in_window(&mut *provider, &window.identity, self.readback_timeout)?;
        provider.insert_text(&window.identity, control, prompt)
    }
}
pub(crate) fn is_side_question_input(control: &ManagedControl) -> bool {
    control.label == ag::SIDE_QUESTION_INPUT_SYNTHETIC_LABEL
}

fn select_input_control(window: &ManagedWindow) -> Result<u64, String> {
    let candidates: Vec<_> = window
        .controls
        .iter()
        .filter(|control| control.enabled && control.editable && control.role == "AXTextArea")
        .collect();
    let focused: Vec<_> = candidates
        .iter()
        .copied()
        .filter(|control| control.focused)
        .collect();
    let control = match (focused.as_slice(), candidates.as_slice()) {
        ([control], _) => *control,
        ([], [control]) => *control,
        ([], _) if candidates.len() > 1 => {
            let primary: Vec<_> = candidates
                .iter()
                .copied()
                .filter(|control| !is_side_question_input(control))
                .collect();
            if let [control] = primary.as_slice() {
                *control
            } else {
                return Err(blocked("ambiguous_or_missing_input"));
            }
        }
        _ => return Err(blocked("ambiguous_or_missing_input")),
    };
    Ok(control.id)
}

fn confirm_focused_input<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    id: u64,
    timeout: Duration,
) -> Result<u64, String> {
    provider.focus(target, id)?;
    let deadline = Instant::now() + timeout;
    let mut backoff_ms = 2u64;
    loop {
        let control = provider
            .read_control(target, id)
            .map_err(|error| format!("unconfirmed:{error}"))?;
        if control.id == id && control.editable && control.focused {
            return Ok(id);
        }
        let now = Instant::now();
        if now >= deadline {
            return Err("unconfirmed:input_focus".into());
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
        backoff_ms = next_readback_backoff_ms(backoff_ms);
    }
}

pub(super) fn focus_in_window<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    timeout: Duration,
) -> Result<u64, String> {
    let id = if let Some(control) = provider.read_focused_input(target)? {
        if control.role == "AXTextArea" && control.enabled && control.editable && control.focused {
            control.id
        } else {
            select_input_control(&read_composer(provider, target)?)?
        }
    } else {
        select_input_control(&read_composer(provider, target)?)?
    };
    confirm_focused_input(provider, target, id, timeout)
}

pub(crate) fn insert_at_utf16_selection(
    original: &str,
    location: isize,
    length: isize,
    text: &str,
) -> Result<String, String> {
    let start = usize::try_from(location).map_err(|_| blocked("input_selection_invalid"))?;
    let length = usize::try_from(length).map_err(|_| blocked("input_selection_invalid"))?;
    let end = start
        .checked_add(length)
        .ok_or_else(|| blocked("input_selection_invalid"))?;
    let utf16: Vec<_> = original.encode_utf16().collect();
    if end > utf16.len() {
        return Err(blocked("input_selection_invalid"));
    }
    let before =
        String::from_utf16(&utf16[..start]).map_err(|_| blocked("input_selection_invalid"))?;
    let after =
        String::from_utf16(&utf16[end..]).map_err(|_| blocked("input_selection_invalid"))?;
    Ok(format!("{before}{text}{after}"))
}
