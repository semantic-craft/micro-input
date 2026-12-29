use super::*;

impl ManagedAxProvider for NativeAxProvider {
    fn retain_target(&mut self, identity: &ManagedWindowIdentity) -> Result<(), String> {
        if self
            .retained_targets
            .iter()
            .any(|target| target.identity == *identity)
        {
            return Ok(());
        }
        let target = self
            .target_for(identity)
            .cloned()
            .ok_or_else(|| blocked("ax_target_missing"))?;
        self.retained_targets.push(target);
        Ok(())
    }
    fn release_target(&mut self, identity: &ManagedWindowIdentity) {
        self.retained_targets
            .retain(|target| target.identity != *identity);
    }
    fn activate_window(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        self.activate_window_inner(target).map(|_| ())
    }

    fn process_has_exited(&self, pid: i32) -> bool {
        pid > 0
            && unsafe { libc::kill(pid, 0) } == -1
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }
    fn capture(
        &mut self,
        bundle_id: &str,
        scope: CaptureScope,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let previous_target = self.target.clone();
        let (identity, window) = self.register_captured_window(bundle_id, activation)?;
        let pid = identity.pid;
        let window_id = identity.window_id;
        if scope == CaptureScope::ProjectSidebar {
            if bundle_id != ManagedAdapter::Antigravity.bundle_id() {
                return Err(blocked("unsupported_project_navigation"));
            }
            self.project_sidebar = Some(identity.clone());
        }
        let snapshot = self.read(&identity)?;
        let require_focused_pane = match scope {
            CaptureScope::FullWindow | CaptureScope::ProjectSidebar => return Ok(snapshot),
            CaptureScope::FocusedPane | CaptureScope::Scroll => true,
            CaptureScope::WindowKey => false,
        };
        let input_controls: Vec<_> = snapshot
            .controls
            .iter()
            .filter(|control| control.enabled && control.editable && control.role == "AXTextArea")
            .filter_map(|control| {
                self.control_paths
                    .iter()
                    .find(|(id, _)| *id == control.id)
                    .map(|(_, path)| (control, path.clone()))
            })
            .collect();
        let input_paths: Vec<_> = input_controls
            .iter()
            .map(|(_, path)| path.clone())
            .collect();
        let mut focus_path = Vec::new();
        if input_paths.len() > 1 {
            let mut focused = self
                .target
                .as_ref()
                .unwrap()
                .window
                .application
                .attr("AXFocusedUIElement")?;
            let deadline = Instant::now() + Duration::from_millis(300);
            for _ in 0..MAX_DEPTH {
                let Some(element) = focused else {
                    break;
                };
                if Instant::now() >= deadline {
                    break;
                }
                focus_path.push(self.register(&element)?);
                if unsafe { CFEqual(element.0, window.0) } != 0 {
                    break;
                }
                focused = element.attr("AXParent")?;
            }
            focus_path.reverse();
        }
        let scope_selection =
            match crate::managed_controls::select_input_scope(&input_paths, &focus_path) {
                Ok(selection) => Ok(selection),
                Err(err) => {
                    let primary_paths: Vec<_> = input_controls
                        .iter()
                        .filter(|(control, _)| {
                            !crate::managed_controls::is_side_question_input(control)
                        })
                        .map(|(_, path)| path.clone())
                        .collect();
                    if primary_paths.len() < input_paths.len() {
                        if primary_paths.len() == 1 {
                            self.last_capture_snapshot = Some((Instant::now(), snapshot.clone()));
                            return Ok(snapshot);
                        } else if primary_paths.len() > 1 {
                            crate::managed_controls::select_input_scope(&primary_paths, &focus_path)
                        } else {
                            Err(err)
                        }
                    } else {
                        Err(err)
                    }
                }
            };
        let scope_element_id = match scope_selection {
            Ok(Some(id)) => id,
            Ok(None) => {
                if let [(_, input_path)] = input_controls.as_slice() {
                    self.seed_composer_scope_from_capture(
                        &identity,
                        input_path,
                        &snapshot.controls,
                    );
                }
                self.last_capture_snapshot = Some((Instant::now(), snapshot.clone()));
                return Ok(snapshot);
            }
            Err(err) if require_focused_pane => return Err(err),
            Err(_) => {
                self.last_capture_snapshot = Some((Instant::now(), snapshot.clone()));
                return Ok(snapshot);
            }
        };
        let scope = self.element(scope_element_id)?;
        let scope_id = self.scope_identity(pid, window_id, &scope, previous_target.as_ref())?;
        let mut identity = identity;
        identity.scope_id = scope_id;
        let target = self.target.as_mut().unwrap();
        target.identity = identity.clone();
        target.scope = scope;
        let controls: Vec<_> = snapshot
            .controls
            .into_iter()
            .filter(|control| {
                self.control_paths
                    .iter()
                    .any(|(id, path)| *id == control.id && path.contains(&scope_element_id))
            })
            .collect();
        let scoped = ManagedWindow { identity, controls };
        self.last_capture_snapshot = Some((Instant::now(), scoped.clone()));
        Ok(scoped)
    }

    fn capture_window_identity(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindowIdentity, String> {
        self.register_captured_window(bundle_id, activation)
            .map(|(identity, _)| identity)
    }
    fn try_capture_window_identity(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<Option<ManagedWindowIdentity>, String> {
        self.capture_window_identity(bundle_id, activation)
            .map(Some)
    }
    fn try_read_active_picker_trigger(
        &mut self,
        bundle_id: &str,
        target: &ManagedWindowIdentity,
        trigger_id: u64,
        activation: WindowActivationPolicy,
    ) -> Result<Option<ManagedControl>, String> {
        if target.bundle_id != bundle_id {
            return Ok(None);
        }
        let Some(current) = self
            .target
            .as_ref()
            .filter(|current| current.identity == *target)
        else {
            return Ok(None);
        };
        let Ok(active_window) = CapturedWindow::capture(bundle_id, true) else {
            return Ok(None);
        };
        if active_window.pid != target.pid
            || unsafe { CFEqual(active_window.element.0, current.window.element.0) } == 0
        {
            return Ok(None);
        }
        if activation == WindowActivationPolicy::InteractiveBringToFront {
            let Ok(live_title) = self.activate_window_inner(target) else {
                return Ok(None);
            };
            if live_title != target.title {
                return Ok(None);
            }
        }
        match self.checked_exact_control(target, trigger_id) {
            Ok((control, _)) => Ok(Some(control)),
            Err(_) => Ok(None),
        }
    }
    fn try_fast_scroll(
        &mut self,
        bundle_id: &str,
        request: &DialScrollRequest,
        activation: WindowActivationPolicy,
    ) -> Option<Result<(), String>> {
        if request.jump_to_bottom
            || (request.sidebar && bundle_id == ManagedAdapter::Antigravity.bundle_id())
        {
            return None;
        }
        let cached = self.scroll_fast_target.as_ref()?.clone();
        if cached.identity.bundle_id != bundle_id
            || cached.sidebar != request.sidebar
            || cached.updated_at.elapsed() > Duration::from_secs(2)
        {
            self.scroll_fast_target = None;
            return None;
        }
        let Some(current) = self
            .target
            .as_ref()
            .filter(|current| current.identity == cached.identity)
        else {
            self.scroll_fast_target = None;
            return None;
        };
        let Ok(active_window) = CapturedWindow::capture(bundle_id, true) else {
            self.scroll_fast_target = None;
            return None;
        };
        if active_window.pid != cached.identity.pid
            || unsafe { CFEqual(active_window.element.0, current.window.element.0) } == 0
        {
            self.scroll_fast_target = None;
            return None;
        }
        if activation == WindowActivationPolicy::InteractiveBringToFront {
            let Ok(live_title) = self.activate_window_inner(&cached.identity) else {
                self.scroll_fast_target = None;
                return None;
            };
            if live_title != cached.identity.title {
                self.scroll_fast_target = None;
                return None;
            }
        }
        let Ok((app, window)) = self.validate(&cached.identity) else {
            self.scroll_fast_target = None;
            return None;
        };
        match cached.backend {
            ScrollFastBackend::ScrollBar(ref bar) => {
                if bar.pid() != Some(cached.identity.pid)
                    || !self.element_in_window(
                        bar,
                        &window,
                        cached.identity.pid,
                        Instant::now() + Duration::from_millis(200),
                    )
                    || bar.settable("AXValue") != Ok(true)
                {
                    self.scroll_fast_target = None;
                    return None;
                }
                let Ok(attrs) = bar.attributes(
                    &["AXValue", "AXMinValue", "AXMaxValue"],
                    Instant::now() + Duration::from_millis(200),
                ) else {
                    self.scroll_fast_target = None;
                    return None;
                };
                let mut iter = attrs.into_iter();
                let Some(current_val) = iter.next().flatten().and_then(|v| v.number()) else {
                    self.scroll_fast_target = None;
                    return None;
                };
                let Some(min) = iter.next().flatten().and_then(|v| v.number()) else {
                    self.scroll_fast_target = None;
                    return None;
                };
                let Some(max) = iter.next().flatten().and_then(|v| v.number()) else {
                    self.scroll_fast_target = None;
                    return None;
                };
                if max <= min {
                    self.scroll_fast_target = None;
                    return None;
                }
                let next = (current_val
                    + (max - min) * f64::from(request.clamped_delta_lines()) / 100.0)
                    .clamp(min, max);
                let value = unsafe {
                    Owned::from_create(CFNumberCreate(
                        std::ptr::null(),
                        13,
                        (&next as *const f64).cast(),
                    ))
                }?;
                let res = write_with_readback(
                    || bar.set("AXValue", value.0),
                    || {
                        self.validate(&cached.identity)?;
                        Ok(bar
                            .attr("AXValue")?
                            .and_then(|value| value.number())
                            .is_some_and(|value| (value - next).abs() <= 0.001 * (max - min)))
                    },
                    "scroll_readback",
                );
                match res {
                    Ok(()) => {
                        if let Some(slot) = self.scroll_fast_target.as_mut() {
                            slot.updated_at = Instant::now();
                        }
                        Some(Ok(()))
                    }
                    Err(err) if err.starts_with("unconfirmed:") => Some(Err(err)),
                    Err(_) => {
                        self.scroll_fast_target = None;
                        None
                    }
                }
            }
            ScrollFastBackend::TargetedEvent {
                point,
                window_bounds,
            } => {
                let live_bounds = match window.rect() {
                    Ok(Some(rect)) if rect.approx_eq(window_bounds) => rect,
                    _ => {
                        self.scroll_fast_target = None;
                        return None;
                    }
                };
                let _ = live_bounds;
                if !self.hit_is_passive_target(
                    &app,
                    &window,
                    cached.identity.pid,
                    point,
                    Instant::now() + Duration::from_millis(200),
                ) {
                    self.scroll_fast_target = None;
                    return None;
                }
                let delta = request.clamped_delta_lines();
                if delta == 0 {
                    if let Some(slot) = self.scroll_fast_target.as_mut() {
                        slot.updated_at = Instant::now();
                    }
                    return Some(Ok(()));
                }
                let event = unsafe {
                    Owned::from_create(CGEventCreateScrollWheelEvent2(
                        std::ptr::null_mut(),
                        1,
                        1,
                        -delta,
                        0,
                        0,
                    ))
                }?;
                unsafe {
                    CGEventSetLocation(event.0.cast_mut(), point);
                    CGEventSetFlags(event.0.cast_mut(), 0);
                }
                if self.validate(&cached.identity).is_err() {
                    self.scroll_fast_target = None;
                    return None;
                }
                unsafe { CGEventPostToPid(cached.identity.pid, event.0.cast_mut()) };
                if let Some(slot) = self.scroll_fast_target.as_mut() {
                    slot.updated_at = Instant::now();
                }
                Some(Err("unconfirmed:scroll_dispatched".into()))
            }
        }
    }
    fn capture_picker_menu(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let (identity, _) = self.register_captured_window(bundle_id, activation)?;
        self.read_picker_menu(&identity)
    }
    fn read_picker_menu(
        &mut self,
        target: &ManagedWindowIdentity,
    ) -> Result<ManagedWindow, String> {
        self.validate(target)?;
        if self
            .target
            .as_ref()
            .is_none_or(|current| current.identity != *target)
        {
            self.target = self.target_for(target).cloned();
            self.elements.clear();
            self.composer_scope = None;
            self.last_web_area_ids.clear();
        }
        self.project_sidebar = None;
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        self.picker_menu = Some(target.clone());
        let scope = self
            .target_for(target)
            .ok_or_else(|| blocked("ax_target_missing"))?
            .scope
            .clone();
        let observation = observe_window(
            scope,
            ObservationPurpose::ModelPickerMenu {
                antigravity: target.bundle_id == ManagedAdapter::Antigravity.bundle_id(),
            },
        )?;
        self.control_paths.clear();
        let mut controls = Vec::new();
        let mut paths: Vec<Vec<u64>> = Vec::with_capacity(observation.nodes.len());
        for node in &observation.nodes {
            let id = self.register(&node.element)?;
            let mut path = node
                .parent
                .map(|index| paths[index].clone())
                .unwrap_or_default();
            path.push(id);
            paths.push(path.clone());
            if let Some(control) = Self::picker_menu_control_from_node(id, &node.data) {
                self.control_paths.push((id, path));
                controls.push(control);
            }
        }
        self.validate(target)?;
        Ok(ManagedWindow {
            identity: target.clone(),
            controls,
        })
    }
    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        self.read_window(target)
    }
    fn read_container(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        let (_, _, title_before) =
            self.validate_with_mode(target, TargetValidationMode::ContainerOnly)?;
        let scope = self
            .target_for(target)
            .ok_or_else(|| blocked("ax_target_missing"))?
            .scope
            .clone();
        let purpose = if target.bundle_id == ManagedAdapter::Antigravity.bundle_id() {
            ObservationPurpose::AntigravityControls
        } else {
            ObservationPurpose::Controls
        };
        let observation = observe_window(scope, purpose)?;
        let controls = Self::controls_from_observation_for_bundle(&observation, &target.bundle_id);
        let (_, _, title_after) =
            self.validate_with_mode(target, TargetValidationMode::ContainerOnly)?;
        if title_before != title_after {
            return Err(blocked("target_window_changed"));
        }
        Ok(ManagedWindow {
            identity: ManagedWindowIdentity {
                title: title_after,
                ..target.clone()
            },
            controls,
        })
    }
    fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        self.scroll_fast_target = None;
        let checked = self.checked_control_fast(target, control);
        self.project_sidebar = None;
        self.picker_menu = None;
        let (control, element) = checked?;
        if !control.enabled || !control.pressable {
            return Err(blocked("ax_control_not_pressable"));
        }
        element.action("AXPress")
    }
    fn read_control(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
    ) -> Result<ManagedControl, String> {
        self.checked_exact_control(target, control)
            .map(|(metadata, _)| metadata)
    }
    fn read_focused_input(
        &mut self,
        target: &ManagedWindowIdentity,
    ) -> Result<Option<ManagedControl>, String> {
        Ok(self
            .read_focused_input_with_roles(target)?
            .map(|(control, _, _, _)| control))
    }
    fn try_capture_focused_input(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<Option<(ManagedWindowIdentity, ManagedControl)>, String> {
        let (identity, _) = self.register_captured_window(bundle_id, activation)?;
        match self.read_focused_input(&identity)? {
            Some(control) => Ok(Some((identity, control))),
            None => Ok(None),
        }
    }
    fn try_capture_focused_composer(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<Option<(ManagedWindow, u64)>, String> {
        let (identity, _) = self.register_captured_window(bundle_id, activation)?;
        let Some((focused_control, path, path_ids, roles)) =
            self.read_focused_input_with_roles(&identity)?
        else {
            return Ok(None);
        };
        let focused_id = focused_control.id;
        let deadline = Instant::now() + Duration::from_millis(300);
        for candidate_idx in composer_ancestor_candidates_for_bundle(bundle_id, &roles) {
            if Instant::now() >= deadline {
                break;
            }
            let composer_el = &path[candidate_idx];
            let prefix_path = &path_ids[..candidate_idx];
            let Ok(Some(composer_window)) =
                self.scan_composer_subtree(&identity, composer_el, prefix_path, deadline)
            else {
                continue;
            };
            let has_focused_input = composer_window
                .controls
                .iter()
                .any(|c| c.id == focused_id && c.editable && c.focused);
            if has_focused_input
                && Self::composer_has_recognized_action(bundle_id, &composer_window.controls)
            {
                self.composer_scope = Some(ComposerScope {
                    identity: identity.clone(),
                    element: composer_el.clone(),
                    prefix_path: prefix_path.to_vec(),
                });
                self.last_composer_snapshot = Some((Instant::now(), composer_window.clone()));
                return Ok(Some((composer_window, focused_id)));
            }
        }
        Ok(None)
    }
    fn read_composer(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        if let Some(composer_window) = self.try_read_cached_composer(target)? {
            return Ok(composer_window);
        }
        self.read(target)
    }
    fn focus(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        self.picker_menu = None;
        self.scroll_fast_target = None;
        let (metadata, element) = self.checked_exact_control(target, control)?;
        if !metadata.enabled || !metadata.editable || !element.settable("AXFocused")? {
            return Err(blocked("ax_input_not_focusable"));
        }
        self.activate_window(target)?;
        self.validate(target).map_err(unconfirmed)?;
        element.set("AXFocused", unsafe { kCFBooleanTrue })
    }
    fn focus_control(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
    ) -> Result<(), String> {
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        self.picker_menu = None;
        self.scroll_fast_target = None;
        let (metadata, element) = self.checked_exact_control(target, control)?;
        if !metadata.enabled || !element.settable("AXFocused")? {
            return Err(blocked("ax_control_not_focusable"));
        }
        self.activate_window(target)?;
        self.validate(target).map_err(unconfirmed)?;
        element.set("AXFocused", unsafe { kCFBooleanTrue })
    }
    fn scroll(
        &mut self,
        target: &ManagedWindowIdentity,
        request: &DialScrollRequest,
    ) -> Result<(), String> {
        self.last_composer_snapshot = None;
        self.picker_menu = None;
        if request.sidebar && target.bundle_id == ManagedAdapter::Antigravity.bundle_id() {
            let direction = if request.delta_lines < 0 {
                SidebarStepDirection::Previous
            } else {
                SidebarStepDirection::Next
            };
            return self.step_sidebar_conversation(target, direction);
        }
        let snapshot = match self.last_capture_snapshot.take() {
            Some((captured_at, snapshot))
                if snapshot.identity == *target
                    && captured_at.elapsed() <= Duration::from_millis(50) =>
            {
                self.validate(target)?;
                snapshot
            }
            _ => self.read(target)?,
        };
        if request.jump_to_bottom && !request.sidebar {
            let buttons = matching_scroll_bottom_buttons(&snapshot.controls);
            if let [button] = buttons.as_slice() {
                let button_id = button.id;
                let button_label = button.label.clone();
                self.press(target, button_id)?;
                let deadline = Instant::now() + Duration::from_millis(400);
                let mut backoff_ms = 2u64;
                loop {
                    match self.checked_exact_control(target, button_id) {
                        Ok((ctrl, _))
                            if ctrl.enabled && ctrl.pressable && ctrl.label == button_label => {}
                        _ => {
                            let current = self
                                .read(target)
                                .map_err(|error| format!("unconfirmed:{error}"))?;
                            if !current.controls.iter().any(|control| {
                                control.enabled
                                    && control.pressable
                                    && control.label == button_label
                            }) {
                                return Ok(());
                            }
                        }
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        return Err("unconfirmed:scroll_bottom_readback".into());
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                    backoff_ms = next_poll_backoff_ms(backoff_ms);
                }
            }
            if buttons.len() > 1 {
                return Err(blocked("ambiguous_scroll_bottom_control"));
            }
        }
        let inputs: Vec<_> = snapshot
            .controls
            .iter()
            .filter(|control| control.role == "AXTextArea" && control.editable && control.enabled)
            .collect();
        let input = if let [input] = inputs.as_slice() {
            *input
        } else if inputs.len() > 1 {
            let focused: Vec<_> = inputs
                .iter()
                .copied()
                .filter(|control| control.focused)
                .collect();
            if let [input] = focused.as_slice() {
                *input
            } else {
                let primary: Vec<_> = inputs
                    .iter()
                    .copied()
                    .filter(|control| !crate::managed_controls::is_side_question_input(control))
                    .collect();
                let [input] = primary.as_slice() else {
                    return Err(blocked("ambiguous_or_missing_input"));
                };
                *input
            }
        } else {
            return Err(blocked("ambiguous_or_missing_input"));
        };
        let input_rect = self
            .element(input.id)?
            .rect()?
            .ok_or_else(|| blocked("input_geometry_unavailable"))?;
        let mut candidates: Vec<Owned> = Vec::new();
        for control in snapshot
            .controls
            .iter()
            .filter(|control| control.role == "AXScrollArea")
        {
            let area = self.element(control.id)?;
            let Some(rect) = area.rect()? else {
                continue;
            };
            let overlap = (rect.origin.x + rect.size.width)
                .min(input_rect.origin.x + input_rect.size.width)
                - rect.origin.x.max(input_rect.origin.x);
            let matches_region = if request.sidebar {
                rect.origin.x + rect.size.width <= input_rect.origin.x
                    && rect.size.height > input_rect.size.height
            } else {
                overlap >= input_rect.size.width * 0.75
            };
            if !matches_region {
                continue;
            }
            let Some(bar) = area.attr("AXVerticalScrollBar")? else {
                continue;
            };
            if bar.settable("AXValue")?
                && !candidates
                    .iter()
                    .any(|old| unsafe { CFEqual(old.0, bar.0) } != 0)
            {
                candidates.push(bar);
            }
        }
        if candidates.is_empty() {
            return self.scroll_with_targeted_event(
                target,
                input_rect,
                &snapshot.controls,
                request,
            );
        }
        let [bar] = candidates.as_slice() else {
            return Err(blocked("ambiguous_or_missing_target_scrollbar"));
        };
        if bar.pid() != Some(target.pid) {
            return Err(blocked("scrollbar_pid_mismatch"));
        }
        let mut bar_attrs = bar
            .attributes(
                &["AXValue", "AXMinValue", "AXMaxValue"],
                Instant::now() + Duration::from_millis(200),
            )?
            .into_iter();
        let current = bar_attrs
            .next()
            .flatten()
            .and_then(|v| v.number())
            .ok_or_else(|| blocked("scroll_position_unavailable"))?;
        let min = bar_attrs
            .next()
            .flatten()
            .and_then(|v| v.number())
            .ok_or_else(|| blocked("scroll_range_unavailable"))?;
        let max = bar_attrs
            .next()
            .flatten()
            .and_then(|v| v.number())
            .ok_or_else(|| blocked("scroll_range_unavailable"))?;
        if max <= min {
            return Err(blocked("scroll_range_invalid"));
        }
        let next = if request.jump_to_bottom {
            max
        } else {
            (current + (max - min) * f64::from(request.clamped_delta_lines()) / 100.0)
                .clamp(min, max)
        };
        self.validate(target)?;
        let value = unsafe {
            Owned::from_create(CFNumberCreate(
                std::ptr::null(),
                13,
                (&next as *const f64).cast(),
            ))
        }
        .ok_or_else(|| blocked("scroll_value_unavailable"))?;
        let res = write_with_readback(
            || bar.set("AXValue", value.0),
            || {
                self.validate(target)?;
                Ok(bar
                    .attr("AXValue")?
                    .and_then(|value| value.number())
                    .is_some_and(|value| (value - next).abs() <= 0.001 * (max - min)))
            },
            "scroll_readback",
        );
        if res.is_ok() && !request.jump_to_bottom {
            self.scroll_fast_target = Some(ScrollFastTarget {
                identity: target.clone(),
                sidebar: request.sidebar,
                backend: ScrollFastBackend::ScrollBar(bar.clone()),
                updated_at: Instant::now(),
            });
        }
        res
    }

    fn insert_text(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
        text: &str,
    ) -> Result<(), String> {
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        self.picker_menu = None;
        self.scroll_fast_target = None;
        let (input, element) = self.checked_control_fast(target, control)?;
        if !input.enabled || !input.editable || !input.focused {
            return Err(blocked("input_focus_changed"));
        }
        let mut attrs = element
            .attributes(
                &["AXValue", "AXSelectedTextRange"],
                Instant::now() + Duration::from_millis(200),
            )?
            .into_iter();
        let original = text_attribute(attrs.next().flatten())?
            .ok_or_else(|| blocked("input_value_unavailable"))?;
        let range = attrs
            .next()
            .flatten()
            .ok_or_else(|| blocked("input_selection_unavailable"))?;
        if unsafe { CFGetTypeID(range.0) != AXValueGetTypeID() } {
            return Err(blocked("input_selection_unavailable"));
        }
        let mut selection = Range::default();
        if !unsafe { AXValueGetValue(range.0, 4, (&mut selection as *mut Range).cast()) } {
            return Err(blocked("input_selection_unavailable"));
        }
        let replacement = crate::managed_controls::insert_at_utf16_selection(
            &original,
            selection.location,
            selection.length,
            text,
        )?;
        if replacement.len() >= 4096 {
            return Err(blocked("input_value_too_large"));
        }
        let value = Owned::text(&replacement).ok_or_else(|| blocked("input_value_unavailable"))?;
        self.validate(target)?;
        write_with_readback(
            || element.set("AXValue", value.0),
            || {
                self.validate(target)?;
                Ok(element.string_attr("AXValue")?.as_deref() == Some(&replacement))
            },
            "input_value_readback",
        )
    }

    fn shortcut(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
        key: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        self.picker_menu = None;
        self.scroll_fast_target = None;
        let (input, _) = self.checked_control_fast(target, control)?;
        if !input.enabled || !input.editable || !input.focused {
            return Err(blocked("input_focus_changed"));
        }
        let target_ref = self
            .target_for(target)
            .ok_or_else(|| blocked("ax_target_missing"))?;
        let app = target_ref.window.application.clone();
        let window = target_ref.window.element.clone();
        let mut app_attrs = app
            .attributes(
                &["AXFrontmost", "AXFocusedWindow"],
                Instant::now() + Duration::from_millis(200),
            )?
            .into_iter();
        let frontmost = bool_attribute(app_attrs.next().flatten())? == Some(true);
        let focused = app_attrs
            .next()
            .flatten()
            .ok_or_else(|| blocked("target_window_not_focused"))?;
        if !frontmost || unsafe { CFEqual(focused.0, window.0) } == 0 {
            return Err(blocked("target_window_not_focused"));
        }
        let down = unsafe {
            Owned::from_create(CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, true))
        }
        .ok_or_else(|| blocked("keyboard_event_unavailable"))?;
        let up = unsafe {
            Owned::from_create(CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, false))
        }
        .ok_or_else(|| blocked("keyboard_event_unavailable"))?;
        let flags = crate::platform::modifiers_to_cg_flags(modifiers);
        unsafe {
            CGEventSetFlags(down.0.cast_mut(), flags);
            CGEventSetFlags(up.0.cast_mut(), flags);
            CGEventPostToPid(target.pid, down.0.cast_mut());
            CGEventPostToPid(target.pid, up.0.cast_mut());
        }
        Ok(())
    }
    fn submit(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        self.last_capture_snapshot = None;
        self.picker_menu = None;
        self.scroll_fast_target = None;
        let mut use_composer_fast_path = self
            .composer_scope
            .as_ref()
            .is_some_and(|scope| scope.identity == *target);
        if use_composer_fast_path {
            self.validate(target)?;
            if let Some((captured_at, snapshot)) = self.last_composer_snapshot.take() {
                if snapshot.identity == *target
                    && captured_at.elapsed() <= Duration::from_millis(25)
                    && snapshot
                        .controls
                        .iter()
                        .any(|input| input.id == control && input.focused && input.editable)
                {
                    crate::managed_controls::validate_codex_submit(&snapshot)?;
                    let buttons = matching_submit_buttons(&snapshot.controls);
                    if let [button] = buttons.as_slice() {
                        return self.press(target, button.id);
                    }
                    if buttons.len() > 1 {
                        return Err(blocked("ambiguous_or_missing_submit_control"));
                    }
                }
            }
        } else {
            let (input, _) = self.checked_control_fast(target, control)?;
            if !input.focused {
                return Err(blocked("input_focus_changed"));
            }
        }
        let start = Instant::now();
        let deadline = start + Duration::from_millis(400);
        let composer_retry_deadline = start + Duration::from_millis(45);
        let mut backoff_ms = 2u64;
        loop {
            let window = if use_composer_fast_path {
                match self.try_read_cached_composer(target)? {
                    Some(w) => w,
                    None => {
                        use_composer_fast_path = false;
                        self.read(target)?
                    }
                }
            } else {
                self.read(target)?
            };
            if !window
                .controls
                .iter()
                .any(|input| input.id == control && input.focused && input.editable)
            {
                if use_composer_fast_path {
                    use_composer_fast_path = false;
                    continue;
                }
                return Err(blocked("input_focus_changed"));
            }
            crate::managed_controls::validate_codex_submit(&window)?;
            let buttons = matching_submit_buttons(&window.controls);
            if let [button] = buttons.as_slice() {
                return self.press(target, button.id);
            }
            if buttons.len() > 1 {
                return Err(blocked("ambiguous_or_missing_submit_control"));
            }
            let now = Instant::now();
            if use_composer_fast_path && now >= composer_retry_deadline {
                use_composer_fast_path = false;
                continue;
            }
            if now >= deadline {
                return Err(blocked("ambiguous_or_missing_submit_control"));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_poll_backoff_ms(backoff_ms);
        }
    }
    fn step_sidebar_conversation(
        &mut self,
        target: &ManagedWindowIdentity,
        direction: SidebarStepDirection,
    ) -> Result<(), String> {
        self.last_capture_snapshot = None;
        self.scroll_fast_target = None;
        let (_, window) = self.validate(target)?;
        let observation = self.observe_antigravity_sidebar(&window)?;
        let links = collect_ordered_sidebar_conversation_links(&observation);
        if links.is_empty() {
            return Err(blocked("sidebar_conversations_unavailable"));
        }
        let (hub_web_area, active_cid) = read_hub_active_cid(&observation);
        let cids: Vec<String> = links.iter().map(|(cid, _)| cid.clone()).collect();
        let Some(next_cid) =
            select_adjacent_sidebar_conversation(&cids, active_cid.as_deref(), direction)
        else {
            if let Some(active) = active_cid.as_deref() {
                if let Some((_, node_idx)) = links.iter().find(|(cid, _)| cid == active) {
                    let _ = observation.nodes[*node_idx]
                        .element
                        .action("AXScrollToVisible");
                }
            }
            return Ok(());
        };
        let Some((_, node_idx)) = links.iter().find(|(cid, _)| cid == next_cid) else {
            return Err(blocked("sidebar_conversations_unavailable"));
        };
        press_sidebar_conversation_link(
            &window,
            hub_web_area.as_ref(),
            &observation,
            *node_idx,
            next_cid,
        )
    }
    fn archive_conversation(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        self.last_capture_snapshot = None;
        self.scroll_fast_target = None;
        let (_, window) = self.validate(target)?;
        let observation = self.observe_antigravity_sidebar(&window)?;
        let (hub_web_area, Some(active_cid)) = read_hub_active_cid(&observation) else {
            return Err(blocked("no_active_conversation"));
        };
        let before_cids: Vec<String> = collect_ordered_sidebar_conversation_links(&observation)
            .into_iter()
            .map(|(cid, _)| cid)
            .collect();
        let follow_up_cid =
            select_post_archive_conversation(&before_cids, &active_cid).map(str::to_owned);
        let archive_button_idx = match find_sidebar_row_archive_action(&observation, &active_cid) {
            SidebarArchiveLookup::Found { archive_button_idx } => archive_button_idx,
            SidebarArchiveLookup::RunningConversation => {
                return Err(blocked("conversation_running_cannot_archive"));
            }
            SidebarArchiveLookup::RowNotFound | SidebarArchiveLookup::ArchiveControlMissing => {
                return Err(blocked("archive_control_unavailable"));
            }
        };
        let button = &observation.nodes[archive_button_idx];
        if !button.data.enabled || !button.data.pressable {
            return Err(blocked("archive_control_unavailable"));
        }
        let _ = button.element.action("AXScrollToVisible");
        button.element.action("AXPress")?;
        let deadline = Instant::now() + Duration::from_millis(700);
        let mut backoff_ms = 2u64;
        let mut poll_idx = 0usize;
        let (confirmed_observation, live_cid) = loop {
            if let Ok(live_cid) = read_live_hub_cid(&window, hub_web_area.as_ref(), deadline) {
                if live_cid.as_deref() != Some(active_cid.as_str()) {
                    break (None, live_cid);
                }
            }
            let should_crawl_sidebar =
                hub_web_area.is_none() || (poll_idx >= 2 && poll_idx % 3 == 2);
            if should_crawl_sidebar {
                if let Ok(refreshed) =
                    observe_window_until(window.clone(), ObservationPurpose::Sessions, deadline)
                {
                    if collect_ordered_sidebar_conversation_links(&refreshed)
                        .iter()
                        .all(|(cid, _)| cid != &active_cid)
                    {
                        let (_, refreshed_live_cid) = read_hub_active_cid(&refreshed);
                        break (Some(refreshed), refreshed_live_cid);
                    }
                }
            }
            poll_idx += 1;
            let now = Instant::now();
            if now >= deadline {
                return Err("unconfirmed:archive_conversation_readback".into());
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_poll_backoff_ms(backoff_ms);
        };
        let Some(next_cid) = follow_up_cid else {
            return Ok(());
        };
        if live_cid.as_deref() == Some(next_cid.as_str()) {
            return Ok(());
        }
        let post_obs = match confirmed_observation {
            Some(obs) => obs,
            None => observe_window_until(
                window.clone(),
                ObservationPurpose::Sessions,
                Instant::now() + Duration::from_millis(500),
            )?,
        };
        let remaining_links = collect_ordered_sidebar_conversation_links(&post_obs);
        let Some((target_cid, target_idx)) = remaining_links
            .iter()
            .find(|(cid, _)| cid == &next_cid)
            .or_else(|| remaining_links.iter().find(|(cid, _)| cid != &active_cid))
        else {
            return Ok(());
        };
        let (post_hub_web_area, _) = read_hub_active_cid(&post_obs);
        press_sidebar_conversation_link(
            &window,
            post_hub_web_area.as_ref().or(hub_web_area.as_ref()),
            &post_obs,
            *target_idx,
            target_cid,
        )
    }
    fn active_conversation_id(&mut self, target: &ManagedWindowIdentity) -> Result<String, String> {
        let (_, window) = self.validate(target)?;
        let deadline = Instant::now() + Duration::from_millis(500);
        let observation =
            observe_window_until(window, ObservationPurpose::SessionDocuments, deadline)?;
        let (_, active_cid) = read_hub_active_cid(&observation);
        active_cid.ok_or_else(|| blocked("no_active_conversation"))
    }
    fn active_codex_deeplink(&mut self, target: &ManagedWindowIdentity) -> Result<String, String> {
        let (_, window) = self.validate(target)?;
        let deadline = Instant::now() + Duration::from_millis(1500);
        let nodes = collect_codex_nodes(window, deadline, |element| {
            read_codex_ax_node(|names| element.attributes(names, deadline))
        })?;
        self.validate(target)?;
        let snapshot = summarize_codex_window(target.title.clone(), &nodes);
        let codex_home = crate::navigation::default_codex_home()
            .ok_or_else(|| blocked("codex_home_unavailable"))?;
        crate::codex_sessions::resolve_active_codex_thread_deeplink(&codex_home, &snapshot)
    }
    fn send_window_key(
        &mut self,
        target: &ManagedWindowIdentity,
        key_code: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        self.scroll_fast_target = None;
        self.validate(target)?;
        let down = unsafe {
            Owned::from_create(CGEventCreateKeyboardEvent(
                std::ptr::null_mut(),
                key_code,
                true,
            ))
        }
        .ok_or_else(|| blocked("keyboard_event_unavailable"))?;
        let up = unsafe {
            Owned::from_create(CGEventCreateKeyboardEvent(
                std::ptr::null_mut(),
                key_code,
                false,
            ))
        }
        .ok_or_else(|| blocked("keyboard_event_unavailable"))?;
        let flags = crate::platform::modifiers_to_cg_flags(modifiers);
        unsafe {
            CGEventSetFlags(down.0.cast_mut(), flags);
            CGEventSetFlags(up.0.cast_mut(), flags);
            CGEventPostToPid(target.pid, down.0.cast_mut());
            CGEventPostToPid(target.pid, up.0.cast_mut());
        }
        Ok(())
    }
}

pub(super) fn matching_scroll_bottom_buttons(controls: &[ManagedControl]) -> Vec<&ManagedControl> {
    controls
        .iter()
        .filter(|control| {
            control.enabled
                && control.pressable
                && crate::antigravity_ax_labels::is_scroll_to_bottom(&control.label)
        })
        .collect()
}

pub(super) fn matching_submit_buttons(controls: &[ManagedControl]) -> Vec<&ManagedControl> {
    controls
        .iter()
        .filter(|control| {
            control.enabled
                && control.pressable
                && crate::antigravity_ax_labels::is_submit_message(&control.label)
        })
        .collect()
}
