use super::*;

impl<P: provider::ManagedAxProvider + 'static> ManagedAxControls<P> {
    pub fn codex_reasoning(&self, action: CodexReasoningAction) -> Result<(), String> {
        let (prior_owned_by_us, cached_popover) = self.begin_codex_reasoning_turn_with_popover();
        let adapter = ManagedAdapter::Codex;
        let mut provider = self
            .provider
            .lock()
            .map_err(|_| blocked("ax_lock_poisoned"))?;
        if matches!(
            action,
            CodexReasoningAction::DecreaseEffort | CodexReasoningAction::IncreaseEffort
        ) {
            if let Some((target, item_id)) = cached_popover {
                if let Ok(Some(control)) = provider.try_read_active_picker_trigger(
                    adapter.bundle_id(),
                    &target,
                    item_id,
                    InteractiveBringToFront,
                ) {
                    if control.role == "AXMenuItem" && is_codex_popover_menu_item(&control.label) {
                        let key_code = match action {
                            CodexReasoningAction::DecreaseEffort => 0x7B,
                            CodexReasoningAction::IncreaseEffort => 0x7C,
                            _ => unreachable!(),
                        };
                        if let Err(e) = provider.send_window_key(&target, key_code, &[]) {
                            if prior_owned_by_us {
                                let _ = provider.send_window_key(&target, 0x35, &[]);
                                self.set_codex_popover_owned(false);
                            }
                            return Err(e);
                        }
                        if prior_owned_by_us {
                            self.schedule_auto_dismiss(&target);
                        }
                        return Ok(());
                    }
                }
            }
        }
        let mut window = capture(
            &mut *provider,
            adapter,
            CaptureScope::FocusedPane,
            InteractiveBringToFront,
        )?;

        let popover_item_id = |w: &ManagedWindow| {
            w.controls
                .iter()
                .find(|c| c.role == "AXMenuItem" && is_codex_popover_menu_item(&c.label))
                .map(|c| c.id)
        };
        let is_popover_visible = |w: &ManagedWindow| popover_item_id(w).is_some();

        let popover_owned = if !is_popover_visible(&window) {
            let mut explicit = Vec::new();
            let mut fallback = Vec::new();
            for c in &window.controls {
                if c.role == "AXPopUpButton" && c.enabled && c.pressable {
                    if is_codex_explicit_effort_trigger(&c.label) {
                        explicit.push(c);
                    } else if is_codex_fallback_reasoning_trigger(&c.label) {
                        fallback.push(c);
                    }
                }
            }
            let candidates = if !explicit.is_empty() {
                explicit
            } else {
                fallback
            };
            let trigger = match candidates.as_slice() {
                [t] => *t,
                _ => return Err(blocked("reasoning_control_unavailable")),
            };
            provider.press(&window.identity, trigger.id)?;

            let deadline = Instant::now() + Duration::from_millis(400);
            let mut popover_appeared = false;
            let mut backoff_ms = 2u64;
            while Instant::now() < deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms);
                window = read(&mut *provider, &window.identity)?;
                if is_popover_visible(&window) {
                    popover_appeared = true;
                    break;
                }
            }
            if !popover_appeared {
                self.set_codex_popover_owned(false);
                return Err(blocked("reasoning_popover_unavailable"));
            }
            self.set_codex_popover_owned(true);
            true
        } else {
            prior_owned_by_us
        };
        self.record_codex_popover_item(&window.identity, popover_item_id(&window));

        match action {
            CodexReasoningAction::DecreaseEffort | CodexReasoningAction::IncreaseEffort => {
                let key_code = match action {
                    CodexReasoningAction::DecreaseEffort => 0x7B,
                    CodexReasoningAction::IncreaseEffort => 0x7C,
                    _ => unreachable!(),
                };
                if let Err(e) = provider.send_window_key(&window.identity, key_code, &[]) {
                    if popover_owned {
                        let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                        self.set_codex_popover_owned(false);
                    }
                    return Err(e);
                }
                if popover_owned {
                    self.schedule_auto_dismiss(&window.identity);
                }
                Ok(())
            }
            CodexReasoningAction::ToggleFastMode => {
                let fast_items: Vec<&ManagedControl> = window
                    .controls
                    .iter()
                    .filter(|c| {
                        c.role == "AXMenuItem"
                            && (c.label.trim().eq_ignore_ascii_case("enable fast mode")
                                || c.label.trim().eq_ignore_ascii_case("enable standard mode"))
                    })
                    .collect();
                let fast_item = match fast_items.as_slice() {
                    [item] => *item,
                    _ => {
                        if popover_owned {
                            let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                            self.set_codex_popover_owned(false);
                        }
                        return Err(blocked("fast_mode_unavailable"));
                    }
                };
                let initial_label = fast_item.label.trim().to_lowercase();
                let target_label = if initial_label == "enable fast mode" {
                    "enable standard mode"
                } else {
                    "enable fast mode"
                };

                if let Err(e) = provider.press(&window.identity, fast_item.id) {
                    if popover_owned {
                        let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                        self.set_codex_popover_owned(false);
                    }
                    return Err(e);
                }

                let deadline = Instant::now() + Duration::from_millis(350);
                let mut flipped = false;
                let mut backoff_ms = 2u64;
                while Instant::now() < deadline {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_readback_backoff_ms(backoff_ms);
                    let Ok(cur_window) = read(&mut *provider, &window.identity) else {
                        break;
                    };
                    if !is_popover_visible(&cur_window) {
                        self.set_codex_popover_owned(false);
                        break;
                    }
                    if cur_window.controls.iter().any(|c| {
                        c.role == "AXMenuItem" && c.label.trim().eq_ignore_ascii_case(target_label)
                    }) {
                        self.record_codex_popover_item(
                            &cur_window.identity,
                            popover_item_id(&cur_window),
                        );
                        flipped = true;
                        break;
                    }
                }
                if !flipped {
                    if popover_owned {
                        let _ = provider.send_window_key(&window.identity, 0x35, &[]);
                        self.set_codex_popover_owned(false);
                    }
                    return Err("unconfirmed:fast_mode_toggle_readback".into());
                }
                if popover_owned {
                    self.schedule_auto_dismiss(&window.identity);
                }
                Ok(())
            }
        }
    }
}
