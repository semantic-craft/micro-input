use super::*;

#[derive(Debug, Default)]
pub struct AntigravityFocus {
    frontmost: bool,
    window: Option<Owned>,
}

impl AntigravityFocus {
    /// None when backgrounded. Compare actual AX windows, never titles or documents.
    pub fn window_changed(&mut self, pid: i32) -> Option<bool> {
        let previous = std::mem::take(self);
        if pid <= 0
            || crate::platform::frontmost_application_pid() != Some(pid)
            || !accessibility_trusted()
        {
            return None;
        }
        let app = unsafe { Owned::from_create(AXUIElementCreateApplication(pid)) }?;
        let window = app.attr("AXFocusedWindow").ok().flatten();
        let changed = match (&previous.window, &window) {
            (Some(a), Some(b)) => unsafe { CFEqual(a.0, b.0) == 0 },
            _ => !previous.frontmost || previous.window.is_some() || window.is_some(),
        };
        self.frontmost = true;
        self.window = window;
        Some(changed)
    }
}

pub fn frontmost_selected_antigravity_conversation(pid: i32, port: u16) -> Option<String> {
    frontmost_selected_antigravity_conversation_for_ports(
        pid,
        crate::navigation::AntigravityUiPorts::single(port),
    )
}

pub fn frontmost_selected_antigravity_conversation_for_ports(
    pid: i32,
    ports: crate::navigation::AntigravityUiPorts,
) -> Option<String> {
    if !ports.any_nonzero() || pid <= 0 {
        return None;
    }
    if crate::platform::frontmost_application_pid() != Some(pid) {
        return None;
    }
    if !accessibility_trusted() {
        return None;
    }
    let application = unsafe { Owned::from_create(AXUIElementCreateApplication(pid)) }?;
    let deadline = Instant::now() + Duration::from_millis(400);
    if unsafe { AXUIElementSetMessagingTimeout(application.0, 0.2) } != 0 {
        return None;
    }
    enable_application_accessibility(pid, &application).ok()?;
    let mut attrs = application
        .attributes(&["AXFrontmost", "AXFocusedWindow", "AXWindows"], deadline)
        .ok()?
        .into_iter();
    if bool_attribute(attrs.next().flatten()).ok()? != Some(true) {
        return None;
    }
    let focused = attrs.next().flatten();
    let windows = attrs.next().flatten()?.array().ok()?;
    let focused_window = focused.as_ref().and_then(|focused| {
        let in_windows = windows
            .iter()
            .any(|window| unsafe { CFEqual(window.0, focused.0) } != 0);
        if !in_windows {
            return None;
        }
        let mut win_attrs = focused
            .attributes(&["AXRole", "AXMinimized"], deadline)
            .ok()?
            .into_iter();
        let role = text_attribute(win_attrs.next().flatten()).ok()??;
        let minimized = bool_attribute(win_attrs.next().flatten())
            .ok()?
            .unwrap_or(false);
        (role == "AXWindow" && !minimized).then(|| focused.clone())
    });
    let window = match focused_window {
        Some(window) => window,
        None => {
            let mut visible = Vec::new();
            for element in windows {
                let mut win_attrs = element
                    .attributes(&["AXRole", "AXMinimized"], deadline)
                    .ok()?
                    .into_iter();
                let role = text_attribute(win_attrs.next().flatten()).ok()??;
                let minimized = bool_attribute(win_attrs.next().flatten())
                    .ok()?
                    .unwrap_or(false);
                if role == "AXWindow" && !minimized {
                    visible.push(element);
                }
            }
            if visible.len() != 1 {
                return None;
            }
            visible.swap_remove(0)
        }
    };
    let observation =
        observe_window_until(window, ObservationPurpose::SessionDocuments, deadline).ok()?;
    let nav_window = crate::navigation::SessionNavigationWindow {
        pid,
        window: 1,
        selected_urls: selected_web_area_urls(&observation),
    };
    crate::navigation::selected_conversation_for_ports(&nav_window, ports).ok()
}

pub(super) fn selected_web_area_urls(observation: &WindowObservation) -> Vec<String> {
    let mut selected_urls = Vec::new();
    for node in &observation.nodes {
        let Some(url) = &node.data.url else {
            continue;
        };
        if node.data.role == "AXWebArea" {
            let mut ancestor = node.parent;
            let mut nested = false;
            while let Some(index) = ancestor {
                let parent = &observation.nodes[index];
                if parent.data.role == "AXWebArea"
                    && parent.data.url.as_ref().is_some_and(|url| !url.is_empty())
                {
                    nested = true;
                    break;
                }
                ancestor = parent.parent;
            }
            if !nested && !url.is_empty() {
                selected_urls.push(url.clone());
            }
        }
    }
    selected_urls
}

pub(super) fn subtree_end(nodes: &[ObservedNode], root: usize) -> usize {
    let mut index = root + 1;
    while index < nodes.len() && nodes[index].parent.is_some_and(|parent| parent >= root) {
        index += 1;
    }
    index
}

fn is_sidebar_boundary_label(trimmed: &str) -> bool {
    crate::antigravity_ax_labels::is_sidebar_boundary(trimmed)
}

fn is_row_action_label(trimmed: &str) -> bool {
    crate::antigravity_ax_labels::is_row_action(trimmed)
}

pub(super) fn is_utility_sidebar_button_label(label: &str) -> bool {
    crate::antigravity_ax_labels::is_utility_sidebar_button(label)
}

fn is_row_boundary_button(node: &ObservedNode) -> bool {
    let trimmed = node.data.label.trim();
    !is_row_action_label(trimmed)
        && (node.data.expanded.is_some() || is_sidebar_boundary_label(trimmed))
}

pub(super) fn classify_sidebar_row(
    observation: &WindowObservation,
    link_idx: usize,
) -> Option<(String, crate::navigation::SidebarRowVisualState)> {
    use crate::navigation::SidebarRowVisualState;
    let nodes = &observation.nodes;
    let link = nodes.get(link_idx)?;
    let link_end = subtree_end(nodes, link_idx);
    let mut title = link.data.label.trim().to_string();
    if title.is_empty() {
        for child in &nodes[(link_idx + 1)..link_end] {
            if child.data.role == "AXStaticText" && !child.data.label.trim().is_empty() {
                title = child.data.label.trim().to_string();
                break;
            }
        }
    }
    let mut container = link.parent;
    for _ in 0..2 {
        if let Some(c) = container {
            if subtree_end(nodes, c) == link_end {
                container = nodes[c].parent;
            } else {
                break;
            }
        }
    }
    let container_idx = container?;
    let container_end = subtree_end(nodes, container_idx);
    let mut has_stop = false;
    let mut has_archive = false;
    let mut after_actions_idx = link_end;
    let mut idx = link_end;
    while idx < container_end {
        let node = &nodes[idx];
        if node.data.role == "AXLink" || node.data.role == "AXHeading" {
            break;
        }
        if node.data.role == "AXButton" {
            if is_row_boundary_button(node) {
                break;
            }
            let trimmed = node.data.label.trim();
            if crate::antigravity_ax_labels::is_stop_execution(trimmed) {
                has_stop = true;
            } else if crate::antigravity_ax_labels::is_archive_conversation(trimmed) {
                has_archive = true;
            }
            if is_row_action_label(trimmed) {
                after_actions_idx = subtree_end(nodes, idx);
            }
        }
        idx += 1;
    }
    let row_end = idx;
    if has_stop {
        Some((title, SidebarRowVisualState::InProgress))
    } else if has_archive {
        let has_trailing_timestamp = nodes[after_actions_idx..row_end]
            .iter()
            .any(|n| n.data.role == "AXStaticText" && !n.data.label.trim().is_empty());
        let state = if has_trailing_timestamp {
            SidebarRowVisualState::ReadIdle
        } else {
            SidebarRowVisualState::UnreadIdle
        };
        Some((title, state))
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SidebarArchiveLookup {
    Found { archive_button_idx: usize },
    RunningConversation,
    RowNotFound,
    ArchiveControlMissing,
}

pub(super) fn find_sidebar_row_archive_action(
    observation: &WindowObservation,
    target_cid: &str,
) -> SidebarArchiveLookup {
    let nodes = &observation.nodes;
    let mut saw_matching_row = false;
    for (link_idx, link) in nodes.iter().enumerate() {
        if link.data.role != "AXLink" {
            continue;
        }
        if link
            .data
            .url
            .as_deref()
            .and_then(extract_antigravity_conversation_id)
            != Some(target_cid)
        {
            continue;
        }
        saw_matching_row = true;
        let link_end = subtree_end(nodes, link_idx);
        let mut container = link.parent;
        for _ in 0..2 {
            if let Some(c) = container {
                if subtree_end(nodes, c) == link_end {
                    container = nodes[c].parent;
                } else {
                    break;
                }
            }
        }
        let Some(container_idx) = container else {
            continue;
        };
        let container_end = subtree_end(nodes, container_idx);
        let mut has_stop = false;
        let mut archive_button_idx = None;
        let mut idx = link_end;
        while idx < container_end {
            let node = &nodes[idx];
            if node.data.role == "AXLink" || node.data.role == "AXHeading" {
                break;
            }
            if node.data.role == "AXButton" {
                if is_row_boundary_button(node) {
                    break;
                }
                let trimmed = node.data.label.trim();
                if crate::antigravity_ax_labels::is_stop_execution(trimmed) {
                    has_stop = true;
                } else if crate::antigravity_ax_labels::is_archive_conversation(trimmed)
                    && archive_button_idx.is_none()
                {
                    archive_button_idx = Some(idx);
                }
            }
            idx += 1;
        }
        if has_stop {
            return SidebarArchiveLookup::RunningConversation;
        }
        if let Some(archive_button_idx) = archive_button_idx {
            return SidebarArchiveLookup::Found { archive_button_idx };
        }
    }
    if saw_matching_row {
        SidebarArchiveLookup::ArchiveControlMissing
    } else {
        SidebarArchiveLookup::RowNotFound
    }
}

pub(super) fn collect_ordered_sidebar_conversation_links(
    observation: &WindowObservation,
) -> Vec<(String, usize)> {
    let mut seen = std::collections::HashSet::new();
    let mut links = Vec::new();
    for (idx, node) in observation.nodes.iter().enumerate() {
        if node.data.role != "AXLink" {
            continue;
        }
        let Some(cid) = node
            .data
            .url
            .as_deref()
            .and_then(extract_antigravity_conversation_id)
        else {
            continue;
        };
        if seen.insert(cid.to_string()) {
            links.push((cid.to_string(), idx));
        }
    }
    links
}

fn find_antigravity_hub_web_area(observation: &WindowObservation) -> Option<usize> {
    let mut fallback = None;
    for (idx, node) in observation.nodes.iter().enumerate() {
        if node.data.role != "AXWebArea" {
            continue;
        }
        let Some(url) = node.data.url.as_deref().filter(|u| !u.trim().is_empty()) else {
            continue;
        };
        let mut ancestor = node.parent;
        let mut nested = false;
        while let Some(parent_idx) = ancestor {
            let parent = &observation.nodes[parent_idx];
            if parent.data.role == "AXWebArea"
                && parent
                    .data
                    .url
                    .as_deref()
                    .is_some_and(|u| !u.trim().is_empty())
            {
                nested = true;
                break;
            }
            ancestor = parent.parent;
        }
        if nested || !is_antigravity_hub_web_area(Some(url), None) {
            continue;
        }
        if extract_antigravity_conversation_id(url).is_some() {
            return Some(idx);
        }
        if fallback.is_none() {
            fallback = Some(idx);
        }
    }
    fallback
}

pub(super) fn read_hub_active_cid(
    observation: &WindowObservation,
) -> (Option<Owned>, Option<String>) {
    let Some(idx) = find_antigravity_hub_web_area(observation) else {
        return (None, None);
    };
    let node = &observation.nodes[idx];
    let active_cid = node
        .data
        .url
        .as_deref()
        .and_then(extract_antigravity_conversation_id)
        .map(str::to_owned);
    (Some(node.element.clone()), active_cid)
}

pub(super) fn read_live_hub_cid(
    window: &Owned,
    hub_web_area: Option<&Owned>,
    deadline: Instant,
) -> Result<Option<String>, String> {
    if let Some(web_area) = hub_web_area {
        if let Ok(url_opt) = web_area
            .attr("AXURL")
            .and_then(|val| val.map(lenient_url_attribute).transpose())
        {
            if let Some(url) = url_opt.as_deref().filter(|u| !u.trim().is_empty()) {
                if is_antigravity_hub_web_area(Some(url), None) {
                    return Ok(extract_antigravity_conversation_id(url).map(str::to_owned));
                }
            }
        }
    }
    let obs = observe_window_until(
        window.clone(),
        ObservationPurpose::SessionDocuments,
        deadline,
    )?;
    let (_, active_cid) = read_hub_active_cid(&obs);
    Ok(active_cid)
}

pub(super) fn press_sidebar_conversation_link(
    window: &Owned,
    hub_web_area: Option<&Owned>,
    observation: &WindowObservation,
    node_idx: usize,
    target_cid: &str,
) -> Result<(), String> {
    let link_node = &observation.nodes[node_idx];
    if !link_node.data.enabled {
        return Err(blocked("sidebar_conversations_unavailable"));
    }
    let _ = link_node.element.action("AXScrollToVisible");
    link_node.element.action("AXPress")?;
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut backoff_ms = 2u64;
    loop {
        if let Ok(live_cid) = read_live_hub_cid(window, hub_web_area, deadline) {
            if live_cid.as_deref() == Some(target_cid) {
                return Ok(());
            }
        }
        let now = Instant::now();
        if now >= deadline {
            return Err("unconfirmed:sidebar_conversation_step_readback".into());
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
        backoff_ms = next_poll_backoff_ms(backoff_ms);
    }
}

pub(super) fn observe_sidebar_conversations(
    observation: &WindowObservation,
    ports: crate::navigation::AntigravityUiPorts,
) -> Vec<crate::navigation::SidebarConversationObservation> {
    use crate::navigation::{conversation_id_from_url_for_ports, SidebarConversationObservation};
    let mut rows = Vec::new();
    for (idx, node) in observation.nodes.iter().enumerate() {
        if node.data.role != "AXLink" {
            continue;
        }
        let Some(cid) = node
            .data
            .url
            .as_deref()
            .and_then(|url| conversation_id_from_url_for_ports(url, ports))
        else {
            continue;
        };
        if let Some((title, state)) = classify_sidebar_row(observation, idx) {
            rows.push(SidebarConversationObservation {
                conversation_id: cid.to_string(),
                title,
                state,
            });
        }
    }
    rows
}
