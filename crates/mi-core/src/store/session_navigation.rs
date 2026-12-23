use super::inspector_editor_actions::bundle_id_for_place;
use super::*;
use mi_macos::HostOsDriver;
use std::sync::{mpsc, Mutex};

pub(super) const CODEX_CATALOG_TTL: Duration = Duration::from_secs(45);
pub(super) const ANTIGRAVITY_CATALOG_TTL: Duration = Duration::from_secs(45);

#[derive(Default)]
struct SourceHeartbeat {
    published: AtomicU64,
    observed: AtomicU64,
}

pub(super) struct LiveHeartbeats {
    origin: Instant,
    antigravity: SourceHeartbeat,
    codex: SourceHeartbeat,
}

impl LiveHeartbeats {
    pub(super) fn new(origin: Instant) -> Self {
        Self {
            origin,
            antigravity: SourceHeartbeat::default(),
            codex: SourceHeartbeat::default(),
        }
    }

    fn heartbeat(&self, source: LiveSessionSource) -> &SourceHeartbeat {
        match source {
            LiveSessionSource::Antigravity => &self.antigravity,
            LiveSessionSource::Codex => &self.codex,
        }
    }

    fn stamp(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.origin).as_nanos() as u64 + 1
    }

    // Return true if a deduplicated observation must be republished after eviction.
    pub(super) fn refresh(&self, source: LiveSessionSource, at: Instant, unchanged: bool) -> bool {
        let beat = self.heartbeat(source);
        let stamp = self.stamp(at);
        if unchanged {
            let old = beat.observed.load(Ordering::Acquire);
            if old != 0
                && beat
                    .observed
                    .compare_exchange(old, stamp, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
            {
                return false;
            }
        }
        beat.published.store(stamp, Ordering::Release);
        beat.observed.store(stamp, Ordering::Release);
        unchanged
    }

    fn ttl_for_source(source: LiveSessionSource) -> Duration {
        match source {
            LiveSessionSource::Antigravity => ANTIGRAVITY_CATALOG_TTL,
            LiveSessionSource::Codex => CODEX_CATALOG_TTL,
        }
    }

    fn expired(&self, catalog: &NavigationCatalog, evict: bool) -> bool {
        if catalog.instance.is_disconnected_placeholder() {
            return false;
        }
        let ttl = Self::ttl_for_source(catalog.instance.source());
        if catalog.observed_at.elapsed() <= ttl {
            return false;
        }
        let beat = self.heartbeat(catalog.instance.source());
        let stamp = beat.observed.load(Ordering::Acquire);
        // A newer publication may still be queued in the inbox.
        if beat.published.load(Ordering::Acquire) != self.stamp(catalog.observed_at) {
            return true;
        }
        if stamp != 0 && (self.origin + Duration::from_nanos(stamp - 1)).elapsed() <= ttl {
            return false;
        }
        // Don't evict a catalog refreshed concurrently by the poller.
        !evict
            || beat
                .observed
                .compare_exchange(stamp, 0, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AntigravityInstance {
    pub hub: String,
    pub pid: i32,
    pub ui_port: u16,
    pub http_port: u16,
}

impl AntigravityInstance {
    pub(crate) fn ui_ports(&self) -> mi_macos::session_navigation::AntigravityUiPorts {
        mi_macos::session_navigation::AntigravityUiPorts::new(self.http_port, self.ui_port)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogInstance {
    Antigravity(AntigravityInstance),
    Codex { codex_home: PathBuf },
}

impl CatalogInstance {
    pub(crate) fn source(&self) -> LiveSessionSource {
        match self {
            Self::Antigravity(_) => LiveSessionSource::Antigravity,
            Self::Codex { .. } => LiveSessionSource::Codex,
        }
    }

    pub(crate) fn is_disconnected_placeholder(&self) -> bool {
        matches!(
            self,
            Self::Antigravity(ag)
                if ag.hub == "disconnected" && ag.http_port == 0 && ag.ui_port == 0
        )
    }
}

#[derive(Clone, Debug)]
pub struct NavigationCatalog {
    pub instance: CatalogInstance,
    pub observed_at: Instant,
    pub candidates: Vec<FourAppLiveCandidate>,
    pub project_ids: BTreeMap<String, String>,
    pub frontmost_acknowledged: Option<(NavigationPlace, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NavigationCommand {
    Slot(usize),
    Back,
    Forward,
}
impl NavigationCommand {
    pub(crate) fn from_action(action: &ResolvedHostAction) -> Option<Self> {
        let ResolvedHostAction::AgentCommand { adapter, command } = action else {
            return None;
        };
        if let Some(index) = command
            .strip_prefix("slot-open:")
            .and_then(|s| s.parse().ok())
        {
            Some(Self::Slot(index))
        } else if adapter == "navigation" && command == "back" {
            Some(Self::Back)
        } else if adapter == "navigation" && command == "forward" {
            Some(Self::Forward)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SlotRevision {
    pub revision: u64,
    pub antigravity_revision: u64,
    pub codex_revision: u64,
    pub unified_revision: u64,
    pub changed_at: Instant,
    targets: Vec<Option<NavigationPlace>>,
    antigravity_targets: Vec<Option<NavigationPlace>>,
    codex_targets: Vec<Option<NavigationPlace>>,
    unified_targets: Vec<Option<NavigationPlace>>,
    instance: Option<CatalogInstance>,
    antigravity_instance: Option<CatalogInstance>,
    codex_instance: Option<CatalogInstance>,
}
impl SlotRevision {
    pub(crate) fn revision_for_source(&self, source: LiveSessionSource) -> u64 {
        match source {
            LiveSessionSource::Antigravity => self.antigravity_revision,
            LiveSessionSource::Codex => self.codex_revision,
        }
    }
}
impl Default for SlotRevision {
    fn default() -> Self {
        Self {
            revision: 0,
            antigravity_revision: 0,
            codex_revision: 0,
            unified_revision: 0,
            changed_at: Instant::now(),
            targets: Vec::new(),
            antigravity_targets: Vec::new(),
            codex_targets: Vec::new(),
            unified_targets: Vec::new(),
            instance: None,
            antigravity_instance: None,
            codex_instance: None,
        }
    }
}
#[derive(Clone)]
pub(crate) struct NavigationDispatch {
    pub slots: Arc<Mutex<SlotRevision>>,
    pub tx: mpsc::SyncSender<PhysicalNavigationIntent>,
}
pub(crate) struct PhysicalNavigationIntent {
    pub command: NavigationCommand,
    pub source: Option<LiveSessionSource>,
    pub revision: u64,
    pub input_generation: String,
    pub admission: crate::six_layer_runtime::ExecutionAdmission,
    pub received_at: Instant,
    pub profile: String,
    pub binding: String,
}

#[derive(Clone)]
pub(crate) enum NavigationInputLease {
    SixLayer(String, crate::six_layer_runtime::ExecutionAdmission),
    Vendor(u64),
}

struct PendingNavigation {
    place: NavigationPlace,
    watermark: String,
    acknowledged_at_request: Option<String>,
    instance: Option<CatalogInstance>,
    history: NavigationHistory,
    history_base: NavigationHistory,
    input_generation: Option<NavigationInputLease>,
    cancelled: Arc<AtomicBool>,
    result: mpsc::Receiver<Result<NavigationPlace, String>>,
    profile: String,
    binding: String,
}

#[cfg(test)]
type NavigationTestWorker =
    Box<dyn FnOnce(NavigationPlace, mpsc::SyncSender<Result<NavigationPlace, String>>)>;

pub(super) struct NavigationCommandRequest {
    pub command: NavigationCommand,
    pub intent_source: Option<LiveSessionSource>,
    pub revision: Option<u64>,
    pub input_generation: Option<NavigationInputLease>,
    pub profile: String,
    pub binding: String,
    pub commit: bool,
}

pub(super) struct SessionNavigation {
    pub catalog: Option<NavigationCatalog>,
    pub antigravity_catalog: Option<NavigationCatalog>,
    pub codex_catalog: Option<NavigationCatalog>,
    pub unified_slot_table: FourAppSlotTable,
    pub extra_inbox_feeds: BTreeMap<CanonicalAgent, Vec<FourAppLiveCandidate>>,
    pub dispatch: NavigationDispatch,
    intents: mpsc::Receiver<PhysicalNavigationIntent>,
    queued_intents: std::collections::VecDeque<PhysicalNavigationIntent>,
    pending: Option<PendingNavigation>,
    #[cfg(test)]
    pub(super) test_worker: Option<NavigationTestWorker>,
}
impl SessionNavigation {
    pub(super) fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn catalog_for_source(
        &self,
        source: LiveSessionSource,
    ) -> Option<&NavigationCatalog> {
        if let Some(mirror) = self
            .catalog
            .as_ref()
            .filter(|c| c.instance.source() == source)
        {
            return Some(mirror);
        }
        match source {
            LiveSessionSource::Antigravity => self.antigravity_catalog.as_ref(),
            LiveSessionSource::Codex => self.codex_catalog.as_ref(),
        }
    }

    pub(super) fn source_for_place(place: &NavigationPlace) -> Option<LiveSessionSource> {
        match place {
            NavigationPlace::Antigravity { .. } => Some(LiveSessionSource::Antigravity),
            NavigationPlace::App { bundle_id } if bundle_id == "com.google.antigravity" => {
                Some(LiveSessionSource::Antigravity)
            }
            NavigationPlace::Codex { .. } => Some(LiveSessionSource::Codex),
            NavigationPlace::Session { adapter, .. } if adapter == "codex" => {
                Some(LiveSessionSource::Codex)
            }
            _ => None,
        }
    }

    pub(super) fn catalog_for_place(&self, place: &NavigationPlace) -> Option<&NavigationCatalog> {
        Self::source_for_place(place).and_then(|src| self.catalog_for_source(src))
    }
}

impl Default for SessionNavigation {
    fn default() -> Self {
        let (tx, intents) = mpsc::sync_channel(16);
        Self {
            catalog: None,
            antigravity_catalog: None,
            codex_catalog: None,
            unified_slot_table: FourAppSlotTable::new(),
            extra_inbox_feeds: BTreeMap::new(),
            dispatch: NavigationDispatch {
                slots: Arc::new(Mutex::new(SlotRevision::default())),
                tx,
            },
            intents,
            queued_intents: std::collections::VecDeque::new(),
            pending: None,
            #[cfg(test)]
            test_worker: None,
        }
    }
}
impl Drop for SessionNavigation {
    fn drop(&mut self) {
        if let Some(pending) = &self.pending {
            pending.cancelled.store(true, Ordering::Release);
        }
    }
}

impl WorkbenchStore {
    pub fn unified_slot_revision(&self) -> u64 {
        self.session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .unified_revision
    }

    pub fn slot_revisions_snapshot(&self) -> (u64, u64, u64, u64) {
        let slots = self.session_navigation.dispatch.slots.lock().unwrap();
        (
            slots.revision,
            slots.antigravity_revision,
            slots.codex_revision,
            slots.unified_revision,
        )
    }

    pub fn activate_slot_with_revision(&mut self, slot_index: usize, revision: u64, binding: &str) {
        self.request_navigation_command(
            NavigationCommand::Slot(slot_index),
            Some(revision),
            None,
            "unified-inbox".into(),
            binding.into(),
        );
    }

    pub(super) fn rebuild_unified_inbox_table(
        &mut self,
    ) -> crate::agent_inbox_bus::MergedInboxFrame {
        let acks = self.lighting_arbiter.acknowledged_watermarks.clone();
        let pinned_slots = self
            .session_navigation
            .unified_slot_table
            .slot_table()
            .slots()
            .to_vec();
        let extra_slices: Vec<&[FourAppLiveCandidate]> = self
            .session_navigation
            .extra_inbox_feeds
            .values()
            .map(Vec::as_slice)
            .collect();
        let frame = crate::agent_inbox_bus::AgentInboxBus::merge(
            self.slot_table.candidates(),
            self.codex_slot_table.candidates(),
            &extra_slices,
            &pinned_slots,
            &acks,
        );
        self.session_navigation
            .unified_slot_table
            .update_candidates(frame.ranked_candidates.clone(), &acks);
        frame
    }

    pub(super) fn sync_active_navigation_catalog_mirror(&mut self) {
        let active = self.desired_live_session_source();
        self.session_navigation.catalog = match active {
            LiveSessionSource::Antigravity => self.session_navigation.antigravity_catalog.clone(),
            LiveSessionSource::Codex => self.session_navigation.codex_catalog.clone(),
        };
    }

    pub(super) fn refresh_navigation_revision(&mut self) {
        let ag_instance = self
            .session_navigation
            .antigravity_catalog
            .as_ref()
            .map(|c| &c.instance);
        let codex_instance = self
            .session_navigation
            .codex_catalog
            .as_ref()
            .map(|c| &c.instance);
        let ag_slots = self.slot_table.slot_table().slots();
        let codex_slots = self.codex_slot_table.slot_table().slots();
        let desired = self.desired_live_session_source();
        let (active_instance, active_slots) = match desired {
            LiveSessionSource::Antigravity => (ag_instance, ag_slots),
            LiveSessionSource::Codex => (codex_instance, codex_slots),
        };
        let unified_active = self.effective_unified_inbox();
        let unified_slots = self
            .session_navigation
            .unified_slot_table
            .slot_table()
            .slots();

        let mut current = self.session_navigation.dispatch.slots.lock().unwrap();
        let same_slice =
            |targets: &[Option<NavigationPlace>],
             slots: &[mi_model::slot_table::SlotEntry; SLOT_COUNT]| {
                targets.len() == slots.len()
                    && targets
                        .iter()
                        .zip(slots)
                        .all(|(target, slot)| target == &slot.place)
            };
        if unified_active {
            let ag_inst_changed = current.antigravity_instance.as_ref() != ag_instance;
            let codex_inst_changed = current.codex_instance.as_ref() != codex_instance;
            let unified_targets_changed = !same_slice(&current.unified_targets, unified_slots);
            let mirrored = current.unified_revision > 0
                && current.revision == current.unified_revision
                && current.antigravity_revision == current.unified_revision
                && current.codex_revision == current.unified_revision;
            if !unified_targets_changed && !ag_inst_changed && !codex_inst_changed && mirrored {
                return;
            }
            let next_rev = current
                .unified_revision
                .max(current.revision)
                .max(current.antigravity_revision)
                .max(current.codex_revision)
                + 1;
            current.unified_targets = unified_slots.iter().map(|s| s.place.clone()).collect();
            current.targets = current.unified_targets.clone();
            current.antigravity_targets = ag_slots.iter().map(|s| s.place.clone()).collect();
            current.codex_targets = codex_slots.iter().map(|s| s.place.clone()).collect();
            current.antigravity_instance = ag_instance.cloned();
            current.codex_instance = codex_instance.cloned();
            current.instance = active_instance.cloned();
            current.unified_revision = next_rev;
            current.revision = next_rev;
            current.antigravity_revision = next_rev;
            current.codex_revision = next_rev;
            current.changed_at = Instant::now();
            return;
        }
        let ag_changed = current.antigravity_instance.as_ref() != ag_instance
            || !same_slice(&current.antigravity_targets, ag_slots);
        let codex_changed = current.codex_instance.as_ref() != codex_instance
            || !same_slice(&current.codex_targets, codex_slots);
        let active_changed = current.instance.as_ref() != active_instance
            || !same_slice(&current.targets, active_slots);
        if !ag_changed && !codex_changed && !active_changed {
            return;
        }
        let now = Instant::now();
        if ag_changed {
            current.antigravity_targets = ag_slots.iter().map(|s| s.place.clone()).collect();
            current.antigravity_instance = ag_instance.cloned();
            current.antigravity_revision += 1;
        }
        if codex_changed {
            current.codex_targets = codex_slots.iter().map(|s| s.place.clone()).collect();
            current.codex_instance = codex_instance.cloned();
            current.codex_revision += 1;
        }
        if active_changed {
            current.targets = active_slots.iter().map(|s| s.place.clone()).collect();
            current.instance = active_instance.cloned();
            current.revision += 1;
        }
        current.changed_at = now;
    }

    pub(super) fn cancel_session_navigation(&mut self) {
        if let Some(pending) = &self.session_navigation.pending {
            pending.cancelled.store(true, Ordering::Release);
        }
        while self.session_navigation.intents.try_recv().is_ok() {}
        self.session_navigation.queued_intents.clear();
        let unified_active = self.effective_unified_inbox();
        let mut slots = self.session_navigation.dispatch.slots.lock().unwrap();
        if unified_active {
            let next = slots
                .unified_revision
                .max(slots.revision)
                .max(slots.antigravity_revision)
                .max(slots.codex_revision)
                + 1;
            slots.unified_revision = next;
            slots.revision = next;
            slots.antigravity_revision = next;
            slots.codex_revision = next;
        } else {
            slots.revision += 1;
            slots.antigravity_revision += 1;
            slots.codex_revision += 1;
            slots.unified_revision += 1;
        }
        slots.changed_at = Instant::now();
    }

    fn cancel_session_navigation_for_source(&mut self, source: LiveSessionSource) {
        if let Some(pending) = &self.session_navigation.pending {
            let pending_source = SessionNavigation::source_for_place(&pending.place)
                .or_else(|| pending.instance.as_ref().map(CatalogInstance::source));
            if pending_source == Some(source) {
                pending.cancelled.store(true, Ordering::Release);
            }
        }
        while let Ok(intent) = self.session_navigation.intents.try_recv() {
            self.session_navigation.queued_intents.push_back(intent);
        }
        self.session_navigation
            .queued_intents
            .retain(|intent| intent.source != Some(source));
        let desired = self.desired_live_session_source();
        let unified_active = self.effective_unified_inbox();
        let mut slots = self.session_navigation.dispatch.slots.lock().unwrap();
        if unified_active {
            let next = slots
                .unified_revision
                .max(slots.revision)
                .max(slots.antigravity_revision)
                .max(slots.codex_revision)
                + 1;
            slots.unified_revision = next;
            slots.revision = next;
            slots.antigravity_revision = next;
            slots.codex_revision = next;
        } else {
            match source {
                LiveSessionSource::Antigravity => slots.antigravity_revision += 1,
                LiveSessionSource::Codex => slots.codex_revision += 1,
            }
            if desired == source {
                slots.revision += 1;
            }
            slots.unified_revision += 1;
        }
        slots.changed_at = Instant::now();
    }

    fn navigation_input_valid(&self, lease: &NavigationInputLease) -> bool {
        if !self.document_store.host_execution_enabled() {
            return false;
        }
        match lease {
            NavigationInputLease::SixLayer(generation, admission) => {
                self.six_layer_running.as_ref().is_some_and(|r| {
                    r.receiver.generation() == generation
                        && r.receiver.failure().is_none()
                        && r.admits_navigation(*admission)
                })
            }
            NavigationInputLease::Vendor(id) => self
                .device_session
                .as_ref()
                .is_some_and(|s| s.id == *id && !s.is_disconnected()),
        }
    }

    pub(super) fn cancel_physical_session_navigation(&mut self) {
        if let Some(pending) = &self.session_navigation.pending {
            if pending.input_generation.is_some() {
                pending.cancelled.store(true, Ordering::Release);
            }
        }
        while self.session_navigation.intents.try_recv().is_ok() {}
        self.session_navigation.queued_intents.clear();
        let unified_active = self.effective_unified_inbox();
        let mut slots = self.session_navigation.dispatch.slots.lock().unwrap();
        if unified_active {
            let next = slots
                .unified_revision
                .max(slots.revision)
                .max(slots.antigravity_revision)
                .max(slots.codex_revision)
                + 1;
            slots.unified_revision = next;
            slots.revision = next;
            slots.antigravity_revision = next;
            slots.codex_revision = next;
        } else {
            slots.revision += 1;
            slots.antigravity_revision += 1;
            slots.codex_revision += 1;
            slots.unified_revision += 1;
        }
        slots.changed_at = Instant::now();
    }

    pub(super) fn navigation_foreground_changed(&mut self, bundle: Option<&str>) {
        if self.document_store.locked_profile_id().is_some()
            || self.foreground_bundle_id.as_deref() == bundle
            || (self.effective_unified_inbox() && self.session_navigation.pending.is_none())
        {
            return;
        }
        let expected = self
            .session_navigation
            .pending
            .as_ref()
            .is_some_and(|p| Some(bundle_id_for_place(&p.place)) == bundle);
        if !expected {
            self.cancel_session_navigation();
        }
    }

    #[cfg(test)]
    pub(super) fn update_navigation_catalog(&mut self, catalog: Option<NavigationCatalog>) {
        let source = catalog
            .as_ref()
            .map(|c| c.instance.source())
            .unwrap_or_else(|| self.desired_live_session_source());
        self.update_navigation_catalog_for_source(source, catalog);
    }

    pub(super) fn update_navigation_catalog_for_source(
        &mut self,
        source: LiveSessionSource,
        catalog: Option<NavigationCatalog>,
    ) {
        let changed_instance = self
            .session_navigation
            .catalog_for_source(source)
            .map(|c| &c.instance)
            != catalog.as_ref().map(|c| &c.instance);
        if changed_instance {
            self.cancel_session_navigation_for_source(source);
        }
        let mut ack_changed = false;
        if let Some((place, watermark)) = catalog
            .as_ref()
            .and_then(|c| c.frontmost_acknowledged.as_ref())
        {
            let target_in_flight = self
                .session_navigation
                .pending
                .as_ref()
                .is_some_and(|p| &p.place == place);
            if !target_in_flight
                && !watermark.is_empty()
                && self
                    .lighting_arbiter
                    .acknowledged_watermarks
                    .get(&place.target_id())
                    != Some(watermark)
            {
                self.lighting_arbiter
                    .acknowledge_slot(place, watermark.clone());
                ack_changed = true;
            }
        }
        let acks_for_sort = self.lighting_arbiter.acknowledged_watermarks.clone();
        let candidates = catalog.as_ref().map(|c| {
            let mut ordered = c.candidates.clone();
            ordered.sort_by(|a, b| {
                a.effective_kind(&acks_for_sort)
                    .cmp(&b.effective_kind(&acks_for_sort))
                    .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
                    .then_with(|| a.place.target_id().cmp(&b.place.target_id()))
            });
            let pinned_slots = self.slot_table_for_source(source).slot_table().slots();
            ordered
                .into_iter()
                .enumerate()
                .filter(|(index, candidate)| {
                    *index < 24
                        || pinned_slots.iter().any(|slot| {
                            slot.mode == mi_model::slot_table::SlotMode::Pinned
                                && slot.place.as_ref() == Some(&candidate.place)
                        })
                })
                .map(|(_, candidate)| candidate)
                .collect::<Vec<_>>()
        });
        match source {
            LiveSessionSource::Antigravity => self.session_navigation.antigravity_catalog = catalog,
            LiveSessionSource::Codex => self.session_navigation.codex_catalog = catalog,
        }
        self.sync_active_navigation_catalog_mirror();
        if let Some(candidates) = candidates {
            if self.slot_table_for_source(source).candidates() != candidates.as_slice() {
                self.ingest_candidates_for_source(source, candidates);
            } else if ack_changed {
                let acks = self.lighting_arbiter.acknowledged_watermarks.clone();
                self.slot_table_for_source_mut(source)
                    .refresh_with_watermarks(&acks);
                if self.effective_unified_inbox() {
                    self.rebuild_unified_inbox_table();
                    self.sync_six_layer_routing_context();
                }
                self.refresh_navigation_revision();
                self.refresh_four_app_lighting();
                self.commit_runtime_update();
            } else {
                self.refresh_navigation_revision();
            }
        } else if !self.slot_table_for_source(source).candidates().is_empty()
            || self
                .slot_table_for_source(source)
                .slot_table()
                .slots()
                .iter()
                .any(|s| s.place.is_some() && s.mode != mi_model::slot_table::SlotMode::Pinned)
        {
            self.ingest_candidates_for_source(source, Vec::new());
        } else if ack_changed {
            let acks = self.lighting_arbiter.acknowledged_watermarks.clone();
            self.slot_table_for_source_mut(source)
                .refresh_with_watermarks(&acks);
            if self.effective_unified_inbox() {
                self.rebuild_unified_inbox_table();
                self.sync_six_layer_routing_context();
            }
            self.refresh_navigation_revision();
            self.refresh_four_app_lighting();
            self.commit_runtime_update();
        } else {
            self.refresh_navigation_revision();
        }
    }

    fn navigation_available(&self, place: &NavigationPlace) -> bool {
        if matches!(place, NavigationPlace::App { .. }) {
            return self.app_cache.resolve(bundle_id_for_place(place)).installed;
        }
        self.session_navigation
            .catalog_for_place(place)
            .is_some_and(|c| {
                !self.live_heartbeats.expired(c, false)
                    && matches!(
                        place,
                        NavigationPlace::Antigravity { .. } | NavigationPlace::Codex { .. }
                    )
                    && c.candidates.iter().any(|row| &row.place == place)
            })
    }

    pub(super) fn request_navigation_command(
        &mut self,
        command: NavigationCommand,
        revision: Option<u64>,
        input_generation: Option<NavigationInputLease>,
        profile: String,
        binding: String,
    ) {
        self.request_navigation_command_with_commit(
            command,
            revision,
            input_generation,
            profile,
            binding,
            true,
        );
    }

    pub(super) fn request_navigation_command_with_commit(
        &mut self,
        command: NavigationCommand,
        revision: Option<u64>,
        input_generation: Option<NavigationInputLease>,
        profile: String,
        binding: String,
        commit: bool,
    ) {
        self.request_navigation_command_for_source_with_commit(NavigationCommandRequest {
            command,
            intent_source: None,
            revision,
            input_generation,
            profile,
            binding,
            commit,
        });
    }

    pub(super) fn request_navigation_command_for_source_with_commit(
        &mut self,
        req: NavigationCommandRequest,
    ) {
        let NavigationCommandRequest {
            command,
            intent_source,
            revision,
            input_generation,
            profile,
            binding,
            commit,
        } = req;
        let unified_active = self.effective_unified_inbox();
        let target_source = intent_source.unwrap_or_else(|| self.source_for_profile_id(&profile));
        if !matches!(
            command,
            NavigationCommand::Back | NavigationCommand::Forward
        ) && revision.is_some_and(|rev| {
            let slots = self.session_navigation.dispatch.slots.lock().unwrap();
            let expected = if unified_active {
                slots.unified_revision
            } else {
                match intent_source {
                    Some(src) => slots.revision_for_source(src),
                    None => slots.revision,
                }
            };
            rev != expected
        }) {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_slots_changed",
                commit,
            );
            return;
        }
        let mut history = self.navigation_history.clone();
        let place = match command {
            NavigationCommand::Slot(index) if unified_active => self
                .session_navigation
                .unified_slot_table
                .slot_table()
                .slots()
                .get(index)
                .and_then(|s| s.place.clone()),
            NavigationCommand::Slot(index) => self
                .slot_table_for_source(target_source)
                .slot_table()
                .slots()
                .get(index)
                .and_then(|s| s.place.clone())
                .or_else(|| {
                    if self.config.isolated || target_source == LiveSessionSource::Codex {
                        return None;
                    }
                    let agent = self.projection_inputs().active_canonical_agent()?;
                    match agent {
                        CanonicalAgent::Antigravity
                        | CanonicalAgent::DeepseekHarness
                        | CanonicalAgent::Rex
                        | CanonicalAgent::Cursor => {
                            Some(NavigationPlace::app(agent.bundle_id().to_string()))
                        }
                        _ => None,
                    }
                }),
            NavigationCommand::Back => history.back(|p| self.navigation_available(p)),
            NavigationCommand::Forward => history.forward(|p| self.navigation_available(p)),
        };
        let Some(place) = place else {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_target_unavailable",
                commit,
            );
            return;
        };
        if unified_active && matches!(command, NavigationCommand::Slot(_)) {
            if self.session_navigation.pending.is_some() {
                self.navigation_rejected_with_commit(
                    &profile,
                    &binding,
                    "blocked:session_navigation_busy",
                    commit,
                );
                return;
            }
            if input_generation
                .as_ref()
                .is_some_and(|lease| !self.navigation_input_valid(lease))
            {
                self.navigation_rejected_with_commit(
                    &profile,
                    &binding,
                    "blocked:session_input_retired",
                    commit,
                );
                return;
            }
            if self.live_executor.has_unconfirmed_cleanup() {
                self.navigation_rejected_with_commit(
                    &profile,
                    &binding,
                    self.live_executor
                        .cleanup_reason()
                        .unwrap_or("宿主动作清理未确认"),
                    commit,
                );
                return;
            }
            let target_agent = crate::session_strip::agent_for_place(&place);
            self.session_navigation
                .unified_slot_table
                .set_intent_bound_agent(Some(target_agent));
            self.sync_six_layer_routing_context();
            self.cancel_encoder_model_picker();
        }
        if matches!(command, NavigationCommand::Slot(_)) {
            history.visit(place.clone());
        }
        self.begin_session_navigation_with_commit(
            place,
            history,
            input_generation,
            profile,
            binding,
            commit,
        );
    }

    pub(super) fn request_session_navigation(&mut self, place: NavigationPlace) {
        if self.effective_unified_inbox() {
            let target_agent = crate::session_strip::agent_for_place(&place);
            self.session_navigation
                .unified_slot_table
                .set_intent_bound_agent(Some(target_agent));
            self.sync_six_layer_routing_context();
            self.cancel_encoder_model_picker();
        }
        let mut history = self.navigation_history.clone();
        history.visit(place.clone());
        self.begin_session_navigation_with_commit(
            place,
            history,
            None,
            "workbench".into(),
            "session-strip".into(),
            true,
        );
    }

    fn navigation_rejected_with_commit(
        &mut self,
        profile: &str,
        binding: &str,
        detail: &str,
        commit: bool,
    ) {
        let localized =
            crate::i18n::localize_managed_error_detail(detail, mi_model::ResolvedLocale::ZhHans);
        self.status_message = format!("会话未切换 · {localized}");
        let receipt = navigation_receipt(profile, binding, "", "blocked", detail);
        self.update_host_caution_from_receipt(&receipt, self.update_now);
        self.record_host_action_receipt(receipt);
        if commit {
            self.commit_runtime_update();
        }
    }

    fn begin_session_navigation_with_commit(
        &mut self,
        place: NavigationPlace,
        history: NavigationHistory,
        input_generation: Option<NavigationInputLease>,
        profile: String,
        binding: String,
        commit: bool,
    ) {
        if self.config.isolated && !self.has_navigation_test_worker() {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:isolated_navigation_unavailable",
                commit,
            );
            return;
        }
        if self.session_navigation.pending.is_some() {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_navigation_busy",
                commit,
            );
            return;
        }
        if !self.navigation_available(&place) {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_target_stale_or_unsupported",
                commit,
            );
            return;
        }
        if input_generation
            .as_ref()
            .is_some_and(|lease| !self.navigation_input_valid(lease))
        {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                "blocked:session_input_retired",
                commit,
            );
            return;
        }
        if self.live_executor.has_unconfirmed_cleanup() {
            self.navigation_rejected_with_commit(
                &profile,
                &binding,
                self.live_executor
                    .cleanup_reason()
                    .unwrap_or("宿主动作清理未确认"),
                commit,
            );
            return;
        }
        let target_catalog = self.session_navigation.catalog_for_place(&place);
        let watermark = target_catalog
            .and_then(|catalog| catalog.candidates.iter().find(|row| row.place == place))
            .map(|c| c.watermark.clone())
            .unwrap_or_default();
        let instance = target_catalog.map(|c| c.instance.clone());
        let project_id = match &place {
            NavigationPlace::Antigravity {
                conversation_id, ..
            } => target_catalog
                .and_then(|c| c.project_ids.get(conversation_id))
                .cloned(),
            _ => None,
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        let (tx, result) = mpsc::sync_channel(1);
        self.session_navigation.pending = Some(PendingNavigation {
            place: place.clone(),
            acknowledged_at_request: self
                .lighting_arbiter
                .acknowledged_watermarks
                .get(&place.target_id())
                .cloned(),
            watermark,
            instance: instance.clone(),
            history,
            history_base: self.navigation_history.clone(),
            input_generation,
            cancelled: cancelled.clone(),
            result,
            profile,
            binding,
        });
        #[cfg(test)]
        if let Some(worker) = self.session_navigation.test_worker.take() {
            worker(place, tx);
            return;
        }
        let executor = Arc::clone(&self.live_executor);
        let wake_inbox = self.hardware_event_tx.clone();
        std::thread::spawn(move || {
            let result = executor.with_serialized_host_effect(
                || !cancelled.load(Ordering::Acquire),
                |driver| {
                    execute_navigation(
                        driver,
                        &place,
                        instance.as_ref(),
                        project_id.as_deref(),
                        &cancelled,
                    )
                    .map(|()| place.clone())
                },
            );
            let _ = tx.send(result);
            wake_inbox.notify_wake();
        });
        self.status_message = "正在切换会话，等待目标回读…".into();
        if commit {
            self.commit_runtime_update();
        }
    }

    fn has_navigation_test_worker(&self) -> bool {
        #[cfg(test)]
        {
            self.session_navigation.test_worker.is_some()
        }
        #[cfg(not(test))]
        {
            false
        }
    }

    #[cfg(test)]
    pub(super) fn poll_session_navigation(&mut self) -> bool {
        self.poll_session_navigation_with_commit(true)
    }

    pub(super) fn poll_session_navigation_with_commit(&mut self, commit: bool) -> bool {
        let mut dirty = false;
        for source in [LiveSessionSource::Antigravity, LiveSessionSource::Codex] {
            if self
                .session_navigation
                .catalog_for_source(source)
                .is_some_and(|c| self.live_heartbeats.expired(c, true))
            {
                self.update_navigation_catalog_for_source(source, None);
                dirty = true;
            }
        }
        while let Ok(intent) = self.session_navigation.intents.try_recv() {
            self.session_navigation.queued_intents.push_back(intent);
        }
        let intents: Vec<_> = std::mem::take(&mut self.session_navigation.queued_intents)
            .into_iter()
            .collect();
        for intent in intents {
            let current_input = self.six_layer_running.as_ref().is_some_and(|r| {
                r.receiver.generation() == intent.input_generation
                    && r.receiver.failure().is_none()
                    && r.admits_navigation(intent.admission)
            });
            if current_input
                && intent.received_at.elapsed() < Duration::from_secs(2)
                && self.system_lifecycle == SystemLifecycle::Awake
            {
                self.request_navigation_command_for_source_with_commit(NavigationCommandRequest {
                    command: intent.command,
                    intent_source: intent.source,
                    revision: Some(intent.revision),
                    input_generation: Some(NavigationInputLease::SixLayer(
                        intent.input_generation,
                        intent.admission,
                    )),
                    profile: intent.profile,
                    binding: intent.binding,
                    commit: false,
                });
                dirty = true;
            }
        }
        let invalid_input = self
            .session_navigation
            .pending
            .as_ref()
            .and_then(|p| p.input_generation.as_ref())
            .is_some_and(|lease| !self.navigation_input_valid(lease));
        if invalid_input {
            self.cancel_session_navigation();
            dirty = true;
        }
        let result =
            self.session_navigation
                .pending
                .as_ref()
                .and_then(|p| match p.result.try_recv() {
                    Ok(result) => Some(result),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Some(Err("unconfirmed:session_worker_ended".into()))
                    }
                    Err(mpsc::TryRecvError::Empty) => None,
                });
        if let Some(result) = result {
            let pending = self.session_navigation.pending.take().unwrap();
            let current_instance = self
                .session_navigation
                .catalog_for_place(&pending.place)
                .map(|c| &c.instance);
            let confirmed = self.navigation_history == pending.history_base
                && !pending.cancelled.load(Ordering::Acquire)
                && self.system_lifecycle == SystemLifecycle::Awake
                && result
                    .as_ref()
                    .is_ok_and(|selected| selected == &pending.place)
                && (matches!(pending.place, NavigationPlace::App { .. })
                    || (current_instance == pending.instance.as_ref()
                        && self.navigation_available(&pending.place)));
            let (outcome, detail) = if confirmed {
                if !pending.watermark.is_empty()
                    && self
                        .lighting_arbiter
                        .acknowledged_watermarks
                        .get(&pending.place.target_id())
                        == pending.acknowledged_at_request.as_ref()
                {
                    self.lighting_arbiter
                        .acknowledge_slot(&pending.place, pending.watermark);
                }
                self.navigation_history = pending.history;
                let acks = self.lighting_arbiter.acknowledged_watermarks.clone();
                self.slot_table.refresh_with_watermarks(&acks);
                self.codex_slot_table.refresh_with_watermarks(&acks);
                if self.effective_unified_inbox() {
                    self.rebuild_unified_inbox_table();
                    self.sync_six_layer_routing_context();
                }
                self.refresh_navigation_revision();
                self.refresh_four_app_lighting();
                (
                    if self.config.isolated {
                        "simulated"
                    } else {
                        "executed"
                    },
                    "session_selection_confirmed".to_string(),
                )
            } else {
                (
                    "unconfirmed",
                    result
                        .err()
                        .unwrap_or_else(|| "session_navigation_retired".into()),
                )
            };
            let localized = crate::i18n::localize_managed_error_detail(
                &detail,
                mi_model::ResolvedLocale::ZhHans,
            );
            self.status_message = format!(
                "{} · {localized}",
                if confirmed {
                    "已切换会话"
                } else {
                    "会话未确认"
                }
            );
            let receipt = navigation_receipt(
                &pending.profile,
                &pending.binding,
                &pending.place.target_id(),
                outcome,
                &detail,
            );
            self.update_host_caution_from_receipt(&receipt, self.update_now);
            self.record_host_action_receipt(receipt);
            dirty = true;
        }
        if dirty && commit {
            self.commit_runtime_update();
            return false;
        }
        dirty
    }
}

fn navigation_receipt(
    profile: &str,
    binding: &str,
    target: &str,
    outcome: &str,
    detail: &str,
) -> HostActionReceipt {
    HostActionReceipt {
        action_type: "session_navigation".into(),
        profile_id: profile.into(),
        binding_id: binding.into(),
        target: target.into(),
        outcome: outcome.into(),
        detail: detail.into(),
        text_byte_len: None,
        timestamp_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
    }
}

fn execute_navigation(
    driver: &impl HostOsDriver,
    place: &NavigationPlace,
    instance: Option<&CatalogInstance>,
    project_id: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("blocked:session_navigation_retired".into());
    }
    match place {
        NavigationPlace::App { bundle_id } => driver.open_application(bundle_id),
        NavigationPlace::Antigravity {
            conversation_id,
            workspace_path,
        } => {
            let Some(CatalogInstance::Antigravity(instance)) = instance else {
                return Err("blocked:session_catalog_unavailable".into());
            };
            let validate = || {
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                let catalog = poll_antigravity_daemon_candidates_with_frontmost(
                    &mut BTreeSet::new(),
                    &mut BTreeMap::new(),
                    false,
                )
                .ok_or("blocked:session_catalog_unavailable")?;
                if catalog.instance != CatalogInstance::Antigravity(instance.clone())
                    || !catalog.candidates.iter().any(|row| &row.place == place)
                {
                    return Err("blocked:session_instance_or_workspace_changed".into());
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                Ok(())
            };
            if !driver
                .frontmost_bundle_id()
                .is_some_and(|front| front.eq_ignore_ascii_case("com.google.antigravity"))
            {
                validate()?;
                driver.open_application("com.google.antigravity")?;
            }
            mi_macos::session_navigation::navigate_antigravity_session_for_ports(
                instance.pid,
                instance.ui_ports(),
                conversation_id,
                workspace_path,
                project_id,
                validate,
                || !cancelled.load(Ordering::Acquire),
            )
        }
        NavigationPlace::Codex {
            thread_id, host_id, ..
        } => {
            let _ = driver;
            let Some(CatalogInstance::Codex { codex_home }) = instance else {
                return Err("blocked:session_catalog_unavailable".into());
            };
            let validate = || {
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                let observations = mi_macos::observe_codex_threads(codex_home, 64)
                    .map_err(|err| format!("blocked:session_catalog_unavailable:{err}"))?;
                let catalog = codex_observations_to_catalog(codex_home.clone(), &observations);
                if !catalog.candidates.iter().any(|row| &row.place == place) {
                    return Err("blocked:session_instance_or_workspace_changed".into());
                }
                if cancelled.load(Ordering::Acquire) {
                    return Err("blocked:session_navigation_retired".into());
                }
                Ok(())
            };
            mi_macos::navigate_codex_session(codex_home, thread_id, host_id, validate, || {
                !cancelled.load(Ordering::Acquire)
            })
        }
        _ => Err("blocked:session_navigation_unsupported".into()),
    }
}

pub(super) fn normalize_workspace_path(raw: &str) -> Option<String> {
    let Some(raw) = raw.strip_prefix("file://") else {
        return (raw.starts_with('/') && !raw.contains('\0')).then(|| raw.to_string());
    };
    let mut decoded = Vec::new();
    let bytes = raw.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let path = String::from_utf8(decoded).ok()?;
    (path.starts_with('/') && !path.contains('\0')).then_some(path)
}

#[cfg(test)]
pub(super) fn workspace_from_summary(summary: &Value) -> Option<String> {
    let metadata = summary.get("trajectoryMetadata");
    let mut workspaces = BTreeSet::new();
    for source in [
        summary.get("workspaces"),
        metadata.and_then(|m| m.get("workspaces")),
    ]
    .into_iter()
    .flatten()
    {
        for workspace in source.as_array()? {
            let fields: Vec<_> = ["workspaceFolderAbsolutePath", "workspaceFolderAbsoluteUri"]
                .into_iter()
                .filter_map(|key| workspace.get(key).and_then(Value::as_str))
                .collect();
            if fields.is_empty() {
                return None;
            }
            for raw in fields {
                workspaces.insert(normalize_workspace_path(raw)?);
            }
        }
    }
    if let Some(uris) = metadata.and_then(|m| m.get("workspaceUris")) {
        for uri in uris.as_array()? {
            workspaces.insert(normalize_workspace_path(uri.as_str()?)?);
        }
    }
    if workspaces.len() == 1 {
        workspaces.into_iter().next()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::antigravity_daemon::poll_antigravity_daemon_candidates;

    fn candidate(id: &str, watermark: &str) -> FourAppLiveCandidate {
        FourAppLiveCandidate {
            place: NavigationPlace::antigravity(id, "/workspace"),
            title: id.into(),
            phase: FourAppSessionKind::BlueDotCompleted,
            watermark: watermark.into(),
            last_modified_ms: 5000,
            last_user_view_ms: 0,
            updated_at_ms: 5000,
            status_detail: None,
        }
    }
    fn catalog(candidates: Vec<FourAppLiveCandidate>, hub: &str) -> NavigationCatalog {
        NavigationCatalog {
            instance: CatalogInstance::Antigravity(AntigravityInstance {
                hub: hub.into(),
                pid: 1,
                ui_port: 12,
                http_port: 13,
            }),
            observed_at: Instant::now(),
            candidates,
            project_ids: BTreeMap::new(),
            frontmost_acknowledged: None,
        }
    }
    fn store() -> (tempfile::TempDir, WorkbenchStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        (dir, store)
    }
    fn worker(
        store: &mut WorkbenchStore,
    ) -> mpsc::Receiver<(
        NavigationPlace,
        mpsc::SyncSender<Result<NavigationPlace, String>>,
    )> {
        let (tx, rx) = mpsc::channel();
        store.session_navigation.test_worker = Some(Box::new(move |place, reply| {
            tx.send((place, reply)).unwrap();
        }));
        rx
    }

    #[test]
    fn failed_observation_expires_and_recovery_republishes_identical_rows() {
        use super::super::antigravity_daemon::{CatalogEmission, LiveCatalogEmitter};
        let (_dir, mut store) = store();
        let mut emitter = LiveCatalogEmitter::default();
        let source = LiveSessionSource::Antigravity;
        let tx = store.hardware_event_tx.clone();
        let row = candidate("old", "wm");
        let mut ag = catalog(vec![row.clone()], "hub");
        ag.observed_at -= ANTIGRAVITY_CATALOG_TTL + Duration::from_secs(2);
        store.live_heartbeats = Arc::new(LiveHeartbeats::new(ag.observed_at));
        let beats = store.live_heartbeats.clone();
        emitter
            .publish(&tx, &beats, source, 0, Some(ag.clone()), true)
            .unwrap();
        for event in tx.take_batch() {
            store.handle_hardware_loop_event(event, Instant::now());
        }
        ag.observed_at = Instant::now();
        emitter
            .publish(&tx, &beats, source, 0, Some(ag.clone()), false)
            .unwrap();
        store.poll_session_navigation();
        assert!(store
            .session_navigation
            .catalog_for_source(source)
            .is_none());
        assert_eq!(
            emitter
                .publish(&tx, &beats, source, 0, Some(ag), true)
                .unwrap(),
            CatalogEmission::Republish
        );
        for event in tx.take_batch() {
            store.handle_hardware_loop_event(event, Instant::now());
        }
        assert!(store.navigation_available(&row.place));
    }

    #[test]
    fn live_heartbeats_cannot_revive_expired_rows_while_replacement_is_queued() {
        use super::super::antigravity_daemon::LiveCatalogEmitter;
        let (_dir, mut store) = store();
        let mut emitter = LiveCatalogEmitter::default();
        let source = LiveSessionSource::Antigravity;
        let tx = store.hardware_event_tx.clone();
        let beats = store.live_heartbeats.clone();
        let row = candidate("old", "wm");
        let mut old = catalog(vec![row.clone()], "hub");
        old.observed_at -= ANTIGRAVITY_CATALOG_TTL + Duration::from_secs(2);
        store.update_navigation_catalog_for_source(source, Some(old));
        let mut new = catalog(vec![], "hub");
        for _ in 0..2 {
            new.observed_at = Instant::now();
            emitter
                .publish(&tx, &beats, source, 0, Some(new.clone()), true)
                .unwrap();
        }
        assert!(!store.navigation_available(&row.place));
    }

    #[test]
    fn live_heartbeats_keep_only_successfully_observed_sources_fresh_without_wakes() {
        use super::super::antigravity_daemon::LiveCatalogEmitter;
        let (_dir, mut store) = store();
        let wakes = Arc::new(AtomicU64::new(0));
        let count = wakes.clone();
        store.set_wake_callback(Some(Arc::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
        })));
        let tx = store.hardware_event_tx.clone();
        store.live_heartbeats = Arc::new(LiveHeartbeats::new(
            Instant::now() - ANTIGRAVITY_CATALOG_TTL - Duration::from_secs(5),
        ));
        let beats = store.live_heartbeats.clone();
        let mut emitter = LiveCatalogEmitter::default();
        let source = LiveSessionSource::Antigravity;
        let row = candidate("live", "wm");
        let mut ag = catalog(vec![row.clone()], "hub");
        ag.observed_at -= ANTIGRAVITY_CATALOG_TTL + Duration::from_secs(2);
        emitter
            .publish(&tx, &beats, source, 0, Some(ag.clone()), true)
            .unwrap();
        assert_eq!(wakes.swap(0, Ordering::Relaxed), 1);
        for event in tx.take_batch() {
            store.handle_hardware_loop_event(event, Instant::now());
        }
        let mut codex = catalog(vec![], "unused");
        codex.instance = CatalogInstance::Codex {
            codex_home: "/tmp/codex".into(),
        };
        codex.observed_at = Instant::now() - CODEX_CATALOG_TTL - Duration::from_secs(2);
        store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex));
        assert!(!store.navigation_available(&row.place));
        for _ in 0..3 {
            ag.observed_at += Duration::from_secs(16);
            emitter
                .publish(&tx, &beats, source, 0, Some(ag.clone()), true)
                .unwrap();
        }
        assert!(store.navigation_available(&row.place));
        store.poll_session_navigation();
        assert!(store.navigation_available(&row.place));
        assert!(store.session_navigation.codex_catalog.is_none());
        assert!(tx.take_batch().is_empty());
        assert_eq!(wakes.load(Ordering::Relaxed), 0);

        store.system_will_sleep();
        assert!(!store.navigation_available(&row.place));
        store.system_did_wake();
        let deadline = Instant::now() + Duration::from_secs(3);
        while store.system_lifecycle != SystemLifecycle::Awake {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
            store.poll_workspace_lifecycle();
        }
        assert!(!store.navigation_available(&row.place));
        let epoch = store.lifecycle_epoch.load(Ordering::Acquire);
        emitter
            .publish(&tx, &beats, source, epoch, Some(ag), true)
            .unwrap();
        let events = tx.take_batch();
        assert_eq!(events.len(), 1);
        for event in events {
            store.handle_hardware_loop_event(event, Instant::now());
        }
        assert!(store.navigation_available(&row.place));
    }

    #[test]
    fn empty_stale_pinned_and_expired_catalog_never_acknowledge_or_visit() {
        let (_dir, mut store) = store();
        worker(&mut store);
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        let row = candidate("old", "wm");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
        store
            .dispatch_session_strip_action(SessionStripAction::TogglePinSlot(0))
            .unwrap();
        store.update_navigation_catalog(Some(catalog(vec![], "hub")));
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        assert_eq!(
            store.slot_table.slot_table().slots()[0].place,
            Some(row.place.clone())
        );
        store.update_navigation_catalog(Some(catalog(vec![row], "hub")));
        store
            .session_navigation
            .catalog
            .as_mut()
            .unwrap()
            .observed_at = Instant::now() - ANTIGRAVITY_CATALOG_TTL - Duration::from_secs(1);
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        assert!(store.navigation_history.is_empty());
        assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
        assert!(store.session_navigation.pending.is_none());
    }

    #[test]
    fn confirmation_commits_original_target_and_watermark_once_even_if_slot_changes() {
        let (_dir, mut store) = store();
        let original = candidate("original", "wm1");
        store.update_navigation_catalog(Some(catalog(vec![original.clone()], "hub")));
        let rx = worker(&mut store);
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        assert!(store.navigation_history.is_empty());
        assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
        let (requested, reply) = rx.recv().unwrap();
        assert_eq!(requested, original.place);
        let mut newer = candidate("original", "wm2");
        newer.updated_at_ms = 6000;
        let mut replacement = candidate("replacement", "other");
        replacement.updated_at_ms = 7000;
        store.update_navigation_catalog(Some(catalog(vec![replacement.clone(), newer], "hub")));
        assert_eq!(
            store.slot_table.slot_table().slots()[0].place,
            Some(replacement.place)
        );
        reply.send(Ok(requested.clone())).unwrap();
        store.poll_session_navigation();
        store.poll_session_navigation();
        assert_eq!(
            store.navigation_history.entries(),
            std::slice::from_ref(&requested)
        );
        assert_eq!(
            store.lighting_arbiter.acknowledged_watermarks[&requested.target_id()],
            "wm1"
        );
        assert!(store
            .slot_table
            .find_candidate(&requested)
            .unwrap()
            .is_unread_blue_dot(&store.lighting_arbiter.acknowledged_watermarks));
        assert_eq!(
            store
                .dispatched_receipts
                .iter()
                .filter(|r| r.detail == "session_selection_confirmed")
                .count(),
            1
        );
    }

    #[test]
    fn rejected_mismatched_disconnected_and_replaced_results_preserve_history() {
        for failure in 0..5 {
            let (_dir, mut store) = store();
            let row = candidate("wanted", "wm");
            store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
            let prior = NavigationPlace::app("prior.app");
            store.navigation_history.visit(prior.clone());
            let rx = worker(&mut store);
            store
                .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
                .unwrap();
            let (requested, reply) = rx.recv().unwrap();
            match failure {
                0 => reply.send(Err("rejected".into())).unwrap(),
                1 => reply
                    .send(Ok(NavigationPlace::antigravity(
                        "wanted",
                        "/other-workspace",
                    )))
                    .unwrap(),
                2 => drop(reply),
                3 => {
                    store.update_navigation_catalog(Some(catalog(vec![row], "replacement")));
                    reply.send(Ok(requested)).unwrap();
                }
                _ => {
                    store.foreground_changed(Some("other.app"));
                    reply.send(Ok(requested)).unwrap();
                }
            }
            store.poll_session_navigation();
            assert_eq!(store.navigation_history.current(), Some(&prior));
            assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
            assert!(store.session_navigation.pending.is_none());
        }
    }

    #[test]
    fn history_cursor_moves_only_after_confirmation_and_keeps_forward_branch() {
        let (_dir, mut store) = store();
        let a = candidate("a", "a1");
        let b = candidate("b", "b1");
        store.update_navigation_catalog(Some(catalog(vec![a.clone(), b.clone()], "hub")));
        store.navigation_history.visit(a.place.clone());
        store.navigation_history.visit(b.place.clone());
        for succeeds in [false, true] {
            let rx = worker(&mut store);
            store.request_navigation_command(
                NavigationCommand::Back,
                None,
                None,
                "test".into(),
                "back".into(),
            );
            assert_eq!(store.navigation_history.current(), Some(&b.place));
            let (requested, tx) = rx.recv().unwrap();
            assert_eq!(requested, a.place);
            tx.send(if succeeds {
                Ok(requested)
            } else {
                Err("rejected".into())
            })
            .unwrap();
            store.poll_session_navigation();
        }
        assert_eq!(store.navigation_history.current(), Some(&a.place));
        assert!(store.navigation_history.can_go_forward(|_| true));
        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Forward,
            None,
            None,
            "test".into(),
            "forward".into(),
        );
        let (requested, tx) = rx.recv().unwrap();
        tx.send(Ok(requested)).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&b.place));
        assert_eq!(store.navigation_history.len(), 2);
    }

    #[test]
    fn queued_revision_cannot_retarget_and_sleep_discards_late_success() {
        let (_dir, mut store) = store();
        let row = candidate("a", "a1");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
        let revision = store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .revision;
        store.update_navigation_catalog(Some(catalog(
            vec![candidate("b", "b1"), row.clone()],
            "hub",
        )));
        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            Some(revision),
            None,
            "test".into(),
            "AG00".into(),
        );
        assert!(rx.try_recv().is_err());
        store.request_session_navigation(row.place.clone());
        let (_, tx) = rx.recv().unwrap();
        store.system_will_sleep();
        tx.send(Ok(row.place)).unwrap();
        store.poll_session_navigation();
        assert!(store.navigation_history.is_empty());
        assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
    }

    #[test]
    fn full_catalog_keeps_selection_identity_beyond_the_recent_display_limit() {
        let (_dir, mut store) = store();
        let candidates: Vec<_> = (0..30)
            .map(|index| candidate(&format!("c{index:02}"), "wm"))
            .collect();
        let older = candidates[25].clone();
        store.update_navigation_catalog(Some(catalog(candidates.clone(), "hub")));
        assert_eq!(
            store
                .session_navigation
                .catalog
                .as_ref()
                .unwrap()
                .candidates
                .len(),
            30
        );
        assert_eq!(store.slot_table.candidates().len(), 24);
        assert!(store.navigation_available(&older.place));
        store
            .slot_table
            .pin_slot(0, older.place.clone(), older.title, 5000, &BTreeMap::new())
            .unwrap();
        store.update_navigation_catalog(Some(catalog(candidates, "hub")));
        assert!(store.slot_table.find_candidate(&older.place).is_some());
    }

    #[test]
    fn workspace_identity_requires_one_consistent_path_across_catalog_fields() {
        let row = json!({"workspaces": [{"workspaceFolderAbsolutePath": "/work space"}], "trajectoryMetadata": {"workspaceUris": ["file:///work%20space"]}});
        assert_eq!(workspace_from_summary(&row).as_deref(), Some("/work space"));
        assert_eq!(
            workspace_from_summary(
                &json!({"trajectoryMetadata": {"workspaceUris": ["file:///workspace"]}})
            )
            .as_deref(),
            Some("/workspace")
        );
        for row in [
            json!({}),
            json!({"workspaces": [{"workspaceFolderAbsolutePath": "/a"}, {"workspaceFolderAbsolutePath": "/b"}]}),
            json!({"workspaces": [{"workspaceFolderAbsolutePath": "/a"}], "trajectoryMetadata": {"workspaceUris": ["file:///b"]}}),
        ] {
            assert!(workspace_from_summary(&row).is_none());
        }
    }

    #[test]
    fn literal_percent_paths_are_not_uri_decoded() {
        let row = json!({"workspaces": [{"workspaceFolderAbsolutePath": "/work%20space", "workspaceFolderAbsoluteUri": "file:///work%2520space"}]});
        assert_eq!(
            workspace_from_summary(&row).as_deref(),
            Some("/work%20space")
        );
        let row = json!({"workspaces": [{"workspaceFolderAbsolutePath": "/100%"}]});
        assert_eq!(workspace_from_summary(&row).as_deref(), Some("/100%"));
    }

    #[test]
    fn newer_explicit_ack_and_concurrent_history_are_never_overwritten() {
        let (_dir, mut store) = store();
        let row = candidate("a", "wm1");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
        let rx = worker(&mut store);
        store.request_session_navigation(row.place.clone());
        let (_, tx) = rx.recv().unwrap();
        store.update_navigation_catalog(Some(catalog(vec![candidate("a", "wm2")], "hub")));
        store
            .dispatch_session_strip_action(SessionStripAction::AcknowledgeAllCompleted)
            .unwrap();
        tx.send(Ok(row.place.clone())).unwrap();
        store.poll_session_navigation();
        assert_eq!(
            store.lighting_arbiter.acknowledged_watermarks[&row.place.target_id()],
            "wm2"
        );
        assert_eq!(store.projection.session_strip.unread_completed_count, 0);
        let rx = worker(&mut store);
        store.request_session_navigation(row.place.clone());
        let (_, tx) = rx.recv().unwrap();
        let app = NavigationPlace::app("another.app");
        store.navigation_history.visit(app.clone());
        tx.send(Ok(row.place)).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&app));
        assert_eq!(store.navigation_history.len(), 2);
    }

    #[test]
    fn vendor_navigation_retires_on_pause_disconnect_and_input_release() {
        for change in 0..3 {
            let (_dir, mut store) = store();
            store.set_host_execution_enabled(true).unwrap();
            let row = candidate("a", "wm");
            store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
            let session = {
                let _entered = store.tokio_runtime.enter();
                let (link, _) = mi_transport::MockLink::new();
                DeviceSession::new(
                    link,
                    Box::new(mi_proto::NativeFramer::default()),
                    Arc::new(mi_session::ReadOnlySchema),
                    mi_session::SessionConfig::default(),
                )
            };
            store.device_session = Some(session.clone());
            let rx = worker(&mut store);
            store.request_navigation_command(
                NavigationCommand::Slot(0),
                None,
                Some(NavigationInputLease::Vendor(session.id)),
                "legacy".into(),
                "AG00".into(),
            );
            let (_, tx) = rx.recv().unwrap();
            match change {
                0 => store.set_host_execution_enabled(false).unwrap(),
                1 => session.disconnect(),
                _ => store.release_board_inputs(Instant::now()),
            }
            tx.send(Ok(row.place)).unwrap();
            store.poll_session_navigation();
            assert!(store.navigation_history.is_empty());
            assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
            store.tokio_runtime.block_on(session.shutdown());
        }
        let (_dir, mut store) = store();
        let row = candidate("a", "wm");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
        let rx = worker(&mut store);
        store.request_session_navigation(row.place.clone());
        let (_, tx) = rx.recv().unwrap();
        store.set_host_execution_enabled(false).unwrap();
        tx.send(Ok(row.place.clone())).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&row.place));
    }

    #[test]
    #[ignore = "requires a running Antigravity and an explicitly chosen session"]
    fn native_session_navigation_verifies_catalog_and_selected_url() {
        let conversation =
            std::env::var("MI_VERIFY_SESSION_ID").expect("MI_VERIFY_SESSION_ID is required");
        let catalog =
            poll_antigravity_daemon_candidates(&mut BTreeSet::new(), &mut BTreeMap::new())
                .expect("live catalog");
        let place = catalog.candidates.iter().find(|c| matches!(&c.place, NavigationPlace::Antigravity { conversation_id, .. } if conversation_id == &conversation)).expect("exact catalog target").place.clone();
        let project_id = catalog.project_ids.get(&conversation).map(String::as_str);
        execute_navigation(
            &MacOsSystemDriver::default(),
            &place,
            Some(&catalog.instance),
            project_id,
            &AtomicBool::new(false),
        )
        .unwrap();
    }

    #[test]
    fn six_layer_receiver_and_workbench_resolve_the_same_dynamic_target() {
        use mi_transport::ActivationPayload;
        use std::os::unix::net::UnixDatagram;
        let (dir, mut store) = store();
        let row = candidate("dynamic", "wm");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "hub")));
        store.set_host_execution_enabled(true).unwrap();
        let session = {
            let _entered = store.tokio_runtime.enter();
            let (link, _) = mi_transport::MockLink::new();
            DeviceSession::new(
                link,
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        let mut running = crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
        running.installation.plan.hosts[0].actions[0] = Some(ResolvedHostAction::AgentCommand {
            adapter: "four-app".into(),
            command: "slot-open:0".into(),
        });
        running.navigation = Some(store.session_navigation.dispatch.clone());
        running.receiver.arm().unwrap();
        running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
        let receiver = running.receiver.clone();
        running.start_executor(Arc::clone(&store.live_executor));
        store.six_layer_running = Some(running);
        let rx = worker(&mut store);
        let payload =
            serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 0)).unwrap();
        UnixDatagram::unbound()
            .unwrap()
            .send_to(&payload, receiver.path())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while store.session_navigation.pending.is_none() {
            assert!(Instant::now() < deadline);
            store.poll_session_navigation();
            std::thread::sleep(Duration::from_millis(5));
        }
        let (physical, reply) = rx.recv().unwrap();
        assert_eq!(physical, row.place);
        reply.send(Ok(physical.clone())).unwrap();
        store.poll_session_navigation();
        let rx = worker(&mut store);
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        let (workbench, reply) = rx.recv().unwrap();
        assert_eq!(physical, workbench);
        reply.send(Ok(workbench)).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.entries(), &[row.place]);
        store
            .six_layer_running
            .take()
            .unwrap()
            .shutdown(&store.tokio_runtime)
            .unwrap();
    }

    #[test]
    fn watermark_ticks_with_unchanged_slot_places_keep_physical_revision_valid() {
        let (_dir, mut store) = store();
        let initial = candidate("session-a", "wm1");
        store.update_navigation_catalog(Some(catalog(vec![initial.clone()], "hub")));
        let initial_places: Vec<_> = store
            .slot_table
            .slot_table()
            .slots()
            .iter()
            .map(|slot| slot.place.clone())
            .collect();
        assert_eq!(initial_places.len(), 6);
        let (initial_revision, initial_changed_at) = {
            let slots = store.session_navigation.dispatch.slots.lock().unwrap();
            (slots.revision, slots.changed_at)
        };

        let mut updated = candidate("session-a", "wm2");
        updated.updated_at_ms = 6000;
        store.update_navigation_catalog(Some(catalog(vec![updated.clone()], "hub")));
        let after_tick_places: Vec<_> = store
            .slot_table
            .slot_table()
            .slots()
            .iter()
            .map(|slot| slot.place.clone())
            .collect();
        assert_eq!(after_tick_places, initial_places);
        let (after_tick_revision, after_tick_changed_at) = {
            let slots = store.session_navigation.dispatch.slots.lock().unwrap();
            (slots.revision, slots.changed_at)
        };
        assert_eq!(after_tick_revision, initial_revision);
        assert_eq!(after_tick_changed_at, initial_changed_at);

        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            Some(initial_revision),
            None,
            "test".into(),
            "AG00".into(),
        );
        let (requested, reply) = rx.recv().unwrap();
        assert_eq!(requested, initial.place);
        reply.send(Ok(requested)).unwrap();
        store.poll_session_navigation();
        assert_eq!(
            store.lighting_arbiter.acknowledged_watermarks[&initial.place.target_id()],
            "wm2"
        );

        let mut other = candidate("session-b", "wm3");
        other.updated_at_ms = 7000;
        store.update_navigation_catalog(Some(catalog(vec![other.clone(), updated.clone()], "hub")));
        let slot_changed_revision = store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .revision;
        assert!(slot_changed_revision > initial_revision);
        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            Some(initial_revision),
            None,
            "test".into(),
            "AG00".into(),
        );
        assert!(rx.try_recv().is_err());
        assert_eq!(
            store.dispatched_receipts.last().unwrap().detail,
            "blocked:session_slots_changed"
        );

        store.update_navigation_catalog(Some(catalog(vec![other, updated], "replacement-hub")));
        let instance_changed_revision = store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .revision;
        assert!(instance_changed_revision > slot_changed_revision);
        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            Some(slot_changed_revision),
            None,
            "test".into(),
            "AG00".into(),
        );
        assert!(rx.try_recv().is_err());
        assert_eq!(
            store.dispatched_receipts.last().unwrap().detail,
            "blocked:session_slots_changed"
        );
    }

    #[test]
    fn classify_antigravity_trajectories_matches_frontend_status_predicates() {
        let payload = json!({
            "busy-status": {
                "summary": "Busy Run",
                "status": "CASCADE_RUN_STATUS_BUSY",
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}],
                "trajectoryMetadata": {"projectId": "  proj-1  "}
            },
            "running-subagents": {
                "summary": "Delegating",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "hasRunningSubagents": true,
                "lastModifiedTime": "2026-04-19T12:01:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "not-fully-idle": {
                "summary": "Draining",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "notFullyIdle": true,
                "lastModifiedTime": "2026-04-19T12:02:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "waiting-steps": {
                "summary": "Needs Approval",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "waitingSteps": [{"stepIndex": 4}],
                "lastModifiedTime": "2026-04-19T12:03:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "stale-unviewed-blue-dot": {
                "summary": "Finished Two Hours Ago",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "latestExecutorTerminationReason": "EXECUTOR_TERMINATION_REASON_USER_STOPPED",
                "lastModifiedTime": "2026-04-19T08:00:00Z",
                "annotations": {"lastUserViewTime": "2026-04-19T07:30:00Z"},
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "marked-unread": {
                "summary": "Explicitly Unread",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "lastModifiedTime": "2026-04-19T09:00:00Z",
                "annotations": {
                    "lastUserViewTime": "2026-04-19T09:30:00Z",
                    "markedAsUnread": true
                },
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "frontmost-open": {
                "summary": "Currently Viewed In Antigravity",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "lastModifiedTime": "2026-04-19T11:59:00Z",
                "annotations": {"lastUserViewTime": "2026-04-19T10:00:00Z"},
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "errored-term": {
                "summary": "Executor Error",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "latestExecutorTerminationReason": "EXECUTOR_TERMINATION_REASON_INTERNAL_ERROR",
                "lastModifiedTime": "2026-04-19T11:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "killed-running": {
                "summary": "Killed Run Viewed",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "killed": true,
                "lastModifiedTime": "2026-04-19T10:00:00Z",
                "annotations": {"lastUserViewTime": "2026-04-19T10:01:00Z"},
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "archived-conv": {
                "summary": "Archived",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "annotations": {"archived": true},
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "battle-fork": {
                "summary": "Arena Fork",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "trajectoryMetadata": {"isBattleModeFork": true},
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "side-question": {
                "summary": "Quick Side Question",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "trajectoryType": "TRAJECTORY_TYPE_SIDE_QUESTION",
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "commit-gen": {
                "summary": "Commit Message",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "trajectoryMetadata": {"trajectoryType": "CASCADE_COMMIT_MESSAGE_GENERATION"},
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "hidden-source": {
                "summary": "Hidden Automation",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "trajectoryMetadata": {"sourceMetadata": {"hideFromConversationList": true}},
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "subagent-spec": {
                "summary": "Worker",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "trajectoryMetadata": {"subagentSpec": {"role": "builder"}},
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            }
        });

        let mut seen_running = BTreeSet::new();
        let mut completed_watermarks = BTreeMap::new();
        let (candidates, project_ids, frontmost_ack) = classify_antigravity_trajectory_summaries(
            payload.as_object().unwrap(),
            Some("frontmost-open"),
            &mut seen_running,
            &mut completed_watermarks,
        );
        assert_eq!(
            frontmost_ack,
            Some((
                NavigationPlace::antigravity("frontmost-open", "/work/repo"),
                "CASCADE_RUN_STATUS_IDLE:2026-04-19T11:59:00Z:".to_string(),
            ))
        );

        assert_eq!(
            project_ids.get("busy-status").map(String::as_str),
            Some("proj-1")
        );
        let by_id: BTreeMap<String, &FourAppLiveCandidate> = candidates
            .iter()
            .filter_map(|c| match &c.place {
                NavigationPlace::Antigravity {
                    conversation_id, ..
                } => Some((conversation_id.clone(), c)),
                _ => None,
            })
            .collect();

        for excluded in [
            "archived-conv",
            "battle-fork",
            "side-question",
            "commit-gen",
            "hidden-source",
            "subagent-spec",
        ] {
            assert!(!by_id.contains_key(excluded), "{excluded} must be excluded");
        }

        assert_eq!(by_id["busy-status"].phase, FourAppSessionKind::Working);
        assert_eq!(
            by_id["running-subagents"].phase,
            FourAppSessionKind::Working
        );
        assert_eq!(by_id["not-fully-idle"].phase, FourAppSessionKind::Working);
        assert_eq!(
            by_id["waiting-steps"].phase,
            FourAppSessionKind::NeedsAttention
        );
        assert_eq!(by_id["errored-term"].phase, FourAppSessionKind::Error);
        assert_eq!(by_id["killed-running"].phase, FourAppSessionKind::Idle);

        let stale = by_id["stale-unviewed-blue-dot"];
        assert_eq!(stale.phase, FourAppSessionKind::BlueDotCompleted);
        assert!(stale.is_unread_blue_dot(&BTreeMap::new()));

        let unread = by_id["marked-unread"];
        assert_eq!(unread.phase, FourAppSessionKind::BlueDotCompleted);
        assert!(unread.is_unread_blue_dot(&BTreeMap::new()));

        let frontmost = by_id["frontmost-open"];
        assert_eq!(frontmost.phase, FourAppSessionKind::Idle);
        assert!(!frontmost.is_unread_blue_dot(&BTreeMap::new()));

        let (_, _, unread_frontmost_ack) = classify_antigravity_trajectory_summaries(
            payload.as_object().unwrap(),
            Some("marked-unread"),
            &mut BTreeSet::new(),
            &mut BTreeMap::new(),
        );
        assert!(unread_frontmost_ack.is_none());

        let (_dir, mut store) = store();
        let mut viewed_cat = catalog(candidates.clone(), "/tmp/hub");
        viewed_cat.frontmost_acknowledged = frontmost_ack;
        store.update_navigation_catalog(Some(viewed_cat));

        let (away_candidates, _, away_ack) = classify_antigravity_trajectory_summaries(
            payload.as_object().unwrap(),
            None,
            &mut BTreeSet::new(),
            &mut BTreeMap::new(),
        );
        assert!(away_ack.is_none());
        let away_frontmost = away_candidates
            .iter()
            .find(|c| c.place == NavigationPlace::antigravity("frontmost-open", "/work/repo"))
            .unwrap()
            .clone();
        assert_eq!(away_frontmost.phase, FourAppSessionKind::BlueDotCompleted);
        store.update_navigation_catalog(Some(catalog(away_candidates, "/tmp/hub")));
        assert!(!away_frontmost.is_unread_blue_dot(&store.lighting_arbiter.acknowledged_watermarks));
        assert!(!store
            .projection()
            .session_strip
            .completed_blue_dot_pills
            .iter()
            .any(|p| p.title == "Currently Viewed"));
    }

    #[test]
    fn navigation_waits_for_non_fn_host_cleanup() {
        let (_dir, mut store) = store();
        let row = candidate("conv-cleanup", "wm-cleanup");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "/tmp/hub")));
        let requests = worker(&mut store);
        store
            .finish_host_cleanup(Err("original window stop unconfirmed".into()))
            .unwrap_err();
        let mut history = store.navigation_history.clone();
        history.visit(row.place.clone());
        store.begin_session_navigation_with_commit(
            row.place,
            history,
            None,
            "workbench".into(),
            "session-strip".into(),
            true,
        );
        assert!(requests.try_recv().is_err());
        assert!(store.session_navigation.pending.is_none());
        assert_eq!(store.last_host_action_receipt().unwrap().outcome, "blocked");
    }

    #[test]
    fn begin_session_navigation_rejects_when_unconfirmed_apple_fn_release_is_pending() {
        let (_dir, mut store) = store();
        let row = candidate("conv-fn", "wm-fn");
        store.update_navigation_catalog(Some(catalog(vec![row.clone()], "/tmp/hub")));
        worker(&mut store);

        let mut history = store.navigation_history.clone();
        history.visit(row.place.clone());
        store
            .live_executor
            .set_unconfirmed_apple_fn_release_for_test(Some(HeldInputId {
                session_id: 1,
                binding_id: "fn".into(),
            }));
        store.begin_session_navigation_with_commit(
            row.place.clone(),
            history,
            None,
            "workbench".into(),
            "session-strip".into(),
            true,
        );
        assert!(store.session_navigation.pending.is_none());
        assert_eq!(
            store.status_message,
            "会话未切换 · 苹果 Fn 听写键释放未确认，请点击「重试清理」"
        );
        assert_eq!(
            store
                .projection()
                .status_menu
                .host_caution_notice
                .as_deref(),
            Some("苹果 Fn 听写键释放未确认，请点击「重试清理」")
        );
        assert_eq!(
            store
                .last_host_action_receipt()
                .map(|receipt| receipt.detail.as_str()),
            Some("blocked:unconfirmed_apple_fn_release")
        );
    }

    fn codex_obs(
        thread_id: &str,
        host_id: &str,
        title: &str,
        status: mi_macos::CodexObservedStatus,
        updated_at_ms: u64,
        watermark: &str,
    ) -> mi_macos::CodexThreadObservation {
        mi_macos::CodexThreadObservation {
            thread_id: thread_id.to_string(),
            host_id: host_id.to_string(),
            display_title: title.to_string(),
            workspace_path: "/work/codex-repo".to_string(),
            status,
            updated_at_ms,
            watermark: watermark.to_string(),
        }
    }

    #[test]
    fn codex_observations_to_catalog_excludes_unknown_prioritizes_active_and_shares_one_slot_table()
    {
        let observations = vec![
            codex_obs(
                "idle-new",
                "local",
                "Idle New",
                mi_macos::CodexObservedStatus::Idle,
                9_000,
                "w1",
            ),
            codex_obs(
                "idle-mid",
                "local",
                "Idle Mid",
                mi_macos::CodexObservedStatus::Idle,
                8_000,
                "w2",
            ),
            codex_obs(
                "idle-old",
                "local",
                "Idle Old",
                mi_macos::CodexObservedStatus::Idle,
                7_000,
                "w3",
            ),
            codex_obs(
                "idle-drop",
                "local",
                "Idle Drop",
                mi_macos::CodexObservedStatus::Idle,
                6_000,
                "w4",
            ),
            codex_obs(
                "working-1",
                "local",
                "Working Task",
                mi_macos::CodexObservedStatus::Working,
                2_000,
                "w5",
            ),
            codex_obs(
                "error-1",
                "local",
                "Error Task",
                mi_macos::CodexObservedStatus::Error,
                1_500,
                "w6",
            ),
            codex_obs(
                "unread-1",
                "local",
                "Unread Task",
                mi_macos::CodexObservedStatus::Unread,
                1_000,
                "w7",
            ),
            codex_obs(
                "unknown-1",
                "local",
                "Unknown Task",
                mi_macos::CodexObservedStatus::Unknown("paused".into()),
                99_000,
                "w8",
            ),
        ];
        let catalog =
            codex_observations_to_catalog(PathBuf::from("/tmp/codex-home"), &observations);
        assert_eq!(catalog.candidates.len(), 7);
        let phase_by_id: BTreeMap<&str, FourAppSessionKind> = catalog
            .candidates
            .iter()
            .filter_map(|c| match &c.place {
                NavigationPlace::Codex { thread_id, .. } => Some((thread_id.as_str(), c.phase)),
                _ => None,
            })
            .collect();
        assert_eq!(
            phase_by_id.get("working-1"),
            Some(&FourAppSessionKind::Working)
        );
        assert_eq!(phase_by_id.get("error-1"), Some(&FourAppSessionKind::Error));
        assert_eq!(
            phase_by_id.get("unread-1"),
            Some(&FourAppSessionKind::BlueDotCompleted)
        );
        assert_eq!(phase_by_id.get("idle-new"), Some(&FourAppSessionKind::Idle));
        assert!(!phase_by_id.contains_key("unknown-1"));

        let (_dir, mut store) = store();
        let codex_pid = store.local_codex_profile_id().unwrap();
        store.select_and_activate_profile(&codex_pid).unwrap();
        store.update_navigation_catalog(Some(catalog));

        let strip_titles: Vec<&str> = store
            .projection()
            .session_strip
            .slots
            .iter()
            .filter(|s| s.place.is_some())
            .map(|s| s.title.as_str())
            .collect();
        assert_eq!(
            strip_titles,
            vec![
                "Error Task",
                "Unread Task",
                "Working Task",
                "Idle New",
                "Idle Mid",
                "Idle Old",
            ]
        );
        let slot_targets: Vec<Option<NavigationPlace>> = store
            .codex_slot_table
            .slot_table()
            .slots()
            .iter()
            .map(|s| s.place.clone())
            .collect();
        let rev_targets: Vec<Option<NavigationPlace>> = store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .targets
            .clone();
        assert_eq!(rev_targets, slot_targets);
        let lighting = store
            .codex_slot_table
            .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks);
        assert_eq!(lighting[0].status, "error");
        assert_eq!(lighting[1].status, "completed");
        assert_eq!(lighting[2].status, "running");
        assert_eq!(lighting[3].status, "idle");
    }

    #[test]
    fn codex_empty_slot_open_rejects_without_app_or_recent_fallback() {
        let (_dir, mut store) = store();
        let codex_pid = store.local_codex_profile_id().unwrap();
        store.select_and_activate_profile(&codex_pid).unwrap();
        let observations = vec![
            codex_obs(
                "t1",
                "local",
                "One",
                mi_macos::CodexObservedStatus::Working,
                2_000,
                "w1",
            ),
            codex_obs(
                "t2",
                "local",
                "Two",
                mi_macos::CodexObservedStatus::Idle,
                1_000,
                "w2",
            ),
        ];
        store.update_navigation_catalog(Some(codex_observations_to_catalog(
            PathBuf::from("/tmp/codex-home"),
            &observations,
        )));
        let _rx = worker(&mut store);

        store.request_navigation_command(
            NavigationCommand::Slot(5),
            None,
            None,
            "workbench".into(),
            "AG05".into(),
        );
        assert!(store.session_navigation.pending.is_none());
        assert!(store.navigation_history.is_empty());
        assert_eq!(store.status_message, "会话未切换 · 目标会话当前不可用");
        assert_eq!(
            store
                .projection()
                .status_menu
                .host_caution_notice
                .as_deref(),
            Some("目标会话当前不可用")
        );
        let receipt = store.last_host_action_receipt().unwrap();
        assert!(!receipt.succeeded());
        assert!(receipt
            .detail
            .contains("blocked:session_target_unavailable"));
    }

    #[test]
    fn codex_duplicate_titles_preserve_distinct_navigation_places_and_target_ids() {
        let (_dir, mut store) = store();
        let codex_pid = store.local_codex_profile_id().unwrap();
        store.select_and_activate_profile(&codex_pid).unwrap();
        let observations = vec![
            codex_obs(
                "thread-a",
                "local",
                "Fix Bug",
                mi_macos::CodexObservedStatus::Working,
                2_000,
                "wa",
            ),
            codex_obs(
                "thread-b",
                "remote-1",
                "Fix Bug",
                mi_macos::CodexObservedStatus::Working,
                1_000,
                "wb",
            ),
        ];
        store.update_navigation_catalog(Some(codex_observations_to_catalog(
            PathBuf::from("/tmp/codex-home"),
            &observations,
        )));

        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            None,
            None,
            "workbench".into(),
            "AG00".into(),
        );
        let (place0, tx0) = rx.recv().unwrap();
        assert_eq!(place0.target_id(), "codex:local:thread-a");
        tx0.send(Ok(place0)).unwrap();
        store.poll_session_navigation();

        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(1),
            None,
            None,
            "workbench".into(),
            "AG01".into(),
        );
        let (place1, tx1) = rx.recv().unwrap();
        assert_eq!(place1.target_id(), "codex:remote-1:thread-b");
        tx1.send(Ok(place1)).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.len(), 2);
    }

    #[test]
    fn codex_disappeared_or_stale_revision_fails_closed_without_mutating_history_or_acks() {
        let missing_home = tempfile::tempdir().unwrap();
        let place = NavigationPlace::codex("missing-thread", "local", "/work/codex-repo");
        let cancelled = AtomicBool::new(false);
        let (_dir, mut store) = store();
        let driver = mi_macos::RecordingOsDriver::default();
        let err = execute_navigation(
            &driver,
            &place,
            Some(&CatalogInstance::Codex {
                codex_home: missing_home.path().to_path_buf(),
            }),
            None,
            &cancelled,
        )
        .unwrap_err();
        assert!(err.contains("blocked:session_catalog_unavailable"));
        assert!(driver.events().is_empty());

        let codex_pid = store.local_codex_profile_id().unwrap();
        store.select_and_activate_profile(&codex_pid).unwrap();
        let initial = codex_observations_to_catalog(
            missing_home.path().to_path_buf(),
            &[codex_obs(
                "t-stale",
                "local",
                "Unread One",
                mi_macos::CodexObservedStatus::Unread,
                5_000,
                "wm-stale",
            )],
        );
        store.update_navigation_catalog(Some(initial));
        let stale_rev = {
            let guard = store.session_navigation.dispatch.slots.lock().unwrap();
            (guard.revision, guard.targets[0].clone().unwrap())
        };
        let replacement = codex_observations_to_catalog(
            missing_home.path().to_path_buf(),
            &[codex_obs(
                "t-other",
                "local",
                "Other",
                mi_macos::CodexObservedStatus::Working,
                6_000,
                "wm-other",
            )],
        );
        store.update_navigation_catalog(Some(replacement));

        let _rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            Some(stale_rev.0),
            None,
            "workbench".into(),
            "AG00".into(),
        );
        assert!(store.session_navigation.pending.is_none());
        assert!(store.navigation_history.is_empty());
        assert!(store.lighting_arbiter.acknowledged_watermarks.is_empty());
        assert_eq!(
            store.status_message,
            "会话未切换 · 会话列表已更新，请重新按键切换"
        );
        assert_eq!(
            store
                .last_host_action_receipt()
                .map(|receipt| receipt.detail.as_str()),
            Some("blocked:session_slots_changed")
        );
    }

    #[test]
    fn codex_confirmed_navigation_commits_history_and_acknowledges_unread_watermark() {
        let (_dir, mut store) = store();
        let codex_pid = store.local_codex_profile_id().unwrap();
        store.select_and_activate_profile(&codex_pid).unwrap();
        let catalog = codex_observations_to_catalog(
            PathBuf::from("/tmp/codex-home"),
            &[codex_obs(
                "t-unread",
                "local",
                "Completed Thread",
                mi_macos::CodexObservedStatus::Unread,
                5_000,
                "wm-codex-1",
            )],
        );
        let expected_place = catalog.candidates[0].place.clone();
        store.update_navigation_catalog(Some(catalog));
        assert_eq!(
            store
                .projection()
                .session_strip
                .completed_blue_dot_pills
                .len(),
            1
        );

        let rx = worker(&mut store);
        store.request_navigation_command(
            NavigationCommand::Slot(0),
            None,
            None,
            "workbench".into(),
            "AG00".into(),
        );
        let (place, tx) = rx.recv().unwrap();
        assert_eq!(place, expected_place);
        tx.send(Ok(place.clone())).unwrap();
        store.poll_session_navigation();

        assert_eq!(store.navigation_history.current(), Some(&expected_place));
        assert_eq!(
            store
                .lighting_arbiter
                .acknowledged_watermarks
                .get(&expected_place.target_id())
                .map(String::as_str),
            Some("wm-codex-1")
        );
        assert!(store
            .projection()
            .session_strip
            .completed_blue_dot_pills
            .is_empty());
    }

    #[test]
    fn native_codex_top_six_receiver_controls_navigate_our_catalog_with_native_identity() {
        use mi_transport::ActivationPayload;
        use std::os::unix::net::UnixDatagram;

        for locked in [false, true] {
            let (dir, mut store) = store();
            let local_codex = store.local_codex_profile_id().unwrap();
            store.select_and_activate_profile(&local_codex).unwrap();
            store
                .dispatch_session_strip_action(
                    crate::session_strip::SessionStripAction::BindTopSixAsSessionKeys,
                )
                .unwrap();
            let native = store
                .find_canonical_profile_id(CanonicalAgent::Codex)
                .unwrap();
            store.select_and_activate_profile(&native).unwrap();
            store.set_host_execution_enabled(true).unwrap();
            if locked {
                store
                    .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(true))
                    .unwrap();
            }
            assert_eq!(
                store.desired_live_session_source(),
                LiveSessionSource::Codex
            );
            let observations = (0..6)
                .map(|slot| {
                    codex_obs(
                        &format!("native-{slot}"),
                        "local",
                        &format!("Thread {slot}"),
                        mi_macos::CodexObservedStatus::Working,
                        6000 - slot,
                        &format!("wm-{slot}"),
                    )
                })
                .collect::<Vec<_>>();
            store.update_navigation_catalog(Some(codex_observations_to_catalog(
                dir.path().join("codex-home"),
                &observations,
            )));
            let acks = store.lighting_arbiter.acknowledged_watermarks.clone();
            for slot in 0..6 {
                store
                    .codex_slot_table
                    .pin_slot(
                        slot,
                        NavigationPlace::codex(
                            format!("native-{slot}"),
                            "local",
                            "/work/codex-repo",
                        ),
                        format!("Thread {slot}"),
                        1000,
                        &acks,
                    )
                    .unwrap();
            }
            store.refresh_navigation_revision();
            let session = {
                let _entered = store.tokio_runtime.enter();
                let (link, _) = mi_transport::MockLink::new();
                DeviceSession::new(
                    link,
                    Box::new(mi_proto::NativeFramer::default()),
                    Arc::new(mi_session::ReadOnlySchema),
                    mi_session::SessionConfig::default(),
                )
            };
            let mut running =
                crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
            running.installation.plan =
                store.projection_inputs().compiled_six_layer_plan().unwrap();
            running.set_routing_context(
                store.build_six_layer_routing_mode(),
                Some("com.openai.codex"),
            );
            running.navigation = Some(store.session_navigation.dispatch.clone());
            running.receiver.arm().unwrap();
            running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
            let receiver = running.receiver.clone();
            running.start_executor(Arc::clone(&store.live_executor));
            store.six_layer_running = Some(running);
            for slot in 0..6 {
                let rx = worker(&mut store);
                let payload =
                    serde_json::to_vec(&ActivationPayload::new(receiver.generation(), slot))
                        .unwrap();
                UnixDatagram::unbound()
                    .unwrap()
                    .send_to(&payload, receiver.path())
                    .unwrap();
                let deadline = Instant::now() + Duration::from_secs(2);
                while store.session_navigation.pending.is_none() {
                    assert!(
                        Instant::now() < deadline,
                        "slot {slot} navigation was not delivered"
                    );
                    store.poll_session_navigation();
                    std::thread::sleep(Duration::from_millis(5));
                }
                let pending = store.session_navigation.pending.as_ref().unwrap();
                assert_eq!(pending.profile, native);
                assert_eq!(pending.binding, format!("AG{slot:02}"));
                let (place, reply) = rx.recv_timeout(Duration::from_secs(1)).unwrap();
                assert_eq!(
                    place,
                    NavigationPlace::codex(format!("native-{slot}"), "local", "/work/codex-repo")
                );
                reply.send(Ok(place.clone())).unwrap();
                store.poll_session_navigation();
                assert_eq!(store.navigation_history.current(), Some(&place));
                assert_eq!(store.last_host_action_receipt().unwrap().profile_id, native);
            }
            assert_eq!(store.navigation_history.len(), 6);
            assert!(store
                .six_layer_running
                .as_ref()
                .unwrap()
                .receipts
                .as_ref()
                .unwrap()
                .try_recv()
                .is_err());
            store
                .six_layer_running
                .take()
                .unwrap()
                .shutdown(&store.tokio_runtime)
                .unwrap();
        }
    }

    #[test]
    fn switching_between_antigravity_and_local_codex_preserves_both_slot_tables_and_coexisting_updates(
    ) {
        let (_dir, mut store) = store();
        let ag_pid = store
            .find_canonical_profile_id(CanonicalAgent::Antigravity)
            .unwrap();
        let codex_pid = store.local_codex_profile_id().unwrap();
        let native_codex_pid = store
            .find_canonical_profile_id(CanonicalAgent::Codex)
            .unwrap();

        store.select_and_activate_profile(&ag_pid).unwrap();
        assert_eq!(
            store.desired_live_session_source(),
            super::LiveSessionSource::Antigravity
        );
        let ag_row = candidate("ag-1", "wm-ag");
        store.update_navigation_catalog(Some(catalog(vec![ag_row.clone()], "/tmp/hub")));
        let acks = store.lighting_arbiter.acknowledged_watermarks.clone();
        store
            .slot_table
            .pin_slot(0, ag_row.place.clone(), ag_row.title.clone(), 1000, &acks)
            .unwrap();
        assert_eq!(
            store.slot_table.slot_table().slots()[0].place.as_ref(),
            Some(&ag_row.place)
        );

        store.select_and_activate_profile(&codex_pid).unwrap();
        assert_eq!(
            store.desired_live_session_source(),
            super::LiveSessionSource::Codex
        );
        assert!(store.session_navigation.catalog.is_none());
        assert!(store.session_navigation.antigravity_catalog.is_some());
        assert_eq!(
            store.slot_table.slot_table().slots()[0].place.as_ref(),
            Some(&ag_row.place)
        );
        assert!(store
            .active_slot_table()
            .slot_table()
            .slots()
            .iter()
            .all(|s| s.place.is_none()));

        let ag_row_two = candidate("ag-2", "wm-ag-2");
        store.handle_hardware_loop_event(
            HardwareLoopEvent::LiveCandidatesUpdated {
                epoch: store.lifecycle_epoch.load(Ordering::Acquire),
                source: super::LiveSessionSource::Antigravity,
                catalog: Some(catalog(
                    vec![ag_row.clone(), ag_row_two.clone()],
                    "/tmp/hub",
                )),
            },
            Instant::now(),
        );
        assert!(store.session_navigation.catalog.is_none());
        assert_eq!(
            store.slot_table.slot_table().slots()[1].place.as_ref(),
            Some(&ag_row_two.place)
        );
        assert!(store
            .codex_slot_table
            .slot_table()
            .slots()
            .iter()
            .all(|s| s.place.is_none()));

        let codex_cat = codex_observations_to_catalog(
            PathBuf::from("/tmp/codex-home"),
            &[codex_obs(
                "codex-1",
                "local",
                "Codex One",
                mi_macos::CodexObservedStatus::Working,
                3_000,
                "wm-c1",
            )],
        );
        store.handle_hardware_loop_event(
            HardwareLoopEvent::LiveCandidatesUpdated {
                epoch: store.lifecycle_epoch.load(Ordering::Acquire),
                source: super::LiveSessionSource::Codex,
                catalog: Some(codex_cat),
            },
            Instant::now(),
        );
        assert_eq!(
            store.codex_slot_table.slot_table().slots()[0].place,
            Some(NavigationPlace::codex(
                "codex-1",
                "local",
                "/work/codex-repo"
            ))
        );
        assert_eq!(
            store.slot_table.slot_table().slots()[0].place.as_ref(),
            Some(&ag_row.place)
        );

        store
            .select_and_activate_profile(&native_codex_pid)
            .unwrap();
        assert_eq!(
            store.desired_live_session_source(),
            super::LiveSessionSource::Codex
        );
        assert_eq!(
            store.active_slot_table().slot_table().slots()[0].place,
            Some(NavigationPlace::codex(
                "codex-1",
                "local",
                "/work/codex-repo"
            ))
        );
    }

    #[test]
    fn browse_profile_preserves_locked_and_active_codex_slots_lighting_and_activation() {
        let (_dir, mut store) = store();
        let ag_pid = store
            .find_canonical_profile_id(CanonicalAgent::Antigravity)
            .unwrap();
        let codex_pid = store.local_codex_profile_id().unwrap();

        store.select_and_activate_profile(&codex_pid).unwrap();
        store
            .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(true))
            .unwrap();
        let codex_cat = codex_observations_to_catalog(
            PathBuf::from("/tmp/codex-home"),
            &[codex_obs(
                "codex-locked-1",
                "local",
                "Locked Codex Thread",
                mi_macos::CodexObservedStatus::Working,
                4_000,
                "wm-locked-1",
            )],
        );
        store.update_navigation_catalog(Some(codex_cat));

        let expected_place = NavigationPlace::codex("codex-locked-1", "local", "/work/codex-repo");
        let before_rev = store
            .session_navigation
            .dispatch
            .slots
            .lock()
            .unwrap()
            .revision;
        let before_lighting = store
            .active_slot_table()
            .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks);
        assert_eq!(
            store.active_slot_table().slot_table().slots()[0]
                .place
                .as_ref(),
            Some(&expected_place)
        );
        assert_eq!(before_lighting[0].status, "running");

        store
            .dispatch_sidebar_action(crate::sidebar::SidebarAction::BrowseProfile(ag_pid.clone()))
            .unwrap();
        store.poll_at(Instant::now());

        assert_eq!(store.selected_profile_id(), Some(ag_pid.as_str()));
        assert_eq!(
            store.desired_live_session_source(),
            super::LiveSessionSource::Codex
        );
        assert_eq!(
            store.active_slot_table().slot_table().slots()[0]
                .place
                .as_ref(),
            Some(&expected_place)
        );
        assert_eq!(
            store
                .session_navigation
                .dispatch
                .slots
                .lock()
                .unwrap()
                .revision,
            before_rev
        );
        assert_eq!(
            store
                .active_slot_table()
                .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks),
            before_lighting
        );

        let rx = worker(&mut store);
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        let (requested, reply) = rx.recv().unwrap();
        assert_eq!(requested, expected_place);
        reply.send(Ok(requested.clone())).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.navigation_history.current(), Some(&expected_place));

        store
            .dispatch_sidebar_action(crate::sidebar::SidebarAction::SetProfileLocked(false))
            .unwrap();
        store
            .dispatch_sidebar_action(crate::sidebar::SidebarAction::BrowseProfile(ag_pid.clone()))
            .unwrap();
        store.poll_at(Instant::now());

        assert_eq!(
            store.active_host_profile_id().as_deref(),
            Some(codex_pid.as_str())
        );
        assert_eq!(
            store.desired_live_session_source(),
            super::LiveSessionSource::Codex
        );
        assert_eq!(
            store.active_slot_table().slot_table().slots()[0]
                .place
                .as_ref(),
            Some(&expected_place)
        );
        assert_eq!(
            store
                .session_navigation
                .dispatch
                .slots
                .lock()
                .unwrap()
                .revision,
            before_rev
        );
        assert_eq!(
            store
                .active_slot_table()
                .lighting_snapshots(&store.lighting_arbiter.acknowledged_watermarks),
            before_lighting
        );

        let rx = worker(&mut store);
        store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .unwrap();
        let (requested_unlocked, reply_unlocked) = rx.recv().unwrap();
        assert_eq!(requested_unlocked, expected_place);
        reply_unlocked.send(Ok(requested_unlocked)).unwrap();
        store.poll_session_navigation();
    }

    #[test]
    fn antigravity_subagent_waiting_steps_roll_up_across_hops_ignore_killed_archived_and_guard_cycles(
    ) {
        let payload = json!({
            "parent-1hop": {
                "summary": "Parent 1-Hop",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "hasRunningSubagents": true,
                "lastModifiedTime": "2026-04-20T10:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "child-1hop": {
                "summary": "Blocked Worker",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "waitingSteps": [{"stepIndex": 3}],
                "annotations": {"antigravity.isSubagent": true},
                "trajectoryMetadata": {"parentConversationId": "parent-1hop", "nestingDepth": 1},
                "lastModifiedTime": "2026-04-20T10:00:05Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "parent-multihop": {
                "summary": "Parent Multi-Hop",
                "status": "CASCADE_RUN_STATUS_IDLE",
                "hasRunningSubagents": true,
                "lastModifiedTime": "2026-04-20T10:01:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "mid-hop": {
                "summary": "Coordinator Subagent",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "trajectoryMetadata": {"parentConversationId": "parent-multihop", "nestingDepth": 1},
                "lastModifiedTime": "2026-04-20T10:01:01Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "leaf-hop": {
                "summary": "Permission Subagent",
                "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
                "trajectoryMetadata": {"parentConversationId": "mid-hop", "nestingDepth": 2},
                "lastModifiedTime": "2026-04-20T10:01:02Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "parent-ignored-subagents": {
                "summary": "Parent With Killed And Archived Subagents",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "lastModifiedTime": "2026-04-20T10:02:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "killed-sub": {
                "summary": "Killed Subagent",
                "status": "CASCADE_RUN_STATUS_WAITING_FOR_USER_INPUT",
                "killed": true,
                "waitingSteps": [{"stepIndex": 1}],
                "trajectoryMetadata": {"parentConversationId": "parent-ignored-subagents"},
                "lastModifiedTime": "2026-04-20T10:02:01Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "archived-sub": {
                "summary": "Archived Subagent",
                "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
                "waitingSteps": [{"stepIndex": 2}],
                "annotations": {"archived": true},
                "trajectoryMetadata": {"parentConversationId": "parent-ignored-subagents"},
                "lastModifiedTime": "2026-04-20T10:02:02Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "cycle-a": {
                "summary": "Cycle A",
                "status": "CASCADE_RUN_STATUS_WAITING_FOR_PERMISSION",
                "trajectoryMetadata": {"parentConversationId": "cycle-b"},
                "lastModifiedTime": "2026-04-20T10:03:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "cycle-b": {
                "summary": "Cycle B",
                "status": "CASCADE_RUN_STATUS_RUNNING",
                "trajectoryMetadata": {"parentConversationId": "cycle-a"},
                "lastModifiedTime": "2026-04-20T10:03:01Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            }
        });

        let mut seen_running = BTreeSet::new();
        let mut completed_watermarks = BTreeMap::new();
        let (candidates, _, _) = classify_antigravity_trajectory_summaries(
            payload.as_object().unwrap(),
            None,
            &mut seen_running,
            &mut completed_watermarks,
        );
        let by_id: BTreeMap<String, &FourAppLiveCandidate> = candidates
            .iter()
            .filter_map(|c| match &c.place {
                NavigationPlace::Antigravity {
                    conversation_id, ..
                } => Some((conversation_id.clone(), c)),
                _ => None,
            })
            .collect();

        assert_eq!(by_id.len(), 3);
        assert_eq!(
            by_id["parent-1hop"].phase,
            FourAppSessionKind::NeedsAttention
        );
        assert!(by_id["parent-1hop"].watermark.ends_with(":subwait"));
        assert_eq!(
            by_id["parent-multihop"].phase,
            FourAppSessionKind::NeedsAttention
        );
        assert!(by_id["parent-multihop"].watermark.ends_with(":subwait"));
        assert_eq!(
            by_id["parent-ignored-subagents"].phase,
            FourAppSessionKind::Working
        );
        assert!(!by_id["parent-ignored-subagents"]
            .watermark
            .ends_with(":subwait"));
    }

    #[test]
    fn codex_observations_to_catalog_maps_needs_attention_and_propagates_frontmost_acknowledgement()
    {
        let observations = vec![
            codex_obs(
                "working-1",
                "local",
                "Working Task",
                mi_macos::CodexObservedStatus::Working,
                9_000,
                "wm-work",
            ),
            codex_obs(
                "attn-1",
                "local",
                "Approval Task",
                mi_macos::CodexObservedStatus::NeedsAttention,
                1_000,
                "wm-attn:attention",
            ),
            codex_obs(
                "acked-1",
                "local",
                "Viewed Unread Task",
                mi_macos::CodexObservedStatus::Idle,
                5_000,
                "wm-unread-1",
            ),
        ];
        let ack_place = NavigationPlace::codex("acked-1", "local", "/work/codex-repo");
        let cat = super::super::codex_observations_to_catalog_with_ack(
            PathBuf::from("/tmp/codex-home"),
            &observations,
            Some((ack_place.clone(), "wm-unread-1".to_string())),
        );
        assert_eq!(cat.candidates[0].title, "Approval Task");
        assert_eq!(cat.candidates[0].phase, FourAppSessionKind::NeedsAttention);
        assert_eq!(cat.candidates[0].watermark, "wm-attn:attention");
        assert_eq!(
            cat.frontmost_acknowledged,
            Some((ack_place.clone(), "wm-unread-1".to_string()))
        );

        let (_dir, mut store) = store();
        store.update_navigation_catalog(Some(cat));

        let away_catalog = codex_observations_to_catalog(
            PathBuf::from("/tmp/codex-home"),
            &[codex_obs(
                "acked-1",
                "local",
                "Viewed Unread Task",
                mi_macos::CodexObservedStatus::Unread,
                5_000,
                "wm-unread-1",
            )],
        );
        assert_eq!(
            away_catalog.candidates[0].phase,
            FourAppSessionKind::BlueDotCompleted
        );
        assert!(!away_catalog.candidates[0]
            .is_unread_blue_dot(&store.lighting_arbiter.acknowledged_watermarks));
    }

    #[test]
    fn actionability_slot_priority_protects_attention_error_and_unread_completed_from_working_eviction(
    ) {
        let (_dir, mut store) = store();
        let mut rows = Vec::new();
        for idx in 1..=7u64 {
            rows.push(FourAppLiveCandidate {
                place: NavigationPlace::antigravity(format!("work-{idx}"), "/work"),
                title: format!("Working {idx}"),
                phase: FourAppSessionKind::Working,
                watermark: format!("wm-w{idx}"),
                last_modified_ms: 9_000 + idx,
                last_user_view_ms: 9_000 + idx,
                updated_at_ms: 9_000 + idx,
                status_detail: None,
            });
        }
        rows.push(FourAppLiveCandidate {
            place: NavigationPlace::antigravity("idle-newest", "/work"),
            title: "Idle Newest".into(),
            phase: FourAppSessionKind::Idle,
            watermark: "wm-idle".into(),
            last_modified_ms: 9_999,
            last_user_view_ms: 9_999,
            updated_at_ms: 9_999,
            status_detail: None,
        });
        rows.push(FourAppLiveCandidate {
            place: NavigationPlace::antigravity("done-unread", "/work"),
            title: "Completed Unread".into(),
            phase: FourAppSessionKind::BlueDotCompleted,
            watermark: "wm-done".into(),
            last_modified_ms: 1_200,
            last_user_view_ms: 100,
            updated_at_ms: 1_200,
            status_detail: None,
        });
        rows.push(FourAppLiveCandidate {
            place: NavigationPlace::antigravity("err-older", "/work"),
            title: "Error Older".into(),
            phase: FourAppSessionKind::Error,
            watermark: "wm-err".into(),
            last_modified_ms: 1_100,
            last_user_view_ms: 1_100,
            updated_at_ms: 1_100,
            status_detail: None,
        });
        rows.push(FourAppLiveCandidate {
            place: NavigationPlace::antigravity("attn-oldest", "/work"),
            title: "Attention Oldest".into(),
            phase: FourAppSessionKind::NeedsAttention,
            watermark: "wm-attn".into(),
            last_modified_ms: 1_000,
            last_user_view_ms: 1_000,
            updated_at_ms: 1_000,
            status_detail: None,
        });

        store.update_navigation_catalog(Some(catalog(rows, "/tmp/hub")));
        let proj = store.projection();
        assert_eq!(proj.session_strip.attention_count, 2);
        assert_eq!(proj.session_strip.unread_completed_count, 1);
        assert_eq!(proj.session_strip.working_count, 7);
        let slot_titles: Vec<&str> = proj
            .session_strip
            .slots
            .iter()
            .map(|s| s.title.as_str())
            .collect();
        assert_eq!(
            slot_titles,
            vec![
                "Attention Oldest",
                "Error Older",
                "Completed Unread",
                "Working 7",
                "Working 6",
                "Working 5",
            ]
        );

        store
            .dispatch_session_strip_action(SessionStripAction::AcknowledgeAllCompleted)
            .unwrap();
        let after = store.projection();
        assert_eq!(after.session_strip.unread_completed_count, 0);
        assert_eq!(after.session_strip.attention_count, 1);
        let after_titles: Vec<&str> = after
            .session_strip
            .slots
            .iter()
            .map(|s| s.title.as_str())
            .collect();
        assert_eq!(
            after_titles,
            vec![
                "Attention Oldest",
                "Working 7",
                "Working 6",
                "Working 5",
                "Working 4",
                "Working 3",
            ]
        );
    }

    #[test]
    fn dual_source_six_layer_coexistence_lights_codex_and_antigravity_keeps_dsh_dark_and_isolates_revisions(
    ) {
        #[cfg(unix)]
        {
            use mi_transport::ActivationPayload;
            use std::os::unix::net::UnixDatagram;

            let (dir, mut store) = store();
            store
                .document_store
                .set_unified_profile_mode(false)
                .unwrap();
            let local_codex = store.local_codex_profile_id().unwrap();
            let ag_pid = store
                .find_canonical_profile_id(CanonicalAgent::Antigravity)
                .unwrap();
            store.select_and_activate_profile(&local_codex).unwrap();
            store
                .dispatch_session_strip_action(
                    crate::session_strip::SessionStripAction::BindTopSixAsSessionKeys,
                )
                .unwrap();
            store.select_and_activate_profile(&ag_pid).unwrap();
            store.six_layer_user_pinned = false;
            store.set_host_execution_enabled(true).unwrap();

            let session = {
                let _entered = store.tokio_runtime.enter();
                let (link, _) = mi_transport::MockLink::new();
                DeviceSession::new(
                    link,
                    Box::new(mi_proto::NativeFramer::default()),
                    Arc::new(mi_session::ReadOnlySchema),
                    mi_session::SessionConfig::default(),
                )
            };
            let mut running =
                crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
            running.installation.plan =
                store.projection_inputs().compiled_six_layer_plan().unwrap();
            running.set_routing_context(store.build_six_layer_routing_mode(), None);
            running.navigation = Some(store.session_navigation.dispatch.clone());
            running.receiver.arm().unwrap();
            running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
            let receiver = running.receiver.clone();
            running.start_executor(Arc::clone(&store.live_executor));
            store.six_layer_running = Some(running);

            let codex_cat = codex_observations_to_catalog(
                dir.path().join("codex-home"),
                &[
                    codex_obs(
                        "c-wait",
                        "local",
                        "Codex Waiting",
                        mi_macos::CodexObservedStatus::NeedsAttention,
                        2_000,
                        "wm-cw",
                    ),
                    codex_obs(
                        "c-work",
                        "local",
                        "Codex Running",
                        mi_macos::CodexObservedStatus::Working,
                        5_000,
                        "wm-cr",
                    ),
                ],
            );
            let ag_rows = vec![
                FourAppLiveCandidate {
                    place: NavigationPlace::antigravity("ag-done", "/work"),
                    title: "AG Done".into(),
                    phase: FourAppSessionKind::BlueDotCompleted,
                    watermark: "wm-agd".into(),
                    last_modified_ms: 4_000,
                    last_user_view_ms: 100,
                    updated_at_ms: 4_000,
                    status_detail: None,
                },
                FourAppLiveCandidate {
                    place: NavigationPlace::antigravity("ag-err", "/work"),
                    title: "AG Error".into(),
                    phase: FourAppSessionKind::Error,
                    watermark: "wm-age".into(),
                    last_modified_ms: 3_000,
                    last_user_view_ms: 3_000,
                    updated_at_ms: 3_000,
                    status_detail: None,
                },
            ];
            store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex_cat));
            store.update_navigation_catalog_for_source(
                LiveSessionSource::Antigravity,
                Some(catalog(ag_rows.clone(), "/tmp/hub")),
            );

            let acks = store.lighting_arbiter.acknowledged_watermarks.clone();
            let (l1, l2, l3, preferred) = store.six_layer_slot_snapshots(&acks);
            let entries = store
                .lighting_arbiter
                .six_layer_thstatus_entries_for_layers(&l1, &l2, &l3, preferred);
            assert_eq!(entries.len(), 18);
            assert_eq!(entries[0].k, "AG00");
            assert_eq!(entries[0].c, 0xFFAA00);
            assert_eq!(entries[0].e, 4);
            assert!(entries[0].sa);
            assert_eq!(entries[1].c, 0);
            assert_eq!(entries[1].e, 0);
            assert_eq!(entries[6].k, "AG06");
            assert_eq!(entries[6].c, 0xFF2200);
            assert_eq!(entries[6].e, 4);
            assert!(!entries[6].sa);
            assert_eq!(entries[7].k, "AG07");
            assert_eq!(entries[7].c, 0x0088FF);
            assert_eq!(entries[7].e, 1);
            assert!(!entries[7].sa);
            for dsh_entry in &entries[12..18] {
                assert_eq!(dsh_entry.c, 0);
                assert_eq!(dsh_entry.b, 0.0);
                assert_eq!(dsh_entry.e, 0);
                assert!(!dsh_entry.sa);
            }

            let rx_codex = worker(&mut store);
            assert!(receiver.push_layer1_vendor_activation(0));
            let deadline = Instant::now() + Duration::from_secs(2);
            std::thread::sleep(Duration::from_millis(20));
            let mut ag_rows_extra = ag_rows;
            ag_rows_extra.push(FourAppLiveCandidate {
                place: NavigationPlace::antigravity("ag-attn-new", "/work"),
                title: "AG Attention New".into(),
                phase: FourAppSessionKind::NeedsAttention,
                watermark: "wm-ag-new".into(),
                last_modified_ms: 8_000,
                last_user_view_ms: 8_000,
                updated_at_ms: 8_000,
                status_detail: None,
            });
            store.update_navigation_catalog_for_source(
                LiveSessionSource::Antigravity,
                Some(catalog(ag_rows_extra, "/tmp/hub")),
            );
            while store.session_navigation.pending.is_none() {
                assert!(
                    Instant::now() < deadline,
                    "Layer 1 AG00 press must not be rejected when Antigravity slots change"
                );
                store.poll_session_navigation();
                std::thread::sleep(Duration::from_millis(5));
            }
            let (place_codex, reply_codex) = rx_codex.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(
                place_codex,
                NavigationPlace::codex("c-wait", "local", "/work/codex-repo")
            );
            reply_codex.send(Ok(place_codex.clone())).unwrap();
            store.poll_session_navigation();
            assert_eq!(store.navigation_history.current(), Some(&place_codex));

            let rx_ag = worker(&mut store);
            let payload =
                serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 0)).unwrap();
            UnixDatagram::unbound()
                .unwrap()
                .send_to(&payload, receiver.path())
                .unwrap();
            std::thread::sleep(Duration::from_millis(20));
            let codex_cat_updated = codex_observations_to_catalog(
                dir.path().join("codex-home"),
                &[codex_obs(
                    "c-err-new",
                    "local",
                    "Codex Error New",
                    mi_macos::CodexObservedStatus::Error,
                    9_000,
                    "wm-ce",
                )],
            );
            store.update_navigation_catalog_for_source(
                LiveSessionSource::Codex,
                Some(codex_cat_updated),
            );
            let deadline_ag = Instant::now() + Duration::from_secs(2);
            while store.session_navigation.pending.is_none() {
                assert!(
                    Instant::now() < deadline_ag,
                    "Layer 2 AG06 press must not be rejected when Codex slots change"
                );
                store.poll_session_navigation();
                std::thread::sleep(Duration::from_millis(5));
            }
            let (place_ag, reply_ag) = rx_ag.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(
                place_ag,
                NavigationPlace::antigravity("ag-attn-new", "/work")
            );
            reply_ag.send(Ok(place_ag.clone())).unwrap();
            store.poll_session_navigation();
            assert_eq!(store.navigation_history.current(), Some(&place_ag));

            store
                .six_layer_running
                .take()
                .unwrap()
                .shutdown(&store.tokio_runtime)
                .unwrap();
        }
    }

    #[test]
    fn auto_connect_usb_startup_preserves_response_driven_lighting_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = WorkbenchStoreConfig::isolated(dir.path());
        cfg.auto_connect_usb = true;
        let store = WorkbenchStore::open(cfg).unwrap();
        assert!(store.lighting_popover.only_glow_on_attention_or_completed);
        assert!(store.lighting_arbiter.only_glow_on_attention_or_completed);
        assert!(!store.lighting_popover.glow_on_working);
        assert!(!store.lighting_arbiter.glow_on_working_sessions);
    }

    #[test]
    fn antigravity_and_codex_error_sessions_acknowledge_on_read_frontmost_jump_and_clear_all() {
        let payload = serde_json::json!({
            "err-read": {
                "summary": "Already Viewed Error",
                "status": "CASCADE_RUN_STATUS_ERROR",
                "lastModifiedTime": "2026-04-19T10:00:00Z",
                "annotations": {"lastUserViewTime": "2026-04-19T10:05:00Z"},
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "err-frontmost": {
                "summary": "Frontmost Error",
                "status": "CASCADE_RUN_STATUS_FAILED",
                "lastModifiedTime": "2026-04-19T11:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            },
            "err-unread": {
                "summary": "Unread Error",
                "status": "CASCADE_RUN_STATUS_ERROR",
                "lastModifiedTime": "2026-04-19T12:00:00Z",
                "workspaces": [{"workspaceFolderAbsolutePath": "/work/repo"}]
            }
        });
        let mut seen_running = BTreeSet::new();
        let mut transition_watermarks = BTreeMap::new();
        let (rows, _, front_ack) = classify_antigravity_trajectory_summaries(
            payload.as_object().unwrap(),
            Some("err-frontmost"),
            &mut seen_running,
            &mut transition_watermarks,
        );
        let phase_of = |cid: &str| {
            rows.iter()
                .find(|r| r.place == NavigationPlace::antigravity(cid, "/work/repo"))
                .unwrap()
                .phase
        };
        assert_eq!(phase_of("err-read"), FourAppSessionKind::Idle);
        assert_eq!(phase_of("err-frontmost"), FourAppSessionKind::Idle);
        assert_eq!(phase_of("err-unread"), FourAppSessionKind::Error);
        assert_eq!(
            front_ack.as_ref().map(|(p, _)| p),
            Some(&NavigationPlace::antigravity("err-frontmost", "/work/repo"))
        );

        let (dir, mut store) = store();
        let err_place = NavigationPlace::antigravity("err-unread", "/work/repo");
        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(catalog(rows, "/tmp/hub")),
        );
        assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");

        let rx = worker(&mut store);
        store.request_session_navigation(err_place.clone());
        let (target, reply) = rx.recv().unwrap();
        assert_eq!(target, err_place);
        reply.send(Ok(err_place)).unwrap();
        store.poll_session_navigation();
        assert_eq!(store.projection().canvas.underglow_hex, "#000000");
        assert_eq!(store.projection().session_strip.attention_count, 0);

        let codex_cat = codex_observations_to_catalog(
            dir.path().join("codex-home"),
            &[codex_obs(
                "c-err-1",
                "local",
                "Codex Unread Fail",
                mi_macos::CodexObservedStatus::Error,
                5_000,
                "wm-cerr-1",
            )],
        );
        let local_codex = store.local_codex_profile_id().unwrap();
        store.select_and_activate_profile(&local_codex).unwrap();
        store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex_cat));
        assert_eq!(store.projection().canvas.underglow_hex, "#FF2200");

        store
            .dispatch_session_strip_action(SessionStripAction::AcknowledgeAllCompleted)
            .unwrap();
        assert_eq!(store.projection().canvas.underglow_hex, "#000000");
        assert_eq!(store.projection().session_strip.attention_count, 0);
    }

    #[test]
    fn source_exit_clears_stale_attention_leds_while_repeated_none_polls_do_not_churn_revision_or_drop_back(
    ) {
        #[cfg(unix)]
        {
            use mi_transport::ActivationPayload;
            use std::os::unix::net::UnixDatagram;

            let (dir, mut store) = store();
            let ag_pid = store
                .find_canonical_profile_id(CanonicalAgent::Antigravity)
                .unwrap();
            store.select_and_activate_profile(&ag_pid).unwrap();
            store
                .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
                    slot: 6,
                    action_id: "navigate-back".into(),
                })
                .unwrap();
            store.six_layer_user_pinned = false;
            store.set_host_execution_enabled(true).unwrap();

            let session = {
                let _entered = store.tokio_runtime.enter();
                let (link, _) = mi_transport::MockLink::new();
                DeviceSession::new(
                    link,
                    Box::new(mi_proto::NativeFramer::default()),
                    Arc::new(mi_session::ReadOnlySchema),
                    mi_session::SessionConfig::default(),
                )
            };
            let mut running =
                crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
            running.installation.plan =
                store.projection_inputs().compiled_six_layer_plan().unwrap();
            running.set_routing_context(store.build_six_layer_routing_mode(), None);
            running.navigation = Some(store.session_navigation.dispatch.clone());
            running.receiver.arm().unwrap();
            running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
            let receiver = running.receiver.clone();
            running.observed_layer.store(2, Ordering::Release);
            let first_verified = running.first_event_verified.clone();
            running.start_executor(Arc::clone(&store.live_executor));
            store.six_layer_running = Some(running);

            store.update_navigation_catalog_for_source(
                LiveSessionSource::Antigravity,
                Some(catalog(
                    vec![FourAppLiveCandidate {
                        place: NavigationPlace::antigravity("ag-wait", "/work"),
                        title: "AG Waiting".into(),
                        phase: FourAppSessionKind::NeedsAttention,
                        watermark: "wm-wait".into(),
                        last_modified_ms: 2_000,
                        last_user_view_ms: 2_000,
                        updated_at_ms: 2_000,
                        status_detail: None,
                    }],
                    "/tmp/hub",
                )),
            );
            assert_eq!(store.projection().canvas.underglow_hex, "#FFAA00");
            assert_eq!(store.projection().session_strip.attention_count, 1);

            let back_payload =
                serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 6)).unwrap();
            UnixDatagram::unbound()
                .unwrap()
                .send_to(&back_payload, receiver.path())
                .unwrap();
            let delivery_deadline = Instant::now() + Duration::from_secs(2);
            while !first_verified.load(Ordering::Acquire) {
                assert!(Instant::now() < delivery_deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(15));

            store.update_navigation_catalog_for_source(LiveSessionSource::Antigravity, None);
            assert_eq!(store.projection().canvas.underglow_hex, "#000000");
            assert_eq!(store.projection().session_strip.attention_count, 0);
            assert_eq!(store.session_navigation.queued_intents.len(), 1);
            assert_eq!(
                store.session_navigation.queued_intents[0].command,
                NavigationCommand::Back
            );

            let rev_after_exit = {
                let slots = store.session_navigation.dispatch.slots.lock().unwrap();
                (
                    slots.revision,
                    slots.antigravity_revision,
                    slots.codex_revision,
                )
            };
            let gen_after_exit = store.projection_generation();

            store.update_navigation_catalog_for_source(LiveSessionSource::Antigravity, None);
            let rev_after_repeat = {
                let slots = store.session_navigation.dispatch.slots.lock().unwrap();
                (
                    slots.revision,
                    slots.antigravity_revision,
                    slots.codex_revision,
                )
            };
            assert_eq!(rev_after_repeat, rev_after_exit);
            assert_eq!(store.projection_generation(), gen_after_exit);
            assert_eq!(store.projection().canvas.underglow_hex, "#000000");
            assert_eq!(store.session_navigation.queued_intents.len(), 1);

            store
                .six_layer_running
                .take()
                .unwrap()
                .shutdown(&store.tokio_runtime)
                .unwrap();
        }
    }

    #[test]
    fn reassigned_board_layer_aligns_source_cross_layer_back_ignores_slot_churn_and_manual_pin_unpin_resyncs(
    ) {
        #[cfg(unix)]
        {
            use mi_transport::ActivationPayload;
            use std::os::unix::net::UnixDatagram;

            let (dir, mut store) = store();
            store
                .document_store
                .set_unified_profile_mode(false)
                .unwrap();
            let local_codex = store.local_codex_profile_id().unwrap();
            let ag_pid = store
                .find_canonical_profile_id(CanonicalAgent::Antigravity)
                .unwrap();
            store.select_and_activate_profile(&local_codex).unwrap();
            store
                .dispatch_session_strip_action(SessionStripAction::BindTopSixAsSessionKeys)
                .unwrap();
            store
                .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
                    slot: 6,
                    action_id: "navigate-back".into(),
                })
                .unwrap();
            store.select_and_activate_profile(&ag_pid).unwrap();
            store
                .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
                    slot: 6,
                    action_id: "navigate-back".into(),
                })
                .unwrap();
            store.six_layer_user_pinned = false;
            store.set_host_execution_enabled(true).unwrap();

            let session = {
                let _entered = store.tokio_runtime.enter();
                let (link, _) = mi_transport::MockLink::new();
                DeviceSession::new(
                    link,
                    Box::new(mi_proto::NativeFramer::default()),
                    Arc::new(mi_session::ReadOnlySchema),
                    mi_session::SessionConfig::default(),
                )
            };
            let session_id = session.id;
            let mut running =
                crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
            running.installation.plan =
                store.projection_inputs().compiled_six_layer_plan().unwrap();
            running.set_routing_context(store.build_six_layer_routing_mode(), None);
            running.navigation = Some(store.session_navigation.dispatch.clone());
            running.receiver.arm().unwrap();
            running.set_execution_policy(true, true, Instant::now() - Duration::from_secs(1));
            let receiver = running.receiver.clone();
            running.start_executor(Arc::clone(&store.live_executor));
            store.six_layer_running = Some(running);
            store
                .assign_board_layer(
                    mi_model::board_layers::BoardLayer::ALL[1],
                    Some(local_codex.clone()),
                )
                .unwrap();

            let codex_place = NavigationPlace::codex("c-reassigned", "local", "/work/codex-repo");
            let codex_cat = codex_observations_to_catalog(
                dir.path().join("codex-home"),
                &[codex_obs(
                    "c-reassigned",
                    "local",
                    "Codex On Layer 2",
                    mi_macos::CodexObservedStatus::NeedsAttention,
                    3_000,
                    "wm-cr2",
                )],
            );
            store.update_navigation_catalog_for_source(LiveSessionSource::Codex, Some(codex_cat));
            let ag_place = NavigationPlace::antigravity("ag-1", "/work/ag-repo");
            store.update_navigation_catalog_for_source(
                LiveSessionSource::Antigravity,
                Some(catalog(
                    vec![FourAppLiveCandidate {
                        place: ag_place.clone(),
                        title: "AG Idle".into(),
                        phase: FourAppSessionKind::Idle,
                        watermark: "wm-ag1".into(),
                        last_modified_ms: 1_000,
                        last_user_view_ms: 1_000,
                        updated_at_ms: 1_000,
                        status_detail: None,
                    }],
                    "/tmp/hub",
                )),
            );

            assert_eq!(store.projection().canvas.underglow_hex, "#FFAA00");

            let rx1 = worker(&mut store);
            let payload_l2_slot0 =
                serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 0)).unwrap();
            UnixDatagram::unbound()
                .unwrap()
                .send_to(&payload_l2_slot0, receiver.path())
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while store.session_navigation.pending.is_none() {
                assert!(Instant::now() < deadline);
                store.poll_session_navigation();
                std::thread::sleep(Duration::from_millis(5));
            }
            let (jumped_codex, reply1) = rx1.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(jumped_codex, codex_place);
            reply1.send(Ok(codex_place.clone())).unwrap();
            store.poll_session_navigation();

            let rx2 = worker(&mut store);
            store.request_session_navigation(ag_place.clone());
            let (_, reply2) = rx2.recv().unwrap();
            reply2.send(Ok(ag_place.clone())).unwrap();
            store.poll_session_navigation();
            assert_eq!(store.navigation_history.current(), Some(&ag_place));

            let rx_back = worker(&mut store);
            let payload_l2_back =
                serde_json::to_vec(&ActivationPayload::new(receiver.generation(), 6)).unwrap();
            UnixDatagram::unbound()
                .unwrap()
                .send_to(&payload_l2_back, receiver.path())
                .unwrap();
            std::thread::sleep(Duration::from_millis(20));
            store.update_navigation_catalog_for_source(
                LiveSessionSource::Antigravity,
                Some(catalog(
                    vec![
                        FourAppLiveCandidate {
                            place: ag_place,
                            title: "AG Idle".into(),
                            phase: FourAppSessionKind::Idle,
                            watermark: "wm-ag1".into(),
                            last_modified_ms: 1_000,
                            last_user_view_ms: 1_000,
                            updated_at_ms: 1_000,
                            status_detail: None,
                        },
                        FourAppLiveCandidate {
                            place: NavigationPlace::antigravity("ag-2", "/work/ag-repo"),
                            title: "AG Extra".into(),
                            phase: FourAppSessionKind::Working,
                            watermark: "wm-ag2".into(),
                            last_modified_ms: 4_000,
                            last_user_view_ms: 4_000,
                            updated_at_ms: 4_000,
                            status_detail: None,
                        },
                    ],
                    "/tmp/hub",
                )),
            );
            let back_deadline = Instant::now() + Duration::from_secs(2);
            while store.session_navigation.pending.is_none() {
                assert!(
                    Instant::now() < back_deadline,
                    "cross-layer Back must not fail with blocked:session_slots_changed"
                );
                store.poll_session_navigation();
                std::thread::sleep(Duration::from_millis(5));
            }
            let (back_target, reply_back) = rx_back.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(back_target, codex_place);
            reply_back.send(Ok(codex_place)).unwrap();
            store.poll_session_navigation();

            store
                .assign_board_layer(
                    mi_model::board_layers::BoardLayer::ALL[1],
                    Some(ag_pid.clone()),
                )
                .unwrap();
            store.select_and_activate_profile(&ag_pid).unwrap();
            assert!(store.six_layer_user_pinned);
            store.refresh_four_app_lighting();
            let pinned_entries = store.lighting_arbiter.last_six_layer_entries().unwrap();
            assert!(pinned_entries[12..18]
                .iter()
                .all(|e| e.c == 0 && e.e == 0 && !e.sa));
            assert_eq!(pinned_entries[0].c, 0);

            store.handle_v070_profile_layer_changed(session_id, 0, 1);
            assert!(!store.six_layer_user_pinned);
            let unpinned_entries = store.lighting_arbiter.last_six_layer_entries().unwrap();
            assert_eq!(unpinned_entries[0].c, 0xFFAA00);
            assert!(unpinned_entries[0].sa);

            store
                .six_layer_running
                .take()
                .unwrap()
                .shutdown(&store.tokio_runtime)
                .unwrap();
        }
    }

    #[test]
    fn slot_and_layout_actions_immediately_refresh_six_layer_thstatus_entries() {
        let (dir, mut store) = store();
        let ag_pid = store
            .find_canonical_profile_id(CanonicalAgent::Antigravity)
            .unwrap();
        store.select_and_activate_profile(&ag_pid).unwrap();
        store.six_layer_user_pinned = false;

        let session = {
            let _entered = store.tokio_runtime.enter();
            let (link, _) = mi_transport::MockLink::new();
            DeviceSession::new(
                link,
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        let mut template_running =
            crate::six_layer_runtime::RunningSixLayer::isolated(session, dir.path());
        template_running.installation.plan =
            store.projection_inputs().compiled_six_layer_plan().unwrap();
        store.six_layer_state.installation = Some(template_running.installation.clone());
        template_running.shutdown(&store.tokio_runtime).unwrap();

        store.update_navigation_catalog_for_source(
            LiveSessionSource::Antigravity,
            Some(catalog(
                vec![FourAppLiveCandidate {
                    place: NavigationPlace::antigravity("ag-attn", "/work"),
                    title: "AG Attention".into(),
                    phase: FourAppSessionKind::NeedsAttention,
                    watermark: "wm-attn".into(),
                    last_modified_ms: 5_000,
                    last_user_view_ms: 5_000,
                    updated_at_ms: 5_000,
                    status_detail: None,
                }],
                "/tmp/hub",
            )),
        );
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0xFFAA00
        );

        store
            .dispatch_canvas_action(crate::canvas::CanvasAction::SelectLogicalSlot(0))
            .unwrap();
        store
            .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
            .unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0
        );

        store.undo_draft(false).unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0xFFAA00
        );

        store
            .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
            .unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0
        );

        store
            .dispatch_canvas_action(crate::canvas::CanvasAction::AssignSlotAction {
                slot: 0,
                action_id: "slot-open-0".into(),
            })
            .unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0xFFAA00
        );

        store
            .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
            .unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0
        );

        store
            .dispatch_session_strip_action(SessionStripAction::BindTopSixAsSessionKeys)
            .unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0xFFAA00
        );

        store
            .dispatch_inspector_action(crate::inspector::InspectorAction::UnassignSelectedSlot)
            .unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0
        );

        store
            .dispatch_session_strip_action(SessionStripAction::RestoreDefaultLayout)
            .unwrap();
        assert_eq!(
            store.lighting_arbiter.last_six_layer_entries().unwrap()[6].c,
            0xFFAA00
        );
    }
}
