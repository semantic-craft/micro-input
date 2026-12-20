mod readback;
mod sqlite_ro;

pub use readback::{
    build_codex_thread_deeplink, read_codex_thread_fingerprint, verify_codex_window_readback,
};
#[cfg(test)]
use readback::{MAX_ITEM_JSON_BYTES, MAX_THREAD_CORPUS_BYTES, MAX_THREAD_SNIPPETS};
#[cfg(test)]
use sqlite_ro::{
    checked_sqlite_text_len, sqlite3, sqlite3_exec, sqlite3_free, sqlite3_open_v2, SQLITE_OK,
};
use sqlite_ro::{validate_codex_dir, SqliteDb};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(test)]
use std::ffi::{c_char, c_int, CStr, CString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodexObservedStatus {
    NeedsAttention,
    Working,
    Error,
    Unread,
    Idle,
    Unknown(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodexLiveWindowSignals {
    pub is_frontmost: bool,
    pub toolbar_project: Option<String>,
    pub active_sidebar_texts: Vec<String>,
    pub attention_sidebar_titles: Vec<String>,
    pub attention_windows: Vec<(Option<String>, Vec<String>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexThreadObservation {
    pub thread_id: String,
    pub host_id: String,
    pub display_title: String,
    pub workspace_path: String,
    pub status: CodexObservedStatus,
    pub updated_at_ms: u64,
    pub watermark: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexThreadFingerprint {
    pub thread_id: String,
    pub host_id: String,
    pub display_title: String,
    pub project_name: Option<String>,
    pub target_snippets: Vec<String>,
    pub conflicting_sibling_snippets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexWindowSnapshot {
    pub window_title: String,
    pub toolbar_project: Option<String>,
    pub active_sidebar_texts: Vec<String>,
    pub main_pane_texts: Vec<String>,
    pub has_resume_error: bool,
}

fn is_valid_uuid(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(idx, byte)| {
        if matches!(idx, 8 | 13 | 18 | 23) {
            *byte == b'-'
        } else {
            byte.is_ascii_hexdigit()
        }
    })
}

fn timestamp_to_ms(raw: f64) -> u64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0;
    }
    if raw >= 1_000_000_000_000.0 {
        raw.round() as u64
    } else {
        (raw * 1000.0).round() as u64
    }
}

fn resolve_root_thread_id<'a>(
    start_id: &'a str,
    parent_map: &'a BTreeMap<String, String>,
) -> &'a str {
    let mut visited = BTreeSet::new();
    visited.insert(start_id);
    let mut current = start_id;
    for _ in 0..8 {
        let Some(parent) = parent_map.get(current).map(String::as_str) else {
            break;
        };
        if !visited.insert(parent) {
            break;
        }
        current = parent;
    }
    current
}

type LatestTurnRow = (String, String, Option<String>);

struct CodexCoreDbs {
    codex: SqliteDb,
    state: SqliteDb,
}

struct HistoryDb {
    db: SqliteDb,
    latest_turn_stmt: Option<sqlite_ro::SqliteStmt<'static>>,
}

impl Drop for HistoryDb {
    fn drop(&mut self) {
        // Drop prepared statement before closing the owning SqliteDb handle.
        self.latest_turn_stmt = None;
    }
}

impl HistoryDb {
    fn open(codex_home: &Path) -> Result<Self, String> {
        Ok(Self {
            db: SqliteDb::open_readonly(&codex_home.join("thread_history_1.sqlite"))?,
            latest_turn_stmt: None,
        })
    }

    fn load_raw_priority_turn_ids(&self) -> Result<BTreeSet<String>, String> {
        let mut ids = self.db.query_text_set(
            "SELECT thread_id FROM thread_turns WHERE status = 'inProgress' GROUP BY thread_id ORDER BY MAX(rowid) DESC LIMIT 256",
        )?;
        ids.extend(self.db.query_text_set(
            "SELECT thread_id FROM thread_turns WHERE status = 'failed' GROUP BY thread_id ORDER BY MAX(rowid) DESC LIMIT 64",
        )?);
        Ok(ids)
    }

    fn latest_turn(&mut self, thread_id: &str) -> Result<Option<LatestTurnRow>, String> {
        if self.latest_turn_stmt.is_none() {
            let stmt = self.db.prepare(
                "SELECT turn_id, status, error_json FROM thread_turns WHERE thread_id = ?1 ORDER BY rollout_ordinal DESC LIMIT 1",
            )?;
            // SAFETY: `latest_turn_stmt` is always dropped before `self.db` in `Drop`
            // and never escapes `HistoryDb`.
            let static_stmt: sqlite_ro::SqliteStmt<'static> = unsafe { std::mem::transmute(stmt) };
            self.latest_turn_stmt = Some(static_stmt);
        }
        let stmt = self.latest_turn_stmt.as_mut().unwrap();
        stmt.reset()?;
        stmt.bind_text(1, thread_id)?;
        let row = if stmt.step()? {
            Some((stmt.col_text(0)?, stmt.col_text(1)?, stmt.col_opt_text(2)?))
        } else {
            None
        };
        let _ = stmt.reset();
        Ok(row)
    }
}

struct CodexDbs {
    core: CodexCoreDbs,
    history: HistoryDb,
}

impl CodexCoreDbs {
    fn open(codex_home: &Path) -> Result<Self, String> {
        validate_codex_dir(codex_home)?;
        let sqlite_dir = codex_home.join("sqlite");
        validate_codex_dir(&sqlite_dir)?;
        Ok(Self {
            codex: SqliteDb::open_readonly(&sqlite_dir.join("codex.db"))?,
            state: SqliteDb::open_readonly(&codex_home.join("state_5.sqlite"))?,
        })
    }

    fn load_parent_hierarchy(
        &self,
    ) -> Result<(BTreeSet<String>, BTreeMap<String, String>), String> {
        let mut child_ids = BTreeSet::new();
        let mut parent_map = BTreeMap::new();
        for (child, parent) in self.state.query_optional_text_pairs(
            "SELECT id, attached_thread_parent_id FROM threads WHERE attached_thread_parent_id IS NOT NULL AND attached_thread_parent_id != '' LIMIT 4096",
        )? {
            child_ids.insert(child.clone());
            if child != parent {
                parent_map.insert(child, parent);
            }
        }
        for (child, parent) in self.state.query_optional_text_pairs(
            "SELECT child_thread_id, parent_thread_id FROM thread_spawn_edges LIMIT 4096",
        )? {
            child_ids.insert(child.clone());
            if child != parent {
                parent_map.entry(child).or_insert(parent);
            }
        }
        Ok((child_ids, parent_map))
    }

    fn load_unread_receipts(&self) -> Result<BTreeMap<String, String>, String> {
        let mut stmt = self.state.prepare(
            "SELECT thread_id, first_unread_turn FROM thread_read_receipts WHERE first_unread_turn IS NOT NULL AND first_unread_turn != '' ORDER BY rowid DESC LIMIT 4096",
        )?;
        let mut map = BTreeMap::new();
        while stmt.step()? {
            let thread_id = stmt.col_text(0)?;
            if let Some(turn_id) = stmt.col_opt_text(1)?.filter(|s| !s.is_empty()) {
                map.insert(thread_id, turn_id);
            }
        }
        Ok(map)
    }
}

impl CodexDbs {
    fn open(codex_home: &Path) -> Result<Self, String> {
        let core = CodexCoreDbs::open(codex_home)?;
        let history = HistoryDb::open(codex_home)?;
        Ok(Self { core, history })
    }

    fn is_thread_archived(&self, thread_id: &str) -> Result<bool, String> {
        let mut stmt = self
            .core
            .state
            .prepare("SELECT archived FROM threads WHERE id = ?1 LIMIT 1")?;
        stmt.bind_text(1, thread_id)?;
        Ok(stmt.step()? && stmt.col_int64(0) != 0)
    }

    #[cfg(test)]
    fn load_priority_turn_ids(&self) -> Result<BTreeSet<String>, String> {
        let (_, parent_map) = self.core.load_parent_hierarchy()?;
        let raw = self.history.load_raw_priority_turn_ids()?;
        Ok(expand_priority_ids_with_roots(&raw, &parent_map))
    }
}

fn expand_priority_ids_with_roots(
    raw_ids: &BTreeSet<String>,
    parent_map: &BTreeMap<String, String>,
) -> BTreeSet<String> {
    let mut expanded = raw_ids.clone();
    for id in raw_ids {
        let root = resolve_root_thread_id(id, parent_map);
        if root != id {
            expanded.insert(root.to_owned());
        }
    }
    expanded
}

fn map_codex_status(
    in_active_chat_turns: bool,
    latest_turn: Option<&(String, String, Option<String>)>,
    first_unread_turn: Option<&str>,
    automation_pending: bool,
) -> CodexObservedStatus {
    let turn_status = latest_turn.map(|(_, status, _)| status.as_str());
    if in_active_chat_turns || turn_status == Some("inProgress") {
        return CodexObservedStatus::Working;
    }
    let has_unread_signal = first_unread_turn.is_some() || automation_pending;
    match turn_status {
        Some("failed") => {
            if has_unread_signal {
                CodexObservedStatus::Error
            } else {
                CodexObservedStatus::Idle
            }
        }
        Some("completed" | "interrupted") => {
            if has_unread_signal {
                CodexObservedStatus::Unread
            } else {
                CodexObservedStatus::Idle
            }
        }
        Some(other) => CodexObservedStatus::Unknown(other.to_owned()),
        None => CodexObservedStatus::Unknown("missing_turn".to_owned()),
    }
}

fn status_priority_rank(status: &CodexObservedStatus) -> u8 {
    match status {
        CodexObservedStatus::NeedsAttention => 0,
        CodexObservedStatus::Error => 1,
        CodexObservedStatus::Unread => 2,
        CodexObservedStatus::Working => 3,
        CodexObservedStatus::Idle => 4,
        CodexObservedStatus::Unknown(_) => 5,
    }
}

fn sort_codex_observations(observations: &mut [CodexThreadObservation]) {
    observations.sort_by(|a, b| {
        status_priority_rank(&a.status)
            .cmp(&status_priority_rank(&b.status))
            .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
    });
}

fn workspace_basename(workspace_path: &str) -> Option<&str> {
    let trimmed = workspace_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
}

fn workspace_matches_toolbar_project(workspace_path: &str, toolbar_project: Option<&str>) -> bool {
    let Some(proj) = toolbar_project.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    match workspace_basename(workspace_path) {
        Some(base) => base.eq_ignore_ascii_case(proj),
        None => true,
    }
}

pub fn apply_codex_window_signals(
    observations: &mut [CodexThreadObservation],
    signals: &CodexLiveWindowSignals,
) -> Option<(String, String, String, String)> {
    let fallback_window = [(
        signals.toolbar_project.as_deref(),
        signals.attention_sidebar_titles.as_slice(),
    )];
    let explicit_windows: Vec<(Option<&str>, &[String])> = signals
        .attention_windows
        .iter()
        .map(|(proj, titles)| (proj.as_deref(), titles.as_slice()))
        .collect();
    let windows: &[(Option<&str>, &[String])] = if explicit_windows.is_empty() {
        &fallback_window
    } else {
        &explicit_windows
    };

    let mut promote_indices = Vec::new();
    for (idx, obs) in observations.iter().enumerate() {
        if obs.status != CodexObservedStatus::Working {
            continue;
        }
        let title = obs.display_title.trim();
        if title.is_empty() {
            continue;
        }
        let matched = windows.iter().any(|(win_proj, titles)| {
            titles.iter().any(|candidate| candidate.trim() == title)
                && workspace_matches_toolbar_project(&obs.workspace_path, *win_proj)
                && observations
                    .iter()
                    .filter(|peer| {
                        peer.status == CodexObservedStatus::Working
                            && peer.display_title.trim() == title
                            && workspace_matches_toolbar_project(&peer.workspace_path, *win_proj)
                    })
                    .count()
                    == 1
        });
        if matched {
            promote_indices.push(idx);
        }
    }

    let mut status_mutated = false;
    for idx in promote_indices {
        let obs = &mut observations[idx];
        obs.status = CodexObservedStatus::NeedsAttention;
        if obs.watermark.is_empty() {
            obs.watermark = format!("{}:attention", obs.updated_at_ms);
        } else if !obs.watermark.ends_with(":attention") {
            obs.watermark.push_str(":attention");
        }
        status_mutated = true;
    }

    let mut frontmost_ack = None;
    if signals.is_frontmost {
        let toolbar_proj = signals
            .toolbar_project
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let ack_matches: Vec<usize> = observations
            .iter()
            .enumerate()
            .filter_map(|(idx, obs)| {
                if !matches!(
                    obs.status,
                    CodexObservedStatus::Unread | CodexObservedStatus::Error
                ) {
                    return None;
                }
                let title = obs.display_title.trim();
                if title.is_empty() {
                    return None;
                }
                let in_active_sidebar = signals
                    .active_sidebar_texts
                    .iter()
                    .any(|text| text.trim() == title);
                (in_active_sidebar
                    && workspace_matches_toolbar_project(&obs.workspace_path, toolbar_proj))
                .then_some(idx)
            })
            .collect();
        if let [idx] = ack_matches.as_slice() {
            let target_title = observations[*idx].display_title.trim();
            let total_matching = observations
                .iter()
                .filter(|obs| {
                    obs.display_title.trim() == target_title
                        && workspace_matches_toolbar_project(&obs.workspace_path, toolbar_proj)
                })
                .count();
            if total_matching == 1 {
                let obs = &mut observations[*idx];
                let watermark = if obs.watermark.is_empty() {
                    obs.updated_at_ms.to_string()
                } else {
                    obs.watermark.clone()
                };
                frontmost_ack = Some((
                    obs.thread_id.clone(),
                    obs.host_id.clone(),
                    obs.workspace_path.trim().to_owned(),
                    watermark,
                ));
                obs.status = CodexObservedStatus::Idle;
                status_mutated = true;
            }
        }
    }

    if status_mutated {
        sort_codex_observations(observations);
    }
    frontmost_ack
}

pub fn observe_codex_threads(
    codex_home: &Path,
    limit: usize,
) -> Result<Vec<CodexThreadObservation>, String> {
    let mut history_cache = None;
    observe_codex_threads_with_history_cache(codex_home, limit, &mut history_cache, None)
}

#[derive(Debug, Clone)]
struct CachedHistorySlice {
    codex_home: PathBuf,
    stamp: Vec<PathMetaStamp>,
    raw_priority_turn_ids: BTreeSet<String>,
    latest_turns: BTreeMap<String, Option<LatestTurnRow>>,
}

fn observe_codex_threads_with_history_cache(
    codex_home: &Path,
    limit: usize,
    history_cache: &mut Option<CachedHistorySlice>,
    history_stamp_before: Option<&[PathMetaStamp]>,
) -> Result<Vec<CodexThreadObservation>, String> {
    let core = CodexCoreDbs::open(codex_home)?;
    let mut opened_history: Option<HistoryDb> = None;
    let can_reuse_history = history_stamp_before.is_some_and(|stamp| {
        history_cache
            .as_ref()
            .is_some_and(|cached| cached.codex_home == codex_home && cached.stamp == stamp)
    });
    if !can_reuse_history {
        opened_history = Some(HistoryDb::open(codex_home)?);
    }
    if limit == 0 {
        return Ok(Vec::new());
    }
    let archived_ids = core.state.query_text_set(
        "SELECT id FROM threads WHERE archived != 0 ORDER BY rowid DESC LIMIT 4096",
    )?;
    let (child_thread_ids, parent_map) = core.load_parent_hierarchy()?;
    let active_turn_ids = core.codex.query_text_set(
        "SELECT thread_id FROM active_chat_turns GROUP BY thread_id ORDER BY MAX(observed_at_ms) DESC LIMIT 256",
    )?;
    let pending_automation_ids = core.codex.query_text_set(
        "SELECT thread_id FROM automation_runs WHERE status = 'PENDING_REVIEW' AND read_at IS NULL GROUP BY thread_id ORDER BY MAX(rowid) DESC LIMIT 256",
    )?;
    let unread_receipts = core.load_unread_receipts()?;
    let raw_priority_turn_ids = if can_reuse_history {
        history_cache
            .as_ref()
            .unwrap()
            .raw_priority_turn_ids
            .clone()
    } else {
        opened_history
            .as_ref()
            .unwrap()
            .load_raw_priority_turn_ids()?
    };
    let priority_turn_ids = expand_priority_ids_with_roots(&raw_priority_turn_ids, &parent_map);

    let mut latest_turns_map = if can_reuse_history {
        history_cache.as_ref().unwrap().latest_turns.clone()
    } else {
        BTreeMap::new()
    };

    let mut lookup_latest_turn = |thread_id: &str| -> Result<Option<LatestTurnRow>, String> {
        if let Some(cached) = latest_turns_map.get(thread_id) {
            return Ok(cached.clone());
        }
        if opened_history.is_none() {
            opened_history = Some(HistoryDb::open(codex_home)?);
        }
        let row = opened_history.as_mut().unwrap().latest_turn(thread_id)?;
        latest_turns_map.insert(thread_id.to_owned(), row.clone());
        Ok(row)
    };

    let mut child_rollups: BTreeMap<String, (CodexObservedStatus, String)> = BTreeMap::new();
    for cid in &child_thread_ids {
        if !is_valid_uuid(cid)
            || archived_ids.contains(cid)
            || (!active_turn_ids.contains(cid) && !raw_priority_turn_ids.contains(cid))
        {
            continue;
        }
        let root_id = resolve_root_thread_id(cid, &parent_map);
        if root_id == cid || child_thread_ids.contains(root_id) || archived_ids.contains(root_id) {
            continue;
        }
        let latest_turn = lookup_latest_turn(cid)?;
        let child_status = map_codex_status(
            active_turn_ids.contains(cid),
            latest_turn.as_ref(),
            unread_receipts.get(cid).map(String::as_str),
            pending_automation_ids.contains(cid),
        );
        let rolled = match child_status {
            CodexObservedStatus::Working => Some((CodexObservedStatus::Working, ":subwork".into())),
            CodexObservedStatus::Error => {
                let child_turn = latest_turn
                    .as_ref()
                    .map(|(id, _, _)| id.as_str())
                    .unwrap_or(cid.as_str());
                Some((
                    CodexObservedStatus::Error,
                    format!(":suberror:{child_turn}"),
                ))
            }
            _ => None,
        };
        if let Some((status, suffix)) = rolled {
            let replace = child_rollups.get(root_id).is_none_or(|(existing, _)| {
                status_priority_rank(&status) < status_priority_rank(existing)
            });
            if replace {
                child_rollups.insert(root_id.to_owned(), (status, suffix));
            }
        }
    }

    let mut catalog = core.codex.prepare(
        "SELECT c.thread_id, c.host_id, c.display_title, COALESCE(c.cwd, ''), \
         COALESCE(c.source_updated_at, c.source_recency_at, 0) \
         FROM local_thread_catalog c \
         LEFT JOIN local_thread_catalog_hosts h ON c.host_id = h.host_id \
         WHERE c.missing_candidate = 0 \
           AND COALESCE(h.host_kind, '') != 'chatgpt' \
           AND COALESCE(c.source_kind, '') != 'chatgpt' \
         ORDER BY COALESCE(c.source_updated_at, c.source_recency_at, 0) DESC LIMIT 512",
    )?;

    let mut observations = Vec::with_capacity(limit.min(64));
    while catalog.step()? {
        let thread_id = catalog.col_text(0)?;
        if !is_valid_uuid(&thread_id)
            || archived_ids.contains(&thread_id)
            || child_thread_ids.contains(&thread_id)
        {
            continue;
        }
        let in_active_turns = active_turn_ids.contains(&thread_id);
        let automation_pending = pending_automation_ids.contains(&thread_id);
        let first_unread_turn = unread_receipts.get(&thread_id).map(String::as_str);
        let has_child_rollup = child_rollups.contains_key(&thread_id);
        let is_priority = in_active_turns
            || automation_pending
            || first_unread_turn.is_some()
            || priority_turn_ids.contains(&thread_id)
            || has_child_rollup;
        if observations.len() >= limit && !is_priority {
            continue;
        }
        let host_id = catalog.col_text(1)?;
        let display_title = catalog.col_text(2)?;
        let workspace_path = catalog.col_text(3)?;
        let updated_at_ms = timestamp_to_ms(catalog.col_double(4));

        let latest_turn = lookup_latest_turn(&thread_id)?;
        let mut status = map_codex_status(
            in_active_turns,
            latest_turn.as_ref(),
            first_unread_turn,
            automation_pending,
        );
        let turn_id = latest_turn
            .as_ref()
            .map(|(id, _, _)| id.as_str())
            .unwrap_or("");
        let unread_str = first_unread_turn.unwrap_or("");
        let mut watermark = format!("{turn_id}:{unread_str}:{updated_at_ms}");
        if let Some((rolled_status, rolled_suffix)) = child_rollups.get(&thread_id) {
            if status_priority_rank(rolled_status) < status_priority_rank(&status) {
                status = rolled_status.clone();
                watermark.push_str(rolled_suffix);
            }
        }

        observations.push(CodexThreadObservation {
            thread_id,
            host_id,
            display_title,
            workspace_path,
            status,
            updated_at_ms,
            watermark,
        });
    }
    drop(lookup_latest_turn);
    drop(opened_history);
    if let Some(before_slice) = history_stamp_before {
        let after_slice = capture_history_files_stamp(codex_home);
        if stamps_stable_for_cache(before_slice, &after_slice, &HISTORY_STAMP_MODES) {
            *history_cache = Some(CachedHistorySlice {
                codex_home: codex_home.to_path_buf(),
                stamp: after_slice,
                raw_priority_turn_ids,
                latest_turns: latest_turns_map,
            });
        } else {
            *history_cache = None;
        }
    }
    sort_codex_observations(&mut observations);
    observations.truncate(limit);
    Ok(observations)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PathMetaStamp {
    exists: bool,
    is_symlink: bool,
    is_file: bool,
    is_dir: bool,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    uid: u32,
    #[cfg(unix)]
    mode: u32,
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    ctime: (i64, i64),
    header_prefix: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CodexFilesStamp {
    entries: Vec<PathMetaStamp>,
}

fn read_small_header_nofollow(path: &Path, max_bytes: usize) -> Option<Vec<u8>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(crate::regular_file_nofollow_open_flags());
    }
    let file = options.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let mut buf = Vec::with_capacity(max_bytes);
    file.take(max_bytes as u64).read_to_end(&mut buf).ok()?;
    Some(buf)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StampMode {
    Directory,
    MainDb,
    WalFile,
    ShmFile,
}

fn capture_path_stamp(path: &Path, mode: StampMode) -> PathMetaStamp {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return PathMetaStamp {
            exists: false,
            is_symlink: false,
            is_file: false,
            is_dir: false,
            #[cfg(unix)]
            dev: 0,
            #[cfg(unix)]
            ino: 0,
            #[cfg(unix)]
            uid: 0,
            #[cfg(unix)]
            mode: 0,
            len: 0,
            modified: None,
            #[cfg(unix)]
            ctime: (0, 0),
            header_prefix: None,
        };
    };
    let ft = meta.file_type();
    let is_symlink = ft.is_symlink();
    let is_file = ft.is_file();
    let is_dir = ft.is_dir();
    #[cfg(unix)]
    let (dev, ino, uid, file_mode, raw_ctime) = {
        use std::os::unix::fs::MetadataExt;
        (
            meta.dev(),
            meta.ino(),
            meta.uid(),
            meta.mode(),
            (meta.ctime(), meta.ctime_nsec()),
        )
    };
    let header_bytes = match mode {
        StampMode::Directory | StampMode::MainDb => 0,
        StampMode::WalFile => 32,
        StampMode::ShmFile => 48,
    };
    let header_prefix = if header_bytes > 0 && is_file && !is_symlink && meta.len() > 0 {
        read_small_header_nofollow(path, header_bytes)
    } else {
        None
    };
    let include_len = !matches!(mode, StampMode::Directory);
    let include_times = matches!(mode, StampMode::MainDb | StampMode::WalFile);
    PathMetaStamp {
        exists: true,
        is_symlink,
        is_file,
        is_dir,
        #[cfg(unix)]
        dev,
        #[cfg(unix)]
        ino,
        #[cfg(unix)]
        uid,
        #[cfg(unix)]
        mode: file_mode,
        len: if include_len { meta.len() } else { 0 },
        modified: if include_times {
            meta.modified().ok()
        } else {
            None
        },
        #[cfg(unix)]
        ctime: if include_times { raw_ctime } else { (0, 0) },
        header_prefix,
    }
}

const CODEX_STAMP_MODES: [StampMode; 11] = [
    StampMode::Directory,
    StampMode::Directory,
    StampMode::MainDb,
    StampMode::WalFile,
    StampMode::ShmFile,
    StampMode::MainDb,
    StampMode::WalFile,
    StampMode::ShmFile,
    StampMode::MainDb,
    StampMode::WalFile,
    StampMode::ShmFile,
];
const HISTORY_STAMP_MODES: [StampMode; 3] =
    [StampMode::MainDb, StampMode::WalFile, StampMode::ShmFile];

fn capture_history_files_stamp(codex_home: &Path) -> Vec<PathMetaStamp> {
    let paths: [(PathBuf, StampMode); 3] = [
        (
            codex_home.join("thread_history_1.sqlite"),
            StampMode::MainDb,
        ),
        (
            codex_home.join("thread_history_1.sqlite-wal"),
            StampMode::WalFile,
        ),
        (
            codex_home.join("thread_history_1.sqlite-shm"),
            StampMode::ShmFile,
        ),
    ];
    paths
        .iter()
        .map(|(path, mode)| capture_path_stamp(path, *mode))
        .collect()
}

fn is_uninitialized_shm(stamp: &PathMetaStamp) -> bool {
    !stamp.exists
        || stamp.len == 0
        || stamp
            .header_prefix
            .as_ref()
            .is_none_or(|bytes| bytes.iter().all(|&b| b == 0))
}

fn stamps_stable_for_cache(
    before: &[PathMetaStamp],
    after: &[PathMetaStamp],
    modes: &[StampMode],
) -> bool {
    if before.len() != after.len() || before.len() != modes.len() {
        return false;
    }
    for (idx, ((b, a), mode)) in before
        .iter()
        .zip(after.iter())
        .zip(modes.iter())
        .enumerate()
    {
        if b == a {
            continue;
        }
        // Opening a read-only SQLite WAL DB can bootstrap or reset an empty-WAL `-shm`
        // index file without any concurrent writer modifying the main DB or WAL.
        let wal_empty_and_unchanged = idx > 0
            && matches!(modes[idx - 1], StampMode::WalFile)
            && before[idx - 1] == after[idx - 1]
            && (!before[idx - 1].exists || before[idx - 1].len == 0);
        let shm_self_bootstrap = matches!(mode, StampMode::ShmFile)
            && (is_uninitialized_shm(b) || wal_empty_and_unchanged)
            && (!a.exists || (a.is_file && !a.is_symlink));
        if !shm_self_bootstrap {
            return false;
        }
    }
    true
}

fn capture_codex_files_stamp(codex_home: &Path) -> CodexFilesStamp {
    let sqlite_dir = codex_home.join("sqlite");
    let paths: [(PathBuf, StampMode); 11] = [
        (codex_home.to_path_buf(), StampMode::Directory),
        (sqlite_dir.clone(), StampMode::Directory),
        (sqlite_dir.join("codex.db"), StampMode::MainDb),
        (sqlite_dir.join("codex.db-wal"), StampMode::WalFile),
        (sqlite_dir.join("codex.db-shm"), StampMode::ShmFile),
        (codex_home.join("state_5.sqlite"), StampMode::MainDb),
        (codex_home.join("state_5.sqlite-wal"), StampMode::WalFile),
        (codex_home.join("state_5.sqlite-shm"), StampMode::ShmFile),
        (
            codex_home.join("thread_history_1.sqlite"),
            StampMode::MainDb,
        ),
        (
            codex_home.join("thread_history_1.sqlite-wal"),
            StampMode::WalFile,
        ),
        (
            codex_home.join("thread_history_1.sqlite-shm"),
            StampMode::ShmFile,
        ),
    ];
    CodexFilesStamp {
        entries: paths
            .iter()
            .map(|(path, mode)| capture_path_stamp(path, *mode))
            .collect(),
    }
}

fn is_transient_sqlite_error(err: &str) -> bool {
    err.contains(":5:") || err.contains(":6:") || err.contains("database is locked")
}

#[derive(Debug, Clone)]
struct CachedCodexObservations {
    codex_home: PathBuf,
    limit: usize,
    stamp: CodexFilesStamp,
    result: Result<Vec<CodexThreadObservation>, String>,
}

#[derive(Debug, Default)]
pub struct CodexObservationCache {
    cached: Option<CachedCodexObservations>,
    history_cache: Option<CachedHistorySlice>,
    cache_hits: u64,
    db_reads: u64,
}

impl CodexObservationCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe(
        &mut self,
        codex_home: &Path,
        limit: usize,
    ) -> Result<Vec<CodexThreadObservation>, String> {
        let stamp_before = capture_codex_files_stamp(codex_home);
        if let Some(cached) = self.cached.as_ref() {
            if cached.codex_home == codex_home
                && cached.limit == limit
                && cached.stamp == stamp_before
            {
                self.cache_hits = self.cache_hits.saturating_add(1);
                return cached.result.clone();
            }
        }
        self.db_reads = self.db_reads.saturating_add(1);
        let history_before = &stamp_before.entries[8..11];
        let result = observe_codex_threads_with_history_cache(
            codex_home,
            limit,
            &mut self.history_cache,
            Some(history_before),
        );
        let stamp_after = capture_codex_files_stamp(codex_home);
        let cacheable = match &result {
            Ok(_) => true,
            Err(err) => !is_transient_sqlite_error(err),
        };
        if cacheable
            && stamps_stable_for_cache(
                &stamp_before.entries,
                &stamp_after.entries,
                &CODEX_STAMP_MODES,
            )
        {
            self.cached = Some(CachedCodexObservations {
                codex_home: codex_home.to_path_buf(),
                limit,
                stamp: stamp_after,
                result: result.clone(),
            });
        } else {
            self.cached = None;
        }
        result
    }

    pub fn clear(&mut self) {
        self.cached = None;
        self.history_cache = None;
    }

    pub fn stats(&self) -> (u64, u64) {
        (self.cache_hits, self.db_reads)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use tests::test_support;
