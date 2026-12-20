use mi_macos::{
    CodexObservationCache, EventMaskError, SafeEventMask, CG_EVENT_MASK_FOR_ALL_EVENTS,
    CG_EVENT_TYPE_MOUSE_MOVED,
};
use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;

#[repr(C)]
struct Sqlite3 {
    _private: [u8; 0],
}

#[link(name = "sqlite3")]
extern "C" {
    fn sqlite3_open_v2(
        filename: *const c_char,
        pp_db: *mut *mut Sqlite3,
        flags: c_int,
        z_vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close_v2(db: *mut Sqlite3) -> c_int;
    fn sqlite3_exec(
        db: *mut Sqlite3,
        sql: *const c_char,
        callback: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int,
        >,
        arg: *mut c_void,
        errmsg: *mut *mut c_char,
    ) -> c_int;
    fn sqlite3_free(ptr: *mut c_void);
}

fn exec_sql(db_path: &Path, sql: &str) {
    let c_path = CString::new(db_path.to_str().unwrap()).unwrap();
    let c_sql = CString::new(sql).unwrap();
    let mut db: *mut Sqlite3 = std::ptr::null_mut();
    // SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE
    let rc = unsafe {
        sqlite3_open_v2(
            c_path.as_ptr(),
            &mut db,
            0x0000_0002 | 0x0000_0004,
            std::ptr::null(),
        )
    };
    assert_eq!(rc, 0, "sqlite3_open_v2 failed for {}", db_path.display());
    let mut err: *mut c_char = std::ptr::null_mut();
    let rc = unsafe { sqlite3_exec(db, c_sql.as_ptr(), None, std::ptr::null_mut(), &mut err) };
    if !err.is_null() {
        let msg = unsafe { std::ffi::CStr::from_ptr(err) }
            .to_string_lossy()
            .into_owned();
        unsafe { sqlite3_free(err.cast()) };
        unsafe { sqlite3_close_v2(db) };
        panic!("sqlite3_exec failed on {}: {msg}", db_path.display());
    }
    assert_eq!(rc, 0);
    unsafe { sqlite3_close_v2(db) };
}

#[test]
fn safe_event_mask_forbids_wildcard_and_unconditional_mouse_moved() {
    assert_eq!(SafeEventMask::new(0), Err(EventMaskError::Empty));
    assert_eq!(
        SafeEventMask::new(CG_EVENT_MASK_FOR_ALL_EVENTS),
        Err(EventMaskError::AllEventsForbidden)
    );
    assert_eq!(
        SafeEventMask::new(1u64 << CG_EVENT_TYPE_MOUSE_MOVED),
        Err(EventMaskError::MouseMovedForbidden)
    );
    assert_eq!(
        SafeEventMask::new((1u64 << 10) | (1u64 << CG_EVENT_TYPE_MOUSE_MOVED)),
        Err(EventMaskError::MouseMovedForbidden)
    );

    let key_events = (1u64 << 10) | (1u64 << 11) | (1u64 << 12);
    let safe = SafeEventMask::new(key_events).expect("key/flags event mask should be allowed");
    assert_eq!(safe.bits(), key_events);
}

#[test]
fn codex_observation_cache_survives_wal_shm_bootstrap_and_reuses_untouched_history() {
    let dir = tempfile::TempDir::new().unwrap();
    let sqlite_dir = dir.path().join("sqlite");
    std::fs::create_dir_all(&sqlite_dir).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&sqlite_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    let uuid = "11111111-2222-3333-4444-555555555555";
    exec_sql(
        &sqlite_dir.join("codex.db"),
        &format!(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE local_thread_catalog_hosts (host_id TEXT PRIMARY KEY, host_kind TEXT);
             CREATE TABLE local_thread_catalog (thread_id TEXT, host_id TEXT, display_title TEXT, cwd TEXT, source_updated_at REAL, source_recency_at REAL, missing_candidate INTEGER, source_kind TEXT);
             CREATE TABLE active_chat_turns (thread_id TEXT PRIMARY KEY, observed_at_ms INTEGER) WITHOUT ROWID;
             CREATE TABLE automation_runs (thread_id TEXT, status TEXT, read_at INTEGER);
             INSERT INTO local_thread_catalog VALUES ('{uuid}', 'local', 'Idle Check', '/tmp/proj', 1700000000000, 1700000000000, 0, 'local');"
        ),
    );
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE threads (id TEXT PRIMARY KEY, archived INTEGER, attached_thread_parent_id TEXT);
             CREATE TABLE thread_spawn_edges (child_thread_id TEXT, parent_thread_id TEXT);
             CREATE TABLE thread_read_receipts (thread_id TEXT PRIMARY KEY, first_unread_turn TEXT);
             INSERT INTO threads VALUES ('{uuid}', 0, NULL);"
        ),
    );
    exec_sql(
        &dir.path().join("thread_history_1.sqlite"),
        &format!(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE thread_turns (thread_id TEXT, turn_id TEXT, status TEXT, error_json TEXT, rollout_ordinal INTEGER);
             INSERT INTO thread_turns VALUES ('{uuid}', 'turn-1', 'completed', NULL, 1);"
        ),
    );

    // Ensure `-shm` starts absent so the first read-only open triggers WAL shm creation.
    let _ = std::fs::remove_file(dir.path().join("thread_history_1.sqlite-shm"));
    let _ = std::fs::remove_file(dir.path().join("state_5.sqlite-shm"));
    let _ = std::fs::remove_file(sqlite_dir.join("codex.db-shm"));

    let mut cache = CodexObservationCache::new();
    let first = cache.observe(dir.path(), 32).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(cache.stats(), (0, 1));

    // Must NOT self-invalidate after bootstrapping `-shm` during the first read-only open.
    let second = cache.observe(dir.path(), 32).unwrap();
    assert_eq!(second, first);
    assert_eq!(cache.stats(), (1, 1));

    // Mutate only `state_5.sqlite` while keeping `thread_history_1.sqlite` untouched.
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!("INSERT INTO thread_read_receipts VALUES ('{uuid}', 'turn-1');"),
    );
    let updated = cache.observe(dir.path(), 32).unwrap();
    assert_eq!(cache.stats(), (1, 2));
    assert_eq!(updated[0].status, mi_macos::CodexObservedStatus::Unread);

    // Subsequent poll with unchanged files hits cache immediately.
    let third = cache.observe(dir.path(), 32).unwrap();
    assert_eq!(third, updated);
    assert_eq!(cache.stats(), (2, 2));
}
