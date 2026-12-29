use super::*;

#[derive(Clone, Debug, Default)]
pub(super) struct CodexAxNodeData {
    pub(super) role: String,
    pub(super) title: String,
    pub(super) description: String,
    pub(super) value: String,
    pub(super) aria_current: Option<String>,
    pub(super) url: Option<String>,
    pub(super) children: Vec<Owned>,
}

#[derive(Clone, Debug)]
pub(super) struct CodexObservedNode {
    pub(super) parent: Option<usize>,
    pub(super) role: String,
    pub(super) title: String,
    pub(super) description: String,
    pub(super) value: String,
    pub(super) aria_current: Option<String>,
    pub(super) url: Option<String>,
}

pub(super) fn read_codex_ax_node(
    mut attributes: impl FnMut(&[&str]) -> Result<Vec<Option<Owned>>, String>,
) -> Result<Option<CodexAxNodeData>, String> {
    let mut base = attributes(&["AXRole", "AXHidden", "AXChildren"])?.into_iter();
    let role =
        text_attribute(base.next().flatten())?.ok_or_else(|| blocked("ax_role_unavailable"))?;
    let hidden = bool_attribute(base.next().flatten())?.unwrap_or(false);
    let raw_children = base.next().flatten();
    if hidden {
        return Ok(None);
    }
    let children = if role == "AXStaticText" {
        Vec::new()
    } else {
        raw_children
            .map(|value| value.array())
            .transpose()?
            .unwrap_or_default()
    };
    let names: &[&str] = match role.as_str() {
        "AXToolbar" | "AXList" => &["AXDescription", "AXTitle"],
        "AXImage" => &["AXDescription", "AXTitle", "AXValue"],
        "AXButton" => &["AXDescription", "AXTitle", "AXARIACurrent"],
        "AXStaticText" | "AXHeading" | "AXLink" => &["AXValue", "AXTitle", "AXDescription"],
        "AXWebArea" => &["AXURL"],
        _ => &[],
    };
    let mut extra = if names.is_empty() {
        Vec::new()
    } else {
        attributes(names)?
    }
    .into_iter();
    let mut data = CodexAxNodeData {
        role: role.clone(),
        children,
        ..Default::default()
    };
    match role.as_str() {
        "AXToolbar" | "AXList" => {
            data.description =
                optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
            data.title = optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
        }
        "AXImage" => {
            data.description =
                optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
            data.title = optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
            data.value = optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
        }
        "AXButton" => {
            data.description =
                optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
            data.title = optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
            data.aria_current = optional_codex_text_attribute(extra.next().flatten());
        }
        "AXStaticText" | "AXHeading" | "AXLink" => {
            data.value = optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
            data.title = optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
            data.description =
                optional_codex_text_attribute(extra.next().flatten()).unwrap_or_default();
        }
        "AXWebArea" => {
            data.url = extra
                .next()
                .flatten()
                .and_then(|value| lenient_url_attribute(value).ok())
                .map(|url| url.trim().to_owned())
                .filter(|url| !url.is_empty());
        }
        _ => {}
    }
    Ok(Some(data))
}

pub(super) fn collect_codex_nodes(
    root: Owned,
    deadline: Instant,
    mut read_node: impl FnMut(&Owned) -> Result<Option<CodexAxNodeData>, String>,
) -> Result<Vec<CodexObservedNode>, String> {
    crate::perf::inc_codex_ax_crawls();
    loop {
        let mut nodes = Vec::new();
        let mut pending = vec![(root.clone(), None, 0usize)];
        let mut visited = 0usize;
        let mut retry_invalid = false;
        while let Some((element, parent, depth)) = pending.pop() {
            visited += 1;
            if visited > MAX_NODES || depth > MAX_DEPTH {
                return Err(blocked("ax_tree_limit"));
            }
            if Instant::now() >= deadline {
                return Err(blocked("ax_snapshot_timeout"));
            }
            let mut data = match read_node(&element) {
                Ok(Some(data)) => data,
                Ok(None) => continue,
                Err(error) if invalid_ax_observation(&error) => {
                    retry_invalid = true;
                    break;
                }
                Err(error) => return Err(error),
            };
            if Instant::now() >= deadline {
                return Err(blocked("ax_snapshot_timeout"));
            }
            if visited + pending.len() + data.children.len() > MAX_NODES {
                return Err(blocked("ax_tree_limit"));
            }
            let index = nodes.len();
            for child in std::mem::take(&mut data.children).into_iter().rev() {
                pending.push((child, Some(index), depth + 1));
            }
            nodes.push(CodexObservedNode {
                parent,
                role: data.role,
                title: data.title,
                description: data.description,
                value: data.value,
                aria_current: data.aria_current,
                url: data.url,
            });
        }
        if retry_invalid {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| blocked("ax_snapshot_timeout"))?;
            std::thread::sleep(remaining.min(Duration::from_millis(10)));
            continue;
        }
        return Ok(nodes);
    }
}

fn codex_subtree_end(nodes: &[CodexObservedNode], root: usize) -> usize {
    let mut index = root + 1;
    while index < nodes.len() && nodes[index].parent.is_some_and(|parent| parent >= root) {
        index += 1;
    }
    index
}

fn codex_node_text(node: &CodexObservedNode) -> Option<String> {
    [&node.value, &node.title, &node.description]
        .into_iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(str::to_owned)
}

fn is_codex_attention_badge(raw: &str) -> bool {
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if matches!(
        normalized.as_str(),
        "需要批准" | "等待批准" | "待审批" | "需要输入"
    ) {
        return true;
    }
    matches!(
        normalized.to_ascii_lowercase().as_str(),
        "needs approval" | "awaiting approval" | "needs input"
    )
}

fn is_signed_diff_count(token: &str) -> bool {
    token.starts_with(['+', '-'])
        && token.len() > 1
        && token[1..].bytes().all(|b| b.is_ascii_digit())
}

fn is_codex_sidebar_metadata_token(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.eq_ignore_ascii_case("now") || collapsed.eq_ignore_ascii_case("just now") {
        return true;
    }
    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if matches!(parts.as_slice(), [one] if is_signed_diff_count(one))
        || matches!(parts.as_slice(), [a, b] if is_signed_diff_count(a) && is_signed_diff_count(b))
    {
        return true;
    }
    let digit_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len > 0 {
        let unit = trimmed[digit_len..].trim_start().to_ascii_lowercase();
        if matches!(
            unit.as_str(),
            "s" | "ss"
                | "sec"
                | "secs"
                | "m"
                | "ms"
                | "min"
                | "mins"
                | "h"
                | "hs"
                | "hr"
                | "hrs"
                | "d"
                | "ds"
                | "w"
                | "ws"
                | "mo"
                | "mos"
                | "y"
                | "ys"
        ) {
            return true;
        }
    }
    false
}

struct CodexParsedWindow {
    pub(super) toolbar_project: Option<String>,
    pub(super) active_sidebar_texts: Vec<String>,
    pub(super) attention_sidebar_titles: Vec<String>,
    pub(super) main_pane_texts: Vec<String>,
    pub(super) web_area_urls: Vec<String>,
    saw_failed_to_resume: bool,
    saw_no_rollout: bool,
}

fn parse_codex_window_nodes(nodes: &[CodexObservedNode]) -> CodexParsedWindow {
    let mut in_toolbar = vec![false; nodes.len()];
    let mut in_web_area = vec![false; nodes.len()];
    let mut is_sidebar_list = vec![false; nodes.len()];
    let mut in_sidebar_list = vec![false; nodes.len()];
    let mut is_sidebar_row_button = vec![false; nodes.len()];
    let mut in_sidebar_button = vec![false; nodes.len()];
    let mut in_active_sidebar_button = vec![false; nodes.len()];

    for i in 0..nodes.len() {
        let parent_toolbar = nodes[i].parent.is_some_and(|p| in_toolbar[p]);
        let parent_web = nodes[i].parent.is_some_and(|p| in_web_area[p]);
        in_toolbar[i] = parent_toolbar
            || (nodes[i].role == "AXToolbar"
                && (nodes[i].description.trim() == "Chat toolbar"
                    || nodes[i].title.trim() == "Chat toolbar"));
        in_web_area[i] = parent_web || nodes[i].role == "AXWebArea";
    }

    for i in 0..nodes.len() {
        if in_web_area[i] && nodes[i].role == "AXList" {
            let end = codex_subtree_end(nodes, i);
            let has_list_marker = nodes[(i + 1)..end]
                .iter()
                .any(|child| child.role == "AXListMarker");
            if !has_list_marker {
                is_sidebar_list[i] = true;
            }
        }
    }

    for i in 0..nodes.len() {
        let parent_sidebar = nodes[i].parent.is_some_and(|p| in_sidebar_list[p]);
        in_sidebar_list[i] = parent_sidebar || is_sidebar_list[i];

        let parent_sidebar_btn = nodes[i].parent.is_some_and(|p| in_sidebar_button[p]);
        let row_btn = in_sidebar_list[i] && nodes[i].role == "AXButton" && !parent_sidebar_btn;
        is_sidebar_row_button[i] = row_btn;
        in_sidebar_button[i] = parent_sidebar_btn || row_btn;

        let parent_active_btn = nodes[i].parent.is_some_and(|p| in_active_sidebar_button[p]);
        let is_active_btn = in_sidebar_list[i]
            && nodes[i].role == "AXButton"
            && nodes[i]
                .aria_current
                .as_deref()
                .is_some_and(|v| v.trim() == "page");
        in_active_sidebar_button[i] = parent_active_btn || is_active_btn;
    }

    let mut attention_sidebar_titles = Vec::new();
    for (i, &is_row) in is_sidebar_row_button.iter().enumerate() {
        if !is_row {
            continue;
        }
        let end = codex_subtree_end(nodes, i);
        let mut row_texts = Vec::new();
        for node in &nodes[i..end] {
            if !matches!(
                node.role.as_str(),
                "AXStaticText" | "AXButton" | "AXHeading" | "AXLink"
            ) {
                continue;
            }
            for raw in [&node.value, &node.title, &node.description] {
                let trimmed = raw.trim();
                if !trimmed.is_empty() && !row_texts.iter().any(|t: &String| t == trimmed) {
                    row_texts.push(trimmed.to_owned());
                }
            }
        }
        if row_texts.iter().any(|t| is_codex_attention_badge(t)) {
            for text in row_texts {
                if !is_codex_attention_badge(&text)
                    && !is_codex_sidebar_metadata_token(&text)
                    && !attention_sidebar_titles.contains(&text)
                {
                    attention_sidebar_titles.push(text);
                }
            }
        }
    }

    let mut toolbar_project = None;
    let mut active_sidebar_texts = Vec::new();
    let mut main_pane_texts = Vec::new();
    let mut web_area_urls = Vec::new();
    let mut saw_failed_to_resume = false;
    let mut saw_no_rollout = false;

    for (i, node) in nodes.iter().enumerate() {
        if toolbar_project.is_none() && in_toolbar[i] && node.role == "AXImage" {
            for raw in [&node.description, &node.title, &node.value] {
                if let Some(proj) = raw.trim().strip_prefix("Project:") {
                    let proj = proj.trim();
                    if !proj.is_empty() {
                        toolbar_project = Some(proj.to_owned());
                        break;
                    }
                }
            }
        }

        if !in_web_area[i] {
            continue;
        }
        if node.role == "AXWebArea" {
            if let Some(url) = node.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if !web_area_urls.iter().any(|existing| existing == url) {
                    web_area_urls.push(url.to_owned());
                }
            }
        }
        let Some(text) = codex_node_text(node) else {
            continue;
        };
        if text.contains("Failed to resume chat") {
            saw_failed_to_resume = true;
        }
        if text
            .to_ascii_lowercase()
            .contains("no rollout found for thread id")
        {
            saw_no_rollout = true;
        }
        if in_active_sidebar_button[i] {
            if matches!(
                node.role.as_str(),
                "AXStaticText" | "AXButton" | "AXHeading" | "AXLink"
            ) && !active_sidebar_texts.contains(&text)
            {
                active_sidebar_texts.push(text);
            }
        } else if !in_sidebar_list[i]
            && matches!(node.role.as_str(), "AXStaticText" | "AXHeading" | "AXLink")
        {
            main_pane_texts.push(text);
        }
    }

    CodexParsedWindow {
        toolbar_project,
        active_sidebar_texts,
        attention_sidebar_titles,
        main_pane_texts,
        web_area_urls,
        saw_failed_to_resume,
        saw_no_rollout,
    }
}

pub(super) fn summarize_codex_window(
    window_title: String,
    nodes: &[CodexObservedNode],
) -> crate::codex_sessions::CodexWindowSnapshot {
    let parsed = parse_codex_window_nodes(nodes);
    let has_resume_error = parsed.saw_failed_to_resume
        && (window_title.trim() == "ChatGPT"
            || (parsed.saw_no_rollout && parsed.main_pane_texts.len() <= 6));

    crate::codex_sessions::CodexWindowSnapshot {
        window_title,
        toolbar_project: parsed.toolbar_project,
        active_sidebar_texts: parsed.active_sidebar_texts,
        main_pane_texts: parsed.main_pane_texts,
        web_area_urls: parsed.web_area_urls,
        has_resume_error,
    }
}

pub(super) fn summarize_codex_live_window_signals_multi(
    is_frontmost: bool,
    primary_nodes: &[CodexObservedNode],
    extra_windows: &[Vec<CodexObservedNode>],
) -> crate::codex_sessions::CodexLiveWindowSignals {
    let primary = parse_codex_window_nodes(primary_nodes);
    let mut attention_sidebar_titles = primary.attention_sidebar_titles.clone();
    let mut attention_windows = vec![(
        primary.toolbar_project.clone(),
        primary.attention_sidebar_titles,
    )];
    for nodes in extra_windows {
        let parsed = parse_codex_window_nodes(nodes);
        for title in &parsed.attention_sidebar_titles {
            if !attention_sidebar_titles.contains(title) {
                attention_sidebar_titles.push(title.clone());
            }
        }
        attention_windows.push((parsed.toolbar_project, parsed.attention_sidebar_titles));
    }
    crate::codex_sessions::CodexLiveWindowSignals {
        is_frontmost,
        toolbar_project: primary.toolbar_project,
        active_sidebar_texts: primary.active_sidebar_texts,
        attention_sidebar_titles,
        attention_windows,
    }
}

pub fn observe_codex_window_state() -> Result<crate::codex_sessions::CodexWindowSnapshot, String> {
    let window = CapturedWindow::capture(ManagedAdapter::Codex.bundle_id(), true)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let nodes = collect_codex_nodes(window.element.clone(), deadline, |element| {
        read_codex_ax_node(|names| element.attributes(names, deadline))
    })?;
    window.validate(None)?;
    Ok(summarize_codex_window(window.title, &nodes))
}

pub fn observe_codex_live_window_signals() -> Option<crate::codex_sessions::CodexLiveWindowSignals>
{
    if !accessibility_trusted() {
        return None;
    }
    let pid = crate::platform::find_pid_for_bundle_id(ManagedAdapter::Codex.bundle_id())?;
    if pid <= 0 {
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
    let is_frontmost = bool_attribute(attrs.next().flatten())
        .ok()?
        .unwrap_or(false);
    let focused = attrs.next().flatten();
    let windows = attrs.next().flatten()?.array().ok()?;
    let mut visible = Vec::new();
    for element in windows {
        if Instant::now() >= deadline {
            return None;
        }
        let Ok(win_attrs) = element.attributes(&["AXRole", "AXMinimized"], deadline) else {
            continue;
        };
        let mut win_attrs = win_attrs.into_iter();
        let Ok(Some(role)) = text_attribute(win_attrs.next().flatten()) else {
            continue;
        };
        let minimized = bool_attribute(win_attrs.next().flatten())
            .ok()
            .flatten()
            .unwrap_or(false);
        if role == "AXWindow" && !minimized {
            visible.push(element);
        }
    }
    if visible.is_empty() {
        return None;
    }
    let index = focused
        .as_ref()
        .and_then(|focused| {
            visible
                .iter()
                .position(|window| unsafe { CFEqual(window.0, focused.0) } != 0)
        })
        .unwrap_or(0);
    let primary_window = visible.remove(index);
    let primary_nodes = collect_codex_nodes(primary_window, deadline, |element| {
        read_codex_ax_node(|names| element.attributes(names, deadline))
    })
    .ok()?;
    let mut extra_windows = Vec::new();
    for window in visible {
        if Instant::now() >= deadline {
            break;
        }
        let Ok(nodes) = collect_codex_nodes(window, deadline, |element| {
            read_codex_ax_node(|names| element.attributes(names, deadline))
        }) else {
            break;
        };
        extra_windows.push(nodes);
    }
    Some(summarize_codex_live_window_signals_multi(
        is_frontmost,
        &primary_nodes,
        &extra_windows,
    ))
}
