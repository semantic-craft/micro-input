use crate::karabiner::{self, ConfigPatch};
use mi_model::apply::AppliedSixLayerPlan;
use mi_model::host_router::ResolvedHostAction;
use mi_transport::TargetKeyboard;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Instant,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum InstallationStatus {
    Applying,
    Applied,
    RecoveryRequired,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installation {
    pub status: InstallationStatus,
    pub plan: AppliedSixLayerPlan,
    pub target: TargetKeyboard,
    pub profile_index: u32,
    pub backup: PathBuf,
    pub config: ConfigPatch,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedSixLayerState {
    pub version: u8,
    #[serde(
        default,
        rename = "cindy_native_paused_confirmed",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) legacy_native_paused_confirmation: Option<bool>,
    pub installation: Option<Installation>,
}

impl SavedSixLayerState {
    pub fn migrate_saved_encoder_defaults(
        &mut self,
        doc: &mi_model::document::LocalDocumentV2,
    ) -> bool {
        self.installation
            .as_mut()
            .is_some_and(|inst| inst.plan.migrate_starter_defaults(doc))
    }
}

impl Default for SavedSixLayerState {
    fn default() -> Self {
        Self {
            version: 1,
            legacy_native_paused_confirmation: None,
            installation: None,
        }
    }
}

const MAX_RUNTIME_STATE_BYTES: u64 = 1024 * 1024;

pub fn load(path: &Path) -> Result<SavedSixLayerState, String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        match mi_model::private_fs::verify_existing_private_dir(parent) {
            Ok(_) => {}
            Err(mi_model::private_fs::PrivateDirError::Missing) => {
                return Ok(SavedSixLayerState::default());
            }
            Err(err) => {
                return Err(format!("六层运行记录目录不安全：{err:?}"));
            }
        }
    }
    let Some(file) = mi_model::private_fs::open_verified_readonly_file_optional(path)? else {
        return Ok(SavedSixLayerState::default());
    };
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if meta.len() > MAX_RUNTIME_STATE_BYTES {
        return Err("六层运行记录文件超过大小上限".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    use std::io::Read;
    file.take(MAX_RUNTIME_STATE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_RUNTIME_STATE_BYTES {
        return Err("六层运行记录文件超过大小上限".into());
    }
    let saved: SavedSixLayerState = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if saved.version != 1 {
        return Err("不支持此六层运行记录版本".into());
    }
    Ok(saved)
}

pub fn save(path: &Path, state: &SavedSixLayerState) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
    if let Ok(expected) = fs::read(path) {
        return karabiner::replace_if_unchanged(path, &expected, &bytes);
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        fs::File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct ExecutionPolicy {
    pub(super) state: Mutex<ExecutionPolicyState>,
}

#[derive(Default)]
pub(super) struct ExecutionPolicyState {
    pub(super) enabled: bool,
    pub(super) commands: bool,
    pub(super) epoch: u64,
    pub(super) admit_after: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ExecutionAdmission {
    pub(super) epoch: u64,
    pub(super) received_at: Instant,
}

impl ExecutionPolicy {
    pub(super) fn set(&self, enabled: bool, commands: bool, now: Instant) {
        let mut state = self.state.lock().unwrap();
        if state.enabled != enabled || state.commands != commands {
            state.enabled = enabled;
            state.commands = commands;
            state.epoch += 1;
            state.admit_after = Some(now);
        }
    }

    pub(super) fn capture(&self, received_at: Instant) -> ExecutionAdmission {
        ExecutionAdmission {
            epoch: self.state.lock().unwrap().epoch,
            received_at,
        }
    }

    pub(super) fn admits(
        &self,
        admission: ExecutionAdmission,
        action: &ResolvedHostAction,
    ) -> bool {
        let state = self.state.lock().unwrap();
        state.epoch == admission.epoch
            && state.enabled
            && state
                .admit_after
                .is_none_or(|after| admission.received_at >= after)
            && (!matches!(action, ResolvedHostAction::ShellCommand { .. }) || state.commands)
    }
}

pub const SLOTS_PER_LAYER: usize = 20;
pub type HostAction = ResolvedHostAction;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedProfilePlan {
    pub profile_id: String,
    pub bundle_id: Option<String>,
    pub actions: [Option<HostAction>; SLOTS_PER_LAYER],
    pub encoder_hold_action: Option<HostAction>,
}

impl PinnedProfilePlan {
    pub fn has_any_action(&self) -> bool {
        self.actions.iter().any(Option::is_some) || self.encoder_hold_action.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SixLayerRoutingMode {
    Locked(Box<PinnedProfilePlan>),
    ManualPinned(Box<PinnedProfilePlan>),
    BoardLayers {
        layer_one: Option<Box<PinnedProfilePlan>>,
        layer_two: Option<Box<PinnedProfilePlan>>,
        layer_three: Option<Box<PinnedProfilePlan>>,
        layer_four: Option<Box<PinnedProfilePlan>>,
    },
}

impl Default for SixLayerRoutingMode {
    fn default() -> Self {
        Self::BoardLayers {
            layer_one: None,
            layer_two: None,
            layer_three: None,
            layer_four: None,
        }
    }
}
