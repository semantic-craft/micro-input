use super::device_sync::parse_iso8601_utc_ms;
use super::*;

impl WorkbenchStore {
    pub(super) fn effective_resolved_active_profile_id(&self) -> Option<String> {
        let profiles = &self
            .document_store
            .host_store()
            .draft
            .document
            .editable
            .graph
            .profiles;
        if let Some(locked) = self
            .document_store
            .locked_profile_id()
            .filter(|pid| profiles.contains_key(pid))
        {
            return Some(locked);
        }
        if let Some(profile) = self
            .six_layer_running
            .as_ref()
            .and_then(|running| running.effective_profile_id())
            .or_else(|| {
                self.six_layer_view
                    .as_ref()
                    .and_then(|running| running.effective_profile_id.clone())
            })
        {
            return Some(profile);
        }
        self.document_store
            .host_active_profile_id()
            .filter(|pid| profiles.contains_key(pid))
    }

    pub fn effective_unified_inbox(&self) -> bool {
        self.document_store.unified_profile_mode() && self.document_store.unified_inbox_mode()
    }

    pub fn unified_slot_table(&self) -> &FourAppSlotTable {
        &self.session_navigation.unified_slot_table
    }

    pub fn slot_table_for_source(&self, source: LiveSessionSource) -> &FourAppSlotTable {
        match source {
            LiveSessionSource::Antigravity => &self.slot_table,
            LiveSessionSource::Codex => &self.codex_slot_table,
        }
    }

    pub fn slot_table_for_source_mut(
        &mut self,
        source: LiveSessionSource,
    ) -> &mut FourAppSlotTable {
        match source {
            LiveSessionSource::Antigravity => &mut self.slot_table,
            LiveSessionSource::Codex => &mut self.codex_slot_table,
        }
    }

    pub fn active_slot_table(&self) -> &FourAppSlotTable {
        if self.effective_unified_inbox() {
            return &self.session_navigation.unified_slot_table;
        }
        self.slot_table_for_source(self.desired_live_session_source())
    }

    pub fn active_slot_table_mut(&mut self) -> &mut FourAppSlotTable {
        if self.effective_unified_inbox() {
            return &mut self.session_navigation.unified_slot_table;
        }
        let source = self.desired_live_session_source();
        self.slot_table_for_source_mut(source)
    }

    pub fn source_for_profile_id(&self, profile_id: &str) -> LiveSessionSource {
        if profile_id == "codex" {
            return LiveSessionSource::Codex;
        }
        if profile_id == "workbench" {
            return self.desired_live_session_source();
        }
        let host_doc = &self.document_store.host_store().draft.document;
        let draft_doc = &self.document_store.draft.document;
        if let Some(resolved) = self.runtime_action_profile_id(profile_id) {
            if host_doc
                .editable
                .graph
                .profiles
                .get(resolved)
                .is_some_and(|p| {
                    p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME
                        || CanonicalAgent::from_profile_name(&p.name) == Some(CanonicalAgent::Codex)
                })
            {
                return LiveSessionSource::Codex;
            }
        }
        if mi_model::board_layers::native_owner(host_doc, profile_id)
            == Some(NativeLayerOwner::Codex)
            || mi_model::board_layers::native_owner(draft_doc, profile_id)
                == Some(NativeLayerOwner::Codex)
            || draft_doc
                .editable
                .graph
                .profiles
                .get(profile_id)
                .is_some_and(|p| {
                    p.name == mi_model::preset::LOCAL_CODEX_PROFILE_NAME
                        || CanonicalAgent::from_profile_name(&p.name) == Some(CanonicalAgent::Codex)
                })
        {
            LiveSessionSource::Codex
        } else {
            LiveSessionSource::Antigravity
        }
    }

    pub(crate) fn desired_live_session_source(&self) -> LiveSessionSource {
        if let Some(active_id) = self
            .effective_resolved_active_profile_id()
            .or_else(|| self.selected_profile_id.clone())
        {
            return self.source_for_profile_id(&active_id);
        }
        if self.document_store.locked_profile_id().is_none()
            && !self.six_layer_user_pinned
            && self
                .six_layer_running
                .as_ref()
                .is_some_and(|r| r.observed_layer.load(Ordering::Acquire) == 1)
        {
            return LiveSessionSource::Codex;
        }
        LiveSessionSource::Antigravity
    }

    pub(crate) fn sync_live_session_source(&mut self) -> bool {
        let desired = self.desired_live_session_source();
        let (changed, codex_waker) = {
            let (lock, cvar) = &*self.live_session_source;
            let mut guard = lock.lock().unwrap();
            if guard.source == desired {
                (false, None)
            } else {
                guard.source = desired;
                guard.generation = guard.generation.wrapping_add(1);
                cvar.notify_all();
                (true, guard.codex_waker.clone())
            }
        };
        if let Some(waker) = codex_waker {
            let _ = waker.wake();
        }
        if !changed {
            return false;
        }
        self.sync_active_navigation_catalog_mirror();
        self.refresh_navigation_revision();
        self.refresh_four_app_lighting();
        self.commit_runtime_update();
        true
    }

    pub(crate) fn wake_live_session_poller(&self) {
        let codex_waker = {
            let (lock, cvar) = &*self.live_session_source;
            let mut guard = lock.lock().unwrap();
            guard.generation = guard.generation.wrapping_add(1);
            cvar.notify_all();
            guard.codex_waker.clone()
        };
        if let Some(waker) = codex_waker {
            let _ = waker.wake();
        }
    }

    pub(crate) fn wake_codex_poller(&self) {
        let codex_waker = {
            let (lock, cvar) = &*self.live_session_source;
            let mut guard = lock.lock().unwrap();
            guard.codex_generation = guard.codex_generation.wrapping_add(1);
            cvar.notify_all();
            guard.codex_waker.clone()
        };
        if let Some(waker) = codex_waker {
            let _ = waker.wake();
        }
    }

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
                                liveness.disconnect.is_none(),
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
        beats: &session_navigation::LiveHeartbeats,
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

pub(super) fn build_antigravity_trajectories_request(
    port: u16,
    csrf: &CsrfToken,
    body_len: usize,
) -> String {
    let accept_encoding = if system_gzip::is_available() {
        "Accept-Encoding: gzip\r\n"
    } else {
        ""
    };
    format!(
        "POST /exa.language_server_pb.LanguageServerService/GetAllCascadeTrajectories HTTP/1.0\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Content-Type: application/json\r\n\
         {accept_encoding}\
         Connect-Protocol-Version: 1\r\n\
         x-codeium-csrf-token: {}\r\n\
         Connection: close\r\n\
         Content-Length: {body_len}\r\n\r\n",
        csrf.as_str()
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HttpContentEncoding {
    Identity,
    Gzip,
}

fn trim_ascii_ows(mut bytes: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = bytes.split_first() {
        if matches!(first, b' ' | b'\t') {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = bytes.split_last() {
        if matches!(last, b' ' | b'\t') {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn split_antigravity_http_200(raw_resp: &[u8]) -> Option<(&[u8], &[u8])> {
    let sep = b"\r\n\r\n";
    let header_end = raw_resp.windows(sep.len()).position(|w| w == sep)?;
    let headers = &raw_resp[..header_end];
    let status_line = headers
        .windows(2)
        .position(|w| w == b"\r\n")
        .map(|pos| &headers[..pos])
        .unwrap_or(headers);
    let is_ok = status_line == b"HTTP/1.1 200"
        || status_line.starts_with(b"HTTP/1.1 200 ")
        || status_line == b"HTTP/1.0 200"
        || status_line.starts_with(b"HTTP/1.0 200 ");
    if !is_ok {
        return None;
    }
    Some((headers, &raw_resp[header_end + sep.len()..]))
}

fn parse_http_content_encoding(headers: &[u8]) -> Option<HttpContentEncoding> {
    let mut encoding = HttpContentEncoding::Identity;
    let mut saw_gzip = false;
    let mut lines = headers.split(|&b| b == b'\n');
    let _status_line = lines.next()?;
    for raw_line in lines {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        let Some(colon) = line.iter().position(|&b| b == b':') else {
            continue;
        };
        let name = &line[..colon];
        let value = &line[colon + 1..];
        if name.eq_ignore_ascii_case(b"transfer-encoding") {
            let unsupported = value.split(|&b| b == b',').any(|raw_token| {
                let token = trim_ascii_ows(raw_token);
                !token.is_empty() && !token.eq_ignore_ascii_case(b"identity")
            });
            if unsupported {
                return None;
            }
            continue;
        }
        if !name.eq_ignore_ascii_case(b"content-encoding") {
            continue;
        }
        for raw_token in value.split(|&b| b == b',') {
            let token = trim_ascii_ows(raw_token);
            if token.is_empty() || token.eq_ignore_ascii_case(b"identity") {
                continue;
            }
            if token.eq_ignore_ascii_case(b"gzip") || token.eq_ignore_ascii_case(b"x-gzip") {
                if saw_gzip {
                    // Reject duplicate/stacked gzip encodings fail-closed.
                    return None;
                }
                saw_gzip = true;
                encoding = HttpContentEncoding::Gzip;
            } else {
                return None;
            }
        }
    }
    Some(encoding)
}

#[cfg(target_os = "macos")]
mod system_gzip {
    use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
    use std::sync::OnceLock;

    const Z_NO_FLUSH: c_int = 0;
    const Z_OK: c_int = 0;
    const Z_STREAM_END: c_int = 1;
    const Z_BUF_ERROR: c_int = -5;
    /// 15-bit window + 16 enforces an RFC 1952 gzip wrapper (rejects zlib/raw deflate).
    const GZIP_WINDOW_BITS: c_int = 16 + 15;
    /// Verified against macOS system libz major ABI version '1' and `sizeof(ZStream)`.
    const ZLIB_VERSION: &[u8] = b"1.2.12\0";
    const INFLATE_CHUNK_BYTES: usize = 32 * 1024;
    // macOS <dlfcn.h>: RTLD_NOW (0x2) | RTLD_LOCAL (0x4)
    const RTLD_NOW_LOCAL: c_int = 0x2 | 0x4;
    const LIBZ_DYLIB_PATH: &[u8] = b"/usr/lib/libz.1.dylib\0";

    #[repr(C)]
    struct ZStream {
        next_in: *const u8,
        avail_in: c_uint,
        total_in: c_ulong,
        next_out: *mut u8,
        avail_out: c_uint,
        total_out: c_ulong,
        msg: *const c_char,
        state: *mut c_void,
        zalloc: *const c_void,
        zfree: *const c_void,
        opaque: *mut c_void,
        data_type: c_int,
        adler: c_ulong,
        reserved: c_ulong,
    }

    type InflateInit2Fn = unsafe extern "C" fn(*mut ZStream, c_int, *const c_char, c_int) -> c_int;
    type InflateFn = unsafe extern "C" fn(*mut ZStream, c_int) -> c_int;
    type InflateResetFn = unsafe extern "C" fn(*mut ZStream) -> c_int;
    type InflateEndFn = unsafe extern "C" fn(*mut ZStream) -> c_int;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    struct LibzApi {
        inflate_init2: InflateInit2Fn,
        inflate: InflateFn,
        inflate_reset: InflateResetFn,
        inflate_end: InflateEndFn,
    }

    // Load Apple's system libz from the dyld shared cache at runtime so `libmi_ffi.a`
    // links cleanly into SwiftPM targets without requiring extra Package.swift flags
    // or additional Rust crate dependencies.
    fn libz_api() -> Option<&'static LibzApi> {
        static LIBZ: OnceLock<Option<LibzApi>> = OnceLock::new();
        LIBZ.get_or_init(|| unsafe {
            let handle = dlopen(LIBZ_DYLIB_PATH.as_ptr().cast::<c_char>(), RTLD_NOW_LOCAL);
            if handle.is_null() {
                return None;
            }
            let init_sym = dlsym(handle, b"inflateInit2_\0".as_ptr().cast::<c_char>());
            let inflate_sym = dlsym(handle, b"inflate\0".as_ptr().cast::<c_char>());
            let reset_sym = dlsym(handle, b"inflateReset\0".as_ptr().cast::<c_char>());
            let end_sym = dlsym(handle, b"inflateEnd\0".as_ptr().cast::<c_char>());
            if init_sym.is_null()
                || inflate_sym.is_null()
                || reset_sym.is_null()
                || end_sym.is_null()
            {
                let _ = dlclose(handle);
                return None;
            }
            // Keep `handle` loaded for the lifetime of the process so function pointers
            // in `LIBZ` remain valid forever.
            Some(LibzApi {
                inflate_init2: std::mem::transmute::<*mut c_void, InflateInit2Fn>(init_sym),
                inflate: std::mem::transmute::<*mut c_void, InflateFn>(inflate_sym),
                inflate_reset: std::mem::transmute::<*mut c_void, InflateResetFn>(reset_sym),
                inflate_end: std::mem::transmute::<*mut c_void, InflateEndFn>(end_sym),
            })
        })
        .as_ref()
    }

    pub(super) fn is_available() -> bool {
        libz_api().is_some()
    }

    struct InflateGuard {
        api: &'static LibzApi,
        // Heap-allocated so `ZStream` never moves after `inflateInit2_` initializes
        // libz internal state (which may hold back-pointers to the stream address).
        stream: Box<ZStream>,
    }

    impl InflateGuard {
        fn new_gzip() -> Option<Self> {
            let api = libz_api()?;
            // SAFETY: ZStream is a C POD struct; zeroing instructs libz to use default allocators.
            let mut stream: Box<ZStream> = Box::new(unsafe { std::mem::zeroed() });
            let rc = unsafe {
                (api.inflate_init2)(
                    &mut *stream,
                    GZIP_WINDOW_BITS,
                    ZLIB_VERSION.as_ptr().cast::<c_char>(),
                    std::mem::size_of::<ZStream>() as c_int,
                )
            };
            if rc != Z_OK {
                return None;
            }
            Some(Self { api, stream })
        }
    }

    impl Drop for InflateGuard {
        fn drop(&mut self) {
            // SAFETY: InflateGuard is only constructed after inflateInit2_ returns Z_OK,
            // and `self.stream` has remained at a fixed heap address since init.
            unsafe {
                let _ = (self.api.inflate_end)(&mut *self.stream);
            }
        }
    }

    pub(super) fn gunzip_with_limit(input: &[u8], max_bytes: usize) -> Option<Vec<u8>> {
        if input.is_empty() {
            return None;
        }
        let mut guard = InflateGuard::new_gzip()?;
        let initial_cap = input
            .len()
            .saturating_mul(4)
            .clamp(4096, 256 * 1024)
            .min(max_bytes);
        let mut out = Vec::with_capacity(initial_cap);
        let mut chunk = [0u8; INFLATE_CHUNK_BYTES];
        let mut in_offset = 0usize;

        loop {
            if guard.stream.avail_in == 0 && in_offset < input.len() {
                let next_len = (input.len() - in_offset).min(c_uint::MAX as usize);
                guard.stream.next_in = input[in_offset..].as_ptr();
                guard.stream.avail_in = next_len as c_uint;
                in_offset += next_len;
            }
            let remaining_cap = max_bytes.saturating_sub(out.len());
            // When remaining_cap == 0, supply a 1-byte probe so libz can finish reading
            // the gzip CRC32/ISIZE trailer for an exact-size payload while immediately
            // rejecting any payload that emits even 1 byte past max_bytes.
            let avail_out = if remaining_cap == 0 {
                1
            } else {
                remaining_cap.min(chunk.len())
            };
            let prev_avail_in = guard.stream.avail_in;
            guard.stream.next_out = chunk.as_mut_ptr();
            guard.stream.avail_out = avail_out as c_uint;
            // SAFETY: next_in points into immutable `input` for avail_in bytes and next_out
            // points into `chunk` for avail_out bytes.
            let rc = unsafe { (guard.api.inflate)(&mut *guard.stream, Z_NO_FLUSH) };
            let produced = avail_out - (guard.stream.avail_out as usize);
            if produced > remaining_cap {
                return None;
            }
            if produced > 0 {
                let needed = out.len() + produced;
                if out.capacity() < needed {
                    let target_cap = needed.saturating_mul(2).min(max_bytes);
                    out.reserve_exact(target_cap - out.len());
                }
                out.extend_from_slice(&chunk[..produced]);
            }
            match rc {
                Z_OK => {
                    if produced == 0
                        && guard.stream.avail_in == prev_avail_in
                        && in_offset == input.len()
                    {
                        return None;
                    }
                }
                Z_STREAM_END => {
                    if guard.stream.avail_in == 0 && in_offset == input.len() {
                        return Some(out);
                    }
                    // Continue only for valid concatenated RFC 1952 gzip members;
                    // trailing garbage immediately fails with Z_DATA_ERROR.
                    if unsafe { (guard.api.inflate_reset)(&mut *guard.stream) } != Z_OK {
                        return None;
                    }
                }
                Z_BUF_ERROR => {
                    if guard.stream.avail_in == 0 && in_offset < input.len() {
                        continue;
                    }
                    return None;
                }
                _ => return None,
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod system_gzip {
    pub(super) fn is_available() -> bool {
        false
    }

    pub(super) fn gunzip_with_limit(_input: &[u8], _max_bytes: usize) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
pub(super) fn parse_antigravity_http_200_body(raw_resp: &[u8]) -> Option<&[u8]> {
    split_antigravity_http_200(raw_resp).map(|(_, body)| body)
}

pub(super) fn decode_antigravity_http_200_body(
    raw_resp: &[u8],
) -> Option<std::borrow::Cow<'_, [u8]>> {
    decode_antigravity_http_200_body_with_max_bytes(raw_resp, MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES)
}

fn decode_antigravity_http_200_body_with_max_bytes(
    raw_resp: &[u8],
    max_bytes: usize,
) -> Option<std::borrow::Cow<'_, [u8]>> {
    let (headers, body) = split_antigravity_http_200(raw_resp)?;
    match parse_http_content_encoding(headers)? {
        HttpContentEncoding::Identity => {
            if body.len() > max_bytes {
                return None;
            }
            Some(std::borrow::Cow::Borrowed(body))
        }
        HttpContentEncoding::Gzip => {
            system_gzip::gunzip_with_limit(body, max_bytes).map(std::borrow::Cow::Owned)
        }
    }
}

pub(crate) type ClassifiedAntigravityTrajectories = (
    Vec<FourAppLiveCandidate>,
    BTreeMap<String, String>,
    Option<(NavigationPlace, String)>,
);

fn acknowledge_ag_row(
    row: &mut FourAppLiveCandidate,
    transitions: &mut BTreeMap<String, String>,
) -> Option<(NavigationPlace, String)> {
    let NavigationPlace::Antigravity {
        conversation_id, ..
    } = &row.place
    else {
        return None;
    };
    if matches!(
        row.phase,
        FourAppSessionKind::Working | FourAppSessionKind::NeedsAttention
    ) || row.watermark.ends_with(":unread")
    {
        return None;
    }
    transitions.remove(conversation_id);
    row.phase = FourAppSessionKind::Idle;
    row.last_user_view_ms = row.updated_at_ms;
    row.status_detail = None;
    Some((row.place.clone(), row.watermark.clone()))
}

fn sort_ag_candidates(candidates: &mut [FourAppLiveCandidate]) {
    candidates.sort_by(|a, b| {
        a.phase
            .cmp(&b.phase)
            .then_with(|| b.last_modified_ms.cmp(&a.last_modified_ms))
            .then_with(|| a.place.target_id().cmp(&b.place.target_id()))
    });
}

mod typed_trajectories {
    use serde::de::{
        self, DeserializeOwned, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor,
    };
    use serde::{Deserialize, Deserializer};
    use std::collections::{BTreeMap, BTreeSet};
    use std::fmt;
    use std::marker::PhantomData;

    fn drain_seq<'de, A: SeqAccess<'de>>(mut seq: A) -> Result<(), A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(())
    }

    fn drain_map<'de, A: MapAccess<'de>>(mut map: A) -> Result<(), A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(())
    }

    fn de_opt_bool<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<bool>, D::Error> {
        struct OptBoolVisitor;
        impl<'de> Visitor<'de> for OptBoolVisitor {
            type Value = Option<bool>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional bool")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(Some(v))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                drain_seq(seq)?;
                Ok(None)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                drain_map(map)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(OptBoolVisitor)
    }

    fn de_opt_string<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<String>, D::Error> {
        struct OptStrVisitor;
        impl<'de> Visitor<'de> for OptStrVisitor {
            type Value = Option<String>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional string")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Some(v.to_owned()))
            }
            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(Some(v))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                drain_seq(seq)?;
                Ok(None)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                drain_map(map)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(OptStrVisitor)
    }

    fn de_opt_i64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
        struct OptI64Visitor;
        impl<'de> Visitor<'de> for OptI64Visitor {
            type Value = Option<i64>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional i64")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(Some(v))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(i64::try_from(v).ok())
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                drain_seq(seq)?;
                Ok(None)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                drain_map(map)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(OptI64Visitor)
    }

    fn de_is_subagent<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
        struct IsSubagentVisitor;
        impl<'de> Visitor<'de> for IsSubagentVisitor {
            type Value = bool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("bool or string subagent marker")
            }
            fn visit_bool<E: de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(v)
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(v.eq_ignore_ascii_case("true"))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                drain_seq(seq)?;
                Ok(false)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                drain_map(map)?;
                Ok(false)
            }
        }
        deserializer.deserialize_any(IsSubagentVisitor)
    }

    fn de_non_empty_array<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
        struct NonEmptyArrayVisitor;
        impl<'de> Visitor<'de> for NonEmptyArrayVisitor {
            type Value = bool;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional array")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut non_empty = false;
                while seq.next_element::<IgnoredAny>()?.is_some() {
                    non_empty = true;
                }
                Ok(non_empty)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(false)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                drain_map(map)?;
                Ok(false)
            }
        }
        deserializer.deserialize_any(NonEmptyArrayVisitor)
    }

    fn de_present_non_null<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
        Ok(Option::<IgnoredAny>::deserialize(deserializer)?.is_some())
    }

    fn de_opt_object<'de, D: Deserializer<'de>, T: DeserializeOwned>(
        deserializer: D,
    ) -> Result<Option<T>, D::Error> {
        struct OptObjVisitor<T>(PhantomData<T>);
        impl<'de, T: DeserializeOwned> Visitor<'de> for OptObjVisitor<T> {
            type Value = Option<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("optional object")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(de::value::MapAccessDeserializer::new(map)).map(Some)
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(None)
            }
            fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
                d.deserialize_any(self)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
                drain_seq(seq)?;
                Ok(None)
            }
        }
        deserializer.deserialize_any(OptObjVisitor(PhantomData))
    }

    #[derive(Debug, Default)]
    pub(super) enum FieldList<T> {
        #[default]
        Missing,
        Valid(Vec<T>),
        Invalid,
    }

    impl<'de, T: DeserializeOwned> Deserialize<'de> for FieldList<T> {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct ListVisitor<T>(PhantomData<T>);
            impl<'de, T: DeserializeOwned> Visitor<'de> for ListVisitor<T> {
                type Value = FieldList<T>;
                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("array or invalid non-array field")
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                    let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                    while let Some(item) = seq.next_element::<T>()? {
                        out.push(item);
                    }
                    Ok(FieldList::Valid(out))
                }
                fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
                    Ok(FieldList::Invalid)
                }
                fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
                    Ok(FieldList::Invalid)
                }
                fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
                    Ok(FieldList::Invalid)
                }
                fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
                    Ok(FieldList::Invalid)
                }
                fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
                    Ok(FieldList::Invalid)
                }
                fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                    Ok(FieldList::Invalid)
                }
                fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
                    Ok(FieldList::Invalid)
                }
                fn visit_some<D2: Deserializer<'de>>(
                    self,
                    d: D2,
                ) -> Result<Self::Value, D2::Error> {
                    d.deserialize_any(self)
                }
                fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                    drain_map(map)?;
                    Ok(FieldList::Invalid)
                }
            }
            deserializer.deserialize_any(ListVisitor(PhantomData))
        }
    }

    #[derive(Debug, Default)]
    pub(super) struct LenientOptString(pub(super) Option<String>);

    impl<'de> Deserialize<'de> for LenientOptString {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            de_opt_string(deserializer).map(Self)
        }
    }

    #[derive(Debug, Default, Deserialize)]
    struct RawWorkspaceEntry {
        #[serde(
            default,
            rename = "workspaceFolderAbsolutePath",
            deserialize_with = "de_opt_string"
        )]
        workspace_folder_absolute_path: Option<String>,
        #[serde(
            default,
            rename = "workspaceFolderAbsoluteUri",
            deserialize_with = "de_opt_string"
        )]
        workspace_folder_absolute_uri: Option<String>,
    }

    #[derive(Debug, Default)]
    pub(super) struct AgWorkspaceEntry {
        pub(super) workspace_folder_absolute_path: Option<String>,
        pub(super) workspace_folder_absolute_uri: Option<String>,
    }

    impl<'de> Deserialize<'de> for AgWorkspaceEntry {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let raw: Option<RawWorkspaceEntry> = de_opt_object(deserializer)?;
            Ok(match raw {
                Some(entry) => Self {
                    workspace_folder_absolute_path: entry.workspace_folder_absolute_path,
                    workspace_folder_absolute_uri: entry.workspace_folder_absolute_uri,
                },
                None => Self::default(),
            })
        }
    }

    #[derive(Debug, Default, Deserialize)]
    pub(super) struct AgAnnotations {
        #[serde(default, deserialize_with = "de_opt_bool")]
        pub(super) archived: Option<bool>,
        #[serde(
            default,
            rename = "antigravity.isSubagent",
            deserialize_with = "de_is_subagent"
        )]
        pub(super) is_subagent: bool,
        #[serde(default, deserialize_with = "de_opt_string")]
        pub(super) title: Option<String>,
        #[serde(
            default,
            rename = "lastUserViewTime",
            deserialize_with = "de_opt_string"
        )]
        pub(super) last_user_view_time: Option<String>,
        #[serde(default, rename = "markedAsUnread", deserialize_with = "de_opt_bool")]
        pub(super) marked_as_unread: Option<bool>,
    }

    #[derive(Debug, Default, Deserialize)]
    pub(super) struct AgSourceMetadata {
        #[serde(
            default,
            rename = "hideFromConversationList",
            deserialize_with = "de_opt_bool"
        )]
        pub(super) hide_from_conversation_list: Option<bool>,
    }

    #[derive(Debug, Default, Deserialize)]
    pub(super) struct AgTrajectoryMetadata {
        #[serde(
            default,
            rename = "parentConversationId",
            deserialize_with = "de_opt_string"
        )]
        pub(super) parent_conversation_id: Option<String>,
        #[serde(
            default,
            rename = "subagentSpec",
            deserialize_with = "de_present_non_null"
        )]
        pub(super) has_subagent_spec: bool,
        #[serde(default, rename = "isBattleModeFork", deserialize_with = "de_opt_bool")]
        pub(super) is_battle_mode_fork: Option<bool>,
        #[serde(default, rename = "nestingDepth", deserialize_with = "de_opt_i64")]
        pub(super) nesting_depth: Option<i64>,
        #[serde(default, rename = "sourceMetadata", deserialize_with = "de_opt_object")]
        pub(super) source_metadata: Option<AgSourceMetadata>,
        #[serde(default, rename = "trajectoryType", deserialize_with = "de_opt_string")]
        pub(super) trajectory_type: Option<String>,
        #[serde(default, rename = "projectId", deserialize_with = "de_opt_string")]
        pub(super) project_id: Option<String>,
        #[serde(default)]
        pub(super) workspaces: FieldList<AgWorkspaceEntry>,
        #[serde(default, rename = "workspaceUris")]
        pub(super) workspace_uris: FieldList<LenientOptString>,
    }

    #[derive(Debug, Default, Deserialize)]
    pub(super) struct AgTrajectorySummary {
        #[serde(default, deserialize_with = "de_opt_object")]
        pub(super) annotations: Option<AgAnnotations>,
        #[serde(
            default,
            rename = "trajectoryMetadata",
            deserialize_with = "de_opt_object"
        )]
        pub(super) trajectory_metadata: Option<AgTrajectoryMetadata>,
        #[serde(default, deserialize_with = "de_opt_bool")]
        pub(super) killed: Option<bool>,
        #[serde(
            default,
            rename = "waitingSteps",
            deserialize_with = "de_non_empty_array"
        )]
        pub(super) waiting_steps: bool,
        #[serde(default, deserialize_with = "de_opt_string")]
        pub(super) status: Option<String>,
        #[serde(default, rename = "trajectoryType", deserialize_with = "de_opt_string")]
        pub(super) trajectory_type: Option<String>,
        #[serde(default, deserialize_with = "de_opt_string")]
        pub(super) summary: Option<String>,
        #[serde(
            default,
            rename = "lastUserInputTime",
            deserialize_with = "de_opt_string"
        )]
        pub(super) last_user_input_time: Option<String>,
        #[serde(
            default,
            rename = "lastModifiedTime",
            deserialize_with = "de_opt_string"
        )]
        pub(super) last_modified_time: Option<String>,
        #[serde(default, rename = "createdTime", deserialize_with = "de_opt_string")]
        pub(super) created_time: Option<String>,
        #[serde(
            default,
            rename = "latestExecutorTerminationReason",
            deserialize_with = "de_opt_string"
        )]
        pub(super) latest_executor_termination_reason: Option<String>,
        #[serde(
            default,
            rename = "terminationReason",
            deserialize_with = "de_opt_string"
        )]
        pub(super) termination_reason: Option<String>,
        #[serde(
            default,
            rename = "hasRunningSubagents",
            deserialize_with = "de_opt_bool"
        )]
        pub(super) has_running_subagents: Option<bool>,
        #[serde(default, rename = "notFullyIdle", deserialize_with = "de_opt_bool")]
        pub(super) not_fully_idle: Option<bool>,
        #[serde(default, deserialize_with = "de_opt_bool")]
        pub(super) errored: Option<bool>,
        #[serde(default)]
        pub(super) workspaces: FieldList<AgWorkspaceEntry>,
    }

    impl AgTrajectorySummary {
        pub(super) fn workspace_path(&self) -> Option<String> {
            let mut workspaces = BTreeSet::new();
            for source in [
                &self.workspaces,
                self.trajectory_metadata
                    .as_ref()
                    .map_or(&FieldList::Missing, |m| &m.workspaces),
            ] {
                match source {
                    FieldList::Missing => {}
                    FieldList::Invalid => return None,
                    FieldList::Valid(items) => {
                        for entry in items {
                            let mut had_field = false;
                            for raw in [
                                entry.workspace_folder_absolute_path.as_deref(),
                                entry.workspace_folder_absolute_uri.as_deref(),
                            ]
                            .into_iter()
                            .flatten()
                            {
                                had_field = true;
                                workspaces.insert(
                                    super::session_navigation::normalize_workspace_path(raw)?,
                                );
                            }
                            if !had_field {
                                return None;
                            }
                        }
                    }
                }
            }
            if let Some(meta) = &self.trajectory_metadata {
                match &meta.workspace_uris {
                    FieldList::Missing => {}
                    FieldList::Invalid => return None,
                    FieldList::Valid(uris) => {
                        for uri in uris {
                            let raw = uri.0.as_deref()?;
                            workspaces
                                .insert(super::session_navigation::normalize_workspace_path(raw)?);
                        }
                    }
                }
            }
            if workspaces.len() == 1 {
                workspaces.into_iter().next()
            } else {
                None
            }
        }
    }

    struct LenientSummaryObject(Option<AgTrajectorySummary>);

    impl<'de> Deserialize<'de> for LenientSummaryObject {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            de_opt_object(deserializer).map(Self)
        }
    }

    #[derive(Debug, Default)]
    pub(super) struct StreamedTrajectories {
        pub(super) parent_map: BTreeMap<String, String>,
        pub(super) waiting_sources: Vec<String>,
        pub(super) pruned_ids: Vec<String>,
        pub(super) top_level: Vec<(String, AgTrajectorySummary)>,
    }

    struct SummariesMapSeed<'a> {
        seen_running_ids: &'a BTreeSet<String>,
        completed_transition_watermarks: &'a BTreeMap<String, String>,
    }

    impl<'de> DeserializeSeed<'de> for SummariesMapSeed<'_> {
        type Value = Option<StreamedTrajectories>;

        fn deserialize<D: Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            deserializer.deserialize_any(self)
        }
    }

    impl<'de> Visitor<'de> for SummariesMapSeed<'_> {
        type Value = Option<StreamedTrajectories>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("trajectorySummaries map")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = StreamedTrajectories::default();
            while let Some((cid, LenientSummaryObject(entry))) =
                map.next_entry::<String, LenientSummaryObject>()?
            {
                let Some(item) = entry else {
                    continue;
                };
                let archived = item.annotations.as_ref().and_then(|a| a.archived) == Some(true);
                let killed = item.killed.unwrap_or(false);
                let parent_id = item
                    .trajectory_metadata
                    .as_ref()
                    .and_then(|m| m.parent_conversation_id.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if !archived && !killed {
                    if let Some(pid) = parent_id {
                        out.parent_map.insert(cid.clone(), pid.to_owned());
                    }
                    let status_str = item.status.as_deref().unwrap_or("CASCADE_RUN_STATUS_IDLE");
                    if item.waiting_steps
                        || matches!(
                            status_str,
                            "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT"
                                | "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION"
                        )
                    {
                        out.waiting_sources.push(cid.clone());
                    }
                }
                let is_subagent_ann = item.annotations.as_ref().is_some_and(|a| a.is_subagent);
                let hidden_meta = item.trajectory_metadata.as_ref().is_some_and(|m| {
                    parent_id.is_some()
                        || m.has_subagent_spec
                        || m.is_battle_mode_fork == Some(true)
                        || m.nesting_depth.is_some_and(|d| d > 0)
                        || m.source_metadata
                            .as_ref()
                            .and_then(|sm| sm.hide_from_conversation_list)
                            == Some(true)
                });
                let trajectory_type = item
                    .trajectory_type
                    .as_deref()
                    .or_else(|| {
                        item.trajectory_metadata
                            .as_ref()
                            .and_then(|m| m.trajectory_type.as_deref())
                    })
                    .unwrap_or_default();
                let side_or_commit = trajectory_type.ends_with("SIDE_QUESTION")
                    || trajectory_type.ends_with("COMMIT_MESSAGE_GENERATION");
                if archived || is_subagent_ann || hidden_meta || side_or_commit {
                    if self.seen_running_ids.contains(&cid)
                        || self.completed_transition_watermarks.contains_key(&cid)
                    {
                        out.pruned_ids.push(cid);
                    }
                    continue;
                }
                out.top_level.push((cid, item));
            }
            Ok(Some(out))
        }

        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            drain_seq(seq)?;
            Ok(None)
        }
    }

    pub(super) struct ResponseSeed<'a> {
        pub(super) seen_running_ids: &'a BTreeSet<String>,
        pub(super) completed_transition_watermarks: &'a BTreeMap<String, String>,
    }

    impl<'de> DeserializeSeed<'de> for ResponseSeed<'_> {
        type Value = Option<StreamedTrajectories>;

        fn deserialize<D: Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            deserializer.deserialize_any(self)
        }
    }

    impl<'de> Visitor<'de> for ResponseSeed<'_> {
        type Value = Option<StreamedTrajectories>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("Antigravity trajectories response object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut result = None;
            while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                if key == "trajectorySummaries" {
                    result = map.next_value_seed(SummariesMapSeed {
                        seen_running_ids: self.seen_running_ids,
                        completed_transition_watermarks: self.completed_transition_watermarks,
                    })?;
                } else {
                    let _: IgnoredAny = map.next_value()?;
                }
            }
            Ok(result)
        }

        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_some<D2: Deserializer<'de>>(self, d: D2) -> Result<Self::Value, D2::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Self::Value, A::Error> {
            drain_seq(seq)?;
            Ok(None)
        }
    }
}

pub(super) fn parse_and_classify_antigravity_trajectories(
    body_bytes: &[u8],
    active_frontmost_cid: Option<&str>,
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
) -> Option<ClassifiedAntigravityTrajectories> {
    use serde::de::DeserializeSeed;
    let mut de = serde_json::Deserializer::from_slice(body_bytes);
    let streamed = typed_trajectories::ResponseSeed {
        seen_running_ids,
        completed_transition_watermarks,
    }
    .deserialize(&mut de)
    .ok()??;
    de.end().ok()?;
    Some(classify_streamed_antigravity_trajectories(
        streamed,
        active_frontmost_cid,
        seen_running_ids,
        completed_transition_watermarks,
    ))
}

fn classify_streamed_antigravity_trajectories(
    streamed: typed_trajectories::StreamedTrajectories,
    active_frontmost_cid: Option<&str>,
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
) -> ClassifiedAntigravityTrajectories {
    for cid in streamed.pruned_ids {
        seen_running_ids.remove(&cid);
        completed_transition_watermarks.remove(&cid);
    }
    let mut descendant_waiting_cids: BTreeSet<String> = BTreeSet::new();
    for start_cid in &streamed.waiting_sources {
        let mut visited = BTreeSet::new();
        visited.insert(start_cid.as_str());
        let mut current = start_cid.as_str();
        for _ in 0..8 {
            let Some(parent) = streamed.parent_map.get(current) else {
                break;
            };
            if !visited.insert(parent.as_str()) {
                break;
            }
            descendant_waiting_cids.insert(parent.clone());
            current = parent.as_str();
        }
    }

    let mut candidates = Vec::new();
    let mut project_ids = BTreeMap::new();
    let mut frontmost_acknowledged = None;
    for (cid, item) in streamed.top_level {
        let ann = item.annotations.as_ref();
        let meta = item.trajectory_metadata.as_ref();
        let summary_str = item.summary.as_deref().unwrap_or_default().trim();
        let title_str = ann
            .and_then(|a| a.title.as_deref())
            .unwrap_or_default()
            .trim();
        let has_user_input = item
            .last_user_input_time
            .as_deref()
            .is_some_and(|s| !s.is_empty());
        if summary_str.is_empty() && title_str.is_empty() && !has_user_input {
            continue;
        }
        let Some(workspace_path) = item.workspace_path() else {
            continue;
        };
        if let Some(pid_str) = meta
            .and_then(|m| m.project_id.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            project_ids.insert(cid.clone(), pid_str.to_string());
        }
        let title = if !summary_str.is_empty() {
            summary_str.to_string()
        } else if !title_str.is_empty() {
            title_str.to_string()
        } else {
            cid.chars().take(8).collect()
        };

        let status_str = item.status.as_deref().unwrap_or("CASCADE_RUN_STATUS_IDLE");
        let last_mod_str = item
            .last_modified_time
            .as_deref()
            .or(item.created_time.as_deref())
            .unwrap_or_default();
        let view_str = ann
            .and_then(|a| a.last_user_view_time.as_deref())
            .unwrap_or_default();
        let term_str = item
            .latest_executor_termination_reason
            .as_deref()
            .or(item.termination_reason.as_deref())
            .unwrap_or_default();
        let killed = item.killed.unwrap_or(false);
        let waiting_steps = item.waiting_steps;
        let has_running_subagents = item.has_running_subagents.unwrap_or(false);
        let not_fully_idle = item.not_fully_idle.unwrap_or(false);
        let errored = item.errored.unwrap_or(false);
        let marked_unread = ann.and_then(|a| a.marked_as_unread).unwrap_or(false);

        let last_modified_ms = parse_iso8601_utc_ms(last_mod_str);
        let raw_view_ms = parse_iso8601_utc_ms(view_str);
        let descendant_waiting = !killed && descendant_waiting_cids.contains(cid.as_str());
        let has_waiting = waiting_steps || descendant_waiting;
        let mut watermark = if marked_unread {
            format!("{status_str}:{last_mod_str}:{term_str}:unread")
        } else {
            format!("{status_str}:{last_mod_str}:{term_str}")
        };
        if !waiting_steps && descendant_waiting {
            watermark.push_str(":subwait");
        }

        let direct_waiting = waiting_steps
            || matches!(
                status_str,
                "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT"
                    | "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION"
            );
        let (phase, effective_view_ms, status_detail) = if !killed
            && (has_waiting || direct_waiting)
        {
            seen_running_ids.insert(cid.clone());
            let detail = if direct_waiting {
                "等待审批或用户输入"
            } else {
                "子代理等待审批或用户输入"
            };
            (
                FourAppSessionKind::NeedsAttention,
                raw_view_ms,
                Some(detail.to_string()),
            )
        } else if !killed
            && (matches!(
                status_str,
                "CASCADE_RUN_STATUS_RUNNING"
                    | "CASCADE_RUN_STATUS_BUSY"
                    | "CASCADE_RUN_STATUS_CANCELING"
                    | "CASCADE_RUN_STATUS_WAITING_FOR_MODEL"
            ) || has_running_subagents
                || not_fully_idle)
        {
            seen_running_ids.insert(cid.clone());
            (FourAppSessionKind::Working, raw_view_ms, None)
        } else {
            let is_errored = errored
                || matches!(
                    status_str,
                    "CASCADE_RUN_STATUS_ERROR" | "CASCADE_RUN_STATUS_FAILED"
                )
                || term_str == "ERROR"
                || term_str.ends_with("_ERROR");
            if seen_running_ids.remove(&cid) {
                completed_transition_watermarks.insert(cid.clone(), watermark.clone());
            }
            let just_transitioned = completed_transition_watermarks.get(&cid) == Some(&watermark);
            let has_unviewed = marked_unread || last_modified_ms > raw_view_ms.saturating_add(500);
            if has_unviewed || just_transitioned {
                if is_errored {
                    (FourAppSessionKind::Error, raw_view_ms, None)
                } else {
                    let adj_view_ms = if last_modified_ms > raw_view_ms.saturating_add(500) {
                        raw_view_ms
                    } else {
                        last_modified_ms.saturating_sub(1000)
                    };
                    (
                        FourAppSessionKind::BlueDotCompleted,
                        adj_view_ms,
                        Some("已完成未读 · 按键直达".to_string()),
                    )
                }
            } else {
                (FourAppSessionKind::Idle, raw_view_ms, None)
            }
        };

        let mut row = FourAppLiveCandidate {
            place: NavigationPlace::antigravity(cid.clone(), workspace_path),
            title,
            phase,
            watermark,
            last_modified_ms,
            last_user_view_ms: effective_view_ms,
            updated_at_ms: last_modified_ms.max(raw_view_ms),
            status_detail,
        };
        if active_frontmost_cid == Some(cid.as_str()) {
            frontmost_acknowledged = acknowledge_ag_row(&mut row, completed_transition_watermarks);
        }
        candidates.push(row);
    }

    sort_ag_candidates(&mut candidates);
    (candidates, project_ids, frontmost_acknowledged)
}

#[cfg(test)]
pub(crate) fn classify_antigravity_trajectory_summaries(
    summaries: &serde_json::Map<String, Value>,
    active_frontmost_cid: Option<&str>,
    seen_running_ids: &mut BTreeSet<String>,
    completed_transition_watermarks: &mut BTreeMap<String, String>,
) -> ClassifiedAntigravityTrajectories {
    let wrapped = serde_json::json!({ "trajectorySummaries": summaries });
    let bytes = serde_json::to_vec(&wrapped).expect("serialize trajectory summaries");
    parse_and_classify_antigravity_trajectories(
        &bytes,
        active_frontmost_cid,
        seen_running_ids,
        completed_transition_watermarks,
    )
    .expect("parse wrapped trajectory summaries")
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

#[cfg(test)]
mod liveness_tests {
    use super::*;
    use crate::store::antigravity_log::{
        AntigravityLogApiError, AntigravityLogRetry, AntigravityLogSnapshot,
    };

    fn make_ag_candidate(
        cid: &str,
        phase: FourAppSessionKind,
        last_modified_ms: u64,
    ) -> FourAppLiveCandidate {
        FourAppLiveCandidate {
            place: NavigationPlace::antigravity(cid, "/ws/ag"),
            title: format!("Conv {cid}"),
            phase,
            watermark: format!("wm:{cid}:{last_modified_ms}"),
            last_modified_ms,
            last_user_view_ms: 0,
            updated_at_ms: last_modified_ms,
            status_detail: None,
        }
    }

    #[test]
    fn retry_promotes_working_and_clears_on_progress_or_adaptive_window_expiry() {
        let mut progress = BTreeMap::new();
        let now_ms = 1_700_000_100_000u64;
        let retry_log = AntigravityLogSnapshot {
            latest_retry: Some(AntigravityLogRetry {
                attempt: 2,
                reason: "stream reading error: unexpected EOF".to_string(),
                retry_delay: Some("4s".to_string()),
                ts_ms: now_ms - 1_000,
            }),
            latest_api_error: None,
        };

        let mut cands = vec![make_ag_candidate(
            "c1",
            FourAppSessionKind::Working,
            now_ms - 5_000,
        )];
        apply_antigravity_liveness(&mut cands, &retry_log, &mut progress, now_ms);
        assert_eq!(cands[0].phase, FourAppSessionKind::NeedsAttention);
        assert_eq!(
            cands[0].status_detail.as_deref(),
            Some("模型自动重试（第 2 次）：stream reading error: unexpected EOF · 4s")
        );

        let mut cands_progress = vec![make_ag_candidate(
            "c1",
            FourAppSessionKind::Working,
            now_ms + 4_000,
        )];
        apply_antigravity_liveness(
            &mut cands_progress,
            &retry_log,
            &mut progress,
            now_ms + 5_000,
        );
        assert_eq!(cands_progress[0].phase, FourAppSessionKind::Working);
        assert_eq!(cands_progress[0].status_detail, None);

        let mut progress_expiry = BTreeMap::new();
        let mut cands_expired = vec![make_ag_candidate(
            "c2",
            FourAppSessionKind::Working,
            now_ms + 50_000,
        )];
        apply_antigravity_liveness(
            &mut cands_expired,
            &retry_log,
            &mut progress_expiry,
            now_ms + 95_000,
        );
        assert_eq!(cands_expired[0].phase, FourAppSessionKind::Working);
        assert_eq!(cands_expired[0].status_detail, None);
    }

    #[test]
    fn stall_detail_changes_only_at_minute_boundaries_after_sixty_seconds() {
        for (ms, expected) in [
            (5_999, "0m05s"),
            (59_999, "0m59s"),
            (60_000, "1m"),
            (75_000, "1m"),
            (119_999, "1m"),
            (120_000, "2m"),
        ] {
            assert_eq!(
                format_stall_detail(ms),
                format!("等待模型响应已 {expected}（超 60s 无进展）")
            );
        }
    }

    #[test]
    fn stall_seeds_from_last_modified_and_reorders_ahead_of_healthy_working() {
        let mut progress = BTreeMap::new();
        let log = AntigravityLogSnapshot::default();
        let t0 = 1_700_000_100_000u64;

        let mut immediate = vec![make_ag_candidate(
            "pre-stalled",
            FourAppSessionKind::Working,
            t0 - 75_000,
        )];
        apply_antigravity_liveness(&mut immediate, &log, &mut progress, t0);
        assert_eq!(immediate[0].phase, FourAppSessionKind::NeedsAttention);
        assert_eq!(
            immediate[0].status_detail.as_deref(),
            Some("等待模型响应已 1m（超 60s 无进展）")
        );

        let mut progress2 = BTreeMap::new();
        let mut tick1 = vec![
            make_ag_candidate("healthy", FourAppSessionKind::Working, t0 - 2_000),
            make_ag_candidate("stalled", FourAppSessionKind::Working, t0 - 5_000),
        ];
        apply_antigravity_liveness(&mut tick1, &log, &mut progress2, t0);
        assert_eq!(tick1[0].phase, FourAppSessionKind::Working);
        assert_eq!(tick1[0].status_detail, None);
        assert_eq!(tick1[1].phase, FourAppSessionKind::Working);
        assert_eq!(tick1[1].status_detail, None);

        let mut tick2 = vec![
            make_ag_candidate("healthy", FourAppSessionKind::Working, t0 + 60_000),
            make_ag_candidate("stalled", FourAppSessionKind::Working, t0 - 5_000),
        ];
        apply_antigravity_liveness(&mut tick2, &log, &mut progress2, t0 + 60_000);
        assert_eq!(
            tick2[0].place,
            NavigationPlace::antigravity("stalled", "/ws/ag")
        );
        assert_eq!(tick2[0].phase, FourAppSessionKind::NeedsAttention);
        assert_eq!(
            tick2[0].status_detail.as_deref(),
            Some("等待模型响应已 1m（超 60s 无进展）")
        );
        assert_eq!(
            tick2[1].place,
            NavigationPlace::antigravity("healthy", "/ws/ag")
        );
        assert_eq!(tick2[1].phase, FourAppSessionKind::Working);
        assert_eq!(tick2[1].status_detail, None);
    }

    #[test]
    fn api_error_enriches_matching_error_candidate_and_falls_back_when_stale() {
        let mut progress = BTreeMap::new();
        let err_ts = 1_700_000_100_000u64;
        let log = AntigravityLogSnapshot {
            latest_retry: None,
            latest_api_error: Some(AntigravityLogApiError {
                reason: "RESOURCE_EXHAUSTED (code 429): Individual quota reached. Resets in 13m8s"
                    .to_string(),
                ts_ms: err_ts,
            }),
        };

        let mut cands = vec![
            make_ag_candidate("matched", FourAppSessionKind::Error, err_ts - 15_000),
            make_ag_candidate("stale", FourAppSessionKind::Error, err_ts - 200_000),
            make_ag_candidate("done", FourAppSessionKind::BlueDotCompleted, err_ts - 5_000),
        ];
        apply_antigravity_liveness(&mut cands, &log, &mut progress, err_ts + 2_000);
        let by_id: BTreeMap<String, &FourAppLiveCandidate> =
            cands.iter().map(|c| (c.place.target_id(), c)).collect();
        assert_eq!(
            by_id[&NavigationPlace::antigravity("matched", "/ws/ag").target_id()]
                .status_detail
                .as_deref(),
            Some("API 报错：RESOURCE_EXHAUSTED (code 429): Individual quota reached. Resets in 13m8s")
        );
        assert_eq!(
            by_id[&NavigationPlace::antigravity("stale", "/ws/ag").target_id()]
                .status_detail
                .as_deref(),
            Some("执行出错，点击查看")
        );
        assert_eq!(
            by_id[&NavigationPlace::antigravity("done", "/ws/ag").target_id()]
                .status_detail
                .as_deref(),
            Some("已完成未读 · 按键直达")
        );
    }

    #[test]
    fn liveness_tracker_keeps_existing_during_grace_resets_on_pid_restart_and_bumps_episodes() {
        let mut tracker = AntigravityLivenessTracker::new();
        let t0 = Instant::now();
        let now_ms = 1_700_000_000_000u64;

        assert!(matches!(
            tracker.reconcile_poll_result(None, || Some(4242), t0, now_ms),
            AntigravityPollUpdate::KeepExisting
        ));
        assert!(matches!(
            tracker.reconcile_poll_result(
                None,
                || Some(4242),
                t0 + Duration::from_secs(2),
                now_ms + 2_000
            ),
            AntigravityPollUpdate::KeepExisting
        ));

        let AntigravityPollUpdate::Replace(Some(warn_cat)) = tracker.reconcile_poll_result(
            None,
            || Some(4242),
            t0 + Duration::from_secs(5),
            now_ms + 5_000,
        ) else {
            panic!("expected warn synthetic catalog");
        };
        assert_eq!(warn_cat.candidates.len(), 1);
        assert_eq!(
            warn_cat.candidates[0].place,
            NavigationPlace::app("com.google.antigravity")
        );
        assert_eq!(
            warn_cat.candidates[0].phase,
            FourAppSessionKind::NeedsAttention
        );
        assert_eq!(warn_cat.candidates[0].title, "Antigravity 后台重连中");
        assert_eq!(warn_cat.candidates[0].watermark, "disconnect:warn:4242:1");
        assert_eq!(
            warn_cat.candidates[0].status_detail.as_deref(),
            Some("正在重连 Antigravity 后台服务")
        );
        assert_eq!(warn_cat.candidates[0].last_modified_ms, now_ms);
        assert_eq!(warn_cat.candidates[0].updated_at_ms, now_ms);

        let AntigravityPollUpdate::Replace(Some(err_cat_1)) = tracker.reconcile_poll_result(
            None,
            || Some(4242),
            t0 + Duration::from_secs(14),
            now_ms + 14_000,
        ) else {
            panic!("expected error synthetic catalog");
        };
        assert_eq!(err_cat_1.candidates[0].phase, FourAppSessionKind::Error);
        assert_eq!(err_cat_1.candidates[0].title, "Antigravity 后台断连");
        assert_eq!(err_cat_1.candidates[0].watermark, "disconnect:error:4242:1");
        assert_eq!(
            err_cat_1.candidates[0].status_detail.as_deref(),
            Some("Antigravity 后台守护进程无响应")
        );
        assert_eq!(err_cat_1.candidates[0].last_modified_ms, now_ms);
        assert_eq!(err_cat_1.candidates[0].updated_at_ms, now_ms);

        let healthy_cat = NavigationCatalog {
            instance: CatalogInstance::Antigravity(AntigravityInstance {
                hub: "hub-ok".into(),
                pid: 4242,
                ui_port: 8443,
                http_port: 8080,
            }),
            observed_at: t0 + Duration::from_secs(20),
            candidates: Vec::new(),
            project_ids: BTreeMap::new(),
            frontmost_acknowledged: None,
        };
        assert!(matches!(
            tracker.reconcile_poll_result(
                Some(healthy_cat),
                || Some(4242),
                t0 + Duration::from_secs(20),
                now_ms + 20_000,
            ),
            AntigravityPollUpdate::Replace(Some(_))
        ));

        assert!(matches!(
            tracker.reconcile_poll_result(
                None,
                || Some(4242),
                t0 + Duration::from_secs(30),
                now_ms + 30_000,
            ),
            AntigravityPollUpdate::KeepExisting
        ));
        let AntigravityPollUpdate::Replace(Some(err_cat_2)) = tracker.reconcile_poll_result(
            None,
            || Some(4242),
            t0 + Duration::from_secs(45),
            now_ms + 45_000,
        ) else {
            panic!("expected second disconnect error catalog");
        };
        assert_eq!(err_cat_2.candidates[0].watermark, "disconnect:error:4242:2");
        assert_ne!(
            err_cat_2.candidates[0].watermark,
            err_cat_1.candidates[0].watermark
        );

        assert!(matches!(
            tracker.reconcile_poll_result(
                None,
                || Some(9999),
                t0 + Duration::from_secs(46),
                now_ms + 46_000,
            ),
            AntigravityPollUpdate::KeepExisting
        ));
        let AntigravityPollUpdate::Replace(Some(restarted_warn)) = tracker.reconcile_poll_result(
            None,
            || Some(9999),
            t0 + Duration::from_secs(50),
            now_ms + 50_000,
        ) else {
            panic!("expected restarted pid warn catalog");
        };
        assert_eq!(
            restarted_warn.candidates[0].phase,
            FourAppSessionKind::NeedsAttention
        );
        assert_eq!(
            restarted_warn.candidates[0].watermark,
            "disconnect:warn:9999:3"
        );

        assert!(matches!(
            tracker.reconcile_poll_result(
                None,
                || None,
                t0 + Duration::from_secs(55),
                now_ms + 55_000,
            ),
            AntigravityPollUpdate::Replace(None)
        ));
    }

    #[test]
    fn activating_disconnect_slot_acknowledges_episode_and_second_episode_relights_red() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let place = NavigationPlace::app("com.google.antigravity");

        let make_disconnect_cat = |episode: u64| NavigationCatalog {
            instance: CatalogInstance::Antigravity(AntigravityInstance {
                hub: "disconnected".into(),
                pid: 4242,
                ui_port: 0,
                http_port: 0,
            }),
            observed_at: Instant::now(),
            candidates: vec![FourAppLiveCandidate {
                place: place.clone(),
                title: "Antigravity 后台断连".into(),
                phase: FourAppSessionKind::Error,
                watermark: format!("disconnect:error:4242:{episode}"),
                last_modified_ms: 10_000 + episode,
                last_user_view_ms: 0,
                updated_at_ms: 10_000 + episode,
                status_detail: Some("Antigravity 后台守护进程无响应已 14s".into()),
            }],
            project_ids: BTreeMap::new(),
            frontmost_acknowledged: None,
        };

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(make_disconnect_cat(1)),
        );
        assert_eq!(
            store.projection().session_strip.slots[0].kind,
            FourAppSessionKind::Error
        );
        assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");

        store.session_navigation.test_worker = Some(Box::new(|selected, reply| {
            let _ = reply.send(Ok(selected));
        }));
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        store.poll_session_navigation();
        assert_eq!(
            store
                .lighting_arbiter
                .acknowledged_watermarks
                .get(&place.target_id())
                .map(String::as_str),
            Some("disconnect:error:4242:1")
        );
        assert_eq!(
            store.projection().session_strip.slots[0].kind,
            FourAppSessionKind::Idle
        );
        assert_eq!(
            store.projection().session_strip.slots[0].status_detail,
            None
        );
        assert_eq!(store.projection().canvas.underglow_hex, "#000000");

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(make_disconnect_cat(2)),
        );
        assert_eq!(
            store.projection().session_strip.slots[0].kind,
            FourAppSessionKind::Error
        );
        assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");
    }

    #[test]
    fn status_detail_updates_projection_without_churning_slot_revision_or_hardware_led_and_localizes_en(
    ) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let place = NavigationPlace::antigravity("conv-detail", "/ws/ag");

        let make_cat = |title: &str, phase, detail: Option<&str>| NavigationCatalog {
            instance: CatalogInstance::Antigravity(AntigravityInstance {
                hub: "hub-1".into(),
                pid: 100,
                ui_port: 8443,
                http_port: 8080,
            }),
            observed_at: Instant::now(),
            candidates: vec![FourAppLiveCandidate {
                place: place.clone(),
                title: title.into(),
                phase,
                watermark: "wm-err-1".into(),
                last_modified_ms: 10_000,
                last_user_view_ms: 0,
                updated_at_ms: 10_000,
                status_detail: detail.map(str::to_string),
            }],
            project_ids: BTreeMap::new(),
            frontmost_acknowledged: None,
        };

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(make_cat(
                "Retry Conv",
                FourAppSessionKind::NeedsAttention,
                Some("等待模型响应已 1m01s（超 60s 无进展）"),
            )),
        );
        let gen1 = store.projection_generation();
        let rev1 = store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .antigravity_revision;
        let digest1 = store.lighting_arbiter.last_hardware_sync_json.clone();
        assert_eq!(
            store.projection().session_strip.slots[0]
                .status_detail
                .as_deref(),
            Some("等待模型响应已 1m01s（超 60s 无进展）")
        );

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(make_cat(
                "Retry Conv",
                FourAppSessionKind::NeedsAttention,
                Some("等待模型响应已 1m05s（超 60s 无进展）"),
            )),
        );
        let gen2 = store.projection_generation();
        let rev2 = store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .antigravity_revision;
        let digest2 = store.lighting_arbiter.last_hardware_sync_json.clone();
        assert!(gen2 > gen1);
        assert_eq!(rev2, rev1);
        assert_eq!(digest2, digest1);

        store
            .dispatch_header_action(HeaderAction::SetUiLanguage {
                language: mi_model::UiLanguagePreference::En,
            })
            .unwrap();
        assert_eq!(
            store.projection().session_strip.slots[0]
                .status_detail
                .as_deref(),
            Some("Waiting for model response for 1m05s (>60s stalled)")
        );

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(make_cat(
                "Antigravity 后台重连中",
                FourAppSessionKind::NeedsAttention,
                Some("正在重连 Antigravity 后台服务（5s）"),
            )),
        );
        assert_eq!(
            store.projection().session_strip.slots[0].title,
            "Reconnecting Antigravity Daemon"
        );
        assert_eq!(
            store.projection().session_strip.slots[0]
                .status_detail
                .as_deref(),
            Some("Reconnecting Antigravity daemon (5s)")
        );

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(make_cat(
                "Antigravity 后台断连",
                FourAppSessionKind::Error,
                Some("API 报错：RESOURCE_EXHAUSTED (code 429)"),
            )),
        );
        assert_eq!(
            store.projection().session_strip.slots[0].title,
            "Antigravity Daemon Disconnected"
        );
        assert_eq!(
            store.projection().session_strip.slots[0]
                .status_detail
                .as_deref(),
            Some("API error: RESOURCE_EXHAUSTED (code 429)")
        );

        assert_eq!(
            crate::i18n::localize_session_status_detail(
                "模型自动重试（第 2 次）：unexpected EOF · 4s",
                mi_model::ResolvedLocale::En,
            ),
            "Model retrying (attempt 2): unexpected EOF · 4s"
        );
        assert_eq!(
            crate::i18n::localize_session_status_detail(
                "Antigravity 后台守护进程无响应已 14s",
                mi_model::ResolvedLocale::En,
            ),
            "Antigravity daemon unresponsive for 14s"
        );
        assert_eq!(
            crate::i18n::localize_session_status_detail(
                "子代理等待审批或用户输入",
                mi_model::ResolvedLocale::En,
            ),
            "Subagent waiting for approval or user input"
        );

        store.lighting_arbiter.acknowledge_slot(&place, "wm-err-1");
        let acks_after = store.lighting_arbiter.acknowledged_watermarks.clone();
        store.slot_table.refresh_with_watermarks(&acks_after);
        store.refresh_four_app_lighting();
        store.commit_runtime_update();
        assert_eq!(
            store.projection().session_strip.slots[0].kind,
            FourAppSessionKind::Idle
        );
        assert_eq!(
            store.projection().session_strip.slots[0].status_detail,
            None
        );
    }

    #[test]
    fn classify_sets_direct_waiting_and_descendant_waiting_status_details() {
        let summaries = serde_json::json!({
            "main-direct": {
                "summary": "Direct Wait",
                "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
                "lastModifiedTime": "2026-11-21T14:00:00Z",
                "workspaces": [{ "workspaceFolderAbsoluteUri": "file:///ws/a" }]
            },
            "main-parent": {
                "summary": "Parent With Subagent",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "lastModifiedTime": "2026-11-21T14:00:00Z",
                "workspaces": [{ "workspaceFolderAbsoluteUri": "file:///ws/a" }]
            },
            "child-sub": {
                "summary": "Subagent",
                "status": "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT",
                "trajectoryMetadata": { "parentConversationId": "main-parent" },
                "workspaces": [{ "workspaceFolderAbsoluteUri": "file:///ws/a" }]
            }
        });
        let mut seen = BTreeSet::new();
        let mut wms = BTreeMap::new();
        let (cands, _, _) = classify_antigravity_trajectory_summaries(
            summaries.as_object().unwrap(),
            None,
            &mut seen,
            &mut wms,
        );
        let by_title: BTreeMap<&str, &FourAppLiveCandidate> =
            cands.iter().map(|c| (c.title.as_str(), c)).collect();
        assert_eq!(
            by_title["Direct Wait"].status_detail.as_deref(),
            Some("等待审批或用户输入")
        );
        assert_eq!(
            by_title["Parent With Subagent"].status_detail.as_deref(),
            Some("子代理等待审批或用户输入")
        );
    }

    #[test]
    fn keepalive_counter_only_counts_antigravity_republishes() {
        let tx = RuntimeInbox::default();
        let beats = session_navigation::LiveHeartbeats::new(Instant::now());
        let count = || mi_macos::perf::snapshot_counters().ag_keepalive_emits;
        for (source, expected) in [
            (LiveSessionSource::Codex, 0),
            (LiveSessionSource::Antigravity, 1),
        ] {
            let mut emitter = LiveCatalogEmitter::default();
            let before = count();
            for epoch in [0, 0, 1] {
                emitter
                    .publish(&tx, &beats, source, epoch, None, true)
                    .unwrap();
            }
            assert_eq!(count() - before, expected, "{source:?}");
        }
    }

    #[test]
    fn live_catalog_emitter_skips_unchanged_polls_beyond_ttl() {
        let t0 = Instant::now();
        let make_cat = |phase: FourAppSessionKind| NavigationCatalog {
            instance: CatalogInstance::Antigravity(AntigravityInstance {
                hub: "hub-1".into(),
                pid: 42,
                ui_port: 8443,
                http_port: 8080,
            }),
            observed_at: t0,
            candidates: vec![make_ag_candidate("c1", phase, 10_000)],
            project_ids: BTreeMap::new(),
            frontmost_acknowledged: None,
        };

        let mut emitter = LiveCatalogEmitter::default();
        assert_eq!(emitter.observe(None, 0), CatalogEmission::Changed);
        assert_eq!(emitter.observe(None, 0), CatalogEmission::Skip);
        let mut idle_cat = make_cat(FourAppSessionKind::Idle);
        assert_eq!(
            emitter.observe(Some(&idle_cat), 0),
            CatalogEmission::Changed
        );
        idle_cat.observed_at += Duration::from_secs(14);
        assert_eq!(emitter.observe(Some(&idle_cat), 0), CatalogEmission::Skip);
        let working_cat = make_cat(FourAppSessionKind::Working);
        assert_eq!(
            emitter.observe(Some(&working_cat), 0),
            CatalogEmission::Changed
        );

        assert_eq!(emitter.observe(None, 1), CatalogEmission::Changed);
        assert_eq!(emitter.observe(None, 2), CatalogEmission::Republish);
        assert_eq!(emitter.observe(None, 2), CatalogEmission::Skip);
        let unread_cat = make_cat(FourAppSessionKind::BlueDotCompleted);
        assert!(
            !catalog_has_active_candidates(Some(&unread_cat), false),
            "background unread catalog must back off to idle polling interval"
        );
        assert!(
            catalog_has_active_candidates(Some(&unread_cat), true),
            "frontmost unread catalog must stay on fast polling interval for quick ack"
        );
        assert!(
            catalog_has_active_candidates(Some(&working_cat), false),
            "working catalog must stay on fast polling interval even in background"
        );

        assert_eq!(
            live_poller_wait_interval(false, false),
            LIVE_POLLER_IDLE_INTERVAL
        );
        assert_eq!(
            live_poller_wait_interval(true, false),
            LIVE_POLLER_ACTIVE_INTERVAL
        );
        assert_eq!(
            live_poller_wait_interval(false, true),
            LIVE_POLLER_ACTIVE_INTERVAL
        );
    }

    #[test]
    fn antigravity_cadence_backs_off_only_after_a_stable_poll() {
        let now = Instant::now();
        let mut emitter = LiveCatalogEmitter::default();
        let mut catalog = NavigationCatalog {
            instance: CatalogInstance::Antigravity(test_instance()),
            observed_at: now,
            candidates: vec![make_ag_candidate(
                "c1",
                FourAppSessionKind::BlueDotCompleted,
                10000,
            )],
            project_ids: BTreeMap::new(),
            frontmost_acknowledged: None,
        };
        let mut tick = |cat: &NavigationCatalog| {
            let emission = emitter.observe(Some(cat), 0);
            live_poller_wait_interval(emission.ag_needs_fast_poll(Some(cat)), false)
        };
        for phase in [
            FourAppSessionKind::BlueDotCompleted,
            FourAppSessionKind::Error,
        ] {
            catalog.candidates[0].phase = phase;
            assert_eq!(tick(&catalog), Duration::from_millis(1500));
            catalog.observed_at += Duration::from_secs(1);
            assert_eq!(tick(&catalog), Duration::from_secs(4));
            catalog.observed_at += Duration::from_secs(4);
            assert_eq!(tick(&catalog), Duration::from_secs(4));
        }
        catalog
            .candidates
            .push(make_ag_candidate("c2", FourAppSessionKind::Working, 20000));
        assert_eq!(tick(&catalog), Duration::from_millis(1500));
        assert_eq!(tick(&catalog), Duration::from_millis(1500));
    }

    fn test_instance() -> AntigravityInstance {
        AntigravityInstance {
            hub: "hub-1".into(),
            pid: 99,
            ui_port: 8443,
            http_port: 8080,
        }
    }

    #[test]
    fn frontmost_checks_follow_window_changes_and_unconfirmed_watermarks() {
        let mut cache = AntigravityPollCache::default();
        let mut seen = BTreeSet::new();
        let mut transitions = BTreeMap::new();
        let mut poll = |instance: &AntigravityInstance,
                        status: &str,
                        manual: bool,
                        focus,
                        selected: Option<&str>| {
            let body = serde_json::to_vec(&serde_json::json!({"trajectorySummaries":{"c1":{
                "summary":"Conv", "status":status, "lastModifiedTime":"2026-11-21T14:00:00Z",
                "annotations":{"markedAsUnread":manual},
                "workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]
            }}}))
            .unwrap();
            let mut crawled = false;
            let result = cache
                .classify_and_confirm(
                    instance,
                    &body,
                    &mut seen,
                    &mut transitions,
                    |_| focus,
                    || {
                        crawled = true;
                        selected.map(str::to_owned)
                    },
                )
                .unwrap();
            (crawled, result.0[0].phase, result.2.is_some())
        };
        let mut instance = test_instance();
        let running = "CASCADE_RUN_STATUS_RUNNING";
        let idle = "CASCADE_RUN_STATUS_IDLE";
        let error = "CASCADE_RUN_STATUS_ERROR";
        assert!(poll(&instance, running, false, Some(true), None).0);
        assert!(!poll(&instance, running, false, Some(false), None).0);
        assert!(poll(&instance, running, false, Some(true), None).0);
        instance.ui_port += 1;
        assert!(poll(&instance, running, false, Some(false), None).0);
        assert_eq!(
            poll(&instance, idle, false, Some(false), None),
            (true, FourAppSessionKind::BlueDotCompleted, false)
        );
        // Unchanged window + unchanged body with unacknowledged background BlueDotCompleted
        // must not re-crawl AX on repeat polls.
        assert_eq!(
            poll(&instance, idle, false, Some(false), Some("c1")),
            (false, FourAppSessionKind::BlueDotCompleted, false)
        );
        // Window change immediately triggers re-crawl and acknowledges the selected session.
        assert_eq!(
            poll(&instance, idle, false, Some(true), Some("c1")),
            (true, FourAppSessionKind::Idle, true)
        );
        assert!(!poll(&instance, idle, false, Some(false), None).0);
        assert_eq!(
            poll(&instance, error, false, None, None),
            (false, FourAppSessionKind::Error, false)
        );
        assert_eq!(
            poll(&instance, error, false, Some(false), Some("c1")),
            (true, FourAppSessionKind::Idle, true)
        );
        assert_eq!(
            poll(&instance, idle, true, Some(false), Some("c1")),
            (false, FourAppSessionKind::BlueDotCompleted, false)
        );
        assert_eq!(
            poll(&instance, idle, true, Some(true), Some("c1")),
            (true, FourAppSessionKind::BlueDotCompleted, false)
        );
    }

    #[test]
    fn pending_blue_dot_crawls_at_most_once_until_window_body_or_focus_changes() {
        let mut cache = AntigravityPollCache::default();
        let mut seen = BTreeSet::new();
        let mut transitions = BTreeMap::new();
        let instance = test_instance();

        let make_body = |c2_mod: &str, include_c3: bool| {
            let mut map = serde_json::Map::new();
            map.insert(
                "c1".into(),
                serde_json::json!({
                    "summary": "Viewed Conv",
                    "status": "CASCADE_RUN_STATUS_IDLE",
                    "lastModifiedTime": "2026-11-21T14:00:00Z",
                    "annotations": {"lastUserViewTime": "2026-11-21T14:05:00Z"},
                    "workspaces": [{"workspaceFolderAbsoluteUri": "file:///ws/a"}]
                }),
            );
            map.insert(
                "c2".into(),
                serde_json::json!({
                    "summary": "Background Done",
                    "status": "CASCADE_RUN_STATUS_IDLE",
                    "lastModifiedTime": c2_mod,
                    "annotations": {"lastUserViewTime": "2026-11-21T13:00:00Z"},
                    "workspaces": [{"workspaceFolderAbsoluteUri": "file:///ws/a"}]
                }),
            );
            if include_c3 {
                map.insert(
                    "c3".into(),
                    serde_json::json!({
                        "summary": "Second Background Done",
                        "status": "CASCADE_RUN_STATUS_IDLE",
                        "lastModifiedTime": "2026-11-21T14:20:00Z",
                        "annotations": {"lastUserViewTime": "2026-11-21T13:00:00Z"},
                        "workspaces": [{"workspaceFolderAbsoluteUri": "file:///ws/a"}]
                    }),
                );
            }
            serde_json::to_vec(&serde_json::json!({"trajectorySummaries": map})).unwrap()
        };

        let body_v1 = make_body("2026-11-21T14:10:00Z", false);
        let mut crawl_count = 0usize;
        for i in 0..10 {
            let focus = if i == 0 { Some(true) } else { Some(false) };
            let classified = cache
                .classify_and_confirm(
                    &instance,
                    &body_v1,
                    &mut seen,
                    &mut transitions,
                    |_| focus,
                    || {
                        crawl_count += 1;
                        Some("c1".to_string())
                    },
                )
                .unwrap();
            let c2 = classified
                .0
                .iter()
                .find(|c| c.title == "Background Done")
                .unwrap();
            assert_eq!(c2.phase, FourAppSessionKind::BlueDotCompleted);
        }
        assert_eq!(
            crawl_count, 1,
            "10 identical polls with unacknowledged background BlueDotCompleted must crawl at most once"
        );

        // Window change immediately re-crawls and acknowledges c2 when opened.
        let opened_c2 = cache
            .classify_and_confirm(
                &instance,
                &body_v1,
                &mut seen,
                &mut transitions,
                |_| Some(true),
                || {
                    crawl_count += 1;
                    Some("c2".to_string())
                },
            )
            .unwrap();
        assert_eq!(crawl_count, 2);
        let c2 = opened_c2
            .0
            .iter()
            .find(|c| c.title == "Background Done")
            .unwrap();
        assert_eq!(c2.phase, FourAppSessionKind::Idle);
        assert_eq!(
            opened_c2.2.as_ref().map(|(p, _)| p.target_id()),
            Some(c2.place.target_id())
        );

        // Body change with unchanged window immediately re-crawls once, then suppresses repeats.
        let body_v2 = make_body("2026-11-21T14:10:00Z", true);
        for _ in 0..10 {
            let classified = cache
                .classify_and_confirm(
                    &instance,
                    &body_v2,
                    &mut seen,
                    &mut transitions,
                    |_| Some(false),
                    || {
                        crawl_count += 1;
                        Some("c1".to_string())
                    },
                )
                .unwrap();
            let c3 = classified
                .0
                .iter()
                .find(|c| c.title == "Second Background Done")
                .unwrap();
            assert_eq!(c3.phase, FourAppSessionKind::BlueDotCompleted);
        }
        assert_eq!(
            crawl_count, 3,
            "body change must trigger exactly one re-crawl across 10 identical follow-up polls"
        );

        // Leaving Antigravity resets the pending gate so returning re-crawls and acknowledges c3.
        let bg = cache
            .classify_and_confirm(
                &instance,
                &body_v2,
                &mut seen,
                &mut transitions,
                |_| None,
                || {
                    crawl_count += 1;
                    Some("c3".to_string())
                },
            )
            .unwrap();
        assert_eq!(crawl_count, 3);
        assert!(bg.2.is_none());

        let returned = cache
            .classify_and_confirm(
                &instance,
                &body_v2,
                &mut seen,
                &mut transitions,
                |_| Some(false),
                || {
                    crawl_count += 1;
                    Some("c3".to_string())
                },
            )
            .unwrap();
        assert_eq!(crawl_count, 4);
        let c3 = returned
            .0
            .iter()
            .find(|c| c.title == "Second Background Done")
            .unwrap();
        assert_eq!(c3.phase, FourAppSessionKind::Idle);
        assert_eq!(
            returned.2.as_ref().map(|(p, _)| p.target_id()),
            Some(c3.place.target_id())
        );

        // Another body change on c2 immediately re-crawls without a window change.
        let body_v3 = make_body("2026-11-21T14:30:00Z", true);
        let ack_body = cache
            .classify_and_confirm(
                &instance,
                &body_v3,
                &mut seen,
                &mut transitions,
                |_| Some(false),
                || {
                    crawl_count += 1;
                    Some("c2".to_string())
                },
            )
            .unwrap();
        assert_eq!(crawl_count, 5);
        let c2_after = ack_body
            .0
            .iter()
            .find(|c| c.title == "Background Done")
            .unwrap();
        assert_eq!(c2_after.phase, FourAppSessionKind::Idle);
        assert_eq!(
            ack_body.2.as_ref().map(|(p, _)| p.target_id()),
            Some(c2_after.place.target_id())
        );
    }

    #[test]
    fn codex_poller_wait_interval_prefers_wal_idle_window_and_falls_back_cleanly() {
        assert_eq!(
            codex_poller_wait_interval(true, true),
            LIVE_POLLER_ACTIVE_INTERVAL
        );
        assert_eq!(
            codex_poller_wait_interval(true, false),
            LIVE_POLLER_ACTIVE_INTERVAL
        );
        assert_eq!(
            codex_poller_wait_interval(false, true),
            CODEX_WAL_IDLE_INTERVAL
        );
        assert_eq!(
            codex_poller_wait_interval(false, false),
            LIVE_POLLER_IDLE_INTERVAL
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn codex_wal_waiter_wakes_on_wal_write_and_external_wake_without_fd_leaks() {
        use std::io::Write;
        use std::sync::mpsc;

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("state_5.sqlite");
        let wal_path = dir.path().join("state_5.sqlite-wal");
        fs::write(&db_path, b"db").unwrap();
        fs::write(&wal_path, b"wal-0").unwrap();

        let open_fd_count = || fs::read_dir("/dev/fd").unwrap().count();
        let baseline_fds = open_fd_count();

        let live_source = Arc::new((
            Mutex::new(LiveSessionSourceState {
                source: LiveSessionSource::Codex,
                generation: 0,
                codex_generation: 0,
                codex_waker: None,
            }),
            Condvar::new(),
        ));
        let tx = RuntimeInbox::default();
        let (done_tx, done_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();

        let worker_source = Arc::clone(&live_source);
        let worker_tx = tx.clone();
        let codex_home = dir.path().to_path_buf();
        let handle = std::thread::spawn(move || {
            let mut waiter = CodexWalWaiter::new(Arc::clone(&worker_source), Some(codex_home));
            assert!(waiter.has_watcher());
            for _ in 0..3 {
                let (source_gen, codex_gen) = {
                    let guard = worker_source.0.lock().unwrap();
                    (guard.generation, guard.codex_generation)
                };
                ready_tx.send(()).unwrap();
                let outcome = waiter.wait_for_next_poll(
                    &worker_tx,
                    source_gen,
                    codex_gen,
                    false,
                    Instant::now(),
                );
                done_tx.send((Instant::now(), outcome)).unwrap();
                if worker_tx.is_closed() {
                    break;
                }
            }
        });

        // 1. Idle 30s wait wakes promptly on a real -wal write.
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let write_at = Instant::now();
        {
            let mut f = fs::OpenOptions::new().append(true).open(&wal_path).unwrap();
            f.write_all(b"-frame1").unwrap();
            f.flush().unwrap();
        }
        let (woke_wal, wal_outcome) = done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("idle CodexWalWaiter must wake promptly on -wal write");
        assert_eq!(wal_outcome, CodexWaitOutcome::WalChanged);
        assert!(
            woke_wal.saturating_duration_since(write_at) < Duration::from_secs(1),
            "WAL write wake exceeded 1s"
        );

        // 2. Idle 30s wait wakes promptly on external waker (source/foreground change).
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let wake_at = Instant::now();
        let waker = {
            let mut guard = live_source.0.lock().unwrap();
            guard.codex_generation = guard.codex_generation.wrapping_add(1);
            live_source.1.notify_all();
            guard.codex_waker.clone().expect("codex_waker registered")
        };
        waker.wake().unwrap();
        drop(waker);
        let (woke_ext, ext_outcome) = done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("idle CodexWalWaiter must wake promptly on CodexWalWaker");
        assert_eq!(ext_outcome, CodexWaitOutcome::ExternalWake);
        assert!(
            woke_ext.saturating_duration_since(wake_at) < Duration::from_secs(1),
            "external wake exceeded 1s"
        );

        // 3. Shutdown closes inbox + wakes watcher cleanly and drops all fds.
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        tx.close();
        let waker = {
            let mut guard = live_source.0.lock().unwrap();
            guard.generation = guard.generation.wrapping_add(1);
            live_source.1.notify_all();
            guard.codex_waker.clone()
        };
        if let Some(waker) = waker {
            let _ = waker.wake();
        }
        let (_, shutdown_outcome) = done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("shutdown wake must interrupt idle wait");
        assert_eq!(shutdown_outcome, CodexWaitOutcome::ExternalWake);
        handle.join().unwrap();
        assert!(
            live_source.0.lock().unwrap().codex_waker.is_none(),
            "codex_waker must be cleared on poller exit"
        );

        // Repeat 64 attach/drop cycles (each opens kqueue + dir + file fds) to confirm zero fd leaks.
        for _ in 0..64 {
            let waiter = CodexWalWaiter::new(Arc::clone(&live_source), Some(dir.path().into()));
            assert!(waiter.has_watcher());
            drop(waiter);
        }
        assert!(live_source.0.lock().unwrap().codex_waker.is_none());
        let after_fds = open_fd_count();
        assert!(
            after_fds < baseline_fds + 32,
            "possible fd leak across 64 cycles: baseline={baseline_fds}, after={after_fds}"
        );
    }

    #[test]
    fn codex_wal_waiter_falls_back_when_missing_and_attaches_when_codex_home_appears() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("no-codex-yet");
        let live_source = Arc::new((
            Mutex::new(LiveSessionSourceState {
                source: LiveSessionSource::Codex,
                generation: 0,
                codex_generation: 0,
                codex_waker: None,
            }),
            Condvar::new(),
        ));
        let tx = RuntimeInbox::default();

        let mut waiter = CodexWalWaiter::new(Arc::clone(&live_source), Some(missing.clone()));
        assert!(!waiter.has_watcher());
        assert!(live_source.0.lock().unwrap().codex_waker.is_none());

        // Fallback wait wakes promptly when inbox closes + condvar notifies.
        let wake_source = Arc::clone(&live_source);
        let wake_tx = tx.clone();
        let notifier = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(25));
            wake_tx.close();
            let mut guard = wake_source.0.lock().unwrap();
            guard.generation = guard.generation.wrapping_add(1);
            wake_source.1.notify_all();
        });
        let started = Instant::now();
        let outcome = waiter.wait_for_next_poll(&tx, 0, 0, false, Instant::now());
        notifier.join().unwrap();
        assert_eq!(outcome, CodexWaitOutcome::Fallback);
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "fallback wait must wake immediately on shutdown"
        );

        // Once ~/.codex appears on macOS, ensure_attached attaches seamlessly.
        fs::create_dir_all(&missing).unwrap();
        waiter.ensure_attached();
        #[cfg(target_os = "macos")]
        {
            assert!(waiter.has_watcher());
            assert!(live_source.0.lock().unwrap().codex_waker.is_some());
        }
        drop(waiter);
        assert!(live_source.0.lock().unwrap().codex_waker.is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn workbench_store_wakes_codex_wal_waiter_on_wake_and_codex_foreground() {
        use std::sync::mpsc;

        let doc_dir = tempfile::tempdir().unwrap();
        let codex_dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(doc_dir.path()).unwrap();
        let live_source = Arc::clone(&store.live_session_source);
        let tx = store.hardware_event_tx.clone();
        let codex_home = codex_dir.path().to_path_buf();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();

        let handle = std::thread::spawn(move || {
            let mut waiter = CodexWalWaiter::new(Arc::clone(&live_source), Some(codex_home));
            assert!(waiter.has_watcher());
            for _ in 0..2 {
                let (source_gen, codex_gen) = {
                    let guard = live_source.0.lock().unwrap();
                    (guard.generation, guard.codex_generation)
                };
                ready_tx.send(()).unwrap();
                let outcome =
                    waiter.wait_for_next_poll(&tx, source_gen, codex_gen, false, Instant::now());
                done_tx.send(outcome).unwrap();
            }
        });

        // 1. Switching foreground to Codex wakes the idle kqueue waiter without bumping AG generation.
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let ag_gen_before = store.live_session_source.0.lock().unwrap().generation;
        store.foreground_changed(Some("com.openai.codex"));
        assert_eq!(
            done_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            CodexWaitOutcome::ExternalWake
        );
        assert_eq!(
            store.live_session_source.0.lock().unwrap().generation,
            ag_gen_before,
            "Codex foreground wake must not spuriously bump Antigravity generation"
        );

        // 2. wake_live_session_poller wakes the idle kqueue waiter and bumps shared generation.
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        store.wake_live_session_poller();
        assert_eq!(
            done_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            CodexWaitOutcome::ExternalWake
        );
        assert_eq!(
            store.live_session_source.0.lock().unwrap().generation,
            ag_gen_before.wrapping_add(1)
        );
        handle.join().unwrap();
        assert!(store
            .live_session_source
            .0
            .lock()
            .unwrap()
            .codex_waker
            .is_none());
    }

    #[test]
    fn antigravity_poll_cache_reuses_classification_when_raw_body_and_frontmost_unchanged() {
        let mut cache = AntigravityPollCache::default();
        let instance = test_instance();
        let payload = br#"{"trajectorySummaries":{"c1":{"summary":"Idle Conv","status":"CASCADE_RUN_STATUS_IDLE","lastModifiedTime":"2026-11-21T14:00:00Z","annotations":{"lastUserViewTime":"2026-11-21T14:05:00Z"},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]}}}"#;
        let mut seen = BTreeSet::new();
        let mut wms = BTreeMap::new();
        let first = cache
            .classify_or_reuse(&instance, payload, &mut seen, &mut wms)
            .unwrap();
        assert_eq!(first.0.len(), 1);
        assert_eq!(first.0[0].phase, FourAppSessionKind::Idle);

        let second = cache
            .classify_or_reuse(&instance, payload, &mut seen, &mut wms)
            .unwrap();
        assert_eq!(second.0, first.0);

        let changed_payload = br#"{"trajectorySummaries":{"c1":{"summary":"Working Conv","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:06:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]}}}"#;
        let third = cache
            .classify_or_reuse(&instance, changed_payload, &mut seen, &mut wms)
            .unwrap();
        assert_eq!(third.0.len(), 1);
        assert_eq!(third.0[0].phase, FourAppSessionKind::Working);
    }

    #[test]
    fn typed_parser_handles_over_4mib_payload_with_subagents_and_hash_cache_reuse() {
        let mut raw = String::with_capacity(5 * 1024 * 1024);
        raw.push_str(r#"{"trajectorySummaries":{"#);
        raw.push_str(
            r#""parent-1":{"summary":"Main Task","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:00:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/main"}],"trajectoryMetadata":{"projectId":"proj-1"},"extraBlob":{"deep":[1,2,3]}},"#,
        );
        raw.push_str(
            r#""sub-wait":{"summary":"Waiting Sub","status":"CASCADE_RUN_STATUS_IDLE","waitingSteps":[{"id":"step-1","payload":"ignored"}],"trajectoryMetadata":{"parentConversationId":"parent-1","subagentSpec":{"large":"ignored"}},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/main"}]},"#,
        );
        raw.push_str(
            r#""unread-1":{"summary":"Unread Task","status":"CASCADE_RUN_STATUS_IDLE","lastModifiedTime":"2026-11-21T14:05:00Z","annotations":{"lastUserViewTime":"2026-11-21T14:00:00Z","markedAsUnread":true},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/main"}]}"#,
        );
        let padding = "z".repeat(2_000);
        for i in 0..2_200usize {
            use std::fmt::Write;
            let _ = write!(
                raw,
                r#","sub-{i}":{{"summary":"Sub {i}","status":"CASCADE_RUN_STATUS_IDLE","annotations":{{"antigravity.isSubagent":"true"}},"trajectoryMetadata":{{"parentConversationId":"parent-1","nestingDepth":1,"subagentSpec":{{"blob":"{padding}"}}}},"workspaces":[{{"workspaceFolderAbsoluteUri":"file:///ws/main"}}]}}"#
            );
        }
        raw.push_str("}}");
        let bytes = raw.as_bytes();
        assert!(
            bytes.len() > 4 * 1024 * 1024,
            "synthetic payload must exceed legacy 4 MiB cap, got {}",
            bytes.len()
        );
        assert!(bytes.len() < MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES);

        let mut cache = AntigravityPollCache::default();
        let instance = test_instance();
        let mut seen = BTreeSet::new();
        let mut wms = BTreeMap::new();

        let first = cache
            .classify_or_reuse(&instance, bytes, &mut seen, &mut wms)
            .unwrap();
        assert_eq!(first.0.len(), 2);
        assert_eq!(first.1.get("parent-1").map(String::as_str), Some("proj-1"));
        let by_title: BTreeMap<&str, &FourAppLiveCandidate> =
            first.0.iter().map(|c| (c.title.as_str(), c)).collect();
        assert_eq!(
            by_title["Main Task"].phase,
            FourAppSessionKind::NeedsAttention
        );
        assert_eq!(
            by_title["Main Task"].status_detail.as_deref(),
            Some("子代理等待审批或用户输入")
        );
        assert_eq!(
            by_title["Unread Task"].phase,
            FourAppSessionKind::BlueDotCompleted
        );
        assert!(by_title["Unread Task"].watermark.ends_with(":unread"));
        assert_eq!(cache.last_body_fingerprint, Some(body_fingerprint(bytes)));

        let reused = cache
            .classify_or_reuse(&instance, bytes, &mut seen, &mut wms)
            .unwrap();
        assert_eq!(reused.0, first.0);
        assert_eq!(reused.1, first.1);
    }

    #[test]
    fn disconnect_rows_freeze_semantics_to_at_most_two_emissions_and_backoff_exponentially() {
        let mut tracker = AntigravityLivenessTracker::new();
        let mut emitter = LiveCatalogEmitter::default();
        let tx = RuntimeInbox::default();
        let beats = session_navigation::LiveHeartbeats::new(Instant::now());
        let t0 = Instant::now();
        let now_ms = 1_700_000_000_000u64;
        let mut total_emitted = 0usize;
        let mut total_inbox_events = 0usize;
        let mut observed_backoffs = Vec::new();

        for (secs, expected_phase) in [
            (0u64, None),
            (3, Some(FourAppSessionKind::NeedsAttention)),
            (8, Some(FourAppSessionKind::NeedsAttention)),
            (23, Some(FourAppSessionKind::Error)),
            (53, Some(FourAppSessionKind::Error)),
            (83, Some(FourAppSessionKind::Error)),
        ] {
            let update = tracker.reconcile_poll_result(
                None,
                || Some(4242),
                t0 + Duration::from_secs(secs),
                now_ms + secs * 1_000,
            );
            observed_backoffs.push(antigravity_poller_wait_interval(
                false,
                tracker.consecutive_failures(),
                Duration::from_millis(50),
            ));
            if let AntigravityPollUpdate::Replace(cat) = update {
                if let Some(phase) = expected_phase {
                    let row = &cat.as_ref().unwrap().candidates[0];
                    assert_eq!(row.phase, phase);
                    assert_eq!(row.last_modified_ms, now_ms);
                    assert_eq!(row.updated_at_ms, now_ms);
                }
                let emission = emitter
                    .publish(
                        &tx,
                        &beats,
                        LiveSessionSource::Antigravity,
                        0,
                        cat,
                        tracker.disconnect.is_none(),
                    )
                    .unwrap();
                let delivered = tx.take_batch().len();
                total_inbox_events += delivered;
                if emission != CatalogEmission::Skip {
                    assert_eq!(delivered, 1);
                    total_emitted += 1;
                } else {
                    assert_eq!(delivered, 0);
                }
            } else {
                assert!(expected_phase.is_none());
            }
        }

        assert_eq!(total_emitted, 2, "must emit only warn once and error once");
        assert_eq!(total_inbox_events, 2);
        assert_eq!(
            observed_backoffs,
            vec![
                Duration::from_secs(3),
                Duration::from_secs(5),
                Duration::from_secs(15),
                Duration::from_secs(30),
                Duration::from_secs(30),
                Duration::from_secs(30),
            ]
        );

        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let mut stale_disconnect = emitter.last_catalog.clone().unwrap();
        stale_disconnect.observed_at =
            Instant::now() - session_navigation::ANTIGRAVITY_CATALOG_TTL - Duration::from_secs(30);
        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(stale_disconnect),
        );
        store.poll_session_navigation();
        assert_eq!(
            store.projection().session_strip.slots[0].kind,
            FourAppSessionKind::Error,
            "disconnect placeholder must not be TTL-evicted while daemon remains disconnected"
        );
        assert_eq!(
            crate::i18n::localize_session_status_detail(
                "正在重连 Antigravity 后台服务",
                mi_model::ResolvedLocale::En,
            ),
            "Reconnecting Antigravity daemon"
        );
        assert_eq!(
            crate::i18n::localize_session_status_detail(
                "Antigravity 后台守护进程无响应",
                mi_model::ResolvedLocale::En,
            ),
            "Antigravity daemon unresponsive"
        );
    }

    #[test]
    fn antigravity_poller_applies_adaptive_slow_poll_backoff() {
        assert_eq!(
            antigravity_poller_wait_interval(true, 0, Duration::from_millis(500)),
            LIVE_POLLER_ACTIVE_INTERVAL
        );
        assert_eq!(
            antigravity_poller_wait_interval(false, 0, Duration::from_secs(2)),
            LIVE_POLLER_IDLE_INTERVAL
        );
        assert_eq!(
            antigravity_poller_wait_interval(true, 0, Duration::from_secs(3)),
            Duration::from_secs(6)
        );
        assert_eq!(
            antigravity_poller_wait_interval(true, 0, Duration::from_millis(8_990)),
            Duration::from_secs(15)
        );
        assert_eq!(
            antigravity_poller_wait_interval(false, 0, Duration::from_secs(12)),
            Duration::from_secs(15)
        );
    }

    #[test]
    fn truncated_or_malformed_trajectories_payload_leaves_tracking_state_untouched() {
        let mut seen = BTreeSet::from(["archived-cid".to_string(), "other-cid".to_string()]);
        let mut watermarks = BTreeMap::from([
            ("archived-cid".to_string(), "wm-archived".to_string()),
            ("other-cid".to_string(), "wm-other".to_string()),
        ]);

        // Truncated right after an archived entry that would otherwise prune tracking state.
        let truncated = br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}},"next-cid":{"summary":"unterminated"#;
        assert!(parse_and_classify_antigravity_trajectories(
            truncated,
            None,
            &mut seen,
            &mut watermarks,
        )
        .is_none());
        assert!(
            seen.contains("archived-cid"),
            "truncated JSON must not prune seen_running_ids"
        );
        assert_eq!(
            watermarks.get("archived-cid").map(String::as_str),
            Some("wm-archived"),
            "truncated JSON must not prune completed_transition_watermarks"
        );

        // Trailing garbage after a valid root object (rejected by de.end()) must also be atomic.
        let trailing_garbage =
            br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}}}} trailing"#;
        assert!(parse_and_classify_antigravity_trajectories(
            trailing_garbage,
            None,
            &mut seen,
            &mut watermarks,
        )
        .is_none());
        assert!(seen.contains("archived-cid"));
        assert_eq!(
            watermarks.get("archived-cid").map(String::as_str),
            Some("wm-archived")
        );

        // Once a complete valid JSON payload arrives, archived-cid is pruned cleanly.
        let valid =
            br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}}}}"#;
        assert!(parse_and_classify_antigravity_trajectories(
            valid,
            None,
            &mut seen,
            &mut watermarks,
        )
        .is_some());
        assert!(!seen.contains("archived-cid"));
        assert!(!watermarks.contains_key("archived-cid"));
        assert!(seen.contains("other-cid"));
        assert_eq!(
            watermarks.get("other-cid").map(String::as_str),
            Some("wm-other")
        );
    }

    #[cfg(target_os = "macos")]
    fn gzip_compress_for_test(input: &[u8], window_bits: std::ffi::c_int) -> Vec<u8> {
        use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

        const Z_DEFLATED: c_int = 8;
        const Z_DEFAULT_STRATEGY: c_int = 0;
        const Z_FINISH: c_int = 4;
        const Z_OK: c_int = 0;
        const Z_STREAM_END: c_int = 1;
        const ZLIB_VERSION: &[u8] = b"1.2.12\0";

        #[repr(C)]
        struct TestZStream {
            next_in: *const u8,
            avail_in: c_uint,
            total_in: c_ulong,
            next_out: *mut u8,
            avail_out: c_uint,
            total_out: c_ulong,
            msg: *const c_char,
            state: *mut c_void,
            zalloc: *const c_void,
            zfree: *const c_void,
            opaque: *mut c_void,
            data_type: c_int,
            adler: c_ulong,
            reserved: c_ulong,
        }

        #[link(name = "z")]
        unsafe extern "C" {
            fn deflateInit2_(
                strm: *mut TestZStream,
                level: c_int,
                method: c_int,
                window_bits: c_int,
                mem_level: c_int,
                strategy: c_int,
                version: *const c_char,
                stream_size: c_int,
            ) -> c_int;
            fn deflate(strm: *mut TestZStream, flush: c_int) -> c_int;
            fn deflateEnd(strm: *mut TestZStream) -> c_int;
        }

        struct DeflateGuard(Box<TestZStream>);
        impl Drop for DeflateGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = deflateEnd(&mut *self.0);
                }
            }
        }

        let mut strm: Box<TestZStream> = Box::new(unsafe { std::mem::zeroed() });
        let rc = unsafe {
            deflateInit2_(
                &mut *strm,
                6,
                Z_DEFLATED,
                window_bits,
                8,
                Z_DEFAULT_STRATEGY,
                ZLIB_VERSION.as_ptr().cast::<c_char>(),
                std::mem::size_of::<TestZStream>() as c_int,
            )
        };
        assert_eq!(rc, Z_OK, "deflateInit2_ failed");
        let mut guard = DeflateGuard(strm);
        guard.0.next_in = input.as_ptr();
        guard.0.avail_in = u32::try_from(input.len()).expect("test input fits in u32");

        let mut out = Vec::new();
        let mut chunk = [0u8; 32 * 1024];
        loop {
            guard.0.next_out = chunk.as_mut_ptr();
            guard.0.avail_out = chunk.len() as c_uint;
            let rc = unsafe { deflate(&mut *guard.0, Z_FINISH) };
            let produced = chunk.len() - (guard.0.avail_out as usize);
            out.extend_from_slice(&chunk[..produced]);
            match rc {
                Z_STREAM_END => break,
                Z_OK => continue,
                other => panic!("unexpected deflate status {other}"),
            }
        }
        out
    }

    fn http_200_response(extra_headers: &str, body: &[u8]) -> Vec<u8> {
        let mut raw = format!("HTTP/1.0 200 OK\r\n{extra_headers}\r\n").into_bytes();
        raw.extend_from_slice(body);
        raw
    }

    #[test]
    fn antigravity_trajectories_request_uses_http_1_0_and_requests_gzip_on_macos() {
        let token = CsrfToken::parse("tok-gzip-1").unwrap();
        let req = build_antigravity_trajectories_request(54294, &token, 15);
        assert!(req.starts_with(
            "POST /exa.language_server_pb.LanguageServerService/GetAllCascadeTrajectories HTTP/1.0\r\n"
        ));
        assert!(req.contains("Connection: close\r\n"));
        assert!(req.contains("Content-Length: 15\r\n\r\n"));
        #[cfg(target_os = "macos")]
        assert!(req.contains("Accept-Encoding: gzip\r\n"));
    }

    #[test]
    fn decode_antigravity_http_200_body_falls_back_to_plain_uncompressed_and_rejects_unsupported_encodings(
    ) {
        let payload = br#"{"trajectorySummaries":{"c1":{"summary":"Plain Conv","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:00:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/a"}]}}}"#;

        let plain_resp = http_200_response("Content-Type: application/json\r\n", payload);
        let decoded_plain = decode_antigravity_http_200_body(&plain_resp).unwrap();
        assert!(matches!(decoded_plain, std::borrow::Cow::Borrowed(_)));
        assert_eq!(decoded_plain.as_ref(), payload);

        let identity_resp = http_200_response(
            "Content-Type: application/json\r\ncontent-encoding: Identity\r\n",
            payload,
        );
        let decoded_identity = decode_antigravity_http_200_body(&identity_resp).unwrap();
        assert!(matches!(decoded_identity, std::borrow::Cow::Borrowed(_)));
        assert_eq!(decoded_identity.as_ref(), payload);

        let br_resp = http_200_response("Content-Encoding: br\r\n", payload);
        assert!(decode_antigravity_http_200_body(&br_resp).is_none());

        let deflate_resp = http_200_response("Content-Encoding: deflate\r\n", payload);
        assert!(decode_antigravity_http_200_body(&deflate_resp).is_none());

        let stacked_gzip = http_200_response("Content-Encoding: gzip, gzip\r\n", payload);
        assert!(decode_antigravity_http_200_body(&stacked_gzip).is_none());

        let chunked_resp = http_200_response("Transfer-Encoding: chunked\r\n", payload);
        assert!(decode_antigravity_http_200_body(&chunked_resp).is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn decode_antigravity_http_200_body_inflates_valid_gzip_trajectory_payload() {
        let mut json = String::with_capacity(256 * 1024);
        json.push_str(r#"{"trajectorySummaries":{"#);
        json.push_str(
            r#""parent-gz":{"summary":"Gzip Main","status":"CASCADE_RUN_STATUS_RUNNING","lastModifiedTime":"2026-11-21T14:00:00Z","workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/gz"}],"trajectoryMetadata":{"projectId":"proj-gz"}},"#,
        );
        json.push_str(
            r#""sub-gz-wait":{"summary":"Waiting Sub","status":"CASCADE_RUN_STATUS_IDLE","waitingSteps":[{"id":"s1"}],"trajectoryMetadata":{"parentConversationId":"parent-gz"},"workspaces":[{"workspaceFolderAbsoluteUri":"file:///ws/gz"}]}"#,
        );
        let pad = "x".repeat(512);
        for i in 0..400usize {
            use std::fmt::Write;
            let _ = write!(
                json,
                r#","sub-{i}":{{"summary":"Sub {i}","status":"CASCADE_RUN_STATUS_IDLE","annotations":{{"antigravity.isSubagent":"true"}},"trajectoryMetadata":{{"parentConversationId":"parent-gz","subagentSpec":{{"blob":"{pad}"}}}},"workspaces":[{{"workspaceFolderAbsoluteUri":"file:///ws/gz"}}]}}"#
            );
        }
        json.push_str("}}");

        let compressed = gzip_compress_for_test(json.as_bytes(), 16 + 15);
        assert!(
            compressed.len() * 5 < json.len(),
            "expected substantial gzip compression ratio ({} -> {})",
            json.len(),
            compressed.len()
        );

        for header in [
            "Content-Type: application/json\r\nContent-Encoding: gzip\r\n",
            "Content-Type: application/json\r\ncontent-encoding:   GZIP \r\n",
            "Content-Type: application/json\r\nContent-Encoding: x-gzip\r\n",
        ] {
            let raw_resp = http_200_response(header, &compressed);
            let decoded = decode_antigravity_http_200_body(&raw_resp)
                .expect("valid gzip HTTP 200 must decode");
            assert_eq!(decoded.as_ref(), json.as_bytes());

            let mut seen = BTreeSet::new();
            let mut wms = BTreeMap::new();
            let (candidates, project_ids, _) = parse_and_classify_antigravity_trajectories(
                decoded.as_ref(),
                None,
                &mut seen,
                &mut wms,
            )
            .expect("decoded gzip JSON must classify");
            assert_eq!(candidates.len(), 1);
            assert_eq!(candidates[0].title, "Gzip Main");
            assert_eq!(candidates[0].phase, FourAppSessionKind::NeedsAttention);
            assert_eq!(
                project_ids.get("parent-gz").map(String::as_str),
                Some("proj-gz")
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn decode_antigravity_http_200_body_rejects_gzip_bomb_and_enforces_exact_cap() {
        // Exact boundary check with small cap: 64 bytes succeeds, 65 bytes fails closed.
        let exact_64 = vec![b'a'; 64];
        let gz_64 = gzip_compress_for_test(&exact_64, 16 + 15);
        let resp_64 = http_200_response("Content-Encoding: gzip\r\n", &gz_64);
        assert_eq!(
            decode_antigravity_http_200_body_with_max_bytes(&resp_64, 64)
                .unwrap()
                .as_ref(),
            exact_64.as_slice()
        );
        assert!(
            decode_antigravity_http_200_body_with_max_bytes(&resp_64, 63).is_none(),
            "1 byte over cap must fail closed"
        );

        // Production 32 MiB gzip bomb: 33 MiB of zeros compresses to ~35 KiB on the wire,
        // well below the wire read cap, and must be rejected during inflate.
        let bomb_plain = vec![0u8; MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES + 1024 * 1024];
        let bomb_gz = gzip_compress_for_test(&bomb_plain, 16 + 15);
        assert!(
            bomb_gz.len() < 128 * 1024,
            "compressed bomb should be small on wire, got {}",
            bomb_gz.len()
        );
        let bomb_resp = http_200_response("Content-Encoding: gzip\r\n", &bomb_gz);
        assert!(
            decode_antigravity_http_200_body(&bomb_resp).is_none(),
            "gzip bomb exceeding MAX_ANTIGRAVITY_HTTP_RESPONSE_BYTES must fail closed"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn corrupt_or_truncated_gzip_http_response_fails_closed_without_mutating_tracker_state() {
        let valid_json =
            br#"{"trajectorySummaries":{"archived-cid":{"annotations":{"archived":true}}}}"#;
        let valid_gz = gzip_compress_for_test(valid_json, 16 + 15);

        // 1. Truncated mid-stream & truncated 1 byte before trailer end.
        let truncated_mid = &valid_gz[..valid_gz.len() / 2];
        let truncated_trailer = &valid_gz[..valid_gz.len() - 1];
        // 2. Corrupted deflate payload byte.
        let mut corrupt_body = valid_gz.clone();
        corrupt_body[12] ^= 0xff;
        // 3. Corrupted CRC32/ISIZE trailer byte.
        let mut corrupt_crc = valid_gz.clone();
        let crc_idx = corrupt_crc.len() - 6;
        corrupt_crc[crc_idx] ^= 0x01;
        // 4. Trailing non-gzip garbage appended after a valid gzip member.
        let mut trailing_garbage = valid_gz.clone();
        trailing_garbage.extend_from_slice(b"junk");
        // 5. Raw zlib-wrapped stream (window_bits = 15, NOT gzip 16+15).
        let zlib_not_gzip = gzip_compress_for_test(valid_json, 15);

        let mut cache = AntigravityPollCache::default();
        let instance = test_instance();
        let mut seen = BTreeSet::from(["archived-cid".to_string(), "keep-cid".to_string()]);
        let mut watermarks = BTreeMap::from([
            ("archived-cid".to_string(), "wm-archived".to_string()),
            ("keep-cid".to_string(), "wm-keep".to_string()),
        ]);

        for bad_body in [
            b"".as_slice(),
            truncated_mid,
            truncated_trailer,
            corrupt_body.as_slice(),
            corrupt_crc.as_slice(),
            trailing_garbage.as_slice(),
            zlib_not_gzip.as_slice(),
        ] {
            let raw_resp = http_200_response("Content-Encoding: gzip\r\n", bad_body);
            let result = decode_antigravity_http_200_body(&raw_resp).and_then(|decoded| {
                cache.classify_or_reuse(&instance, decoded.as_ref(), &mut seen, &mut watermarks)
            });
            assert!(
                result.is_none(),
                "corrupt/truncated gzip must fail closed (len={})",
                bad_body.len()
            );
            assert!(
                seen.contains("archived-cid"),
                "failed gzip decode must not mutate seen_running_ids"
            );
            assert_eq!(
                watermarks.get("archived-cid").map(String::as_str),
                Some("wm-archived"),
                "failed gzip decode must not mutate completed_transition_watermarks"
            );
            assert!(
                cache.last_classified.is_none(),
                "failed gzip decode must not populate poll cache"
            );
        }

        // Valid gzip response afterwards succeeds and prunes archived-cid cleanly.
        let good_resp = http_200_response("Content-Encoding: gzip\r\n", &valid_gz);
        let decoded = decode_antigravity_http_200_body(&good_resp).unwrap();
        assert!(cache
            .classify_or_reuse(&instance, decoded.as_ref(), &mut seen, &mut watermarks)
            .is_some());
        assert!(!seen.contains("archived-cid"));
        assert!(!watermarks.contains_key("archived-cid"));
        assert!(seen.contains("keep-cid"));
        assert_eq!(
            watermarks.get("keep-cid").map(String::as_str),
            Some("wm-keep")
        );
    }
}
