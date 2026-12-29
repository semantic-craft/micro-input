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

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct FileFingerprint {
        dev: u64,
        ino: u64,
        len: u64,
        mtime_sec: i64,
        mtime_nsec: i64,
    }

    impl FileFingerprint {
        fn inode(self) -> InodeKey {
            InodeKey {
                dev: self.dev,
                ino: self.ino,
            }
        }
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
        file_fingerprints: BTreeMap<PathBuf, FileFingerprint>,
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
                file_fingerprints: BTreeMap::new(),
            };
            let _ = watcher.reattach_watches()?;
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

                let mut saw_file_vnode = false;
                let mut saw_wake = false;
                let mut need_reattach = false;

                for ev in &events[..n as usize] {
                    if ev.filter == libc::EVFILT_USER && ev.ident == WAKE_USER_IDENT {
                        saw_wake = true;
                        continue;
                    }
                    if ev.filter == libc::EVFILT_VNODE {
                        let fd = ev.ident as i32;
                        let matched_node =
                            self.watches.values().find(|node| node.fd.as_raw_fd() == fd);
                        let is_dir_event = matched_node.is_some_and(|node| node.is_dir);
                        let is_file_event = matched_node.is_some_and(|node| !node.is_dir);
                        let lifecycle_change = (ev.fflags
                            & (libc::NOTE_DELETE | libc::NOTE_RENAME | libc::NOTE_REVOKE))
                            != 0;
                        if is_dir_event {
                            need_reattach = true;
                        } else if is_file_event {
                            saw_file_vnode = true;
                            if lifecycle_change {
                                need_reattach = true;
                            }
                        } else {
                            need_reattach = true;
                        }
                    }
                }

                let mut target_changed = saw_file_vnode;
                if need_reattach {
                    if self.reattach_watches().unwrap_or(true) || self.watches.is_empty() {
                        target_changed = true;
                    }
                } else if saw_file_vnode {
                    self.refresh_file_fingerprints();
                }

                if target_changed {
                    return Ok(CodexWalEvent::Changed);
                }
                if saw_wake {
                    return Ok(CodexWalEvent::Woken);
                }
                if (timeout.is_zero() && (n as usize) < events.len())
                    || (!timeout.is_zero() && deadline.is_some_and(|end| Instant::now() >= end))
                {
                    return Ok(CodexWalEvent::Timeout);
                }
            }
        }

        fn reattach_watches(&mut self) -> Result<bool, String> {
            // Attach parent directories first so file creations racing with file
            // attachment still trigger a directory NOTE_WRITE event.
            let dir_paths = self.dir_paths.clone();
            for dir_path in &dir_paths {
                self.sync_dir_watch(dir_path)?;
            }
            let file_paths = self.file_paths.clone();
            let mut target_changed = false;
            for file_path in &file_paths {
                let new_fp = self.sync_file_watch(file_path)?;
                let prev_fp = self.file_fingerprints.get(file_path).copied();
                if new_fp != prev_fp {
                    target_changed = true;
                    match new_fp {
                        Some(fp) => {
                            self.file_fingerprints.insert(file_path.clone(), fp);
                        }
                        None => {
                            self.file_fingerprints.remove(file_path);
                        }
                    }
                }
            }
            Ok(target_changed)
        }

        fn refresh_file_fingerprints(&mut self) {
            let file_paths = self.file_paths.clone();
            for file_path in &file_paths {
                match stat_target_file(file_path) {
                    Some(fp) => {
                        self.file_fingerprints.insert(file_path.clone(), fp);
                    }
                    None => {
                        self.file_fingerprints.remove(file_path);
                    }
                }
            }
        }

        fn sync_dir_watch(&mut self, path: &Path) -> Result<(), String> {
            let meta = match std::fs::symlink_metadata(path) {
                Ok(meta) => meta,
                Err(_) => {
                    self.watches.remove(path);
                    return Ok(());
                }
            };
            if meta.file_type().is_symlink()
                || !meta.file_type().is_dir()
                || meta.uid() != unsafe { libc::getuid() }
            {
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
                .is_some_and(|existing| existing.inode == inode && existing.is_dir)
            {
                return Ok(());
            }
            let Some((fd, opened_fp)) = open_evtonly_verified(path, true) else {
                self.watches.remove(path);
                return Ok(());
            };
            register_vnode_watch(&self.kq, &fd, DIR_VNODE_FFLAGS)?;
            // Replacing any old WatchedNode drops its OwnedFd, closing it and
            // removing its stale EVFILT_VNODE registration from kqueue automatically.
            self.watches.insert(
                path.to_path_buf(),
                WatchedNode {
                    fd,
                    inode: opened_fp.inode(),
                    is_dir: true,
                },
            );
            Ok(())
        }

        fn sync_file_watch(&mut self, path: &Path) -> Result<Option<FileFingerprint>, String> {
            let Some(fp) = stat_target_file(path) else {
                self.watches.remove(path);
                return Ok(None);
            };
            let inode = fp.inode();
            if self
                .watches
                .get(path)
                .is_some_and(|existing| existing.inode == inode && !existing.is_dir)
            {
                return Ok(Some(fp));
            }
            let Some((fd, opened_fp)) = open_evtonly_verified(path, false) else {
                self.watches.remove(path);
                return Ok(None);
            };
            register_vnode_watch(&self.kq, &fd, FILE_VNODE_FFLAGS)?;
            // Replacing any old WatchedNode drops its OwnedFd, closing it and
            // removing its stale EVFILT_VNODE registration from kqueue automatically.
            self.watches.insert(
                path.to_path_buf(),
                WatchedNode {
                    fd,
                    inode: opened_fp.inode(),
                    is_dir: false,
                },
            );
            Ok(Some(opened_fp))
        }
    }

    fn stat_target_file(path: &Path) -> Option<FileFingerprint> {
        let meta = std::fs::symlink_metadata(path).ok()?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return None;
        }
        if meta.uid() != unsafe { libc::getuid() } {
            return None;
        }
        Some(FileFingerprint {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            mtime_sec: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
        })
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

    fn open_evtonly_verified(path: &Path, expect_dir: bool) -> Option<(OwnedFd, FileFingerprint)> {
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
            FileFingerprint {
                dev: st.st_dev as u64,
                ino: st.st_ino,
                len: u64::try_from(st.st_size).unwrap_or(0),
                mtime_sec: st.st_mtime as i64,
                mtime_nsec: st.st_mtime_nsec as i64,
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
    use std::time::Duration;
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
        let started = mi_test_support::Latency::start();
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
        let latched_started = mi_test_support::Latency::start();
        assert_eq!(
            watcher.wait(Duration::from_secs(2)).unwrap(),
            CodexWalEvent::Woken
        );
        assert!(
            latched_started.elapsed() < Duration::from_millis(100),
            "pre-wait EVFILT_USER wake() must be latched and return immediately"
        );

        let (ready, wait) = std::sync::mpsc::sync_channel(0);
        let wake_thread = std::thread::spawn(move || {
            wait.recv().unwrap();
            waker.wake().unwrap();
        });
        let wake_started = mi_test_support::Latency::start();
        ready.send(()).unwrap();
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

    #[test]
    fn kqueue_wal_watcher_filters_unrelated_parent_dir_writes_and_wakes_fast_on_target_wal() {
        let dir = TempDir::new().unwrap();
        let sqlite_dir = dir.path().join("sqlite");
        std::fs::create_dir_all(&sqlite_dir).unwrap();
        let db_path = dir.path().join("state_5.sqlite");
        let wal_path = dir.path().join("state_5.sqlite-wal");

        let writer = RawSqlite::open(&db_path);
        writer.exec(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=OFF;
             PRAGMA wal_autocheckpoint=0;
             CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);
             INSERT INTO t VALUES (1, 'init');",
        );
        assert!(wal_path.exists());

        let mut watcher = CodexWalWatcher::new(dir.path()).unwrap();
        let _ = watcher.poll_changed().unwrap();

        // 1. Pre-queued sibling noise (create, write, rename, delete) inside both
        //    codex_home and codex_home/sqlite must produce 0 wakeups.
        let logs_wal = dir.path().join("logs_2.sqlite-wal");
        let models_tmp = dir.path().join("models_cache.json.tmp");
        let models_cache = dir.path().join("models_cache.json");
        let sqlite_noise = sqlite_dir.join("unrelated.sqlite-wal");
        for i in 0..8usize {
            std::fs::write(&logs_wal, format!("log-frame-{i}")).unwrap();
            std::fs::write(&models_tmp, format!("{{\"rev\":{i}}}")).unwrap();
            std::fs::rename(&models_tmp, &models_cache).unwrap();
            std::fs::write(&sqlite_noise, format!("noise-{i}")).unwrap();
            std::fs::remove_file(&logs_wal).unwrap();
            std::fs::remove_file(&models_cache).unwrap();
            std::fs::remove_file(&sqlite_noise).unwrap();
        }
        assert!(
            !watcher.poll_changed().unwrap(),
            "non-blocking poll must filter unrelated sibling dir events"
        );
        assert_eq!(
            watcher.wait(Duration::from_millis(20)).unwrap(),
            CodexWalEvent::Timeout,
            "wait must not wake on unrelated sibling files"
        );

        // 2. Concurrent sibling file churn while blocked inside wait() must produce 0 wakeups
        //    and preserve remaining timeout accounting.
        let noise_dir = dir.path().to_path_buf();
        let noise_sqlite_dir = sqlite_dir.clone();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let bg_barrier = std::sync::Arc::clone(&barrier);
        let churn_thread = std::thread::spawn(move || {
            bg_barrier.wait();
            let logs_wal = noise_dir.join("logs_2.sqlite-wal");
            let models_tmp = noise_dir.join("models_cache.json.tmp");
            let models_cache = noise_dir.join("models_cache.json");
            let sqlite_noise = noise_sqlite_dir.join("temp.wal");
            for i in 0..20usize {
                std::fs::write(&logs_wal, format!("burst-{i}")).unwrap();
                std::fs::write(&models_tmp, format!("{{\"i\":{i}}}")).unwrap();
                std::fs::rename(&models_tmp, &models_cache).unwrap();
                std::fs::write(&sqlite_noise, b"noise").unwrap();
                let _ = std::fs::remove_file(&logs_wal);
                let _ = std::fs::remove_file(&models_cache);
                let _ = std::fs::remove_file(&sqlite_noise);
            }
        });

        let wait_started = mi_test_support::Latency::start();
        barrier.wait();
        let mut false_wakeups = 0usize;
        match watcher.wait(Duration::from_millis(90)).unwrap() {
            CodexWalEvent::Changed => false_wakeups += 1,
            CodexWalEvent::Timeout => {}
            CodexWalEvent::Woken => panic!("unexpected external waker"),
        }
        let waited = wait_started.elapsed();
        churn_thread.join().unwrap();
        assert_eq!(
            false_wakeups, 0,
            "sibling file churn (logs_2.sqlite-wal, models_cache.json) must cause 0 wakeups"
        );
        assert!(
            waited >= Duration::from_millis(80),
            "watcher must account for remaining timeout across filtered dir events, waited {waited:?}"
        );
        // Drain check after thread finished: still 0 wakeups.
        assert_eq!(
            watcher.wait(Duration::from_millis(10)).unwrap(),
            CodexWalEvent::Timeout
        );

        // 3. Real target -wal write must wake in < 5 ms.
        let started = mi_test_support::Latency::start();
        writer.exec("INSERT INTO t VALUES (2, 'target-write');");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        let write_latency = started.elapsed();
        assert!(
            write_latency < Duration::from_millis(5),
            "target -wal write wakeup must be < 5 ms, took {write_latency:?}"
        );
        let _ = watcher.poll_changed().unwrap();

        // 4. Subsequent unrelated sibling noise after a real target write must STILL produce 0 wakeups
        //    (verifying fingerprints were refreshed on direct file vnode events).
        std::fs::write(&logs_wal, b"post-target-noise").unwrap();
        std::fs::write(&models_cache, b"{}").unwrap();
        std::fs::remove_file(&logs_wal).unwrap();
        std::fs::remove_file(&models_cache).unwrap();
        assert_eq!(
            watcher.wait(Duration::from_millis(20)).unwrap(),
            CodexWalEvent::Timeout,
            "stale target fingerprint after direct file event must not cause false wakeup on sibling write"
        );

        // 5. Real target -wal TRUNCATE checkpoint must wake in < 5 ms.
        let started = mi_test_support::Latency::start();
        writer.exec("PRAGMA wal_checkpoint(TRUNCATE);");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        let truncate_latency = started.elapsed();
        assert!(
            truncate_latency < Duration::from_millis(5),
            "target -wal truncate wakeup must be < 5 ms, took {truncate_latency:?}"
        );
        let _ = watcher.poll_changed().unwrap();

        // 6. Unlink + recreate target -wal must re-attach and wake in < 5 ms.
        drop(writer);
        if wal_path.exists() {
            std::fs::remove_file(&wal_path).unwrap();
        }
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        let _ = watcher.poll_changed().unwrap();
        assert!(!wal_path.exists());

        let writer2 = RawSqlite::open(&db_path);
        writer2.exec("PRAGMA synchronous=OFF; PRAGMA wal_autocheckpoint=0;");
        let started = mi_test_support::Latency::start();
        writer2.exec("INSERT INTO t VALUES (3, 'recreated-target');");
        assert_eq!(
            watcher.wait(Duration::from_millis(250)).unwrap(),
            CodexWalEvent::Changed
        );
        let recreate_latency = started.elapsed();
        assert!(
            recreate_latency < Duration::from_millis(5),
            "target -wal recreate wakeup must be < 5 ms, took {recreate_latency:?}"
        );
        assert!(wal_path.exists());
        drop(writer2);
        drop(watcher);
    }
}
