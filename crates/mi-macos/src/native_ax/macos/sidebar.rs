use super::*;

fn find_sidebar_conversation_link(
    observation: &WindowObservation,
    ports: crate::navigation::AntigravityUiPorts,
    conversation: &str,
) -> Option<usize> {
    for (idx, node) in observation.nodes.iter().enumerate() {
        if node.data.role != "AXLink" || !node.data.enabled || !node.data.pressable {
            continue;
        }
        if node
            .data
            .url
            .as_deref()
            .and_then(|url| crate::navigation::conversation_id_from_url_for_ports(url, ports))
            != Some(conversation)
        {
            continue;
        }
        if classify_sidebar_row(observation, idx).is_some() {
            return Some(idx);
        }
    }
    None
}

pub(super) fn find_collapsed_toggle_sidebar_button(
    observation: &WindowObservation,
) -> Option<usize> {
    let mut matches = observation
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| {
            let trimmed = node.data.label.trim();
            let is_collapsed_toggle = (crate::antigravity_ax_labels::is_toggle_sidebar(trimmed)
                && node.data.expanded == Some(false))
                || (crate::antigravity_ax_labels::is_open_sidebar(trimmed)
                    && node.data.expanded != Some(true));
            (node.data.role == "AXButton"
                && node.data.enabled
                && node.data.pressable
                && is_collapsed_toggle)
                .then_some(idx)
        });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn project_header_button_for_link(
    observation: &WindowObservation,
    link_idx: usize,
    ports: crate::navigation::AntigravityUiPorts,
) -> Option<usize> {
    let nodes = &observation.nodes;
    if let Some(parent_idx) = nodes[link_idx].parent {
        let mut siblings = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.parent == Some(parent_idx)
                    && n.data.role == "AXButton"
                    && n.data.enabled
                    && n.data.pressable
                    && !is_utility_sidebar_button_label(&n.data.label)
            })
            .map(|(idx, _)| idx);
        if let Some(btn_idx) = siblings.next() {
            if siblings.next().is_none() {
                return Some(btn_idx);
            }
        }
    }
    let lower = link_idx.saturating_sub(6);
    for idx in (lower..link_idx).rev() {
        let node = &nodes[idx];
        if node.data.role == "AXLink"
            && node
                .data
                .url
                .as_deref()
                .and_then(|u| crate::navigation::conversation_id_from_url_for_ports(u, ports))
                .is_some()
        {
            break;
        }
        if node.data.role == "AXButton"
            && node.data.enabled
            && node.data.pressable
            && !is_utility_sidebar_button_label(&node.data.label)
        {
            return Some(idx);
        }
    }
    None
}

pub(super) fn locate_target_project_header(
    observation: &WindowObservation,
    ports: crate::navigation::AntigravityUiPorts,
    workspace_path: &str,
    project_id: Option<&str>,
    collapsed_fallback: bool,
) -> Option<usize> {
    if let Some(pid_str) = project_id.filter(|s| !s.is_empty()) {
        let mut saw_project_header = false;
        let mut matched = Vec::new();
        for (idx, node) in observation.nodes.iter().enumerate() {
            if node.data.role == "AXLink"
                && node.data.url.as_deref().is_some_and(|url| {
                    crate::navigation::url_matches_project_for_ports(url, ports, pid_str)
                })
            {
                if let Some(btn_idx) = project_header_button_for_link(observation, idx, ports) {
                    saw_project_header = true;
                    let expanded_ok = if collapsed_fallback {
                        observation.nodes[btn_idx].data.expanded == Some(false)
                    } else {
                        observation.nodes[btn_idx].data.expanded != Some(false)
                    };
                    if expanded_ok && !matched.contains(&btn_idx) {
                        matched.push(btn_idx);
                    }
                }
            }
        }
        if matched.len() == 1 {
            return Some(matched[0]);
        }
        if saw_project_header || matched.len() > 1 {
            return None;
        }
    }
    let basename = std::path::Path::new(workspace_path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let matches: Vec<_> = observation
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| {
            let expanded_ok = if collapsed_fallback {
                node.data.expanded == Some(false)
            } else {
                node.data.expanded != Some(false)
            };
            (node.data.role == "AXButton"
                && node.data.enabled
                && node.data.pressable
                && expanded_ok
                && !is_utility_sidebar_button_label(&node.data.label)
                && node.data.label.trim() == basename)
                .then_some(idx)
        })
        .collect();
    if matches.len() == 1 {
        return Some(matches[0]);
    }
    let sidebar_matches: Vec<_> = matches
        .into_iter()
        .filter(|&idx| {
            let Some(parent) = observation.nodes[idx].parent else {
                return false;
            };
            let end = subtree_end(&observation.nodes, parent);
            observation.nodes[(idx + 1)..end]
                .iter()
                .take_while(|next| next.data.role != "AXButton")
                .any(|next| {
                    next.parent == Some(parent)
                        && next.data.role == "AXLink"
                        && (crate::antigravity_ax_labels::contains_new_conversation(
                            &next.data.label,
                        ) || next.data.url.as_deref().is_some_and(|u| {
                            crate::navigation::app_document_path_for_ports(u, ports)
                                .is_some_and(|p| p.contains("project="))
                        }))
                })
        })
        .collect();
    (sidebar_matches.len() == 1).then(|| sidebar_matches[0])
}

fn is_section_or_project_header_button(
    observation: &WindowObservation,
    ports: crate::navigation::AntigravityUiPorts,
    idx: usize,
) -> bool {
    let node = &observation.nodes[idx];
    if node.data.role != "AXButton" {
        return false;
    }
    let trimmed = node.data.label.trim();
    if crate::antigravity_ax_labels::is_sidebar_section_header(trimmed) {
        return true;
    }
    if is_utility_sidebar_button_label(trimmed) {
        return false;
    }
    if node.data.expanded.is_some() {
        return true;
    }
    let upper = (idx + 5).min(observation.nodes.len());
    observation.nodes[(idx + 1)..upper].iter().any(|next| {
        matches!(next.data.role.as_str(), "AXLink" | "AXButton")
            && (crate::antigravity_ax_labels::contains_new_conversation(&next.data.label)
                || next.data.url.as_deref().is_some_and(|u| {
                    crate::navigation::app_document_path_for_ports(u, ports)
                        .is_some_and(|p| p.contains("project="))
                }))
    })
}

pub(super) fn find_project_see_all_button(
    observation: &WindowObservation,
    ports: crate::navigation::AntigravityUiPorts,
    workspace_path: &str,
    project_id: Option<&str>,
) -> Option<usize> {
    if let Some(proj_btn_idx) =
        locate_target_project_header(observation, ports, workspace_path, project_id, false)
    {
        if observation.nodes[proj_btn_idx].data.expanded == Some(false) {
            return None;
        }
        for idx in (proj_btn_idx + 1)..observation.nodes.len() {
            if is_section_or_project_header_button(observation, ports, idx) {
                break;
            }
            let node = &observation.nodes[idx];
            if node.data.role == "AXButton"
                && node.data.enabled
                && node.data.pressable
                && crate::antigravity_ax_labels::is_see_all(&node.data.label)
            {
                return Some(idx);
            }
        }
        return None;
    }
    let any_project_headers = (0..observation.nodes.len()).any(|idx| {
        let trimmed = observation.nodes[idx].data.label.trim();
        !crate::antigravity_ax_labels::is_sidebar_section_header(trimmed)
            && is_section_or_project_header_button(observation, ports, idx)
    });
    if any_project_headers {
        return None;
    }
    let matches: Vec<_> = observation
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(idx, node)| {
            (node.data.role == "AXButton"
                && node.data.enabled
                && node.data.pressable
                && crate::antigravity_ax_labels::is_see_all(&node.data.label))
            .then_some(idx)
        })
        .collect();
    (matches.len() == 1).then(|| matches[0])
}

pub(super) fn verify_sidebar_link_with(
    window: &Owned,
    link: &Owned,
    ports: crate::navigation::AntigravityUiPorts,
    conversation: &str,
    deadline: Instant,
    mut read: impl FnMut(&Owned, &[&str], Instant) -> Result<Vec<Option<Owned>>, String>,
) -> Result<(), String> {
    let deadline = deadline.min(Instant::now() + Duration::from_millis(400));
    let mut attrs = read(
        link,
        &["AXWindow", "AXRole", "AXEnabled", "AXURL"],
        deadline,
    )?
    .into_iter();
    let attached = attrs
        .next()
        .flatten()
        .ok_or_else(|| blocked("session_sidebar_link_window_missing"))?;
    if unsafe { CFEqual(attached.0, window.0) } == 0 {
        return Err(blocked("session_sidebar_link_window_changed"));
    }
    if text_attribute(attrs.next().flatten())?.as_deref() != Some("AXLink") {
        return Err(blocked("session_sidebar_link_changed"));
    }
    if bool_attribute(attrs.next().flatten())? == Some(false) {
        return Err(blocked("session_sidebar_link_disabled"));
    }
    let live_url = attrs
        .next()
        .flatten()
        .map(lenient_url_attribute)
        .transpose()?;
    if live_url
        .as_deref()
        .and_then(|url| crate::navigation::conversation_id_from_url_for_ports(url, ports))
        != Some(conversation)
    {
        return Err(blocked("session_sidebar_link_url_changed"));
    }
    Ok(())
}

fn verify_sidebar_button_with(
    window: &Owned,
    button: &Owned,
    expected_label: &str,
    expected_expanded: Option<bool>,
    deadline: Instant,
    mut read: impl FnMut(&Owned, &[&str], Instant) -> Result<Vec<Option<Owned>>, String>,
) -> Result<(), String> {
    let deadline = deadline.min(Instant::now() + Duration::from_millis(400));
    let mut attrs = read(
        button,
        &[
            "AXWindow",
            "AXRole",
            "AXEnabled",
            "AXDescription",
            "AXTitle",
            "AXExpanded",
        ],
        deadline,
    )?
    .into_iter();
    let attached = attrs
        .next()
        .flatten()
        .ok_or_else(|| blocked("session_sidebar_button_window_missing"))?;
    if unsafe { CFEqual(attached.0, window.0) } == 0 {
        return Err(blocked("session_sidebar_button_window_changed"));
    }
    if text_attribute(attrs.next().flatten())?.as_deref() != Some("AXButton") {
        return Err(blocked("session_sidebar_button_changed"));
    }
    if bool_attribute(attrs.next().flatten())? == Some(false) {
        return Err(blocked("session_sidebar_button_disabled"));
    }
    let desc = lenient_text_attribute(attrs.next().flatten())?;
    let title = lenient_text_attribute(attrs.next().flatten())?;
    let label = desc
        .filter(|s| !s.trim().is_empty())
        .or(title)
        .unwrap_or_default();
    if label.trim() != expected_label.trim() {
        return Err(blocked("session_sidebar_button_label_changed"));
    }
    let expanded = bool_attribute(attrs.next().flatten())?;
    if expected_expanded.is_some_and(|exp| expanded != Some(exp)) {
        return Err(blocked("session_sidebar_button_state_changed"));
    }
    Ok(())
}

pub(super) trait SidebarSelectionBackend {
    fn observe_until(&mut self, deadline: Instant) -> Result<WindowObservation, String>;
    fn verify_and_press_link(
        &mut self,
        observation: &WindowObservation,
        link_idx: usize,
        ports: crate::navigation::AntigravityUiPorts,
        conversation: &str,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String>;
    fn verify_and_press_button(
        &mut self,
        observation: &WindowObservation,
        button_idx: usize,
        expected_expanded: Option<bool>,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String>;
    fn wait_for_reobservation(&mut self, deadline: Instant) -> bool {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(25)));
        Instant::now() < deadline
    }
}

fn poll_for_sidebar_link(
    backend: &mut impl SidebarSelectionBackend,
    ports: crate::navigation::AntigravityUiPorts,
    conversation: &str,
    deadline: Instant,
    is_current: &dyn Fn() -> bool,
    latest: &mut WindowObservation,
) -> Result<Option<usize>, String> {
    loop {
        if !is_current() {
            return Err(blocked("session_navigation_retired"));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        match backend.observe_until(deadline) {
            Ok(obs) => {
                *latest = obs;
                if let Some(link_idx) = find_sidebar_conversation_link(latest, ports, conversation)
                {
                    return Ok(Some(link_idx));
                }
            }
            Err(error) if error == "blocked:ax_snapshot_timeout" && Instant::now() >= deadline => {
                return Ok(None);
            }
            Err(error) => return Err(unconfirmed(error)),
        }
        if !is_current() {
            return Err(blocked("session_navigation_retired"));
        }
        if !backend.wait_for_reobservation(deadline) {
            return Ok(None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn drive_sidebar_selection(
    backend: &mut impl SidebarSelectionBackend,
    target: &crate::navigation::SessionNavigationWindow,
    ports: crate::navigation::AntigravityUiPorts,
    workspace_path: &str,
    project_id: Option<&str>,
    conversation: &str,
    validate_lease: &mut dyn FnMut() -> Result<(), String>,
    is_current: &dyn Fn() -> bool,
    before_already_selected: impl FnOnce(
        &mut dyn FnMut() -> Result<(), String>,
        &dyn Fn() -> bool,
    ) -> Result<(), String>,
) -> Result<(), String> {
    if crate::navigation::selected_conversation_for_ports(target, ports).as_deref()
        == Ok(conversation)
    {
        return before_already_selected(validate_lease, is_current);
    }
    validate_lease()?;
    let mut observation = backend.observe_until(Instant::now() + Duration::from_secs(2))?;
    if let Some(link_idx) = find_sidebar_conversation_link(&observation, ports, conversation) {
        return backend.verify_and_press_link(
            &observation,
            link_idx,
            ports,
            conversation,
            validate_lease,
            is_current,
        );
    }

    if let Some(toggle_idx) = find_collapsed_toggle_sidebar_button(&observation) {
        let expected_expanded = observation.nodes[toggle_idx].data.expanded;
        backend.verify_and_press_button(
            &observation,
            toggle_idx,
            expected_expanded,
            validate_lease,
            is_current,
        )?;
        if let Some(link_idx) = poll_for_sidebar_link(
            backend,
            ports,
            conversation,
            Instant::now() + Duration::from_millis(400),
            is_current,
            &mut observation,
        )? {
            return backend.verify_and_press_link(
                &observation,
                link_idx,
                ports,
                conversation,
                validate_lease,
                is_current,
            );
        }
    }

    if let Some(proj_btn_idx) =
        locate_target_project_header(&observation, ports, workspace_path, project_id, true)
    {
        if observation.nodes[proj_btn_idx].data.expanded == Some(false) {
            backend.verify_and_press_button(
                &observation,
                proj_btn_idx,
                Some(false),
                validate_lease,
                is_current,
            )?;
            if let Some(link_idx) = poll_for_sidebar_link(
                backend,
                ports,
                conversation,
                Instant::now() + Duration::from_millis(500),
                is_current,
                &mut observation,
            )? {
                return backend.verify_and_press_link(
                    &observation,
                    link_idx,
                    ports,
                    conversation,
                    validate_lease,
                    is_current,
                );
            }
        }
    }

    if let Some(see_all_idx) =
        find_project_see_all_button(&observation, ports, workspace_path, project_id)
    {
        backend.verify_and_press_button(
            &observation,
            see_all_idx,
            None,
            validate_lease,
            is_current,
        )?;
        if let Some(link_idx) = poll_for_sidebar_link(
            backend,
            ports,
            conversation,
            Instant::now() + Duration::from_millis(500),
            is_current,
            &mut observation,
        )? {
            return backend.verify_and_press_link(
                &observation,
                link_idx,
                ports,
                conversation,
                validate_lease,
                is_current,
            );
        }
    }

    Err("unconfirmed:session_sidebar_link_unavailable".into())
}

#[derive(Debug, Default)]
pub struct NativeSessionNavigation {
    window: Option<CapturedWindow>,
    ports: crate::navigation::AntigravityUiPorts,
    workspace_path: String,
    project_id: Option<String>,
}

impl NativeSessionNavigation {
    pub fn new(port: u16, workspace_path: impl Into<String>, project_id: Option<&str>) -> Self {
        Self::new_for_ports(
            crate::navigation::AntigravityUiPorts::single(port),
            workspace_path,
            project_id,
        )
    }

    pub fn new_for_ports(
        ports: crate::navigation::AntigravityUiPorts,
        workspace_path: impl Into<String>,
        project_id: Option<&str>,
    ) -> Self {
        Self {
            window: None,
            ports,
            workspace_path: workspace_path.into(),
            project_id: project_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        }
    }

    pub(super) fn observe_until(
        &self,
        pid: i32,
        deadline: Instant,
    ) -> Result<WindowObservation, String> {
        self.observe_purpose_until(pid, ObservationPurpose::Sessions, deadline)
    }

    fn observe_purpose_until(
        &self,
        pid: i32,
        purpose: ObservationPurpose,
        deadline: Instant,
    ) -> Result<WindowObservation, String> {
        let window = self
            .window
            .as_ref()
            .ok_or_else(|| blocked("session_window_missing"))?;
        if window.pid != pid {
            return Err(blocked("session_process_changed"));
        }
        window.validate(None)?;
        let observation = observe_window_until(window.element.clone(), purpose, deadline)?;
        window.validate(None)?;
        Ok(observation)
    }

    fn inspect(&self, pid: i32) -> Result<crate::navigation::SessionNavigationWindow, String> {
        use crate::navigation::SessionNavigationWindow;
        let observation = self.observe_purpose_until(
            pid,
            ObservationPurpose::SessionDocuments,
            Instant::now() + Duration::from_secs(2),
        )?;
        Ok(SessionNavigationWindow {
            pid,
            window: 1,
            selected_urls: selected_web_area_urls(&observation),
        })
    }

    fn before_mutation(&self, is_current: &dyn Fn() -> bool) -> Result<(), String> {
        self.window
            .as_ref()
            .ok_or_else(|| blocked("session_window_missing"))?
            .validate(None)?;
        if !is_current() {
            return Err(blocked("session_navigation_retired"));
        }
        Ok(())
    }
}

struct LiveSidebarBackend<'a> {
    nav: &'a NativeSessionNavigation,
    pid: i32,
}

impl SidebarSelectionBackend for LiveSidebarBackend<'_> {
    fn observe_until(&mut self, deadline: Instant) -> Result<WindowObservation, String> {
        self.nav.observe_until(self.pid, deadline)
    }

    fn verify_and_press_link(
        &mut self,
        observation: &WindowObservation,
        link_idx: usize,
        ports: crate::navigation::AntigravityUiPorts,
        conversation: &str,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let window = self
            .nav
            .window
            .as_ref()
            .ok_or_else(|| blocked("session_window_missing"))?
            .element
            .clone();
        let link = observation.nodes[link_idx].element.clone();
        validate_lease()?;
        verify_sidebar_link_with(
            &window,
            &link,
            ports,
            conversation,
            Instant::now() + Duration::from_millis(400),
            |element, names, deadline| element.attributes(names, deadline),
        )?;
        self.nav.before_mutation(is_current)?;
        link.action("AXPress")
    }

    fn verify_and_press_button(
        &mut self,
        observation: &WindowObservation,
        button_idx: usize,
        expected_expanded: Option<bool>,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let window = self
            .nav
            .window
            .as_ref()
            .ok_or_else(|| blocked("session_window_missing"))?
            .element
            .clone();
        let node = &observation.nodes[button_idx];
        let button = node.element.clone();
        validate_lease()?;
        verify_sidebar_button_with(
            &window,
            &button,
            &node.data.label,
            expected_expanded,
            Instant::now() + Duration::from_millis(400),
            |element, names, deadline| element.attributes(names, deadline),
        )?;
        self.nav.before_mutation(is_current)?;
        button.action("AXPress")
    }
}

impl crate::navigation::SessionNavigationProvider for NativeSessionNavigation {
    fn capture(&mut self, pid: i32) -> Result<crate::navigation::SessionNavigationWindow, String> {
        let window = CapturedWindow::capture(ManagedAdapter::Antigravity.bundle_id(), true)?;
        if window.pid != pid {
            return Err(blocked("session_process_changed"));
        }
        self.window = Some(window);
        self.inspect(pid)
    }
    fn read(
        &mut self,
        target: &crate::navigation::SessionNavigationWindow,
    ) -> Result<crate::navigation::SessionNavigationWindow, String> {
        self.inspect(target.pid)
    }
    fn select_conversation(
        &mut self,
        target: &crate::navigation::SessionNavigationWindow,
        conversation: &str,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut backend = LiveSidebarBackend {
            nav: self,
            pid: target.pid,
        };
        drive_sidebar_selection(
            &mut backend,
            target,
            self.ports,
            &self.workspace_path,
            self.project_id.as_deref(),
            conversation,
            validate_lease,
            is_current,
            |validate_lease, is_current| {
                validate_lease()?;
                self.before_mutation(is_current)
            },
        )
    }
}
pub fn observe_antigravity_sidebar_conversations(
    pid: i32,
    port: u16,
) -> Result<Vec<crate::navigation::SidebarConversationObservation>, String> {
    observe_antigravity_sidebar_conversations_for_ports(
        pid,
        crate::navigation::AntigravityUiPorts::single(port),
    )
}

pub fn observe_antigravity_sidebar_conversations_for_ports(
    pid: i32,
    ports: crate::navigation::AntigravityUiPorts,
) -> Result<Vec<crate::navigation::SidebarConversationObservation>, String> {
    let mut nav = NativeSessionNavigation::new_for_ports(ports, "", None);
    use crate::navigation::SessionNavigationProvider;
    nav.capture(pid)?;
    let observation = nav.observe_until(pid, Instant::now() + Duration::from_secs(2))?;
    Ok(observe_sidebar_conversations(&observation, ports))
}
