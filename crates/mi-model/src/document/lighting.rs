use super::LocalDocumentV2;
use crate::lighting::*;
impl LocalDocumentV2 {
    pub fn can_add_lighting(&self, lid: &str) -> bool {
        if self.is_protected_oai_layer(lid) {
            return false;
        }
        let Some(layer) = self.editable.graph.layers.get(lid) else {
            return false;
        };
        if layer.lighting.is_some() {
            return false;
        }
        let Some(source) = self.editable.source_refs.get(lid) else {
            return false;
        };
        let Ok(config) = self.base_config() else {
            return false;
        };
        let Some(profiles) = config.raw["profiles"].as_array() else {
            return false;
        };
        let profiles: Vec<_> = profiles
            .iter()
            .filter(|p| p["id"] == source["profile_source_id"])
            .collect();
        if profiles.len() != 1 {
            return false;
        }
        let Some(layers) = profiles[0]["layers"].as_array() else {
            return false;
        };
        let layers: Vec<_> = layers
            .iter()
            .filter(|l| l["id"] == source["source_id"])
            .collect();
        layers.len() == 1
            && layers[0]
                .as_object()
                .is_some_and(|l| !l.contains_key("lights"))
    }

    pub fn lighting(&self, lid: &str) -> Result<Lighting, String> {
        let layer = self.editable.graph.layers.get(lid).ok_or("层不存在")?;
        if let Some(target) = &layer.lighting {
            return Ok(target.clone());
        }
        let source = self.editable.source_refs.get(lid).ok_or("层没有来源灯光")?;
        let config = self.base_config()?;
        let original = config
            .profiles
            .iter()
            .find(|p| p.id == source["profile_source_id"])
            .and_then(|p| p.layers.iter().find(|l| l.id == source["source_id"]))
            .ok_or("层来源不存在")?;
        Ok(Lighting::from_lights(&original.lights))
    }
}
