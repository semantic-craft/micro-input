use crate::{
    document::{new_id, LocalDocumentV2},
    draft::{ActionKind, Draft},
    host_router::{ResolvedHostAction, CANONICAL_DESKTOP_AGENT_PROFILES},
    multi::ActionReference,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub use crate::schema::LIMIT;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub scope: String,
    pub metadata: Value,
    pub document: Value,
}
fn checked_document(value: &Value) -> Result<LocalDocumentV2, String> {
    let draft = Draft::from_bytes(&serde_json::to_vec(value).map_err(|e| e.to_string())?)?;
    if draft.loaded_format != 2 || draft.read_only {
        return Err("预设含未知字段或动作格式，未导入；原文件保留".into());
    }
    draft.into_preset_document()
}
pub fn parse(text: &str) -> Result<Preset, String> {
    if text.len() > LIMIT {
        return Err("预设超过 4 MiB，未导入".into());
    }
    let p: Preset =
        serde_json::from_str(text).map_err(|e| format!("不是有效的 Micro Input 自有预设：{e}"))?;
    if p.format != "micro-input-preset"
        || p.version != 1
        || !["document", "profile", "layer"].contains(&p.scope.as_str())
    {
        return Err("预设格式或版本不支持；不支持厂商格式".into());
    }
    if p.name.trim().is_empty() || p.name.len() > 256 {
        return Err("预设名称无效".into());
    }
    checked_document(&p.document)?;
    Ok(p)
}
pub fn inspect(text: &str) -> Result<String, String> {
    let p = parse(text)?;
    let d = checked_document(&p.document)?;
    serde_json::to_string(&json!({"name":p.name,"scope":p.scope,
        "profiles":d.editable.graph.profiles.len(),"layers":d.editable.graph.layers.len(),
        "actions":d.editable.graph.actions.len()}))
    .map_err(|e| e.to_string())
}
pub fn export(draft: &Draft, pid: Option<&str>, lid: Option<&str>) -> Result<String, String> {
    let mut doc = draft.export_document(pid, lid)?;
    let mut scope = "document";
    let mut name = "Micro Input 本地配置".to_owned();
    if let Some(pid) = pid {
        let profile = doc.editable.graph.profiles.get(pid).ok_or("配置不存在")?;
        name = profile.name.clone();
        scope = "profile";
        let layers: BTreeSet<_> = if let Some(lid) = lid {
            if !profile.layer_order.iter().any(|id| id == lid) {
                return Err("层不属于所选配置".into());
            }
            if doc.is_protected_oai_layer(lid) {
                return Err("受保护宿主层（原生 OAI）不支持导出".into());
            }
            name = doc.editable.graph.layers[lid].name.clone();
            scope = "layer";
            [lid.to_owned()].into()
        } else {
            let non_protected: BTreeSet<_> = profile
                .layer_order
                .iter()
                .filter(|id| !doc.is_protected_oai_layer(id))
                .cloned()
                .collect();
            if non_protected.is_empty() {
                return Err("仅含受保护宿主层的配置不支持导出".into());
            }
            non_protected
        };
        doc.editable.graph.profile_order.retain(|id| id == pid);
        doc.editable.graph.profiles.retain(|id, _| id == pid);
        doc.editable
            .graph
            .profiles
            .get_mut(pid)
            .unwrap()
            .layer_order
            .retain(|id| layers.contains(id));
        doc.editable
            .graph
            .layers
            .retain(|id, _| layers.contains(id));
        let mut used = BTreeSet::new();
        let mut pending: Vec<_> = doc
            .editable
            .graph
            .layers
            .values()
            .flat_map(|l| {
                l.controls
                    .values()
                    .filter_map(|b| b.action_id.clone())
                    .chain(
                        l.control_settings
                            .as_ref()
                            .and_then(|cs| cs.encoder_hold_action_id.clone()),
                    )
            })
            .collect();
        while let Some(id) = pending.pop() {
            if !used.insert(id.clone()) {
                continue;
            }
            let action = doc
                .editable
                .graph
                .actions
                .get(&id)
                .ok_or("动作引用不存在")?;
            if let Some(m) = crate::multi::local_multi(action) {
                pending.extend(
                    m.branches()
                        .iter()
                        .filter_map(|(_, r)| r.map(|r| r.id().to_owned())),
                );
            }
        }
        doc.editable.graph.actions.retain(|id, _| used.contains(id));
        let ids = object_ids(&doc);
        doc.editable.source_refs.retain(|id, _| ids.contains(id));
    }
    doc.validate()?;
    let p = Preset {
        format: "micro-input-preset".into(),
        version: 1,
        name,
        scope: scope.into(),
        metadata: json!({"source_archive":"complete","device_compatibility":"unverified"}),
        document: serde_json::to_value(doc).map_err(|e| e.to_string())?,
    };
    let text = serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?;
    if text.len() > LIMIT {
        return Err("导出预设超过 4 MiB".into());
    }
    Ok(text)
}
fn object_ids(doc: &LocalDocumentV2) -> BTreeSet<String> {
    let g = &doc.editable.graph;
    g.profiles
        .keys()
        .chain(g.layers.keys())
        .chain(g.actions.keys())
        .cloned()
        .chain(g.layers.values().flat_map(|l| l.controls.keys().cloned()))
        .collect()
}
pub fn import(text: &str) -> Result<Draft, String> {
    let p = parse(text)?;
    let mut doc = checked_document(&p.document)?;
    let map: BTreeMap<_, _> = object_ids(&doc)
        .into_iter()
        .map(|id| (id, new_id()))
        .collect();
    let g = &mut doc.editable.graph;
    g.profile_order = g.profile_order.iter().map(|id| map[id].clone()).collect();
    g.profiles = std::mem::take(&mut g.profiles)
        .into_iter()
        .map(|(id, mut v)| {
            v.layer_order = v.layer_order.iter().map(|id| map[id].clone()).collect();
            (map[&id].clone(), v)
        })
        .collect();
    g.layers = std::mem::take(&mut g.layers)
        .into_iter()
        .map(|(id, mut v)| {
            if let Some(cs) = &mut v.control_settings {
                cs.encoder_hold_action_id =
                    cs.encoder_hold_action_id.take().map(|a| map[&a].clone());
            }
            v.control_order = v.control_order.iter().map(|id| map[id].clone()).collect();
            v.controls = v
                .controls
                .into_iter()
                .map(|(id, mut b)| {
                    b.action_id = b.action_id.map(|a| map[&a].clone());
                    (map[&id].clone(), b)
                })
                .collect();
            (map[&id].clone(), v)
        })
        .collect();
    g.actions = std::mem::take(&mut g.actions)
        .into_iter()
        .map(|(id, mut a)| {
            if let Some(mut m) = crate::multi::local_multi(&a) {
                for r in [&mut m.tap, &mut m.double_tap, &mut m.hold, &mut m.tap_hold]
                    .into_iter()
                    .flatten()
                {
                    let (ActionReference::Macro { action_id }
                    | ActionReference::Action { action_id }) = r;
                    *action_id = map[action_id].clone();
                }
                a.payload = serde_json::to_value(ActionKind::LocalMulti { multi: m })
                    .expect("serializable action");
            }
            (map[&id].clone(), a)
        })
        .collect();
    doc.editable.source_refs = std::mem::take(&mut doc.editable.source_refs)
        .into_iter()
        .map(|(id, v)| (map[&id].clone(), v))
        .collect();
    let mut old_origin = doc.origin.clone();
    let config = old_origin
        .as_object_mut()
        .ok_or("来源记录格式无效")?
        .remove("config")
        .ok_or("来源配置缺失")?;
    doc.origin = json!({"kind":"imported-local","config":config,
        "imported_origin":old_origin,"imported_baseline":doc.baseline,
        "preset_metadata":p.metadata,"preset_name":p.name,"preset_scope":p.scope,
        "imported_document_id":doc.document_id});
    doc.baseline = None;
    doc.document_id = new_id();
    doc.revision = 0;
    doc.validate()?;
    Draft::from_document(doc, 2, false)
}
impl Draft {
    fn export_document(
        &self,
        pid: Option<&str>,
        lid: Option<&str>,
    ) -> Result<LocalDocumentV2, String> {
        if self.read_only {
            return Err("文档含未知字段，不能正规化导出；请保留原文件".into());
        }
        if lid.is_some() && pid.is_none() {
            return Err("导出层必须指定所属配置".into());
        }
        Ok(self.document.clone())
    }

    fn into_preset_document(self) -> Result<LocalDocumentV2, String> {
        self.document.view()?;
        Ok(self.document)
    }

    fn coding_starter() -> Result<Self, String> {
        let mut d = Draft::default();
        let ids = d.document.editable.graph.profile_order.clone();
        for id in ids {
            d.delete_profile(&id)?;
        }
        let pid = d.create_profile("Coding 起步")?;
        let lid = d.document.editable.graph.profiles[&pid].layer_order[0].clone();
        for (slot, id) in [(0, "search"), (1, "save")] {
            let a = crate::draft::actions()
                .into_iter()
                .find(|a| a.id == id)
                .unwrap();
            d.assign(&json!(pid), &json!(lid), slot, a)?;
        }
        let (mut config, _) = d.document.view()?;
        config.source = crate::Source::LocalDraft;
        config.read_at = 0;
        config.firmware = None;
        config.device_files = None;
        config.active_profile = crate::ActiveProfile::Unknown(Value::Null);
        config.macros.clear();
        config.multi_actions.clear();
        config.smart_actions = Value::Null;
        config.warnings.clear();
        config.raw = json!({"kind":"original-local-preset"});
        d.document.origin = json!({"kind":"original-local-preset","config":config});
        d.document.editable.source_refs.clear();
        Ok(d)
    }
}

pub fn starter() -> Result<String, String> {
    let d = Draft::coding_starter()?;
    let mut preset = parse(&export(&d, None, None)?)?;
    preset.name = "Coding 起步".into();
    preset.metadata["author"] = json!("Micro Input");
    serde_json::to_string_pretty(&preset).map_err(|e| e.to_string())
}

type AgentAssignment = (
    u32,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    ActionKind,
);
type AgentProfileSpec = (&'static str, Vec<AgentAssignment>);

pub use crate::host_router::LOCAL_CODEX_PROFILE_NAME;
pub const CODEX_STARTER_VERSION_COPY_DEEPLINK_SLOT7: u64 = 1;
pub const ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7: u64 = 2;
pub const ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK: u64 = 3;

/// Whether desktop startup can skip installing and migrating the starter profiles.
/// Customized bindings do not need to match the current defaults.
pub fn starter_profiles_up_to_date(doc: &LocalDocumentV2) -> bool {
    if has_retired_unmodified_starter_profiles(doc) {
        return false;
    }
    let profiles = &doc.editable.graph.profiles;
    let Some((local_id, local)) = profiles
        .iter()
        .find(|(_, p)| p.name == LOCAL_CODEX_PROFILE_NAME)
    else {
        return false;
    };
    if local_codex_profile_needs_starter_slot_migration(doc, local_id)
        || has_explicit_stale_codex_starter_version(doc, local_id)
        || local.layer_order.first().is_some_and(|lid| {
            local_codex_layer_needs_copy_deeplink_slot7_migration(doc, local_id, lid)
                || coding_agent_layer_needs_encoder_migration(doc, LOCAL_CODEX_PROFILE_NAME, lid)
                || local_codex_layer_needs_joystick_migration(doc, local_id, lid)
        })
    {
        return false;
    }

    // Check every profile, including duplicates that a canonical name lookup could skip.
    if profiles.keys().any(|pid| {
        starter_profile_needs_hardware_mouse_migration(doc, pid)
            || starter_profile_needs_legacy_spec_migration(doc, pid)
    }) {
        return false;
    }

    CANONICAL_DESKTOP_AGENT_PROFILES.into_iter().all(|name| {
        profiles.iter().any(|(pid, profile)| {
            if profile.name.trim() != name {
                return false;
            }
            match name {
                "Rex" => rex_starter_profile_id(doc) == Some(pid),
                "Codex" => profile
                    .layer_order
                    .iter()
                    .any(|lid| doc.is_protected_oai_layer(lid)),
                "Antigravity" => profile.layer_order.first().is_some_and(|lid| {
                    !antigravity_layer_needs_starter_slot_migration(doc, lid)
                        && !antigravity_layer_needs_sidebar_scroll_joystick_migration(doc, lid)
                        && !coding_agent_layer_needs_encoder_migration(doc, name, lid)
                }),
                "DeepSeek Coder (DSH)" => profile
                    .layer_order
                    .first()
                    .is_some_and(|lid| !coding_agent_layer_needs_encoder_migration(doc, name, lid)),
                _ => true,
            }
        })
    })
}

pub fn install_agent_starter_profiles(draft: &mut Draft) -> Result<Vec<String>, String> {
    draft.edit_as_one(Draft::install_agent_profiles)
}

pub fn install_four_app_cockpit_preset(
    draft: &mut Draft,
    profile_id: &str,
) -> Result<(String, String), String> {
    draft.edit_as_one(|work, _| work.install_cockpit(profile_id))
}

mod installation;

mod catalog;
use catalog::*;
mod assignments;
use assignments::*;
mod retired;
use retired::*;
mod migration;
use migration::*;
#[cfg(test)]
mod agent_migration_tests;
mod six_layer;
pub use assignments::canonical_encoder_hold_action;
pub use retired::rex_starter_profile_id;
