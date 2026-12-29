use super::*;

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

    let started = mi_test_support::Latency::start();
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
