use crate::store::*;

impl WorkbenchStore {
    pub fn effective_quick_switch_profile_ids(&self) -> Vec<String> {
        let doc = &self.document_store.host_store().draft.document;
        let profiles = &doc.editable.graph.profiles;
        let is_eligible = |pid: &str| {
            profiles.get(pid).is_some_and(|p| {
                !p.layer_order
                    .iter()
                    .any(|lid| doc.is_protected_oai_layer(lid))
            })
        };
        let mut resolved = Vec::new();
        for pid in self.document_store.quick_switch_profile_ids() {
            if is_eligible(pid) && !resolved.contains(pid) {
                resolved.push(pid.clone());
            }
        }
        if !resolved.is_empty() {
            return resolved;
        }
        if let Some(ag_id) = self.default_host_profile_id(CanonicalAgent::Antigravity) {
            if is_eligible(&ag_id) {
                resolved.push(ag_id);
            }
        }
        if let Some(codex_id) = self.default_host_profile_id(CanonicalAgent::Codex) {
            if is_eligible(&codex_id) && !resolved.contains(&codex_id) {
                resolved.push(codex_id);
            }
        }
        if resolved.is_empty() {
            if let Some(fallback) = doc
                .editable
                .graph
                .profile_order
                .iter()
                .find(|pid| is_eligible(pid))
            {
                resolved.push(fallback.clone());
            }
        }
        resolved
    }

    pub fn effective_locale(&self) -> mi_model::ResolvedLocale {
        mi_model::ResolvedLocale::resolve(
            self.document_store.ui_language(),
            self.config.system_locale,
        )
    }

    pub fn navigation_history(&self) -> &NavigationHistory {
        &self.navigation_history
    }

    pub fn find_canonical_profile_id(&self, agent: CanonicalAgent) -> Option<String> {
        if agent == CanonicalAgent::Rex {
            return mi_model::preset::rex_starter_profile_id(&self.document_store.draft.document)
                .map(str::to_owned);
        }
        self.document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| {
                p.name != mi_model::preset::LOCAL_CODEX_PROFILE_NAME
                    && CanonicalAgent::from_profile_name(&p.name) == Some(agent)
            })
            .map(|(pid, _)| pid.clone())
    }

    #[cfg(test)]
    pub(in crate::store) fn local_codex_profile_id(&self) -> Option<String> {
        self.document_store
            .draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, p)| p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
            .map(|(pid, _)| pid.clone())
    }

    pub(in crate::store) fn default_host_profile_id(
        &self,
        agent: CanonicalAgent,
    ) -> Option<String> {
        if agent == CanonicalAgent::Rex {
            return mi_model::preset::rex_starter_profile_id(
                &self.document_store.host_store().draft.document,
            )
            .map(str::to_owned);
        }
        let profiles = &self
            .document_store
            .host_store()
            .draft
            .document
            .editable
            .graph
            .profiles;
        let canonical_match = || {
            profiles
                .iter()
                .find(|(_, p)| {
                    p.name != mi_model::preset::LOCAL_CODEX_PROFILE_NAME
                        && CanonicalAgent::from_profile_name(&p.name) == Some(agent)
                })
                .map(|(pid, _)| pid.clone())
        };
        if agent == CanonicalAgent::Codex {
            profiles
                .iter()
                .find(|(_, p)| p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
                .map(|(pid, _)| pid.clone())
                .or_else(canonical_match)
        } else {
            canonical_match()
        }
    }

    pub fn is_selected_layer_protected(&self) -> bool {
        self.projection_inputs().is_selected_layer_protected()
    }

    pub fn is_active_lighting_protected(&self) -> bool {
        self.projection_inputs().is_active_lighting_protected()
    }

    pub fn ensure_layer_editable(&self) -> Result<(), WorkbenchError> {
        if self.is_selected_layer_protected() {
            return Err(WorkbenchError::ProtectedLayerLocked);
        }
        Ok(())
    }

    pub(in crate::store) fn runtime_action_profile_id<'a>(
        &'a self,
        profile_id: &'a str,
    ) -> Option<&'a str> {
        projection::runtime_action_profile_id(
            &self.document_store.host_store().draft.document,
            profile_id,
        )
    }

    pub(in crate::store) fn effective_resolved_active_profile_id(&self) -> Option<String> {
        let profiles = &self
            .document_store
            .host_store()
            .draft
            .document
            .editable
            .graph
            .profiles;
        if let Some(locked) = self
            .document_store
            .locked_profile_id()
            .filter(|pid| profiles.contains_key(pid))
        {
            return Some(locked);
        }
        if let Some(profile) = self
            .six_layer_running
            .as_ref()
            .and_then(|running| running.effective_profile_id())
            .or_else(|| {
                self.six_layer_view
                    .as_ref()
                    .and_then(|running| running.effective_profile_id.clone())
            })
        {
            return Some(profile);
        }
        self.document_store
            .host_active_profile_id()
            .filter(|pid| profiles.contains_key(pid))
    }

    pub fn source_for_profile_id(&self, profile_id: &str) -> LiveSessionSource {
        if profile_id == "codex" {
            return LiveSessionSource::Codex;
        }
        if profile_id == "workbench" {
            return self.desired_live_session_source();
        }
        let host_doc = &self.document_store.host_store().draft.document;
        let draft_doc = &self.document_store.draft.document;
        if let Some(resolved) = self.runtime_action_profile_id(profile_id) {
            if host_doc
                .editable
                .graph
                .profiles
                .get(resolved)
                .is_some_and(|p| {
                    p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME
                        || CanonicalAgent::from_profile_name(&p.name) == Some(CanonicalAgent::Codex)
                })
            {
                return LiveSessionSource::Codex;
            }
        }
        if mi_model::board_layers::native_owner(host_doc, profile_id)
            == Some(NativeLayerOwner::Codex)
            || mi_model::board_layers::native_owner(draft_doc, profile_id)
                == Some(NativeLayerOwner::Codex)
            || draft_doc
                .editable
                .graph
                .profiles
                .get(profile_id)
                .is_some_and(|p| {
                    p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME
                        || CanonicalAgent::from_profile_name(&p.name) == Some(CanonicalAgent::Codex)
                })
        {
            LiveSessionSource::Codex
        } else {
            LiveSessionSource::Antigravity
        }
    }

    pub(crate) fn desired_live_session_source(&self) -> LiveSessionSource {
        if let Some(active_id) = self
            .effective_resolved_active_profile_id()
            .or_else(|| self.selected_profile_id.clone())
        {
            return self.source_for_profile_id(&active_id);
        }
        if self.document_store.locked_profile_id().is_none()
            && !self.six_layer_user_pinned
            && self
                .six_layer_running
                .as_ref()
                .is_some_and(|r| r.observed_layer.load(Ordering::Acquire) == 1)
        {
            return LiveSessionSource::Codex;
        }
        LiveSessionSource::Antigravity
    }
}

impl WorkbenchStore {
    pub(in crate::store) fn save_usb_startup_preview(&mut self) {
        let plan = self
            .document_store
            .board_layer_plan()
            .cloned()
            .unwrap_or_default();
        let startup = self
            .document_store
            .usb_startup_profile_id()
            .map(str::to_owned);
        let _ = self.document_store.save_board_configuration(
            plan,
            BoardPreviewSelection::UsbStartup,
            startup,
        );
    }
}
