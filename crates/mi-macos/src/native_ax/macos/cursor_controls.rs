use super::*;
use crate::antigravity_ax_labels::{is_dictation_stop, is_send_message};
use mi_model::host_router::CURSOR_BUNDLE_ID;

const AGENTS_WEB_AREA: &str = "Cursor Agents";
const SHOW_APPS: &[&str] = &["Show Apps", "显示应用"];
const HIDE_APPS: &[&str] = &["Hide Apps", "隐藏应用"];
const BROWSER: &[&str] = &["Browser", "浏览器"];
const NEW_AGENT: &[&str] = &["New Agent", "新建 Agent"];
const MODEL_SEARCH: &[&str] = &["Search models", "Add or search model", "搜索模型"];
const PTT_BUSY: &[&str] = &[
    "Starting voice input…",
    "Processing voice input…",
    "正在启动语音输入…",
    "正在处理语音输入…",
];
fn is_start_voice(label: &str) -> bool {
    matches!(label, "Start voice input" | "开始语音输入")
}

fn is_submit(label: &str) -> bool {
    is_send_message(label) || matches!(label, "Queue message" | "将消息加入队列")
}

fn is_generation_stop(label: &str) -> bool {
    matches!(label, "Stop generation" | "停止生成")
}

#[derive(Default)]
pub(crate) struct CursorControls {
    dictation: Option<CursorComposer>,
    pending_submission: Option<CursorComposer>,
}

struct CursorComposer {
    window: CapturedWindow,
    input: Owned,
    session_tab: Option<Owned>,
    session_title: Option<String>,
}

impl CursorComposer {
    fn capture(current: &CursorWindow, input: &Owned) -> Result<Self, String> {
        let selected = current.selected_tab()?;
        Ok(Self {
            window: current.window.clone(),
            input: input.clone(),
            session_tab: selected.map(|tab| tab.element.clone()),
            session_title: selected.map(|tab| tab.data.label.clone()),
        })
    }

    fn matches(&self, current: &CursorWindow, input: &Owned) -> bool {
        same(&self.window.element, &current.window.element)
            && same(&self.input, input)
            && match (&self.session_tab, current.selected_tab()) {
                (Some(prior), Ok(Some(tab))) => {
                    same(prior, &tab.element)
                        && self.session_title.as_deref() == Some(tab.data.label.as_str())
                }
                (None, Ok(None)) => true,
                _ => false,
            }
    }

    fn control<'a>(
        &self,
        current: &'a CursorWindow,
        label: impl Fn(&str) -> bool,
    ) -> Result<&'a ObservedNode, String> {
        if !self.matches(current, &self.input) {
            return Err(blocked("cursor_composer_changed"));
        }
        current.composer_button(&self.input, label)
    }
}

struct CursorWindow {
    window: CapturedWindow,
    tree: WindowObservation,
    selected_tab: Result<Option<usize>, String>,
}

impl CursorWindow {
    fn capture() -> Result<Self, String> {
        let mut matched_roots: Vec<(Owned, Owned)> = Vec::new();
        let window = CapturedWindow::capture_matching(CURSOR_BUNDLE_ID, true, |window| {
            if let Some(area) = agents_web_area(window)? {
                matched_roots.push((window.clone(), area));
                Ok(true)
            } else {
                Ok(false)
            }
        })?;
        match select_matched_root(matched_roots, &window.element) {
            Some(root) => Self::read_with_root(window, root),
            None => Self::read(window),
        }
    }

    fn read(window: CapturedWindow) -> Result<Self, String> {
        window.validate(None)?;
        let root = agents_web_area(&window.element)?
            .ok_or_else(|| blocked("cursor_agents_window_missing"))?;
        Self::read_with_root(window, root)
    }

    fn read_with_root(window: CapturedWindow, root: Owned) -> Result<Self, String> {
        let tree = observe_tree(
            root.clone(),
            Instant::now() + Duration::from_secs(1),
            |element| {
                let deadline = Instant::now() + Duration::from_millis(180);
                let mut observed = read_observed_node(
                    ObservationPurpose::Controls,
                    |names| element.attributes(names, deadline),
                    |name| element.settable(name),
                    || element.actions(),
                )?;
                if !same(element, &root)
                    && observed
                        .as_ref()
                        .is_some_and(|data| data.role == "AXWebArea")
                {
                    return Ok(None);
                }
                if let Some(data) = observed.as_mut() {
                    if data.label.is_empty()
                        && matches!(data.role.as_str(), "AXTextField" | "AXComboBox")
                    {
                        for raw in
                            element.attributes(&["AXPlaceholderValue", "AXValue"], deadline)?
                        {
                            if let Some(label) = text_attribute(raw)? {
                                if MODEL_SEARCH.contains(&label.as_str()) {
                                    data.label = label;
                                    break;
                                }
                            }
                        }
                    }
                }
                Ok(observed)
            },
        )?;
        let selected_tab = selected_chat_tab(
            &tree.nodes,
            |element| element.string_attr("AXDescription"),
            |element| element.bool_attr("AXValue"),
        );
        Ok(Self {
            window,
            tree,
            selected_tab,
        })
    }

    fn button(&self, labels: &[&str]) -> Result<&ObservedNode, String> {
        let mut matches = self.tree.nodes.iter().filter(|node| {
            node.data.enabled && node.data.pressable && labels.contains(&node.data.label.as_str())
        });
        let node = matches
            .next()
            .ok_or_else(|| blocked("cursor_control_unavailable"))?;
        if matches.next().is_some() {
            return Err(blocked("cursor_control_ambiguous"));
        }
        Ok(node)
    }

    fn composer_button(
        &self,
        composer: &Owned,
        matches_label: impl Fn(&str) -> bool,
    ) -> Result<&ObservedNode, String> {
        let scope = self.composer_scope(composer)?;
        self.scoped_control(scope, |data| {
            data.enabled && data.pressable && matches_label(&data.label)
        })?
        .ok_or_else(|| blocked("cursor_control_unavailable"))
    }

    fn composer_scope(&self, composer: &Owned) -> Result<usize, String> {
        let nodes = &self.tree.nodes;
        let inputs: Vec<_> = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                node.data.role == "AXTextArea" && node.data.enabled && node.data.editable
            })
            .map(|(index, _)| index)
            .collect();
        let index = inputs
            .iter()
            .copied()
            .find(|&index| same(&nodes[index].element, composer))
            .ok_or_else(|| blocked("cursor_composer_changed"))?;
        exclusive_composer_scope(index, &inputs, |index| nodes[index].parent)
            .ok_or_else(|| blocked("cursor_composer_control_scope_unavailable"))
    }

    fn scoped_control(
        &self,
        scope: usize,
        matches: impl Fn(&NodeData) -> bool,
    ) -> Result<Option<&ObservedNode>, String> {
        let nodes = &self.tree.nodes;
        let mut results = nodes.iter().enumerate().filter(|&(index, node)| {
            matches(&node.data)
                && ancestors(index, |index| nodes[index].parent).any(|index| index == scope)
        });
        let found = results.next().map(|(_, node)| node);
        if results.next().is_some() {
            return Err(blocked("cursor_control_ambiguous"));
        }
        Ok(found)
    }

    fn is_transcribing(&self) -> bool {
        self.tree.nodes.iter().any(|node| {
            PTT_BUSY.contains(&node.data.label.as_str()) || is_dictation_stop(&node.data.label)
        })
    }

    fn submit_observed(&self, previous: &Self, composer: &CursorComposer) -> bool {
        if !self
            .composer()
            .is_ok_and(|input| composer.matches(self, &input.element))
        {
            return false;
        }
        let (Ok(scope), Ok(previous_scope)) = (
            self.composer_scope(&composer.input),
            previous.composer_scope(&composer.input),
        ) else {
            return false;
        };
        if !same(
            &self.tree.nodes[scope].element,
            &previous.tree.nodes[previous_scope].element,
        ) {
            return false;
        }
        let generation_stop =
            |data: &NodeData| data.enabled && data.pressable && is_generation_stop(&data.label);
        let (Ok(stop), Ok(previous_stop), Ok(send)) = (
            self.scoped_control(scope, generation_stop),
            previous.scoped_control(previous_scope, generation_stop),
            self.scoped_control(scope, |data| {
                (data.role == "AXButton" || data.pressable) && is_submit(&data.label)
            }),
        ) else {
            return false;
        };
        (stop.is_some() && previous_stop.is_none()) || send.is_none_or(|node| !node.data.enabled)
    }

    fn composer(&self) -> Result<&ObservedNode, String> {
        let inputs: Vec<_> = self
            .tree
            .nodes
            .iter()
            .filter(|n| n.data.role == "AXTextArea" && n.data.enabled && n.data.editable)
            .collect();
        if let [input] = inputs.as_slice() {
            return Ok(input);
        }
        let focused: Vec<_> = inputs.into_iter().filter(|n| n.data.focused).collect();
        match focused.as_slice() {
            [input] => Ok(input),
            _ => Err(blocked("cursor_composer_unavailable")),
        }
    }

    fn press(&self, node: &ObservedNode, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        check_admitted(admitted)?;
        self.window.validate(None)?;
        if node.element.pid() != Some(self.window.pid)
            || node.element.bool_attr("AXEnabled")? == Some(false)
            || !node
                .element
                .actions()?
                .iter()
                .any(|action| action == "AXPress")
        {
            return Err(blocked("cursor_control_changed"));
        }
        check_admitted(admitted)?;
        node.element.action("AXPress")
    }

    fn focused_key_target(&self) -> Result<bool, String> {
        self.window.validate(None)?;
        let mut attrs = self
            .window
            .application
            .attributes(
                &["AXFrontmost", "AXFocusedWindow"],
                Instant::now() + Duration::from_millis(200),
            )?
            .into_iter();
        let frontmost = bool_attribute(attrs.next().flatten())? == Some(true);
        let focused = attrs.next().flatten();
        if frontmost
            && focused
                .as_ref()
                .is_some_and(|node| same(node, &self.window.element))
        {
            return Ok(false);
        }
        self.window
            .application
            .set("AXFrontmost", unsafe { kCFBooleanTrue })?;
        self.window.element.action("AXRaise")?;
        let focused = self.window.application.attr("AXFocusedWindow")?;
        if !focused
            .as_ref()
            .is_some_and(|node| same(node, &self.window.element))
        {
            return Err(blocked("cursor_window_focus_unconfirmed"));
        }
        Ok(true)
    }

    fn key(
        &self,
        key: u16,
        modifiers: &[String],
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        check_admitted(admitted)?;
        self.focused_key_target()?;
        self.post_shortcut(key, modifiers, admitted)
    }

    fn key_in_overlay(
        &self,
        key: u16,
        model: bool,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        check_admitted(admitted)?;
        let raised = self.focused_key_target()?;
        let refreshed;
        let current = if raised {
            refreshed = Self::read(self.window.clone())?;
            &refreshed
        } else {
            self
        };
        if !model {
            current.overlay_field(false)?;
        }
        let scope = current.overlay_results(model)?;
        let mut focus_attrs = current
            .window
            .application
            .attributes(
                &["AXFocusedWindow", "AXFocusedUIElement"],
                Instant::now() + Duration::from_millis(200),
            )?
            .into_iter();
        let focused_window = focus_attrs.next().flatten();
        if !focused_window
            .as_ref()
            .is_some_and(|node| same(node, &current.window.element))
        {
            return Err(blocked("cursor_window_focus_unconfirmed"));
        }
        let focused = focus_attrs.next().flatten();
        let mut options = current.overlay_options(scope);
        let first = options.next();
        let last = options.last().or(first);
        let selected = current.overlay_selection(scope, model, focused.as_ref());
        if model
            && selected.is_none()
            && !focused.as_ref().is_some_and(|focus| {
                current
                    .overlay_field(true)
                    .is_ok_and(|field| same(focus, &field.element))
            })
        {
            return Err(blocked("cursor_overlay_focus_unconfirmed"));
        }
        if key == 0x24 {
            current.press(
                selected.ok_or_else(|| blocked("cursor_overlay_selection_unavailable"))?,
                admitted,
            )?;
        } else {
            current.post_shortcut(key, &[], admitted)?;
        }
        match key {
            0x24 | 0x35 => {
                current.wait_for("cursor_overlay_close_readback", |snapshot| {
                    !snapshot.overlay_visible(model) && snapshot.composer().is_ok()
                })?;
            }
            0x7e | 0x7d => {
                let edge = if key == 0x7e { first } else { last };
                let starts_at_edge = selected
                    .zip(edge)
                    .is_some_and(|(selected, edge)| same(&selected.element, &edge.element));
                current.wait_for("cursor_overlay_step_readback", |snapshot| {
                    let Ok(scope) = snapshot.overlay_results(model) else {
                        return false;
                    };
                    let focused = snapshot
                        .window
                        .application
                        .attr("AXFocusedUIElement")
                        .ok()
                        .flatten();
                    snapshot
                        .overlay_selection(scope, model, focused.as_ref())
                        .is_some_and(|next| {
                            starts_at_edge
                                || selected.is_none_or(|old| !same(&old.element, &next.element))
                        })
                })?;
            }
            _ => {}
        }
        Ok(())
    }

    fn post_shortcut(
        &self,
        key: u16,
        modifiers: &[String],
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let down = key_event(key, modifiers, true)?;
        let up = key_event(key, modifiers, false)?;
        check_admitted(admitted)?;
        post_key(self.window.pid, &down);
        post_key(self.window.pid, &up);
        Ok(())
    }

    fn with_sidebar(self, admitted: &dyn Fn() -> bool) -> Result<Self, String> {
        const SHOW: &[&str] = &["Show Sidebar", "显示侧栏"];
        const HIDE: &[&str] = &["Hide Sidebar", "隐藏侧栏"];
        if self.button(HIDE).is_ok() {
            return Ok(self);
        }
        self.press(self.button(SHOW)?, admitted)?;
        self.wait_for("cursor_sidebar_readback", |snapshot| {
            snapshot.button(HIDE).is_ok()
        })
    }

    fn wait_for(
        &self,
        reason: &str,
        mut predicate: impl FnMut(&Self) -> bool,
    ) -> Result<Self, String> {
        let deadline = Instant::now() + Duration::from_millis(1400);
        let mut backoff_ms = 2u64;
        loop {
            if let Ok(current) = Self::read(self.window.clone()) {
                if predicate(&current) {
                    return Ok(current);
                }
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!("unconfirmed:{reason}"));
            }
            let remaining = deadline.saturating_duration_since(now);
            std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
            backoff_ms = next_poll_backoff_ms(backoff_ms);
        }
    }

    fn sidebar_rows(&self) -> Vec<(usize, &ObservedNode)> {
        let Ok(selected) = self.selected_tab else {
            return Vec::new();
        };
        let apps = self.tree.nodes.iter().position(|node| {
            is_button(node, "AXButton", SHOW_APPS) || is_button(node, "AXButton", HIDE_APPS)
        });
        let Some(transcript_boundary) = selected.into_iter().chain(apps).min() else {
            return Vec::new();
        };
        self.tree
            .nodes
            .iter()
            .take(transcript_boundary)
            .enumerate()
            .filter(|(index, node)| {
                node.data.role == "AXCheckBox"
                    && node.data.enabled
                    && node.data.pressable
                    && !node.data.label.is_empty()
                    && self.enclosing_list(*index).is_some()
            })
            .collect()
    }

    fn enclosing_list(&self, index: usize) -> Option<usize> {
        let nodes = &self.tree.nodes;
        ancestors(index, |index| nodes[index].parent)
            .skip(1)
            .find(|&ancestor| nodes[ancestor].data.role == "AXList")
    }

    fn archive_button(&self, row: usize) -> Result<&ObservedNode, String> {
        let list = self
            .enclosing_list(row)
            .ok_or_else(|| blocked("cursor_archive_unavailable"))?;
        let nodes = &self.tree.nodes;
        let mut buttons = nodes
            .iter()
            .enumerate()
            .skip(row + 1)
            .take_while(|(index, node)| {
                node.data.role != "AXCheckBox"
                    && ancestors(*index, |index| nodes[index].parent)
                        .skip(1)
                        .any(|ancestor| ancestor == list)
            })
            .filter(|(index, node)| {
                node.data.enabled
                    && node.data.pressable
                    && node.data.label == "Archive"
                    && self.enclosing_list(*index) == Some(list)
            });
        let (_, button) = buttons
            .next()
            .ok_or_else(|| blocked("cursor_archive_unavailable"))?;
        if buttons.next().is_some() {
            return Err(blocked("cursor_archive_unavailable"));
        }
        Ok(button)
    }

    fn selected_tab(&self) -> Result<Option<&ObservedNode>, String> {
        Ok(self
            .selected_tab
            .clone()?
            .map(|index| &self.tree.nodes[index]))
    }

    fn selected_title(&self) -> Result<Option<&str>, String> {
        Ok(self.selected_tab()?.map(|tab| tab.data.label.as_str()))
    }

    fn selected_row(&self, rows: &[(usize, &ObservedNode)]) -> Result<usize, String> {
        let title = self
            .selected_title()?
            .ok_or_else(|| blocked("cursor_active_session_unavailable"))?;
        let mut matches = rows
            .iter()
            .enumerate()
            .filter(|(_, (_, row))| row.data.label == title);
        let (index, _) = matches
            .next()
            .ok_or_else(|| blocked("cursor_active_session_unavailable"))?;
        if matches.next().is_some() {
            return Err(blocked("cursor_session_ambiguous"));
        }
        Ok(index)
    }

    fn select_row(&self, row: &ObservedNode, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        let label = row.data.label.as_str();
        let rows = self.sidebar_rows();
        if rows
            .iter()
            .filter(|(_, candidate)| candidate.data.label == label)
            .count()
            != 1
        {
            return Err(blocked("cursor_session_ambiguous"));
        }
        let (_, target) = rows
            .into_iter()
            .find(|(_, candidate)| {
                same(&row.element, &candidate.element) && candidate.data.label == label
            })
            .ok_or_else(|| blocked("cursor_session_changed"))?;
        if self.selected_title()? == Some(label) {
            return Ok(());
        }
        let _ = target.element.action("AXScrollToVisible");
        self.press(target, admitted)?;
        self.wait_for("cursor_session_readback", |snapshot| {
            snapshot.selected_title() == Ok(Some(label))
        })?;
        Ok(())
    }

    fn archive(&self, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        let rows = self.sidebar_rows();
        let selected = self.selected_row(&rows)?;
        let (row_index, row) = rows[selected];
        let button = self.archive_button(row_index)?;
        let next = adjacent_after_archive(&rows, selected).map(|(_, node)| node.element.clone());
        check_admitted(admitted)?;
        if !confirm_archive()? {
            return Err(blocked("cursor_archive_cancelled"));
        }
        check_admitted(admitted)?;

        let current = Self::read(self.window.clone())?;
        let current_rows = current.sidebar_rows();
        let (new_index, new_row) = current_rows[current.selected_row(&current_rows)?];
        if !same(&row.element, &new_row.element) || new_row.data.label != row.data.label {
            return Err(blocked("cursor_session_changed"));
        }
        let current_button = current.archive_button(new_index)?;
        if !same(&button.element, &current_button.element) {
            return Err(blocked("cursor_control_changed"));
        }
        current.press(current_button, admitted)?;
        let refreshed = current.wait_for("cursor_archive_readback", |snapshot| {
            snapshot
                .sidebar_rows()
                .iter()
                .all(|(_, item)| !same(&item.element, &new_row.element))
        })?;
        if let Some(next) = next {
            if let Some((_, item)) = refreshed
                .sidebar_rows()
                .into_iter()
                .find(|(_, item)| same(&item.element, &next))
            {
                refreshed.select_row(item, admitted).map_err(unconfirmed)?;
            }
        }
        Ok(())
    }

    fn project_new_agent(&self, row: usize) -> Result<&ObservedNode, String> {
        let section = self
            .enclosing_list(row)
            .ok_or_else(|| blocked("cursor_project_unavailable"))?;
        let nodes = &self.tree.nodes;
        for scope in ancestors(section, |index| nodes[index].parent).skip(1) {
            let mut buttons = nodes[scope + 1..section]
                .iter()
                .rev()
                .take_while(|node| node.data.role != "AXList")
                .filter(|node| is_button(node, "AXButton", NEW_AGENT));
            if let Some(button) = buttons.next() {
                return if buttons.next().is_none() {
                    Ok(button)
                } else {
                    Err(blocked("cursor_project_ambiguous"))
                };
            }
        }
        Err(blocked("cursor_project_unavailable"))
    }

    fn new_in_project(&self, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        let rows = self.sidebar_rows();
        let (row, _) = rows[self.selected_row(&rows)?];
        let previous = self.composer()?.element.clone();
        self.press(self.project_new_agent(row)?, admitted)?;
        self.wait_for("cursor_new_agent_readback", |snapshot| {
            snapshot.selected_title() == Ok(None)
                && snapshot
                    .composer()
                    .is_ok_and(|input| !same(&input.element, &previous))
        })?;
        Ok(())
    }

    fn apps_toggle(&self) -> Result<(bool, &ObservedNode), String> {
        let mut toggles = self.tree.nodes.iter().filter_map(|node| {
            if is_button(node, "AXButton", SHOW_APPS) {
                Some((false, node))
            } else if is_button(node, "AXButton", HIDE_APPS) {
                Some((true, node))
            } else {
                None
            }
        });
        let toggle = toggles
            .next()
            .ok_or_else(|| blocked("cursor_apps_toggle_unavailable"))?;
        if toggles.next().is_some() {
            return Err(blocked("cursor_apps_panel_ambiguous"));
        }
        Ok(toggle)
    }

    fn set_apps_panel(&self, desired: bool, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        let (open, toggle) = self.apps_toggle()?;
        if open != desired {
            self.press(toggle, admitted)?;
            self.wait_for("cursor_apps_panel_readback", |snapshot| {
                snapshot
                    .apps_toggle()
                    .is_ok_and(|(open, _)| open == desired)
            })?;
        }
        Ok(())
    }

    fn apps_tab_group(&self) -> Result<usize, String> {
        self.named_scope(&["AXTabGroup"], &["Apps", "应用"])
    }

    fn browser_visible(&self) -> bool {
        let Ok(apps) = self.apps_tab_group() else {
            return false;
        };
        self.scoped_control(apps, |data| {
            data.role == "AXRadioButton" && BROWSER.contains(&data.label.as_str())
        })
        .is_ok_and(|tab| tab.is_some_and(|tab| tab.element.bool_attr("AXValue") == Ok(Some(true))))
            && self.tree.nodes.iter().any(|node| {
                matches!(node.data.role.as_str(), "AXComboBox" | "AXTextField")
                    && matches!(
                        node.data.label.as_str(),
                        "Search or enter URL" | "Search history or enter a URL" | "搜索或输入网址"
                    )
            })
    }

    fn open_browser(&self, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        if self.browser_visible() {
            return Ok(());
        }
        let nodes = &self.tree.nodes;
        if let Ok(apps) = self.apps_tab_group() {
            if let Some(tab) = self.scoped_control(apps, |data| {
                data.role == "AXRadioButton"
                    && data.pressable
                    && BROWSER.contains(&data.label.as_str())
            })? {
                self.press(tab, admitted)?;
                self.wait_for("cursor_browser_readback", Self::browser_visible)?;
                return Ok(());
            }
        }
        let chooser = self.button(&["Collapse", "折叠"])?;
        let anchor = nodes
            .iter()
            .position(|node| same(&node.element, &chooser.element))
            .ok_or_else(|| blocked("cursor_apps_chooser_unavailable"))?;
        let button = ancestors(anchor, |index| nodes[index].parent)
            .skip(1)
            .find_map(|scope| {
                nodes[anchor + 1..]
                    .iter()
                    .enumerate()
                    .take_while(|(offset, _)| {
                        ancestors(anchor + 1 + offset, |index| nodes[index].parent)
                            .any(|index| index == scope)
                    })
                    .find(|(_, node)| is_button(node, "AXButton", BROWSER))
                    .map(|(_, node)| node)
            })
            .ok_or_else(|| blocked("cursor_browser_unavailable"))?;
        self.press(button, admitted)?;
        self.wait_for("cursor_browser_readback", Self::browser_visible)?;
        Ok(())
    }

    fn named_scopes<'a>(
        &'a self,
        roles: &'a [&str],
        labels: &'a [&str],
    ) -> impl Iterator<Item = usize> + 'a {
        self.tree
            .nodes
            .iter()
            .enumerate()
            .filter_map(move |(index, node)| {
                (roles.contains(&node.data.role.as_str())
                    && node_name(node).is_some_and(|name| labels.contains(&name.as_str())))
                .then_some(index)
            })
    }

    fn named_scope(&self, roles: &[&str], labels: &[&str]) -> Result<usize, String> {
        let mut scopes = self.named_scopes(roles, labels);
        let index = scopes
            .next()
            .ok_or_else(|| blocked("cursor_scope_unavailable"))?;
        if scopes.next().is_some() {
            return Err(blocked("cursor_scope_ambiguous"));
        }
        Ok(index)
    }

    fn overlay_results(&self, model: bool) -> Result<usize, String> {
        if model {
            self.named_scope(&["AXList", "AXMenu"], &["Model selection", "选择模型"])
        } else {
            self.named_scope(&["AXList"], &["Results", "结果"])
        }
    }

    fn overlay_options(&self, scope: usize) -> impl Iterator<Item = &ObservedNode> {
        let nodes = &self.tree.nodes;
        nodes.iter().enumerate().filter_map(move |(index, node)| {
            (node.data.role == "AXMenuItem"
                && node.data.enabled
                && node.data.pressable
                && ancestors(index, |index| nodes[index].parent).any(|index| index == scope))
            .then_some(node)
        })
    }

    fn overlay_selection(
        &self,
        scope: usize,
        model: bool,
        focused: Option<&Owned>,
    ) -> Option<&ObservedNode> {
        let mut selected = self.overlay_options(scope).filter(|node| {
            if model {
                focused.is_some_and(|focus| same(focus, &node.element))
            } else {
                node.element.bool_attr("AXSelected") == Ok(Some(true))
            }
        });
        let option = selected.next()?;
        selected.next().is_none().then_some(option)
    }

    fn overlay_fields(&self, model: bool) -> impl Iterator<Item = &ObservedNode> {
        self.tree.nodes.iter().filter(move |node| {
            node.data.enabled
                && (if model {
                    matches!(node.data.role.as_str(), "AXTextField" | "AXComboBox")
                        && MODEL_SEARCH.contains(&node.data.label.as_str())
                } else {
                    node.data.role == "AXComboBox"
                })
        })
    }

    fn overlay_visible(&self, model: bool) -> bool {
        if model {
            self.overlay_fields(true).next().is_some()
                || self
                    .named_scopes(&["AXList", "AXMenu"], &["Model selection", "选择模型"])
                    .next()
                    .is_some()
        } else {
            self.named_scopes(&["AXTabGroup"], &["Filter results", "筛选结果"])
                .next()
                .is_some()
        }
    }

    fn overlay_field(&self, model: bool) -> Result<&ObservedNode, String> {
        self.overlay_results(model)?;
        if !model {
            self.named_scope(&["AXTabGroup"], &["Filter results", "筛选结果"])?;
            if self
                .tree
                .nodes
                .iter()
                .any(|node| node.data.role == "AXTextArea" && node.data.editable)
            {
                return Err(blocked("cursor_search_not_modal"));
            }
        }
        let mut fields = self.overlay_fields(model);
        let field = fields
            .next()
            .ok_or_else(|| blocked("cursor_overlay_not_open"))?;
        if fields.next().is_some() {
            return Err(blocked("cursor_overlay_ambiguous"));
        }
        Ok(field)
    }
}

fn is_button(node: &ObservedNode, role: &str, labels: &[&str]) -> bool {
    node.data.role == role
        && node.data.enabled
        && node.data.pressable
        && labels.contains(&node.data.label.as_str())
}

fn ancestors(index: usize, parent: impl Fn(usize) -> Option<usize>) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(index), move |&index| parent(index))
}

fn exclusive_composer_scope(
    input: usize,
    inputs: &[usize],
    parent: impl Fn(usize) -> Option<usize>,
) -> Option<usize> {
    ancestors(input, &parent)
        .skip(1)
        .take_while(|&scope| {
            inputs.iter().all(|&other| {
                input == other || !ancestors(other, &parent).any(|index| index == scope)
            })
        })
        .last()
}

fn node_name(node: &ObservedNode) -> Option<String> {
    let mut attrs = node
        .element
        .attributes(
            &["AXDescription", "AXTitle"],
            Instant::now() + Duration::from_millis(100),
        )
        .ok()?
        .into_iter();
    let desc = text_attribute(attrs.next().flatten()).ok().flatten();
    let title = text_attribute(attrs.next().flatten()).ok().flatten();
    desc.filter(|name| !name.is_empty()).or(title)
}

fn agents_web_area(window: &Owned) -> Result<Option<Owned>, String> {
    find_agents_web_area(window, |element| {
        let mut attrs = element
            .attributes(
                &["AXRole", "AXTitle", "AXDescription", "AXChildren"],
                Instant::now() + Duration::from_millis(200),
            )?
            .into_iter();
        let role = text_attribute(attrs.next().flatten())?.unwrap_or_default();
        let title = text_attribute(attrs.next().flatten())?;
        let description = text_attribute(attrs.next().flatten())?;
        let raw_children = attrs.next().flatten();
        let label = if role == "AXWebArea" {
            if title.as_deref() == Some(AGENTS_WEB_AREA) {
                title.unwrap_or_default()
            } else {
                description.unwrap_or_default()
            }
        } else {
            String::new()
        };
        let children = if role == "AXWebArea" {
            Vec::new()
        } else {
            raw_children
                .map(|children| children.array())
                .transpose()?
                .unwrap_or_default()
        };
        Ok(NodeData {
            role,
            label,
            children,
            ..NodeData::default()
        })
    })
}

fn select_matched_root(matched_roots: Vec<(Owned, Owned)>, target_window: &Owned) -> Option<Owned> {
    matched_roots
        .into_iter()
        .find_map(|(win, root)| same(&win, target_window).then_some(root))
}

fn find_agents_web_area(
    window: &Owned,
    mut read: impl FnMut(&Owned) -> Result<NodeData, String>,
) -> Result<Option<Owned>, String> {
    let tree = observe_tree(
        window.clone(),
        Instant::now() + Duration::from_secs(1),
        |element| {
            let mut data = read(element)?;
            if data.role == "AXWebArea" {
                data.children.clear();
            }
            Ok(Some(data))
        },
    )?;
    let mut matches = tree.nodes.into_iter().filter_map(|node| {
        (node.data.role == "AXWebArea" && node.data.label == AGENTS_WEB_AREA)
            .then_some(node.element)
    });
    let root = matches.next();
    if matches.next().is_some() {
        return Err(blocked("cursor_agents_window_ambiguous"));
    }
    Ok(root)
}

fn selected_chat_tab(
    nodes: &[ObservedNode],
    description: impl Fn(&Owned) -> Result<Option<String>, String>,
    selected: impl Fn(&Owned) -> Result<Option<bool>, String>,
) -> Result<Option<usize>, String> {
    let mut chat_group = None;
    for (index, node) in nodes.iter().enumerate() {
        if node.data.role == "AXTabGroup"
            && matches!(
                description(&node.element)?.as_deref(),
                Some("Chats" | "聊天")
            )
            && chat_group.replace(index).is_some()
        {
            return Err(blocked("cursor_session_ambiguous"));
        }
    }
    let Some(chat_group) = chat_group else {
        return Ok(None);
    };
    let mut active = None;
    for (index, node) in nodes.iter().enumerate() {
        if node.parent != Some(chat_group) || node.data.role != "AXRadioButton" {
            continue;
        }
        let is_selected =
            selected(&node.element)?.ok_or_else(|| blocked("cursor_active_session_unavailable"))?;
        if is_selected && active.replace(index).is_some() {
            return Err(blocked("cursor_session_ambiguous"));
        }
    }
    active
        .map(Some)
        .ok_or_else(|| blocked("cursor_active_session_unavailable"))
}

fn adjacent_after_archive<T>(rows: &[T], selected: usize) -> Option<&T> {
    rows.get(selected + 1)
        .or_else(|| selected.checked_sub(1).and_then(|index| rows.get(index)))
}

fn same(left: &Owned, right: &Owned) -> bool {
    unsafe { CFEqual(left.0, right.0) != 0 }
}

fn check_admitted(admitted: &dyn Fn() -> bool) -> Result<(), String> {
    admitted()
        .then_some(())
        .ok_or_else(|| blocked("input_retired"))
}

fn key_event(key: u16, modifiers: &[String], down: bool) -> Result<Owned, String> {
    let event =
        unsafe { Owned::from_create(CGEventCreateKeyboardEvent(std::ptr::null_mut(), key, down)) }
            .ok_or_else(|| blocked("keyboard_event_unavailable"))?;
    unsafe {
        CGEventSetFlags(
            event.0.cast_mut(),
            crate::executor::modifiers_to_cg_flags(modifiers),
        )
    };
    Ok(event)
}

fn post_key(pid: i32, event: &Owned) {
    unsafe { CGEventPostToPid(pid, event.0.cast_mut()) };
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFUserNotificationDisplayAlert(
        timeout: f64,
        flags: usize,
        icon: Ref,
        sound: Ref,
        localization: Ref,
        header: Ref,
        message: Ref,
        default_button: Ref,
        alternate_button: Ref,
        other_button: Ref,
        response: *mut usize,
    ) -> i32;
}

fn confirm_archive() -> Result<bool, String> {
    let header = Owned::text("归档当前 Cursor 会话？")
        .ok_or_else(|| blocked("cursor_archive_unavailable"))?;
    let detail = Owned::text("Cursor 可能同时清理该会话的 Git worktree。")
        .ok_or_else(|| blocked("cursor_archive_unavailable"))?;
    let cancel = Owned::text("取消").ok_or_else(|| blocked("cursor_archive_unavailable"))?;
    let archive = Owned::text("归档").ok_or_else(|| blocked("cursor_archive_unavailable"))?;
    let null = std::ptr::null();
    let mut response = 0;
    let code = unsafe {
        CFUserNotificationDisplayAlert(
            15.0,
            1,
            null,
            null,
            null,
            header.0,
            detail.0,
            cancel.0,
            archive.0,
            null,
            &mut response,
        )
    };
    Ok(code == 0 && response & 3 == 1)
}

impl CursorControls {
    pub(crate) fn start_dictation(&mut self, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        if self.dictation.is_some() {
            return Err(blocked("dictation_cleanup_unconfirmed"));
        }
        let target = CursorWindow::capture()?;
        if target.is_transcribing() {
            return Err(blocked("dictation_finishing"));
        }
        let composer = target.composer()?.element.clone();
        let expected = CursorComposer::capture(&target, &composer)?;
        let start = expected.control(&target, is_start_voice)?;
        let press = target.press(start, admitted);
        if matches!(&press, Err(error) if !error.starts_with("unconfirmed:ax_action_")) {
            return press;
        }
        self.pending_submission = None;
        self.dictation = Some(expected);
        press?;
        let lease = self.dictation.as_ref().unwrap();
        target.wait_for("cursor_recording_readback", |snapshot| {
            lease.control(snapshot, is_dictation_stop).is_ok()
        })?;
        Ok(())
    }

    pub(crate) fn retains_dictation_target(&self) -> bool {
        self.dictation.is_some()
    }

    pub(crate) fn stop_dictation(&mut self) -> Result<(), String> {
        let Some(lease) = self.dictation.as_ref() else {
            return Ok(());
        };
        let window = &lease.window;
        if unsafe { libc::kill(window.pid, 0) } == -1
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        {
            self.pending_submission = self.dictation.take();
            return Ok(());
        }
        if crate::executor::find_pid_for_bundle_id(CURSOR_BUNDLE_ID) != Some(window.pid) {
            return Err("unconfirmed:cursor_dictation_process_identity".into());
        }
        let idle = |snapshot: &CursorWindow| {
            !snapshot.is_transcribing() && lease.control(snapshot, is_start_voice).is_ok()
        };
        let ready = |snapshot: &CursorWindow| {
            idle(snapshot) || lease.control(snapshot, is_dictation_stop).is_ok()
        };
        let current = match CursorWindow::read(window.clone()) {
            Ok(current) => current,
            Err(error) => {
                let windows = window
                    .application
                    .attr("AXWindows")
                    .and_then(|value| value.map(|value| value.array()).transpose());
                if windows.is_ok_and(|windows| {
                    windows.is_some_and(|windows| {
                        windows.iter().all(|other| !same(other, &window.element))
                    })
                }) {
                    self.pending_submission = self.dictation.take();
                    return Ok(());
                }
                return Err(unconfirmed(error));
            }
        };
        let current = if ready(&current) {
            current
        } else {
            current.wait_for("cursor_dictation_release_readback", ready)?
        };
        if !idle(&current) {
            let stop = lease
                .control(&current, is_dictation_stop)
                .map_err(unconfirmed)?;
            current.press(stop, &|| true).map_err(unconfirmed)?;
            current.wait_for("cursor_transcription_readback", idle)?;
        }
        self.pending_submission = self.dictation.take();
        Ok(())
    }

    fn submit(&mut self, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        let target = CursorWindow::capture()?;
        let composer = target.composer()?;
        let expected = CursorComposer::capture(&target, &composer.element)?;
        let lease = self.dictation.as_ref().or(self.pending_submission.as_ref());
        if lease.is_some_and(|prior| !prior.matches(&target, &composer.element)) {
            self.stop_dictation()?;
            self.pending_submission = None;
            return Err(blocked("cursor_composer_changed"));
        }
        let had_dictation = self.dictation.is_some();
        self.stop_dictation()?;
        let target = if had_dictation {
            CursorWindow::read(target.window)?
        } else {
            target
        };
        let composer = target.composer()?;
        if !expected.matches(&target, &composer.element)
            || self
                .pending_submission
                .as_ref()
                .is_some_and(|prior| !prior.matches(&target, &composer.element))
        {
            return Err(blocked("cursor_composer_changed"));
        }
        if target.is_transcribing() {
            return Err(blocked("dictation_finishing"));
        }
        let send = target.composer_button(&composer.element, is_submit)?;
        target.press(send, admitted)?;
        self.pending_submission = None;
        target.wait_for("cursor_submit_readback", |snapshot| {
            snapshot.submit_observed(&target, &expected)
        })?;
        Ok(())
    }

    pub(crate) fn execute(
        &mut self,
        command: &str,
        admitted: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        if command == "push-to-talk" {
            return self.start_dictation(admitted);
        }
        if command == "submit" {
            return self.submit(admitted);
        }
        if self.dictation.is_some() {
            return Err(blocked("cursor_dictation_active"));
        }

        let target = CursorWindow::capture()?;
        let target = if command.starts_with("sidebar-")
            || matches!(
                command,
                "archive-conversation" | "new-conversation-in-project"
            ) {
            target.with_sidebar(admitted)?
        } else {
            target
        };
        if let Some(index) = command.strip_prefix("sidebar-slot:") {
            let index: usize = index
                .parse()
                .map_err(|_| blocked("cursor_slot_unavailable"))?;
            let rows = target.sidebar_rows();
            let (_, row) = rows
                .get(index)
                .ok_or_else(|| blocked("cursor_slot_unavailable"))?;
            return target.select_row(row, admitted);
        }
        match command {
            "sidebar-scroll-up" | "sidebar-scroll-down" => {
                let rows = target.sidebar_rows();
                let selected = target.selected_row(&rows)?;
                let next = if command == "sidebar-scroll-up" {
                    selected.checked_sub(1)
                } else {
                    Some(selected + 1)
                };
                match next.and_then(|index| rows.get(index)) {
                    Some((_, row)) => target.select_row(row, admitted),
                    None => Ok(()),
                }
            }
            "archive-conversation" => target.archive(admitted),
            "new-conversation-in-project" => target.new_in_project(admitted),
            "browser" => target.open_browser(admitted),
            "side-question" => {
                let previous = target.composer()?.element.clone();
                target.press(target.button(&["Side Chat", "侧边聊天"])?, admitted)?;
                target.wait_for("cursor_side_chat_readback", |snapshot| {
                    snapshot.composer().is_ok_and(|composer| {
                        composer.data.focused && !same(&previous, &composer.element)
                    })
                })?;
                Ok(())
            }
            "open-side-panel" | "close-side-panel" => {
                target.set_apps_panel(command == "open-side-panel", admitted)
            }
            "search" => {
                target.press(target.button(&["Search", "搜索"])?, admitted)?;
                target.wait_for("cursor_search_readback", |snapshot| {
                    snapshot.overlay_field(false).is_ok()
                })?;
                Ok(())
            }
            "model" | "model-picker-open" | "model-picker-prev" | "model-picker-next" => {
                let active = if target.overlay_visible(true) {
                    target
                } else {
                    target.key(0x2c, &["command".into()], admitted)?;
                    target.wait_for("cursor_model_picker_readback", |snapshot| {
                        snapshot.overlay_field(true).is_ok()
                    })?
                };
                if matches!(command, "model-picker-prev" | "model-picker-next") {
                    active.key_in_overlay(
                        if command == "model-picker-prev" {
                            0x7e
                        } else {
                            0x7d
                        },
                        true,
                        admitted,
                    )?;
                }
                Ok(())
            }
            "model-picker-confirm"
            | "model-picker-cancel"
            | "search-prev"
            | "search-next"
            | "search-confirm" => {
                let model = command.starts_with("model");
                let key = match command {
                    "search-prev" => 0x7e,
                    "search-next" => 0x7d,
                    "model-picker-cancel" => 0x35,
                    _ => 0x24,
                };
                target.key_in_overlay(key, model, admitted)
            }
            _ => Err(blocked("cursor_command_unavailable")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observed(id: &str, role: &str, label: &str, parent: Option<usize>) -> ObservedNode {
        ObservedNode {
            element: Owned::text(id).unwrap(),
            parent,
            data: NodeData {
                role: role.into(),
                label: label.into(),
                enabled: true,
                editable: role == "AXTextArea",
                pressable: role == "AXButton",
                ..NodeData::default()
            },
        }
    }

    #[test]
    fn wrapped_sidebar_rows_keep_their_scoped_archive_buttons() {
        let window = CapturedWindow {
            bundle_id: CURSOR_BUNDLE_ID.into(),
            pid: 1,
            application: Owned::text("application").unwrap(),
            element: Owned::text("window").unwrap(),
            title: String::new(),
        };
        let mut nodes = vec![
            observed("root", "AXWebArea", AGENTS_WEB_AREA, None),
            observed("sidebar", "AXList", "", Some(0)),
            observed("first wrapper", "AXGroup", "", Some(1)),
            observed("first inner", "AXGroup", "", Some(2)),
            observed("first row", "AXCheckBox", "First", Some(3)),
            observed("first archive", "AXButton", "Archive", Some(2)),
            observed("second wrapper", "AXGroup", "", Some(1)),
            observed("second row", "AXCheckBox", "Second", Some(6)),
            observed("second archive", "AXButton", "Archive", Some(6)),
            observed("chat tabs", "AXTabGroup", "Chats", Some(0)),
            observed("selected tab", "AXRadioButton", "First", Some(9)),
            observed("transcript checklist", "AXList", "", Some(0)),
            observed("transcript task", "AXCheckBox", "Task", Some(11)),
        ];
        nodes[4].data.pressable = true;
        nodes[7].data.pressable = true;
        nodes[12].data.pressable = true;
        let snapshot = CursorWindow {
            window,
            tree: WindowObservation { nodes },
            selected_tab: Ok(Some(10)),
        };
        let rows = snapshot.sidebar_rows();
        assert_eq!(
            rows.iter()
                .map(|(_, row)| row.data.label.as_str())
                .collect::<Vec<_>>(),
            ["First", "Second"]
        );
        assert_eq!(snapshot.selected_row(&rows), Ok(0));
        for (row, button) in [(4, 5), (7, 8)] {
            assert!(same(
                &snapshot.archive_button(row).unwrap().element,
                &snapshot.tree.nodes[button].element,
            ));
        }
    }

    #[test]
    fn project_creation_and_picker_actions_stay_in_the_requested_ax_scope() {
        let window = CapturedWindow {
            bundle_id: CURSOR_BUNDLE_ID.into(),
            pid: 1,
            application: Owned::text("application").unwrap(),
            element: Owned::text("window").unwrap(),
            title: String::new(),
        };
        let mut nodes = vec![
            observed("root", "AXWebArea", AGENTS_WEB_AREA, None),
            observed("other header", "AXGroup", "", Some(0)),
            observed("other new", "AXButton", "New Agent", Some(1)),
            observed("other list", "AXList", "", Some(0)),
            observed("other chat", "AXCheckBox", "Other chat", Some(3)),
            observed("project header", "AXGroup", "", Some(0)),
            observed("project new", "AXButton", "New Agent", Some(5)),
            observed("project wrapper", "AXGroup", "", Some(0)),
            observed("project list", "AXList", "", Some(7)),
            observed("project chat", "AXCheckBox", "Project chat", Some(8)),
            observed("apps toggle", "AXButton", "Show Apps", Some(0)),
            observed("transcript", "AXList", "", Some(0)),
            observed("transcript task", "AXCheckBox", "Transcript task", Some(11)),
            observed("unrelated menu", "AXMenuItem", "Same label", Some(0)),
            observed("model list", "AXList", "Model selection", Some(0)),
            observed("model wrapper", "AXGroup", "", Some(14)),
            observed("model row", "AXMenuItem", "Same label", Some(15)),
        ];
        for index in [4, 9, 12, 13, 16] {
            nodes[index].data.pressable = true;
        }
        let snapshot = CursorWindow {
            window,
            tree: WindowObservation { nodes },
            selected_tab: Ok(None),
        };
        assert_eq!(
            snapshot
                .sidebar_rows()
                .iter()
                .map(|(index, _)| *index)
                .collect::<Vec<_>>(),
            [4, 9]
        );
        assert!(same(
            &snapshot.project_new_agent(9).unwrap().element,
            &snapshot.tree.nodes[6].element
        ));
        assert!(same(
            &snapshot
                .overlay_selection(14, true, Some(&snapshot.tree.nodes[16].element))
                .unwrap()
                .element,
            &snapshot.tree.nodes[16].element
        ));
        assert!(snapshot
            .overlay_selection(14, true, Some(&snapshot.tree.nodes[13].element))
            .is_none());
    }

    #[test]
    fn finds_the_agents_web_area_beneath_native_groups_without_entering_embedded_pages() {
        let mut window = observed("window", "AXWindow", AGENTS_WEB_AREA, None);
        let mut wrapper = observed("wrapper", "AXGroup", AGENTS_WEB_AREA, None);
        let mut content = observed("content", "AXGroup", "", None);
        let mut agents = observed("agents", "AXWebArea", AGENTS_WEB_AREA, None);
        let embedded = observed("embedded", "AXWebArea", AGENTS_WEB_AREA, None);
        window.data.children = vec![wrapper.element.clone()];
        wrapper.data.children = vec![content.element.clone()];
        content.data.children = vec![agents.element.clone()];
        agents.data.children = vec![embedded.element.clone()];
        let read = |element: &Owned| {
            [&window, &wrapper, &content, &agents]
                .into_iter()
                .find(|node| same(&node.element, element))
                .map(|node| node.data.clone())
                .ok_or_else(|| "embedded page was visited".into())
        };
        let found = find_agents_web_area(&window.element, read)
            .unwrap()
            .unwrap();
        assert!(same(&agents.element, &found));
    }

    #[test]
    fn submit_readback_requires_the_original_composer_and_unambiguous_controls() {
        let root = observed("root", "AXWebArea", "", None);
        let input = observed("input", "AXTextArea", "", Some(0));
        let send = observed("send", "AXButton", "Send message", Some(0));
        let stop = observed("stop", "AXButton", "Stop generation", Some(0));
        let window = CapturedWindow {
            bundle_id: CURSOR_BUNDLE_ID.into(),
            pid: 1,
            application: Owned::text("application").unwrap(),
            element: Owned::text("window").unwrap(),
            title: String::new(),
        };
        let snapshot = |nodes| CursorWindow {
            window: window.clone(),
            tree: WindowObservation { nodes },
            selected_tab: Ok(None),
        };
        let composer = CursorComposer {
            window: window.clone(),
            input: input.element.clone(),
            session_tab: None,
            session_title: None,
        };
        let previous = snapshot(vec![root.clone(), input.clone(), send.clone()]);
        assert!(previous.composer_button(&composer.input, is_submit).is_ok());
        assert!(snapshot(vec![root.clone(), input.clone(), stop.clone()])
            .submit_observed(&previous, &composer));
        assert!(snapshot(vec![root.clone(), input.clone()]).submit_observed(&previous, &composer));
        let mut disabled_send = send.clone();
        disabled_send.data.enabled = false;
        assert!(snapshot(vec![root.clone(), input.clone(), disabled_send])
            .submit_observed(&previous, &composer));
        assert!(!previous.submit_observed(&previous, &composer));
        let already_generating = snapshot(vec![
            root.clone(),
            input.clone(),
            send.clone(),
            stop.clone(),
        ]);
        assert!(!already_generating.submit_observed(&already_generating, &composer));
        assert!(!snapshot(vec![
            observed("other-root", "AXWebArea", "", None),
            input.clone(),
        ])
        .submit_observed(&previous, &composer));
        assert!(!snapshot(vec![
            root.clone(),
            observed("other-input", "AXTextArea", "", Some(0)),
            stop,
        ])
        .submit_observed(&previous, &composer));
        assert!(!snapshot(vec![
            root,
            input,
            send,
            observed("other-send", "AXButton", "Queue message", Some(0)),
        ])
        .submit_observed(&previous, &composer));
    }

    #[test]
    fn an_unreadable_chat_selection_never_matches_a_composer_without_tabs() {
        let group = observed("chats", "AXTabGroup", "", None);
        let tab_a = observed("tab-a", "AXRadioButton", "First", Some(0));
        let tab_b = observed("tab-b", "AXRadioButton", "Second", Some(0));
        let input = observed("input", "AXTextArea", "", None);
        let nodes = vec![group, tab_a, tab_b, input.clone()];
        let description = |_: &Owned| Ok(Some("Chats".into()));
        assert_eq!(
            selected_chat_tab(&nodes, description, |id| {
                Ok(Some(same(id, &nodes[1].element)))
            }),
            Ok(Some(1))
        );
        assert!(selected_chat_tab(&nodes, description, |_| Ok(Some(true))).is_err());
        assert!(selected_chat_tab(&nodes, description, |_| Ok(Some(false))).is_err());
        let window = CapturedWindow {
            bundle_id: CURSOR_BUNDLE_ID.into(),
            pid: 1,
            application: Owned::text("application").unwrap(),
            element: Owned::text("window").unwrap(),
            title: String::new(),
        };
        let selected_tab = selected_chat_tab(&nodes, description, |_| Ok(None));
        let unreadable = CursorWindow {
            window: window.clone(),
            tree: WindowObservation { nodes },
            selected_tab,
        };
        let without_tabs = CursorWindow {
            window,
            tree: WindowObservation {
                nodes: vec![input.clone()],
            },
            selected_tab: selected_chat_tab(&[], description, |_| Ok(None)),
        };
        let expected = CursorComposer::capture(&without_tabs, &input.element).unwrap();
        assert!(CursorComposer::capture(&unreadable, &input.element).is_err());
        assert!(!expected.matches(&unreadable, &input.element));
    }

    #[test]
    fn two_composers_require_distinct_button_containers() {
        let parents = [None, Some(0), Some(1), Some(1), Some(0), Some(4), Some(4)];
        assert_eq!(
            exclusive_composer_scope(2, &[2, 5], |i| parents[i]),
            Some(1)
        );
        assert_eq!(
            exclusive_composer_scope(5, &[2, 5], |i| parents[i]),
            Some(4)
        );
        let flat = [None, Some(0), Some(0), Some(0)];
        assert_eq!(exclusive_composer_scope(1, &[1, 2], |i| flat[i]), None);
        assert_eq!(exclusive_composer_scope(1, &[1], |i| flat[i]), Some(0));
    }

    #[test]
    fn archive_keeps_sidebar_order_with_previous_as_end_fallback() {
        assert_eq!(adjacent_after_archive(&[1, 2, 3], 1), Some(&3));
        assert_eq!(adjacent_after_archive(&[1, 2, 3], 2), Some(&2));
        assert_eq!(adjacent_after_archive(&[1], 0), None);
    }

    #[test]
    fn select_matched_root_returns_root_for_selected_window_not_last_scanned() {
        let win_a = Owned::text("cursor-window-a").unwrap();
        let win_b = Owned::text("cursor-window-b").unwrap();
        let root_a = Owned::text("agents-web-area-a").unwrap();
        let root_b = Owned::text("agents-web-area-b").unwrap();
        let matched = vec![
            (win_a.clone(), root_a.clone()),
            (win_b.clone(), root_b.clone()),
        ];
        let picked = select_matched_root(matched, &win_a).expect("must find win_a root");
        assert!(same(&picked, &root_a));
        assert!(!same(&picked, &root_b));
        let unmatched = Owned::text("cursor-window-c").unwrap();
        assert!(select_matched_root(vec![(win_a, root_a)], &unmatched).is_none());
    }
}
