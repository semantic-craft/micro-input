use super::*;

impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    pub fn open_side_question(&self, adapter: &str) -> Result<(), String> {
        if managed_adapter(adapter)? != ManagedAdapter::Antigravity {
            return Err(blocked("unsupported_side_question_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            ManagedAdapter::Antigravity,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = window.identity.clone();
        provider.activate_window(&identity)?;

        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(1200)
        } else if self.readback_timeout < Duration::from_millis(100) {
            self.readback_timeout * 2
        } else {
            self.readback_timeout.max(Duration::from_millis(1200))
        };
        let deadline = Instant::now() + timeout;
        let mut initial_window = Some(window);
        let mut pressed_toggle_panel = false;
        let mut pressed_new_tab = false;
        let mut pressed_side_question = false;
        let mut pressed_new_side_question = false;
        let mut backoff_ms = 2u64;

        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };

        loop {
            let pressed_any = pressed_toggle_panel
                || pressed_new_tab
                || pressed_side_question
                || pressed_new_side_question;

            if initial_window.is_none() && Instant::now() >= deadline {
                if pressed_any {
                    return Err("unconfirmed:side_question_open".into());
                } else {
                    return Err(blocked("side_question_control_not_found"));
                }
            }

            let current = match initial_window.take() {
                Some(snapshot) => snapshot,
                None => match read(&mut *provider, &identity) {
                    Ok(window) => window,
                    Err(error) if pressed_any => return Err(format!("unconfirmed:{error}")),
                    Err(error) => return Err(error),
                },
            };

            let side_question_input = current.controls.iter().find(|c| {
                c.enabled
                    && c.editable
                    && matches!(c.role.as_str(), "AXTextArea" | "AXTextField")
                    && is_side_question_input(c)
            });

            if let Some(input) = side_question_input {
                let id = input.id;
                if let Err(err) = provider.focus(&identity, id) {
                    if pressed_any && is_transient_removal(&err) && Instant::now() < deadline {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                        backoff_ms = next_readback_backoff_ms(backoff_ms);
                        continue;
                    }
                    return Err(err);
                }
                let focus_timeout = if self.readback_timeout.is_zero() {
                    Duration::from_millis(1200)
                } else {
                    self.readback_timeout.max(Duration::from_millis(300))
                };
                let focus_deadline = Instant::now() + focus_timeout;
                let mut focus_backoff_ms = 2u64;
                loop {
                    let control = provider
                        .read_control(&identity, id)
                        .map_err(|error| format!("unconfirmed:{error}"))?;
                    if control.id == id && control.editable && control.focused {
                        return Ok(());
                    }
                    let now = Instant::now();
                    if now >= focus_deadline {
                        return Err("unconfirmed:input_focus".into());
                    }
                    let remaining = focus_deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(focus_backoff_ms)));
                    focus_backoff_ms = next_readback_backoff_ms(focus_backoff_ms);
                }
            }

            let toggle_panel_btn = current.controls.iter().find(|c| {
                c.role == "AXButton"
                    && ag::is_toggle_side_panel(&c.label)
                    && c.enabled
                    && c.pressable
            });

            if let Some(btn) = current.controls.iter().find(|c| {
                c.role == "AXButton"
                    && ag::is_new_side_question(&c.label)
                    && c.enabled
                    && c.pressable
            }) {
                if !pressed_new_side_question {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_new_side_question = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_side_question(&c.label))
            {
                if !btn.enabled || !btn.pressable {
                    return Err(blocked("side_question_unavailable"));
                }
                if !pressed_side_question {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_side_question = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = toggle_panel_btn.filter(|btn| btn.expanded == Some(false)) {
                if !pressed_toggle_panel {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_toggle_panel = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = current.controls.iter().find(|c| {
                c.role == "AXButton" && ag::is_new_tab(&c.label) && c.enabled && c.pressable
            }) {
                if !pressed_new_tab {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_new_tab = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            } else if let Some(btn) = toggle_panel_btn.filter(|btn| btn.expanded != Some(true)) {
                if !pressed_toggle_panel {
                    match provider.press(&identity, btn.id) {
                        Ok(()) => {
                            pressed_toggle_panel = true;
                            backoff_ms = 2;
                        }
                        Err(err)
                            if pressed_any
                                && is_transient_removal(&err)
                                && Instant::now() < deadline => {}
                        Err(err) => return Err(err),
                    }
                }
            }

            let remaining = deadline.saturating_duration_since(Instant::now());
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn open_browser(&self, adapter: &str) -> Result<(), String> {
        if managed_adapter(adapter)? != ManagedAdapter::Antigravity {
            return Err(blocked("unsupported_browser_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            ManagedAdapter::Antigravity,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = window.identity.clone();
        provider.activate_window(&identity)?;

        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(3500)
        } else if self.readback_timeout < Duration::from_millis(100) {
            self.readback_timeout * 2
        } else {
            self.readback_timeout.max(Duration::from_millis(3500))
        };
        let started = provider.readback_now();
        let deadline = started + timeout;
        let discovery_deadline = started + timeout.min(BROWSER_PRE_MUTATION_DISCOVERY_TIMEOUT);
        let mut initial_window = Some(window);
        let mut pressed_toggle_panel = false;
        let mut pressed_new_tab = false;
        let mut pressed_clear_search = false;
        let mut pressed_browser = false;
        let mut backoff_ms = 2u64;

        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let wrap_post_mutation = |err: String, pressed_any: bool| {
            if pressed_any && !err.starts_with("unconfirmed:") {
                format!("unconfirmed:{err}")
            } else {
                err
            }
        };
        let try_press = |provider: &mut P,
                         flag: &mut bool,
                         control_id: u64,
                         pressed_any: bool|
         -> Result<bool, String> {
            if *flag {
                return Ok(false);
            }
            match provider.press(&identity, control_id) {
                Ok(()) => {
                    *flag = true;
                    Ok(true)
                }
                Err(err)
                    if pressed_any
                        && is_transient_removal(&err)
                        && provider.readback_now() < deadline =>
                {
                    Ok(false)
                }
                Err(err) => Err(wrap_post_mutation(err, pressed_any)),
            }
        };

        loop {
            let pressed_any =
                pressed_toggle_panel || pressed_new_tab || pressed_clear_search || pressed_browser;
            let active_deadline = if pressed_any {
                deadline
            } else {
                discovery_deadline
            };

            if initial_window.is_none() && provider.readback_now() >= active_deadline {
                if pressed_any {
                    return Err("unconfirmed:browser_open".into());
                } else {
                    return Err(blocked("browser_control_not_found"));
                }
            }

            let current = match initial_window.take() {
                Some(snapshot) => snapshot,
                None => match read(&mut *provider, &identity) {
                    Ok(snapshot) => snapshot,
                    Err(error) => return Err(wrap_post_mutation(error, pressed_any)),
                },
            };

            let toggle_panel_btn = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_toggle_side_panel(&c.label));
            let panel_collapsed = toggle_panel_btn.is_some_and(|btn| btn.expanded == Some(false));

            if panel_collapsed {
                let btn = toggle_panel_btn.expect("panel_collapsed implies toggle_panel_btn");
                if !pressed_toggle_panel {
                    if !btn.enabled || !btn.pressable {
                        return Err(wrap_post_mutation(
                            blocked("browser_unavailable"),
                            pressed_any,
                        ));
                    }
                    if try_press(
                        &mut provider,
                        &mut pressed_toggle_panel,
                        btn.id,
                        pressed_any,
                    )? {
                        backoff_ms = 2;
                    }
                }
                let remaining = deadline.saturating_duration_since(provider.readback_now());
                provider.wait_for_readback(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
                continue;
            }

            if is_antigravity_browser_open(&current) {
                return Ok(());
            }

            if pressed_browser {
                let remaining = deadline.saturating_duration_since(provider.readback_now());
                provider.wait_for_readback(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
                continue;
            }

            let has_new_tab_search = current
                .controls
                .iter()
                .any(|c| c.role == "AXTextField" && ag::is_search_for_content_to_open(&c.label));

            let browser_btn = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_browser(&c.label))
                .or_else(|| {
                    has_new_tab_search.then(|| {
                        current
                            .controls
                            .iter()
                            .find(|c| c.role == "AXButton" && ag::is_preview(&c.label))
                    })?
                });

            if let Some(btn) = browser_btn {
                if !btn.enabled || !btn.pressable {
                    return Err(wrap_post_mutation(
                        blocked("browser_unavailable"),
                        pressed_any,
                    ));
                }
                if try_press(&mut provider, &mut pressed_browser, btn.id, pressed_any)? {
                    backoff_ms = 2;
                }
            } else if has_new_tab_search {
                if let Some(btn) = current.controls.iter().find(|c| {
                    c.role == "AXButton"
                        && ag::is_clear_search(&c.label)
                        && c.enabled
                        && c.pressable
                }) {
                    if try_press(
                        &mut provider,
                        &mut pressed_clear_search,
                        btn.id,
                        pressed_any,
                    )? {
                        backoff_ms = 2;
                    }
                }
            } else if let Some(btn) = current
                .controls
                .iter()
                .find(|c| c.role == "AXButton" && ag::is_new_tab(&c.label))
            {
                if !pressed_new_tab {
                    if !btn.enabled || !btn.pressable {
                        return Err(wrap_post_mutation(
                            blocked("browser_unavailable"),
                            pressed_any,
                        ));
                    }
                    if try_press(&mut provider, &mut pressed_new_tab, btn.id, pressed_any)? {
                        backoff_ms = 2;
                    }
                }
            } else if let Some(btn) = toggle_panel_btn.filter(|btn| btn.expanded != Some(true)) {
                if !pressed_toggle_panel {
                    if !btn.enabled || !btn.pressable {
                        return Err(wrap_post_mutation(
                            blocked("browser_unavailable"),
                            pressed_any,
                        ));
                    }
                    if try_press(
                        &mut provider,
                        &mut pressed_toggle_panel,
                        btn.id,
                        pressed_any,
                    )? {
                        backoff_ms = 2;
                    }
                }
            }

            let next_deadline = if pressed_toggle_panel
                || pressed_new_tab
                || pressed_clear_search
                || pressed_browser
            {
                deadline
            } else {
                discovery_deadline
            };
            let remaining = next_deadline.saturating_duration_since(provider.readback_now());
            provider.wait_for_readback(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn new_conversation_in_project(&self, adapter: &str) -> Result<(), String> {
        match ManagedAdapter::parse(adapter) {
            Some(ManagedAdapter::Antigravity) => {
                let mut provider = self
                    .provider
                    .lock()
                    .map_err(|_| blocked("ax_lock_poisoned"))?;
                let window = capture(
                    &mut *provider,
                    ManagedAdapter::Antigravity,
                    CaptureScope::ProjectSidebar,
                    InteractiveBringToFront,
                )?;
                if let Some(id) = project_conversation_control(&window) {
                    return provider.press(&window.identity, id);
                }
            }
            Some(ManagedAdapter::Dsh) => {}
            _ => return Err(blocked("unsupported_project_navigation")),
        }
        self.shortcut(adapter, crate::platform::KEY_CODE_N, &["command".into()])
    }

    pub fn archive_conversation(&self, adapter: &str) -> Result<(), String> {
        if adapter != "antigravity" {
            return Err(blocked("unsupported_agent_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let identity = match provider.try_capture_window_identity(
            ManagedAdapter::Antigravity.bundle_id(),
            InteractiveBringToFront,
        )? {
            Some(identity) => {
                validate_target(&identity, ManagedAdapter::Antigravity.bundle_id())?;
                identity
            }
            None => {
                capture(
                    &mut *provider,
                    ManagedAdapter::Antigravity,
                    CaptureScope::FullWindow,
                    InteractiveBringToFront,
                )?
                .identity
            }
        };
        provider.archive_conversation(&identity)
    }

    pub fn active_conversation_id(&self, adapter: &str) -> Result<String, String> {
        if adapter != "antigravity" {
            return Err(blocked("unsupported_agent_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let identity = provider.capture_window_identity(
            ManagedAdapter::Antigravity.bundle_id(),
            InteractiveBringToFront,
        )?;
        validate_target(&identity, ManagedAdapter::Antigravity.bundle_id())?;
        let cid = provider.active_conversation_id(&identity)?;
        let trimmed = cid.trim();
        if trimmed.is_empty() {
            return Err(blocked("no_active_conversation"));
        }
        Ok(trimmed.to_string())
    }

    pub fn active_codex_deeplink(&self) -> Result<String, String> {
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let identity =
            provider.capture_window_identity(ManagedAdapter::Codex.bundle_id(), PreserveFocus)?;
        validate_target(&identity, ManagedAdapter::Codex.bundle_id())?;
        let deeplink = provider.active_codex_deeplink(&identity)?;
        let trimmed = deeplink.trim();
        if trimmed.is_empty() {
            return Err(blocked("no_active_conversation"));
        }
        Ok(trimmed.to_string())
    }
}
pub(crate) fn project_conversation_control(window: &ManagedWindow) -> Option<u64> {
    let title = window
        .controls
        .iter()
        .find(|c| c.role == "AXWebArea" && !c.label.trim().is_empty())
        .map_or(window.identity.title.as_str(), |c| c.label.as_str());
    let stem = title.trim().strip_suffix(" - Antigravity").map(str::trim);
    let mut project: Option<(&str, usize)> = None;
    let mut first = None;
    let mut best = None;
    for (index, control) in window.controls.iter().enumerate() {
        let label = control.label.trim();
        if matches!(control.role.as_str(), "AXLink" | "AXButton")
            && ag::is_new_conversation_in_project(label)
        {
            // Resolve the project before testing availability. A disabled active
            // project must never redirect the press to another project.
            first.get_or_insert(control);
            if let (Some(stem), Some((name, pos))) = (stem, project) {
                if index - pos <= 6
                    && (stem == name || stem.ends_with(&format!(" - {name}")))
                    && best.is_none_or(|(len, _)| name.len() >= len)
                {
                    best = Some((name.len(), control));
                }
            }
        } else if control.role == "AXButton"
            && !label.is_empty()
            && !ag::is_sidebar_section_header(label)
            && !ag::is_project_options(label)
        {
            project = Some((label, index));
        }
    }
    best.map(|(_, control)| control)
        .or(first)
        .filter(|c| c.enabled && c.pressable)
        .map(|c| c.id)
}

fn is_antigravity_browser_open(window: &ManagedWindow) -> bool {
    window.controls.iter().any(|c| {
        (matches!(c.role.as_str(), "AXComboBox" | "AXTextField") && ag::is_address_bar(&c.label))
            || (c.role == "AXButton" && ag::is_open_in_external_browser(&c.label))
    })
}
