use super::*;
use tempfile::TempDir;

pub(crate) mod test_support {
    use super::*;

    const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
    const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;

    pub(crate) const UUID_A: &str = "01a1c5b2-d0fd-7001-96e4-f8395067a8f0";
    pub(crate) const UUID_B: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3c8";
    pub(crate) const UUID_C: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3c9";
    pub(crate) const UUID_D: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3ca";
    pub(crate) const UUID_E: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3cb";
    pub(crate) const UUID_F: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3cc";
    pub(crate) const UUID_G: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3cd";
    pub(crate) const UUID_CHATGPT: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3ce";
    pub(crate) const UUID_ARCHIVED: &str = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3cf";

    pub(crate) fn exec_sql(path: &Path, sql: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let c_path = CString::new(path.to_str().unwrap()).unwrap();
        let mut raw_db: *mut sqlite3 = std::ptr::null_mut();
        let rc = unsafe {
            sqlite3_open_v2(
                c_path.as_ptr(),
                &mut raw_db,
                SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE,
                std::ptr::null(),
            )
        };
        let db = SqliteDb { ptr: raw_db };
        assert_eq!(rc, SQLITE_OK, "{}", db.last_error());
        let c_sql = CString::new(sql).unwrap();
        let mut errmsg: *mut c_char = std::ptr::null_mut();
        let exec_rc = unsafe {
            sqlite3_exec(
                db.ptr,
                c_sql.as_ptr(),
                None,
                std::ptr::null_mut(),
                &mut errmsg,
            )
        };
        if !errmsg.is_null() {
            let msg = unsafe { CStr::from_ptr(errmsg) }
                .to_string_lossy()
                .into_owned();
            unsafe { sqlite3_free(errmsg.cast()) };
            panic!("sqlite3_exec failed ({exec_rc}): {msg}");
        }
        assert_eq!(exec_rc, SQLITE_OK);
    }

    pub(crate) fn create_codex_fixture(root: &Path) {
        exec_sql(
            &root.join("sqlite").join("codex.db"),
            &format!(
                "
                CREATE TABLE local_thread_catalog_hosts (
                    host_id TEXT PRIMARY KEY,
                    host_kind TEXT NOT NULL
                );
                CREATE TABLE local_thread_catalog (
                    host_id TEXT NOT NULL,
                    thread_id TEXT NOT NULL,
                    display_title TEXT NOT NULL,
                    source_created_at REAL NOT NULL,
                    source_updated_at REAL NOT NULL,
                    cwd TEXT,
                    source_kind TEXT,
                    missing_candidate INTEGER NOT NULL DEFAULT 0,
                    source_recency_at REAL NOT NULL DEFAULT 0,
                    PRIMARY KEY (host_id, thread_id)
                );
                CREATE TABLE active_chat_turns (
                    profile TEXT NOT NULL,
                    account_id TEXT NOT NULL,
                    user_id TEXT NOT NULL,
                    thread_id TEXT NOT NULL,
                    launch_id TEXT NOT NULL,
                    observed_at_ms INTEGER NOT NULL,
                    PRIMARY KEY (profile, account_id, user_id, thread_id)
                ) WITHOUT ROWID;
                CREATE TABLE automation_runs (
                    thread_id TEXT PRIMARY KEY,
                    automation_id TEXT NOT NULL,
                    status TEXT NOT NULL,
                    read_at INTEGER
                );
                INSERT INTO local_thread_catalog_hosts (host_id, host_kind) VALUES
                    ('local', 'local'),
                    ('remote-ssh:devbox', 'ssh'),
                    ('chatgpt:acc', 'chatgpt');
                INSERT INTO local_thread_catalog
                    (host_id, thread_id, display_title, source_created_at, source_updated_at, cwd, source_kind, missing_candidate, source_recency_at)
                VALUES
                    ('local', '{UUID_A}', 'Same Title', 100.0, 1700000100.0, '/tmp/ws/micro-input', 'vscode', 0, 1700000100.0),
                    ('local', '{UUID_B}', 'Same Title', 100.0, 1700000090.0, '/tmp/ws/micro-input', 'vscode', 0, 1700000090.0),
                    ('remote-ssh:devbox', '{UUID_C}', 'Remote Fail', 100.0, 1700000080.0, '/srv/app', 'vscode', 0, 1700000080.0),
                    ('local', '{UUID_D}', 'Unread Receipt', 100.0, 1700000070.0, '/tmp/ws/other', 'vscode', 0, 1700000070.0),
                    ('local', '{UUID_E}', 'Auto Pending', 100.0, 1700000060.0, '/tmp/ws/auto', 'vscode', 0, 1700000060.0),
                    ('local', '{UUID_F}', 'Idle Ready', 100.0, 1700000050.0, '/tmp/ws/idle', 'vscode', 0, 1700000050.0),
                    ('local', '{UUID_G}', 'Missing Turn', 100.0, 1700000040.0, '/tmp/ws/unknown', 'vscode', 0, 1700000040.0),
                    ('local', 'not-a-uuid', 'Bad UUID', 100.0, 1700000200.0, '/tmp/ws/bad', 'vscode', 0, 1700000200.0),
                    ('local', '{UUID_ARCHIVED}', 'Archived', 100.0, 1700000190.0, '/tmp/ws/arch', 'vscode', 0, 1700000190.0),
                    ('chatgpt:acc', '{UUID_CHATGPT}', 'Web Chat', 100.0, 1700000180.0, NULL, 'chatgpt', 0, 1700000180.0),
                    ('local', '01a1c5a6-96fc-78e1-8e0c-690c1de8c3ff', 'Missing Candidate', 100.0, 1700000170.0, '/tmp/ws/miss', 'vscode', 1, 1700000170.0);
                INSERT INTO active_chat_turns VALUES ('default', 'a', 'u', '{UUID_A}', 'launch-1', 1700000100123);
                INSERT INTO automation_runs VALUES ('{UUID_E}', 'auto-1', 'PENDING_REVIEW', NULL);
                "
            ),
        );
        exec_sql(
            &root.join("state_5.sqlite"),
            &format!(
                "
                CREATE TABLE threads (
                    id TEXT PRIMARY KEY,
                    archived INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE thread_read_receipts (
                    thread_id TEXT PRIMARY KEY NOT NULL,
                    first_unread_turn TEXT,
                    revision TEXT NOT NULL,
                    last_published_turn TEXT
                );
                INSERT INTO threads (id, archived) VALUES
                    ('{UUID_A}', 0),
                    ('{UUID_B}', 0),
                    ('{UUID_C}', 0),
                    ('{UUID_D}', 0),
                    ('{UUID_E}', 0),
                    ('{UUID_F}', 0),
                    ('{UUID_G}', 0),
                    ('{UUID_ARCHIVED}', 1);
                INSERT INTO thread_read_receipts (thread_id, first_unread_turn, revision, last_published_turn) VALUES
                    ('{UUID_C}', 'turn-c1', 'rev-0', 'turn-c1'),
                    ('{UUID_D}', 'turn-d1', 'rev-1', 'turn-d1'),
                    ('{UUID_F}', NULL, 'rev-2', 'turn-f1');
                "
            ),
        );
        exec_sql(
            &root.join("thread_history_1.sqlite"),
            &format!(
                "
                CREATE TABLE thread_turns (
                    thread_id TEXT NOT NULL,
                    turn_id TEXT NOT NULL,
                    rollout_ordinal INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    error_json TEXT,
                    PRIMARY KEY (thread_id, turn_id)
                );
                CREATE TABLE thread_items (
                    thread_id TEXT NOT NULL,
                    turn_id TEXT NOT NULL,
                    item_id TEXT NOT NULL,
                    rollout_ordinal INTEGER NOT NULL,
                    created_at_ms INTEGER NOT NULL,
                    item_json TEXT NOT NULL,
                    item_type TEXT NOT NULL DEFAULT '',
                    PRIMARY KEY (thread_id, turn_id, item_id)
                );
                INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json) VALUES
                    ('{UUID_A}', 'turn-a1', 1, 'completed', NULL),
                    ('{UUID_B}', 'turn-b1', 1, 'inProgress', NULL),
                    ('{UUID_C}', 'turn-c1', 1, 'failed', '{{\"message\":\"boom\"}}'),
                    ('{UUID_D}', 'turn-d1', 1, 'completed', NULL),
                    ('{UUID_E}', 'turn-e1', 1, 'interrupted', NULL),
                    ('{UUID_F}', 'turn-f1', 1, 'completed', NULL);
                INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES
                    ('{UUID_A}', 'turn-a1', 'i1', 1, 1000, '{{\"type\":\"userMessage\",\"content\":[{{\"type\":\"text\",\"text\":\"Shared prompt line\"}}]}}', 'userMessage'),
                    ('{UUID_A}', 'turn-a1', 'i2', 2, 2000, '{{\"type\":\"agentMessage\",\"text\":\"Alpha unique reply from thread A\"}}', 'agentMessage'),
                    ('{UUID_B}', 'turn-b1', 'i1', 1, 1000, '{{\"type\":\"userMessage\",\"content\":[{{\"type\":\"text\",\"text\":\"Shared prompt line\"}}]}}', 'userMessage'),
                    ('{UUID_B}', 'turn-b1', 'i2', 2, 2000, '{{\"type\":\"agentMessage\",\"text\":\"Beta conflicting sibling reply\"}}', 'agentMessage');
                "
            ),
        );
    }
}

use test_support::*;

#[test]
fn fails_closed_when_sqlite_databases_are_missing() {
    let dir = TempDir::new().unwrap();
    let missing_dir_err = observe_codex_threads(dir.path(), 6).unwrap_err();
    assert!(
        missing_dir_err.starts_with("blocked:codex_home_missing:"),
        "{missing_dir_err}"
    );
    std::fs::create_dir_all(dir.path().join("sqlite")).unwrap();
    let err = observe_codex_threads(dir.path(), 6).unwrap_err();
    assert!(err.starts_with("blocked:codex_sqlite_missing:"), "{err}");
}

#[test]
fn observes_codex_threads_filtering_mapping_statuses_and_watermarks() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    let rows = observe_codex_threads(dir.path(), 10).unwrap();
    let ids: Vec<&str> = rows.iter().map(|r| r.thread_id.as_str()).collect();
    assert_eq!(
        ids,
        vec![UUID_C, UUID_D, UUID_E, UUID_A, UUID_B, UUID_F, UUID_G]
    );

    assert_eq!(rows[0].host_id, "remote-ssh:devbox");
    assert_eq!(rows[0].status, CodexObservedStatus::Error);
    assert_eq!(rows[1].status, CodexObservedStatus::Unread);
    assert_eq!(rows[1].watermark, "turn-d1:turn-d1:1700000070000");
    assert_eq!(rows[2].status, CodexObservedStatus::Unread);
    assert_eq!(rows[3].status, CodexObservedStatus::Working);
    assert_eq!(rows[3].updated_at_ms, 1_700_000_100_000);
    assert_eq!(rows[3].watermark, "turn-a1::1700000100000");
    assert_eq!(rows[4].status, CodexObservedStatus::Working);
    assert_eq!(rows[5].status, CodexObservedStatus::Idle);
    assert_eq!(
        rows[6].status,
        CodexObservedStatus::Unknown("missing_turn".into())
    );

    let limited = observe_codex_threads(dir.path(), 2).unwrap();
    assert_eq!(limited.len(), 2);
    assert_eq!(limited[0].thread_id, UUID_C);
    assert_eq!(limited[1].thread_id, UUID_D);
}

#[test]
fn observes_threads_with_null_source_kind_on_local_host() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let uuid_null = "01a1c5a6-96fc-78e1-8e0c-690c1de8c3d0";

    exec_sql(
        &dir.path().join("sqlite").join("codex.db"),
        &format!(
            "INSERT INTO local_thread_catalog \
             (host_id, thread_id, display_title, source_created_at, source_updated_at, cwd, source_kind, missing_candidate, source_recency_at) \
             VALUES ('local', '{uuid_null}', 'Null Source', 100.0, 1700000105.0, '/tmp/ws/null', NULL, 0, 1700000105.0);"
        ),
    );
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!("INSERT INTO threads (id, archived) VALUES ('{uuid_null}', 0);"),
    );
    exec_sql(
        &dir.path().join("thread_history_1.sqlite"),
        &format!(
            "INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json) \
             VALUES ('{uuid_null}', 'turn-null-1', 1, 'completed', NULL);"
        ),
    );

    let rows = observe_codex_threads(dir.path(), 20).unwrap();
    assert!(rows.iter().any(|row| row.thread_id == uuid_null));
    let fp = read_codex_thread_fingerprint(dir.path(), uuid_null, "local").unwrap();
    assert_eq!(fp.display_title, "Null Source");
}

#[test]
fn observe_codex_threads_retains_older_working_thread_behind_64_idle_and_archived_rows() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    let mut codex_sql = String::from(
        "DELETE FROM local_thread_catalog; DELETE FROM active_chat_turns; DELETE FROM automation_runs;\n",
    );
    let mut state_sql = String::from("DELETE FROM threads; DELETE FROM thread_read_receipts;\n");
    let mut history_sql = String::from("DELETE FROM thread_turns; DELETE FROM thread_items;\n");

    let older_working = "01a1c5b2-d0fd-7001-96e4-000000000001";
    codex_sql.push_str(&format!(
        "INSERT INTO local_thread_catalog VALUES ('local', '{older_working}', 'Older Working', 100.0, 1700000001.0, '/tmp/ws/work', 'vscode', 0, 1700000001.0);\n"
    ));
    codex_sql.push_str(&format!(
        "INSERT INTO active_chat_turns VALUES ('default', 'a', 'u', '{older_working}', 'launch-work', 1700000001123);\n"
    ));
    state_sql.push_str(&format!(
        "INSERT INTO threads (id, archived) VALUES ('{older_working}', 0);\n"
    ));
    history_sql.push_str(&format!(
        "INSERT INTO thread_turns VALUES ('{older_working}', 'turn-work-1', 1, 'completed', NULL);\n"
    ));

    for i in 0..64u32 {
        let id = format!("01a1c5b2-d0fd-7001-96e4-10000000{i:04x}");
        let ts = 1_700_001_000.0 + f64::from(i);
        codex_sql.push_str(&format!(
            "INSERT INTO local_thread_catalog VALUES ('local', '{id}', 'Idle {i}', 100.0, {ts}, '/tmp/ws/idle-{i}', 'vscode', 0, {ts});\n"
        ));
        state_sql.push_str(&format!(
            "INSERT INTO threads (id, archived) VALUES ('{id}', 0);\n"
        ));
        history_sql.push_str(&format!(
            "INSERT INTO thread_turns VALUES ('{id}', 'turn-idle-{i}', 1, 'completed', NULL);\n"
        ));
    }

    for i in 0..256u32 {
        let id = format!("01a1c5b2-d0fd-7001-96e4-20000000{i:04x}");
        let ts = 1_700_002_000.0 + f64::from(i);
        codex_sql.push_str(&format!(
            "INSERT INTO local_thread_catalog VALUES ('local', '{id}', 'Arch {i}', 100.0, {ts}, '/tmp/ws/arch-{i}', 'vscode', 0, {ts});\n"
        ));
        state_sql.push_str(&format!(
            "INSERT INTO threads (id, archived) VALUES ('{id}', 1);\n"
        ));
    }

    exec_sql(&dir.path().join("sqlite").join("codex.db"), &codex_sql);
    exec_sql(&dir.path().join("state_5.sqlite"), &state_sql);
    exec_sql(&dir.path().join("thread_history_1.sqlite"), &history_sql);

    let rows = observe_codex_threads(dir.path(), 64).unwrap();
    assert_eq!(rows.len(), 64);
    assert_eq!(rows[0].thread_id, older_working);
    assert_eq!(rows[0].status, CodexObservedStatus::Working);
    assert!(rows
        .iter()
        .all(|row| !row.display_title.starts_with("Arch ")));
}

#[test]
fn fingerprint_extracts_disjoint_sibling_snippets_and_readback_verifies_strictly() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    let fp = read_codex_thread_fingerprint(dir.path(), UUID_A, "local").unwrap();
    assert_eq!(fp.display_title, "Same Title");
    assert_eq!(fp.project_name.as_deref(), Some("micro-input"));
    assert_eq!(
        fp.target_snippets,
        vec!["Alpha unique reply from thread A".to_string()]
    );
    assert_eq!(
        fp.conflicting_sibling_snippets,
        vec!["Beta conflicting sibling reply".to_string()]
    );

    let good_snap = CodexWindowSnapshot {
        window_title: "Same Title".into(),
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Same Title".into()],
        main_pane_texts: vec!["Alpha unique reply from thread A".into()],
        web_area_urls: vec![],
        has_resume_error: false,
    };
    verify_codex_window_readback(&fp, &good_snap).unwrap();

    let mut resume_err_snap = good_snap.clone();
    resume_err_snap.has_resume_error = true;
    assert!(verify_codex_window_readback(&fp, &resume_err_snap)
        .unwrap_err()
        .contains("codex_resume_error"));

    let mut wrong_title = good_snap.clone();
    wrong_title.window_title = "ChatGPT".into();
    let title_err = verify_codex_window_readback(&fp, &wrong_title).unwrap_err();
    assert_eq!(title_err, "unconfirmed:codex_title_mismatch");
    assert!(!title_err.contains("Same Title"));
    assert!(!title_err.contains("ChatGPT"));

    let mut wrong_project = good_snap.clone();
    wrong_project.toolbar_project = Some("other-repo".into());
    let project_err = verify_codex_window_readback(&fp, &wrong_project).unwrap_err();
    assert_eq!(project_err, "unconfirmed:codex_project_mismatch");
    assert!(!project_err.contains("micro-input"));
    assert!(!project_err.contains("other-repo"));

    let mut wrong_sibling = good_snap.clone();
    wrong_sibling.main_pane_texts = vec!["Beta conflicting sibling reply".into()];
    assert!(verify_codex_window_readback(&fp, &wrong_sibling)
        .unwrap_err()
        .contains("codex_conflicting_sibling_detected"));

    let mut missing_target = good_snap;
    missing_target.main_pane_texts = vec!["Shared prompt line".into()];
    assert!(verify_codex_window_readback(&fp, &missing_target)
        .unwrap_err()
        .contains("codex_target_snippet_missing"));
}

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

#[test]
fn deeplink_builder_validates_uuid_and_encodes_non_local_host() {
    assert_eq!(
        build_codex_thread_deeplink(UUID_A, "local").unwrap(),
        format!("codex://threads/{UUID_A}")
    );
    assert_eq!(
        build_codex_thread_deeplink(UUID_A, "remote-ssh:devbox").unwrap(),
        format!("codex://threads/{UUID_A}?hostId=remote-ssh%3Adevbox")
    );
    assert!(build_codex_thread_deeplink("not-a-uuid", "local").is_err());
    assert!(build_codex_thread_deeplink(UUID_A, "").is_err());
}

#[test]
fn checked_sqlite_text_len_rejects_lengths_exceeding_c_int_max() {
    assert_eq!(checked_sqlite_text_len(0).unwrap(), 0);
    assert_eq!(checked_sqlite_text_len(128).unwrap(), 128);
    assert_eq!(
        checked_sqlite_text_len(c_int::MAX as usize).unwrap(),
        c_int::MAX
    );
    let err = checked_sqlite_text_len((c_int::MAX as usize).saturating_add(1)).unwrap_err();
    assert!(err.contains("i32 length limit"));
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_codex_home_and_sqlite_and_redacts_error_paths() {
    use std::os::unix::fs::symlink;

    let real_dir = TempDir::new().unwrap();
    create_codex_fixture(real_dir.path());

    let link_parent = TempDir::new().unwrap();
    let linked_home = link_parent.path().join("linked-codex-home");
    symlink(real_dir.path(), &linked_home).unwrap();
    let home_err = observe_codex_threads(&linked_home, 6).unwrap_err();
    assert!(
        home_err.starts_with("blocked:codex_home_unsafe:"),
        "{home_err}"
    );

    let sqlite_symlink_root = TempDir::new().unwrap();
    create_codex_fixture(sqlite_symlink_root.path());
    let sqlite_dir = sqlite_symlink_root.path().join("sqlite");
    let moved_sqlite_dir = sqlite_symlink_root.path().join("moved-sqlite");
    std::fs::rename(&sqlite_dir, &moved_sqlite_dir).unwrap();
    symlink(&moved_sqlite_dir, &sqlite_dir).unwrap();
    let sqlite_dir_err = observe_codex_threads(sqlite_symlink_root.path(), 6).unwrap_err();
    assert!(
        sqlite_dir_err.starts_with("blocked:codex_home_unsafe:"),
        "{sqlite_dir_err}"
    );
    let sqlite_parent_err = SqliteDb::open_readonly(&sqlite_dir.join("codex.db"))
        .err()
        .unwrap();
    assert!(
        sqlite_parent_err.starts_with("blocked:codex_sqlite_unsafe:"),
        "{sqlite_parent_err}"
    );

    let db_symlink_root = TempDir::new().unwrap();
    create_codex_fixture(db_symlink_root.path());
    let codex_db = db_symlink_root.path().join("sqlite").join("codex.db");
    let moved_db = db_symlink_root.path().join("moved-codex.db");
    std::fs::rename(&codex_db, &moved_db).unwrap();
    symlink(&moved_db, &codex_db).unwrap();
    let db_err = observe_codex_threads(db_symlink_root.path(), 6).unwrap_err();
    assert!(
        db_err.starts_with("blocked:codex_sqlite_unsafe:"),
        "{db_err}"
    );

    let missing_home = Path::new("/Users/private/.codex");
    let missing_home_err = observe_codex_threads(missing_home, 6).unwrap_err();
    assert!(
        missing_home_err.starts_with("blocked:codex_home_missing:/Users/[redacted]/.codex"),
        "{missing_home_err}"
    );
    assert!(!missing_home_err.contains("private"));

    let missing_db = Path::new("/Users/private/.codex/sqlite/codex.db");
    let missing_db_err = SqliteDb::open_readonly(missing_db).err().unwrap();
    assert!(
        missing_db_err
            .starts_with("blocked:codex_sqlite_missing:/Users/[redacted]/.codex/sqlite/codex.db"),
        "{missing_db_err}"
    );
    assert!(!missing_db_err.contains("private"));
}

#[test]
fn skips_oversized_item_json_caps_utf8_corpus_and_bounds_sibling_scan() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    let giant_text = "x".repeat(MAX_ITEM_JSON_BYTES + 1024);
    let unicode_chunk = "中".repeat(12_000);
    let unicode_chunk_2 = "界".repeat(12_000);
    let mut history_sql = String::from("DELETE FROM thread_items;\n");
    history_sql.push_str(&format!(
        "INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES \
         ('{UUID_A}', 'turn-a1', 'i-giant', 4, 4000, '{{\"type\":\"agentMessage\",\"text\":\"{giant_text}\"}}', 'agentMessage'), \
         ('{UUID_A}', 'turn-a1', 'i-utf8-1', 3, 3000, '{{\"type\":\"agentMessage\",\"text\":\"{unicode_chunk}\"}}', 'agentMessage'), \
         ('{UUID_A}', 'turn-a1', 'i-utf8-2', 2, 2000, '{{\"type\":\"agentMessage\",\"text\":\"{unicode_chunk_2}\"}}', 'agentMessage'), \
         ('{UUID_A}', 'turn-a1', 'i-normal', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"Normal unique reply after giant item\"}}', 'agentMessage');\n"
    ));

    let mut codex_sql = String::new();
    let mut state_sql = String::new();
    for i in 0..32u32 {
        let sib_id = format!("01a1c5b2-d0fd-7001-96e4-99000000{i:04x}");
        let ts = 1_700_000_000.0 + f64::from(32 - i);
        codex_sql.push_str(&format!(
            "INSERT INTO local_thread_catalog VALUES ('local', '{sib_id}', 'Same Title', 100.0, {ts}, '/tmp/ws/sib-{i}', 'vscode', 0, {ts});\n"
        ));
        state_sql.push_str(&format!(
            "INSERT INTO threads (id, archived) VALUES ('{sib_id}', 0);\n"
        ));
        history_sql.push_str(&format!(
            "INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES \
             ('{sib_id}', 'turn-sib-{i}', 'i1', 1, 1000, '{{\"type\":\"agentMessage\",\"text\":\"Sibling reply #{i:02}\"}}', 'agentMessage');\n"
        ));
    }
    exec_sql(&dir.path().join("sqlite").join("codex.db"), &codex_sql);
    exec_sql(&dir.path().join("state_5.sqlite"), &state_sql);
    exec_sql(&dir.path().join("thread_history_1.sqlite"), &history_sql);

    let dbs = CodexDbs::open(dir.path()).unwrap();
    let idx = dbs.thread_snippets(UUID_A, 256).unwrap();
    assert!(idx.corpus.len() <= MAX_THREAD_CORPUS_BYTES);
    assert!(idx.corpus.len() > 65_000);
    assert!(idx
        .snippets
        .contains(&"Normal unique reply after giant item".to_string()));
    assert!(!idx.snippets.iter().any(|s| s.starts_with("xxxx")));

    let fp = read_codex_thread_fingerprint(dir.path(), UUID_A, "local").unwrap();
    assert!(fp
        .target_snippets
        .contains(&"Normal unique reply after giant item".to_string()));
    assert!(fp
        .conflicting_sibling_snippets
        .contains(&"Sibling reply #00".to_string()));
    assert!(!fp
        .conflicting_sibling_snippets
        .contains(&"Sibling reply #31".to_string()));
    assert!(fp.conflicting_sibling_snippets.len() <= 24);
}

#[cfg(unix)]
#[test]
fn open_readonly_flags_symlinked_parent_even_when_target_lacks_db() {
    use std::os::unix::fs::symlink;

    let dir = TempDir::new().unwrap();
    let real_empty = dir.path().join("real-empty");
    std::fs::create_dir_all(&real_empty).unwrap();
    let linked_parent = dir.path().join("linked-sqlite");
    symlink(&real_empty, &linked_parent).unwrap();

    let err = SqliteDb::open_readonly(&linked_parent.join("codex.db"))
        .err()
        .unwrap();
    assert!(err.starts_with("blocked:codex_sqlite_unsafe:"), "{err}");
}

#[test]
fn noisy_thread_turns_do_not_evict_older_failed_or_in_progress_threads_and_snippets_are_capped() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    let older_failed = "01a1c5b2-d0fd-7001-96e4-aaaa00000001";
    let older_working = "01a1c5b2-d0fd-7001-96e4-aaaa00000002";
    let noisy_failed = "01a1c5b2-d0fd-7001-96e4-bbbb00000001";
    let noisy_working = "01a1c5b2-d0fd-7001-96e4-bbbb00000002";

    let mut codex_sql = String::from(
        "DELETE FROM local_thread_catalog; DELETE FROM active_chat_turns; DELETE FROM automation_runs;\n",
    );
    let mut state_sql = String::from("DELETE FROM threads; DELETE FROM thread_read_receipts;\n");
    let mut history_sql = String::from("DELETE FROM thread_turns; DELETE FROM thread_items;\n");

    for (idx, (id, title)) in [
        (older_failed, "Older Failed"),
        (older_working, "Older InProgress"),
        (noisy_failed, "Noisy Failed"),
        (noisy_working, "Noisy InProgress"),
    ]
    .into_iter()
    .enumerate()
    {
        let ts = 1_700_000_000.0 + (idx as f64);
        codex_sql.push_str(&format!(
            "INSERT INTO local_thread_catalog VALUES ('local', '{id}', '{title}', 100.0, {ts}, '/tmp/ws/{idx}', 'vscode', 0, {ts});\n"
        ));
        state_sql.push_str(&format!(
            "INSERT INTO threads (id, archived) VALUES ('{id}', 0);\n"
        ));
    }

    for i in 0..8u32 {
        let idle_id = format!("01a1c5b2-d0fd-7001-96e4-cccc0000{i:04x}");
        let ts = 1_700_001_000.0 + f64::from(i);
        codex_sql.push_str(&format!(
            "INSERT INTO local_thread_catalog VALUES ('local', '{idle_id}', 'Idle {i}', 100.0, {ts}, '/tmp/ws/idle-{i}', 'vscode', 0, {ts});\n"
        ));
        state_sql.push_str(&format!(
            "INSERT INTO threads (id, archived) VALUES ('{idle_id}', 0);\n"
        ));
        history_sql.push_str(&format!(
            "INSERT INTO thread_turns VALUES ('{idle_id}', 'turn-idle-{i}', 1, 'completed', NULL);\n"
        ));
    }

    history_sql.push_str(&format!(
        "INSERT INTO thread_turns VALUES ('{older_failed}', 'turn-of-1', 1, 'failed', '{{\"message\":\"old\"}}');\n"
    ));
    state_sql.push_str(&format!(
        "INSERT INTO thread_read_receipts VALUES ('{older_failed}', 'turn-of-1', 'rev-of', 'turn-of-1');\n"
    ));
    state_sql.push_str(&format!(
        "INSERT INTO thread_read_receipts VALUES ('{noisy_failed}', 'turn-nf-0', 'rev-nf', 'turn-nf-0');\n"
    ));
    history_sql.push_str(&format!(
        "INSERT INTO thread_turns VALUES ('{older_working}', 'turn-ow-1', 1, 'inProgress', NULL);\n"
    ));
    for i in 0..70u32 {
        history_sql.push_str(&format!(
            "INSERT INTO thread_turns VALUES ('{noisy_failed}', 'turn-nf-{i}', {i}, 'failed', '{{\"message\":\"noisy\"}}');\n"
        ));
    }
    for i in 0..260u32 {
        history_sql.push_str(&format!(
            "INSERT INTO thread_turns VALUES ('{noisy_working}', 'turn-nw-{i}', {i}, 'inProgress', NULL);\n"
        ));
    }

    for i in 0..(MAX_THREAD_SNIPPETS + 48) {
        history_sql.push_str(&format!(
            "INSERT INTO thread_items (thread_id, turn_id, item_id, rollout_ordinal, created_at_ms, item_json, item_type) VALUES \
             ('{older_working}', 'turn-ow-1', 'item-{i}', {i}, 1000, '{{\"type\":\"agentMessage\",\"text\":\"Unique snippet line number {i:04}\"}}', 'agentMessage');\n"
        ));
    }

    exec_sql(&dir.path().join("sqlite").join("codex.db"), &codex_sql);
    exec_sql(&dir.path().join("state_5.sqlite"), &state_sql);
    exec_sql(&dir.path().join("thread_history_1.sqlite"), &history_sql);

    let dbs = CodexDbs::open(dir.path()).unwrap();
    let priority_ids = dbs.load_priority_turn_ids().unwrap();
    assert!(priority_ids.contains(older_failed));
    assert!(priority_ids.contains(older_working));
    assert!(priority_ids.contains(noisy_failed));
    assert!(priority_ids.contains(noisy_working));

    let observed = observe_codex_threads(dir.path(), 4).unwrap();
    let observed_ids: BTreeSet<&str> = observed.iter().map(|o| o.thread_id.as_str()).collect();
    assert!(observed_ids.contains(older_failed));
    assert!(observed_ids.contains(older_working));

    let idx = dbs.thread_snippets(older_working, 1024).unwrap();
    assert_eq!(idx.snippets.len(), MAX_THREAD_SNIPPETS);
    assert!(idx.snippets.len() <= MAX_THREAD_SNIPPETS);
}

#[test]
fn excludes_attached_and_spawned_child_threads_while_retaining_root_threads() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());

    let state_db = dir.path().join("state_5.sqlite");
    exec_sql(
        &state_db,
        &format!(
            "ALTER TABLE threads ADD COLUMN attached_thread_parent_id TEXT;
             UPDATE threads SET attached_thread_parent_id = '{UUID_C}' WHERE id = '{UUID_A}';
             UPDATE threads SET attached_thread_parent_id = '' WHERE id = '{UUID_B}';"
        ),
    );

    let after_parent_col = observe_codex_threads(dir.path(), 10).unwrap();
    let ids_col_only: Vec<&str> = after_parent_col
        .iter()
        .map(|r| r.thread_id.as_str())
        .collect();
    assert!(!ids_col_only.contains(&UUID_A));
    assert!(ids_col_only.contains(&UUID_B));

    exec_sql(
        &state_db,
        &format!(
            "CREATE TABLE thread_spawn_edges (
                 parent_thread_id TEXT NOT NULL,
                 child_thread_id TEXT NOT NULL
             );
             INSERT INTO thread_spawn_edges (parent_thread_id, child_thread_id)
             VALUES ('{UUID_C}', '{UUID_D}');"
        ),
    );

    let after_both = observe_codex_threads(dir.path(), 10).unwrap();
    let ids_both: Vec<&str> = after_both.iter().map(|r| r.thread_id.as_str()).collect();
    assert_eq!(ids_both, vec![UUID_C, UUID_E, UUID_B, UUID_F, UUID_G]);
}

#[test]
fn status_priority_rank_orders_attention_error_unread_working_idle_under_limit() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let unique_working = "01a1c5b2-d0fd-7001-96e4-777700000001";
    exec_sql(
        &dir.path().join("sqlite").join("codex.db"),
        &format!(
            "INSERT INTO local_thread_catalog VALUES \
             ('local', '{unique_working}', 'Deploy Staging', 100.0, 1700000010.0, '/tmp/ws/deploy', 'vscode', 0, 1700000010.0); \
             INSERT INTO active_chat_turns VALUES ('default', 'a', 'u', '{unique_working}', 'launch-2', 1700000010000);"
        ),
    );
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!("INSERT INTO threads (id, archived) VALUES ('{unique_working}', 0);"),
    );
    exec_sql(
        &dir.path().join("thread_history_1.sqlite"),
        &format!(
            "INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json) \
             VALUES ('{unique_working}', 'turn-u1', 1, 'inProgress', NULL);"
        ),
    );

    let limited = observe_codex_threads(dir.path(), 6).unwrap();
    let limited_statuses: Vec<CodexObservedStatus> =
        limited.iter().map(|r| r.status.clone()).collect();
    assert_eq!(
        limited_statuses,
        vec![
            CodexObservedStatus::Error,
            CodexObservedStatus::Unread,
            CodexObservedStatus::Unread,
            CodexObservedStatus::Working,
            CodexObservedStatus::Working,
            CodexObservedStatus::Working,
        ]
    );

    let mut all = observe_codex_threads(dir.path(), 10).unwrap();
    let signals = CodexLiveWindowSignals {
        is_frontmost: false,
        toolbar_project: None,
        active_sidebar_texts: Vec::new(),
        attention_sidebar_titles: vec!["Deploy Staging".into()],
        ..Default::default()
    };
    assert_eq!(apply_codex_window_signals(&mut all, &signals), None);
    assert_eq!(all[0].thread_id, unique_working);
    assert_eq!(all[0].status, CodexObservedStatus::NeedsAttention);
    assert_eq!(all[0].watermark, "turn-u1::1700000010000:attention");
    assert_eq!(all[1].status, CodexObservedStatus::Error);
    assert_eq!(all[2].status, CodexObservedStatus::Unread);
    assert_eq!(all[4].status, CodexObservedStatus::Working);
    assert_eq!(all[6].status, CodexObservedStatus::Idle);
}

#[test]
fn apply_codex_window_signals_handles_duplicate_working_titles_and_frontmost_unread_acknowledgement(
) {
    let obs = |id: &str, title: &str, ws: &str, status: CodexObservedStatus, ts: u64, wm: &str| {
        CodexThreadObservation {
            thread_id: id.into(),
            host_id: "local".into(),
            display_title: title.into(),
            workspace_path: ws.into(),
            status,
            updated_at_ms: ts,
            watermark: wm.into(),
        }
    };

    let mut duplicate_working = vec![
        obs(
            UUID_A,
            "Same Title",
            "/tmp/ws/micro-input",
            CodexObservedStatus::Working,
            2_000,
            "wm-a",
        ),
        obs(
            UUID_B,
            "Same Title",
            "/tmp/ws/micro-input",
            CodexObservedStatus::Working,
            1_000,
            "wm-b",
        ),
    ];
    let dup_signals = CodexLiveWindowSignals {
        is_frontmost: false,
        toolbar_project: None,
        active_sidebar_texts: Vec::new(),
        attention_sidebar_titles: vec!["Same Title".into()],
        ..Default::default()
    };
    assert_eq!(
        apply_codex_window_signals(&mut duplicate_working, &dup_signals),
        None
    );
    assert_eq!(duplicate_working[0].status, CodexObservedStatus::Working);
    assert_eq!(duplicate_working[1].status, CodexObservedStatus::Working);

    let mut unread_rows = vec![
        obs(
            UUID_D,
            "Unread Receipt",
            "/tmp/ws/micro-input",
            CodexObservedStatus::Unread,
            3_000,
            "wm-d",
        ),
        obs(
            UUID_E,
            "Ambiguous Unread",
            "/tmp/ws/micro-input",
            CodexObservedStatus::Unread,
            2_500,
            "wm-e",
        ),
        obs(
            UUID_F,
            "Ambiguous Unread",
            "/tmp/ws/micro-input",
            CodexObservedStatus::Idle,
            1_500,
            "wm-f",
        ),
    ];

    let background_signals = CodexLiveWindowSignals {
        is_frontmost: false,
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Unread Receipt".into()],
        attention_sidebar_titles: Vec::new(),
        ..Default::default()
    };
    assert_eq!(
        apply_codex_window_signals(&mut unread_rows, &background_signals),
        None
    );
    assert_eq!(unread_rows[0].status, CodexObservedStatus::Unread);

    let wrong_project_signals = CodexLiveWindowSignals {
        is_frontmost: true,
        toolbar_project: Some("other-project".into()),
        active_sidebar_texts: vec!["Unread Receipt".into()],
        attention_sidebar_titles: Vec::new(),
        ..Default::default()
    };
    assert_eq!(
        apply_codex_window_signals(&mut unread_rows, &wrong_project_signals),
        None
    );
    assert_eq!(unread_rows[0].status, CodexObservedStatus::Unread);

    let ambiguous_title_signals = CodexLiveWindowSignals {
        is_frontmost: true,
        toolbar_project: Some("micro-input".into()),
        active_sidebar_texts: vec!["Ambiguous Unread".into()],
        attention_sidebar_titles: Vec::new(),
        ..Default::default()
    };
    assert_eq!(
        apply_codex_window_signals(&mut unread_rows, &ambiguous_title_signals),
        None
    );
    assert_eq!(unread_rows[1].status, CodexObservedStatus::Unread);

    let valid_frontmost_signals = CodexLiveWindowSignals {
        is_frontmost: true,
        toolbar_project: Some("Micro-Input".into()),
        active_sidebar_texts: vec!["Unread Receipt".into(), "1m".into()],
        attention_sidebar_titles: Vec::new(),
        ..Default::default()
    };
    let ack = apply_codex_window_signals(&mut unread_rows, &valid_frontmost_signals);
    assert_eq!(
        ack,
        Some((
            UUID_D.to_string(),
            "local".to_string(),
            "/tmp/ws/micro-input".to_string(),
            "wm-d".to_string(),
        ))
    );
    assert_eq!(unread_rows[0].thread_id, UUID_E);
    assert_eq!(unread_rows[0].status, CodexObservedStatus::Unread);
    assert_eq!(unread_rows[1].thread_id, UUID_D);
    assert_eq!(unread_rows[1].status, CodexObservedStatus::Idle);
}

#[test]
fn read_failed_turn_is_idle_and_frontmost_window_acknowledges_error_thread() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!("UPDATE thread_read_receipts SET first_unread_turn = NULL WHERE thread_id = '{UUID_C}';"),
    );

    let rows = observe_codex_threads(dir.path(), 10).unwrap();
    let row_c = rows.iter().find(|r| r.thread_id == UUID_C).unwrap();
    assert_eq!(row_c.status, CodexObservedStatus::Idle);

    let mut errored_rows = vec![CodexThreadObservation {
        thread_id: UUID_C.into(),
        host_id: "remote-ssh:devbox".into(),
        display_title: "Remote Fail".into(),
        workspace_path: "/srv/app".into(),
        status: CodexObservedStatus::Error,
        updated_at_ms: 1_700_000_080_000,
        watermark: "turn-c1:turn-c1:1700000080000".into(),
    }];
    let signals = CodexLiveWindowSignals {
        is_frontmost: true,
        toolbar_project: Some("app".into()),
        active_sidebar_texts: vec!["Remote Fail".into()],
        attention_sidebar_titles: Vec::new(),
        attention_windows: vec![(Some("app".into()), Vec::new())],
    };
    let ack = apply_codex_window_signals(&mut errored_rows, &signals);
    assert_eq!(
        ack,
        Some((
            UUID_C.to_string(),
            "remote-ssh:devbox".to_string(),
            "/srv/app".to_string(),
            "turn-c1:turn-c1:1700000080000".to_string(),
        ))
    );
    assert_eq!(errored_rows[0].status, CodexObservedStatus::Idle);
}

#[test]
fn multi_window_attention_scopes_by_project_and_child_threads_roll_up_to_root() {
    let mut multi_ws = vec![
        CodexThreadObservation {
            thread_id: UUID_A.into(),
            host_id: "local".into(),
            display_title: "Shared Title".into(),
            workspace_path: "/tmp/ws/repo-a".into(),
            status: CodexObservedStatus::Working,
            updated_at_ms: 2_000,
            watermark: "wm-a".into(),
        },
        CodexThreadObservation {
            thread_id: UUID_B.into(),
            host_id: "local".into(),
            display_title: "Shared Title".into(),
            workspace_path: "/tmp/ws/repo-b".into(),
            status: CodexObservedStatus::Working,
            updated_at_ms: 1_900,
            watermark: "wm-b".into(),
        },
    ];
    let multi_signals = CodexLiveWindowSignals {
        is_frontmost: false,
        toolbar_project: Some("repo-a".into()),
        active_sidebar_texts: Vec::new(),
        attention_sidebar_titles: vec!["Shared Title".into()],
        attention_windows: vec![
            (Some("repo-a".into()), Vec::new()),
            (Some("repo-b".into()), vec!["Shared Title".into()]),
        ],
    };
    assert_eq!(
        apply_codex_window_signals(&mut multi_ws, &multi_signals),
        None
    );
    assert_eq!(multi_ws[0].thread_id, UUID_B);
    assert_eq!(multi_ws[0].status, CodexObservedStatus::NeedsAttention);
    assert_eq!(multi_ws[0].watermark, "wm-b:attention");
    assert_eq!(multi_ws[1].thread_id, UUID_A);
    assert_eq!(multi_ws[1].status, CodexObservedStatus::Working);

    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let root_work = "01a1c5b2-d0fd-7001-96e4-dddd00000001";
    let mid_child = "01a1c5b2-d0fd-7001-96e4-dddd00000002";
    let leaf_work = "01a1c5b2-d0fd-7001-96e4-dddd00000003";
    let root_err = "01a1c5b2-d0fd-7001-96e4-dddd00000004";
    let child_err = "01a1c5b2-d0fd-7001-96e4-dddd00000005";
    let cyc_a = "01a1c5b2-d0fd-7001-96e4-dddd00000006";
    let cyc_b = "01a1c5b2-d0fd-7001-96e4-dddd00000007";

    let mut codex_sql = String::from(
        "DELETE FROM local_thread_catalog; DELETE FROM active_chat_turns; DELETE FROM automation_runs;\n",
    );
    let mut state_sql = String::from(
        "DELETE FROM threads; DELETE FROM thread_read_receipts;\n\
         ALTER TABLE threads ADD COLUMN attached_thread_parent_id TEXT;\n\
         CREATE TABLE thread_spawn_edges (parent_thread_id TEXT NOT NULL, child_thread_id TEXT NOT NULL);\n",
    );
    let mut history_sql = String::from("DELETE FROM thread_turns; DELETE FROM thread_items;\n");

    for (idx, (id, title)) in [
        (root_work, "Older Root With Working Grandchild"),
        (root_err, "Older Root With Errored Child"),
        (mid_child, "Mid Child"),
        (leaf_work, "Leaf Working Child"),
        (child_err, "Errored Child"),
        (cyc_a, "Cycle A"),
        (cyc_b, "Cycle B"),
    ]
    .into_iter()
    .enumerate()
    {
        let ts = 1_700_000_001.0 + (idx as f64);
        codex_sql.push_str(&format!(
            "INSERT INTO local_thread_catalog VALUES ('local', '{id}', '{title}', 100.0, {ts}, '/tmp/ws/{idx}', 'vscode', 0, {ts});\n"
        ));
    }
    state_sql.push_str(&format!(
        "INSERT INTO threads (id, archived, attached_thread_parent_id) VALUES \
         ('{root_work}', 0, NULL), \
         ('{mid_child}', 0, '{root_work}'), \
         ('{leaf_work}', 0, NULL), \
         ('{root_err}', 0, NULL), \
         ('{child_err}', 0, '{root_err}'), \
         ('{cyc_a}', 0, '{cyc_b}'), \
         ('{cyc_b}', 0, '{cyc_a}');\n\
         INSERT INTO thread_spawn_edges VALUES ('{mid_child}', '{leaf_work}');\n\
         INSERT INTO thread_read_receipts VALUES ('{child_err}', 'turn-ce-1', 'rev-ce', 'turn-ce-1');\n"
    ));
    history_sql.push_str(&format!(
        "INSERT INTO thread_turns VALUES \
         ('{root_work}', 'turn-rw-1', 1, 'completed', NULL), \
         ('{leaf_work}', 'turn-lw-1', 1, 'inProgress', NULL), \
         ('{root_err}', 'turn-re-1', 1, 'completed', NULL), \
         ('{child_err}', 'turn-ce-1', 1, 'failed', '{{\"message\":\"subagent boom\"}}'), \
         ('{cyc_a}', 'turn-ca-1', 1, 'inProgress', NULL);\n"
    ));
    for i in 0..8u32 {
        let idle_id = format!("01a1c5b2-d0fd-7001-96e4-eeee0000{i:04x}");
        let ts = 1_700_005_000.0 + f64::from(i);
        codex_sql.push_str(&format!(
            "INSERT INTO local_thread_catalog VALUES ('local', '{idle_id}', 'Idle {i}', 100.0, {ts}, '/tmp/ws/idle-{i}', 'vscode', 0, {ts});\n"
        ));
        state_sql.push_str(&format!(
            "INSERT INTO threads (id, archived, attached_thread_parent_id) VALUES ('{idle_id}', 0, NULL);\n"
        ));
        history_sql.push_str(&format!(
            "INSERT INTO thread_turns VALUES ('{idle_id}', 'turn-idle-{i}', 1, 'completed', NULL);\n"
        ));
    }

    exec_sql(&dir.path().join("sqlite").join("codex.db"), &codex_sql);
    exec_sql(&dir.path().join("state_5.sqlite"), &state_sql);
    exec_sql(&dir.path().join("thread_history_1.sqlite"), &history_sql);

    let observed = observe_codex_threads(dir.path(), 4).unwrap();
    assert_eq!(observed[0].thread_id, root_err);
    assert_eq!(observed[0].status, CodexObservedStatus::Error);
    assert!(observed[0].watermark.ends_with(":suberror:turn-ce-1"));
    assert_eq!(observed[1].thread_id, root_work);
    assert_eq!(observed[1].status, CodexObservedStatus::Working);
    assert!(observed[1].watermark.ends_with(":subwork"));
    assert!(observed.iter().all(|o| {
        !matches!(
            o.thread_id.as_str(),
            id if id == mid_child || id == leaf_work || id == child_err || id == cyc_a || id == cyc_b
        )
    }));
}

#[test]
fn codex_observation_cache_skips_redundant_sqlite_reads_and_invalidates_on_wal_write() {
    let dir = tempfile::TempDir::new().unwrap();
    test_support::create_codex_fixture(dir.path());
    let history_db = dir.path().join("thread_history_1.sqlite");
    let c_path = CString::new(history_db.to_str().unwrap()).unwrap();
    let mut raw_writer: *mut sqlite3 = std::ptr::null_mut();
    let open_rc = unsafe {
        sqlite3_open_v2(
            c_path.as_ptr(),
            &mut raw_writer,
            0x0000_0002 | 0x0000_0004,
            std::ptr::null(),
        )
    };
    let writer = SqliteDb { ptr: raw_writer };
    assert_eq!(open_rc, SQLITE_OK);
    let run_writer = |sql: &str| {
        let c_sql = CString::new(sql).unwrap();
        let mut errmsg: *mut c_char = std::ptr::null_mut();
        let rc = unsafe {
            sqlite3_exec(
                writer.ptr,
                c_sql.as_ptr(),
                None,
                std::ptr::null_mut(),
                &mut errmsg,
            )
        };
        if !errmsg.is_null() {
            unsafe { sqlite3_free(errmsg.cast()) };
        }
        assert_eq!(rc, SQLITE_OK);
    };
    run_writer("PRAGMA journal_mode=WAL;");
    run_writer("PRAGMA wal_autocheckpoint=0;");
    run_writer("SELECT COUNT(*) FROM thread_turns;");

    let mut cache = CodexObservationCache::new();
    let first = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(cache.stats(), (0, 1));
    assert!(!first.is_empty());

    let second = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(cache.stats(), (1, 1));
    assert_eq!(second, first);

    let third = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(cache.stats(), (2, 1));
    assert_eq!(third, first);

    run_writer(&format!(
        "INSERT INTO thread_turns(thread_id, turn_id, status, rollout_ordinal) VALUES ('{}', 'turn-live-wal', 'inProgress', 99);",
        test_support::UUID_F
    ));
    let updated = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(cache.stats(), (2, 2));
    assert_eq!(
        updated
            .iter()
            .find(|o| o.thread_id == test_support::UUID_F)
            .unwrap()
            .status,
        CodexObservedStatus::Working
    );

    let cached_again = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(cache.stats(), (3, 2));
    assert_eq!(cached_again, updated);

    std::fs::write(dir.path().join("logs_2.sqlite-wal"), b"unrelated log bytes").unwrap();
    let unaffected = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(cache.stats(), (4, 2));
    assert_eq!(unaffected, updated);
    drop(writer);

    let empty_dir = tempfile::TempDir::new().unwrap();
    let mut err_cache = CodexObservationCache::new();
    assert!(err_cache.observe(empty_dir.path(), 64).is_err());
    assert_eq!(err_cache.stats(), (0, 1));
    assert!(err_cache.observe(empty_dir.path(), 64).is_err());
    assert_eq!(err_cache.stats(), (1, 1));
    test_support::create_codex_fixture(empty_dir.path());
    assert!(err_cache.observe(empty_dir.path(), 64).is_ok());
    assert_eq!(err_cache.stats(), (1, 2));
}

#[cfg(unix)]
#[test]
fn cached_reader_tracks_replacement_removal_and_rejects_symlinks() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let mut cache = CodexObservationCache::new();
    let original = cache.observe(dir.path(), 64).unwrap();
    let state = dir.path().join("state_5.sqlite");
    let replacement = dir.path().join("replacement");
    std::fs::copy(&state, &replacement).unwrap();
    exec_sql(&replacement, "UPDATE threads SET archived=1");
    std::fs::rename(&replacement, &state).unwrap();
    assert_ne!(cache.observe(dir.path(), 64).unwrap(), original);
    std::fs::rename(&state, &replacement).unwrap();
    assert!(cache
        .observe(dir.path(), 64)
        .unwrap_err()
        .contains("sqlite_missing"));
    std::os::unix::fs::symlink(&replacement, &state).unwrap();
    assert!(cache
        .observe(dir.path(), 64)
        .unwrap_err()
        .contains("sqlite_unsafe"));
}

#[test]
fn reader_releases_transactions_after_error_and_panic() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let path = dir.path().join("state_5.sqlite");
    let db = SqliteDb::open_readonly(&path).unwrap();
    for (pragma, expected) in [("query_only", 1), ("temp_store", 2), ("cache_size", -4096)] {
        let mut stmt = db.prepare(&format!("PRAGMA {pragma}")).unwrap();
        assert!(stmt.step().unwrap());
        assert_eq!(stmt.col_int64(0), expected);
    }
    let failed = db.transaction(|db| {
        db.query_text_set("SELECT id FROM threads")?;
        db.query_text_set("SELECT id FROM nonexistent")
    });
    assert!(failed.is_err());
    let panic = std::panic::catch_unwind(|| {
        let _: Result<(), String> = db.transaction(|db| {
            db.query_text_set("SELECT id FROM threads")?;
            panic!("interrupted observation");
        });
    });
    assert!(panic.is_err());
    exec_sql(&path, "UPDATE threads SET archived=1");
    db.transaction(|db| db.query_text_set("SELECT id FROM threads"))
        .unwrap();
}

#[test]
fn commit_during_snapshot_is_visible_on_next_read() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("history.sqlite");
    exec_sql(&path,"PRAGMA journal_mode=WAL; CREATE TABLE turns(status TEXT); INSERT INTO turns VALUES ('failed');");
    let mut slot = None;
    let reader = Reader::sync(&mut slot, path.clone()).unwrap();
    let statuses = |db: &SqliteDb| db.query_text_set("SELECT status FROM turns");
    reader
        .read(|db, data| {
            *data = Some(statuses(db)?);
            exec_sql(&path, "UPDATE turns SET status='inProgress'");
            assert_eq!(statuses(db)?, BTreeSet::from(["failed".to_string()]));
            Ok(())
        })
        .unwrap();
    let next = Reader::sync(&mut slot, path)
        .unwrap()
        .load(statuses)
        .unwrap();
    assert_eq!(*next, BTreeSet::from(["inProgress".to_string()]));
}

#[test]
fn partial_history_hit_uses_the_transaction_snapshot() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let path = dir.path().join("thread_history_1.sqlite");
    exec_sql(
        &path,
        "PRAGMA journal_mode=WAL; UPDATE thread_turns SET rollout_ordinal=2",
    );
    let mut cache = CodexObservationCache::new();
    cache.observe(dir.path(), 1).unwrap();
    let history = Reader::sync(&mut cache.history, path.clone()).unwrap();
    // A commit between the poll stamp and the first transaction read must
    // also refresh the old priority set when filling missing latest turns.
    exec_sql(&path, "UPDATE thread_turns SET status='completed'");
    let catalog = cache.catalog.as_ref().unwrap().data.as_ref().unwrap();
    let state = cache.state.as_ref().unwrap().data.as_ref().unwrap();
    let rows = history
        .read(|db, data| observe_history(db, data, catalog, state, 64))
        .unwrap();
    assert_eq!(rows, observe_codex_threads(dir.path(), 64).unwrap());
}

#[test]
fn priority_limits_apply_to_distinct_threads_per_status() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("thread_history_1.sqlite");
    exec_sql(
        &path,
        "CREATE TABLE thread_turns(thread_id TEXT, status TEXT);
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<257)
        INSERT INTO thread_turns SELECT 'working-'||i, 'inProgress' FROM n;
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<65)
        INSERT INTO thread_turns SELECT 'failed-'||i, 'failed' FROM n;
        INSERT INTO thread_turns VALUES ('failed-1','failed'), ('working-1','inProgress');",
    );
    let ids = load_raw_priority_turn_ids(&SqliteDb::open_readonly(&path).unwrap()).unwrap();
    assert_eq!(ids.len(), 320);
    for prefix in ["working", "failed"] {
        assert!(ids.contains(&format!("{prefix}-1")));
        assert!(!ids.contains(&format!("{prefix}-2")));
        assert!(ids.contains(&format!("{prefix}-3")));
    }
}

#[test]
fn state_archived_query_uses_covering_index_and_filters_archived_threads() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("state_5.sqlite");
    exec_sql(
        &path,
        "CREATE TABLE threads (
             id TEXT PRIMARY KEY,
             archived INTEGER NOT NULL DEFAULT 0,
             recency_at_ms INTEGER NOT NULL DEFAULT 0,
             attached_thread_parent_id TEXT
         );
         CREATE TABLE thread_read_receipts (
             thread_id TEXT PRIMARY KEY NOT NULL,
             first_unread_turn TEXT
         );
         CREATE INDEX idx_threads_archive_recency_at_ms
             ON threads(archived, recency_at_ms DESC, id DESC)
             WHERE archived = 1;
         INSERT INTO threads (id, archived, recency_at_ms) VALUES
             ('01a1c5b2-d0fd-7001-96e4-f8395067a8f0', 0, 100),
             ('01a1c5b2-d0fd-7001-96e4-f8395067a8f1', 1, 200),
             ('01a1c5b2-d0fd-7001-96e4-f8395067a8f2', 1, 300);",
    );

    let db = SqliteDb::open_readonly(&path).unwrap();
    let mut plan_stmt = db
        .prepare("EXPLAIN QUERY PLAN SELECT id FROM threads WHERE archived = 1 LIMIT 4096")
        .unwrap();
    let mut details = Vec::new();
    while plan_stmt.step().unwrap() {
        details.push(plan_stmt.col_text(3).unwrap());
    }
    assert!(
        details
            .iter()
            .any(|line| line.contains("COVERING INDEX idx_threads_archive_recency_at_ms")),
        "expected covering index plan, got: {details:?}"
    );

    let state = load_state(&db).unwrap();
    assert_eq!(
        state.archived_ids,
        BTreeSet::from([
            "01a1c5b2-d0fd-7001-96e4-f8395067a8f1".to_string(),
            "01a1c5b2-d0fd-7001-96e4-f8395067a8f2".to_string(),
        ])
    );
}

#[test]
fn incremental_history_watermark_tracks_new_turns_transitions_and_promotions_with_zero_full_scans()
{
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let history = dir.path().join("thread_history_1.sqlite");
    exec_sql(
        &history,
        "PRAGMA journal_mode=WAL; UPDATE thread_turns SET rollout_ordinal = rollout_ordinal;",
    );

    let mut cache = CodexObservationCache::new();
    let initial = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(
        initial
            .iter()
            .find(|o| o.thread_id == UUID_F)
            .unwrap()
            .status,
        CodexObservedStatus::Idle
    );
    assert_eq!(cache.history_full_scans(), 1);

    // 1. Unrelated thread_items write bumps data_version with 0 full scans.
    exec_sql(
        &history,
        &format!(
            "INSERT INTO thread_items VALUES ('{UUID_F}', 'turn-f1', 'i-new', 2, 3000, '{{\"type\":\"agentMessage\",\"text\":\"chunk\"}}', 'agentMessage');"
        ),
    );
    let after_item = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(after_item, initial);
    assert_eq!(
        cache.history_full_scans(),
        1,
        "thread_items WAL write must not trigger full priority scan"
    );

    // 2. Insert new inProgress turn -> immediately Working with 0 full scans.
    exec_sql(
        &history,
        &format!(
            "INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json) \
             VALUES ('{UUID_F}', 'turn-f2', 2, 'inProgress', NULL);"
        ),
    );
    let working = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(
        working
            .iter()
            .find(|o| o.thread_id == UUID_F)
            .unwrap()
            .status,
        CodexObservedStatus::Working
    );
    assert_eq!(cache.history_full_scans(), 1);

    // 3. Transition inProgress -> failed in-place (with unread receipt) -> Error with 0 full scans.
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!(
            "INSERT OR REPLACE INTO thread_read_receipts (thread_id, first_unread_turn, revision, last_published_turn) \
             VALUES ('{UUID_F}', 'turn-f2', 'rev-f2', 'turn-f2');"
        ),
    );
    exec_sql(
        &history,
        &format!(
            "UPDATE thread_turns SET status = 'failed', error_json = '{{\"message\":\"oops\"}}' \
             WHERE thread_id = '{UUID_F}' AND turn_id = 'turn-f2';"
        ),
    );
    let failed = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(
        failed
            .iter()
            .find(|o| o.thread_id == UUID_F)
            .unwrap()
            .status,
        CodexObservedStatus::Error
    );
    assert_eq!(cache.history_full_scans(), 1);

    // 4. Transition failed -> completed in-place -> Unread (matches fresh full scan) with 0 full scans.
    exec_sql(
        &history,
        &format!(
            "UPDATE thread_turns SET status = 'completed', error_json = NULL \
             WHERE thread_id = '{UUID_F}' AND turn_id = 'turn-f2';"
        ),
    );
    let completed = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(
        completed
            .iter()
            .find(|o| o.thread_id == UUID_F)
            .unwrap()
            .status,
        CodexObservedStatus::Unread
    );
    assert_eq!(cache.history_full_scans(), 1);
    assert_eq!(completed, observe_codex_threads(dir.path(), 64).unwrap());

    // 5. Promotion past the 64-thread failed cap: completing rank #1 promotes rank #65 with 0 full scans.
    let promo_path = dir.path().join("promo_history.sqlite");
    exec_sql(
        &promo_path,
        "PRAGMA journal_mode=WAL;
         CREATE TABLE thread_turns(thread_id TEXT, status TEXT);
         CREATE INDEX idx_promo_tid ON thread_turns(thread_id);
         WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<66)
         INSERT INTO thread_turns SELECT printf('failed-%03d', i), 'failed' FROM n;",
    );
    let promo_db = SqliteDb::open_readonly(&promo_path).unwrap();
    let mut tracker = PriorityTurnTracker::full_scan(&promo_db).unwrap();
    assert_eq!(tracker.full_scans, 1);
    let ids = tracker.raw_priority_turn_ids();
    assert_eq!(ids.len(), 64);
    assert!(ids.contains("failed-066"));
    assert!(!ids.contains("failed-002"));

    exec_sql(
        &promo_path,
        "UPDATE thread_turns SET status = 'completed' WHERE thread_id = 'failed-066';",
    );
    tracker.refresh_in_tx(&promo_db).unwrap();
    let after_ids = tracker.raw_priority_turn_ids();
    assert_eq!(after_ids.len(), 64);
    assert!(!after_ids.contains("failed-066"));
    assert!(after_ids.contains("failed-002"));
    assert_eq!(tracker.full_scans, 1);
}

#[test]
fn incremental_history_watermark_resets_to_full_scan_on_regression_schema_or_db_replacement() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let history = dir.path().join("thread_history_1.sqlite");
    exec_sql(
        &history,
        "PRAGMA journal_mode=WAL; UPDATE thread_turns SET rollout_ordinal = rollout_ordinal;",
    );

    let mut cache = CodexObservationCache::new();
    let _ = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(cache.history_full_scans(), 1);

    // 1. Tail delete causing MAX(rowid) regression must reset to full scan.
    exec_sql(
        &history,
        &format!("DELETE FROM thread_turns WHERE thread_id = '{UUID_F}';"),
    );
    let after_delete = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(after_delete, observe_codex_threads(dir.path(), 64).unwrap());
    assert_eq!(
        cache.history_full_scans(),
        2,
        "rowid regression must trigger full scan reset"
    );

    // 2. Schema version change (CREATE INDEX) must reset to full scan.
    exec_sql(
        &history,
        "CREATE INDEX idx_turns_tid_ord ON thread_turns(thread_id, rollout_ordinal);",
    );
    let after_schema = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(after_schema, observe_codex_threads(dir.path(), 64).unwrap());
    assert_eq!(
        cache.history_full_scans(),
        3,
        "schema_version change must trigger full scan reset"
    );

    // 3. Atomic DB replacement changing (dev, ino) must reset to full scan.
    let replacement = dir.path().join("thread_history_replacement.sqlite");
    exec_sql(&history, "PRAGMA wal_checkpoint(TRUNCATE);");
    std::fs::copy(&history, &replacement).unwrap();
    exec_sql(
        &replacement,
        &format!(
            "PRAGMA journal_mode=DELETE;
             INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json) \
             VALUES ('{UUID_F}', 'turn-replaced', 5, 'inProgress', NULL);"
        ),
    );
    let _ = std::fs::remove_file(dir.path().join("thread_history_1.sqlite-wal"));
    let _ = std::fs::remove_file(dir.path().join("thread_history_1.sqlite-shm"));
    std::fs::rename(&replacement, &history).unwrap();
    let after_replace = cache.observe(dir.path(), 64).unwrap();
    assert_eq!(
        after_replace
            .iter()
            .find(|o| o.thread_id == UUID_F)
            .unwrap()
            .status,
        CodexObservedStatus::Working
    );
    assert_eq!(
        cache.history_full_scans(),
        4,
        "file replacement must trigger full scan reset"
    );
}

#[test]
fn incremental_history_watermark_15000_row_wal_updates_stay_fast_and_exact() {
    let dir = TempDir::new().unwrap();
    create_codex_fixture(dir.path());
    let history = dir.path().join("thread_history_1.sqlite");
    let hot_a = "aaaaaaaa-1111-2222-3333-444444444444";
    let hot_b = "bbbbbbbb-1111-2222-3333-444444444444";
    exec_sql(
        &dir.path().join("sqlite").join("codex.db"),
        &format!(
            "INSERT INTO local_thread_catalog \
             (host_id, thread_id, display_title, source_created_at, source_updated_at, cwd, source_kind, missing_candidate, source_recency_at) \
             VALUES \
             ('local', '{hot_a}', 'Hot A', 100.0, 50.0, '/tmp/a', 'vscode', 0, 50.0), \
             ('local', '{hot_b}', 'Hot B', 100.0, 40.0, '/tmp/b', 'vscode', 0, 40.0);"
        ),
    );
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!(
            "INSERT INTO threads (id, archived) VALUES ('{hot_a}', 0), ('{hot_b}', 0);
             INSERT INTO thread_read_receipts (thread_id, first_unread_turn, revision, last_published_turn) \
             VALUES ('{hot_a}', 't-hot-a', 'rev-a', 't-hot-a'), ('{hot_b}', 't-hot-b', 'rev-b', 't-hot-b');"
        ),
    );
    exec_sql(
        &history,
        &format!(
            "PRAGMA journal_mode=WAL;
             PRAGMA wal_autocheckpoint=0;
             DELETE FROM thread_turns;
             CREATE UNIQUE INDEX idx_turns_15k ON thread_turns(thread_id, rollout_ordinal);
             WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<15000)
             INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json)
             SELECT printf('01234567-1234-1234-1234-%012d', i % 500), printf('turn-%d', i), i, 'completed', NULL FROM n;
             INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json)
             VALUES ('{hot_a}', 't-hot-a', 1, 'inProgress', NULL);"
        ),
    );

    let mut cache = CodexObservationCache::new();
    let first = cache.observe(dir.path(), 4).unwrap();
    assert_eq!(
        first.iter().find(|o| o.thread_id == hot_a).unwrap().status,
        CodexObservedStatus::Working
    );
    assert_eq!(cache.history_full_scans(), 1);

    let started = std::time::Instant::now();
    for step in 1..=20 {
        let ordinal = step + 1;
        if step % 3 == 0 {
            exec_sql(
                &history,
                &format!(
                    "INSERT INTO thread_items VALUES ('{hot_a}', 't-hot-a', 'item-{step}', {ordinal}, {ordinal}, '{{\"type\":\"agentMessage\",\"text\":\"tok\"}}', 'agentMessage');"
                ),
            );
        } else if step % 2 == 0 {
            exec_sql(
                &history,
                &format!(
                    "INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json) \
                     VALUES ('{hot_b}', 't-hot-b-{step}', {ordinal}, 'inProgress', NULL);
                     UPDATE thread_turns SET status = 'completed' WHERE thread_id = '{hot_a}' AND status = 'inProgress';"
                ),
            );
        } else {
            exec_sql(
                &history,
                &format!(
                    "INSERT INTO thread_turns (thread_id, turn_id, rollout_ordinal, status, error_json) \
                     VALUES ('{hot_a}', 't-hot-a-{step}', {ordinal}, 'inProgress', NULL);
                     UPDATE thread_turns SET status = 'failed' WHERE thread_id = '{hot_b}' AND status = 'inProgress';"
                ),
            );
        }
        let observed = cache.observe(dir.path(), 4).unwrap();
        assert_eq!(observed.len(), 4);
        assert!(
            observed
                .iter()
                .any(|o| o.thread_id == hot_a || o.thread_id == hot_b),
            "priority thread must remain surfaced at step {step}"
        );
    }
    let elapsed = started.elapsed();
    assert_eq!(
        cache.history_full_scans(),
        1,
        "20 incremental WAL updates on 15,000-row table must perform 0 additional full priority scans"
    );
    let final_cached = cache.observe(dir.path(), 4).unwrap();
    let final_fresh = observe_codex_threads(dir.path(), 4).unwrap();
    assert_eq!(final_cached, final_fresh);
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "20 incremental WAL updates on 15k rows took unexpectedly long: {elapsed:?}"
    );
}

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
