use super::*;

impl Draft {
    fn unmodified_demo_profiles(&self) -> Result<Vec<String>, String> {
        let mut ids = Vec::new();
        let mut seed = crate::demo().map_err(|e| format!("{e:?}"))?;
        if let Some(read_at) = self.document.origin["config"]["read_at"].as_u64() {
            seed.read_at = read_at;
        }
        if self.document.origin["kind"] == "synthetic-local"
            && self.document.origin["config"]
                == serde_json::to_value(&seed).map_err(|e| e.to_string())?
        {
            for mut current in self.config.profiles.clone() {
                let Some(pid) = current.id.as_str().map(str::to_owned) else {
                    continue;
                };
                let Some(source) = self.document.editable.source_refs.get(&pid) else {
                    continue;
                };
                if source["kind"] != "source-profile" {
                    continue;
                }
                let Some(original) = seed.profiles.iter().find(|p| p.id == source["source_id"])
                else {
                    continue;
                };
                let node = &self.document.editable.graph.profiles[&pid];
                if node.layer_order.iter().any(|lid| {
                    let l = &self.document.editable.graph.layers[lid];
                    l.lighting.is_some()
                        || l.control_settings.is_some()
                        || l.controls.values().any(|b| b.action_id.is_some())
                }) {
                    continue;
                }
                current.id = original.id.clone();
                current.index = original.index;
                for (layer, lid) in current.layers.iter_mut().zip(&node.layer_order) {
                    layer.id = self
                        .document
                        .editable
                        .source_refs
                        .get(lid)
                        .map(|r| r["source_id"].clone())
                        .unwrap_or(Value::Null);
                }
                if serde_json::to_value(current).ok() == serde_json::to_value(original).ok() {
                    ids.push(pid);
                }
            }
        }
        Ok(ids)
    }

    pub(super) fn install_agent_profiles(
        &mut self,
        original: &Self,
    ) -> Result<Vec<String>, String> {
        let (specs, legacy_specs) = agent_starter_specs();
        let mut created_ids = Vec::new();
        for pid in original.unmodified_demo_profiles()? {
            self.delete_profile(&pid)?;
        }
        for pid in retired_unmodified_starter_profile_ids(&self.document) {
            self.delete_profile(&pid)?;
        }
        let migrated_rex_id = if let Some((profile, layer)) =
            unmodified_herdr_starter_profile(&self.document)
                .map(|(profile, layer)| (profile.to_owned(), layer.to_owned()))
        {
            for (slot, ..) in retired_herdr_starter_assignments() {
                self.unassign(&json!(profile), &json!(layer), slot)?;
            }
            self.rename_profile(&profile, "Rex")?;
            Some((profile, layer))
        } else if let Some((profile, layer)) = unmodified_grokbot_profile(&self.document)
            .map(|(profile, layer)| (profile.to_owned(), layer.to_owned()))
        {
            for (slot, ..) in grokbot_starter_assignments() {
                self.unassign(&json!(profile), &json!(layer), slot)?;
            }
            self.rename_profile(&profile, "Rex")?;
            Some((profile, layer))
        } else {
            None
        };
        for (profile_name, assignments) in specs {
            let is_native_oai_profile = matches!(profile_name, "Codex");
            let existing_id = if profile_name == "Rex" {
                if let Some(id) = rex_starter_profile_id(&self.document).map(str::to_owned) {
                    created_ids.push(id);
                    continue;
                }
                None
            } else {
                self.document
                    .editable
                    .graph
                    .profiles
                    .iter()
                    .find(|(_, p)| p.name == profile_name)
                    .map(|(id, _)| id.clone())
            };
            let pid = if let Some(pid) = existing_id {
                let p = &self.document.editable.graph.profiles[&pid];
                if is_native_oai_profile
                    && p.layer_order
                        .iter()
                        .any(|lid| self.document.is_protected_oai_layer(lid))
                {
                    created_ids.push(pid);
                    continue;
                }
                let already_current = p.layer_order.len() == 1 && {
                    let layer = &self.document.editable.graph.layers[&p.layer_order[0]];
                    layer_has_expected_starter_joystick(profile_name, layer)
                        && layer_matches_starter_assignments(&self.document, layer, &assignments)
                };
                let can_upgrade = !already_current
                    && if profile_name == LOCAL_CODEX_PROFILE_NAME {
                        local_codex_profile_needs_starter_slot_migration(&self.document, &pid)
                            || starter_profile_needs_hardware_mouse_migration(&self.document, &pid)
                    } else {
                        starter_profile_needs_hardware_mouse_migration(&self.document, &pid)
                            || (p.layer_order.len() == 1
                                && ((is_native_oai_profile
                                    && self.document.editable.graph.layers[&p.layer_order[0]]
                                        .name
                                        == "基础层")
                                    || legacy_specs
                                        .iter()
                                        .filter(|(name, _)| *name == profile_name)
                                        .any(|(_, old)| {
                                            layer_matches_starter_assignments(
                                                &self.document,
                                                &self.document.editable.graph.layers
                                                    [&p.layer_order[0]],
                                                old,
                                            )
                                        })))
                    };
                let first_lid = p.layer_order.first().cloned();
                if !can_upgrade {
                    let ag_version_before = if profile_name == "Antigravity" {
                        antigravity_starter_version(&self.document, &pid)
                    } else {
                        0
                    };
                    if profile_name == "Antigravity" {
                        if let Some(lid) = first_lid.clone() {
                            if antigravity_layer_needs_starter_slot_migration(&self.document, &lid)
                            {
                                let slot_aid =
                                    |doc: &LocalDocumentV2, slot: &str| -> Option<String> {
                                        doc.editable
                                            .graph
                                            .layers
                                            .get(&lid)?
                                            .controls
                                            .values()
                                            .find(|b| b.logical_control == slot)
                                            .and_then(|b| b.action_id.clone())
                                    };
                                let aid7 = slot_aid(&self.document, "logical-7");
                                let aid8 = slot_aid(&self.document, "logical-8");
                                let aid9 = slot_aid(&self.document, "logical-9");
                                let aid10 = slot_aid(&self.document, "logical-10");
                                let aid11 = slot_aid(&self.document, "logical-11");
                                let aid12 = slot_aid(&self.document, "logical-12");
                                self.mutate(|doc| {
                                if let Some(id7) = &aid7 {
                                    let is_base_layer = !doc.is_protected_oai_layer(&lid)
                                        && doc
                                            .editable
                                            .graph
                                            .layers
                                            .get(&lid)
                                            .is_some_and(|l| l.name == "基础层");
                                    let slot7_archive_migration_pending = ag_version_before
                                        < ANTIGRAVITY_STARTER_VERSION_COPY_CID_SLOT7;
                                    let should_update_7 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id7)
                                        .is_some_and(|a| {
                                            (a.id == "desktop-browser"
                                                && a.payload.get("command").and_then(Value::as_str)
                                                    == Some("browser"))
                                                || (is_base_layer
                                                    && is_unmodified_antigravity_focus_input_slot7(
                                                        a,
                                                    ))
                                                || (is_base_layer
                                                    && slot7_archive_migration_pending
                                                    && is_unmodified_antigravity_archive_slot7(a))
                                        });
                                    if should_update_7 {
                                        let (_, id, name, category, detail, kind) =
                                            canonical_antigravity_copy_conversation_id_slot7();
                                        let new_action = crate::draft::Action {
                                            id: id.into(),
                                            name: name.into(),
                                            category: category.into(),
                                            detail: detail.into(),
                                            payload: serde_json::to_value(kind)
                                                .map_err(|e| e.to_string())?,
                                        };
                                        rebind_starter_slot_action(
                                            doc,
                                            &lid,
                                            "logical-7",
                                            new_action,
                                        );
                                        stamp_antigravity_starter_version(doc, &pid);
                                    }
                                }
                                if let Some(id8) = &aid8 {
                                    let should_update_8 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id8)
                                        .is_some_and(is_unmodified_antigravity_terminal_slot8);
                                    if should_update_8 {
                                        let new_action = crate::draft::Action {
                                            id: "desktop-browser".into(),
                                            name: "打开内置浏览器".into(),
                                            category: "Agent".into(),
                                            detail: "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）"
                                                .into(),
                                            payload: serde_json::to_value(
                                                ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "browser".into(),
                                                },
                                            )
                                            .map_err(|e| e.to_string())?,
                                        };
                                        rebind_starter_slot_action(
                                            doc,
                                            &lid,
                                            "logical-8",
                                            new_action,
                                        );
                                    }
                                }
                                if let Some(id9) = &aid9 {
                                    let should_update_9 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id9)
                                        .is_some_and(is_unmodified_antigravity_split_slot9);
                                    if should_update_9 {
                                        let new_action = crate::draft::Action {
                                            id: "desktop-side-question".into(),
                                            name: "打开 Side Question".into(),
                                            category: "Agent".into(),
                                            detail:
                                                "打开 Antigravity Side Question 侧栏提问并聚焦输入框"
                                                    .into(),
                                            payload: serde_json::to_value(
                                                ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "side-question".into(),
                                                },
                                            )
                                            .map_err(|e| e.to_string())?,
                                        };
                                        rebind_starter_slot_action(
                                            doc,
                                            &lid,
                                            "logical-9",
                                            new_action,
                                        );
                                    }
                                }
                                if let Some(id10) = &aid10 {
                                    let should_update_10 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id10)
                                        .is_some_and(|a| {
                                            (a.id == "desktop-input"
                                                && a.payload.get("command").and_then(Value::as_str)
                                                    == Some("focus-input"))
                                                || (a.id == "desktop-dictation"
                                                    && matches!(
                                                        a.payload
                                                            .get("command")
                                                            .and_then(Value::as_str),
                                                        Some("push-to-talk" | "dictation")
                                                    ))
                                        });
                                    if should_update_10 {
                                        if let Some(a10) = doc.editable.graph.actions.get_mut(id10)
                                        {
                                            a10.id = "desktop-new-project-chat".into();
                                            a10.name = "在项目中新建会话".into();
                                            a10.category = "Agent".into();
                                            a10.detail =
                                                "在当前或最近项目中新建会话（New Conversation in Project）"
                                                    .into();
                                            a10.payload =
                                                serde_json::to_value(ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "new-conversation-in-project".into(),
                                                })
                                                .map_err(|e| e.to_string())?;
                                        }
                                    }
                                }
                                if let Some(id11) = &aid11 {
                                    let should_update_11 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id11)
                                        .is_some_and(|a| {
                                            a.id == "desktop-dictation-r"
                                                && matches!(
                                                    a.payload
                                                        .get("command")
                                                        .and_then(Value::as_str),
                                                    Some("push-to-talk" | "dictation")
                                                )
                                        });
                                    if should_update_11 {
                                        if let Some(a11) = doc.editable.graph.actions.get_mut(id11)
                                        {
                                            a11.id = "desktop-dictation".into();
                                            a11.name = "按住说话 · 松开停止".into();
                                            a11.category = "Agent".into();
                                            a11.detail =
                                                "按住启动听写（Record Audio / Ctrl+M），松开自动停止"
                                                    .into();
                                            a11.payload =
                                                serde_json::to_value(ActionKind::AgentCommand {
                                                    adapter: "antigravity".into(),
                                                    command: "push-to-talk".into(),
                                                })
                                                .map_err(|e| e.to_string())?;
                                        }
                                    }
                                }
                                if let Some(id12) = &aid12 {
                                    let should_update_12 = doc
                                        .editable
                                        .graph
                                        .actions
                                        .get(id12)
                                        .is_some_and(|a| {
                                            a.id == "desktop-submit"
                                                && a.payload.get("command").and_then(Value::as_str)
                                                    == Some("submit")
                                        });
                                    if should_update_12 {
                                        if let Some(a12) = doc.editable.graph.actions.get_mut(id12)
                                        {
                                            a12.detail =
                                                "若听写激活则先停并确认停止，再聚焦输入区按 Cmd+Enter 提交"
                                                    .into();
                                        }
                                    }
                                }
                                Ok(())
                            })?;
                            }
                        }
                    }
                    if let Some(lid) = first_lid {
                        if profile_name == "Antigravity"
                            && antigravity_layer_needs_session_top_six_migration(
                                &self.document,
                                &lid,
                            )
                        {
                            for slot in 0..=5u32 {
                                self.unassign(&json!(pid), &json!(lid), slot)?;
                            }
                            for (slot, id, name, category, detail, kind) in
                                canonical_antigravity_session_top_six_assignments()
                            {
                                let action = crate::draft::Action {
                                    id: id.into(),
                                    name: name.into(),
                                    category: category.into(),
                                    detail: detail.into(),
                                    payload: serde_json::to_value(kind)
                                        .map_err(|e| e.to_string())?,
                                };
                                self.assign(&json!(pid), &json!(lid), slot, action)?;
                            }
                        }
                        if profile_name == "Antigravity"
                            && antigravity_layer_needs_side_panel_joystick_migration(
                                &self.document,
                                &lid,
                            )
                        {
                            for slot in 16..=19u32 {
                                self.unassign(&json!(pid), &json!(lid), slot)?;
                            }
                            let existing_hold = self
                                .document
                                .editable
                                .graph
                                .layers
                                .get(&lid)
                                .and_then(|l| l.control_settings.as_ref())
                                .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                                .and_then(|aid| self.document.editable.graph.actions.get(aid))
                                .cloned();
                            self.set_control_settings(
                                &pid,
                                &lid,
                                crate::control_settings::ControlSettings {
                                    joystick_mode: "logical_sectors".into(),
                                    active_sectors: 4,
                                    encoder_hold_action_id: None,
                                },
                            )?;
                            if let Some(hold_action) = existing_hold {
                                self.assign_encoder_hold(&json!(pid), &json!(lid), hold_action)?;
                            }
                            for (slot, id, name, category, detail, kind) in
                                canonical_antigravity_joystick_assignments()
                            {
                                let action = crate::draft::Action {
                                    id: id.into(),
                                    name: name.into(),
                                    category: category.into(),
                                    detail: detail.into(),
                                    payload: serde_json::to_value(kind)
                                        .map_err(|e| e.to_string())?,
                                };
                                self.assign(&json!(pid), &json!(lid), slot, action)?;
                            }
                            self.mutate(|doc| {
                                stamp_antigravity_starter_version(doc, &pid);
                                Ok(())
                            })?;
                        }
                        let grouping_migration_pending = ag_version_before
                            < ANTIGRAVITY_STARTER_VERSION_SIDEBAR_GROUPING_JOYSTICK;
                        if profile_name == "Antigravity"
                        && antigravity_layer_needs_sidebar_scroll_joystick_migration_with_pending(
                            &self.document,
                            &lid,
                            grouping_migration_pending,
                        )
                    {
                        let slot_aid = |doc: &LocalDocumentV2, slot: &str| -> Option<String> {
                            doc.editable
                                .graph
                                .layers
                                .get(&lid)?
                                .controls
                                .values()
                                .find(|b| b.logical_control == slot)
                                .and_then(|b| b.action_id.clone())
                        };
                        let aid16 = slot_aid(&self.document, "logical-16");
                        let aid18 = slot_aid(&self.document, "logical-18");
                        let joystick = canonical_antigravity_joystick_assignments();
                        self.mutate(|doc| {
                            if let Some(id16) = &aid16 {
                                if doc.editable.graph.actions.get(id16).is_some_and(|a| {
                                    is_unmodified_antigravity_scroll_up_slot16(a)
                                        || (grouping_migration_pending
                                            && is_unmodified_antigravity_sidebar_scroll_up_slot16(
                                                a,
                                            ))
                                }) {
                                    let (_, id, name, category, detail, kind) = &joystick[0];
                                    let new_action = crate::draft::Action {
                                        id: (*id).into(),
                                        name: (*name).into(),
                                        category: (*category).into(),
                                        detail: (*detail).into(),
                                        payload: serde_json::to_value(kind)
                                            .map_err(|e| e.to_string())?,
                                    };
                                    rebind_starter_slot_action(doc, &lid, "logical-16", new_action);
                                }
                            }
                            if let Some(id18) = &aid18 {
                                if doc.editable.graph.actions.get(id18).is_some_and(|a| {
                                    is_unmodified_antigravity_scroll_down_slot18(a)
                                        || (grouping_migration_pending
                                            && is_unmodified_antigravity_sidebar_scroll_down_slot18(
                                                a,
                                            ))
                                }) {
                                    let (_, id, name, category, detail, kind) = &joystick[2];
                                    let new_action = crate::draft::Action {
                                        id: (*id).into(),
                                        name: (*name).into(),
                                        category: (*category).into(),
                                        detail: (*detail).into(),
                                        payload: serde_json::to_value(kind)
                                            .map_err(|e| e.to_string())?,
                                    };
                                    rebind_starter_slot_action(doc, &lid, "logical-18", new_action);
                                }
                            }
                            stamp_antigravity_starter_version(doc, &pid);
                            Ok(())
                        })?;
                    }
                        if profile_name == "Antigravity"
                            && has_explicit_stale_antigravity_starter_version(&self.document, &pid)
                        {
                            self.mutate(|doc| {
                                stamp_antigravity_starter_version(doc, &pid);
                                Ok(())
                            })?;
                        }
                        if profile_name == LOCAL_CODEX_PROFILE_NAME {
                            if local_codex_layer_needs_copy_deeplink_slot7_migration(
                                &self.document,
                                &pid,
                                &lid,
                            ) {
                                let (_, id, name, category, detail, kind) =
                                    canonical_codex_copy_deeplink_slot7();
                                let new_action = crate::draft::Action {
                                    id: id.into(),
                                    name: name.into(),
                                    category: category.into(),
                                    detail: detail.into(),
                                    payload: serde_json::to_value(kind)
                                        .map_err(|e| e.to_string())?,
                                };
                                self.mutate(|doc| {
                                    rebind_starter_slot_action(doc, &lid, "logical-7", new_action);
                                    stamp_codex_starter_version(doc, &pid);
                                    if doc.editable.graph.layers.get(&lid).is_some_and(|layer| {
                                        layer_has_expected_starter_joystick(
                                            LOCAL_CODEX_PROFILE_NAME,
                                            layer,
                                        )
                                    }) {
                                        stamp_local_codex_starter_version(doc, &pid);
                                    }
                                    Ok(())
                                })?;
                            } else if has_explicit_stale_codex_starter_version(&self.document, &pid)
                            {
                                self.mutate(|doc| {
                                    stamp_codex_starter_version(doc, &pid);
                                    Ok(())
                                })?;
                            }
                        }
                        if coding_agent_layer_needs_cockpit_top_six_migration(
                            &self.document,
                            profile_name,
                            &lid,
                        ) {
                            for slot in 0..=5u32 {
                                self.unassign(&json!(pid), &json!(lid), slot)?;
                            }
                            let replacement_top_six: Vec<AgentAssignment> =
                                if profile_name == LOCAL_CODEX_PROFILE_NAME {
                                    canonical_codex_session_top_six_assignments().into()
                                } else {
                                    canonical_coding_agent_top_row_assignments().into()
                                };
                            for (slot, id, name, category, detail, kind) in replacement_top_six {
                                let action = crate::draft::Action {
                                    id: id.into(),
                                    name: name.into(),
                                    category: category.into(),
                                    detail: detail.into(),
                                    payload: serde_json::to_value(kind)
                                        .map_err(|e| e.to_string())?,
                                };
                                self.assign(&json!(pid), &json!(lid), slot, action)?;
                            }
                            let clear_preset_sectors =
                                self.document.editable.graph.layers.get(&lid).is_some_and(
                                    |layer| {
                                        layer.control_settings.as_ref().is_some_and(|cs| {
                                            cs.joystick_mode == "logical_sectors"
                                                && cs.active_sectors == 4
                                        }) && (16..=19u32).all(|slot| {
                                            let logical = format!("logical-{slot}");
                                            layer
                                                .controls
                                                .values()
                                                .find(|b| b.logical_control == logical)
                                                .and_then(|b| b.action_id.as_ref())
                                                .and_then(|aid| {
                                                    self.document.editable.graph.actions.get(aid)
                                                })
                                                .is_none_or(|a| {
                                                    a.id.starts_with("ag-")
                                                        || a.id.starts_with("navigate-")
                                                        || a.id.starts_with("desktop-")
                                                        || a.id.starts_with("codex-")
                                                        || a.id.starts_with("host-mouse-")
                                                })
                                        })
                                    },
                                );
                            if clear_preset_sectors {
                                for slot in 16..=19u32 {
                                    self.unassign(&json!(pid), &json!(lid), slot)?;
                                }
                                let existing_hold = self
                                    .document
                                    .editable
                                    .graph
                                    .layers
                                    .get(&lid)
                                    .and_then(|l| l.control_settings.as_ref())
                                    .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                                    .and_then(|aid| self.document.editable.graph.actions.get(aid))
                                    .cloned();
                                self.set_control_settings(
                                    &pid,
                                    &lid,
                                    crate::control_settings::ControlSettings {
                                        joystick_mode: "mouse".into(),
                                        active_sectors: 0,
                                        encoder_hold_action_id: None,
                                    },
                                )?;
                                if let Some(hold_action) = existing_hold {
                                    self.assign_encoder_hold(
                                        &json!(pid),
                                        &json!(lid),
                                        hold_action,
                                    )?;
                                }
                            }
                        }
                        if profile_name == LOCAL_CODEX_PROFILE_NAME
                            && local_codex_layer_needs_joystick_migration(
                                &self.document,
                                &pid,
                                &lid,
                            )
                        {
                            for slot in 16..=19u32 {
                                self.unassign(&json!(pid), &json!(lid), slot)?;
                            }
                            let existing_hold = self
                                .document
                                .editable
                                .graph
                                .layers
                                .get(&lid)
                                .and_then(|l| l.control_settings.as_ref())
                                .and_then(|cs| cs.encoder_hold_action_id.as_ref())
                                .and_then(|aid| self.document.editable.graph.actions.get(aid))
                                .cloned();
                            self.set_control_settings(
                                &pid,
                                &lid,
                                crate::control_settings::ControlSettings {
                                    joystick_mode: "logical_sectors".into(),
                                    active_sectors: 4,
                                    encoder_hold_action_id: None,
                                },
                            )?;
                            if let Some(hold_action) = existing_hold {
                                self.assign_encoder_hold(&json!(pid), &json!(lid), hold_action)?;
                            }
                            for (slot, id, name, category, detail, kind) in
                                canonical_codex_joystick_assignments()
                            {
                                let action = crate::draft::Action {
                                    id: id.into(),
                                    name: name.into(),
                                    category: category.into(),
                                    detail: detail.into(),
                                    payload: serde_json::to_value(kind)
                                        .map_err(|e| e.to_string())?,
                                };
                                self.assign(&json!(pid), &json!(lid), slot, action)?;
                            }
                            self.mutate(|doc| {
                                stamp_local_codex_starter_version(doc, &pid);
                                Ok(())
                            })?;
                        }
                        if coding_agent_layer_needs_encoder_migration(
                            &self.document,
                            profile_name,
                            &lid,
                        ) {
                            for (slot, id, name, category, detail, kind) in
                                canonical_encoder_model_picker_assignments()
                            {
                                let action = crate::draft::Action {
                                    id: id.into(),
                                    name: name.into(),
                                    category: category.into(),
                                    detail: detail.into(),
                                    payload: serde_json::to_value(kind)
                                        .map_err(|e| e.to_string())?,
                                };
                                self.assign(&json!(pid), &json!(lid), slot, action)?;
                            }
                            self.assign_encoder_hold(
                                &json!(pid),
                                &json!(lid),
                                canonical_encoder_hold_action(),
                            )?;
                        }
                    }
                    created_ids.push(pid);
                    continue;
                }
                let lid = p.layer_order[0].clone();
                self.mutate(|doc| {
                    let mut removed = std::collections::BTreeSet::new();
                    let layer = doc.editable.graph.layers.get_mut(&lid).unwrap();
                    if let Some(cs) = &mut layer.control_settings {
                        if let Some(hid) = cs.encoder_hold_action_id.take() {
                            removed.insert(hid);
                        }
                    }
                    for binding in layer.controls.values_mut() {
                        if let Some(id) = binding.action_id.take() {
                            removed.insert(id);
                        }
                    }
                    for id in removed {
                        if !doc.layer_references_action(&id)
                            && crate::multi::parent_references(doc, &id).is_empty()
                        {
                            doc.editable.graph.actions.remove(&id);
                            doc.editable.source_refs.remove(&id);
                        }
                    }
                    Ok(())
                })?;
                pid
            } else if let Some((profile, _)) =
                migrated_rex_id.as_ref().filter(|_| profile_name == "Rex")
            {
                profile.clone()
            } else {
                self.create_profile(profile_name)?
            };
            let lid = self.document.editable.graph.profiles[&pid].layer_order[0].clone();
            if is_native_oai_profile {
                self.mutate(|doc| {
                    let layer = doc
                        .editable
                        .graph
                        .layers
                        .get_mut(&lid)
                        .ok_or_else(|| "层不存在".to_owned())?;
                    layer.name = "ChatGPT".into();
                    layer.lighting = None;
                    layer.control_settings = None;
                    let old_control_ids = std::mem::take(&mut layer.control_order);
                    for cid in old_control_ids {
                        doc.editable.source_refs.remove(&cid);
                    }
                    layer.controls.clear();
                    for (slot, token) in crate::OFFICIAL_OAI_KEY_TOKENS
                        .iter()
                        .chain(crate::OFFICIAL_OAI_ENCODER_TOKENS.iter())
                        .enumerate()
                    {
                        let bid = crate::document::new_id();
                        layer.control_order.push(bid.clone());
                        layer.controls.insert(
                            bid,
                            crate::document::BindingNode {
                                logical_control: format!("logical-{slot}"),
                                original: serde_json::to_value(crate::Binding::Unknown(
                                    Value::String((*token).into()),
                                ))
                                .map_err(|e| e.to_string())?,
                                action_id: None,
                            },
                        );
                    }
                    Ok(())
                })?;
                created_ids.push(pid);
                continue;
            }
            let (joystick_mode, active_sectors) = starter_joystick_defaults(profile_name);
            self.set_control_settings(
                &pid,
                &lid,
                crate::control_settings::ControlSettings {
                    joystick_mode: joystick_mode.into(),
                    active_sectors,
                    encoder_hold_action_id: None,
                },
            )?;
            self.mutate(|doc| {
                if profile_name == "Rex" {
                    doc.editable.source_refs.insert(
                        pid.clone(),
                        json!({"kind":"starter-profile", "preset":"rex", "version":1}),
                    );
                }
                if profile_name == "Antigravity" {
                    stamp_antigravity_starter_version(doc, &pid);
                }
                if profile_name == LOCAL_CODEX_PROFILE_NAME {
                    stamp_codex_starter_version(doc, &pid);
                    stamp_local_codex_starter_version(doc, &pid);
                }
                let p = doc
                    .editable
                    .graph
                    .profiles
                    .get(&pid)
                    .ok_or_else(|| "配置不存在".to_owned())?;
                if !p.layer_order.iter().any(|id| id == &lid) {
                    return Err("层不属于所选配置".into());
                }
                if doc.is_protected_oai_layer(&lid) {
                    return Err("受保护宿主层（原生 OAI）不支持修改按键映射".into());
                }
                for (slot, id, name, category, detail, kind) in assignments {
                    let action = crate::draft::Action {
                        id: id.into(),
                        name: name.into(),
                        category: category.into(),
                        detail: detail.into(),
                        payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
                    };
                    action.validate()?;
                    let layer = doc
                        .editable
                        .graph
                        .layers
                        .get_mut(&lid)
                        .ok_or_else(|| "层不存在".to_owned())?;
                    let logical = format!("logical-{slot}");
                    let binding = layer
                        .controls
                        .values_mut()
                        .find(|b| b.logical_control == logical)
                        .ok_or_else(|| "控件不存在".to_owned())?;
                    if binding
                        .action_id
                        .as_ref()
                        .and_then(|aid| doc.editable.graph.actions.get(aid))
                        == Some(&action)
                    {
                        continue;
                    }
                    let new_aid = crate::document::new_id();
                    let old = binding.action_id.replace(new_aid.clone());
                    doc.editable.graph.actions.insert(new_aid, action);
                    if let Some(old) = old {
                        if !doc.editable.graph.actions.get(&old).is_some_and(|a| {
                            crate::macro_library::is_local_macro(a)
                                || crate::multi::is_local_multi(a)
                        }) && crate::multi::parent_references(doc, &old).is_empty()
                            && !doc.layer_references_action(&old)
                        {
                            doc.editable.graph.actions.remove(&old);
                            doc.editable.source_refs.remove(&old);
                        }
                    }
                }
                Ok(())
            })?;
            if is_coding_agent_model_picker_starter_profile(profile_name) {
                self.assign_encoder_hold(
                    &json!(pid),
                    &json!(lid),
                    canonical_encoder_hold_action(),
                )?;
            }
            created_ids.push(pid);
        }
        Ok(created_ids)
    }

    pub(super) fn install_cockpit(&mut self, profile_id: &str) -> Result<(String, String), String> {
        let pid = if profile_id.trim().is_empty() {
            self.document
                .editable
                .graph
                .profile_order
                .first()
                .cloned()
                .ok_or_else(|| "不存在可用的 Profile".to_owned())?
        } else if self
            .document
            .editable
            .graph
            .profiles
            .contains_key(profile_id)
        {
            profile_id.to_owned()
        } else {
            return Err("指定的 Profile 不存在".into());
        };
        let profile_name = self.document.editable.graph.profiles[&pid].name.clone();
        let adapter = match profile_name.as_str() {
            "Antigravity" => "antigravity",
            "DeepSeek Coder (DSH)" => "dsh-desktop",
            "Codex" => "codex",
            _ => "antigravity",
        };
        let existing_layer = self.document.editable.graph.profiles[&pid]
            .layer_order
            .iter()
            .find(|lid| {
                self.document
                    .editable
                    .graph
                    .layers
                    .get(*lid)
                    .is_some_and(|l| l.name == "四应用总控")
            })
            .cloned();
        let lid = match existing_layer {
            Some(lid) => lid,
            None => {
                let first_lid = self.document.editable.graph.profiles[&pid].layer_order[0].clone();
                if self.document.is_protected_oai_layer(&first_lid) {
                    self.create_layer(&pid, "四应用总控")?
                } else {
                    first_lid
                }
            }
        };
        self.set_control_settings(
            &pid,
            &lid,
            crate::control_settings::ControlSettings {
                joystick_mode: "mouse".into(),
                active_sectors: 0,
                encoder_hold_action_id: None,
            },
        )?;
        let assignments = [
            (
                0u32,
                "cockpit-slot-0",
                "四应用槽位 1 · AG00",
                "四应用总控",
                "直跳或长按绑定第 1 个跨应用活跃会话槽位",
                ActionKind::AgentCommand {
                    adapter: "four-app".into(),
                    command: "slot-open:0".into(),
                },
            ),
            (
                1,
                "cockpit-slot-1",
                "四应用槽位 2 · AG01",
                "四应用总控",
                "直跳或长按绑定第 2 个跨应用活跃会话槽位",
                ActionKind::AgentCommand {
                    adapter: "four-app".into(),
                    command: "slot-open:1".into(),
                },
            ),
            (
                2,
                "cockpit-slot-2",
                "四应用槽位 3 · AG02",
                "四应用总控",
                "直跳或长按绑定第 3 个跨应用活跃会话槽位",
                ActionKind::AgentCommand {
                    adapter: "four-app".into(),
                    command: "slot-open:2".into(),
                },
            ),
            (
                3,
                "cockpit-slot-3",
                "四应用槽位 4 · AG03",
                "四应用总控",
                "直跳或长按绑定第 4 个跨应用活跃会话槽位",
                ActionKind::AgentCommand {
                    adapter: "four-app".into(),
                    command: "slot-open:3".into(),
                },
            ),
            (
                4,
                "cockpit-slot-4",
                "四应用槽位 5 · AG04",
                "四应用总控",
                "直跳或长按绑定第 5 个跨应用活跃会话槽位",
                ActionKind::AgentCommand {
                    adapter: "four-app".into(),
                    command: "slot-open:4".into(),
                },
            ),
            (
                5,
                "cockpit-slot-5",
                "四应用槽位 6 · AG05",
                "四应用总控",
                "直跳或长按绑定第 6 个跨应用活跃会话槽位",
                ActionKind::AgentCommand {
                    adapter: "four-app".into(),
                    command: "slot-open:5".into(),
                },
            ),
            (
                6,
                "cockpit-attention",
                "四应用全局待办跳转 · AG06",
                "四应用总控",
                "一键切到最高优先级待关注会话",
                ActionKind::AgentCommand {
                    adapter: "four-app".into(),
                    command: "four-app-attention".into(),
                },
            ),
            (
                7,
                "cockpit-approve",
                "审批通过 · AG07",
                "四应用总控",
                "批准当前或最高优先级待决交互请求",
                ActionKind::AgentCommand {
                    adapter: "host".into(),
                    command: "approve".into(),
                },
            ),
            (
                8,
                "cockpit-deny",
                "审批拒绝 · AG08",
                "四应用总控",
                "拒绝当前或最高优先级待决交互请求",
                ActionKind::AgentCommand {
                    adapter: "host".into(),
                    command: "deny".into(),
                },
            ),
            (
                9,
                "cockpit-new-or-stop",
                "新建或停止会话 · AG09",
                "四应用总控",
                "运行中则停止当前生成，空闲或冷启动则新建会话",
                ActionKind::AgentCommand {
                    adapter: "host".into(),
                    command: "new-or-stop".into(),
                },
            ),
            (
                10,
                "cockpit-ptt-left",
                "按住语音 · AG10 (2U 左)",
                "四应用总控",
                "2U 宽键按住说话，松开自动停止听写",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "push-to-talk".into(),
                },
            ),
            (
                11,
                "cockpit-ptt-right",
                "按住语音 · AG11 (2U 右)",
                "四应用总控",
                "2U 宽键按住说话，松开自动停止听写",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "push-to-talk".into(),
                },
            ),
            (
                12,
                "cockpit-submit",
                "停止听写并提交 · AG12",
                "四应用总控",
                "先停活跃听写再聚焦输入区回车提交",
                ActionKind::AgentCommand {
                    adapter: "host".into(),
                    command: "submit".into(),
                },
            ),
            (
                13,
                "cockpit-dial-ccw",
                "旋钮逆时针 · 向上滚屏",
                "四应用总控",
                "平滑向上滚动当前对话消息区",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "scroll-up".into(),
                },
            ),
            (
                14,
                "cockpit-dial-cw",
                "旋钮顺时针 · 向下滚屏",
                "四应用总控",
                "平滑向下滚动当前对话消息区",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "scroll-down".into(),
                },
            ),
            (
                15,
                "cockpit-dial-click",
                "旋钮按压 · 跳到底部",
                "四应用总控",
                "一键跳回当前对话流最底部",
                ActionKind::AgentCommand {
                    adapter: adapter.into(),
                    command: "scroll-to-bottom".into(),
                },
            ),
        ];
        for (slot, id, name, category, detail, kind) in assignments {
            let action = crate::draft::Action {
                id: id.into(),
                name: name.into(),
                category: category.into(),
                detail: detail.into(),
                payload: serde_json::to_value(kind).map_err(|e| e.to_string())?,
            };
            self.assign(&json!(pid), &json!(lid), slot, action)?;
        }
        Ok((pid, lid))
    }
}
