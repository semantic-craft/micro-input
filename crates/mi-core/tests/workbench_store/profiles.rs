use super::*;

#[test]
fn canonical_sidebar_profiles_preserve_strict_order_and_idempotent_ready_status() {
    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();

    assert!(
        store.has_all_desktop_agent_presets(),
        "initial isolated store must install all 6 canonical desktop agent presets"
    );

    let expected_display_names = [
        "Antigravity",
        "Codex",
        "Deepseek Harness",
        "Rex",
        "Cursor",
        "其他软件",
    ];
    let actual_display_names: Vec<&str> = store
        .sidebar_rows()
        .iter()
        .map(|row| row.display_name.as_str())
        .collect();
    assert_eq!(actual_display_names, expected_display_names);

    let expected_raw_names = [
        "Antigravity",
        mi_model::preset::LOCAL_CODEX_PROFILE_NAME,
        "DeepSeek Coder (DSH)",
        "Rex",
        "Cursor",
        "其他软件",
    ];
    let actual_raw_names: Vec<&str> = store
        .sidebar_rows()
        .iter()
        .map(|row| row.raw_name.as_str())
        .collect();
    assert_eq!(actual_raw_names, expected_raw_names);

    for (idx, agent) in CanonicalAgent::ALL.iter().enumerate() {
        assert_eq!(agent.rank(), idx);
        assert_eq!(agent.display_name(), expected_display_names[idx]);
    }

    let rev_before = store.projection().document_revision;
    store.set_status_message("已就绪");
    store.prepare_desktop_profiles().unwrap();
    assert_eq!(
        store.status_message(),
        "已就绪",
        "prepare_desktop_profiles must be idempotent and never clobber ready status when all 6 presets exist"
    );
    assert_eq!(store.projection().document_revision, rev_before);
    assert_eq!(
        store.projection().header.engine_version,
        env!("CARGO_PKG_VERSION")
    );
}

fn restore_previous_local_codex_starter(store: &mut WorkbenchStore) -> (String, String) {
    use mi_model::draft::Action;
    use serde_json::json;

    let (pid, profile) = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, profile)| profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
        .unwrap();
    let pid = pid.clone();
    let lid = profile.layer_order[0].clone();
    store.document_store.update(|draft| {
        for slot in 0..=12 {
            draft.unassign(&json!(pid), &json!(lid), slot)?;
        }
        for (slot, id, name, category, detail, payload) in [
            (0, "desktop-open", "打开 / 聚焦应用", "应用", "com.openai.codex",
                json!({"type":"open_app", "bundle_id":"com.openai.codex"})),
            (1, "desktop-input", "聚焦当前输入框", "Agent", "com.openai.codex",
                json!({"type":"agent_command", "adapter":"codex", "command":"focus-input"})),
            (2, "desktop-search", "搜索任务", "Agent", "com.openai.codex",
                json!({"type":"agent_command", "adapter":"codex", "command":"search"})),
            (4, "desktop-model", "选择模型", "Agent", "目标应用的原生控件；未提供时明确提示",
                json!({"type":"shortcut", "key":"M", "modifiers":["control", "shift"], "target":"com.openai.codex"})),
            (5, "desktop-effort", "调整思考力度", "Agent", "目标应用的原生控件；未提供时明确提示",
                json!({"type":"shortcut", "key":"M", "modifiers":["control", "shift"], "target":"com.openai.codex"})),
            (6, "desktop-dictation", "按住说话 · 松开停止", "Agent", "目标应用的原生控件；未提供时明确提示",
                json!({"type":"agent_command", "adapter":"codex", "command":"push-to-talk"})),
            (7, "desktop-browser", "打开内置浏览器", "Agent", "目标应用的原生控件；未提供时明确提示",
                json!({"type":"shortcut", "key":"T", "modifiers":["command"], "target":"com.openai.codex"})),
            (8, "desktop-terminal", "打开终端面板", "Agent", "目标应用的原生控件；未提供时明确提示",
                json!({"type":"shortcut", "key":"`", "modifiers":["control"], "target":"com.openai.codex"})),
        ] {
            draft.assign(&json!(pid), &json!(lid), slot, Action {
                id: id.into(), name: name.into(), category: category.into(),
                detail: detail.into(), payload,
            })?;
        }
        Ok(())
    }).unwrap();
    (pid, lid)
}

#[test]
fn opening_saved_desktop_presets_migrates_unchanged_local_codex_once() {
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let (pid, lid) = restore_previous_local_codex_starter(&mut store);
    let doc = &store.document_store.draft.document;
    let native = doc
        .editable
        .graph
        .profiles
        .values()
        .find(|p| p.name == "Codex")
        .unwrap();
    let native_lid = native.layer_order[0].clone();
    let native_before = serde_json::to_value(&doc.editable.graph.layers[&native_lid]).unwrap();
    let revision_before = store.document_store.draft.revision;
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    assert!(
        reopened
            .document_store
            .draft
            .document
            .editable
            .graph
            .profiles[&pid]
            .layer_order
            == [lid]
    );
    assert_eq!(reopened.document_store.draft.revision, revision_before + 1);
    let doc = &reopened.document_store.draft.document;
    assert_eq!(
        serde_json::to_value(&doc.editable.graph.layers[&native_lid]).unwrap(),
        native_before
    );
    for slot in 0..6u32 {
        assert_eq!(
            resolve_host_action(doc, Some(&pid), &format!("AG{slot:02}"), true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "four-app".into(),
                command: format!("slot-open:{slot}"),
            })
        );
    }
    for (slot, command) in [
        (6, "live-voice"),
        (7, "copy-deeplink"),
        (8, "side-chat"),
        (9, "cycle-workspace-layout"),
        (10, "new-chat"),
        (11, "toggle-dictation"),
        (12, "submit"),
    ] {
        assert_eq!(
            resolve_host_action(doc, Some(&pid), &format!("AG{slot:02}"), true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: command.into()
            })
        );
    }
    let migrated_bytes = std::fs::read(temp.path().join("workbench.json")).unwrap();
    let migrated_revision = reopened.document_store.draft.revision;
    reopened.set_status_message("已就绪");
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.status_message(), "已就绪");
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    drop(reopened);

    let reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        migrated_bytes
    );
}

fn restore_r26_local_codex_starter(store: &mut WorkbenchStore) -> (String, String) {
    use mi_model::draft::Action;
    use serde_json::json;

    let (pid, profile) = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, profile)| profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
        .unwrap();
    let pid = pid.clone();
    let lid = profile.layer_order[0].clone();
    store
        .document_store
        .update(|draft| {
            for slot in 0..=5 {
                draft.unassign(&json!(pid), &json!(lid), slot)?;
                draft.assign(
                    &json!(pid),
                    &json!(lid),
                    slot,
                    Action {
                        id: format!("slot-open-{slot}"),
                        name: format!("会话 {}", slot + 1),
                        category: "Codex 会话".into(),
                        detail: "切换并回读对应状态的 Codex 会话".into(),
                        payload: json!({
                            "type": "agent_command",
                            "adapter": "four-app",
                            "command": format!("slot-open:{slot}")
                        }),
                    },
                )?;
            }
            for slot in [7, 8, 9, 10] {
                draft.unassign(&json!(pid), &json!(lid), slot)?;
            }
            for (slot, id, name, detail, command) in [
                (
                    7,
                    "desktop-input",
                    "聚焦当前输入框",
                    "com.openai.codex",
                    "focus-input",
                ),
                (
                    8,
                    "desktop-terminal",
                    "显示 / 隐藏终端",
                    "显示或隐藏终端（Ctrl+`）",
                    "terminal",
                ),
                (
                    9,
                    "desktop-workspace-layout",
                    "轮换工作区布局",
                    "轮换完整视图、分屏与隐藏标签页（Cmd+Shift+B）",
                    "cycle-workspace-layout",
                ),
                (
                    10,
                    "desktop-new",
                    "新建聊天",
                    "新建聊天（Cmd+N）",
                    "new-chat",
                ),
            ] {
                draft.assign(
                    &json!(pid),
                    &json!(lid),
                    slot,
                    Action {
                        id: id.into(),
                        name: name.into(),
                        category: "Agent".into(),
                        detail: detail.into(),
                        payload: json!({"type": "agent_command", "adapter": "codex", "command": command}),
                    },
                )?;
            }
            Ok(())
        })
        .unwrap();
    (pid, lid)
}

#[test]
fn opening_saved_r26_desktop_presets_migrates_unchanged_codex_and_preserves_custom_edits() {
    use mi_model::draft::Action;
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let (pid, _lid) = restore_r26_local_codex_starter(&mut store);
    let revision_before = store.document_store.draft.revision;
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    assert_eq!(reopened.document_store.draft.revision, revision_before + 1);
    let doc = &reopened.document_store.draft.document;
    for (slot, command) in [
        (6, "live-voice"),
        (7, "copy-deeplink"),
        (8, "side-chat"),
        (9, "cycle-workspace-layout"),
        (10, "new-chat"),
        (11, "toggle-dictation"),
        (12, "submit"),
    ] {
        assert_eq!(
            resolve_host_action(doc, Some(&pid), &format!("AG{slot:02}"), true),
            Some(ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: command.into()
            })
        );
    }
    let migrated_bytes = std::fs::read(temp.path().join("workbench.json")).unwrap();
    let migrated_revision = reopened.document_store.draft.revision;
    reopened.set_status_message("已就绪");
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.status_message(), "已就绪");
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    drop(reopened);

    let reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        migrated_bytes
    );

    let temp_custom = TempDir::new().unwrap();
    let mut store_custom = WorkbenchStore::open_isolated(temp_custom.path()).unwrap();
    let (cpid, clid) = restore_r26_local_codex_starter(&mut store_custom);
    store_custom
        .document_store
        .update(|draft| {
            draft.assign(
                &json!(cpid),
                &json!(clid),
                8,
                Action {
                    id: "custom-slot-8".into(),
                    name: "自定义 Slot 8".into(),
                    category: "快捷键".into(),
                    detail: "custom slot 8".into(),
                    payload: json!({
                        "type": "shortcut",
                        "key": "K",
                        "modifiers": ["command"],
                        "target": "com.openai.codex"
                    }),
                },
            )
        })
        .unwrap();
    let custom_before = serde_json::to_vec(&store_custom.document_store.draft.document).unwrap();
    std::fs::write(temp_custom.path().join("workbench.json"), &custom_before).unwrap();
    let custom_rev = store_custom.document_store.draft.revision;
    drop(store_custom);

    let mut reopened_custom = WorkbenchStore::open_isolated(temp_custom.path()).unwrap();
    assert!(reopened_custom.has_all_desktop_agent_presets());
    reopened_custom.set_status_message("已就绪");
    reopened_custom.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened_custom.status_message(), "已就绪");
    assert_eq!(reopened_custom.document_store.draft.revision, custom_rev);
    assert_eq!(
        std::fs::read(temp_custom.path().join("workbench.json")).unwrap(),
        custom_before
    );
}

#[test]
fn opening_saved_v0152_desktop_presets_migrates_codex_slot8_to_side_chat_and_preserves_custom() {
    use mi_model::draft::Action;
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let (pid, lid) = {
        let doc = &store.document_store.draft.document;
        let (pid, profile) = doc
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
            .unwrap();
        (pid.clone(), profile.layer_order[0].clone())
    };
    store
        .document_store
        .update(|draft| {
            draft.assign(
                &json!(pid),
                &json!(lid),
                8,
                Action {
                    id: "desktop-new-tab".into(),
                    name: "新建标签页".into(),
                    category: "Agent".into(),
                    detail: "在当前窗口新建标签页（Cmd+T）".into(),
                    payload: json!({
                        "type": "agent_command",
                        "adapter": "codex",
                        "command": "new-tab"
                    }),
                },
            )
        })
        .unwrap();
    let revision_before = store.document_store.draft.revision;
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    assert_eq!(reopened.document_store.draft.revision, revision_before + 1);
    assert_eq!(
        resolve_host_action(
            &reopened.document_store.draft.document,
            Some(&pid),
            "AG08",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "side-chat".into(),
        })
    );
    {
        let doc = &reopened.document_store.draft.document;
        let layer = &doc.editable.graph.layers[&lid];
        let aid8 = layer
            .controls
            .values()
            .find(|b| b.logical_control == "logical-8")
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        let action8 = &doc.editable.graph.actions[aid8];
        assert_eq!(action8.id, "desktop-side-chat");
        assert_eq!(action8.name, "打开 Side Chat");
        assert_eq!(action8.detail, "打开 Codex Side Chat 侧栏（Option+Cmd+S）");
    }
    let migrated_bytes = std::fs::read(temp.path().join("workbench.json")).unwrap();
    let migrated_revision = reopened.document_store.draft.revision;
    reopened.set_status_message("已就绪");
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.status_message(), "已就绪");
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    drop(reopened);

    let reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        migrated_bytes
    );

    let temp_custom = TempDir::new().unwrap();
    let mut store_custom = WorkbenchStore::open_isolated(temp_custom.path()).unwrap();
    let (cpid, clid) = {
        let doc = &store_custom.document_store.draft.document;
        let (pid, profile) = doc
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
            .unwrap();
        (pid.clone(), profile.layer_order[0].clone())
    };
    store_custom
        .document_store
        .update(|draft| {
            draft.assign(
                &json!(cpid),
                &json!(clid),
                8,
                Action {
                    id: "custom-codex-slot-8".into(),
                    name: "自定义 Codex Slot 8".into(),
                    category: "快捷键".into(),
                    detail: "custom codex slot 8".into(),
                    payload: json!({
                        "type": "shortcut",
                        "key": "K",
                        "modifiers": ["command"],
                        "target": "com.openai.codex"
                    }),
                },
            )
        })
        .unwrap();
    let custom_before = serde_json::to_vec(&store_custom.document_store.draft.document).unwrap();
    std::fs::write(temp_custom.path().join("workbench.json"), &custom_before).unwrap();
    let custom_rev = store_custom.document_store.draft.revision;
    drop(store_custom);

    let mut reopened_custom = WorkbenchStore::open_isolated(temp_custom.path()).unwrap();
    assert!(reopened_custom.has_all_desktop_agent_presets());
    reopened_custom.set_status_message("已就绪");
    reopened_custom.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened_custom.status_message(), "已就绪");
    assert_eq!(reopened_custom.document_store.draft.revision, custom_rev);
    assert_eq!(
        std::fs::read(temp_custom.path().join("workbench.json")).unwrap(),
        custom_before
    );
    assert_eq!(
        resolve_host_action(
            &reopened_custom.document_store.draft.document,
            Some(&cpid),
            "AG08",
            true
        ),
        Some(ResolvedHostAction::Shortcut {
            key: "K".into(),
            key_code: 0x28,
            modifiers: vec!["command".into()],
            target_bundle_id: Some("com.openai.codex".into()),
        })
    );
}

#[test]
fn opening_saved_desktop_presets_migrates_unchanged_antigravity_slot8_to_browser() {
    use mi_model::draft::Action;
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let (ag_pid, ag_lid) = {
        let doc = &store.document_store.draft.document;
        let (pid, profile) = doc
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == "Antigravity")
            .unwrap();
        (pid.clone(), profile.layer_order[0].clone())
    };
    store
        .document_store
        .update(|draft| {
            draft.assign(
                &json!(ag_pid),
                &json!(ag_lid),
                8,
                Action {
                    id: "desktop-terminal".into(),
                    name: "打开终端面板".into(),
                    category: "Agent".into(),
                    detail: "切换底部终端面板（Cmd+J 或原生控件）".into(),
                    payload: json!({
                        "type": "agent_command",
                        "adapter": "antigravity",
                        "command": "terminal"
                    }),
                },
            )
        })
        .unwrap();
    let revision_before = store.document_store.draft.revision;
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    assert_eq!(reopened.document_store.draft.revision, revision_before + 1);
    assert_eq!(
        resolve_host_action(
            &reopened.document_store.draft.document,
            Some(&ag_pid),
            "AG08",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "browser".into(),
        })
    );
    let migrated_bytes = std::fs::read(temp.path().join("workbench.json")).unwrap();
    let migrated_revision = reopened.document_store.draft.revision;
    reopened.set_status_message("已就绪");
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.status_message(), "已就绪");
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    drop(reopened);

    let reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        migrated_bytes
    );
}

#[test]
fn opening_saved_desktop_presets_migrates_antigravity_slot9_isolated_and_preserves_customized() {
    use mi_model::draft::Action;
    use mi_model::host_router::{resolve_host_action, ResolvedHostAction};
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let (ag_pid, ag_lid) = {
        let doc = &store.document_store.draft.document;
        let (pid, profile) = doc
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == "Antigravity")
            .unwrap();
        (pid.clone(), profile.layer_order[0].clone())
    };
    let mut shared_aid = String::new();
    store
        .document_store
        .update(|draft| {
            draft.assign(
                &json!(ag_pid),
                &json!(ag_lid),
                9,
                Action {
                    id: "desktop-split".into(),
                    name: "快速向右分栏".into(),
                    category: "Agent".into(),
                    detail: "将当前会话向右分栏（Cmd+D）".into(),
                    payload: json!({
                        "type": "agent_command",
                        "adapter": "antigravity",
                        "command": "split-right"
                    }),
                },
            )?;
            let layer = &draft.document.editable.graph.layers[&ag_lid];
            shared_aid = layer
                .controls
                .values()
                .find(|b| b.logical_control == "logical-9")
                .and_then(|b| b.action_id.as_ref())
                .unwrap()
                .clone();
            let bid12 = layer
                .controls
                .iter()
                .find(|(_, b)| b.logical_control == "logical-12")
                .map(|(bid, _)| bid.clone())
                .unwrap();
            draft.bind_existing_action(&ag_pid, &ag_lid, &bid12, Some(&shared_aid))
        })
        .unwrap();
    let revision_before = store.document_store.draft.revision;
    std::fs::write(
        temp.path().join("workbench.json"),
        serde_json::to_vec(&store.document_store.draft.document).unwrap(),
    )
    .unwrap();
    drop(store);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    assert_eq!(reopened.document_store.draft.revision, revision_before + 1);
    assert_eq!(
        resolve_host_action(
            &reopened.document_store.draft.document,
            Some(&ag_pid),
            "AG09",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "side-question".into(),
        })
    );
    assert_eq!(
        resolve_host_action(
            &reopened.document_store.draft.document,
            Some(&ag_pid),
            "AG12",
            true
        ),
        Some(ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "split-right".into(),
        })
    );
    {
        let doc = &reopened.document_store.draft.document;
        let layer = &doc.editable.graph.layers[&ag_lid];
        let new_aid9 = layer
            .controls
            .values()
            .find(|b| b.logical_control == "logical-9")
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        let aid12 = layer
            .controls
            .values()
            .find(|b| b.logical_control == "logical-12")
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        assert_ne!(new_aid9, &shared_aid);
        assert_eq!(aid12, &shared_aid);
        assert_eq!(
            doc.editable.graph.actions[new_aid9].id,
            "desktop-side-question"
        );
        assert_eq!(doc.editable.graph.actions[aid12].id, "desktop-split");
        assert_eq!(doc.editable.graph.actions[aid12].name, "快速向右分栏");
    }
    let migrated_bytes = std::fs::read(temp.path().join("workbench.json")).unwrap();
    let migrated_revision = reopened.document_store.draft.revision;
    reopened.set_status_message("已就绪");
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.status_message(), "已就绪");
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    drop(reopened);

    let reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert_eq!(reopened.document_store.draft.revision, migrated_revision);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        migrated_bytes
    );
    drop(reopened);

    for (action_name, adapter) in [("我的向右分栏", "antigravity"), ("快速向右分栏", "codex")]
    {
        let custom_temp = TempDir::new().unwrap();
        let mut custom_store = WorkbenchStore::open_isolated(custom_temp.path()).unwrap();
        let (custom_pid, custom_lid) = {
            let doc = &custom_store.document_store.draft.document;
            let (pid, profile) = doc
                .editable
                .graph
                .profiles
                .iter()
                .find(|(_, profile)| profile.name == "Antigravity")
                .unwrap();
            (pid.clone(), profile.layer_order[0].clone())
        };
        custom_store
            .document_store
            .update(|draft| {
                draft.assign(
                    &json!(custom_pid),
                    &json!(custom_lid),
                    9,
                    Action {
                        id: "desktop-split".into(),
                        name: action_name.into(),
                        category: "Agent".into(),
                        detail: "custom split".into(),
                        payload: json!({
                            "type": "agent_command",
                            "adapter": adapter,
                            "command": "split-right"
                        }),
                    },
                )
            })
            .unwrap();
        let before = serde_json::to_vec(&custom_store.document_store.draft.document).unwrap();
        let custom_rev = custom_store.document_store.draft.revision;
        std::fs::write(custom_temp.path().join("workbench.json"), &before).unwrap();
        drop(custom_store);

        let mut custom_reopened = WorkbenchStore::open_isolated(custom_temp.path()).unwrap();
        assert!(custom_reopened.has_all_desktop_agent_presets());
        custom_reopened.set_status_message("已就绪");
        custom_reopened.prepare_desktop_profiles().unwrap();
        assert_eq!(custom_reopened.status_message(), "已就绪");
        assert_eq!(custom_reopened.document_store.draft.revision, custom_rev);
        assert_eq!(
            std::fs::read(custom_temp.path().join("workbench.json")).unwrap(),
            before
        );
        assert_eq!(
            resolve_host_action(
                &custom_reopened.document_store.draft.document,
                Some(&custom_pid),
                "AG09",
                true
            ),
            Some(ResolvedHostAction::AgentCommand {
                adapter: adapter.into(),
                command: "split-right".into(),
            })
        );
    }
}

#[test]
fn opening_saved_customized_local_codex_preserves_document_and_ready_status() {
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let (pid, lid) = restore_previous_local_codex_starter(&mut store);
    store.document_store.update(|draft| {
        draft.assign(&json!(pid), &json!(lid), 7, mi_model::draft::Action {
            id: "custom-codex-shortcut".into(), name: "我的快捷键".into(),
            category: "快捷键".into(), detail: "custom".into(),
            payload: json!({"type":"shortcut", "key":"X", "modifiers":["command"], "target":"com.openai.codex"}),
        })
    }).unwrap();
    let before = serde_json::to_vec(&store.document_store.draft.document).unwrap();
    std::fs::write(temp.path().join("workbench.json"), &before).unwrap();
    let revision_before = store.document_store.draft.revision;
    drop(store);

    let mut reopened = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(reopened.has_all_desktop_agent_presets());
    reopened.set_status_message("已就绪");
    reopened.prepare_desktop_profiles().unwrap();
    assert_eq!(reopened.status_message(), "已就绪");
    assert_eq!(reopened.document_store.draft.revision, revision_before);
    assert_eq!(
        std::fs::read(temp.path().join("workbench.json")).unwrap(),
        before
    );
}

#[test]
fn retiring_cindy_keeps_a_saved_custom_profile() {
    use mi_model::storage::DocumentStore;
    use serde_json::json;

    let temp = TempDir::new().unwrap();
    let mut saved = DocumentStore::default();
    saved.open(temp.path().join("workbench.json")).unwrap();
    let mut custom_id = String::new();
    saved
        .update(|draft| {
            custom_id = draft.create_profile("Cindy")?;
            let layer_id =
                draft.document.editable.graph.profiles[&custom_id].layer_order[0].clone();
            draft.assign(
                &json!(custom_id),
                &json!(layer_id),
                0,
                mi_model::draft::Action {
                    id: "my-cindy-shortcut".into(),
                    name: "My shortcut".into(),
                    category: "快捷键".into(),
                    detail: String::new(),
                    payload: json!({
                        "type": "shortcut", "key": "k", "modifiers": ["command"],
                        "target": "com.xd.cindy"
                    }),
                },
            )
        })
        .unwrap();
    let layer_id = saved.draft.document.editable.graph.profiles[&custom_id].layer_order[0].clone();
    let original_layer = saved.draft.document.editable.graph.layers[&layer_id].clone();
    saved
        .update_routing(
            serde_json::from_value(json!({
                "document_id": saved.draft.document_id,
                "document_revision": saved.draft.revision,
                "host_state_revision": saved.host_revision(),
                "operation": { "kind": "select", "profile_id": custom_id }
            }))
            .unwrap(),
        )
        .unwrap();

    let mut upgraded = WorkbenchStore::open_isolated(temp.path()).unwrap();
    assert!(
        upgraded.document_store.draft.document.editable.graph.layers[&layer_id] == original_layer
    );
    assert_eq!(
        upgraded.document_store.host_active_profile_id().as_deref(),
        Some(custom_id.as_str())
    );
    let revision = upgraded.document_store.draft.revision;
    upgraded.prepare_desktop_profiles().unwrap();
    assert_eq!(upgraded.document_store.draft.revision, revision);
}

#[test]
fn foreground_app_changes_never_switch_active_host_profile_or_write_disk() {
    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();

    let rex_id = store
        .sidebar_rows()
        .iter()
        .find(|row| row.canonical_agent == Some(CanonicalAgent::Rex))
        .unwrap()
        .profile_id
        .clone();
    store
        .dispatch_sidebar_action(SidebarAction::SelectProfile(rex_id.clone()))
        .unwrap();
    assert_eq!(
        store.projection().sidebar.selected_display_name.as_deref(),
        Some("Rex")
    );
    assert_eq!(store.active_host_profile_id(), Some(rex_id.clone()));

    let host_rev_before = store.projection().host_revision;
    let doc_rev_before = store.projection().document_revision;
    for bundle in [
        "com.deepseek.dsh",
        "com.apple.Safari",
        "com.google.antigravity",
    ] {
        assert!(
            !store.foreground_changed(Some(bundle)),
            "foreground switch to {bundle} must never auto-switch host profile"
        );
        assert_eq!(store.projection().host_revision, host_rev_before);
        assert_eq!(store.projection().document_revision, doc_rev_before);
        assert_eq!(
            store.projection().sidebar.selected_display_name.as_deref(),
            Some("Rex")
        );
        assert_eq!(store.active_host_profile_id(), Some(rex_id.clone()));
    }
}

#[test]
fn custom_profiles_filter_crud_undo_redo_and_preset_roundtrip_work_without_ffi() {
    let temp = TempDir::new().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();

    store
        .apply_profile_command(ProfileCommand::Create {
            name: "我的实验配置".to_string(),
        })
        .unwrap();
    assert!(
        store.projection().sidebar.show_other_profiles,
        "creating a custom profile must automatically reveal non-canonical profiles"
    );
    let custom_id = store
        .sidebar_rows()
        .iter()
        .find(|row| row.raw_name == "我的实验配置")
        .unwrap()
        .profile_id
        .clone();

    store.set_show_other_profiles(false);
    assert!(!store
        .sidebar_rows()
        .iter()
        .any(|row| row.profile_id == custom_id));
    store.set_show_other_profiles(true);
    assert!(store
        .sidebar_rows()
        .iter()
        .any(|row| row.profile_id == custom_id));

    store
        .apply_profile_command(ProfileCommand::Rename {
            profile_id: custom_id.clone(),
            name: "已重命名配置".to_string(),
        })
        .unwrap();
    assert!(store
        .sidebar_rows()
        .iter()
        .any(|row| row.profile_id == custom_id && row.display_name == "已重命名配置"));

    store.dispatch_header_action(HeaderAction::Undo).unwrap();
    assert!(store
        .sidebar_rows()
        .iter()
        .any(|row| row.profile_id == custom_id && row.display_name == "我的实验配置"));

    store.dispatch_header_action(HeaderAction::Redo).unwrap();
    assert!(store
        .sidebar_rows()
        .iter()
        .any(|row| row.profile_id == custom_id && row.display_name == "已重命名配置"));

    let exported = store
        .apply_backup_command(BackupCommand::ExportPreset {
            profile_id: Some(custom_id.clone()),
            layer_id: None,
        })
        .unwrap()
        .unwrap();
    assert!(exported.contains("已重命名配置"));

    store
        .apply_profile_command(ProfileCommand::Delete {
            profile_id: custom_id.clone(),
        })
        .unwrap();
    assert!(!store
        .sidebar_rows()
        .iter()
        .any(|row| row.profile_id == custom_id));

    store
        .apply_backup_command(BackupCommand::ImportPreset { text: exported })
        .unwrap();
    assert!(store.has_all_desktop_agent_presets());
}
