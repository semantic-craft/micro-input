use super::*;

impl NativeAxProvider {
    pub(super) fn control_from_node_data(&self, id: u64, data: NodeData) -> Option<ManagedControl> {
        let bundle_id = self
            .target
            .as_ref()
            .map(|target| target.identity.bundle_id.as_str());
        Self::managed_control_from_node(
            bundle_id.and_then(ManagedAdapter::from_bundle_id),
            id,
            &data,
        )
    }
    pub(super) fn managed_control_from_node(
        adapter: Option<ManagedAdapter>,
        id: u64,
        data: &NodeData,
    ) -> Option<ManagedControl> {
        let class = classify_ax_control(
            adapter,
            &data.role,
            &data.label,
            data.pressable,
            data.editable,
        )?;
        let pressable = class != AxControlClass::Passive;
        Some(ManagedControl {
            id,
            role: data.role.clone(),
            label: data.label.clone(),
            enabled: data.enabled,
            pressable,
            editable: data.editable,
            focused: data.focused,
            expanded: data.expanded,
        })
    }
    pub(super) fn picker_menu_control_from_node(
        id: u64,
        data: &NodeData,
    ) -> Option<ManagedControl> {
        let role_ok = matches!(
            data.role.as_str(),
            "AXMenuItem"
                | "AXRow"
                | "AXButton"
                | "AXPopUpButton"
                | "AXRadioButton"
                | "AXCheckBox"
                | "AXSwitch"
                | "AXToggleButton"
        );
        if !role_ok || data.label.trim().is_empty() {
            return None;
        }
        Some(ManagedControl {
            id,
            role: data.role.clone(),
            label: data.label.clone(),
            enabled: data.enabled,
            pressable: data.pressable,
            editable: false,
            focused: false,
            expanded: data.expanded,
        })
    }
    pub(super) fn element_in_window(
        &self,
        element: &Owned,
        window: &Owned,
        pid: i32,
        deadline: Instant,
    ) -> bool {
        if element.pid() != Some(pid) {
            return false;
        }
        if let Ok(attrs) = element.attributes(&["AXWindow", "AXHidden"], deadline) {
            let mut iter = attrs.into_iter();
            let owner_window = iter.next().flatten();
            let hidden = bool_attribute(iter.next().flatten())
                .ok()
                .flatten()
                .unwrap_or(false);
            if hidden {
                return false;
            }
            if let Some(owner) = owner_window {
                return unsafe { CFEqual(owner.0, window.0) } != 0;
            }
        }
        self.is_descendant(element, window)
    }
    pub(super) fn read_single_control_node(
        element: &Owned,
        deadline: Instant,
    ) -> Result<Option<NodeData>, String> {
        let mut attrs = element
            .attributes(
                &[
                    "AXRole",
                    "AXSubrole",
                    "AXHidden",
                    "AXDescription",
                    "AXTitle",
                    "AXHelp",
                    "AXEnabled",
                    "AXFocused",
                    "AXExpanded",
                ],
                deadline,
            )?
            .into_iter();
        let role = text_attribute(attrs.next().flatten())?
            .ok_or_else(|| blocked("ax_role_unavailable"))?;
        let subrole = text_attribute(attrs.next().flatten())?;
        let hidden = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
        let raw_desc = attrs.next().flatten();
        let raw_title = attrs.next().flatten();
        let raw_help = attrs.next().flatten();
        let raw_enabled = attrs.next().flatten();
        let raw_focused = attrs.next().flatten();
        let raw_expanded = attrs.next().flatten();
        if hidden || role == "AXStaticText" {
            return Ok(None);
        }
        let input = matches!(
            role.as_str(),
            "AXTextArea" | "AXTextField" | "AXSecureTextField"
        );
        let labeled_input = matches!(role.as_str(), "AXTextField" | "AXComboBox");
        let button = matches!(
            role.as_str(),
            "AXButton"
                | "AXCheckBox"
                | "AXRadioButton"
                | "AXSwitch"
                | "AXToggleButton"
                | "AXLink"
                | "AXPopUpButton"
                | "AXMenuItem"
        );
        let mut data = NodeData {
            role,
            enabled: true,
            ..Default::default()
        };
        if labeled_input {
            data.label = text_attribute(raw_desc)?
                .filter(|s| !s.trim().is_empty())
                .or(text_attribute(raw_title)?)
                .unwrap_or_default();
            data.enabled = bool_attribute(raw_enabled)?.unwrap_or(true);
            data.focused = bool_attribute(raw_focused)?.unwrap_or(false);
            data.editable =
                subrole.as_deref() != Some("AXSecureTextField") && element.settable("AXValue")?;
        } else if input {
            data.enabled = bool_attribute(raw_enabled)?.unwrap_or(true);
            data.focused = bool_attribute(raw_focused)?.unwrap_or(false);
            data.editable = data.role != "AXSecureTextField"
                && subrole.as_deref() != Some("AXSecureTextField")
                && element.settable("AXValue")?;
        } else if button || data.role == "AXRow" || data.role == "AXHeading" {
            let is_pressable_role = button || data.role == "AXRow";
            let desc = lenient_text_attribute(raw_desc)?;
            let title = lenient_text_attribute(raw_title)?;
            data.label = desc
                .filter(|s| !s.trim().is_empty())
                .or_else(|| title.filter(|s| !s.trim().is_empty()))
                .or_else(|| {
                    is_pressable_role
                        .then(|| lenient_text_attribute(raw_help).ok().flatten())
                        .flatten()
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or_default();
            data.enabled = bool_attribute(raw_enabled)?.unwrap_or(true);
            if data.role == "AXPopUpButton" {
                data.expanded = bool_attribute(raw_expanded)?;
            } else if matches!(
                data.role.as_str(),
                "AXCheckBox" | "AXToggleButton" | "AXSwitch"
            ) && (crate::ax_catalog::is_codex_activity_view_toggle(&data.label)
                || crate::ax_catalog::is_codex_side_panel_toggle(&data.label))
            {
                data.expanded = element
                    .bool_attr("AXValue")
                    .ok()
                    .flatten()
                    .or_else(|| bool_attribute(raw_expanded).ok().flatten());
            } else if data.role == "AXButton"
                && (crate::antigravity_ax_labels::is_toggle_side_panel(&data.label)
                    || crate::antigravity_ax_labels::is_toggle_sidebar(&data.label)
                    || crate::ax_catalog::is_codex_toggle_sidebar_button(&data.label)
                    || crate::ax_catalog::is_codex_side_panel_toggle(&data.label)
                    || crate::ax_catalog::is_codex_activity_view_toggle(&data.label))
            {
                data.expanded = bool_attribute(raw_expanded).ok().flatten();
            }
            data.pressable =
                is_pressable_role && element.actions()?.iter().any(|action| action == "AXPress");
        } else if data.role == "AXGroup" && subrole.as_deref() == Some("AXApplicationStatus") {
            data.label = text_attribute(raw_desc)?
                .filter(|s| !s.trim().is_empty())
                .or(text_attribute(raw_title)?)
                .unwrap_or_default();
            data.enabled = bool_attribute(raw_enabled)?.unwrap_or(true);
        }
        Ok(Some(data))
    }
    fn ancestor_matches_container(
        observation: &WindowObservation,
        node_by_id: &std::collections::HashMap<u64, usize>,
        cache: &mut std::collections::HashMap<u64, bool>,
        ancestor_id: u64,
        allowed_roles: &[&str],
        matches_role_and_label: impl Fn(&str, &str) -> bool,
    ) -> bool {
        if let Some(&cached) = cache.get(&ancestor_id) {
            return cached;
        }
        let matched = match node_by_id
            .get(&ancestor_id)
            .map(|&idx| &observation.nodes[idx])
        {
            Some(node) if allowed_roles.contains(&node.data.role.as_str()) => {
                let role = node.data.role.as_str();
                let label = node.data.label.trim();
                if !label.is_empty() {
                    matches_role_and_label(role, label)
                } else {
                    let deadline = Instant::now() + Duration::from_millis(100);
                    if let Ok(attrs) = node
                        .element
                        .attributes(&["AXDescription", "AXTitle"], deadline)
                    {
                        let mut iter = attrs.into_iter();
                        let desc = iter.next().flatten().and_then(|v| v.string());
                        let title = iter.next().flatten().and_then(|v| v.string());
                        desc.as_deref()
                            .map(str::trim)
                            .is_some_and(|label| matches_role_and_label(role, label))
                            || title
                                .as_deref()
                                .map(str::trim)
                                .is_some_and(|label| matches_role_and_label(role, label))
                    } else {
                        false
                    }
                }
            }
            _ => false,
        };
        cache.insert(ancestor_id, matched);
        matched
    }
    fn is_excluded_browser_container(role: &str, label: &str) -> bool {
        (matches!(role, "AXGroup" | "AXSheet" | "AXDialog")
            && crate::antigravity_ax_labels::is_settings_container(label))
            || (role == "AXGroup"
                && crate::antigravity_ax_labels::is_markdown_view_mode_container(label))
            || (matches!(role, "AXGroup" | "AXScrollArea" | "AXList")
                && crate::antigravity_ax_labels::is_chat_transcript_region(label))
    }
    fn is_browser_filter_candidate(control: &ManagedControl) -> bool {
        (control.role == "AXButton"
            && crate::antigravity_ax_labels::is_browser_filter_button(&control.label))
            || (matches!(control.role.as_str(), "AXComboBox" | "AXTextField")
                && crate::antigravity_ax_labels::is_address_bar(&control.label))
    }
    fn lazy_expanded_for_element(element: &Owned) -> Option<bool> {
        let deadline = Instant::now() + Duration::from_millis(100);
        let val = element
            .attributes(&["AXExpanded"], deadline)
            .ok()?
            .into_iter()
            .next()
            .flatten();
        bool_attribute(val).ok().flatten()
    }
    fn lazy_toggle_value_for_element(element: &Owned) -> Option<bool> {
        let deadline = Instant::now() + Duration::from_millis(100);
        let val = element
            .attributes(&["AXValue"], deadline)
            .ok()?
            .into_iter()
            .next()
            .flatten();
        bool_attribute(val).ok().flatten()
    }
    fn is_sidebar_grouping_menu_item_candidate(control: &ManagedControl) -> bool {
        control.role == "AXMenuItem"
            && (crate::antigravity_ax_labels::is_group_by_menu_item(&control.label)
                || crate::antigravity_ax_labels::is_group_by_status(&control.label)
                || crate::antigravity_ax_labels::is_group_by_project(&control.label))
    }
    pub(super) fn filter_controls_from_observation(
        observation: &WindowObservation,
        bundle_id: Option<&str>,
        assign_id: impl FnMut(usize, &Owned) -> Result<u64, String>,
    ) -> Result<FilteredObservation, String> {
        Self::filter_controls_from_observation_with_toggles(
            observation,
            bundle_id,
            assign_id,
            Self::lazy_expanded_for_element,
            Self::lazy_toggle_value_for_element,
        )
    }
    #[cfg(test)]
    pub(super) fn filter_controls_from_observation_with(
        observation: &WindowObservation,
        bundle_id: Option<&str>,
        assign_id: impl FnMut(usize, &Owned) -> Result<u64, String>,
        read_lazy_expanded: impl FnMut(&Owned) -> Option<bool>,
    ) -> Result<FilteredObservation, String> {
        Self::filter_controls_from_observation_with_toggles(
            observation,
            bundle_id,
            assign_id,
            read_lazy_expanded,
            |_| None,
        )
    }
    pub(super) fn filter_controls_from_observation_with_toggles(
        observation: &WindowObservation,
        bundle_id: Option<&str>,
        mut assign_id: impl FnMut(usize, &Owned) -> Result<u64, String>,
        mut read_lazy_expanded: impl FnMut(&Owned) -> Option<bool>,
        mut read_lazy_toggle_value: impl FnMut(&Owned) -> Option<bool>,
    ) -> Result<FilteredObservation, String> {
        let adapter = bundle_id.and_then(ManagedAdapter::from_bundle_id);
        let mut controls = Vec::new();
        let mut paths: Vec<Vec<u64>> = Vec::new();
        let mut control_paths: Vec<(u64, Vec<u64>)> = Vec::new();
        let mut node_by_id = std::collections::HashMap::new();
        for (node_idx, node) in observation.nodes.iter().enumerate() {
            let id = assign_id(node_idx, &node.element)?;
            node_by_id.insert(id, node_idx);
            let mut path = node
                .parent
                .map(|index| paths[index].clone())
                .unwrap_or_default();
            path.push(id);
            paths.push(path.clone());
            let Some(control) = Self::managed_control_from_node(adapter, id, &node.data) else {
                continue;
            };
            control_paths.push((id, path));
            controls.push(control);
        }
        if adapter == Some(ManagedAdapter::Codex) {
            for control in &mut controls {
                if control.expanded.is_some() {
                    continue;
                }
                if matches!(
                    control.role.as_str(),
                    "AXCheckBox" | "AXToggleButton" | "AXSwitch"
                ) && (crate::ax_catalog::is_codex_activity_view_toggle(&control.label)
                    || crate::ax_catalog::is_codex_side_panel_toggle(&control.label))
                {
                    control.expanded = node_by_id.get(&control.id).and_then(|&idx| {
                        read_lazy_toggle_value(&observation.nodes[idx].element)
                            .or(observation.nodes[idx].data.expanded)
                            .or_else(|| read_lazy_expanded(&observation.nodes[idx].element))
                    });
                } else if control.role == "AXButton"
                    && (crate::ax_catalog::is_codex_toggle_sidebar_button(&control.label)
                        || crate::ax_catalog::is_codex_side_panel_toggle(&control.label)
                        || crate::ax_catalog::is_codex_activity_view_toggle(&control.label))
                {
                    control.expanded = node_by_id.get(&control.id).and_then(|&idx| {
                        observation.nodes[idx]
                            .data
                            .expanded
                            .or_else(|| read_lazy_expanded(&observation.nodes[idx].element))
                    });
                }
            }
        }
        let is_antigravity = adapter == Some(ManagedAdapter::Antigravity);
        if is_antigravity {
            let multi_text_areas = controls
                .iter()
                .filter(|c| {
                    c.enabled
                        && c.editable
                        && matches!(c.role.as_str(), "AXTextArea" | "AXTextField")
                })
                .count()
                > 1;
            let toggle_expanded = if let Some(toggle_idx) = controls
                .iter()
                .position(|c| crate::antigravity_ax_labels::is_toggle_side_panel(&c.label))
            {
                let id = controls[toggle_idx].id;
                let expanded = node_by_id.get(&id).and_then(|&idx| {
                    observation.nodes[idx]
                        .data
                        .expanded
                        .or_else(|| read_lazy_expanded(&observation.nodes[idx].element))
                });
                controls[toggle_idx].expanded = expanded;
                expanded
            } else {
                None
            };
            for control in &mut controls {
                if control.role == "AXButton"
                    && crate::antigravity_ax_labels::is_toggle_sidebar(&control.label)
                    && control.expanded.is_none()
                {
                    control.expanded = node_by_id.get(&control.id).and_then(|&idx| {
                        observation.nodes[idx]
                            .data
                            .expanded
                            .or_else(|| read_lazy_expanded(&observation.nodes[idx].element))
                    });
                }
            }
            let side_panel_expanded = multi_text_areas || toggle_expanded == Some(true);

            if side_panel_expanded {
                let mut side_question_ancestors: std::collections::HashMap<u64, bool> =
                    std::collections::HashMap::new();
                for control in &mut controls {
                    if matches!(control.role.as_str(), "AXTextArea" | "AXTextField")
                        && control.editable
                    {
                        if let Some((_, path)) =
                            control_paths.iter().find(|(cid, _)| *cid == control.id)
                        {
                            for &ancestor_id in path.iter().rev().skip(1) {
                                if Self::ancestor_matches_container(
                                    observation,
                                    &node_by_id,
                                    &mut side_question_ancestors,
                                    ancestor_id,
                                    &["AXGroup"],
                                    |_, label| {
                                        crate::antigravity_ax_labels::is_side_question(label)
                                    },
                                ) {
                                    control.label = crate::antigravity_ax_labels::SIDE_QUESTION_INPUT_SYNTHETIC_LABEL.to_string();
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            if controls.iter().any(Self::is_browser_filter_candidate) {
                let new_tab_search_info = controls
                    .iter()
                    .find(|c| {
                        c.role == "AXTextField"
                            && crate::antigravity_ax_labels::is_search_for_content_to_open(&c.label)
                    })
                    .and_then(|c| {
                        let search_idx = *node_by_id.get(&c.id)?;
                        let search_parent = control_paths
                            .iter()
                            .find(|(cid, _)| *cid == c.id)
                            .and_then(|(_, path)| path.len().checked_sub(2).map(|idx| path[idx]));
                        Some((search_idx, search_parent))
                    });
                let chat_transcript_containers: std::collections::HashSet<usize> = observation
                    .nodes
                    .iter()
                    .filter_map(|node| {
                        if node.data.role == "AXHeading"
                            && crate::antigravity_ax_labels::is_chat_transcript_heading(
                                &node.data.label,
                            )
                        {
                            node.parent.filter(|&parent_idx| {
                                matches!(
                                    observation.nodes[parent_idx].data.role.as_str(),
                                    "AXGroup" | "AXScrollArea" | "AXList"
                                )
                            })
                        } else {
                            None
                        }
                    })
                    .collect();
                let mut excluded_ancestors: std::collections::HashMap<u64, bool> =
                    std::collections::HashMap::new();
                let mut retained_ids = std::collections::HashSet::with_capacity(controls.len());
                controls.retain(|c| {
                    let keep = if Self::is_browser_filter_candidate(c) {
                        let path_opt = control_paths
                            .iter()
                            .find(|(cid, _)| *cid == c.id)
                            .map(|(_, p)| p);
                        let in_excluded_container = path_opt.is_some_and(|path| {
                            path.iter().rev().skip(1).any(|&ancestor_id| {
                                node_by_id
                                    .get(&ancestor_id)
                                    .is_some_and(|idx| chat_transcript_containers.contains(idx))
                                    || Self::ancestor_matches_container(
                                        observation,
                                        &node_by_id,
                                        &mut excluded_ancestors,
                                        ancestor_id,
                                        &[
                                            "AXGroup",
                                            "AXSheet",
                                            "AXDialog",
                                            "AXScrollArea",
                                            "AXList",
                                        ],
                                        Self::is_excluded_browser_container,
                                    )
                            })
                        });
                        if in_excluded_container {
                            false
                        } else if c.role == "AXButton" {
                            if crate::antigravity_ax_labels::is_browser(&c.label)
                                || crate::antigravity_ax_labels::is_open_in_external_browser(
                                    &c.label,
                                )
                            {
                                true
                            } else if crate::antigravity_ax_labels::is_preview(&c.label) {
                                new_tab_search_info.is_some_and(|(search_idx, _)| {
                                    node_by_id.get(&c.id).is_some_and(|&idx| idx > search_idx)
                                })
                            } else if crate::antigravity_ax_labels::is_clear_search(&c.label) {
                                new_tab_search_info.is_some_and(|(search_idx, search_parent)| {
                                    let Some(&idx) = node_by_id.get(&c.id) else {
                                        return false;
                                    };
                                    if idx <= search_idx {
                                        return false;
                                    }
                                    if idx - search_idx <= 6 {
                                        return true;
                                    }
                                    let parent_id = path_opt.and_then(|path| {
                                        path.len().checked_sub(2).map(|p| path[p])
                                    });
                                    parent_id.is_some()
                                        && parent_id == search_parent
                                        && parent_id
                                            .and_then(|pid| node_by_id.get(&pid))
                                            .is_some_and(|&pidx| {
                                                observation.nodes[pidx].data.role == "AXGroup"
                                            })
                                })
                            } else {
                                true
                            }
                        } else {
                            true
                        }
                    } else {
                        true
                    };
                    if keep {
                        retained_ids.insert(c.id);
                    }
                    keep
                });
                control_paths.retain(|(cid, _)| retained_ids.contains(cid));
            }

            if controls
                .iter()
                .any(Self::is_sidebar_grouping_menu_item_candidate)
            {
                let mut customize_menu_ancestors: std::collections::HashMap<u64, bool> =
                    std::collections::HashMap::new();
                let mut group_by_menu_ancestors: std::collections::HashMap<u64, bool> =
                    std::collections::HashMap::new();
                let mut retained_ids = std::collections::HashSet::with_capacity(controls.len());
                controls.retain(|c| {
                    let keep = if Self::is_sidebar_grouping_menu_item_candidate(c) {
                        let path_opt = control_paths
                            .iter()
                            .find(|(cid, _)| *cid == c.id)
                            .map(|(_, p)| p);
                        path_opt.is_some_and(|path| {
                            if crate::antigravity_ax_labels::is_group_by_menu_item(&c.label) {
                                path.iter().rev().skip(1).any(|&ancestor_id| {
                                    Self::ancestor_matches_container(
                                        observation,
                                        &node_by_id,
                                        &mut customize_menu_ancestors,
                                        ancestor_id,
                                        &["AXMenu"],
                                        |_, label| {
                                            crate::antigravity_ax_labels::is_customize_sidebar(
                                                label,
                                            )
                                        },
                                    )
                                })
                            } else {
                                path.iter().rev().skip(1).any(|&ancestor_id| {
                                    Self::ancestor_matches_container(
                                        observation,
                                        &node_by_id,
                                        &mut group_by_menu_ancestors,
                                        ancestor_id,
                                        &["AXMenu"],
                                        |_, label| {
                                            crate::antigravity_ax_labels::is_group_by_menu_item(
                                                label,
                                            )
                                        },
                                    )
                                })
                            }
                        })
                    } else {
                        true
                    };
                    if keep {
                        retained_ids.insert(c.id);
                    }
                    keep
                });
                control_paths.retain(|(cid, _)| retained_ids.contains(cid));
            }
        }
        Ok(FilteredObservation {
            controls,
            control_paths,
        })
    }
    pub(super) fn controls_from_observation_for_bundle(
        observation: &WindowObservation,
        bundle_id: &str,
    ) -> Vec<ManagedControl> {
        Self::filter_controls_from_observation(observation, Some(bundle_id), |node_idx, _| {
            Ok(node_idx as u64 + 1)
        })
        .expect("synthetic node index IDs never fail")
        .controls
    }
    pub(super) fn controls_from_observation(
        &mut self,
        observation: WindowObservation,
    ) -> Result<Vec<ManagedControl>, String> {
        let bundle_id = self
            .target
            .as_ref()
            .map(|target| target.identity.bundle_id.clone());
        self.control_paths.clear();
        self.last_web_area_ids.clear();
        let filtered = Self::filter_controls_from_observation(
            &observation,
            bundle_id.as_deref(),
            |_, element| self.register(element),
        )?;
        for node in &observation.nodes {
            if node.data.role == "AXWebArea" {
                if let Some(index) = self
                    .elements
                    .iter()
                    .position(|old| unsafe { CFEqual(old.0, node.element.0) } != 0)
                {
                    let id = index as u64 + 1;
                    if !self.last_web_area_ids.contains(&id) {
                        self.last_web_area_ids.push(id);
                    }
                }
            }
        }
        self.control_paths = filtered.control_paths;
        Ok(filtered.controls)
    }
}

impl NativeAxProvider {
    pub(super) fn read_window(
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
        self.picker_menu = None;
        self.last_composer_snapshot = None;
        self.last_capture_snapshot = None;
        let scope = self
            .target_for(target)
            .ok_or_else(|| blocked("ax_target_missing"))?
            .scope
            .clone();
        if self.project_sidebar.as_ref() == Some(target) {
            let observation = observe_window(scope, ObservationPurpose::ProjectSidebar)?;
            let mut controls = Vec::with_capacity(observation.nodes.len());
            for node in observation.nodes {
                controls.push(ManagedControl {
                    // Only actionable elements need a stable AX identity across reads.
                    id: if node.data.pressable {
                        self.register(&node.element)?
                    } else {
                        0
                    },
                    role: node.data.role,
                    label: node.data.label,
                    enabled: node.data.enabled,
                    pressable: node.data.pressable,
                    focused: false,
                    editable: false,
                    expanded: None,
                });
            }
            self.validate(target)?;
            return Ok(ManagedWindow {
                identity: target.clone(),
                controls,
            });
        }
        let purpose = if target.bundle_id == ManagedAdapter::Antigravity.bundle_id() {
            ObservationPurpose::AntigravityControls
        } else {
            ObservationPurpose::Controls
        };
        let observation = observe_window(scope, purpose)?;
        let controls = self.controls_from_observation(observation)?;
        self.validate(target)?;
        Ok(ManagedWindow {
            identity: target.clone(),
            controls,
        })
    }
}
