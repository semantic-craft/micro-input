use super::*;

#[test]
fn agent_presets_and_paseo_actions_round_trip_across_all_export_scopes() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    assert_eq!(ids.len(), 7);

    let ag_pid = ids[0].clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();
    d.set_control_settings(
        &ag_pid,
        &ag_lid,
        mi_model::control_settings::ControlSettings {
            joystick_mode: "logical_sectors".into(),
            active_sectors: 4,
            encoder_hold_action_id: None,
        },
    )
    .unwrap();
    let catalog = mi_model::draft::actions();
    let find_cat = |id: &str| catalog.iter().find(|a| a.id == id).unwrap().clone();
    for (slot, action_id) in [
        (9, "navigate-back"),
        (10, "navigate-forward"),
        (12, "agent-submit"),
        (16, "prompt-continue"),
        (17, "prompt-test"),
        (18, "prompt-review"),
        (19, "prompt-summary"),
    ] {
        d.assign(&json!(ag_pid), &json!(ag_lid), slot, find_cat(action_id))
            .unwrap();
    }

    let doc_text = preset::export(&d, None, None).unwrap();
    let doc_imported = preset::import(&doc_text).unwrap();
    assert_eq!(doc_imported.config.profiles.len(), 7);
    let imported_ag_pid = doc_imported
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == "Antigravity")
        .unwrap()
        .0
        .clone();
    for (binding, expected) in [
        (
            "AG13",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "model-picker-prev".into(),
            },
        ),
        (
            "AG14",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "model-picker-next".into(),
            },
        ),
        (
            "ENC_CLK",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "search".into(),
            },
        ),
        (
            "AG09",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "navigation".into(),
                command: "back".into(),
            },
        ),
        (
            "AG10",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "navigation".into(),
                command: "forward".into(),
            },
        ),
        (
            "AG12",
            mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "submit".into(),
            },
        ),
        (
            "AG15",
            mi_model::host_router::ResolvedHostAction::PasteText {
                text: "Continue".into(),
                target_bundle_id: Some("com.google.antigravity".into()),
                adapter: Some("antigravity".into()),
                no_newline: true,
                submit: false,
            },
        ),
    ] {
        assert_eq!(
            mi_model::host_router::resolve_host_action(
                &doc_imported.document,
                Some(&imported_ag_pid),
                binding,
                true
            ),
            Some(expected),
            "Imported {binding} must preserve exact Paseo/Agent routing semantics"
        );
    }

    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(
            &doc_imported.document,
            Some(&imported_ag_pid),
            true,
        ),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );

    for scope_layer in [None, Some(ag_lid.as_str())] {
        let scoped_text = preset::export(&d, Some(&ag_pid), scope_layer).unwrap();
        let scoped_imported = preset::import(&scoped_text).unwrap();
        assert_eq!(scoped_imported.config.profiles.len(), 1);
        assert_eq!(scoped_imported.config.profiles[0].name, "Antigravity");
        let pid = &scoped_imported.document.editable.graph.profile_order[0];
        assert!(mi_model::host_router::resolve_host_action(
            &scoped_imported.document,
            Some(pid),
            "AG15",
            true
        )
        .is_some());
        assert_eq!(
            mi_model::host_router::resolve_encoder_hold_action(
                &scoped_imported.document,
                Some(pid),
                true,
            ),
            Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "search".into(),
            })
        );
    }
}

#[test]
fn antigravity_legacy_bottom_row_dictation_upgrades_to_focus_input_and_push_to_talk() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        7,
        mi_model::draft::Action {
            id: "desktop-browser".into(),
            name: "打开内置浏览器".into(),
            category: "Agent".into(),
            detail: "呼出 Antigravity 内置预览浏览器".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"browser"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        10,
        mi_model::draft::Action {
            id: "desktop-dictation".into(),
            name: "按住说话 · 松开停止".into(),
            category: "Agent".into(),
            detail: "2U 宽键按住启动听写".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"push-to-talk"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        11,
        mi_model::draft::Action {
            id: "desktop-dictation-r".into(),
            name: "按住说话 · 松开停止".into(),
            category: "Agent".into(),
            detail: "2U 宽键按住启动听写".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"push-to-talk"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        9,
        mi_model::draft::Action {
            id: "custom-user-key".into(),
            name: "用户自定义键".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type":"text","text":"keep-me"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));

    let layer = &d.document.editable.graph.layers[&ag_lid];
    let action_for = |slot: &str| {
        let aid = layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        &d.document.editable.graph.actions[aid]
    };
    let a7 = action_for("logical-7");
    assert_eq!(a7.id, "ag-copy-conversation-id");
    assert_eq!(a7.name, "复制当前会话 ID");
    assert_eq!(a7.payload["command"], "copy-conversation-id");

    let a10 = action_for("logical-10");
    assert_eq!(a10.id, "desktop-new-project-chat");
    assert_eq!(a10.name, "在项目中新建会话");
    assert_eq!(a10.payload["command"], "new-conversation-in-project");

    let a11 = action_for("logical-11");
    assert_eq!(a11.id, "desktop-dictation");
    assert_eq!(a11.name, "按住说话 · 松开停止");
    assert_eq!(a11.payload["command"], "push-to-talk");

    let a12 = action_for("logical-12");
    assert_eq!(a12.id, "desktop-submit");
    assert_eq!(a12.name, "发送消息（先停听写）");
    assert_eq!(a12.payload["command"], "submit");

    let a9 = action_for("logical-9");
    assert_eq!(a9.id, "custom-user-key");
}

#[test]
fn antigravity_slot_9_unmodified_split_right_migrates_to_side_question_and_is_idempotent() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        9,
        mi_model::draft::Action {
            id: "desktop-split".into(),
            name: "快速向右分栏".into(),
            category: "Agent".into(),
            detail: "将当前会话向右分栏（Cmd+D）".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"split-right"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        0,
        mi_model::draft::Action {
            id: "custom-slot-0".into(),
            name: "自定义槽位0".into(),
            category: "自定义".into(),
            detail: "保持不变".into(),
            payload: json!({"type":"text","text":"custom-0"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));

    let action_for = |draft: &Draft, slot: &str| {
        let layer = &draft.document.editable.graph.layers[&ag_lid];
        let aid = layer
            .controls
            .values()
            .find(|b| b.logical_control == slot)
            .and_then(|b| b.action_id.as_ref())
            .unwrap();
        draft.document.editable.graph.actions[aid].clone()
    };

    let a9 = action_for(&d, "logical-9");
    assert_eq!(a9.id, "desktop-side-question");
    assert_eq!(a9.name, "打开 Side Question");
    assert_eq!(a9.payload["command"], "side-question");

    let a0 = action_for(&d, "logical-0");
    assert_eq!(a0.id, "custom-slot-0");

    preset::install_agent_starter_profiles(&mut d).unwrap();
    let a9_again = action_for(&d, "logical-9");
    assert_eq!(a9_again.id, "desktop-side-question");
    assert_eq!(a9_again.name, "打开 Side Question");
    let a0_again = action_for(&d, "logical-0");
    assert_eq!(a0_again.id, "custom-slot-0");

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        9,
        mi_model::draft::Action {
            id: "user-assigned-slot-9".into(),
            name: "用户按键9".into(),
            category: "自定义".into(),
            detail: "用户自定义".into(),
            payload: json!({"type":"text","text":"custom-9"}),
        },
    )
    .unwrap();
    preset::install_agent_starter_profiles(&mut d).unwrap();
    let a9_custom = action_for(&d, "logical-9");
    assert_eq!(a9_custom.id, "user-assigned-slot-9");
}

#[test]
fn saved_plan_upgrades_only_unmodified_encoder_defaults_once() {
    use mi_model::{
        apply::AppliedSixLayerPlan,
        board_layers::BoardLayerPlan,
        host_router::{BottomRowLayout, ResolvedHostAction},
    };

    let mut draft = Draft::default();
    assert!(!preset::starter_profiles_up_to_date(&draft.document));
    preset::install_agent_starter_profiles(&mut draft).unwrap();
    assert!(preset::starter_profiles_up_to_date(&draft.document));
    let profile_id = |name: &str| {
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired = BoardLayerPlan::recommended(
        profile_id("Codex"),
        profile_id("Antigravity"),
        profile_id("DeepSeek Coder (DSH)"),
    );
    let mut plan =
        AppliedSixLayerPlan::compile(&desired, &draft.document, BottomRowLayout::Split, true)
            .unwrap();
    let command = |adapter: &str, command: &str| {
        Some(ResolvedHostAction::AgentCommand {
            adapter: adapter.into(),
            command: command.into(),
        })
    };
    for host in &mut plan.hosts {
        host.actions[13] = command(&host.adapter, "model-picker-prev");
        host.actions[14] = command(&host.adapter, "model-picker-next");
        host.actions[15] = command(&host.adapter, "model-picker-confirm");
        host.encoder_hold_action = command(
            &host.adapter,
            if host.adapter == "antigravity" {
                "model-picker-open"
            } else {
                "submit"
            },
        );
    }
    let mut expected = plan.clone();
    let ag = expected
        .hosts
        .iter_mut()
        .find(|host| host.adapter == "antigravity")
        .unwrap();
    ag.actions[15] = command("antigravity", "search");
    ag.encoder_hold_action = command("antigravity", "search");
    assert!(plan.migrate_starter_defaults(&draft.document));
    assert_eq!(plan, expected);
    assert!(!plan.migrate_starter_defaults(&draft.document));
    assert_eq!(plan, expected);
}

#[test]
fn coding_agent_legacy_encoder_upgrades_losslessly_and_preserves_custom_encoder_bindings() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();
    let codex_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Codex · Micro Input")
        .unwrap()
        .clone();
    let codex_lid = d.document.editable.graph.profiles[&codex_pid].layer_order[0].clone();

    d.unassign_encoder_hold(&json!(ag_pid), &json!(ag_lid))
        .unwrap();
    for (slot, id, cmd) in [
        (13, "desktop-prev-chat", "prev-conversation"),
        (14, "desktop-next-chat", "next-conversation"),
        (15, "desktop-search", "search"),
    ] {
        d.assign(
            &json!(ag_pid),
            &json!(ag_lid),
            slot,
            mi_model::draft::Action {
                id: id.into(),
                name: id.into(),
                category: "Agent".into(),
                detail: id.into(),
                payload: json!({"type":"agent_command","adapter":"antigravity","command":cmd}),
            },
        )
        .unwrap();
    }

    d.unassign_encoder_hold(&json!(codex_pid), &json!(codex_lid))
        .unwrap();
    d.assign(
        &json!(codex_pid),
        &json!(codex_lid),
        13,
        mi_model::draft::Action {
            id: "user-custom-knob".into(),
            name: "自定义左旋".into(),
            category: "文本".into(),
            detail: "保留".into(),
            payload: json!({"type":"text","text":"keep-knob"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(&d.document, Some(&ag_pid), true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG13", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-prev".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    let codex_slot13_aid = d.document.editable.graph.layers[&codex_lid]
        .controls
        .values()
        .find(|b| b.logical_control == "logical-13")
        .and_then(|b| b.action_id.as_ref())
        .unwrap();
    assert_eq!(
        d.document.editable.graph.actions[codex_slot13_aid].id,
        "user-custom-knob"
    );
}

#[test]
fn coding_agent_v080_encoder_defaults_upgrade_to_v090_and_preserve_custom_hold() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    let dsh_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "DeepSeek Coder (DSH)")
        .unwrap()
        .clone();
    let dsh_lid = d.document.editable.graph.profiles[&dsh_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        15,
        mi_model::draft::Action {
            id: "agent-model-picker-confirm".into(),
            name: "确认所选模型".into(),
            category: "Agent".into(),
            detail: "在已打开的模型选择弹层中回车确认当前高亮项".into(),
            payload: json!({"type":"agent_command","adapter":"host","command":"model-picker-confirm"}),
        },
    )
    .unwrap();
    d.assign_encoder_hold(
        &json!(ag_pid),
        &json!(ag_lid),
        mi_model::draft::Action {
            id: "agent-model-picker-open".into(),
            name: "弹出模型选择页".into(),
            category: "Agent".into(),
            detail: "打开当前目标 Agent 的模型选择弹层".into(),
            payload: json!({"type":"agent_command","adapter":"host","command":"model-picker-open"}),
        },
    )
    .unwrap();

    d.assign_encoder_hold(
        &json!(dsh_pid),
        &json!(dsh_lid),
        mi_model::draft::Action {
            id: "custom-user-hold".into(),
            name: "我的专属长按".into(),
            category: "命令".into(),
            detail: "不应被升级覆盖".into(),
            payload: json!({"type":"shell_command","command":"echo hold","working_directory":"/tmp"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(&d.document, Some(&ag_pid), true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );

    let dsh_hold_aid = d.document.editable.graph.layers[&dsh_lid]
        .control_settings
        .as_ref()
        .and_then(|cs| cs.encoder_hold_action_id.as_ref())
        .unwrap();
    assert_eq!(
        d.document.editable.graph.actions[dsh_hold_aid].id,
        "custom-user-hold"
    );
}

#[test]
fn coding_agent_v090_encoder_defaults_upgrade_to_v0100_and_preserve_custom_slots() {
    let mut d = Draft::default();
    let ids = preset::install_agent_starter_profiles(&mut d).unwrap();
    let ag_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "Antigravity")
        .unwrap()
        .clone();
    let ag_lid = d.document.editable.graph.profiles[&ag_pid].layer_order[0].clone();

    let dsh_pid = ids
        .iter()
        .find(|pid| d.document.editable.graph.profiles[*pid].name == "DeepSeek Coder (DSH)")
        .unwrap()
        .clone();
    let dsh_lid = d.document.editable.graph.profiles[&dsh_pid].layer_order[0].clone();

    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        1,
        mi_model::draft::Action {
            id: "user-custom-slot-1".into(),
            name: "我的自定义键".into(),
            category: "Agent".into(),
            detail: "保留用户键位".into(),
            payload: json!({"type":"agent_command","adapter":"antigravity","command":"submit"}),
        },
    )
    .unwrap();
    d.assign(
        &json!(ag_pid),
        &json!(ag_lid),
        15,
        mi_model::draft::Action {
            id: "agent-model-picker-open".into(),
            name: "弹出模型选择页".into(),
            category: "Agent".into(),
            detail: "打开当前目标 Agent 的模型选择弹层并进入旋钮选模型与推理力度会话".into(),
            payload: json!({"type":"agent_command","adapter":"host","command":"model-picker-open"}),
        },
    )
    .unwrap();

    d.assign(
        &json!(dsh_pid),
        &json!(dsh_lid),
        15,
        mi_model::draft::Action {
            id: "user-custom-enc-press".into(),
            name: "自定义旋钮按压".into(),
            category: "Agent".into(),
            detail: "不应被迁移覆盖".into(),
            payload: json!({"type":"agent_command","adapter":"dsh-desktop","command":"submit"}),
        },
    )
    .unwrap();

    assert!(!preset::starter_profiles_up_to_date(&d.document));

    preset::install_agent_starter_profiles(&mut d).unwrap();

    assert!(preset::starter_profiles_up_to_date(&d.document));
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_encoder_hold_action(&d.document, Some(&ag_pid), true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "search".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&ag_pid), "AG01", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "submit".into(),
        })
    );
    assert_eq!(
        mi_model::host_router::resolve_host_action(&d.document, Some(&dsh_pid), "ENC_CLK", true),
        Some(mi_model::host_router::ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "submit".into(),
        })
    );
}
