pub use crate::document::{parent_references, validate_references};
pub use crate::schema::actions::{
    is_local_multi, local_multi, ActionReference, LocalMulti, MAX_GRAPH_ACTIONS, MAX_GRAPH_LAYERS,
    MAX_GRAPH_PROFILES, MAX_MULTI_DEPTH, MAX_MULTI_TERM_MS,
};
use crate::{
    document::new_id,
    draft::{Action, Draft},
    macro_library::{binding, is_local_macro, references, MacroReference, MacroSummary},
};
use serde_json::Value;
use std::collections::BTreeMap;
impl Draft {
    pub fn multis(&self) -> Vec<MacroSummary> {
        self.document
            .editable
            .graph
            .actions
            .iter()
            .filter(|(_, a)| is_local_multi(a))
            .map(|(id, a)| MacroSummary {
                id: id.clone(),
                action: a.clone(),
                references: references(&self.document, id),
            })
            .collect()
    }
    pub fn save_multi_for_binding(
        &mut self,
        id: Option<&str>,
        action: Action,
        additions: BTreeMap<String, Action>,
        profile: &Value,
        layer: &Value,
        slot: u32,
    ) -> Result<String, String> {
        self.save_multi_target(id, action, additions, Some((profile, layer, slot)))
    }
    pub fn save_multi_for_encoder_hold(
        &mut self,
        id: Option<&str>,
        action: Action,
        additions: BTreeMap<String, Action>,
        profile: &str,
        layer: &str,
    ) -> Result<String, String> {
        let saved_id = self.save_multi_target(id, action, additions, None)?;
        self.bind_existing_encoder_hold_action(profile, layer, Some(&saved_id))?;
        Ok(saved_id)
    }
    pub fn save_multi(
        &mut self,
        id: &str,
        action: Action,
        additions: BTreeMap<String, Action>,
    ) -> Result<String, String> {
        self.save_multi_target(Some(id), action, additions, None)
    }
    fn save_multi_target(
        &mut self,
        id: Option<&str>,
        action: Action,
        additions: BTreeMap<String, Action>,
        target: Option<(&Value, &Value, u32)>,
    ) -> Result<String, String> {
        if !is_local_multi(&action) {
            return Err("只能保存本地 Multi".into());
        }
        action.validate()?;
        self.mutate(|d| {
            if let Some(id) = id {
                if !d.editable.graph.actions.get(id).is_some_and(is_local_multi) {
                    return Err("本地 Multi 不存在".into());
                }
            }
            let multi = local_multi(&action).ok_or("Multi 格式无效")?;
            for (aid, a) in additions {
                uuid::Uuid::parse_str(&aid).map_err(|_| "新增动作必须使用 UUID")?;
                if d.editable.graph.actions.contains_key(&aid)
                    || !multi
                        .branches()
                        .iter()
                        .any(|(_, r)| r.is_some_and(|r| r.id() == aid))
                {
                    return Err("新增动作覆盖已有对象或没有分支引用".into());
                }
                if is_local_macro(&a) || is_local_multi(&a) {
                    return Err("宏与 Multi 必须引用现有共享对象".into());
                }
                a.validate()?;
                d.editable.graph.actions.insert(aid, a);
            }
            let id = id.map(str::to_owned).unwrap_or_else(new_id);
            if let Some((profile, layer, slot)) = target {
                binding(d, profile, layer, slot)?.action_id = Some(id.clone());
            }
            d.editable.graph.actions.insert(id.clone(), action);
            Ok(id)
        })
    }
    pub fn bind_multi(
        &mut self,
        profile: &Value,
        layer: &Value,
        slot: u32,
        id: Option<&str>,
    ) -> Result<(), String> {
        self.mutate(|d| {
            if let Some(id) = id {
                if !d.editable.graph.actions.get(id).is_some_and(is_local_multi) {
                    return Err("本地 Multi 不存在".into());
                }
            } else {
                let old = binding(d, profile, layer, slot)?.action_id.clone();
                if !old
                    .as_ref()
                    .and_then(|id| d.editable.graph.actions.get(id))
                    .is_some_and(is_local_multi)
                {
                    return Err("控件没有 Multi 引用".into());
                }
            }
            binding(d, profile, layer, slot)?.action_id = id.map(str::to_owned);
            Ok(())
        })
    }
    pub fn delete_multi(&mut self, id: &str) -> Result<(), String> {
        self.mutate(|d| {
            if !d.editable.graph.actions.get(id).is_some_and(is_local_multi) {
                return Err("本地 Multi 不存在".into());
            }
            let refs = references(d, id);
            if !refs.is_empty() {
                return Err(format!(
                    "Multi 仍被引用：{}",
                    refs.iter()
                        .map(MacroReference::display_name)
                        .collect::<Vec<_>>()
                        .join("、")
                ));
            }
            d.editable.graph.actions.remove(id);
            d.editable.source_refs.remove(id);
            Ok(())
        })
    }
}
