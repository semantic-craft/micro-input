use crate::v070_hardware::{V070BridgeOutcome, V070SnapshotPayload, ValidatedV070DeviceCommand};
use mi_session::DeviceSession;
#[derive(Debug, Clone)]
pub(crate) struct V070BridgeCommand {
    pub seq: u64,
    pub command: ValidatedV070DeviceCommand,
    pub document_dir: std::path::PathBuf,
    pub active_six_layer_backup: Option<std::path::PathBuf>,
}

fn write_private_backup_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let parent = path
        .parent()
        .ok_or_else(|| "备份目录路径缺失".to_string())?;
    let tmp = path.with_extension("v070.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|e| e.to_string())?;
    }
    if std::fs::read(&tmp).map_err(|e| e.to_string())? != bytes {
        let _ = std::fs::remove_file(&tmp);
        return Err("备份写后读回不一致".into());
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| e.to_string())?;
    std::fs::File::open(parent)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn sync_six_layer_backup_after_joystick_write(
    backup_dir: &std::path::Path,
    pre_write_keymap: &[u8],
    post_write_keymap: &[u8],
) -> Result<(), String> {
    let planned_path = backup_dir.join("planned-keymap.json");
    if !planned_path.is_file() {
        return Ok(());
    }
    let current_planned = std::fs::read(&planned_path).map_err(|e| e.to_string())?;
    if current_planned != pre_write_keymap {
        return Ok(());
    }
    let prev_planned_path = backup_dir.join("previous-planned-keymap.json");
    if !prev_planned_path.exists() {
        write_private_backup_file(&prev_planned_path, pre_write_keymap)?;
    }
    write_private_backup_file(&planned_path, post_write_keymap)?;
    let manifest_path = backup_dir.join("manifest.json");
    if manifest_path.is_file() {
        if let Ok(raw_manifest) = std::fs::read(&manifest_path) {
            if let Ok(mut manifest) = serde_json::from_slice::<serde_json::Value>(&raw_manifest) {
                if let Some(obj) = manifest.as_object_mut() {
                    obj.insert(
                        "planned_keymap_sha256".into(),
                        serde_json::Value::String(crate::lighting_arbiter::sha256_hex(
                            post_write_keymap,
                        )),
                    );
                    if !obj.contains_key("previous_planned_keymap_sha256")
                        && prev_planned_path.is_file()
                    {
                        if let Ok(prev_bytes) = std::fs::read(&prev_planned_path) {
                            obj.insert(
                                "previous_planned_keymap_sha256".into(),
                                serde_json::Value::String(crate::lighting_arbiter::sha256_hex(
                                    &prev_bytes,
                                )),
                            );
                        }
                    }
                    if let Ok(encoded) = serde_json::to_vec_pretty(&manifest) {
                        let _ = write_private_backup_file(&manifest_path, &encoded);
                    }
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn record_keymap_parses(session: &DeviceSession) {
    let count = session.take_keymap_joystick_parses();
    if count != 0 {
        mi_macos::perf::add_keymap_joystick_parses(count);
    }
}

pub(crate) async fn fetch_v070_snapshot_on_session(
    session: &DeviceSession,
    refresh_identity: bool,
) -> Result<V070SnapshotPayload, String> {
    let version = session.require_v070_capable().map_err(|e| e.to_string())?;
    let (active_profile, active_layer, battery_percent, is_charging) = if refresh_identity {
        let identity = session
            .read_identity_info()
            .await
            .map_err(|e| e.to_string())?;
        (
            identity.profile_index.and_then(|v| u8::try_from(v).ok()),
            identity.layer_index.and_then(|v| u8::try_from(v).ok()),
            identity.battery,
            identity.is_charging,
        )
    } else {
        let (p, l) = session
            .observed_profile_layer()
            .map(|(p, l)| (Some(p), Some(l)))
            .unwrap_or((None, None));
        let (bat, chg) = session.observed_battery_status();
        (p, l, bat, chg)
    };
    let device_name = session
        .read_device_name()
        .await
        .map_err(|e| e.to_string())?;
    let pm_config = session.read_pm_config().await.map_err(|e| e.to_string())?;
    let pm_state = session.read_pm_state().await.map_err(|e| e.to_string())?;
    let mouse = session
        .read_mouse_config()
        .await
        .map_err(|e| e.to_string())?;
    let deadzone = session
        .read_joystick_deadzone()
        .await
        .map_err(|e| e.to_string())?;
    let active_joystick_mode = session
        .read_active_joystick_hardware_mode(active_profile, active_layer)
        .await;
    record_keymap_parses(session);
    let active_joystick_mode = active_joystick_mode.map_err(|e| e.to_string())?;
    Ok(V070SnapshotPayload {
        session_id: session.id,
        version,
        active_profile,
        active_layer,
        active_joystick_mode,
        battery_percent,
        is_charging,
        mouse,
        deadzone,
        pm_config,
        pm_state,
        device_name,
    })
}

pub(crate) async fn execute_v070_command_on_session(
    session: &DeviceSession,
    cmd: &V070BridgeCommand,
) -> Result<V070BridgeOutcome, String> {
    session.require_v070_capable().map_err(|e| e.to_string())?;
    match &cmd.command {
        ValidatedV070DeviceCommand::Refresh => fetch_v070_snapshot_on_session(session, true)
            .await
            .map(Box::new)
            .map(V070BridgeOutcome::Snapshot),
        ValidatedV070DeviceCommand::SelectLayer { layer } => {
            session
                .set_profile_layer_flashless(None, Some(*layer))
                .await
                .map_err(|e| e.to_string())?;
            let observed = session.observed_profile_layer();
            Ok(V070BridgeOutcome::ProfileLayer {
                profile_index: observed.map(|(p, _)| p),
                layer_index: observed.map(|(_, l)| l).unwrap_or(*layer),
            })
        }
        ValidatedV070DeviceCommand::ApplyJoystickHardwareMode { mode } => {
            let receipt = session
                .apply_joystick_hardware_mode(&cmd.document_dir, mode)
                .await;
            record_keymap_parses(session);
            let receipt = receipt.map_err(|e| e.to_string())?;
            if receipt.changed {
                if let Some(ref backup_dir) = cmd.active_six_layer_backup {
                    sync_six_layer_backup_after_joystick_write(
                        backup_dir,
                        &receipt.pre_write_keymap,
                        &receipt.post_write_keymap,
                    )?;
                }
            }
            Ok(V070BridgeOutcome::JoystickHardwareModeUpdated {
                mode: receipt.mode,
                active_profile: receipt.active_profile,
                active_layer: receipt.active_layer,
            })
        }
        ValidatedV070DeviceCommand::ApplyMousePreset { config }
        | ValidatedV070DeviceCommand::ApplyMouseConfig { config } => {
            let saved = session
                .write_mouse_config(config)
                .await
                .map_err(|e| e.to_string())?;
            Ok(V070BridgeOutcome::MouseConfigUpdated { mouse: saved })
        }
        ValidatedV070DeviceCommand::ApplyJoystickDeadzone { deadzone } => {
            let saved = session
                .write_joystick_deadzone(deadzone.v)
                .await
                .map_err(|e| e.to_string())?;
            Ok(V070BridgeOutcome::DeadzoneUpdated { deadzone: saved })
        }
        ValidatedV070DeviceCommand::ApplyPmConfig(cfg) => {
            let saved = session
                .write_pm_config(cfg)
                .await
                .map_err(|e| e.to_string())?;
            Ok(V070BridgeOutcome::PmConfigUpdated { pm_config: saved })
        }
        ValidatedV070DeviceCommand::RenameDevice(name) => {
            let info = session
                .write_device_name(name)
                .await
                .map_err(|e| e.to_string())?;
            Ok(V070BridgeOutcome::DeviceRenamed { device_name: info })
        }
        ValidatedV070DeviceCommand::ApplySaRgb {
            sa,
            rgb,
            brightness,
            speed,
            effect,
            update,
        } => {
            session
                .set_sa_rgb(update)
                .await
                .map_err(|e| e.to_string())?;
            Ok(V070BridgeOutcome::SaRgbApplied {
                sa: *sa,
                rgb: *rgb,
                brightness: *brightness,
                speed: *speed,
                effect: *effect,
            })
        }
        ValidatedV070DeviceCommand::ResetSaRgb { sa } => {
            session
                .reset_sa_rgb(vec![sa.get()])
                .await
                .map_err(|e| e.to_string())?;
            Ok(V070BridgeOutcome::SaRgbReset { sa: *sa })
        }
    }
}
