use super::{Graph, LocalDocumentV2};
use crate::schema::actions::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Serialize)]
pub struct MacroReference {
    pub profile_id: String,
    pub profile_name: String,
    pub layer_id: String,
    pub layer_name: String,
    pub logical_control: String,
    pub parent_action_name: Option<String>,
    pub branch: Option<String>,
}
impl MacroReference {
    pub fn display_name(&self) -> String {
        if let (Some(parent), Some(branch)) = (&self.parent_action_name, &self.branch) {
            format!("{parent} / {branch}")
        } else {
            format!(
                "{} / {} / {}",
                self.profile_name, self.layer_name, self.logical_control
            )
        }
    }
}
pub fn parent_references(d: &LocalDocumentV2, target: &str) -> Vec<MacroReference> {
    d.editable
        .graph
        .actions
        .values()
        .flat_map(|a| {
            local_multi(a).into_iter().flat_map(move |m| {
                m.branches()
                    .into_iter()
                    .filter_map(|(branch, r)| {
                        r.filter(|r| r.id() == target).map(|_| MacroReference {
                            profile_id: String::new(),
                            profile_name: String::new(),
                            layer_id: String::new(),
                            layer_name: String::new(),
                            logical_control: String::new(),
                            parent_action_name: Some(a.name.clone()),
                            branch: Some(branch.into()),
                        })
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect()
}
pub fn validate_references(g: &Graph) -> Result<(), String> {
    if g.actions.len() > MAX_GRAPH_ACTIONS {
        return Err(format!(
            "文档动作数量超过上限（最多 {MAX_GRAPH_ACTIONS} 个）"
        ));
    }
    if g.profiles.len() > MAX_GRAPH_PROFILES {
        return Err(format!(
            "文档配置数量超过上限（最多 {MAX_GRAPH_PROFILES} 个）"
        ));
    }
    if g.layers.len() > MAX_GRAPH_LAYERS {
        return Err(format!("文档层数量超过上限（最多 {MAX_GRAPH_LAYERS} 个）"));
    }

    fn visit(
        id: &str,
        depth: usize,
        g: &Graph,
        visiting: &mut BTreeSet<String>,
        heights: &mut BTreeMap<String, usize>,
    ) -> Result<usize, String> {
        if let Some(&subtree_height) = heights.get(id) {
            if depth + subtree_height > MAX_MULTI_DEPTH {
                return Err(format!(
                    "Multi 嵌套层级超过上限（最多 {MAX_MULTI_DEPTH} 层）"
                ));
            }
            return Ok(subtree_height);
        }
        let multi = g.actions.get(id).and_then(local_multi);
        if depth + usize::from(multi.is_some()) > MAX_MULTI_DEPTH {
            return Err(format!(
                "Multi 嵌套层级超过上限（最多 {MAX_MULTI_DEPTH} 层）"
            ));
        }
        if !visiting.insert(id.into()) {
            return Err("Multi 分支存在递归引用".into());
        }
        let height = if let Some(m) = multi {
            m.validate()?;
            let mut max_child = 0usize;
            for (branch, r) in m.branches() {
                if let Some(r) = r {
                    let a = g.actions.get(r.id()).ok_or_else(|| {
                        format!("{} / {branch} 引用的动作不存在", g.actions[id].name)
                    })?;
                    if matches!(r, ActionReference::Macro { .. }) != is_local_macro(a) {
                        return Err(format!(
                            "{} / {branch} 的宏/动作引用类型不匹配",
                            g.actions[id].name
                        ));
                    }
                    max_child = max_child.max(visit(r.id(), depth + 1, g, visiting, heights)?);
                }
            }
            1 + max_child
        } else {
            0
        };
        visiting.remove(id);
        heights.insert(id.into(), height);
        Ok(height)
    }
    let mut visiting = BTreeSet::new();
    let mut heights = BTreeMap::new();
    for id in g.actions.keys() {
        visit(id, 0, g, &mut visiting, &mut heights)?;
    }
    Ok(())
}
