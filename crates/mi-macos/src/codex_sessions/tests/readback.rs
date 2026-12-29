use super::*;

#[test]
fn readback_accepts_empty_target_snippets_when_conflicting_sibling_snippets_are_absent() {
    let fp = CodexThreadFingerprint {
        thread_id: UUID_A.into(),
        host_id: "local".into(),
        display_title: "Same Title".into(),
        project_name: Some("micro-input".into()),
        target_snippets: Vec::new(),
        conflicting_sibling_snippets: vec!["Beta conflicting sibling reply".into()],
    };

    let clean_snap = CodexWindowSnapshot {
        window_title: "Same Title".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec!["Shared prompt line".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    verify_codex_window_readback(&fp, &clean_snap).unwrap();

    let mut sibling_snap = clean_snap;
    sibling_snap
        .main_pane_texts
        .push("Beta conflicting sibling reply".into());
    assert_eq!(
        verify_codex_window_readback(&fp, &sibling_snap).unwrap_err(),
        "unconfirmed:codex_conflicting_sibling_detected"
    );
}

#[test]
fn short_sibling_reply_requires_exact_node_match_and_avoids_substring_false_positive() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    exec_sql(
        &dir.path().join("thread_history_1.sqlite"),
        &format!(
            "DELETE FROM thread_items; \
             INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES \
             ('{UUID_A}', 'turn-a1', 'i1', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"已确认原聊天仍在处理并继续运行\"}}', 'agentMessage'), \
             ('{UUID_B}', 'turn-b1', 'i1', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"确认\"}}', 'agentMessage');"
        ),
    );

    let fp = read_codex_thread_fingerprint(dir.path(), UUID_A, "local").unwrap();
    assert_eq!(
        fp.target_snippets,
        vec!["已确认原聊天仍在处理并继续运行".to_string()]
    );
    assert_eq!(fp.conflicting_sibling_snippets, vec!["确认".to_string()]);

    let snap = CodexWindowSnapshot {
        window_title: "Same Title".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec!["已确认原聊天仍在处理并继续运行".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    verify_codex_window_readback(&fp, &snap).unwrap();

    let mut exact_conflict = snap;
    exact_conflict.main_pane_texts.push("确认".into());
    assert_eq!(
        verify_codex_window_readback(&fp, &exact_conflict).unwrap_err(),
        "unconfirmed:codex_conflicting_sibling_detected"
    );
}

#[test]
fn markdown_multiline_snippets_match_split_ax_nodes_and_case_insensitive_project() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    exec_sql(
        &dir.path().join("thread_history_1.sqlite"),
        &format!(
            "DELETE FROM thread_items; \
             INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES \
             ('{UUID_A}', 'turn-a1', 'i1', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"## 结论\\n```rust\\nlet fenced_only = 1;\\n```\\n- 查看 [交互稿](file:///tmp/a.md) 和 `/poteto-mode`\\\\\\n> 下一步 *直接* 推进\"}}', 'agentMessage');"
        ),
    );

    let fp = read_codex_thread_fingerprint(dir.path(), UUID_A, "local").unwrap();
    assert_eq!(fp.project_name.as_deref(), Some("micro-input"));
    assert!(fp
        .target_snippets
        .contains(&"查看 交互稿 和 /poteto-mode".to_string()));
    assert!(fp.target_snippets.contains(&"下一步 直接 推进".to_string()));
    assert!(fp.target_snippets.contains(&"结论".to_string()));
    assert!(fp.target_snippets.iter().all(|s| !s.contains("```")));
    assert!(fp
        .target_snippets
        .contains(&"let fenced_only = 1;".to_string()));

    let snap = CodexWindowSnapshot {
        window_title: "Same Title".into(),
        toolbar_project: Some("Micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec![
            "查看".into(),
            "交互稿".into(),
            "和".into(),
            "/poteto-mode".into(),
        ],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    verify_codex_window_readback(&fp, &snap).unwrap();
}

#[test]
fn substring_in_long_target_line_excludes_conflicting_sibling_heading() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let long_target_line = "  4. When the done check passes and all verification gates are green, end your reply with the `## Next Chat Prompt (Copy & Paste)` code block.";
    assert!(long_target_line.chars().count() > 100);
    exec_sql(
        &dir.path().join("thread_history_1.sqlite"),
        &format!(
            "DELETE FROM thread_items; \
             INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES \
             ('{UUID_A}', 'turn-a1', 'i1', 1, 1000, '{{\"type\":\"userMessage\",\"content\":[{{\"type\":\"text\",\"text\":{long_json}}}]}}', 'userMessage'), \
             ('{UUID_A}', 'turn-a1', 'i2', 2, 2000, '{{\"type\":\"agentMessage\",\"text\":\"Thread A unique confirmation sentence\"}}', 'agentMessage'), \
             ('{UUID_B}', 'turn-b1', 'i1', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"## Next Chat Prompt (Copy & Paste)\\nBeta unique conflicting sibling sentence\"}}', 'agentMessage');",
            long_json = serde_json::to_string(long_target_line).unwrap(),
        ),
    );

    let fp_a = read_codex_thread_fingerprint(dir.path(), UUID_A, "local").unwrap();
    assert!(
        !fp_a
            .conflicting_sibling_snippets
            .iter()
            .any(|s| s == "Next Chat Prompt (Copy & Paste)"),
        "unexpected conflicting snippet: {:?}",
        fp_a.conflicting_sibling_snippets
    );
    assert!(fp_a
        .conflicting_sibling_snippets
        .contains(&"Beta unique conflicting sibling sentence".to_string()));

    let snap_with_ncp_heading = CodexWindowSnapshot {
        window_title: "Same Title".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec![
            "Thread A unique confirmation sentence".into(),
            "Next Chat Prompt (Copy & Paste)".into(),
        ],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    verify_codex_window_readback(&fp_a, &snap_with_ncp_heading).unwrap();
}
