use super::*;

#[test]
fn desktop_browser_infers_nav_keycap_for_slot_8() {
    let browser = mi_model::draft::Action {
        id: "desktop-browser".into(),
        name: "打开内置浏览器".into(),
        category: "Agent".into(),
        detail: "切换右侧内置浏览器与预览面板（Cmd+Shift+B 或原生控件）".into(),
        payload: json!({
            "type": "agent_command",
            "adapter": "antigravity",
            "command": "browser"
        }),
    };
    assert_eq!(
        CodexKeycapId::infer_for_slot(8, Some(&browser)),
        CodexKeycapId::Nav
    );
}

#[test]
fn antigravity_copy_conversation_id_and_archive_project_expected_keycaps_and_silkscreen() {
    let copy_cid = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "ag-copy-conversation-id")
        .expect("ag-copy-conversation-id in catalog");
    let archive = mi_model::draft::actions()
        .into_iter()
        .find(|a| a.id == "ag-archive-conversation")
        .expect("ag-archive-conversation in catalog");

    assert_eq!(
        CodexKeycapId::infer_for_slot(7, Some(&copy_cid)),
        CodexKeycapId::Upload
    );
    assert_eq!(
        CodexKeycapId::infer_for_slot(7, Some(&archive)),
        CodexKeycapId::Delete
    );

    let temp = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let ag_pid = store
        .sidebar_rows()
        .iter()
        .find(|r| r.canonical_agent == Some(CanonicalAgent::Antigravity))
        .unwrap()
        .profile_id
        .clone();
    store.select_and_activate_profile(&ag_pid).unwrap();
    store
        .dispatch_inspector_action(InspectorAction::SelectSlot(7))
        .unwrap();

    let cell7 = store
        .projection()
        .canvas
        .keycap_cells
        .iter()
        .find(|c| c.binding_id == "AG07")
        .unwrap()
        .clone();
    assert_eq!(cell7.silkscreen_icon.as_deref(), Some("📋"));
    assert_eq!(
        store
            .projection()
            .inspector
            .editable()
            .unwrap()
            .selected_keycap,
        CodexKeycapId::Upload
    );

    store
        .dispatch_inspector_action(InspectorAction::AssignCatalogAction(
            "ag-archive-conversation".into(),
        ))
        .unwrap();

    let cell7_archive = store
        .projection()
        .canvas
        .keycap_cells
        .iter()
        .find(|c| c.binding_id == "AG07")
        .unwrap()
        .clone();
    assert_eq!(cell7_archive.silkscreen_icon.as_deref(), Some("🗄"));
    assert_eq!(
        store
            .projection()
            .inspector
            .editable()
            .unwrap()
            .selected_keycap,
        CodexKeycapId::Delete
    );
}

#[test]
fn antigravity_sidebar_grouping_actions_project_expected_keycaps_and_silkscreen() {
    let catalog = mi_model::draft::actions();
    let by_status = catalog
        .iter()
        .find(|a| a.id == "ag-sidebar-group-by-status")
        .expect("ag-sidebar-group-by-status in catalog");
    let by_project = catalog
        .iter()
        .find(|a| a.id == "ag-sidebar-group-by-project")
        .expect("ag-sidebar-group-by-project in catalog");

    assert_eq!(
        CodexKeycapId::infer_for_slot(16, Some(by_status)),
        CodexKeycapId::Apps
    );
    assert_eq!(
        CodexKeycapId::infer_for_slot(18, Some(by_project)),
        CodexKeycapId::Folder
    );

    let temp = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let ag_pid = store
        .sidebar_rows()
        .iter()
        .find(|r| r.canonical_agent == Some(CanonicalAgent::Antigravity))
        .unwrap()
        .profile_id
        .clone();
    store.select_and_activate_profile(&ag_pid).unwrap();
    store
        .dispatch_inspector_action(InspectorAction::SelectSlot(8))
        .unwrap();
    store
        .dispatch_inspector_action(InspectorAction::AssignCatalogAction(
            "ag-sidebar-group-by-status".into(),
        ))
        .unwrap();
    let cell8_status = store
        .projection()
        .canvas
        .keycap_cells
        .iter()
        .find(|c| c.binding_id == "AG08")
        .unwrap()
        .clone();
    assert_eq!(cell8_status.silkscreen_icon.as_deref(), Some("☰"));
    assert_eq!(cell8_status.concise_caption, "按状态");
    assert_eq!(
        store
            .projection()
            .inspector
            .editable()
            .unwrap()
            .selected_keycap,
        CodexKeycapId::Apps
    );

    store
        .dispatch_inspector_action(InspectorAction::AssignCatalogAction(
            "ag-sidebar-group-by-project".into(),
        ))
        .unwrap();
    let cell8_project = store
        .projection()
        .canvas
        .keycap_cells
        .iter()
        .find(|c| c.binding_id == "AG08")
        .unwrap()
        .clone();
    assert_eq!(cell8_project.silkscreen_icon.as_deref(), Some("📁"));
    assert_eq!(cell8_project.concise_caption, "按项目");
    assert_eq!(
        store
            .projection()
            .inspector
            .editable()
            .unwrap()
            .selected_keycap,
        CodexKeycapId::Folder
    );
}

#[test]
fn codex_side_chat_slot_8_infers_split_keycap_and_silkscreen() {
    let desktop_side_chat = mi_model::draft::Action {
        id: "desktop-side-chat".into(),
        name: "打开 Side Chat".into(),
        category: "Agent".into(),
        detail: "打开 Codex Side Chat 侧栏（Option+Cmd+S）".into(),
        payload: json!({
            "type": "agent_command",
            "adapter": "codex",
            "command": "side-chat"
        }),
    };
    let codex_side_chat = mi_model::draft::Action {
        id: "codex-side-chat".into(),
        ..desktop_side_chat.clone()
    };
    assert_eq!(
        CodexKeycapId::infer_for_slot(8, Some(&desktop_side_chat)),
        CodexKeycapId::Split
    );
    assert_eq!(
        CodexKeycapId::infer_for_slot(8, Some(&codex_side_chat)),
        CodexKeycapId::Split
    );

    let temp = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let codex_pid = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, profile)| profile.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
        .expect("Codex · Micro Input profile exists")
        .0
        .clone();
    store.select_and_activate_profile(&codex_pid).unwrap();
    store
        .dispatch_inspector_action(InspectorAction::SelectSlot(8))
        .unwrap();

    let editable = store
        .projection()
        .inspector
        .editable()
        .expect("Codex · Micro Input starter layer should be editable");
    assert_eq!(
        editable.bound_action_id.as_deref(),
        Some("desktop-side-chat")
    );
    assert_eq!(editable.selected_keycap, CodexKeycapId::Split);

    let cell8 = store
        .projection()
        .canvas
        .keycap_cells
        .iter()
        .find(|c| c.binding_id == "AG08")
        .expect("AG08 cell on canvas");
    assert_eq!(cell8.silkscreen_icon.as_deref(), Some("◫"));
    assert_eq!(cell8.concise_caption, "Side Chat");
}

#[test]
fn codex_copy_deeplink_and_host_insert_project_link_icon_upload_keycap_and_concise_labels() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = WorkbenchStore::open_isolated(temp.path()).unwrap();
    let codex_pid = store
        .document_store
        .draft
        .document
        .editable
        .graph
        .profiles
        .iter()
        .find(|(_, p)| p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME)
        .unwrap()
        .0
        .clone();
    store.select_and_activate_profile(&codex_pid).unwrap();
    store
        .dispatch_inspector_action(InspectorAction::SelectSlot(7))
        .unwrap();

    let cell7 = store
        .projection()
        .canvas
        .keycap_cells
        .iter()
        .find(|c| c.binding_id == "AG07")
        .unwrap()
        .clone();
    assert_eq!(cell7.concise_caption, "复制链接");
    assert_eq!(cell7.silkscreen_icon.as_deref(), Some("🔗"));
    assert_eq!(
        store
            .projection()
            .inspector
            .editable()
            .unwrap()
            .selected_keycap,
        CodexKeycapId::Upload
    );
    let popover_ag07 = store
        .projection()
        .status_menu
        .cheat_sheet_preview
        .as_ref()
        .unwrap()
        .key_cells
        .iter()
        .find(|k| k.binding_id == "AG07")
        .unwrap();
    assert_eq!(popover_ag07.short_label, "复制链接");

    store
        .dispatch_inspector_action(InspectorAction::AssignCatalogAction(
            "host-insert-codex-deeplink".into(),
        ))
        .unwrap();
    let cell7_insert = store
        .projection()
        .canvas
        .keycap_cells
        .iter()
        .find(|c| c.binding_id == "AG07")
        .unwrap()
        .clone();
    assert_eq!(cell7_insert.concise_caption, "插 Codex 链");
    assert_eq!(cell7_insert.silkscreen_icon.as_deref(), Some("🔗"));
    assert_eq!(
        store
            .projection()
            .inspector
            .editable()
            .unwrap()
            .selected_keycap,
        CodexKeycapId::Upload
    );
    let popover_insert = store
        .projection()
        .status_menu
        .cheat_sheet_preview
        .as_ref()
        .unwrap()
        .key_cells
        .iter()
        .find(|k| k.binding_id == "AG07")
        .unwrap();
    assert_eq!(popover_insert.short_label, "插 Codex 链");
}
