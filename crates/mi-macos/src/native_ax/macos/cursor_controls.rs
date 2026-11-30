use super::*;
use crate::antigravity_ax_labels::{is_dictation_stop, is_send_message};
use mi_model::host_router::CURSOR_BUNDLE_ID;

const AGENTS_WEB_AREA: &str = "Cursor Agents";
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
        let window = CapturedWindow::capture_matching(CURSOR_BUNDLE_ID, true, |window| {
            agents_web_area(window).map(|area| area.is_some())
        })?;
        Self::read(window)
    }

    fn read(window: CapturedWindow) -> Result<Self, String> {
        window.validate(None)?;
        let root = agents_web_area(&window.element)?
            .ok_or_else(|| blocked("cursor_agents_window_missing"))?;
        let tree = observe_tree(
            root.clone(),
            Instant::now() + Duration::from_secs(1),
            |element| {
                if !same(element, &root)
                    && element.string_attr("AXRole")?.as_deref() == Some("AXWebArea")
                {
                    return Ok(None);
                }
                let deadline = Instant::now() + Duration::from_millis(180);
                read_observed_node(
                    ObservationPurpose::Controls,
                    |names| element.attributes(names, deadline),
                    |name| element.settable(name),
                    || element.actions(),
                )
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

    fn focused_key_target(&self) -> Result<(), String> {
        self.window.validate(None)?;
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
        Ok(())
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
        self.focused_key_target()?;
        let current = Self::read(self.window.clone())?;
        if !current.overlay(model) {
            return Err(blocked("cursor_overlay_not_open"));
        }
        let focused = current.window.application.attr("AXFocusedWindow")?;
        if !focused
            .as_ref()
            .is_some_and(|node| same(node, &current.window.element))
        {
            return Err(blocked("cursor_window_focus_unconfirmed"));
        }
        current.post_shortcut(key, &[], admitted)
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
        loop {
            if let Ok(current) = Self::read(self.window.clone()) {
                if predicate(&current) {
                    return Ok(current);
                }
            }
            if Instant::now() >= deadline {
                return Err(format!("unconfirmed:{reason}"));
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn sidebar_rows(&self) -> Vec<(usize, &ObservedNode)> {
        let transcript_boundary = self
            .selected_tab
            .as_ref()
            .ok()
            .copied()
            .flatten()
            .unwrap_or(self.tree.nodes.len());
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
        let fresh = Self::read(self.window.clone())?;
        let rows = fresh.sidebar_rows();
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
        if fresh.selected_title()? == Some(label) {
            return Ok(());
        }
        let _ = target.element.action("AXScrollToVisible");
        fresh.press(target, admitted)?;
        fresh.wait_for("cursor_session_readback", |snapshot| {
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

    fn new_in_project(&self, admitted: &dyn Fn() -> bool) -> Result<(), String> {
        let rows = self.sidebar_rows();
        let (row, _) = rows[self.selected_row(&rows)?];
        let section = self
            .enclosing_list(row)
            .ok_or_else(|| blocked("cursor_project_unavailable"))?;
        let group = self.tree.nodes[section].parent;
        let button = self.tree.nodes[..section]
            .iter()
            .rev()
            .filter(|node| node.parent == group)
            .take_while(|node| node.data.role != "AXList")
            .find(|node| node.data.role == "AXButton" && node.data.label == "New Agent")
            .ok_or_else(|| blocked("cursor_project_unavailable"))?;
        let previous = self.composer()?.element.clone();
        self.press(button, admitted)?;
        self.wait_for("cursor_new_agent_readback", |snapshot| {
            snapshot
                .composer()
                .is_ok_and(|input| input.data.focused && !same(&input.element, &previous))
        })?;
        Ok(())
    }

    fn apps_panel_open(&self) -> Result<bool, String> {
        let mut panels = self.tree.nodes.iter().filter(|node| {
            matches!(
                node.data.role.as_str(),
                "AXGroup" | "AXTabGroup" | "AXToolbar"
            ) && node_name(node).is_some_and(|name| matches!(name.as_str(), "Apps" | "应用"))
        });
        let is_open = panels.next().is_some();
        if panels.next().is_some() {
            return Err(blocked("cursor_apps_panel_ambiguous"));
        }
        Ok(is_open)
    }

    fn browser_visible(&self) -> bool {
        self.tree.nodes.iter().any(|node| {
            matches!(node.data.role.as_str(), "AXComboBox" | "AXTextField")
                && matches!(
                    node.data.label.as_str(),
                    "Search or enter URL" | "Search history or enter a URL" | "搜索或输入网址"
                )
        })
    }

    fn overlay(&self, model: bool) -> bool {
        self.tree.nodes.iter().any(|node| {
            let label = node.data.label.as_str();
            if model {
                (matches!(node.data.role.as_str(), "AXTextField" | "AXComboBox")
                    && matches!(label, "Add or search model" | "Search models" | "搜索模型"))
                    || (matches!(node.data.role.as_str(), "AXDialog" | "AXMenu" | "AXList")
                        && node_name(node).as_deref().is_some_and(|name| {
                            matches!(
                                name,
                                "Select Model" | "Model selection" | "Models" | "选择模型"
                            )
                        }))
            } else {
                matches!(node.data.role.as_str(), "AXTextField" | "AXComboBox")
                    && node.data.focused
                    && matches!(
                        label,
                        "Search"
                            | "Search anything"
                            | "Search agents"
                            | "Search chats, files, and actions..."
                            | "搜索"
                            | "搜索会话"
                    )
            }
        })
    }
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
    node.element
        .string_attr("AXDescription")
        .ok()
        .flatten()
        .filter(|name| !name.is_empty())
        .or_else(|| node.element.string_attr("AXTitle").ok().flatten())
}

fn agents_web_area(window: &Owned) -> Result<Option<Owned>, String> {
    find_agents_web_area(window, |element| {
        let role = element.string_attr("AXRole")?.unwrap_or_default();
        let label = if role == "AXWebArea" {
            let title = element.string_attr("AXTitle")?;
            if title.as_deref() == Some(AGENTS_WEB_AREA) {
                title.unwrap_or_default()
            } else {
                element.string_attr("AXDescription")?.unwrap_or_default()
            }
        } else {
            String::new()
        };
        let children = element
            .attr("AXChildren")?
            .map(|children| children.array())
            .transpose()?
            .unwrap_or_default();
        Ok(NodeData {
            role,
            label,
            children,
            ..NodeData::default()
        })
    })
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
        let current = CursorWindow::read(window.clone()).map_err(unconfirmed)?;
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
        self.stop_dictation()?;
        let target = CursorWindow::read(target.window)?;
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
            "browser" => {
                if !target.browser_visible() {
                    target.press(target.button(&["Browser", "浏览器"])?, admitted)?;
                    target.wait_for("cursor_browser_readback", CursorWindow::browser_visible)?;
                }
                Ok(())
            }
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
                let desired = command == "open-side-panel";
                if target.apps_panel_open()? != desired {
                    target.key(0x0b, &["command".into(), "option".into()], admitted)?;
                    target.wait_for("cursor_apps_panel_readback", |snapshot| {
                        snapshot.apps_panel_open() == Ok(desired)
                    })?;
                }
                Ok(())
            }
            "search" => {
                target.press(target.button(&["Search", "搜索"])?, admitted)?;
                target.wait_for("cursor_search_readback", |snapshot| snapshot.overlay(false))?;
                Ok(())
            }
            "model" | "model-picker-open" | "model-picker-prev" | "model-picker-next" => {
                let active = if target.overlay(true) {
                    target
                } else {
                    target.key(0x2c, &["command".into()], admitted)?;
                    target.wait_for("cursor_model_picker_readback", |snapshot| {
                        snapshot.overlay(true)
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
                if !target.overlay(command.starts_with("model")) {
                    return Err(blocked("cursor_overlay_not_open"));
                }
                let key = match command {
                    "search-prev" => 0x7e,
                    "search-next" => 0x7d,
                    "model-picker-cancel" => 0x35,
                    _ => 0x24,
                };
                target.key_in_overlay(key, command.starts_with("model"), admitted)?;
                Ok(())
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
}
