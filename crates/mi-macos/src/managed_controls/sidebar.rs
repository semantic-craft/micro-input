use super::*;

impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    pub fn set_side_panel_open(&self, adapter: &str, open: bool) -> Result<(), String> {
        let target_adapter = managed_adapter(adapter)?;
        if !matches!(
            target_adapter,
            ManagedAdapter::Antigravity | ManagedAdapter::Codex
        ) {
            return Err(blocked("unsupported_side_panel_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let window = capture(
            &mut *provider,
            target_adapter,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        if target_adapter == ManagedAdapter::Codex {
            return self.set_codex_side_panel_open_in_window(&mut *provider, window, open);
        }
        let btn = window
            .controls
            .iter()
            .find(|c| c.role == "AXButton" && ag::is_toggle_side_panel(&c.label))
            .ok_or_else(|| blocked("side_panel_control_not_found"))?;
        if !btn.enabled || !btn.pressable {
            return Err(blocked("side_panel_unavailable"));
        }
        let btn_id = btn.id;
        let current_open = btn
            .expanded
            .ok_or_else(|| blocked("side_panel_state_unknown"))?;
        if current_open == open {
            return Ok(());
        }
        provider.press(&window.identity, btn_id)?;
        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        let deadline = Instant::now() + timeout;
        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let mut backoff_ms = 2u64;
        loop {
            let observed_expanded = match provider.read_control(&window.identity, btn_id) {
                Ok(ctrl) => ctrl.expanded,
                Err(err) if is_transient_removal(&err) => {
                    let refreshed = read(&mut *provider, &window.identity)
                        .map_err(|e| format!("unconfirmed:{e}"))?;
                    refreshed
                        .controls
                        .iter()
                        .find(|c| c.role == "AXButton" && ag::is_toggle_side_panel(&c.label))
                        .and_then(|c| c.expanded)
                }
                Err(error) => return Err(format!("unconfirmed:{error}")),
            };
            if observed_expanded == Some(open) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!(
                    "unconfirmed:{}",
                    if open {
                        "side_panel_open"
                    } else {
                        "side_panel_close"
                    }
                ));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    fn set_codex_side_panel_open_in_window(
        &self,
        provider: &mut P,
        window: ManagedWindow,
        open: bool,
    ) -> Result<(), String> {
        fn find_toggle(snapshot: &ManagedWindow) -> Option<&ManagedControl> {
            snapshot.controls.iter().find(|c| {
                matches!(
                    c.role.as_str(),
                    "AXCheckBox" | "AXToggleButton" | "AXSwitch" | "AXButton"
                ) && is_codex_side_panel_toggle(&c.label)
            })
        }
        fn observe_open(ctrl: &ManagedControl) -> Option<bool> {
            codex_side_panel_state_from_label(&ctrl.label).or(ctrl.expanded)
        }

        let btn = find_toggle(&window).ok_or_else(|| blocked("side_panel_control_not_found"))?;
        if !btn.enabled || !btn.pressable {
            return Err(blocked("side_panel_unavailable"));
        }
        let current_open = observe_open(btn).ok_or_else(|| blocked("side_panel_state_unknown"))?;
        if current_open == open {
            return Ok(());
        }
        let mut active_btn_id = btn.id;
        let mut stepped_from_full_view = !open && is_codex_full_view_step_button(&btn.label);
        let identity = window.identity;
        provider.press(&identity, active_btn_id)?;

        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        let deadline = Instant::now() + timeout;
        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let mut backoff_ms = 2u64;
        loop {
            let latest_ctrl = match provider.read_control(&identity, active_btn_id) {
                Ok(ctrl) if is_codex_side_panel_toggle(&ctrl.label) => Some(ctrl),
                Ok(_) => {
                    let refreshed =
                        read(provider, &identity).map_err(|e| format!("unconfirmed:{e}"))?;
                    find_toggle(&refreshed).cloned().inspect(|c| {
                        active_btn_id = c.id;
                    })
                }
                Err(err) if is_transient_removal(&err) => {
                    let refreshed =
                        read(provider, &identity).map_err(|e| format!("unconfirmed:{e}"))?;
                    find_toggle(&refreshed).cloned().inspect(|c| {
                        active_btn_id = c.id;
                    })
                }
                Err(error) => return Err(format!("unconfirmed:{error}")),
            };
            if let Some(ctrl) = latest_ctrl.as_ref() {
                let observed = observe_open(ctrl);
                if observed == Some(open) {
                    return Ok(());
                }
                if stepped_from_full_view
                    && !open
                    && observed == Some(true)
                    && !is_codex_full_view_step_button(&ctrl.label)
                    && ctrl.enabled
                    && ctrl.pressable
                {
                    stepped_from_full_view = false;
                    active_btn_id = ctrl.id;
                    provider.press(&identity, active_btn_id)?;
                    backoff_ms = 2;
                    continue;
                }
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!(
                    "unconfirmed:{}",
                    if open {
                        "side_panel_open"
                    } else {
                        "side_panel_close"
                    }
                ));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn set_codex_sidebar_view(
        &self,
        adapter: &str,
        view: CodexSidebarView,
    ) -> Result<(), String> {
        if ManagedAdapter::parse(adapter) != Some(ManagedAdapter::Codex) {
            return Err(blocked("unsupported_codex_sidebar_view_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let mut current = capture(
            &mut *provider,
            ManagedAdapter::Codex,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = current.identity.clone();
        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        fn find_activity_toggle(snapshot: &ManagedWindow) -> Option<&ManagedControl> {
            snapshot.controls.iter().find(|c| {
                matches!(
                    c.role.as_str(),
                    "AXCheckBox" | "AXToggleButton" | "AXSwitch" | "AXButton"
                ) && is_codex_activity_view_toggle(&c.label)
            })
        }
        fn find_collapsed_sidebar_toggle(snapshot: &ManagedWindow) -> Option<&ManagedControl> {
            snapshot.controls.iter().find(|c| {
                matches!(
                    c.role.as_str(),
                    "AXButton" | "AXCheckBox" | "AXToggleButton"
                ) && (is_codex_open_sidebar_button(&c.label)
                    || (is_codex_toggle_sidebar_button(&c.label)
                        && !is_codex_hide_sidebar_button(&c.label)
                        && c.expanded == Some(false)))
            })
        }
        fn observe_activity_active(
            snapshot: Option<&ManagedWindow>,
            ctrl: &ManagedControl,
        ) -> Option<bool> {
            codex_activity_view_state_from_label(&ctrl.label)
                .or(ctrl.expanded)
                .or_else(|| {
                    snapshot.and_then(|win| {
                        win.controls
                            .iter()
                            .any(|c| is_codex_activity_view_active_marker(&c.label))
                            .then_some(true)
                    })
                })
        }

        if find_activity_toggle(&current).is_none() {
            let toggle = find_collapsed_sidebar_toggle(&current)
                .ok_or_else(|| blocked("codex_activity_view_control_not_found"))?;
            if !toggle.enabled || !toggle.pressable {
                return Err(blocked("codex_activity_view_unavailable"));
            }
            let toggle_id = toggle.id;
            provider.press(&identity, toggle_id)?;
            let expand_deadline = Instant::now() + timeout;
            let mut backoff_ms = 2u64;
            loop {
                let polled = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                if find_activity_toggle(&polled).is_some() {
                    current = polled;
                    break;
                }
                let now = Instant::now();
                if now >= expand_deadline {
                    return Err(blocked("codex_activity_view_control_not_found"));
                }
                let remaining = expand_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
            }
        }

        let want_active = matches!(view, CodexSidebarView::Activity);
        let trigger = find_activity_toggle(&current)
            .ok_or_else(|| blocked("codex_activity_view_control_not_found"))?;
        if !trigger.enabled || !trigger.pressable {
            return Err(blocked("codex_activity_view_unavailable"));
        }
        let current_active = observe_activity_active(Some(&current), trigger)
            .ok_or_else(|| blocked("codex_activity_view_state_unknown"))?;
        if current_active == want_active {
            return Ok(());
        }
        let mut trigger_id = trigger.id;
        provider.press(&identity, trigger_id)?;

        let deadline = Instant::now() + timeout;
        let is_transient_removal = |err: &str| {
            matches!(
                err,
                "blocked:ax_control_removed" | "blocked:ax_target_missing"
            )
        };
        let mut backoff_ms = 2u64;
        loop {
            let observed_active = match provider.read_control(&identity, trigger_id) {
                Ok(ctrl) if is_codex_activity_view_toggle(&ctrl.label) => {
                    match observe_activity_active(None, &ctrl) {
                        Some(state) => Some(state),
                        None => {
                            let refreshed =
                                read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                            find_activity_toggle(&refreshed).and_then(|c| {
                                trigger_id = c.id;
                                observe_activity_active(Some(&refreshed), c)
                            })
                        }
                    }
                }
                Ok(_) => {
                    let refreshed = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                    find_activity_toggle(&refreshed).and_then(|c| {
                        trigger_id = c.id;
                        observe_activity_active(Some(&refreshed), c)
                    })
                }
                Err(err) if is_transient_removal(&err) => {
                    let refreshed = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                    find_activity_toggle(&refreshed).and_then(|c| {
                        trigger_id = c.id;
                        observe_activity_active(Some(&refreshed), c)
                    })
                }
                Err(error) => return Err(unconfirmed_error(error)),
            };
            if observed_active == Some(want_active) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!(
                    "unconfirmed:{}",
                    if want_active {
                        "codex_activity_view_open"
                    } else {
                        "codex_activity_view_close"
                    }
                ));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_readback_backoff_ms(backoff_ms);
        }
    }

    pub fn set_sidebar_grouping(
        &self,
        adapter: &str,
        grouping: AntigravitySidebarGrouping,
    ) -> Result<(), String> {
        if !matches!(
            ManagedAdapter::parse(adapter),
            Some(ManagedAdapter::Antigravity)
        ) {
            return Err(blocked("unsupported_sidebar_grouping_adapter"));
        }
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        let mut current = capture(
            &mut *provider,
            ManagedAdapter::Antigravity,
            CaptureScope::FullWindow,
            InteractiveBringToFront,
        )?;
        let identity = current.identity.clone();
        let timeout = if self.readback_timeout.is_zero() {
            Duration::from_millis(900)
        } else {
            self.readback_timeout
        };
        let focus_settle = if self.readback_timeout >= Duration::from_millis(100) {
            Duration::from_millis(35)
        } else {
            Duration::ZERO
        };
        let escape_settle = if self.readback_timeout >= Duration::from_millis(100) {
            Duration::from_millis(30)
        } else {
            Duration::ZERO
        };

        if find_customize_sidebar_trigger(&current).is_none() {
            let toggle = find_collapsed_sidebar_toggle(&current)
                .ok_or_else(|| blocked("sidebar_customize_control_not_found"))?;
            if !toggle.enabled || !toggle.pressable {
                return Err(blocked("sidebar_customize_unavailable"));
            }
            let toggle_id = toggle.id;
            provider.press(&identity, toggle_id)?;
            let expand_deadline = Instant::now() + timeout;
            let mut backoff_ms = 2u64;
            loop {
                let polled = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                if find_customize_sidebar_trigger(&polled).is_some() {
                    current = polled;
                    break;
                }
                let now = Instant::now();
                if now >= expand_deadline {
                    return Err(blocked("sidebar_customize_control_not_found"));
                }
                let remaining = expand_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
            }
        }

        let trigger = find_customize_sidebar_trigger(&current)
            .ok_or_else(|| blocked("sidebar_customize_control_not_found"))?;
        if !trigger.enabled || !trigger.pressable {
            return Err(blocked("sidebar_customize_unavailable"));
        }
        let trigger_id = trigger.id;
        let trigger_expanded = trigger.expanded;

        if find_group_by_menu_item(&current).is_none()
            && matching_sidebar_grouping_options(&current, grouping).is_empty()
        {
            if trigger_expanded != Some(true) {
                provider.press(&identity, trigger_id)?;
            }
            let menu_deadline = Instant::now() + timeout;
            let mut backoff_ms = 2u64;
            loop {
                let polled = read(&mut *provider, &identity).map_err(unconfirmed_error)?;
                if find_group_by_menu_item(&polled).is_some() {
                    current = polled;
                    break;
                }
                let now = Instant::now();
                if now >= menu_deadline {
                    if find_customize_sidebar_trigger(&polled)
                        .is_some_and(|c| c.expanded == Some(true))
                    {
                        let _ = provider.send_window_key(&identity, 0x35, &[]);
                    }
                    return Err("unconfirmed:sidebar_customize_menu_open".into());
                }
                let remaining = menu_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
            }
        }

        if find_group_by_menu_item(&current)
            .is_some_and(|item| group_by_menu_item_matches_grouping(&item.label, grouping))
        {
            let close_timeout = timeout.min(Duration::from_millis(400));
            let close_deadline = Instant::now() + close_timeout;
            let escape_fallback_at =
                Instant::now() + (close_timeout / 3).min(Duration::from_millis(120));
            let mut sent_escape = false;
            let close_with_escape = |provider: &mut P, snapshot: &ManagedWindow| {
                let has_submenu = has_sidebar_grouping_submenu_items(snapshot);
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                if has_submenu {
                    if !escape_settle.is_zero() {
                        std::thread::sleep(escape_settle);
                    }
                    let _ = provider.send_window_key(&identity, 0x35, &[]);
                }
            };
            if let Some(close_trigger) = find_customize_sidebar_trigger(&current)
                .filter(|c| c.enabled && c.pressable && c.expanded == Some(true))
            {
                if provider.press(&identity, close_trigger.id).is_err() {
                    close_with_escape(&mut *provider, &current);
                    sent_escape = true;
                }
            } else {
                close_with_escape(&mut *provider, &current);
                sent_escape = true;
            }
            let mut close_backoff_ms = 2u64;
            loop {
                if let Ok(polled) = read(&mut *provider, &identity) {
                    if is_sidebar_customize_menu_closed(&polled) {
                        return Ok(());
                    }
                    if !sent_escape && Instant::now() >= escape_fallback_at {
                        close_with_escape(&mut *provider, &polled);
                        sent_escape = true;
                        close_backoff_ms = 2;
                    }
                }
                let now = Instant::now();
                if now >= close_deadline {
                    if !sent_escape {
                        close_with_escape(&mut *provider, &current);
                    }
                    return Ok(());
                }
                let remaining = close_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(close_backoff_ms)));
                close_backoff_ms = next_readback_backoff_ms(close_backoff_ms);
            }
        }

        let initial_options = matching_sidebar_grouping_options(&current, grouping);
        if initial_options.len() > 1 {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(blocked("sidebar_grouping_option_unavailable"));
        }
        if initial_options.is_empty() {
            let Some(group_by_item) = find_group_by_menu_item(&current) else {
                dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                return Err(blocked("sidebar_grouping_option_unavailable"));
            };
            let group_by_id = group_by_item.id;
            if let Err(error) = provider.focus_control(&identity, group_by_id) {
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                return Err(error);
            }
            if !focus_settle.is_zero() {
                std::thread::sleep(focus_settle);
            }
            if let Err(error) = provider.activate_window(&identity) {
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                return Err(error);
            }
            if let Err(error) = provider.send_window_key(&identity, 0x7C, &[]) {
                let _ = provider.send_window_key(&identity, 0x35, &[]);
                return Err(error);
            }
            let submenu_deadline = Instant::now() + timeout;
            let mut submenu_backoff_ms = 2u64;
            loop {
                let polled = match read(&mut *provider, &identity) {
                    Ok(window) => window,
                    Err(error) => {
                        dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                        return Err(unconfirmed_error(error));
                    }
                };
                let options = matching_sidebar_grouping_options(&polled, grouping);
                if options.len() == 1 {
                    current = polled;
                    break;
                }
                if options.len() > 1 {
                    dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                    return Err(blocked("sidebar_grouping_option_unavailable"));
                }
                let now = Instant::now();
                if now >= submenu_deadline {
                    dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                    return Err("unconfirmed:sidebar_grouping_submenu_open".into());
                }
                let remaining = submenu_deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(submenu_backoff_ms)));
                submenu_backoff_ms = next_readback_backoff_ms(submenu_backoff_ms);
            }
        }

        let target_options = matching_sidebar_grouping_options(&current, grouping);
        let [target_option] = target_options.as_slice() else {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(blocked("sidebar_grouping_option_unavailable"));
        };
        if !target_option.enabled || !target_option.pressable {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(blocked("sidebar_grouping_option_unavailable"));
        }
        let target_option_id = target_option.id;
        if let Err(error) = provider.press(&identity, target_option_id) {
            dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
            return Err(error);
        }

        let readback_deadline = Instant::now() + timeout;
        let mut readback_backoff_ms = 2u64;
        loop {
            let polled = match read(&mut *provider, &identity) {
                Ok(window) => window,
                Err(error) => {
                    dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                    return Err(unconfirmed_error(error));
                }
            };
            if is_sidebar_customize_menu_closed(&polled) {
                return Ok(());
            }
            let now = Instant::now();
            if now >= readback_deadline {
                dismiss_sidebar_menus_with_escape(&mut *provider, &identity, escape_settle);
                return Err("unconfirmed:sidebar_grouping_readback".into());
            }
            let remaining = readback_deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(readback_backoff_ms)));
            readback_backoff_ms = next_readback_backoff_ms(readback_backoff_ms);
        }
    }
}
fn find_customize_sidebar_trigger(window: &ManagedWindow) -> Option<&ManagedControl> {
    window
        .controls
        .iter()
        .find(|c| c.role == "AXPopUpButton" && ag::is_customize_sidebar(&c.label))
}

fn find_collapsed_sidebar_toggle(window: &ManagedWindow) -> Option<&ManagedControl> {
    window.controls.iter().find(|c| {
        c.role == "AXButton"
            && (ag::is_open_sidebar(&c.label)
                || (ag::is_toggle_sidebar(&c.label) && c.expanded == Some(false)))
    })
}

fn find_group_by_menu_item(window: &ManagedWindow) -> Option<&ManagedControl> {
    window
        .controls
        .iter()
        .find(|c| c.role == "AXMenuItem" && ag::is_group_by_menu_item(&c.label))
}

fn group_by_menu_item_matches_grouping(label: &str, grouping: AntigravitySidebarGrouping) -> bool {
    match grouping {
        AntigravitySidebarGrouping::Status => ag::group_by_menu_item_matches_status(label),
        AntigravitySidebarGrouping::Project => ag::group_by_menu_item_matches_project(label),
    }
}

fn matching_sidebar_grouping_options(
    window: &ManagedWindow,
    grouping: AntigravitySidebarGrouping,
) -> Vec<&ManagedControl> {
    window
        .controls
        .iter()
        .filter(|c| {
            c.role == "AXMenuItem"
                && match grouping {
                    AntigravitySidebarGrouping::Status => ag::is_group_by_status(&c.label),
                    AntigravitySidebarGrouping::Project => ag::is_group_by_project(&c.label),
                }
        })
        .collect()
}

fn has_sidebar_grouping_submenu_items(window: &ManagedWindow) -> bool {
    window.controls.iter().any(|c| {
        c.role == "AXMenuItem"
            && (ag::is_group_by_status(&c.label) || ag::is_group_by_project(&c.label))
    })
}

fn is_sidebar_customize_menu_closed(window: &ManagedWindow) -> bool {
    let trigger_expanded =
        find_customize_sidebar_trigger(window).is_some_and(|c| c.expanded == Some(true));
    !trigger_expanded
        && find_group_by_menu_item(window).is_none()
        && !has_sidebar_grouping_submenu_items(window)
}

fn unconfirmed_error(error: String) -> String {
    if error.starts_with("unconfirmed:") {
        error
    } else {
        format!("unconfirmed:{error}")
    }
}

fn dismiss_sidebar_menus_with_escape<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    settle: Duration,
) {
    let _ = provider.send_window_key(target, 0x35, &[]);
    if !settle.is_zero() {
        std::thread::sleep(settle);
    }
    let _ = provider.send_window_key(target, 0x35, &[]);
}
