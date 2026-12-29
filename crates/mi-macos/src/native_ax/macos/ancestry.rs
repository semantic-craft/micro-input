use super::*;

#[derive(Clone)]
pub(super) struct ControlNode<E> {
    pub(super) pid: Option<i32>,
    pub(super) role: Option<String>,
    pub(super) hidden: bool,
    pub(super) window: Option<E>,
    pub(super) children: Vec<E>,
}

pub(super) fn validate_control_membership<E>(
    path: &[E],
    scope: &E,
    window: &E,
    pid: i32,
    deadline: Instant,
    same: impl Fn(&E, &E) -> bool,
    mut read_node: impl FnMut(&E) -> Result<ControlNode<E>, String>,
) -> Result<(), String> {
    if path.first().is_none_or(|first| !same(first, scope)) {
        return Err(blocked("ax_control_scope_changed"));
    }
    if path.len() > MAX_DEPTH + 1 {
        return Err(blocked("ax_tree_limit"));
    }
    for (index, current) in path.iter().enumerate() {
        if Instant::now() >= deadline {
            return Err(blocked("ax_control_validation_timeout"));
        }
        if path[..index].iter().any(|old| same(old, current)) {
            return Err(blocked("ax_control_ancestry_cycle"));
        }
        let node = read_node(current)?;
        if Instant::now() >= deadline {
            return Err(blocked("ax_control_validation_timeout"));
        }
        if node.pid != Some(pid) {
            return Err(blocked("control_pid_mismatch"));
        }
        if node.role.is_none() {
            return Err(blocked("ax_role_unavailable"));
        }
        if node.hidden {
            return Err(blocked("ax_control_hidden"));
        }
        if node
            .window
            .as_ref()
            .is_some_and(|owner| !same(owner, window))
        {
            return Err(blocked("ax_control_window_changed"));
        }
        if path
            .get(index + 1)
            .is_some_and(|next| !node.children.iter().any(|child| same(child, next)))
        {
            return Err(blocked("ax_control_removed"));
        }
    }
    Ok(())
}

pub(super) struct FocusedAncestorNode<E> {
    pub(super) pid: Option<i32>,
    pub(super) role: Option<String>,
    pub(super) hidden: bool,
    pub(super) window: Option<E>,
    pub(super) parent: Option<E>,
    pub(super) web_area_url: Option<String>,
    pub(super) web_area_title: Option<String>,
}

pub(super) struct FocusedInputScope<'a, E> {
    pub(super) scope: &'a E,
    pub(super) window: &'a E,
    pub(super) pid: i32,
    pub(super) require_antigravity_hub_web_area: bool,
    pub(super) deadline: Instant,
}

#[cfg(test)]
pub(super) fn resolve_focused_input_path<E: Clone>(
    focused: E,
    ctx: &FocusedInputScope<'_, E>,
    same: impl Fn(&E, &E) -> bool,
    read_node: impl FnMut(&E) -> Result<FocusedAncestorNode<E>, String>,
) -> Result<Option<Vec<E>>, String> {
    Ok(resolve_focused_input_path_with_roles(focused, ctx, same, read_node)?.map(|(path, _)| path))
}

pub(super) fn resolve_focused_input_path_with_roles<E: Clone>(
    focused: E,
    ctx: &FocusedInputScope<'_, E>,
    same: impl Fn(&E, &E) -> bool,
    mut read_node: impl FnMut(&E) -> Result<FocusedAncestorNode<E>, String>,
) -> Result<Option<(Vec<E>, Vec<Option<String>>)>, String> {
    let mut chain: Vec<E> = Vec::new();
    let mut chain_roles: Vec<Option<String>> = Vec::new();
    let mut current = focused;
    let mut scope_pos = None;
    let mut reached_window = false;
    for _ in 0..=MAX_DEPTH {
        if Instant::now() >= ctx.deadline {
            return Ok(None);
        }
        if chain.iter().any(|seen| same(seen, &current)) {
            return Ok(None);
        }
        let node = read_node(&current)?;
        if Instant::now() >= ctx.deadline {
            return Ok(None);
        }
        if node.pid != Some(ctx.pid) || node.role.is_none() || node.hidden {
            return Ok(None);
        }
        if node
            .window
            .as_ref()
            .is_some_and(|owner| !same(owner, ctx.window))
        {
            return Ok(None);
        }
        if ctx.require_antigravity_hub_web_area
            && node.role.as_deref() == Some("AXWebArea")
            && !is_antigravity_hub_web_area(
                node.web_area_url.as_deref(),
                node.web_area_title.as_deref(),
            )
        {
            return Ok(None);
        }
        let pos = chain.len();
        let is_scope = same(&current, ctx.scope);
        let is_window = same(&current, ctx.window);
        chain.push(current);
        chain_roles.push(node.role);
        if is_scope && scope_pos.is_none() {
            scope_pos = Some(pos);
        }
        if is_window {
            reached_window = true;
            break;
        }
        let Some(parent) = node.parent else {
            return Ok(None);
        };
        current = parent;
    }
    if !reached_window {
        return Ok(None);
    }
    let Some(scope_idx) = scope_pos else {
        return Ok(None);
    };
    let mut path: Vec<E> = chain.into_iter().take(scope_idx + 1).collect();
    let mut roles: Vec<Option<String>> = chain_roles.into_iter().take(scope_idx + 1).collect();
    path.reverse();
    roles.reverse();
    if path.len() > MAX_DEPTH + 1 {
        return Ok(None);
    }
    Ok(Some((path, roles)))
}

/// Chromium/Electron exposes a parent-only `AXScrollArea` bridge when walking up via
/// `AXParent` from `AXWebArea`, while downward `AXChildren` skips it and goes directly
/// from the host `AXGroup` to `AXWebArea`. Collapse that parent-only bridge when the
/// parent's `AXChildren` directly contains `AXWebArea` so `validate_control_membership`
/// matches the live downward tree.
pub(super) fn collapse_parent_only_ax_bridges<E: Clone>(
    path: Vec<E>,
    roles: Vec<Option<String>>,
    same: impl Fn(&E, &E) -> bool,
    mut children_of: impl FnMut(&E) -> Result<Vec<E>, String>,
) -> Result<Option<(Vec<E>, Vec<Option<String>>)>, String> {
    if path.len() != roles.len() {
        return Ok(None);
    }
    let mut out_path = Vec::with_capacity(path.len());
    let mut out_roles = Vec::with_capacity(roles.len());
    let mut i = 0usize;
    while i < path.len() {
        if i + 2 < path.len()
            && roles[i + 1].as_deref() == Some("AXScrollArea")
            && roles[i + 2].as_deref() == Some("AXWebArea")
        {
            let children = children_of(&path[i])?;
            let has_bridge = children.iter().any(|child| same(child, &path[i + 1]));
            if !has_bridge {
                let has_web_area = children.iter().any(|child| same(child, &path[i + 2]));
                if has_web_area {
                    out_path.push(path[i].clone());
                    out_roles.push(roles[i].clone());
                    i += 2;
                    continue;
                }
                return Ok(None);
            }
        }
        out_path.push(path[i].clone());
        out_roles.push(roles[i].clone());
        i += 1;
    }
    Ok(Some((out_path, out_roles)))
}

pub(super) const MAX_COMPOSER_NODES: usize = 160;
const COMPOSER_ANCESTOR_STEPS: [usize; 3] = [5, 6, 4];
const GENERIC_COMPOSER_ANCESTOR_STEPS: [usize; 6] = [2, 3, 1, 4, 5, 6];

fn composer_ancestor_candidates_with_steps(
    roles: &[Option<String>],
    steps: &[usize],
) -> Vec<usize> {
    if roles.len() < 3 {
        return Vec::new();
    }
    let last = roles.len() - 1;
    let min_idx = roles
        .iter()
        .rposition(|r| r.as_deref() == Some("AXWebArea"))
        .map_or(1, |wa| wa + 1);
    let mut out = Vec::new();
    for &step in steps {
        if let Some(idx) = last.checked_sub(step) {
            if idx >= min_idx && idx < last && !out.contains(&idx) {
                out.push(idx);
            }
        }
    }
    out
}

#[cfg(test)]
pub(super) fn composer_ancestor_candidates(roles: &[Option<String>]) -> Vec<usize> {
    composer_ancestor_candidates_with_steps(roles, &COMPOSER_ANCESTOR_STEPS)
}

pub(super) fn composer_ancestor_steps_for_bundle(bundle_id: &str) -> &'static [usize] {
    if bundle_id == ManagedAdapter::Antigravity.bundle_id() {
        &COMPOSER_ANCESTOR_STEPS
    } else {
        &GENERIC_COMPOSER_ANCESTOR_STEPS
    }
}

pub(super) fn composer_ancestor_candidates_for_bundle(
    bundle_id: &str,
    roles: &[Option<String>],
) -> Vec<usize> {
    composer_ancestor_candidates_with_steps(roles, composer_ancestor_steps_for_bundle(bundle_id))
}
