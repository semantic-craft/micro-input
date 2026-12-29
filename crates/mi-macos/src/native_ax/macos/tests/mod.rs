use super::*;
use crate::session_navigation::{
    SessionNavigationWindow, SidebarConversationObservation, SidebarRowVisualState,
};

fn node(
    id: &str,
    role: &str,
    label: &str,
    parent: Option<usize>,
    url: Option<&str>,
    expanded: Option<bool>,
    pressable: bool,
) -> ObservedNode {
    ObservedNode {
        element: Owned::text(id).unwrap(),
        parent,
        data: NodeData {
            role: role.into(),
            label: label.into(),
            enabled: true,
            pressable,
            expanded,
            url: url.map(str::to_owned),
            ..Default::default()
        },
    }
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect {
        origin: Point { x, y },
        size: Size { width, height },
    }
}

fn ax_array(items: &[&str]) -> Option<Owned> {
    let owned: Vec<_> = items
        .iter()
        .map(|item| Owned::text(item).unwrap())
        .collect();
    let refs: Vec<_> = owned.iter().map(|item| item.0).collect();
    unsafe {
        Owned::from_create(CFArrayCreate(
            std::ptr::null(),
            refs.as_ptr(),
            refs.len() as isize,
            (&raw const kCFTypeArrayCallBacks).cast(),
        ))
    }
}

struct MockSidebarBackend {
    stages: Vec<WindowObservation>,
    current_stage: usize,
    pressed_buttons: Vec<(String, Option<bool>)>,
    pressed_links: Vec<String>,
}

impl MockSidebarBackend {
    fn new(stages: Vec<WindowObservation>) -> Self {
        Self {
            stages,
            current_stage: 0,
            pressed_buttons: Vec::new(),
            pressed_links: Vec::new(),
        }
    }
}

impl SidebarSelectionBackend for MockSidebarBackend {
    fn observe_until(&mut self, _: Instant) -> Result<WindowObservation, String> {
        self.stages
            .get(self.current_stage)
            .cloned()
            .ok_or_else(|| "blocked:ax_snapshot_timeout".into())
    }

    fn verify_and_press_link(
        &mut self,
        observation: &WindowObservation,
        link_idx: usize,
        ports: crate::session_navigation::AntigravityUiPorts,
        conversation: &str,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        validate_lease()?;
        let n = &observation.nodes[link_idx];
        assert_eq!(
            n.data.url.as_deref().and_then(|u| {
                crate::session_navigation::conversation_id_from_url_for_ports(u, ports)
            }),
            Some(conversation)
        );
        if !is_current() {
            return Err(blocked("session_navigation_retired"));
        }
        self.pressed_links
            .push(n.element.string().unwrap_or_default());
        Ok(())
    }

    fn verify_and_press_button(
        &mut self,
        observation: &WindowObservation,
        button_idx: usize,
        expected_expanded: Option<bool>,
        validate_lease: &mut dyn FnMut() -> Result<(), String>,
        is_current: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        validate_lease()?;
        let n = &observation.nodes[button_idx];
        if let Some(exp) = expected_expanded {
            assert_eq!(n.data.expanded, Some(exp));
        }
        if !is_current() {
            return Err(blocked("session_navigation_retired"));
        }
        self.pressed_buttons
            .push((n.element.string().unwrap_or_default(), expected_expanded));
        self.current_stage = self.current_stage.saturating_add(1);
        Ok(())
    }

    fn wait_for_reobservation(&mut self, _: Instant) -> bool {
        false
    }
}

mod activation;
mod codex;
mod composer;
mod conversations;
mod filtering;
mod observations;
mod pruning;
mod sidebar;
mod targets;
