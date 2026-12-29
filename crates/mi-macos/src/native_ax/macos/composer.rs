use super::*;

impl NativeAxProvider {
    pub(super) fn checked_control_fast(
        &mut self,
        target: &ManagedWindowIdentity,
        id: u64,
    ) -> Result<(ManagedControl, Owned), String> {
        if self.project_sidebar.as_ref() != Some(target)
            && self
                .control_paths
                .iter()
                .any(|(control, path)| *control == id && path.last() == Some(&id))
        {
            return self.checked_exact_control(target, id);
        }
        self.checked_control(target, id)
    }
    pub(super) fn composer_has_recognized_action(
        bundle_id: &str,
        controls: &[ManagedControl],
    ) -> bool {
        let adapter = ManagedAdapter::from_bundle_id(bundle_id);
        controls.iter().any(|c| {
            crate::antigravity_ax_labels::is_submit_message(&c.label)
                || adapter.is_some_and(|a| a.matches_dictation_label(&c.label))
                || (adapter == Some(ManagedAdapter::Antigravity)
                    && (crate::antigravity_ax_labels::is_live_voice_start(&c.label)
                        || crate::antigravity_ax_labels::is_live_voice_end(&c.label)))
                || classify_ax_control(adapter, &c.role, &c.label, c.pressable, c.editable)
                    == Some(AxControlClass::ModelPicker)
        })
    }
    pub(super) fn scan_composer_subtree(
        &mut self,
        target: &ManagedWindowIdentity,
        composer_element: &Owned,
        prefix_path: &[u64],
        deadline: Instant,
    ) -> Result<Option<ManagedWindow>, String> {
        let purpose = if target.bundle_id == ManagedAdapter::Antigravity.bundle_id() {
            ObservationPurpose::AntigravityControls
        } else {
            ObservationPurpose::Controls
        };
        let Some(observation) =
            observe_composer_subtree(composer_element.clone(), purpose, deadline)?
        else {
            return Ok(None);
        };
        let filtered = Self::filter_controls_from_observation(
            &observation,
            Some(&target.bundle_id),
            |_, element| self.register(element),
        )?;
        for (cid, rel_path) in filtered.control_paths {
            let mut full_path = Vec::with_capacity(prefix_path.len() + rel_path.len());
            full_path.extend_from_slice(prefix_path);
            full_path.extend_from_slice(&rel_path);
            self.control_paths.retain(|(existing, _)| *existing != cid);
            self.control_paths.push((cid, full_path));
        }
        self.validate(target)?;
        Ok(Some(ManagedWindow {
            identity: target.clone(),
            controls: filtered.controls,
        }))
    }
    pub(super) fn try_read_cached_composer(
        &mut self,
        target: &ManagedWindowIdentity,
    ) -> Result<Option<ManagedWindow>, String> {
        let Some(cached) = self
            .composer_scope
            .as_ref()
            .filter(|scope| scope.identity == *target)
            .cloned()
        else {
            return Ok(None);
        };
        let (_, window) = self.validate(target)?;
        let scope = self
            .target_for(target)
            .ok_or_else(|| blocked("ax_target_missing"))?
            .scope
            .clone();
        let deadline = Instant::now() + Duration::from_millis(300);
        let scope_matches_window = unsafe { CFEqual(scope.0, window.0) } != 0;
        let still_in_scope = if scope_matches_window {
            self.element_in_window(&cached.element, &window, target.pid, deadline)
        } else {
            self.is_descendant(&cached.element, &scope)
        };
        if !still_in_scope {
            self.composer_scope = None;
            self.last_composer_snapshot = None;
            return Ok(None);
        }
        match self.scan_composer_subtree(target, &cached.element, &cached.prefix_path, deadline) {
            Ok(Some(composer_window)) if !composer_window.controls.is_empty() => {
                self.last_composer_snapshot = Some((Instant::now(), composer_window.clone()));
                Ok(Some(composer_window))
            }
            Ok(Some(_)) | Ok(None) | Err(_) => {
                self.composer_scope = None;
                self.last_composer_snapshot = None;
                Ok(None)
            }
        }
    }
    pub(super) fn seed_composer_scope_from_capture(
        &mut self,
        identity: &ManagedWindowIdentity,
        input_path: &[u64],
        controls: &[ManagedControl],
    ) {
        if self.composer_scope.is_some() || input_path.len() < 3 {
            return;
        }
        let last = input_path.len() - 1;
        let min_idx = input_path
            .iter()
            .rposition(|id| self.last_web_area_ids.contains(id))
            .map_or(1, |wa| wa + 1);
        for &step in composer_ancestor_steps_for_bundle(&identity.bundle_id) {
            let Some(candidate_idx) = last.checked_sub(step) else {
                continue;
            };
            if candidate_idx < min_idx || candidate_idx >= last {
                continue;
            }
            let ancestor_id = input_path[candidate_idx];
            let subtree_controls: Vec<_> = controls
                .iter()
                .filter(|control| {
                    self.control_paths
                        .iter()
                        .any(|(id, path)| *id == control.id && path.contains(&ancestor_id))
                })
                .cloned()
                .collect();
            if subtree_controls.len() <= 32
                && Self::composer_has_recognized_action(&identity.bundle_id, &subtree_controls)
            {
                if let Ok(element) = self.element(ancestor_id) {
                    self.composer_scope = Some(ComposerScope {
                        identity: identity.clone(),
                        element,
                        prefix_path: input_path[..candidate_idx].to_vec(),
                    });
                    return;
                }
            }
        }
    }
    pub(super) fn read_focused_input_with_roles(
        &mut self,
        target: &ManagedWindowIdentity,
    ) -> Result<Option<(ManagedControl, Vec<Owned>, Vec<u64>, Vec<Option<String>>)>, String> {
        let (application, window) = self.validate(target)?;
        if self
            .target
            .as_ref()
            .is_none_or(|current| current.identity != *target)
        {
            self.target = self.target_for(target).cloned();
            self.elements.clear();
            self.control_paths.clear();
            self.composer_scope = None;
            self.last_web_area_ids.clear();
            self.last_composer_snapshot = None;
        }
        let scope = self
            .target_for(target)
            .ok_or_else(|| blocked("ax_target_missing"))?
            .scope
            .clone();
        let Ok(Some(focused)) = application.attr("AXFocusedUIElement") else {
            return Ok(None);
        };
        if focused.pid() != Some(target.pid) {
            return Ok(None);
        }
        let deadline = Instant::now() + Duration::from_millis(300);
        let Ok(Some(node_data)) = Self::read_single_control_node(&focused, deadline) else {
            return Ok(None);
        };
        if node_data.role != "AXTextArea"
            || !node_data.enabled
            || !node_data.editable
            || !node_data.focused
        {
            return Ok(None);
        }
        let require_ag_hub = target.bundle_id == ManagedAdapter::Antigravity.bundle_id();
        let same = |left: &Owned, right: &Owned| unsafe { CFEqual(left.0, right.0) } != 0;
        let scope_ctx = FocusedInputScope {
            scope: &scope,
            window: &window,
            pid: target.pid,
            require_antigravity_hub_web_area: require_ag_hub,
            deadline,
        };
        let (raw_path, raw_roles) =
            match resolve_focused_input_path_with_roles(focused, &scope_ctx, same, |node| {
                let mut attrs = node
                    .attributes(&["AXRole", "AXHidden", "AXWindow", "AXParent"], deadline)?
                    .into_iter();
                let role = text_attribute(attrs.next().flatten())?;
                let hidden = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
                let owner_window = attrs.next().flatten();
                let parent = attrs.next().flatten();
                let (web_area_url, web_area_title) =
                    if require_ag_hub && role.as_deref() == Some("AXWebArea") {
                        let mut web_attrs = node
                            .attributes(&["AXURL", "AXTitle"], deadline)?
                            .into_iter();
                        let url = web_attrs
                            .next()
                            .flatten()
                            .map(lenient_url_attribute)
                            .transpose()?;
                        let title = lenient_text_attribute(web_attrs.next().flatten())?;
                        (url, title)
                    } else {
                        (None, None)
                    };
                Ok(FocusedAncestorNode {
                    pid: node.pid(),
                    role,
                    hidden,
                    window: owner_window,
                    parent,
                    web_area_url,
                    web_area_title,
                })
            }) {
                Ok(Some(resolved)) => resolved,
                Ok(None) | Err(_) => return Ok(None),
            };
        let (path, roles) =
            match collapse_parent_only_ax_bridges(raw_path, raw_roles, same, |node| {
                node.attr("AXChildren")?
                    .map(|value| value.array())
                    .transpose()
                    .map(|opt| opt.unwrap_or_default())
            }) {
                Ok(Some(normalized)) => normalized,
                Ok(None) | Err(_) => return Ok(None),
            };
        let mut path_ids = Vec::with_capacity(path.len());
        for element in &path {
            path_ids.push(self.register(element)?);
        }
        let Some(&id) = path_ids.last() else {
            return Ok(None);
        };
        let Some(control) = self.control_from_node_data(id, node_data) else {
            return Ok(None);
        };
        self.control_paths.retain(|(existing, _)| *existing != id);
        self.control_paths.push((id, path_ids.clone()));
        self.validate(target)?;
        Ok(Some((control, path, path_ids, roles)))
    }
    fn checked_control(
        &mut self,
        target: &ManagedWindowIdentity,
        id: u64,
    ) -> Result<(ManagedControl, Owned), String> {
        let window = self.read_window(target)?;
        if self.project_sidebar.as_ref() == Some(target)
            && crate::managed_controls::project_conversation_control(&window) != Some(id)
        {
            return Err(blocked("project_target_changed"));
        }
        let control = window
            .controls
            .into_iter()
            .find(|control| control.id == id)
            .ok_or_else(|| blocked("ax_control_removed"))?;
        let element = self.element(id)?;
        if element.pid() != Some(target.pid) {
            return Err(blocked("control_pid_mismatch"));
        }
        Ok((control, element))
    }
    pub(super) fn checked_exact_control(
        &self,
        target: &ManagedWindowIdentity,
        id: u64,
    ) -> Result<(ManagedControl, Owned), String> {
        let deadline = Instant::now() + Duration::from_millis(300);
        let current = self
            .target
            .as_ref()
            .filter(|current| current.identity == *target)
            .ok_or_else(|| blocked("target_identity_changed"))?;
        let (_, window) = self.validate(target)?;
        let element = self.element(id)?;
        let (_, path) = self
            .control_paths
            .iter()
            .find(|(control, path)| *control == id && path.last() == Some(&id))
            .ok_or_else(|| blocked("ax_control_path_missing"))?;
        let path = path
            .iter()
            .map(|id| self.element(*id))
            .collect::<Result<Vec<_>, _>>()?;
        let same = |left: &Owned, right: &Owned| unsafe { CFEqual(left.0, right.0) } != 0;
        validate_control_membership(
            &path,
            &current.scope,
            &window,
            target.pid,
            deadline,
            same,
            |node| {
                let names: &[&str] = if same(node, &element) {
                    &["AXRole", "AXHidden", "AXWindow"]
                } else {
                    &["AXRole", "AXHidden", "AXWindow", "AXChildren"]
                };
                let mut attrs = node.attributes(names, deadline)?.into_iter();
                let role = text_attribute(attrs.next().flatten())?;
                let hidden = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
                let window = attrs.next().flatten();
                let children = if same(node, &element) {
                    Vec::new()
                } else {
                    attrs
                        .next()
                        .flatten()
                        .ok_or_else(|| blocked("ax_control_removed"))?
                        .array()?
                };
                Ok(ControlNode {
                    pid: node.pid(),
                    role,
                    hidden,
                    window,
                    children,
                })
            },
        )?;
        let node_data = Self::read_single_control_node(&element, deadline)?
            .ok_or_else(|| blocked("ax_control_removed"))?;
        let metadata = if self.picker_menu.as_ref() == Some(target) {
            Self::picker_menu_control_from_node(id, &node_data)
        } else {
            self.control_from_node_data(id, node_data)
        }
        .ok_or_else(|| blocked("ax_control_removed"))?;
        self.validate(target)?;
        if Instant::now() >= deadline {
            return Err(blocked("ax_control_validation_timeout"));
        }
        Ok((metadata, element))
    }
}
