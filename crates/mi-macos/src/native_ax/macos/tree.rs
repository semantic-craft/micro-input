use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ObservationPurpose {
    Controls,
    AntigravityControls,
    ProjectSidebar,
    Sessions,
    SessionDocuments,
    ModelPickerMenu { antigravity: bool },
}

pub(super) fn is_antigravity_hub_web_area(url: Option<&str>, title: Option<&str>) -> bool {
    let Some(raw_url) = url.map(str::trim).filter(|u| !u.is_empty()) else {
        return true;
    };
    if crate::navigation::parse_antigravity_loopback_url(raw_url).is_none() {
        return false;
    }
    match title.map(str::trim).filter(|t| !t.is_empty()) {
        None => true,
        Some(t) => t.contains("Antigravity") || t == "Jetski Web",
    }
}

#[derive(Clone, Default)]
pub(super) struct NodeData {
    pub(super) role: String,
    pub(super) children: Vec<Owned>,
    pub(super) label: String,
    pub(super) enabled: bool,
    pub(super) pressable: bool,
    pub(super) editable: bool,
    pub(super) focused: bool,
    pub(super) expanded: Option<bool>,
    pub(super) url: Option<String>,
}
#[derive(Clone)]
pub(super) struct ObservedNode {
    pub(super) element: Owned,
    pub(super) parent: Option<usize>,
    pub(super) data: NodeData,
}
#[derive(Clone)]
pub(super) struct WindowObservation {
    pub(super) nodes: Vec<ObservedNode>,
}

pub(super) const MAX_SESSION_DOCUMENTS_EMPTY_WEB_AREA_DEPTH: usize = 2;

fn is_session_documents_container_role(role: &str) -> bool {
    matches!(
        role,
        "AXWindow"
            | "AXSheet"
            | "AXDialog"
            | "AXDrawer"
            | "AXPopover"
            | "AXGroup"
            | "AXSplitGroup"
            | "AXTabGroup"
            | "AXScrollArea"
            | "AXLayoutArea"
            | "AXWebArea"
            | "AXApplication"
            | "AXUnknown"
    )
}

pub(super) fn observe_tree(
    root: Owned,
    deadline: Instant,
    read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
) -> Result<WindowObservation, String> {
    observe_tree_with_limit(root, deadline, None, read_node)
}

fn observe_tree_with_limit(
    root: Owned,
    deadline: Instant,
    max_empty_web_area_depth: Option<usize>,
    read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
) -> Result<WindowObservation, String> {
    observe_tree_with_bounds(
        root,
        deadline,
        max_empty_web_area_depth,
        MAX_NODES,
        read_node,
    )
}

fn observe_tree_with_bounds(
    root: Owned,
    deadline: Instant,
    max_empty_web_area_depth: Option<usize>,
    max_nodes: usize,
    read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
) -> Result<WindowObservation, String> {
    observe_tree_with_clock(
        root,
        deadline,
        max_empty_web_area_depth,
        max_nodes,
        read_node,
        Instant::now,
        std::thread::sleep,
    )
}

#[cfg(test)]
pub(super) fn observe_fixture_tree(
    root: Owned,
    deadline: Instant,
    read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
) -> Result<WindowObservation, String> {
    let clock = std::cell::Cell::new(mi_test_support::epoch());
    observe_tree_with_clock(
        root,
        deadline,
        None,
        MAX_NODES,
        read_node,
        || clock.get(),
        |delay| clock.set(clock.get() + delay),
    )
}

fn observe_tree_with_clock(
    root: Owned,
    deadline: Instant,
    max_empty_web_area_depth: Option<usize>,
    max_nodes: usize,
    mut read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
    now: impl Fn() -> Instant,
    wait: impl Fn(Duration),
) -> Result<WindowObservation, String> {
    loop {
        match observe_tree_once_with_bounds(
            root.clone(),
            deadline,
            max_empty_web_area_depth,
            max_nodes,
            &mut read_node,
            &now,
        ) {
            Err(error) if invalid_ax_observation(&error) => {
                let remaining = deadline
                    .checked_duration_since(now())
                    .ok_or_else(|| blocked("ax_snapshot_timeout"))?;
                wait(remaining.min(Duration::from_millis(10)));
            }
            result => return result,
        }
    }
}

pub(super) fn invalid_ax_observation(error: &str) -> bool {
    matches!(
        error,
        "blocked:ax_batch_-25202" | "blocked:ax_attribute_-25202"
    )
}

#[cfg(test)]
pub(super) fn observe_tree_once(
    root: Owned,
    deadline: Instant,
    read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
) -> Result<WindowObservation, String> {
    observe_tree_once_with_bounds(
        root,
        deadline,
        None,
        MAX_NODES,
        read_node,
        mi_test_support::epoch,
    )
}

#[cfg(test)]
pub(super) fn observe_tree_once_with_limit(
    root: Owned,
    deadline: Instant,
    max_empty_web_area_depth: Option<usize>,
    read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
) -> Result<WindowObservation, String> {
    observe_tree_once_with_bounds(
        root,
        deadline,
        max_empty_web_area_depth,
        MAX_NODES,
        read_node,
        mi_test_support::epoch,
    )
}

fn observe_tree_once_with_bounds(
    root: Owned,
    deadline: Instant,
    max_empty_web_area_depth: Option<usize>,
    max_nodes: usize,
    mut read_node: impl FnMut(&Owned) -> Result<Option<NodeData>, String>,
    now: impl Fn() -> Instant,
) -> Result<WindowObservation, String> {
    let mut nodes = Vec::new();
    let mut pending = vec![(root, None, 0usize, 0usize)];
    let mut visited = 0;
    while let Some((element, parent, depth, empty_web_area_depth)) = pending.pop() {
        visited += 1;
        if visited > max_nodes || depth > MAX_DEPTH {
            return Err(blocked("ax_tree_limit"));
        }
        if now() >= deadline {
            return Err(blocked("ax_snapshot_timeout"));
        }
        let Some(mut data) = read_node(&element)? else {
            continue;
        };
        if now() >= deadline {
            return Err(blocked("ax_snapshot_timeout"));
        }
        let next_empty_web_area_depth = if let Some(limit) = max_empty_web_area_depth {
            if data.role == "AXWebArea" {
                if data
                    .url
                    .as_deref()
                    .is_some_and(|url| !url.trim().is_empty())
                    || empty_web_area_depth >= limit
                {
                    data.children.clear();
                    empty_web_area_depth
                } else {
                    empty_web_area_depth + 1
                }
            } else if empty_web_area_depth > 0 {
                if empty_web_area_depth >= limit {
                    data.children.clear();
                    empty_web_area_depth
                } else {
                    empty_web_area_depth + 1
                }
            } else {
                0
            }
        } else {
            0
        };
        if visited + pending.len() + data.children.len() > max_nodes {
            return Err(blocked("ax_tree_limit"));
        }
        let index = nodes.len();
        for child in std::mem::take(&mut data.children).into_iter().rev() {
            pending.push((child, Some(index), depth + 1, next_empty_web_area_depth));
        }
        nodes.push(ObservedNode {
            element,
            parent,
            data,
        });
    }
    Ok(WindowObservation { nodes })
}

pub(super) fn read_observed_composer_node(
    purpose: ObservationPurpose,
    mut attributes: impl FnMut(&[&str]) -> Result<Vec<Option<Owned>>, String>,
    mut settable: impl FnMut(&str) -> Result<bool, String>,
    mut actions: impl FnMut() -> Result<Vec<String>, String>,
) -> Result<Option<NodeData>, String> {
    let mut attrs = attributes(&[
        "AXRole",
        "AXSubrole",
        "AXHidden",
        "AXChildren",
        "AXDescription",
        "AXTitle",
        "AXHelp",
        "AXEnabled",
        "AXFocused",
        "AXExpanded",
    ])?
    .into_iter();
    let role =
        text_attribute(attrs.next().flatten())?.ok_or_else(|| blocked("ax_role_unavailable"))?;
    let subrole = text_attribute(attrs.next().flatten())?;
    let hidden = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
    let raw_children = attrs.next().flatten();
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
    let combobox = role == "AXComboBox";
    let labeled_input = role == "AXTextField" || combobox;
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
    let children = if input {
        Vec::new()
    } else {
        raw_children
            .as_ref()
            .map(|value| value.array())
            .transpose()?
            .unwrap_or_default()
    };
    let status_group = role == "AXGroup" && subrole.as_deref() == Some("AXApplicationStatus");
    let mut data = NodeData {
        role,
        children,
        enabled: true,
        ..Default::default()
    };
    if labeled_input {
        let desc = text_attribute(raw_desc)?;
        let title = text_attribute(raw_title)?;
        data.label = desc
            .filter(|s| !s.trim().is_empty())
            .or(title)
            .unwrap_or_default();
        data.enabled = bool_attribute(raw_enabled)?.unwrap_or(true);
        data.focused = bool_attribute(raw_focused)?.unwrap_or(false);
        data.editable = subrole.as_deref() != Some("AXSecureTextField") && settable("AXValue")?;
    } else if input {
        data.enabled = bool_attribute(raw_enabled)?.unwrap_or(true);
        data.focused = bool_attribute(raw_focused)?.unwrap_or(false);
        data.editable = data.role != "AXSecureTextField"
            && subrole.as_deref() != Some("AXSecureTextField")
            && settable("AXValue")?;
    } else if button || data.role == "AXHeading" || status_group {
        let desc = text_attribute(raw_desc)?;
        let title = text_attribute(raw_title)?;
        data.label = desc
            .filter(|s| !s.trim().is_empty())
            .or_else(|| title.filter(|s| !s.trim().is_empty()))
            .or_else(|| {
                button
                    .then(|| lenient_text_attribute(raw_help).ok().flatten())
                    .flatten()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_default();
        data.enabled = bool_attribute(raw_enabled)?.unwrap_or(true);
        if data.role == "AXPopUpButton" {
            data.expanded = bool_attribute(raw_expanded)?;
        }
        data.pressable = button && actions()?.iter().any(|action| action == "AXPress");
    } else if purpose == ObservationPurpose::AntigravityControls && data.role == "AXWebArea" {
        let mut web_attrs = attributes(&["AXURL"])?.into_iter();
        data.url = web_attrs
            .next()
            .flatten()
            .map(lenient_url_attribute)
            .transpose()?;
        let title = lenient_text_attribute(raw_title)?;
        if !is_antigravity_hub_web_area(data.url.as_deref(), title.as_deref()) {
            data.children.clear();
        }
    }
    Ok(Some(data))
}

pub(super) fn observe_composer_subtree(
    root: Owned,
    purpose: ObservationPurpose,
    deadline: Instant,
) -> Result<Option<WindowObservation>, String> {
    match observe_tree_with_bounds(root, deadline, None, MAX_COMPOSER_NODES, |element| {
        read_observed_composer_node(
            purpose,
            |names| element.attributes(names, deadline),
            |name| element.settable(name),
            || element.actions(),
        )
    }) {
        Ok(obs) => Ok(Some(obs)),
        Err(err) if err == blocked("ax_tree_limit") => Ok(None),
        Err(err) => Err(err),
    }
}

pub(super) fn observe_window(
    root: Owned,
    purpose: ObservationPurpose,
) -> Result<WindowObservation, String> {
    observe_window_until(root, purpose, Instant::now() + Duration::from_secs(2))
}
pub(super) fn observe_window_until(
    root: Owned,
    purpose: ObservationPurpose,
    deadline: Instant,
) -> Result<WindowObservation, String> {
    if purpose != ObservationPurpose::Controls {
        crate::perf::inc_ag_ax_crawls();
    }
    let max_empty_web_area_depth = (purpose == ObservationPurpose::SessionDocuments)
        .then_some(MAX_SESSION_DOCUMENTS_EMPTY_WEB_AREA_DEPTH);
    observe_tree_with_limit(root, deadline, max_empty_web_area_depth, |element| {
        read_observed_node(
            purpose,
            |names| element.attributes(names, deadline),
            |name| element.settable(name),
            || element.actions(),
        )
    })
}

pub(super) fn read_observed_node(
    purpose: ObservationPurpose,
    mut attributes: impl FnMut(&[&str]) -> Result<Vec<Option<Owned>>, String>,
    mut settable: impl FnMut(&str) -> Result<bool, String>,
    mut actions: impl FnMut() -> Result<Vec<String>, String>,
) -> Result<Option<NodeData>, String> {
    let mut attrs = attributes(&["AXRole", "AXSubrole", "AXHidden", "AXChildren"])?.into_iter();
    let role =
        text_attribute(attrs.next().flatten())?.ok_or_else(|| blocked("ax_role_unavailable"))?;
    let subrole = text_attribute(attrs.next().flatten())?;
    let hidden = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
    let raw_children = attrs.next().flatten();
    if hidden || (role == "AXStaticText" && purpose != ObservationPurpose::Sessions) {
        return Ok(None);
    }
    let input = matches!(
        role.as_str(),
        "AXTextArea" | "AXTextField" | "AXSecureTextField"
    );
    let combobox = role == "AXComboBox";
    let labeled_input = role == "AXTextField" || combobox;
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
    let defer_session_doc_web_area_children =
        purpose == ObservationPurpose::SessionDocuments && role == "AXWebArea";
    let skip_children = input
        || (purpose == ObservationPurpose::Sessions && role == "AXStaticText")
        || (purpose == ObservationPurpose::SessionDocuments
            && !is_session_documents_container_role(&role));
    let children = if skip_children || defer_session_doc_web_area_children {
        Vec::new()
    } else {
        raw_children
            .as_ref()
            .map(|value| value.array())
            .transpose()?
            .unwrap_or_default()
    };
    let picker_item = button || role == "AXRow";
    let status_group = role == "AXGroup" && subrole.as_deref() == Some("AXApplicationStatus");
    let session_container = purpose == ObservationPurpose::Sessions
        && !children.is_empty()
        && matches!(role.as_str(), "AXGroup" | "AXScrollArea" | "AXList");
    let picker_container = matches!(purpose, ObservationPurpose::ModelPickerMenu { .. })
        && !children.is_empty()
        && matches!(role.as_str(), "AXGroup" | "AXScrollArea" | "AXList");
    let project_container = purpose == ObservationPurpose::ProjectSidebar && !children.is_empty();
    let names: &[&str] = match purpose {
        ObservationPurpose::Controls | ObservationPurpose::AntigravityControls if labeled_input => {
            &["AXDescription", "AXTitle", "AXEnabled", "AXFocused"]
        }
        ObservationPurpose::Controls | ObservationPurpose::AntigravityControls if input => {
            &["AXEnabled", "AXFocused"]
        }
        ObservationPurpose::Controls
        | ObservationPurpose::AntigravityControls
        | ObservationPurpose::ModelPickerMenu { .. }
            if role == "AXPopUpButton" =>
        {
            &["AXDescription", "AXTitle", "AXEnabled", "AXExpanded"]
        }
        ObservationPurpose::Controls | ObservationPurpose::AntigravityControls
            if button || role == "AXHeading" || status_group =>
        {
            &["AXDescription", "AXTitle", "AXEnabled"]
        }
        ObservationPurpose::ModelPickerMenu { .. } if picker_item => {
            &["AXDescription", "AXTitle", "AXEnabled"]
        }
        ObservationPurpose::ModelPickerMenu { antigravity: true } if role == "AXWebArea" => {
            &["AXURL", "AXTitle"]
        }
        ObservationPurpose::ModelPickerMenu { .. } if picker_container => {
            &["AXDescription", "AXTitle"]
        }
        ObservationPurpose::ProjectSidebar if matches!(role.as_str(), "AXButton" | "AXLink") => {
            &["AXDescription", "AXTitle", "AXHelp", "AXEnabled"]
        }
        ObservationPurpose::AntigravityControls | ObservationPurpose::ProjectSidebar
            if role == "AXWebArea" =>
        {
            &["AXURL", "AXTitle"]
        }
        ObservationPurpose::Sessions if role == "AXLink" => {
            &["AXDescription", "AXTitle", "AXEnabled", "AXURL"]
        }
        ObservationPurpose::Sessions if role == "AXButton" => {
            &["AXDescription", "AXTitle", "AXEnabled", "AXExpanded"]
        }
        ObservationPurpose::Sessions if role == "AXStaticText" => &["AXValue", "AXEnabled"],
        ObservationPurpose::Sessions if session_container => &["AXDescription", "AXTitle"],
        ObservationPurpose::ProjectSidebar if project_container => {
            &["AXDescription", "AXTitle", "AXHelp"]
        }
        ObservationPurpose::Sessions | ObservationPurpose::SessionDocuments
            if role == "AXWebArea" =>
        {
            &["AXURL"]
        }
        _ => &[],
    };
    let mut attrs = if names.is_empty() {
        Vec::new()
    } else {
        attributes(names)?
    }
    .into_iter();
    let mut data = NodeData {
        role,
        children,
        enabled: true,
        ..Default::default()
    };
    match purpose {
        ObservationPurpose::Controls | ObservationPurpose::AntigravityControls if labeled_input => {
            let desc = text_attribute(attrs.next().flatten())?;
            let title = text_attribute(attrs.next().flatten())?;
            data.label = desc
                .filter(|s| !s.trim().is_empty())
                .or(title)
                .unwrap_or_default();
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            data.focused = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
            data.editable = subrole.as_deref() != Some("AXSecureTextField") && settable("AXValue")?;
        }
        ObservationPurpose::Controls | ObservationPurpose::AntigravityControls if input => {
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            data.focused = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
            data.editable = data.role != "AXSecureTextField"
                && subrole.as_deref() != Some("AXSecureTextField")
                && settable("AXValue")?;
        }
        ObservationPurpose::Controls | ObservationPurpose::AntigravityControls
            if button || data.role == "AXHeading" || status_group =>
        {
            let desc = text_attribute(attrs.next().flatten())?;
            let title = text_attribute(attrs.next().flatten())?;
            data.label = desc
                .filter(|s| !s.trim().is_empty())
                .or_else(|| title.filter(|s| !s.trim().is_empty()))
                .unwrap_or_default();
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            if data.role == "AXPopUpButton" {
                data.expanded = bool_attribute(attrs.next().flatten())?;
            }
            if button && data.label.trim().is_empty() {
                let help_attrs = attributes(&["AXHelp"])?;
                if let Some(help) = help_attrs
                    .into_iter()
                    .next()
                    .flatten()
                    .and_then(|value| lenient_text_attribute(Some(value)).ok().flatten())
                    .filter(|s| !s.trim().is_empty())
                {
                    data.label = help;
                }
            }
            data.pressable = button && actions()?.iter().any(|action| action == "AXPress");
        }
        ObservationPurpose::ModelPickerMenu { .. } if picker_item => {
            let desc = lenient_text_attribute(attrs.next().flatten())?;
            let title = lenient_text_attribute(attrs.next().flatten())?;
            data.label = desc
                .filter(|s| !s.trim().is_empty())
                .or_else(|| title.filter(|s| !s.trim().is_empty()))
                .unwrap_or_default();
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            if data.role == "AXPopUpButton" {
                data.expanded = bool_attribute(attrs.next().flatten())?;
            }
            if data.label.trim().is_empty() {
                let help_attrs = attributes(&["AXHelp"])?;
                if let Some(help) = help_attrs
                    .into_iter()
                    .next()
                    .flatten()
                    .and_then(|value| lenient_text_attribute(Some(value)).ok().flatten())
                    .filter(|s| !s.trim().is_empty())
                {
                    data.label = help;
                }
            }
            data.pressable = !data.label.trim().is_empty()
                && actions()?.iter().any(|action| action == "AXPress");
        }
        ObservationPurpose::ModelPickerMenu { antigravity: true } if data.role == "AXWebArea" => {
            data.url = attrs
                .next()
                .flatten()
                .map(lenient_url_attribute)
                .transpose()?;
            let title = lenient_text_attribute(attrs.next().flatten())?;
            if !is_antigravity_hub_web_area(data.url.as_deref(), title.as_deref()) {
                data.children.clear();
            }
        }
        ObservationPurpose::ModelPickerMenu { .. } if picker_container => {
            for value in attrs {
                if lenient_text_attribute(value)?
                    .as_deref()
                    .is_some_and(crate::antigravity_ax_labels::is_chat_transcript_region)
                {
                    data.children.clear();
                    break;
                }
            }
        }
        ObservationPurpose::ProjectSidebar
            if matches!(data.role.as_str(), "AXButton" | "AXLink") =>
        {
            let desc = lenient_text_attribute(attrs.next().flatten())?.unwrap_or_default();
            let title = lenient_text_attribute(attrs.next().flatten())?.unwrap_or_default();
            let help = lenient_text_attribute(attrs.next().flatten())?.unwrap_or_default();
            if [&desc, &title, &help]
                .iter()
                .any(|s| crate::antigravity_ax_labels::is_chat_transcript_region(s))
            {
                data.children.clear();
            }
            let description = if desc.trim().is_empty() { help } else { desc };
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            data.label =
                if crate::antigravity_ax_labels::is_new_conversation_in_project(&description) {
                    description
                } else {
                    title
                };
            data.pressable = data.enabled
                && crate::antigravity_ax_labels::is_new_conversation_in_project(&data.label)
                && actions()?.iter().any(|a| a == "AXPress");
        }
        ObservationPurpose::AntigravityControls | ObservationPurpose::ProjectSidebar
            if data.role == "AXWebArea" =>
        {
            data.url = attrs
                .next()
                .flatten()
                .map(lenient_url_attribute)
                .transpose()?;
            let title = lenient_text_attribute(attrs.next().flatten())?;
            if !is_antigravity_hub_web_area(data.url.as_deref(), title.as_deref()) {
                data.children.clear();
            } else if purpose == ObservationPurpose::ProjectSidebar {
                data.label = title.unwrap_or_default();
            }
        }
        ObservationPurpose::Sessions if data.role == "AXLink" => {
            let desc = lenient_text_attribute(attrs.next().flatten())?;
            let title = lenient_text_attribute(attrs.next().flatten())?;
            data.label = desc
                .filter(|s| !s.trim().is_empty())
                .or(title)
                .unwrap_or_default();
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            data.url = attrs
                .next()
                .flatten()
                .map(lenient_url_attribute)
                .transpose()?;
            data.pressable = data.enabled
                && data.url.as_deref().is_some_and(|url| {
                    crate::navigation::parse_antigravity_loopback_url(url).is_some()
                })
                && actions()?.iter().any(|action| action == "AXPress");
        }
        ObservationPurpose::Sessions if data.role == "AXButton" => {
            let desc = lenient_text_attribute(attrs.next().flatten())?;
            let title = lenient_text_attribute(attrs.next().flatten())?;
            data.label = desc
                .filter(|s| !s.trim().is_empty())
                .or(title)
                .unwrap_or_default();
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            data.expanded = bool_attribute(attrs.next().flatten())?;
            data.pressable = data.enabled && actions()?.iter().any(|action| action == "AXPress");
        }
        ObservationPurpose::Sessions if data.role == "AXStaticText" => {
            data.label = lenient_text_attribute(attrs.next().flatten())?.unwrap_or_default();
            data.enabled = bool_attribute(attrs.next().flatten())?.unwrap_or(true);
            data.pressable = false;
        }
        ObservationPurpose::Sessions | ObservationPurpose::ProjectSidebar
            if session_container || project_container =>
        {
            for value in attrs {
                if lenient_text_attribute(value)?
                    .as_deref()
                    .is_some_and(crate::antigravity_ax_labels::is_chat_transcript_region)
                {
                    data.children.clear();
                    break;
                }
            }
        }
        ObservationPurpose::Sessions | ObservationPurpose::SessionDocuments
            if data.role == "AXWebArea" =>
        {
            data.url = attrs
                .next()
                .flatten()
                .map(lenient_url_attribute)
                .transpose()?;
            if purpose == ObservationPurpose::SessionDocuments {
                if data.url.as_deref().is_none_or(|url| url.trim().is_empty()) {
                    data.children = raw_children
                        .map(|value| value.array())
                        .transpose()?
                        .unwrap_or_default();
                }
            } else if !is_antigravity_hub_web_area(data.url.as_deref(), None) {
                data.children.clear();
            }
        }
        _ => {}
    }
    Ok(Some(data))
}
