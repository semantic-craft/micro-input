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

static OBSERVATIONS: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Writer(*mut Sqlite3);

impl Drop for Writer {
    fn drop(&mut self) {
        unsafe { sqlite3_close_v2(self.0) };
    }
}

impl Writer {
    fn open(db_path: &Path) -> Self {
        let c_path = CString::new(db_path.to_str().unwrap()).unwrap();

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
        let writer = Self(db);
        assert_eq!(rc, 0, "sqlite3_open_v2 failed for {}", db_path.display());
        writer
    }

    fn exec(&self, sql: &str) {
        let c_sql = CString::new(sql).unwrap();
        let mut err: *mut c_char = std::ptr::null_mut();
        let rc =
            unsafe { sqlite3_exec(self.0, c_sql.as_ptr(), None, std::ptr::null_mut(), &mut err) };
        if !err.is_null() {
            let msg = unsafe { std::ffi::CStr::from_ptr(err) }
                .to_string_lossy()
                .into_owned();
            unsafe { sqlite3_free(err.cast()) };
            panic!("sqlite3_exec failed: {msg}");
        }
        assert_eq!(rc, 0);
    }
}

fn exec_sql(path: &Path, sql: &str) {
    Writer::open(path).exec(sql);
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

fn fixture() -> tempfile::TempDir {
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

    dir
}

#[test]
fn codex_observation_cache_survives_wal_shm_bootstrap_and_reuses_untouched_history() {
    let _guard = OBSERVATIONS.lock().unwrap();
    let dir = fixture();
    let sqlite_dir = dir.path().join("sqlite");
    let uuid = "11111111-2222-3333-4444-555555555555";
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

#[cfg(target_os = "macos")]
#[test]
fn large_wal_priority_and_poll_budget() {
    use mi_macos::{
        perf,
        CodexObservedStatus::{Error, Working},
    };
    let _guard = OBSERVATIONS.lock().unwrap();
    let dir = fixture();
    let history = dir.path().join("thread_history_1.sqlite");
    let catalog = Writer::open(&dir.path().join("sqlite/codex.db"));
    let a = "aaaaaaaa-2222-3333-4444-555555555555";
    let b = "bbbbbbbb-2222-3333-4444-555555555555";
    catalog.exec(&format!(
        "INSERT INTO local_thread_catalog VALUES
        ('11111111-2222-3333-4444-555555555556','local','Recent','/',1699999999999,0,0,'local'),
        ('{a}','local','A','/',100,0,0,'local'), ('{b}','local','B','/',90,0,0,'local');"
    ));
    let writer = Writer::open(&history);
    writer.exec(&format!("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
        DELETE FROM thread_turns;
        CREATE UNIQUE INDEX turns_by_thread ON thread_turns(thread_id, rollout_ordinal);
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<14998)
        INSERT INTO thread_turns SELECT printf('01234567-1234-1234-1234-%012d',i%500),
          printf('turn-%d',i),'completed',NULL,i FROM n;
        INSERT INTO thread_turns VALUES ('{a}','a','failed','{{}}',1), ('{b}','b','inProgress',NULL,1);"));
    let mut cache = CodexObservationCache::new();
    let before = perf::snapshot_counters();
    // Both older threads must get past the catalog limit without any
    // unread, automation or active-chat signal to select them.
    let priority = cache.observe(dir.path(), 2).unwrap();
    assert_eq!(priority[0].thread_id, b);
    assert_eq!(priority[1].thread_id, a);
    let warm = perf::snapshot_counters().saturating_delta_since(&before);
    assert_eq!(warm.codex_db_opens, 3);
    assert_eq!(warm.codex_priority_scans, 1);

    let before = perf::snapshot_counters();
    exec_sql(
        &dir.path().join("state_5.sqlite"),
        &format!("INSERT INTO thread_read_receipts VALUES ('{a}','a'), ('{b}','b');"),
    );
    let initial = cache.observe(dir.path(), 2).unwrap();
    assert_eq!((&*initial[0].thread_id, &initial[0].status), (a, &Error));
    assert_eq!((&*initial[1].thread_id, &initial[1].status), (b, &Working));
    for _ in 0..8 {
        catalog.exec("UPDATE local_thread_catalog SET source_updated_at=source_updated_at+1 WHERE display_title='Recent'");
        assert_eq!(cache.observe(dir.path(), 2).unwrap(), initial);
    }
    let start = perf::current_process_task_info().unwrap();
    const POLLS: u64 = 100;
    for _ in 0..POLLS {
        assert_eq!(cache.observe(dir.path(), 2).unwrap(), initial);
    }
    let end = perf::current_process_task_info().unwrap();
    let delta = perf::snapshot_counters().saturating_delta_since(&before);
    let mach = end.syscalls_mach - start.syscalls_mach;
    let faults = end.faults - start.faults;
    eprintln!("{POLLS} polls: mach={mach}, faults={faults}, including catalog writes: {delta:?}");
    assert!(mach <= 16 * POLLS && faults <= 4 * POLLS);
    assert!(delta.codex_db_opens <= 1);
    assert_eq!(delta.codex_priority_scans, 0);
    assert!(delta.codex_stamp_file_reads > 0);

    let before_concurrent_wal = perf::snapshot_counters();
    std::thread::scope(|scope| {
        let (ready, start) = std::sync::mpsc::sync_channel(0);
        let history = &history;
        let worker = scope.spawn(move || {
            let concurrent = Writer::open(history);
            concurrent.exec("PRAGMA wal_autocheckpoint=0; BEGIN IMMEDIATE;
                UPDATE thread_turns SET status='completed' WHERE turn_id='a';");
            ready.send(()).unwrap();
            concurrent.exec("UPDATE thread_turns SET status=CASE turn_id WHEN 'a' THEN 'inProgress' ELSE 'failed' END WHERE turn_id IN ('a','b'); COMMIT; BEGIN IMMEDIATE;");
            for _ in 0..30 {
                concurrent.exec("UPDATE thread_turns SET status=CASE status WHEN 'failed' THEN 'inProgress' ELSE 'failed' END WHERE turn_id IN ('a','b'); COMMIT; BEGIN IMMEDIATE;");
            }
            concurrent.exec("COMMIT;");
        });
        start.recv().unwrap();
        for _ in 0..16 {
            let rows = cache.observe(dir.path(), 2).unwrap();
            assert_eq!((&rows[0].status, &rows[1].status), (&Error, &Working));
        }
        worker.join().unwrap();
    });
    let updated = cache.observe(dir.path(), 2).unwrap();
    assert_eq!((&*updated[0].thread_id, &updated[0].status), (b, &Error));
    assert_eq!((&*updated[1].thread_id, &updated[1].status), (a, &Working));
    let concurrent_delta = perf::snapshot_counters().saturating_delta_since(&before_concurrent_wal);
    assert_eq!(
        concurrent_delta.codex_priority_scans, 0,
        "incremental watermark must track WAL status transitions without full table scans"
    );
    writer.exec("PRAGMA busy_timeout=1; PRAGMA wal_checkpoint(TRUNCATE);");
    assert_eq!(
        std::fs::metadata(history.with_extension("sqlite-wal"))
            .unwrap()
            .len(),
        0
    );
}
