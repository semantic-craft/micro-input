#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexWalEvent {
    Changed,
    Timeout,
    Woken,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::CodexWalEvent;
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const WAKE_USER_IDENT: usize = 1;
    const FILE_VNODE_FFLAGS: u32 = libc::NOTE_WRITE
        | libc::NOTE_EXTEND
        | libc::NOTE_ATTRIB
        | libc::NOTE_DELETE
        | libc::NOTE_RENAME
        | libc::NOTE_REVOKE;
    const DIR_VNODE_FFLAGS: u32 = libc::NOTE_WRITE
        | libc::NOTE_EXTEND
        | libc::NOTE_ATTRIB
        | libc::NOTE_DELETE
        | libc::NOTE_RENAME
        | libc::NOTE_LINK
        | libc::NOTE_REVOKE;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct InodeKey {
        dev: u64,
        ino: u64,
    }

    #[derive(Debug)]
    struct WatchedNode {
        fd: OwnedFd,
        inode: InodeKey,
        is_dir: bool,
    }

    #[derive(Debug, Clone)]
    pub struct CodexWalWaker {
        kq: Arc<OwnedFd>,
    }

    impl CodexWalWaker {
        pub fn wake(&self) -> Result<(), String> {
            let mut change: libc::kevent = unsafe { std::mem::zeroed() };
            change.ident = WAKE_USER_IDENT;
            change.filter = libc::EVFILT_USER;
            change.flags = 0;
            change.fflags = libc::NOTE_TRIGGER;
            let rc = unsafe {
                libc::kevent(
                    self.kq.as_raw_fd(),
                    &change,
                    1,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null(),
                )
            };
            if rc < 0 {
                let err = std::io::Error::last_os_error();
                return Err(format!("blocked:codex_wal_waker:{err}"));
            }
            Ok(())
        }
    }

    #[derive(Debug)]
    pub struct CodexWalWatcher {
        kq: Arc<OwnedFd>,
        dir_paths: Vec<PathBuf>,
        file_paths: Vec<PathBuf>,
        watches: BTreeMap<PathBuf, WatchedNode>,
    }

    impl CodexWalWatcher {
        pub fn new(codex_home: &Path) -> Result<Self, String> {
            let db_paths = vec![
                codex_home.join("sqlite").join("codex.db"),
                codex_home.join("state_5.sqlite"),
                codex_home.join("thread_history_1.sqlite"),
            ];
            Self::for_db_paths(&db_paths)
        }

        pub fn for_db_paths(db_paths: &[PathBuf]) -> Result<Self, String> {
            if db_paths.is_empty() {
                return Err("blocked:codex_wal_watch_empty_paths".into());
            }
            let raw_kq = unsafe { libc::kqueue() };
            if raw_kq < 0 {
                let err = std::io::Error::last_os_error();
                return Err(format!("blocked:codex_wal_kqueue:{err}"));
            }
            // SAFETY: raw_kq is a freshly created valid kqueue fd.
            let kq_fd = unsafe { OwnedFd::from_raw_fd(raw_kq) };
            // Mark kqueue FD_CLOEXEC so child processes never inherit it.
            let flags = unsafe { libc::fcntl(kq_fd.as_raw_fd(), libc::F_GETFD) };
            if flags >= 0 {
                let _ = unsafe {
                    libc::fcntl(kq_fd.as_raw_fd(), libc::F_SETFD, flags | libc::FD_CLOEXEC)
                };
            }
            register_user_waker(&kq_fd)?;

            let mut dir_set = BTreeSet::new();
            let mut file_set = BTreeSet::new();
            for db_path in db_paths {
                let parent = db_path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                dir_set.insert(parent.to_path_buf());
                file_set.insert(db_path.clone());
                file_set.insert(wal_path_for(db_path));
            }
            let dir_paths: Vec<PathBuf> = dir_set.into_iter().collect();
            let file_paths: Vec<PathBuf> = file_set.into_iter().collect();

            let mut watcher = Self {
                kq: Arc::new(kq_fd),
                dir_paths,
                file_paths,
                watches: BTreeMap::new(),
            };
            watcher.reattach_watches()?;
            if !watcher.watches.values().any(|node| node.is_dir) {
                return Err("blocked:codex_wal_watch_missing_dir".into());
            }
            Ok(watcher)
        }

        pub fn waker(&self) -> CodexWalWaker {
            CodexWalWaker {
                kq: Arc::clone(&self.kq),
            }
        }

        pub fn watched_fd_count(&self) -> usize {
            self.watches.len()
        }

        pub fn poll_changed(&mut self) -> Result<bool, String> {
            match self.wait(Duration::ZERO)? {
                CodexWalEvent::Changed => Ok(true),
                CodexWalEvent::Timeout | CodexWalEvent::Woken => Ok(false),
            }
        }

        pub fn wait(&mut self, timeout: Duration) -> Result<CodexWalEvent, String> {
            let deadline = Instant::now().checked_add(timeout);
            let mut events: [libc::kevent; 16] = unsafe { std::mem::zeroed() };
            loop {
                let remaining = match deadline {
                    Some(end) => end.saturating_duration_since(Instant::now()),
                    None => timeout,
                };
                let ts = duration_to_timespec(remaining);
                let n = unsafe {
                    libc::kevent(
                        self.kq.as_raw_fd(),
                        std::ptr::null(),
                        0,
                        events.as_mut_ptr(),
                        events.len() as i32,
                        &ts,
                    )
                };
                if n < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.raw_os_error() == Some(libc::EINTR) {
                        if timeout.is_zero() || deadline.is_some_and(|end| Instant::now() >= end) {
                            return Ok(CodexWalEvent::Timeout);
                        }
                        continue;
                    }
                    return Err(format!("blocked:codex_wal_kevent:{err}"));
                }
                if n == 0 {
                    return Ok(CodexWalEvent::Timeout);
                }

                let mut saw_vnode = false;
                let mut saw_wake = false;
                let mut need_reattach = false;

                for ev in &events[..n as usize] {
                    if ev.filter == libc::EVFILT_USER && ev.ident == WAKE_USER_IDENT {
                        saw_wake = true;
                        continue;
                    }
                    if ev.filter == libc::EVFILT_VNODE {
                        saw_vnode = true;
                        let fd = ev.ident as i32;
                        let is_dir_event = self
                            .watches
                            .values()
                            .any(|node| node.is_dir && node.fd.as_raw_fd() == fd);
                        let lifecycle_change = (ev.fflags
                            & (libc::NOTE_DELETE | libc::NOTE_RENAME | libc::NOTE_REVOKE))
                            != 0;
                        if is_dir_event || lifecycle_change {
                            need_reattach = true;
                        }
                    }
                }

                if need_reattach {
                    let _ = self.reattach_watches();
                }

                if saw_vnode {
                    return Ok(CodexWalEvent::Changed);
                }
                if saw_wake {
                    return Ok(CodexWalEvent::Woken);
                }
                if timeout.is_zero() || deadline.is_some_and(|end| Instant::now() >= end) {
                    return Ok(CodexWalEvent::Timeout);
                }
            }
        }

        fn reattach_watches(&mut self) -> Result<(), String> {
            // Attach parent directories first so file creations racing with file
            // attachment still trigger a directory NOTE_WRITE event.
            let dir_paths = self.dir_paths.clone();
            for dir_path in &dir_paths {
                self.sync_watch(dir_path, true)?;
            }
            let file_paths = self.file_paths.clone();
            for file_path in &file_paths {
                self.sync_watch(file_path, false)?;
            }
            Ok(())
        }

        fn sync_watch(&mut self, path: &Path, expect_dir: bool) -> Result<(), String> {
            let meta = match std::fs::symlink_metadata(path) {
                Ok(meta) => meta,
                Err(_) => {
                    self.watches.remove(path);
                    return Ok(());
                }
            };
            if meta.file_type().is_symlink() {
                self.watches.remove(path);
                return Ok(());
            }
            let type_ok = if expect_dir {
                meta.file_type().is_dir()
            } else {
                meta.file_type().is_file()
            };
            if !type_ok || meta.uid() != unsafe { libc::getuid() } {
                self.watches.remove(path);
                return Ok(());
            }
            let inode = InodeKey {
                dev: meta.dev(),
                ino: meta.ino(),
            };
            if self
                .watches
                .get(path)
                .is_some_and(|existing| existing.inode == inode && existing.is_dir == expect_dir)
            {
                return Ok(());
            }
            let Some((fd, opened_inode)) = open_evtonly_verified(path, expect_dir) else {
                self.watches.remove(path);
                return Ok(());
            };
            let fflags = if expect_dir {
                DIR_VNODE_FFLAGS
            } else {
                FILE_VNODE_FFLAGS
            };
            register_vnode_watch(&self.kq, &fd, fflags)?;
            // Replacing any old WatchedNode drops its OwnedFd, closing it and
            // removing its stale EVFILT_VNODE registration from kqueue automatically.
            self.watches.insert(
                path.to_path_buf(),
                WatchedNode {
                    fd,
                    inode: opened_inode,
                    is_dir: expect_dir,
                },
            );
            Ok(())
        }
    }

    fn wal_path_for(db_path: &Path) -> PathBuf {
        let mut os = db_path.as_os_str().to_os_string();
        os.push("-wal");
        PathBuf::from(os)
    }

    fn duration_to_timespec(duration: Duration) -> libc::timespec {
        libc::timespec {
            tv_sec: duration.as_secs().min(i64::MAX as u64) as libc::time_t,
            tv_nsec: duration.subsec_nanos() as libc::c_long,
        }
    }

    fn register_user_waker(kq: &OwnedFd) -> Result<(), String> {
        let mut change: libc::kevent = unsafe { std::mem::zeroed() };
        change.ident = WAKE_USER_IDENT;
        change.filter = libc::EVFILT_USER;
        change.flags = libc::EV_ADD | libc::EV_CLEAR;
        let rc = unsafe {
            libc::kevent(
                kq.as_raw_fd(),
                &change,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
            )
        };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            return Err(format!("blocked:codex_wal_register_waker:{err}"));
        }
        Ok(())
    }

    fn register_vnode_watch(kq: &OwnedFd, target: &OwnedFd, fflags: u32) -> Result<(), String> {
        let mut change: libc::kevent = unsafe { std::mem::zeroed() };
        change.ident = target.as_raw_fd() as usize;
        change.filter = libc::EVFILT_VNODE;
        change.flags = libc::EV_ADD | libc::EV_ENABLE | libc::EV_CLEAR;
        change.fflags = fflags;
        let rc = unsafe {
            libc::kevent(
                kq.as_raw_fd(),
                &change,
                1,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
            )
        };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            return Err(format!("blocked:codex_wal_register_vnode:{err}"));
        }
        Ok(())
    }

    fn open_evtonly_verified(path: &Path, expect_dir: bool) -> Option<(OwnedFd, InodeKey)> {
        let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut flags = libc::O_EVTONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW;
        if expect_dir {
            flags |= libc::O_DIRECTORY;
        }
        let raw_fd = unsafe { libc::open(c_path.as_ptr(), flags) };
        if raw_fd < 0 {
            return None;
        }
        // SAFETY: raw_fd is a freshly opened valid descriptor.
        let fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstat(fd.as_raw_fd(), &mut st) } != 0 {
            return None;
        }
        let expected_type = if expect_dir {
            libc::S_IFDIR
        } else {
            libc::S_IFREG
        };
        if (st.st_mode & libc::S_IFMT) != expected_type {
            return None;
        }
        if st.st_uid != unsafe { libc::getuid() } {
            return None;
        }
        Some((
            fd,
            InodeKey {
                dev: st.st_dev as u64,
                ino: st.st_ino,
            },
        ))
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::CodexWalEvent;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    #[derive(Debug, Clone)]
    pub struct CodexWalWaker;

    impl CodexWalWaker {
        pub fn wake(&self) -> Result<(), String> {
            Err("blocked:macos_required".into())
        }
    }

    #[derive(Debug)]
    pub struct CodexWalWatcher;

    impl CodexWalWatcher {
        pub fn new(_codex_home: &Path) -> Result<Self, String> {
            Err("blocked:macos_required".into())
        }

        pub fn for_db_paths(_db_paths: &[PathBuf]) -> Result<Self, String> {
            Err("blocked:macos_required".into())
        }

        pub fn waker(&self) -> CodexWalWaker {
            CodexWalWaker
        }

        pub fn watched_fd_count(&self) -> usize {
            0
        }

        pub fn poll_changed(&mut self) -> Result<bool, String> {
            Err("blocked:macos_required".into())
        }

        pub fn wait(&mut self, _timeout: Duration) -> Result<CodexWalEvent, String> {
            Err("blocked:macos_required".into())
        }
    }
}

pub use imp::{CodexWalWaker, CodexWalWatcher};

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::codex_sessions::test_support::exec_sql;
    use crate::codex_sessions::{sqlite3, sqlite3_exec, sqlite3_free, sqlite3_open_v2, SQLITE_OK};
    use std::ffi::{c_char, CStr, CString};
    use std::path::Path;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;

    struct RawSqlite(*mut sqlite3);

    impl Drop for RawSqlite {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    // Use sqlite3_close_v2 via SqliteDb drop semantics by linking directly.
                    sqlite3_close_v2(self.0);
                }
            }
        }
    }

    #[link(name = "sqlite3")]
    unsafe extern "C" {
        fn sqlite3_close_v2(db: *mut sqlite3) -> std::ffi::c_int;
    }

    impl RawSqlite {
        fn open(path: &Path) -> Self {
            let c_path = CString::new(path.to_str().unwrap()).unwrap();
            let mut db = std::ptr::null_mut();
            let rc = unsafe {
                sqlite3_open_v2(
                    c_path.as_ptr(),
                    &mut db,
                    0x0000_0002 | 0x0000_0004,
                    std::ptr::null(),
                )
            };
            assert_eq!(rc, SQLITE_OK);
            Self(db)
        }

        fn exec(&self, sql: &str) {
            let c_sql = CString::new(sql).unwrap();
            let mut err: *mut c_char = std::ptr::null_mut();
            let rc = unsafe {
                sqlite3_exec(self.0, c_sql.as_ptr(), None, std::ptr::null_mut(), &mut err)
            };
            if !err.is_null() {
                let msg = unsafe { CStr::from_ptr(err) }
                    .to_string_lossy()
                    .into_owned();
                unsafe { sqlite3_free(err.cast()) };
                panic!("sqlite3_exec failed: {msg}");
            }
            assert_eq!(rc, SQLITE_OK);
        }
    }

    fn open_fd_count() -> usize {
        std::fs::read_dir("/dev/fd")
            .expect("/dev/fd readable on macOS")
            .count()
    }

    #[test]
    fn kqueue_wal_watcher_detects_commit_truncate_recreate_waker_and_drops_cleanly() {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("thread_history_1.sqlite");
        let wal_path = dir.path().join("thread_history_1.sqlite-wal");

        // Keep an explicit writer handle open so WAL stays attached across commit + TRUNCATE.
        let writer = RawSqlite::open(&db_path);
        writer.exec(
            "PRAGMA journal_mode=WAL;
             PRAGMA wal_autocheckpoint=0;
             CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);
             INSERT INTO t VALUES (1, 'init');",
        );
        assert!(
            wal_path.exists(),
            "WAL file should exist after initial commit"
        );

        let mut watcher = CodexWalWatcher::for_db_paths(std::slice::from_ref(&db_path)).unwrap();
        assert_eq!(
            watcher.watched_fd_count(),
            3,
            "expected parent dir + db + wal fds"
        );
        // Idle timeout returns Timeout cleanly.
        assert_eq!(
            watcher.wait(Duration::from_millis(10)).unwrap(),
            CodexWalEvent::Timeout
        );

        // 1. WAL commit detection (sub-millisecond kernel notification).
        let started = Instant::now();
        writer.exec("INSERT INTO t VALUES (2, 'commit-1');");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        let commit_latency = started.elapsed();
        assert!(
            commit_latency < Duration::from_millis(100),
            "WAL commit wake should be immediate, took {commit_latency:?}"
        );
        // Drain any coalesced follow-up events.
        let _ = watcher.poll_changed().unwrap();

        // 2. TRUNCATE checkpoint detection + post-truncate commit on same WAL inode.
        writer.exec("PRAGMA wal_checkpoint(TRUNCATE);");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        assert_eq!(std::fs::metadata(&wal_path).unwrap().len(), 0);
        let _ = watcher.poll_changed().unwrap();

        writer.exec("INSERT INTO t VALUES (3, 'post-truncate');");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        let _ = watcher.poll_changed().unwrap();

        // 3. Checkpoint + close last connection + ensure -wal is unlinked, then recreate -wal and verify re-attach.
        writer.exec("PRAGMA wal_checkpoint(TRUNCATE);");
        drop(writer);
        if wal_path.exists() {
            // macOS system libsqlite3 can retain a zero-byte -wal file when
            // wal_autocheckpoint=0; unlink it explicitly after closing the last handle
            // to exercise SQLite's WAL removal + recreation lifecycle.
            std::fs::remove_file(&wal_path).unwrap();
        }
        assert!(!wal_path.exists());
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        // Drain any remaining dir/vnode event from unlink so reattach settles.
        let _ = watcher.poll_changed().unwrap();
        assert_eq!(
            watcher.watched_fd_count(),
            2,
            "stale -wal fd must be closed after unlink (leaving dir + db)"
        );

        // New writer recreates -wal and commits.
        let writer2 = RawSqlite::open(&db_path);
        writer2.exec("PRAGMA wal_autocheckpoint=0; INSERT INTO t VALUES (4, 'recreated-1');");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        assert!(wal_path.exists());
        assert_eq!(
            watcher.watched_fd_count(),
            3,
            "watcher must re-attach recreated -wal fd"
        );
        let _ = watcher.poll_changed().unwrap();

        // Subsequent commit on recreated -wal must fire directly on the re-attached vnode.
        writer2.exec("INSERT INTO t VALUES (5, 'recreated-2');");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        let _ = watcher.poll_changed().unwrap();

        // 4. Thread-safe EVFILT_USER waker wakes blocked wait() immediately, AND
        // latches pre-wait wake() calls without lost wakeups.
        let waker = watcher.waker();
        waker.wake().unwrap();
        let latched_started = Instant::now();
        assert_eq!(
            watcher.wait(Duration::from_secs(2)).unwrap(),
            CodexWalEvent::Woken
        );
        assert!(
            latched_started.elapsed() < Duration::from_millis(100),
            "pre-wait EVFILT_USER wake() must be latched and return immediately"
        );

        let wake_thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(15));
            waker.wake().unwrap();
        });
        let wake_started = Instant::now();
        assert_eq!(
            watcher.wait(Duration::from_secs(2)).unwrap(),
            CodexWalEvent::Woken
        );
        wake_thread.join().unwrap();
        assert!(
            wake_started.elapsed() < Duration::from_millis(500),
            "EVFILT_USER waker should wake well before timeout"
        );

        drop(writer2);
        drop(watcher);
    }

    #[test]
    fn kqueue_wal_watcher_leaks_zero_file_descriptors_across_drop_cycles() {
        let dir = TempDir::new().unwrap();
        crate::codex_sessions::test_support::create_codex_fixture(dir.path());
        // Switch all 3 DBs to WAL so all 3 -wal files exist during watch cycles.
        let w1 = RawSqlite::open(&dir.path().join("sqlite").join("codex.db"));
        let w2 = RawSqlite::open(&dir.path().join("state_5.sqlite"));
        let w3 = RawSqlite::open(&dir.path().join("thread_history_1.sqlite"));
        for w in [&w1, &w2, &w3] {
            w.exec("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;");
        }
        exec_sql(
            &dir.path().join("state_5.sqlite"),
            "UPDATE threads SET archived = archived;",
        );

        // Warm up once, then measure fd count across 64 create+drop cycles (~576 fds if leaked).
        {
            let watcher = CodexWalWatcher::new(dir.path()).unwrap();
            assert!(watcher.watched_fd_count() >= 5);
        }
        let baseline = open_fd_count();
        for _ in 0..64 {
            let mut watcher = CodexWalWatcher::new(dir.path()).unwrap();
            assert_eq!(
                watcher.wait(Duration::ZERO).unwrap(),
                CodexWalEvent::Timeout
            );
            drop(watcher);
        }
        let after = open_fd_count();
        // Allow slack for parallel test threads, while catching any per-cycle leak (64 * ~9 = 576 fds).
        assert!(
            after <= baseline + 48,
            "expected zero fd leak across 64 watcher cycles (baseline={baseline}, after={after})"
        );
        drop((w1, w2, w3));
    }
}
