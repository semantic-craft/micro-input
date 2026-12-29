use super::*;

impl WorkbenchStore {
    pub fn start_antigravity_live_poller(&self) {
        if self.config.isolated {
            return;
        }
        let ag_tx = self.hardware_event_tx.clone();
        let ag_beats = self.live_heartbeats.clone();
        let ag_foreground = self.shared_foreground_bundle_id();
        let ag_epoch_source = Arc::clone(&self.lifecycle_epoch);
        let ag_live_source = Arc::clone(&self.live_session_source);
        let _ = std::thread::Builder::new()
            .name("mi-ag-poller".to_string())
            .spawn(move || {
                let mut seen_running_ids = BTreeSet::new();
                let mut completed_transition_watermarks = BTreeMap::new();
                let mut liveness = AntigravityLivenessTracker::new();
                let mut ag_cache = AntigravityPollCache::default();
                let mut ag_emitter = LiveCatalogEmitter::default();
                loop {
                    if ag_tx.is_closed() {
                        break;
                    }
                    mi_macos::perf::inc_poller_ticks();
                    let source_gen = {
                        let (lock, _) = &*ag_live_source;
                        lock.lock().unwrap().generation
                    };
                    let epoch = ag_epoch_source.load(Ordering::Acquire);
                    let bundle = ag_foreground
                        .read()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    let check_ag_focus = bundle
                        .as_deref()
                        .is_none_or(|id| id.eq_ignore_ascii_case("com.google.antigravity"));
                    let poll_started = Instant::now();
                    let ag_update = poll_antigravity_daemon_candidates_with_liveness_cached(
                        &mut seen_running_ids,
                        &mut completed_transition_watermarks,
                        &mut liveness,
                        &mut ag_cache,
                        check_ag_focus,
                    );
                    let poll_elapsed = poll_started.elapsed();
                    let ag_active = match ag_update {
                        AntigravityPollUpdate::Replace(ag_catalog) => {
                            let Ok(emission) = ag_emitter.publish(
                                &ag_tx,
                                &ag_beats,
                                LiveSessionSource::Antigravity,
                                epoch,
                                ag_catalog,
                                liveness.has_live_connection(),
                            ) else {
                                break;
                            };
                            emission.ag_needs_fast_poll(ag_emitter.last_catalog.as_ref())
                        }
                        AntigravityPollUpdate::KeepExisting => true,
                    };
                    if ag_tx.is_closed() {
                        break;
                    }
                    let wait_duration = antigravity_poller_wait_interval(
                        ag_active,
                        liveness.consecutive_failures(),
                        poll_elapsed,
                    );
                    let (lock, cvar) = &*ag_live_source;
                    let mut guard = lock.lock().unwrap();
                    let deadline = Instant::now() + wait_duration;
                    while guard.generation == source_gen && !ag_tx.is_closed() {
                        let remaining = deadline.saturating_duration_since(Instant::now());
                        if remaining.is_zero() {
                            break;
                        }
                        let (next_guard, result) = cvar.wait_timeout(guard, remaining).unwrap();
                        guard = next_guard;
                        if result.timed_out() {
                            break;
                        }
                    }
                }
            });

        let codex_tx = self.hardware_event_tx.clone();
        let codex_beats = self.live_heartbeats.clone();
        let codex_foreground = self.shared_foreground_bundle_id();
        let codex_epoch_source = Arc::clone(&self.lifecycle_epoch);
        let codex_live_source = Arc::clone(&self.live_session_source);
        let _ = std::thread::Builder::new()
            .name("mi-codex-poller".to_string())
            .spawn(move || {
                let mut codex_cache = mi_macos::CodexObservationCache::new();
                let mut codex_emitter = LiveCatalogEmitter::default();
                let mut wal_waiter = CodexWalWaiter::new(
                    Arc::clone(&codex_live_source),
                    mi_macos::default_codex_home(),
                );
                loop {
                    if codex_tx.is_closed() {
                        break;
                    }
                    let (source_gen, codex_gen) = {
                        let (lock, _) = &*codex_live_source;
                        let guard = lock.lock().unwrap();
                        (guard.generation, guard.codex_generation)
                    };
                    let epoch = codex_epoch_source.load(Ordering::Acquire);
                    let bundle = codex_foreground
                        .read()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    let codex_frontmost = bundle.as_deref().map_or_else(
                        || mi_macos::is_bundle_frontmost("com.openai.codex"),
                        |id| id.eq_ignore_ascii_case("com.openai.codex"),
                    );
                    let codex_catalog =
                        poll_codex_session_candidates_cached(&mut codex_cache, codex_frontmost);
                    let codex_active =
                        catalog_has_active_candidates(codex_catalog.as_ref(), codex_frontmost);
                    if codex_emitter
                        .publish(
                            &codex_tx,
                            &codex_beats,
                            LiveSessionSource::Codex,
                            epoch,
                            codex_catalog,
                            true,
                        )
                        .is_err()
                    {
                        break;
                    }
                    if codex_tx.is_closed() {
                        break;
                    }
                    wal_waiter.wait_for_next_poll(
                        &codex_tx,
                        source_gen,
                        codex_gen,
                        codex_active,
                        Instant::now(),
                    );
                }
            });
    }
}

const LIVE_POLLER_ACTIVE_INTERVAL: Duration = Duration::from_millis(1500);
const LIVE_POLLER_IDLE_INTERVAL: Duration = Duration::from_millis(4000);
const CODEX_WAL_IDLE_INTERVAL: Duration = Duration::from_secs(30);
const CODEX_WAL_ACTIVE_COALESCE_INTERVAL: Duration = Duration::from_millis(250);
const ANTIGRAVITY_SLOW_POLL_THRESHOLD: Duration = Duration::from_secs(2);
const ANTIGRAVITY_SLOW_POLL_MAX_INTERVAL: Duration = Duration::from_secs(15);

pub(super) fn codex_poller_wait_interval(codex_active: bool, has_wal_watcher: bool) -> Duration {
    if codex_active {
        LIVE_POLLER_ACTIVE_INTERVAL
    } else if has_wal_watcher {
        CODEX_WAL_IDLE_INTERVAL
    } else {
        LIVE_POLLER_IDLE_INTERVAL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodexWaitOutcome {
    AlreadyWoken,
    WalChanged,
    ExternalWake,
    Timeout,
    Fallback,
}

struct CodexWalWaiter {
    #[cfg(test)]
    wait_ready: Option<std::sync::mpsc::Sender<()>>,
    live_source: Arc<(Mutex<LiveSessionSourceState>, Condvar)>,
    codex_home: Option<PathBuf>,
    watcher: Option<mi_macos::CodexWalWatcher>,
}

impl CodexWalWaiter {
    fn new(
        live_source: Arc<(Mutex<LiveSessionSourceState>, Condvar)>,
        codex_home: Option<PathBuf>,
    ) -> Self {
        let mut waiter = Self {
            live_source,
            codex_home,
            watcher: None,
            #[cfg(test)]
            wait_ready: None,
        };
        waiter.ensure_attached();
        waiter
    }

    fn ensure_attached(&mut self) {
        if let Some(watcher) = self.watcher.as_ref() {
            if watcher.watched_fd_count() > 0 {
                return;
            }
            self.detach();
        }
        let Some(codex_home) = self.codex_home.as_deref() else {
            return;
        };
        if !fs::symlink_metadata(codex_home)
            .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.file_type().is_dir())
        {
            return;
        }
        if let Ok(watcher) = mi_macos::CodexWalWatcher::new(codex_home) {
            let waker = watcher.waker();
            self.watcher = Some(watcher);
            let (lock, _) = &*self.live_source;
            lock.lock().unwrap().codex_waker = Some(waker);
        }
    }

    fn detach(&mut self) {
        {
            let (lock, _) = &*self.live_source;
            lock.lock().unwrap().codex_waker = None;
        }
        self.watcher = None;
    }

    #[cfg(test)]
    fn has_watcher(&self) -> bool {
        self.watcher.is_some()
    }

    fn wait_for_next_poll(
        &mut self,
        tx: &RuntimeInbox,
        source_gen: u64,
        codex_gen: u64,
        codex_active: bool,
        poll_done: Instant,
    ) -> CodexWaitOutcome {
        self.ensure_attached();
        let wait_duration = codex_poller_wait_interval(codex_active, self.watcher.is_some());
        if self.watcher.is_some() {
            let should_wait = {
                let (lock, _) = &*self.live_source;
                let guard = lock.lock().unwrap();
                guard.generation == source_gen
                    && guard.codex_generation == codex_gen
                    && !tx.is_closed()
            };
            if !should_wait {
                return CodexWaitOutcome::AlreadyWoken;
            }
            #[cfg(test)]
            if let Some(ready) = &self.wait_ready {
                ready.send(()).unwrap();
            }
            let wait_result = self.watcher.as_mut().unwrap().wait(wait_duration);
            match wait_result {
                Ok(mi_macos::CodexWalEvent::Changed) => {
                    if self
                        .watcher
                        .as_ref()
                        .is_some_and(|w| w.watched_fd_count() == 0)
                    {
                        self.detach();
                    }
                    if codex_active {
                        let coalesce =
                            CODEX_WAL_ACTIVE_COALESCE_INTERVAL.saturating_sub(poll_done.elapsed());
                        if !coalesce.is_zero() {
                            self.wait_cvar(tx, source_gen, codex_gen, coalesce);
                        }
                    }
                    return CodexWaitOutcome::WalChanged;
                }
                Ok(mi_macos::CodexWalEvent::Woken) => {
                    if self
                        .watcher
                        .as_ref()
                        .is_some_and(|w| w.watched_fd_count() == 0)
                    {
                        self.detach();
                    }
                    return CodexWaitOutcome::ExternalWake;
                }
                Ok(mi_macos::CodexWalEvent::Timeout) => {
                    if self
                        .watcher
                        .as_ref()
                        .is_some_and(|w| w.watched_fd_count() == 0)
                    {
                        self.detach();
                    }
                    return CodexWaitOutcome::Timeout;
                }
                Err(_) => {
                    self.detach();
                }
            }
        }
        let fallback_duration = codex_poller_wait_interval(codex_active, false);
        self.wait_cvar(tx, source_gen, codex_gen, fallback_duration);
        CodexWaitOutcome::Fallback
    }

    fn wait_cvar(&self, tx: &RuntimeInbox, source_gen: u64, codex_gen: u64, duration: Duration) {
        let (lock, cvar) = &*self.live_source;
        let mut guard = lock.lock().unwrap();
        let deadline = Instant::now() + duration;
        while guard.generation == source_gen
            && guard.codex_generation == codex_gen
            && !tx.is_closed()
        {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            #[cfg(test)]
            if let Some(ready) = &self.wait_ready {
                let _ = ready.send(());
            }
            let (next_guard, result) = cvar.wait_timeout(guard, remaining).unwrap();
            guard = next_guard;
            if result.timed_out() {
                break;
            }
        }
    }
}

impl Drop for CodexWalWaiter {
    fn drop(&mut self) {
        self.detach();
    }
}

pub(super) fn live_poller_wait_interval(ag_active: bool, codex_active: bool) -> Duration {
    if ag_active || codex_active {
        LIVE_POLLER_ACTIVE_INTERVAL
    } else {
        LIVE_POLLER_IDLE_INTERVAL
    }
}

pub(super) fn antigravity_poller_wait_interval(
    ag_active: bool,
    disconnect_failures: u32,
    last_poll_elapsed: Duration,
) -> Duration {
    if disconnect_failures > 0 {
        return match disconnect_failures {
            1 => Duration::from_secs(3),
            2 => Duration::from_secs(5),
            3 => Duration::from_secs(15),
            _ => Duration::from_secs(30),
        };
    }
    let base = live_poller_wait_interval(ag_active, false);
    if last_poll_elapsed > ANTIGRAVITY_SLOW_POLL_THRESHOLD {
        base.max(last_poll_elapsed.saturating_mul(2))
            .min(ANTIGRAVITY_SLOW_POLL_MAX_INTERVAL)
    } else {
        base
    }
}

pub(super) fn catalog_has_active_candidates(
    catalog: Option<&NavigationCatalog>,
    app_is_frontmost: bool,
) -> bool {
    catalog.is_some_and(|cat| {
        cat.candidates.iter().any(|cand| match cand.phase {
            FourAppSessionKind::Working | FourAppSessionKind::NeedsAttention => true,
            FourAppSessionKind::BlueDotCompleted | FourAppSessionKind::Error => app_is_frontmost,
            FourAppSessionKind::Idle => false,
        })
    })
}

pub(super) fn catalog_semantically_eq(
    left: Option<&NavigationCatalog>,
    right: Option<&NavigationCatalog>,
) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.instance == b.instance
                && a.candidates == b.candidates
                && a.project_ids == b.project_ids
                && a.frontmost_acknowledged == b.frontmost_acknowledged
        }
        _ => false,
    }
}

#[derive(Debug, Default)]
pub(super) struct LiveCatalogEmitter {
    last_epoch: Option<u64>,
    last_catalog: Option<NavigationCatalog>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CatalogEmission {
    Changed,
    Republish,
    Skip,
}

impl CatalogEmission {
    fn ag_needs_fast_poll(&self, catalog: Option<&NavigationCatalog>) -> bool {
        (*self == Self::Changed && catalog.is_some())
            || catalog_has_active_candidates(catalog, false)
    }
}

impl LiveCatalogEmitter {
    fn observe(&mut self, incoming: Option<&NavigationCatalog>, epoch: u64) -> CatalogEmission {
        let previous = self.last_epoch.replace(epoch);
        if previous.is_none() || !catalog_semantically_eq(self.last_catalog.as_ref(), incoming) {
            self.last_catalog = incoming.cloned();
            CatalogEmission::Changed
        } else if previous != Some(epoch) {
            CatalogEmission::Republish
        } else {
            CatalogEmission::Skip
        }
    }

    pub(super) fn publish(
        &mut self,
        tx: &RuntimeInbox,
        beats: &state::sessions::LiveHeartbeats,
        source: LiveSessionSource,
        epoch: u64,
        catalog: Option<NavigationCatalog>,
        successful: bool,
    ) -> Result<CatalogEmission, ()> {
        let mut emission = self.observe(catalog.as_ref(), epoch);
        // A synthetic disconnect row is publishable, but is not an observation.
        if let Some(c) = catalog.as_ref().filter(|_| successful) {
            if beats.refresh(source, c.observed_at, emission == CatalogEmission::Skip) {
                emission = CatalogEmission::Republish;
            }
        }
        if emission != CatalogEmission::Skip {
            tx.send(HardwareLoopEvent::LiveCandidatesUpdated {
                epoch,
                source,
                catalog,
            })?;
            if source == LiveSessionSource::Antigravity && emission == CatalogEmission::Republish {
                mi_macos::perf::inc_ag_keepalive_emits();
            }
        }
        Ok(emission)
    }
}

#[cfg(test)]
pub(super) const ANTIGRAVITY_HUB_MAX_BYTES: usize = 65_536;
#[cfg(not(test))]
const ANTIGRAVITY_HUB_MAX_BYTES: usize = 65_536;
const MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
const ANTIGRAVITY_HTTP_READ_TIMEOUT: Duration = Duration::from_secs(2);
const ANTIGRAVITY_HTTP_DEADLINE: Duration = Duration::from_secs(15);

#[cfg(unix)]
fn current_uid() -> u32 {
    extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

pub(super) fn ensure_private_document_dir(dir: &Path) -> Result<(), WorkbenchError> {
    mi_macos::ensure_private_dir(dir).map_err(WorkbenchError::Storage)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CsrfToken(String);

impl CsrfToken {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty()
            || raw.trim() != raw
            || raw
                .chars()
                .any(|ch| ch.is_ascii_control() || matches!(ch, '\r' | '\n' | '\0'))
        {
            return None;
        }
        Some(Self(raw.to_owned()))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone)]
pub(super) struct ParsedAntigravityHub {
    pub(super) port: u16,
    pub(super) csrf: CsrfToken,
    pub(super) ui_port: u16,
    hub: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HubFileIdentity {
    path: PathBuf,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    len: u64,
    modified: Option<std::time::SystemTime>,
}

#[derive(Debug, Default)]
pub(super) struct AntigravityPollCache {
    cached_hub_dir_mtime: Option<std::time::SystemTime>,
    cached_hub_identity: Option<HubFileIdentity>,
    cached_hub: Option<ParsedAntigravityHub>,
    last_instance: Option<AntigravityInstance>,
    last_body_fingerprint: Option<(usize, u64)>,
    focus: mi_macos::native_ax::AntigravityFocus,
    confirmed: BTreeMap<String, String>,
    last_ack: Option<(NavigationPlace, String)>,
    last_classified: Option<ClassifiedAntigravityTrajectories>,
    pending_checked_for_focus: bool,
}

fn body_fingerprint(bytes: &[u8]) -> (usize, u64) {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hasher.write(bytes);
    (bytes.len(), hasher.finish())
}

impl AntigravityPollCache {
    fn freshest_hub_in(&mut self, daemon_dir: &Path) -> Option<ParsedAntigravityHub> {
        let dir_mtime = fs::symlink_metadata(daemon_dir)
            .ok()
            .filter(|m| !m.file_type().is_symlink() && m.file_type().is_dir())
            .and_then(|m| m.modified().ok());
        if let (Some(cur_dir_mtime), Some(cached_dir_mtime), Some(ident), Some(parsed)) = (
            dir_mtime,
            self.cached_hub_dir_mtime,
            self.cached_hub_identity.as_ref(),
            self.cached_hub.as_ref(),
        ) {
            if cur_dir_mtime == cached_dir_mtime {
                if let Ok(meta) = fs::symlink_metadata(&ident.path) {
                    if !meta.file_type().is_symlink() && meta.file_type().is_file() {
                        #[cfg(unix)]
                        let same_inode = {
                            use std::os::unix::fs::MetadataExt;
                            meta.dev() == ident.dev && meta.ino() == ident.ino
                        };
                        #[cfg(not(unix))]
                        let same_inode = true;
                        if same_inode
                            && meta.len() == ident.len
                            && meta.modified().ok() == ident.modified
                        {
                            return Some(parsed.clone());
                        }
                    }
                }
            }
        }
        let verified_dir = mi_macos::verify_existing_private_dir(daemon_dir).ok()?;
        let entries = fs::read_dir(&verified_dir).ok()?;
        let mut hubs: Vec<(std::time::SystemTime, PathBuf, fs::Metadata)> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let path = e.path();
                let name = path.file_name()?.to_str()?;
                if !name.starts_with("hub_") || !name.ends_with(".json") {
                    return None;
                }
                let entry_meta = fs::symlink_metadata(&path).ok()?;
                if entry_meta.file_type().is_symlink() || !entry_meta.file_type().is_file() {
                    return None;
                }
                let modified = entry_meta.modified().ok()?;
                Some((modified, path, entry_meta))
            })
            .collect();
        hubs.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, path, meta) in hubs {
            if let Some(parsed) = read_antigravity_hub_file(&path) {
                #[cfg(unix)]
                let (dev, ino) = {
                    use std::os::unix::fs::MetadataExt;
                    (meta.dev(), meta.ino())
                };
                self.cached_hub_dir_mtime = dir_mtime;
                self.cached_hub_identity = Some(HubFileIdentity {
                    path,
                    #[cfg(unix)]
                    dev,
                    #[cfg(unix)]
                    ino,
                    len: meta.len(),
                    modified: meta.modified().ok(),
                });
                self.cached_hub = Some(parsed.clone());
                return Some(parsed);
            }
        }
        self.cached_hub_dir_mtime = None;
        self.cached_hub_identity = None;
        self.cached_hub = None;
        None
    }

    fn freshest_hub(&mut self) -> Option<(u16, CsrfToken, AntigravityInstance)> {
        let home = env::var_os("HOME").map(PathBuf::from)?;
        let daemon_dir = home.join(".gemini/antigravity/daemon");
        let parsed = self.freshest_hub_in(&daemon_dir)?;
        let pid = mi_macos::session_navigation::antigravity_process_id()?;
        Some((
            parsed.port,
            parsed.csrf,
            AntigravityInstance {
                hub: parsed.hub,
                pid,
                ui_port: parsed.ui_port,
                http_port: parsed.port,
            },
        ))
    }

    fn verify_hub_unchanged(&mut self, expected: &AntigravityInstance) -> bool {
        let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
            return false;
        };
        let daemon_dir = home.join(".gemini/antigravity/daemon");
        let Some(parsed) = self.freshest_hub_in(&daemon_dir) else {
            return false;
        };
        parsed.hub == expected.hub
            && parsed.port == expected.http_port
            && parsed.ui_port == expected.ui_port
            && mi_macos::is_process_alive(expected.pid)
    }

    fn classify_and_confirm(
        &mut self,
        instance: &AntigravityInstance,
        body: &[u8],
        seen: &mut BTreeSet<String>,
        transitions: &mut BTreeMap<String, String>,
        check_focus: impl FnOnce(&mut mi_macos::native_ax::AntigravityFocus) -> Option<bool>,
        crawl: impl FnOnce() -> Option<String>,
    ) -> Option<ClassifiedAntigravityTrajectories> {
        let new_instance = self.last_instance.as_ref() != Some(instance);
        let fingerprint = body_fingerprint(body);
        let body_changed = self.last_body_fingerprint != Some(fingerprint);
        let mut classified = self.classify_or_reuse(instance, body, seen, transitions)?;
        if new_instance {
            self.confirmed.clear();
            self.last_ack = None;
            self.pending_checked_for_focus = false;
        }
        let Some(window_changed) = check_focus(&mut self.focus) else {
            self.last_ack = None;
            self.pending_checked_for_focus = false;
            return Some(classified);
        };
        if window_changed || body_changed {
            self.pending_checked_for_focus = false;
        }
        let rows = &mut classified.0;
        let pending = rows.iter().any(|row| {
            !row.watermark.ends_with(":unread") && row.is_unacknowledged(&self.confirmed)
        });
        // A cached acknowledgement is valid only for that exact place and watermark.
        // Never infer which conversation is selected from a window identity.
        // Gate pending-driven crawls on instance/window/body/focus transitions so idle
        // unacknowledged background completions do not re-crawl AX on every poll.
        let should_crawl =
            new_instance || window_changed || (pending && !self.pending_checked_for_focus);
        let selected = if should_crawl {
            self.pending_checked_for_focus = true;
            crawl().and_then(|cid| rows.iter_mut().find(|row| {
                matches!(&row.place, NavigationPlace::Antigravity { conversation_id, .. } if conversation_id == &cid)
            }))
        } else {
            self.last_ack.as_ref().and_then(|(place, watermark)| {
                rows.iter_mut()
                    .find(|row| row.place == *place && row.watermark == *watermark)
            })
        };
        self.last_ack = selected.and_then(|row| acknowledge_ag_row(row, transitions));
        if let Some((place, watermark)) = &self.last_ack {
            self.confirmed.insert(place.target_id(), watermark.clone());
            classified.2 = self.last_ack.clone();
            sort_ag_candidates(rows);
        }
        Some(classified)
    }

    fn classify_or_reuse(
        &mut self,
        instance: &AntigravityInstance,
        body_bytes: &[u8],
        seen_running_ids: &mut BTreeSet<String>,
        completed_transition_watermarks: &mut BTreeMap<String, String>,
    ) -> Option<ClassifiedAntigravityTrajectories> {
        let fingerprint = body_fingerprint(body_bytes);
        if self.last_instance.as_ref() == Some(instance)
            && self.last_body_fingerprint == Some(fingerprint)
        {
            if let Some(cached) = self.last_classified.as_ref() {
                return Some(cached.clone());
            }
        }
        let classified = parse_and_classify_antigravity_trajectories(
            body_bytes,
            None,
            seen_running_ids,
            completed_transition_watermarks,
        )?;
        self.last_instance = Some(instance.clone());
        self.last_body_fingerprint = Some(fingerprint);
        self.confirmed = classified
            .0
            .iter()
            .filter(|c| c.is_watermark_acknowledged(&self.confirmed))
            .map(|c| (c.place.target_id(), c.watermark.clone()))
            .collect();
        self.last_classified = Some(classified.clone());
        Some(classified)
    }
}

fn read_antigravity_hub_file(path: &Path) -> Option<ParsedAntigravityHub> {
    use std::hash::{Hash, Hasher};
    use std::io::Read;

    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(mi_macos::regular_file_nofollow_open_flags());
    }
    let file = options.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != current_uid() || (meta.mode() & 0o077) != 0 {
            return None;
        }
    }
    if meta.len() == 0 || meta.len() > ANTIGRAVITY_HUB_MAX_BYTES as u64 {
        return None;
    }
    let mut raw_bytes = Vec::with_capacity(meta.len() as usize);
    file.take((ANTIGRAVITY_HUB_MAX_BYTES + 1) as u64)
        .read_to_end(&mut raw_bytes)
        .ok()?;
    if raw_bytes.is_empty() || raw_bytes.len() > ANTIGRAVITY_HUB_MAX_BYTES {
        return None;
    }
    let raw = String::from_utf8(raw_bytes).ok()?;
    let val = serde_json::from_str::<Value>(&raw).ok()?;
    let port_u64 = val.get("httpPort").and_then(Value::as_u64)?;
    let port = u16::try_from(port_u64).ok().filter(|&p| p != 0)?;
    let csrf = val
        .get("csrfToken")
        .and_then(Value::as_str)
        .and_then(CsrfToken::parse)?;
    let ui_port = match val.get("httpsPort") {
        None | Some(Value::Null) => 0,
        Some(v) => u16::try_from(v.as_u64()?).ok()?,
    };
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hash);
    raw.hash(&mut hash);
    Some(ParsedAntigravityHub {
        port,
        csrf,
        ui_port,
        hub: format!("{:x}", hash.finish()),
    })
}

fn find_freshest_antigravity_hub() -> Option<(u16, CsrfToken, AntigravityInstance)> {
    let home = env::var_os("HOME").map(PathBuf::from)?;
    let daemon_dir = home.join(".gemini/antigravity/daemon");
    let parsed = find_freshest_antigravity_hub_in(&daemon_dir)?;
    let pid = mi_macos::session_navigation::antigravity_process_id()?;
    Some((
        parsed.port,
        parsed.csrf,
        AntigravityInstance {
            hub: parsed.hub,
            pid,
            ui_port: parsed.ui_port,
            http_port: parsed.port,
        },
    ))
}

pub(super) fn find_freshest_antigravity_hub_in(daemon_dir: &Path) -> Option<ParsedAntigravityHub> {
    let verified_dir = mi_macos::verify_existing_private_dir(daemon_dir).ok()?;
    let entries = fs::read_dir(&verified_dir).ok()?;
    let mut hubs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?;
            if !name.starts_with("hub_") || !name.ends_with(".json") {
                return None;
            }
            let entry_meta = fs::symlink_metadata(&path).ok()?;
            if entry_meta.file_type().is_symlink() || !entry_meta.file_type().is_file() {
                return None;
            }
            let modified = entry_meta.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    hubs.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, path) in hubs {
        if let Some(parsed) = read_antigravity_hub_file(&path) {
            return Some(parsed);
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DisconnectEpisode {
    pid: i32,
    since: Instant,
    since_ms: u64,
    episode: u64,
    failures: u32,
}

#[derive(Debug)]
pub(crate) enum AntigravityPollUpdate {
    Replace(Option<NavigationCatalog>),
    KeepExisting,
}

#[derive(Debug, Default)]
pub(crate) struct AntigravityLivenessTracker {
    progress_by_cid: BTreeMap<String, (u64, u64)>,
    disconnect: Option<DisconnectEpisode>,
    next_disconnect_episode: u64,
    log_reader: antigravity_log::AntigravityLogTailReader,
}

impl AntigravityLivenessTracker {
    fn has_live_connection(&self) -> bool {
        self.disconnect.is_none()
    }

    pub(crate) fn new() -> Self {
        Self {
            progress_by_cid: BTreeMap::new(),
            disconnect: None,
            next_disconnect_episode: 0,
            log_reader: antigravity_log::AntigravityLogTailReader::new(),
        }
    }

    pub(super) fn consecutive_failures(&self) -> u32 {
        self.disconnect.map_or(0, |ep| ep.failures)
    }

    pub(crate) fn reconcile_poll_result(
        &mut self,
        poll_result: Option<NavigationCatalog>,
        antigravity_pid: impl FnOnce() -> Option<i32>,
        now_instant: Instant,
        now_ms: u64,
    ) -> AntigravityPollUpdate {
        if let Some(mut catalog) = poll_result {
            self.disconnect = None;
            let log = self.log_reader.read_snapshot(now_ms);
            apply_antigravity_liveness(
                &mut catalog.candidates,
                &log,
                &mut self.progress_by_cid,
                now_ms,
            );
            return AntigravityPollUpdate::Replace(Some(catalog));
        }
        self.reconcile_rpc_failure(antigravity_pid(), now_instant, now_ms)
    }

    fn reconcile_rpc_failure(
        &mut self,
        antigravity_pid: Option<i32>,
        now_instant: Instant,
        now_ms: u64,
    ) -> AntigravityPollUpdate {
        let Some(pid) = antigravity_pid else {
            self.disconnect = None;
            self.progress_by_cid.clear();
            return AntigravityPollUpdate::Replace(None);
        };
        let active = match self.disconnect.as_mut() {
            Some(ep) if ep.pid == pid => {
                ep.failures = ep.failures.saturating_add(1);
                *ep
            }
            _ => {
                self.next_disconnect_episode = self.next_disconnect_episode.wrapping_add(1);
                let ep = DisconnectEpisode {
                    pid,
                    since: now_instant,
                    since_ms: now_ms,
                    episode: self.next_disconnect_episode,
                    failures: 1,
                };
                self.disconnect = Some(ep);
                ep
            }
        };
        let elapsed = now_instant
            .saturating_duration_since(active.since)
            .as_secs();
        if elapsed < 3 {
            return AntigravityPollUpdate::KeepExisting;
        }
        let episode = active.episode;
        let (phase, title, status_detail, watermark) = if elapsed < 12 {
            (
                FourAppSessionKind::NeedsAttention,
                "Antigravity 后台重连中".to_string(),
                "正在重连 Antigravity 后台服务".to_string(),
                format!("disconnect:warn:{pid}:{episode}"),
            )
        } else {
            (
                FourAppSessionKind::Error,
                "Antigravity 后台断连".to_string(),
                "Antigravity 后台守护进程无响应".to_string(),
                format!("disconnect:error:{pid}:{episode}"),
            )
        };
        AntigravityPollUpdate::Replace(Some(NavigationCatalog {
            instance: CatalogInstance::Antigravity(AntigravityInstance {
                hub: "disconnected".to_string(),
                pid,
                ui_port: 0,
                http_port: 0,
            }),
            observed_at: now_instant,
            candidates: vec![FourAppLiveCandidate {
                place: NavigationPlace::app("com.google.antigravity"),
                title,
                phase,
                watermark,
                last_modified_ms: active.since_ms,
                last_user_view_ms: 0,
                updated_at_ms: active.since_ms,
                status_detail: Some(status_detail),
            }],
            project_ids: BTreeMap::new(),
            frontmost_acknowledged: None,
        }))
    }
}

fn format_retry_detail(retry: &antigravity_log::AntigravityLogRetry) -> String {
    let raw = match retry.retry_delay.as_deref().filter(|d| !d.is_empty()) {
        Some(delay) => format!(
            "模型自动重试（第 {} 次）：{} · {delay}",
            retry.attempt, retry.reason
        ),
        None => format!("模型自动重试（第 {} 次）：{}", retry.attempt, retry.reason),
    };
    antigravity_log::truncate_chars(&raw, 140)
}

fn format_stall_detail(stalled_ms: u64) -> String {
    let total_secs = stalled_ms / 1000;
    if total_secs < 60 {
        format!("等待模型响应已 0m{total_secs:02}s（超 60s 无进展）")
    } else {
        format!("等待模型响应已 {}m（超 60s 无进展）", total_secs / 60)
    }
}

fn retry_active_window_ms(retry: &antigravity_log::AntigravityLogRetry) -> u64 {
    retry
        .retry_delay
        .as_deref()
        .and_then(antigravity_log::parse_go_duration_ms)
        .map(|delay_ms| delay_ms.saturating_add(45_000).clamp(90_000, 240_000))
        .unwrap_or(120_000)
}

pub(crate) fn apply_antigravity_liveness(
    candidates: &mut [FourAppLiveCandidate],
    log: &antigravity_log::AntigravityLogSnapshot,
    progress_by_cid: &mut BTreeMap<String, (u64, u64)>,
    now_ms: u64,
) {
    let mut active_working_ids = BTreeSet::new();
    for cand in candidates.iter_mut() {
        let cid = cand.place.target_id();
        if cand.phase == FourAppSessionKind::Working {
            active_working_ids.insert(cid.clone());
            let entry = progress_by_cid.entry(cid).or_insert_with(|| {
                let initial_progress = if cand.last_modified_ms > 0 {
                    cand.last_modified_ms.min(now_ms)
                } else {
                    now_ms
                };
                (cand.last_modified_ms, initial_progress)
            });
            if entry.0 != cand.last_modified_ms {
                entry.0 = cand.last_modified_ms;
                entry.1 = now_ms;
            }
            let last_progress_observed_at_ms = entry.1;
            let stalled_ms = now_ms.saturating_sub(last_progress_observed_at_ms);
            let active_retry = log.latest_retry.as_ref().filter(|retry| {
                now_ms.saturating_sub(retry.ts_ms) <= retry_active_window_ms(retry)
                    && retry.ts_ms.saturating_add(2_000) >= last_progress_observed_at_ms
            });
            if let Some(retry) = active_retry {
                cand.phase = FourAppSessionKind::NeedsAttention;
                cand.status_detail = Some(format_retry_detail(retry));
            } else if stalled_ms >= 60_000 {
                cand.phase = FourAppSessionKind::NeedsAttention;
                cand.status_detail = Some(format_stall_detail(stalled_ms));
            } else {
                cand.status_detail = None;
            }
        } else {
            progress_by_cid.remove(&cid);
            match cand.phase {
                FourAppSessionKind::Error if cand.status_detail.is_none() => {
                    let matched_err = log.latest_api_error.as_ref().filter(|err| {
                        if cand.last_modified_ms == 0 {
                            now_ms.saturating_sub(err.ts_ms) <= 120_000
                        } else {
                            err.ts_ms.abs_diff(cand.last_modified_ms) <= 90_000
                        }
                    });
                    cand.status_detail = Some(match matched_err {
                        Some(err) => antigravity_log::truncate_chars(
                            &format!("API 报错：{}", err.reason),
                            168,
                        ),
                        None => "执行出错，点击查看".to_string(),
                    });
                }
                FourAppSessionKind::BlueDotCompleted if cand.status_detail.is_none() => {
                    cand.status_detail = Some("已完成未读 · 按键直达".to_string());
                }
                _ => {}
            }
        }
    }
    progress_by_cid.retain(|cid, _| active_working_ids.contains(cid));
    sort_ag_candidates(candidates);
}

pub(super) fn poll_antigravity_daemon_candidates_with_liveness_cached(
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
    tracker: &mut AntigravityLivenessTracker,
    cache: &mut AntigravityPollCache,
    check_focus: bool,
) -> AntigravityPollUpdate {
    let poll_result = poll_antigravity_daemon_candidates_with_frontmost_cached(
        seen_running_ids,
        completed_transition_watermarks,
        check_focus,
        Some(cache),
    );
    let now_instant = Instant::now();
    let now_ms = antigravity_log::system_now_ms();
    tracker.reconcile_poll_result(
        poll_result,
        mi_macos::session_navigation::antigravity_process_id,
        now_instant,
        now_ms,
    )
}

#[cfg(test)]
pub(super) fn poll_antigravity_daemon_candidates(
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
) -> Option<NavigationCatalog> {
    poll_antigravity_daemon_candidates_with_frontmost(
        seen_running_ids,
        completed_transition_watermarks,
        true,
    )
}

pub(crate) fn poll_antigravity_daemon_candidates_with_frontmost(
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
    suppress_frontmost: bool,
) -> Option<NavigationCatalog> {
    poll_antigravity_daemon_candidates_with_frontmost_cached(
        seen_running_ids,
        completed_transition_watermarks,
        suppress_frontmost,
        None,
    )
}

fn poll_antigravity_daemon_candidates_with_frontmost_cached(
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
    suppress_frontmost: bool,
    mut cache: Option<&mut AntigravityPollCache>,
) -> Option<NavigationCatalog> {
    use std::io::{Read, Write};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};

    let (port, csrf, instance) = match cache.as_deref_mut() {
        Some(c) => c.freshest_hub()?,
        None => find_freshest_antigravity_hub()?,
    };
    let body = b"{\"metadata\":{}}";
    let request = build_antigravity_trajectories_request(port, &csrf, body.len());
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(2000)).ok()?;
    let _ = stream.set_write_timeout(Some(Duration::from_millis(2000)));
    let _ = stream.set_read_timeout(Some(ANTIGRAVITY_HTTP_READ_TIMEOUT));
    mi_macos::perf::inc_ag_http_requests();
    stream.write_all(request.as_bytes()).ok()?;
    stream.write_all(body).ok()?;
    let mut raw_resp = Vec::with_capacity(65536);
    let deadline = Instant::now() + ANTIGRAVITY_HTTP_DEADLINE;
    loop {
        if Instant::now() >= deadline {
            return None;
        }
        let mut chunk = [0u8; 65536];
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                if raw_resp.len().saturating_add(count) > MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES {
                    return None;
                }
                raw_resp.extend_from_slice(&chunk[..count]);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(_) => return None,
        }
    }
    let body_bytes = decode_antigravity_http_200_body(&raw_resp)?;
    let verified = match cache.as_deref_mut() {
        Some(c) => c.verify_hub_unchanged(&instance),
        None => find_freshest_antigravity_hub().is_some_and(|(_, _, cur)| cur == instance),
    };
    if !verified {
        return None;
    }
    let mut temporary = AntigravityPollCache::default();
    let (candidates, project_ids, frontmost_acknowledged) =
        cache.unwrap_or(&mut temporary).classify_and_confirm(
            &instance,
            body_bytes.as_ref(),
            seen_running_ids,
            completed_transition_watermarks,
            |focus| {
                if suppress_frontmost {
                    focus.window_changed(instance.pid)
                } else {
                    *focus = Default::default();
                    None
                }
            },
            || {
                mi_macos::session_navigation::frontmost_selected_antigravity_conversation_for_ports(
                    instance.pid,
                    instance.ui_ports(),
                )
            },
        )?;
    Some(NavigationCatalog {
        instance: CatalogInstance::Antigravity(instance),
        observed_at: Instant::now(),
        candidates,
        project_ids,
        frontmost_acknowledged,
    })
}

pub fn codex_observations_to_catalog(
    codex_home: std::path::PathBuf,
    observations: &[mi_macos::CodexThreadObservation],
) -> NavigationCatalog {
    codex_observations_to_catalog_with_ack(codex_home, observations, None)
}

pub fn codex_observations_to_catalog_with_ack(
    codex_home: std::path::PathBuf,
    observations: &[mi_macos::CodexThreadObservation],
    frontmost_acknowledged: Option<(NavigationPlace, String)>,
) -> NavigationCatalog {
    let mut candidates = Vec::new();

    for obs in observations {
        let (phase, last_modified_ms, last_user_view_ms) = match &obs.status {
            mi_macos::CodexObservedStatus::NeedsAttention => (
                FourAppSessionKind::NeedsAttention,
                obs.updated_at_ms,
                obs.updated_at_ms,
            ),
            mi_macos::CodexObservedStatus::Working => (
                FourAppSessionKind::Working,
                obs.updated_at_ms,
                obs.updated_at_ms,
            ),
            mi_macos::CodexObservedStatus::Error => (
                FourAppSessionKind::Error,
                obs.updated_at_ms,
                obs.updated_at_ms,
            ),
            mi_macos::CodexObservedStatus::Unread => (
                FourAppSessionKind::BlueDotCompleted,
                obs.updated_at_ms.max(1000),
                0,
            ),
            mi_macos::CodexObservedStatus::Idle => (
                FourAppSessionKind::Idle,
                obs.updated_at_ms,
                obs.updated_at_ms,
            ),
            mi_macos::CodexObservedStatus::Unknown(_) => continue,
        };

        let workspace_path = obs.workspace_path.trim().to_string();
        let title = if obs.display_title.trim().is_empty() {
            obs.thread_id.clone()
        } else {
            obs.display_title.trim().to_string()
        };
        let watermark = if obs.watermark.is_empty() {
            obs.updated_at_ms.to_string()
        } else {
            obs.watermark.clone()
        };

        candidates.push(FourAppLiveCandidate {
            place: NavigationPlace::codex(
                obs.thread_id.clone(),
                obs.host_id.clone(),
                workspace_path,
            ),
            title,
            phase,
            watermark,
            last_modified_ms,
            last_user_view_ms,
            updated_at_ms: obs.updated_at_ms,
            status_detail: None,
        });
    }

    candidates.sort_by(|a, b| {
        a.phase
            .cmp(&b.phase)
            .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
            .then_with(|| a.place.target_id().cmp(&b.place.target_id()))
    });

    NavigationCatalog {
        instance: CatalogInstance::Codex { codex_home },
        observed_at: Instant::now(),
        candidates,
        project_ids: BTreeMap::new(),
        frontmost_acknowledged,
    }
}

pub(crate) fn poll_codex_session_candidates_cached(
    cache: &mut mi_macos::CodexObservationCache,
    codex_is_frontmost: bool,
) -> Option<NavigationCatalog> {
    let codex_home = mi_macos::default_codex_home()?;
    let mut observations = cache.observe(&codex_home, 64).ok()?;
    let has_working = observations
        .iter()
        .any(|obs| obs.status == mi_macos::CodexObservedStatus::Working);
    let has_ackable = codex_is_frontmost
        && observations.iter().any(|obs| {
            matches!(
                obs.status,
                mi_macos::CodexObservedStatus::Unread | mi_macos::CodexObservedStatus::Error
            )
        });
    let frontmost_acknowledged = if has_working || has_ackable {
        mi_macos::observe_codex_live_window_signals()
            .and_then(|signals| mi_macos::apply_codex_window_signals(&mut observations, &signals))
            .map(|(thread_id, host_id, workspace_path, watermark)| {
                (
                    NavigationPlace::codex(thread_id, host_id, workspace_path),
                    watermark,
                )
            })
    } else {
        None
    };
    Some(codex_observations_to_catalog_with_ack(
        codex_home,
        &observations,
        frontmost_acknowledged,
    ))
}

pub(super) fn parse_iso8601_utc_ms(raw: &str) -> u64 {
    let trimmed = raw.trim().strip_suffix('Z').unwrap_or(raw.trim());
    let Some((date_part, time_part)) = trimmed.split_once('T') else {
        return 0;
    };
    let mut date_it = date_part.split('-');
    let (Some(y_s), Some(m_s), Some(d_s)) = (date_it.next(), date_it.next(), date_it.next()) else {
        return 0;
    };
    let (Ok(mut y), Ok(m), Ok(d)) = (y_s.parse::<i64>(), m_s.parse::<i64>(), d_s.parse::<i64>())
    else {
        return 0;
    };
    let (hms_part, frac_part) = time_part.split_once('.').unwrap_or((time_part, ""));
    let mut hms_it = hms_part.split(':');
    let (Some(hh_s), Some(mm_s), Some(ss_s)) = (hms_it.next(), hms_it.next(), hms_it.next()) else {
        return 0;
    };
    let (Ok(hh), Ok(mm), Ok(ss)) = (
        hh_s.parse::<u64>(),
        mm_s.parse::<u64>(),
        ss_s.parse::<u64>(),
    ) else {
        return 0;
    };
    let mut frac_ms = 0u64;
    for (idx, ch) in frac_part.chars().take(3).enumerate() {
        if let Some(digit) = ch.to_digit(10) {
            let weight = match idx {
                0 => 100,
                1 => 10,
                _ => 1,
            };
            frac_ms += u64::from(digit) * weight;
        }
    }
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = (if m > 2 { m - 3 } else { m + 9 }) as u64;
    let doy = (153 * mp + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + (doe as i64) - 719468;
    if days < 0 {
        return 0;
    }
    (days as u64) * 86_400_000 + (hh * 3600 + mm * 60 + ss) * 1000 + frac_ms
}
mod http;
mod trajectories;
pub(super) use http::*;
pub(crate) use trajectories::*;
#[cfg(test)]
mod liveness_tests;
