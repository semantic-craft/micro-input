use crate::store::*;
use std::sync::mpsc;

pub(in crate::store) const CODEX_CATALOG_TTL: Duration = Duration::from_secs(45);
pub(in crate::store) const ANTIGRAVITY_CATALOG_TTL: Duration = Duration::from_secs(45);

#[derive(Default)]
struct SourceHeartbeat {
    published: AtomicU64,
    observed: AtomicU64,
}

pub(in crate::store) struct LiveHeartbeats {
    origin: Instant,
    antigravity: SourceHeartbeat,
    codex: SourceHeartbeat,
}

impl LiveHeartbeats {
    pub(in crate::store) fn new(origin: Instant) -> Self {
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
    pub(in crate::store) fn refresh(
        &self,
        source: LiveSessionSource,
        at: Instant,
        unchanged: bool,
    ) -> bool {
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

    pub(in crate::store) fn expired(&self, catalog: &NavigationCatalog, evict: bool) -> bool {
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

pub(crate) use crate::runtime::navigation::{
    AntigravityInstance, CatalogInstance, NavigationCatalog, NavigationCommand, NavigationDispatch,
    PhysicalNavigationIntent, SlotRevision,
};
#[derive(Clone)]
pub(crate) enum NavigationInputLease {
    SixLayer(String, crate::six_layer_runtime::ExecutionAdmission),
    Vendor(u64),
}

pub(in crate::store) struct PendingNavigation {
    pub(in crate::store) place: NavigationPlace,
    pub(in crate::store) watermark: String,
    pub(in crate::store) acknowledged_at_request: Option<String>,
    pub(in crate::store) instance: Option<CatalogInstance>,
    pub(in crate::store) history: NavigationHistory,
    pub(in crate::store) history_base: NavigationHistory,
    pub(in crate::store) input_generation: Option<NavigationInputLease>,
    pub(in crate::store) cancelled: Arc<AtomicBool>,
    pub(in crate::store) result: mpsc::Receiver<Result<NavigationPlace, String>>,
    pub(in crate::store) profile: String,
    pub(in crate::store) binding: String,
}

#[cfg(test)]
pub(in crate::store) type NavigationTestWorker =
    Box<dyn FnOnce(NavigationPlace, mpsc::SyncSender<Result<NavigationPlace, String>>)>;

pub(in crate::store) struct NavigationCommandRequest {
    pub command: NavigationCommand,
    pub intent_source: Option<LiveSessionSource>,
    pub revision: Option<u64>,
    pub input_generation: Option<NavigationInputLease>,
    pub profile: String,
    pub binding: String,
    pub commit: bool,
}

pub(in crate::store) struct SessionNavigation {
    pub catalog: Option<NavigationCatalog>,
    pub antigravity_catalog: Option<NavigationCatalog>,
    pub codex_catalog: Option<NavigationCatalog>,
    pub unified_slot_table: FourAppSlotTable,
    pub extra_inbox_feeds: BTreeMap<CanonicalAgent, Vec<FourAppLiveCandidate>>,
    pub dispatch: NavigationDispatch,
    #[cfg(test)]
    pub(in crate::store) sent_intents: mpsc::Receiver<()>,
    pub(in crate::store) intents: mpsc::Receiver<PhysicalNavigationIntent>,
    pub(in crate::store) queued_intents: std::collections::VecDeque<PhysicalNavigationIntent>,
    pub(in crate::store) pending: Option<PendingNavigation>,
    #[cfg(test)]
    pub(in crate::store) test_worker: Option<NavigationTestWorker>,
}
impl SessionNavigation {
    pub(in crate::store) fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(in crate::store) fn catalog_for_source(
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

    pub(in crate::store) fn source_for_place(place: &NavigationPlace) -> Option<LiveSessionSource> {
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

    pub(in crate::store) fn catalog_for_place(
        &self,
        place: &NavigationPlace,
    ) -> Option<&NavigationCatalog> {
        Self::source_for_place(place).and_then(|src| self.catalog_for_source(src))
    }
}

impl Default for SessionNavigation {
    fn default() -> Self {
        let (tx, intents) = mpsc::sync_channel(16);
        #[cfg(test)]
        let (sent, sent_intents) = mpsc::channel();
        Self {
            catalog: None,
            antigravity_catalog: None,
            codex_catalog: None,
            unified_slot_table: FourAppSlotTable::new(),
            extra_inbox_feeds: BTreeMap::new(),
            dispatch: NavigationDispatch {
                slots: Arc::new(Mutex::new(SlotRevision::default())),
                tx,
                #[cfg(test)]
                sent,
            },
            #[cfg(test)]
            sent_intents,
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

pub(in crate::store) fn normalize_workspace_path(raw: &str) -> Option<String> {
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

    pub(in crate::store) fn rebuild_unified_inbox_table(
        &mut self,
    ) -> crate::agent_inbox_bus::MergedInboxFrame {
        let acks = self.lighting_arbiter.view().acknowledged_watermarks.clone();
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

    pub(in crate::store) fn sync_active_navigation_catalog_mirror(&mut self) {
        let active = self.desired_live_session_source();
        self.session_navigation.catalog = match active {
            LiveSessionSource::Antigravity => self.session_navigation.antigravity_catalog.clone(),
            LiveSessionSource::Codex => self.session_navigation.codex_catalog.clone(),
        };
    }

    pub(in crate::store) fn refresh_navigation_revision(&mut self) {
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
        let unified_active = self.effective_unified_inbox();
        let unified_slots = self
            .session_navigation
            .unified_slot_table
            .slot_table()
            .slots();

        let mut current = self.session_navigation.dispatch.slots.lock().unwrap();
        current.refresh(
            desired,
            unified_active,
            ag_instance,
            codex_instance,
            ag_slots,
            codex_slots,
            unified_slots,
        );
    }
    pub(in crate::store) fn cancel_session_navigation(&mut self) {
        if let Some(pending) = &self.session_navigation.pending {
            pending.cancelled.store(true, Ordering::Release);
        }
        while self.session_navigation.intents.try_recv().is_ok() {}
        self.session_navigation.queued_intents.clear();
        let unified_active = self.effective_unified_inbox();
        let mut slots = self.session_navigation.dispatch.slots.lock().unwrap();
        slots.invalidate(unified_active, None);
    }

    pub(in crate::store) fn cancel_session_navigation_for_source(
        &mut self,
        source: LiveSessionSource,
    ) {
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
        slots.invalidate(unified_active, Some((source, desired)));
    }

    pub(in crate::store) fn cancel_physical_session_navigation(&mut self) {
        if let Some(pending) = &self.session_navigation.pending {
            if pending.input_generation.is_some() {
                pending.cancelled.store(true, Ordering::Release);
            }
        }
        while self.session_navigation.intents.try_recv().is_ok() {}
        self.session_navigation.queued_intents.clear();
        let unified_active = self.effective_unified_inbox();
        let mut slots = self.session_navigation.dispatch.slots.lock().unwrap();
        slots.invalidate(unified_active, None);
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
}
