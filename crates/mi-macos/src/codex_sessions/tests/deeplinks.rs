use super::*;

#[test]
fn extract_codex_thread_from_url_parses_local_remote_encoded_and_rejects_malformed() {
    assert_eq!(
        extract_codex_thread_from_url(&format!("codex://threads/{UUID_A}")),
        Some((UUID_A.to_string(), None))
    );
    assert_eq!(
        extract_codex_thread_from_url(&format!("codex://threads/{UUID_A}?hostId=local")),
        Some((UUID_A.to_string(), Some("local".to_string())))
    );
    assert_eq!(
        extract_codex_thread_from_url(&format!(
            "codex://threads/{UUID_C}?hostId=remote-ssh%3Adevbox"
        )),
        Some((UUID_C.to_string(), Some("remote-ssh:devbox".to_string())))
    );
    assert_eq!(
        extract_codex_thread_from_url(&format!("app://-/threads/{UUID_A}/")),
        Some((UUID_A.to_string(), None))
    );
    assert_eq!(
        extract_codex_thread_from_url(&format!(
            "http://127.0.0.1:4123/threads/{UUID_C}?tab=chat&hostId=remote-ssh%3Adevbox#bottom"
        )),
        Some((UUID_C.to_string(), Some("remote-ssh:devbox".to_string())))
    );

    for bad in [
        "",
        "app://-/settings",
        "codex://threads/not-a-uuid",
        &format!("codex://threads/{UUID_A}/extra"),
        &format!("codex://threads/{UUID_A}?hostId="),
        &format!("codex://threads/{UUID_A}?hostId"),
        &format!("codex://threads/{UUID_A}?hostId=%ZZ"),
        &format!("codex://threads/{UUID_A}?hostId=%20%20"),
        &format!("codex://threads/{UUID_A}?hostId=local%0Aevil"),
        &format!("codex://threads/{UUID_A}?hostId=local&hostId=other"),
        &format!("https://chatgpt.com/c/{UUID_A}"),
    ] {
        assert_eq!(
            extract_codex_thread_from_url(bad),
            None,
            "expected None for malformed URL: {bad}"
        );
    }
}

#[test]
fn resolve_active_codex_deeplink_axurl_fast_path_handles_local_remote_and_ambiguity() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    // Explicit hostId in URL: local
    let snap_local = CodexWindowSnapshot {
        web_area_urls: vec![format!("codex://threads/{UUID_A}?hostId=local")],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_local).unwrap(),
        format!("codex://threads/{UUID_A}")
    );

    // Explicit encoded hostId in URL: remote
    let snap_remote = CodexWindowSnapshot {
        web_area_urls: vec![format!(
            "app://-/threads/{UUID_C}?hostId=remote-ssh%3Adevbox"
        )],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_remote).unwrap(),
        format!("codex://threads/{UUID_C}?hostId=remote-ssh%3Adevbox")
    );

    // Absent hostId in URL resolves remote host from catalog DB
    let snap_remote_lookup = CodexWindowSnapshot {
        web_area_urls: vec![format!("app://-/threads/{UUID_C}")],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_remote_lookup).unwrap(),
        format!("codex://threads/{UUID_C}?hostId=remote-ssh%3Adevbox")
    );

    // Absent hostId for brand-new unpersisted thread falls back to local
    let brand_new = "01a1c5a6-96fc-78e1-8e0c-690c1de8ffff";
    let snap_new = CodexWindowSnapshot {
        web_area_urls: vec![format!("app://-/threads/{brand_new}")],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_new).unwrap(),
        format!("codex://threads/{brand_new}")
    );

    // Absent hostId for archived or chatgpt thread is rejected
    let snap_archived_url = CodexWindowSnapshot {
        web_area_urls: vec![format!("app://-/threads/{UUID_ARCHIVED}")],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_archived_url).unwrap_err(),
        "blocked:no_active_conversation"
    );
    let snap_chatgpt_url = CodexWindowSnapshot {
        web_area_urls: vec![format!("app://-/threads/{UUID_CHATGPT}")],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_chatgpt_url).unwrap_err(),
        "blocked:no_active_conversation"
    );

    // Multiple distinct thread URLs -> ambiguous
    let snap_ambiguous_threads = CodexWindowSnapshot {
        web_area_urls: vec![
            format!("app://-/threads/{UUID_A}"),
            format!("app://-/threads/{UUID_B}"),
        ],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_ambiguous_threads).unwrap_err(),
        "blocked:codex_thread_ambiguous"
    );

    // Conflicting hostIds for the same thread in catalog DB -> ambiguous
    exec_sql(
        &dir.path().join("sqlite").join("codex.db"),
        &format!(
            "INSERT INTO local_thread_catalog \
             (host_id, thread_id, display_title, source_created_at, source_updated_at, cwd, source_kind, missing_candidate, source_recency_at) \
             VALUES ('remote-ssh:devbox', '{UUID_D}', 'Unread Receipt', 100.0, 1700000075.0, '/srv/other', 'vscode', 0, 1700000075.0);"
        ),
    );
    let snap_ambiguous_host = CodexWindowSnapshot {
        web_area_urls: vec![format!("app://-/threads/{UUID_D}")],
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_ambiguous_host).unwrap_err(),
        "blocked:codex_thread_ambiguous"
    );

    // Resume error blocks even if a thread URL is present
    let snap_resume_err = CodexWindowSnapshot {
        web_area_urls: vec![format!("codex://threads/{UUID_A}")],
        has_resume_error: true,
        ..Default::default()
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_resume_err).unwrap_err(),
        "blocked:codex_resume_error"
    );
}

#[test]
fn resolve_active_codex_deeplink_fallback_disambiguates_duplicates_and_rejects_invalid_states() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    // Single unique remote candidate
    let snap_remote = CodexWindowSnapshot {
        window_title: "Remote Fail".into(),
        toolbar_project: Some("app".into()),
        active_sidebar_texts: vec!["Remote Fail".into()],
        main_pane_texts: vec!["Some remote conversation body".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_remote).unwrap(),
        format!("codex://threads/{UUID_C}?hostId=remote-ssh%3Adevbox")
    );

    // Duplicate title disambiguated via fingerprint (selects A vs B)
    let snap_a = CodexWindowSnapshot {
        window_title: "Same Title".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec!["Alpha unique reply from thread A".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_a).unwrap(),
        format!("codex://threads/{UUID_A}")
    );

    let snap_b = CodexWindowSnapshot {
        window_title: "Same Title".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec!["Beta conflicting sibling reply".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_b).unwrap(),
        format!("codex://threads/{UUID_B}")
    );

    // Generic "Codex" window title matches active_sidebar_texts cleanly
    let snap_generic_title = CodexWindowSnapshot {
        window_title: "Codex".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec!["Alpha unique reply from thread A".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_generic_title).unwrap(),
        format!("codex://threads/{UUID_A}")
    );

    // Empty window title with active sidebar row also matches cleanly
    let snap_empty_title_with_sidebar = CodexWindowSnapshot {
        window_title: "".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec!["Beta conflicting sibling reply".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_empty_title_with_sidebar).unwrap(),
        format!("codex://threads/{UUID_B}")
    );

    // Empty composer / blank title without sidebar / ChatGPT without content -> no_active_conversation
    for empty_snap in [
        CodexWindowSnapshot {
            window_title: "Same Title".into(),
            toolbar_project: Some("micro-input".into()),
            active_sidebar_texts: vec![],
            main_pane_texts: vec![],
            web_area_urls: vec![],
            has_resume_error: false,
        },
        CodexWindowSnapshot {
            window_title: "".into(),
            toolbar_project: Some("micro-input".into()),
            active_sidebar_texts: vec![],
            main_pane_texts: vec!["Alpha unique reply from thread A".into()],
            web_area_urls: vec![],
            has_resume_error: false,
        },
        CodexWindowSnapshot {
            window_title: "ChatGPT".into(),
            toolbar_project: None,
            active_sidebar_texts: vec![],
            main_pane_texts: vec!["Some landing copy".into()],
            web_area_urls: vec![],
            has_resume_error: false,
        },
    ] {
        assert_eq!(
            resolve_active_codex_thread_deeplink(dir.path(), &empty_snap).unwrap_err(),
            "blocked:no_active_conversation",
            "expected no_active_conversation for {empty_snap:?}"
        );
    }

    // Archived and ChatGPT catalog rows are rejected
    let snap_archived = CodexWindowSnapshot {
        window_title: "Archived".into(),
        toolbar_project: Some("arch".into()),
        active_sidebar_texts: vec!["Archived".into()],
        main_pane_texts: vec!["Archived body".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_archived).unwrap_err(),
        "blocked:no_active_conversation"
    );

    let snap_chatgpt = CodexWindowSnapshot {
        window_title: "Web Chat".into(),
        toolbar_project: None,
        active_sidebar_texts: vec!["Web Chat".into()],
        main_pane_texts: vec!["Web chat body".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_chatgpt).unwrap_err(),
        "blocked:no_active_conversation"
    );

    // Child thread is filtered out via load_parent_hierarchy
    let child_uuid = "01a1c5a6-96fc-78e1-8e0c-690c1de8d001";
    exec_sql(
        &dir.path().join("sqlite").join("codex.db"),
        &format!(
            "INSERT INTO local_thread_catalog \
             (host_id, thread_id, display_title, source_created_at, source_updated_at, cwd, source_kind, missing_candidate, source_recency_at) \
             VALUES ('local', '{child_uuid}', 'Child Subagent', 100.0, 1700000150.0, '/tmp/ws/micro-input', 'vscode', 0, 1700000150.0);"
        ),
    );
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!(
            "CREATE TABLE IF NOT EXISTS thread_spawn_edges ( \
                 child_thread_id TEXT PRIMARY KEY, \
                 parent_thread_id TEXT NOT NULL \
             ); \
             INSERT INTO threads (id, archived) VALUES ('{child_uuid}', 0); \
             INSERT INTO thread_spawn_edges (child_thread_id, parent_thread_id) VALUES ('{child_uuid}', '{UUID_A}');"
        ),
    );
    let snap_child = CodexWindowSnapshot {
        window_title: "Child Subagent".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Child Subagent".into()],
        main_pane_texts: vec!["Subagent work".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_child).unwrap_err(),
        "blocked:no_active_conversation"
    );

    // Unresolvable duplicate title (two identical-content twins) -> codex_thread_ambiguous
    let twin_1 = "01a1c5a6-96fc-78e1-8e0c-690c1de8e001";
    let twin_2 = "01a1c5a6-96fc-78e1-8e0c-690c1de8e002";
    exec_sql(
        &dir.path().join("sqlite").join("codex.db"),
        &format!(
            "INSERT INTO local_thread_catalog \
             (host_id, thread_id, display_title, source_created_at, source_updated_at, cwd, source_kind, missing_candidate, source_recency_at) \
             VALUES \
             ('local', '{twin_1}', 'Twin Chat', 100.0, 1700000200.0, '/tmp/ws/micro-input', 'vscode', 0, 1700000200.0), \
             ('local', '{twin_2}', 'Twin Chat', 100.0, 1700000199.0, '/tmp/ws/micro-input', 'vscode', 0, 1700000199.0);"
        ),
    );
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!("INSERT INTO threads (id, archived) VALUES ('{twin_1}', 0), ('{twin_2}', 0);"),
    );
    exec_sql(
        &dir.path().join("thread_history_1.sqlite"),
        &format!(
            "INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES \
             ('{twin_1}', 't1', 'i1', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"Identical twin response text\"}}', 'agentMessage'), \
             ('{twin_2}', 't1', 'i1', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"Identical twin response text\"}}', 'agentMessage');"
        ),
    );
    let snap_twins = CodexWindowSnapshot {
        window_title: "Twin Chat".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Twin Chat".into()],
        main_pane_texts: vec!["Identical twin response text".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    assert_eq!(
        resolve_active_codex_thread_deeplink(dir.path(), &snap_twins).unwrap_err(),
        "blocked:codex_thread_ambiguous"
    );
}
