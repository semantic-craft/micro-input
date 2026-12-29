use super::LiveSessionSource;
use crate::session_strip::FourAppLiveCandidate;
use mi_model::{
    host_router::ResolvedHostAction, navigation_history::NavigationPlace, slot_table::SLOT_COUNT,
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    time::Instant,
};
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExecutionAdmission {
    pub(crate) epoch: u64,
    pub(crate) received_at: Instant,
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
    pub(crate) targets: Vec<Option<NavigationPlace>>,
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
    #[cfg(test)]
    pub sent: mpsc::Sender<()>,
}
pub(crate) struct PhysicalNavigationIntent {
    pub command: NavigationCommand,
    pub source: Option<LiveSessionSource>,
    pub revision: u64,
    pub input_generation: String,
    pub admission: ExecutionAdmission,
    pub received_at: Instant,
    pub profile: String,
    pub binding: String,
}

impl SlotRevision {
    pub(crate) fn refresh(
        &mut self,
        desired: LiveSessionSource,
        unified_active: bool,
        ag_instance: Option<&CatalogInstance>,
        codex_instance: Option<&CatalogInstance>,
        ag_slots: &[mi_model::slot_table::SlotEntry; SLOT_COUNT],
        codex_slots: &[mi_model::slot_table::SlotEntry; SLOT_COUNT],
        unified_slots: &[mi_model::slot_table::SlotEntry; SLOT_COUNT],
    ) {
        let (active_instance, active_slots) = match desired {
            LiveSessionSource::Antigravity => (ag_instance, ag_slots),
            LiveSessionSource::Codex => (codex_instance, codex_slots),
        };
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
            let ag_inst_changed = self.antigravity_instance.as_ref() != ag_instance;
            let codex_inst_changed = self.codex_instance.as_ref() != codex_instance;
            let unified_targets_changed = !same_slice(&self.unified_targets, unified_slots);
            let mirrored = self.unified_revision > 0
                && self.revision == self.unified_revision
                && self.antigravity_revision == self.unified_revision
                && self.codex_revision == self.unified_revision;
            if !unified_targets_changed && !ag_inst_changed && !codex_inst_changed && mirrored {
                return;
            }
            let next_rev = self
                .unified_revision
                .max(self.revision)
                .max(self.antigravity_revision)
                .max(self.codex_revision)
                + 1;
            self.unified_targets = unified_slots.iter().map(|s| s.place.clone()).collect();
            self.targets = self.unified_targets.clone();
            self.antigravity_targets = ag_slots.iter().map(|s| s.place.clone()).collect();
            self.codex_targets = codex_slots.iter().map(|s| s.place.clone()).collect();
            self.antigravity_instance = ag_instance.cloned();
            self.codex_instance = codex_instance.cloned();
            self.instance = active_instance.cloned();
            self.unified_revision = next_rev;
            self.revision = next_rev;
            self.antigravity_revision = next_rev;
            self.codex_revision = next_rev;
            self.changed_at = Instant::now();
            return;
        }
        let ag_changed = self.antigravity_instance.as_ref() != ag_instance
            || !same_slice(&self.antigravity_targets, ag_slots);
        let codex_changed = self.codex_instance.as_ref() != codex_instance
            || !same_slice(&self.codex_targets, codex_slots);
        let active_changed =
            self.instance.as_ref() != active_instance || !same_slice(&self.targets, active_slots);
        if !ag_changed && !codex_changed && !active_changed {
            return;
        }
        let now = Instant::now();
        if ag_changed {
            self.antigravity_targets = ag_slots.iter().map(|s| s.place.clone()).collect();
            self.antigravity_instance = ag_instance.cloned();
            self.antigravity_revision += 1;
        }
        if codex_changed {
            self.codex_targets = codex_slots.iter().map(|s| s.place.clone()).collect();
            self.codex_instance = codex_instance.cloned();
            self.codex_revision += 1;
        }
        if active_changed {
            self.targets = active_slots.iter().map(|s| s.place.clone()).collect();
            self.instance = active_instance.cloned();
            self.revision += 1;
        }
        self.changed_at = now;
    }
}

impl SlotRevision {
    /// Unified routing mirrors one generation across all producers. Otherwise
    /// a source change invalidates the active view only when it shows that source.
    pub(crate) fn invalidate(
        &mut self,
        unified: bool,
        changed: Option<(LiveSessionSource, LiveSessionSource)>,
    ) {
        if unified {
            let next = self
                .unified_revision
                .max(self.revision)
                .max(self.antigravity_revision)
                .max(self.codex_revision)
                + 1;
            self.unified_revision = next;
            self.revision = next;
            self.antigravity_revision = next;
            self.codex_revision = next;
        } else if let Some((source, active)) = changed {
            match source {
                LiveSessionSource::Antigravity => self.antigravity_revision += 1,
                LiveSessionSource::Codex => self.codex_revision += 1,
            }
            if source == active {
                self.revision += 1;
            }
            self.unified_revision += 1;
        } else {
            self.revision += 1;
            self.antigravity_revision += 1;
            self.codex_revision += 1;
            self.unified_revision += 1;
        }
        self.changed_at = Instant::now();
    }
}
