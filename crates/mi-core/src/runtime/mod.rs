//! Events and commands shared by the workbench and the hardware workers.
pub(crate) mod device;
pub(crate) mod navigation;
use crate::{overlay::CheatSheetNotificationKind, sidebar::CanonicalAgent};
use mi_session::InputEvent;
use navigation::NavigationCatalog;
use serde::{Deserialize, Serialize};
use std::{future::Future, pin::Pin};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareAutoAcceptanceReceipt {
    pub schema_version: u32,
    pub status: String,
    pub session_id: u64,
    pub backend: String,
    #[serde(default)]
    pub exclusive_vendor: bool,
    pub product: String,
    pub vid_pid: String,
    pub device_path: String,
    pub firmware_version: String,
    pub profile_index: Option<u32>,
    pub layer_index: Option<u32>,
    pub keymap_size: u64,
    pub keymap_sha1: String,
    pub keymap_sha256: String,
    pub smart_actions_present: bool,
    pub smart_actions_size: Option<u64>,
    pub smart_actions_sha1: Option<String>,
    pub lighting_rgbcfg_synced: bool,
    pub lighting_preview_synced: bool,
    pub lighting_thstatus_synced: bool,
    pub timestamp_ms: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveSessionSource {
    Antigravity,
    Codex,
}

impl LiveSessionSource {
    pub fn agent(self) -> CanonicalAgent {
        match self {
            Self::Antigravity => CanonicalAgent::Antigravity,
            Self::Codex => CanonicalAgent::Codex,
        }
    }
}

#[derive(Debug)]
pub enum HardwareLoopEvent {
    Input(InputEvent),
    Disconnected {
        session_id: u64,
    },
    DiscoveryChanged {
        epoch: u64,
    },

    HardwareAutoAccepted {
        session_id: u64,
        receipt: HardwareAutoAcceptanceReceipt,
        synced_lighting_digest: Option<String>,
    },
    LiveCandidatesUpdated {
        epoch: u64,
        source: LiveSessionSource,
        catalog: Option<NavigationCatalog>,
    },
    V070CapabilityOutcome {
        session_id: u64,
        seq: u64,
        result: Result<crate::v070_hardware::V070BridgeOutcome, String>,
    },
    V070ProfileLayerChanged {
        session_id: u64,
        profile_index: u8,
        layer_index: u8,
    },
    CheatSheetNotification {
        session_id: u64,
        ingress_sequence: u64,
        kind: CheatSheetNotificationKind,
    },
    EncoderHoldTimer {
        session_id: u64,
        hold_generation: u64,
    },
    LightingPreviewStarted {
        generation: u64,
        result: Result<Box<dyn LightingPreviewHandle>, String>,
    },
    LightingPreviewEnded {
        generation: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LightingPreviewPhase {
    Starting,
    Active,
    Stopped,
    Unknown(String),
}

pub type LightingPreviewEndFuture =
    Pin<Box<dyn Future<Output = LightingPreviewPhase> + Send + 'static>>;

pub trait LightingPreviewHandle: Send + Sync + std::fmt::Debug {
    fn update(
        &self,
        zone: mi_model::lighting::Zone,
        edit: mi_model::lighting::Edit,
    ) -> Result<(), String>;
    fn replace(&self, lights: mi_model::lighting::Lighting) -> Result<(), String>;
    fn phase(&self) -> LightingPreviewPhase;
    fn end_future(&self) -> LightingPreviewEndFuture;
    #[cfg(test)]
    fn wait_finished(&self) -> LightingPreviewEndFuture {
        panic!("preview fixture has no terminal-state observer")
    }
    fn detach_on_drop(&self);
}
