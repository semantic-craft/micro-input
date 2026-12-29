use crate::{draft::Draft, lighting::*};
impl Draft {
    pub fn add_lighting(&mut self, lid: &str) -> Result<(), String> {
        self.mutate(|doc| {
            if doc.is_protected_oai_layer(lid) {
                return Err("受保护宿主层不支持添加或修改静态 RGB 灯光".into());
            }
            if !doc.can_add_lighting(lid) {
                return Err("只能为来源中缺少 lights 的层添加灯光；已有或未知结构保持原值".into());
            }
            doc.editable.graph.layers.get_mut(lid).unwrap().lighting =
                Some(Lighting::creator_micro_2_defaults());
            Ok(())
        })
    }

    pub fn edit_lighting(
        &mut self,
        pid: &str,
        lid: &str,
        zone: Zone,
        edit: Edit,
        all_layers: bool,
    ) -> Result<(), String> {
        self.mutate(|doc| {
            let order = &doc
                .editable
                .graph
                .profiles
                .get(pid)
                .ok_or("配置不存在")?
                .layer_order;
            if !order.iter().any(|id| id == lid) {
                return Err("层不属于所选配置".into());
            }
            if doc.is_protected_oai_layer(lid) {
                return Err("受保护宿主层不支持添加或修改静态 RGB 灯光".into());
            }
            let targets: Vec<String> = if all_layers {
                order
                    .iter()
                    .filter(|id| !doc.is_protected_oai_layer(id))
                    .cloned()
                    .collect()
            } else {
                vec![lid.to_owned()]
            };
            for id in targets {
                let mut target = doc.lighting(&id)?;
                let before = target.clone();
                target.edit(zone, edit.clone())?;
                if target != before {
                    doc.editable.graph.layers.get_mut(&id).unwrap().lighting = Some(target);
                }
            }
            Ok(())
        })
    }
    pub fn reset_lighting(&mut self, lid: &str) -> Result<(), String> {
        self.mutate(|doc| {
            if doc.is_protected_oai_layer(lid) {
                return Err("受保护宿主层不支持重置静态 RGB 灯光".into());
            }
            doc.editable
                .graph
                .layers
                .get_mut(lid)
                .ok_or("层不存在")?
                .lighting = None;
            Ok(())
        })
    }
}
