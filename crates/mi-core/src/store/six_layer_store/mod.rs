use super::*;
use crate::six_layer_runtime::{self, InstallationStatus};
use mi_model::apply::AppliedSixLayerPlan;

#[derive(Debug, Clone, PartialEq, Eq)]
struct BackupFileStamp {
    exists: bool,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    len: u64,
    modified: Option<std::time::SystemTime>,
}

impl BackupFileStamp {
    fn capture(path: &Path) -> Self {
        let Ok(meta) = std::fs::metadata(path) else {
            return Self {
                exists: false,
                #[cfg(unix)]
                dev: 0,
                #[cfg(unix)]
                ino: 0,
                len: 0,
                modified: None,
            };
        };
        if !meta.is_file() {
            return Self {
                exists: false,
                #[cfg(unix)]
                dev: 0,
                #[cfg(unix)]
                ino: 0,
                len: 0,
                modified: None,
            };
        }
        #[cfg(unix)]
        let (dev, ino) = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        };
        Self {
            exists: true,
            #[cfg(unix)]
            dev,
            #[cfg(unix)]
            ino,
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SixLayerHealthCacheKey {
    backup_dir: PathBuf,
    profile_index: u32,
    firmware: String,
    planned_stamp: BackupFileStamp,
    smart_stamp: BackupFileStamp,
}

pub(super) struct ValidatedSixLayerHealth {
    key: SixLayerHealthCacheKey,
    receiver: std::sync::Weak<mi_transport::UserCommandReceiver>,
    checked_at: Instant,
}

impl ValidatedSixLayerHealth {
    fn refresh(
        cached: &mut Option<Self>,
        running: &six_layer_runtime::RunningSixLayer,
        firmware: &str,
        now: Instant,
    ) {
        let inst = &running.installation;
        let previous = cached.as_mut().filter(|health| {
            health.receiver.as_ptr() == Arc::as_ptr(&running.receiver)
                && inst.status == InstallationStatus::Applied
                && health.key.backup_dir == inst.backup
                && health.key.profile_index == inst.profile_index
                && health.key.firmware == firmware
        });
        if previous.as_ref().is_some_and(|health| {
            now.saturating_duration_since(health.checked_at) < Duration::from_secs(30)
        }) {
            return;
        }
        let key = SixLayerHealthCacheKey::capture(inst, firmware);
        if let Some(health) = previous.filter(|health| health.key == key) {
            health.checked_at = now;
            return;
        }
        match validate_six_layer_installation_health(inst, Some(firmware)) {
            Ok(()) => {
                *cached = Some(Self {
                    key,
                    receiver: Arc::downgrade(&running.receiver),
                    checked_at: now,
                })
            }
            Err(err) => {
                *cached = None;
                running.receiver.invalidate(&err);
            }
        }
    }
}

impl SixLayerHealthCacheKey {
    fn capture(inst: &six_layer_runtime::Installation, firmware: &str) -> Self {
        Self {
            backup_dir: inst.backup.clone(),
            profile_index: inst.profile_index,
            firmware: firmware.to_owned(),
            planned_stamp: BackupFileStamp::capture(&inst.backup.join("planned-keymap.json")),
            smart_stamp: BackupFileStamp::capture(&inst.backup.join("smart_actions.json")),
        }
    }
}

pub(crate) fn six_layer_auto_resume_backoff(attempt: u8) -> Duration {
    match attempt {
        0 => Duration::from_secs(3),
        1 => Duration::from_secs(5),
        2 => Duration::from_secs(10),
        3 => Duration::from_secs(20),
        _ => Duration::from_secs(30),
    }
}

impl WorkbenchStore {
    pub(crate) fn observed_connected_firmware(&self) -> Option<String> {
        self.six_layer_running
            .as_ref()
            .and_then(|running| running.observed_firmware_version())
            .or_else(|| {
                self.device_session
                    .as_ref()
                    .filter(|session| !session.is_disconnected())
                    .and_then(|session| session.observed_firmware_version())
            })
    }

    fn compiled_six_layer_plan(&self) -> Result<AppliedSixLayerPlan, String> {
        let plan = self.projection_inputs().compiled_six_layer_plan()?;
        let fw = self.observed_connected_firmware();
        plan.validate_for_firmware(fw.as_deref())?;
        Ok(plan)
    }

    pub(super) fn take_auto_resume_six_layer_attempt(
        &mut self,
        now: Instant,
        device_present: impl FnOnce() -> bool,
    ) -> Option<AppliedSixLayerPlan> {
        if self.firmware_update.reserved()
            || self.config.isolated
            || !self.config.auto_connect_usb
            || self.system_lifecycle != SystemLifecycle::Awake
            || self.live_executor.has_unconfirmed_cleanup()
            || self.six_layer_job.is_some()
            || self
                .six_layer_running
                .as_ref()
                .is_some_and(|running| running.receiver.failure().is_none())
        {
            return None;
        }
        let connected_fw = self.observed_connected_firmware();
        let plan = self
            .six_layer_state
            .installation
            .as_ref()
            .filter(|inst| {
                validate_six_layer_installation_health(inst, connected_fw.as_deref()).is_ok()
            })
            .map(|inst| inst.plan.clone())?;
        if self
            .six_layer_next_auto_resume_at
            .is_some_and(|ready_at| now < ready_at)
        {
            return None;
        }
        if !device_present() {
            return None;
        }
        let backoff = six_layer_auto_resume_backoff(self.six_layer_auto_resume_attempts);
        self.six_layer_auto_resume_attempts = self.six_layer_auto_resume_attempts.saturating_add(1);
        self.six_layer_next_auto_resume_at = Some(now + backoff);
        self.resume_requires_explicit_connect = false;
        Some(plan)
    }

    pub(super) fn try_auto_resume_six_layer(&mut self, now: Instant) {
        let preferred = self.document_store.preferred_device_serial();
        if let Some(plan) = self.take_auto_resume_six_layer_attempt(now, || {
            mi_transport::discover_target_keyboard_preferred(preferred.as_deref()).is_ok()
        }) {
            let _ = self.start_six_layer_apply(Some(plan));
        }
    }

    pub(super) fn suspend_for_six_layer_operation(&mut self) -> Result<(), WorkbenchError> {
        self.cancel_session_navigation();
        self.cancel_encoder_model_picker();
        self.end_lighting_preview_blocking(LightingPreviewStopReason::ExclusiveDeviceTransition);
        self.teardown_v070_session_sa_rgb();
        self.last_validated_six_layer_health = None;
        if let Some(running) = self.six_layer_running.take() {
            if let Err(error) = running.shutdown(&self.tokio_runtime) {
                self.six_layer_view = None;
                let _ = self.finish_host_cleanup(Err(error.clone()));
                self.system_lifecycle = SystemLifecycle::CleanupFailed(error.clone());
                self.commit_runtime_update();
                return Err(WorkbenchError::Routing(error));
            }
        }
        let stopped = host_execution::HostCleanup::run(&self.live_executor, Ok(()));
        self.finish_host_cleanup(stopped)
            .map_err(WorkbenchError::Routing)?;
        self.radial_state.cancel();
        if let Some(session) = self.device_session.take() {
            self.tokio_runtime.block_on(session.shutdown());
        }
        self.connected_candidate = None;
        self.available_usb_candidates.clear();
        self.v070_hardware.on_disconnected();
        self.hardware_rpc_verified = false;
        self.board_decoder.store(false, Ordering::Release);
        self.board_routing = BoardRouting::Unverified;
        Ok(())
    }

    pub(super) fn start_six_layer_apply(
        &mut self,
        resume: Option<AppliedSixLayerPlan>,
    ) -> Result<(), WorkbenchError> {
        self.require_awake()?;
        self.last_validated_six_layer_health = None;
        if self.firmware_update.reserved() {
            return Err(WorkbenchError::Routing(
                "固件更新期间不能恢复六层控制".into(),
            ));
        }
        if self.six_layer_job.is_some() {
            return Err(WorkbenchError::Routing("六层操作正在进行".into()));
        }
        let reconnecting = resume.is_some();
        let plan = resume
            .map(Ok)
            .unwrap_or_else(|| self.compiled_six_layer_plan())
            .map_err(|e| WorkbenchError::Routing(format!("六层方案：{e}")))?;
        if self.config.isolated {
            return Err(WorkbenchError::Routing(
                "隔离工作台不能应用实体六层方案".into(),
            ));
        }
        let connected_fw = self.observed_connected_firmware();
        if let Some(installation) = self.six_layer_state.installation.as_ref() {
            if installation.status != InstallationStatus::Applied
                || installation.plan.validate_current().is_err()
            {
                return Err(WorkbenchError::Routing(
                    "六层恢复记录尚未处理，请先恢复原设备配置".into(),
                ));
            }
            validate_six_layer_installation_health(installation, connected_fw.as_deref())
                .map_err(WorkbenchError::Routing)?;
        }
        plan.validate_for_firmware(connected_fw.as_deref())
            .map_err(WorkbenchError::Routing)?;
        self.suspend_for_six_layer_operation()?;
        let transport = self.exclusive_usb_transport();
        let budget_registry = Arc::clone(&self.budget_registry);
        let dir = self.config.document_dir.clone();
        let saved = self.six_layer_state.clone();
        let runtime = Arc::clone(&self.tokio_runtime);
        let wake_inbox = self.hardware_event_tx.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = if reconnecting {
                runtime.block_on(six_layer_runtime::resume(
                    &dir,
                    saved,
                    transport,
                    budget_registry,
                ))
            } else {
                runtime.block_on(six_layer_runtime::apply(
                    &dir,
                    plan,
                    saved,
                    transport,
                    budget_registry,
                ))
            };
            let _ = tx.send(result.map(Some));
            wake_inbox.notify_wake();
        });
        self.six_layer_job = Some(rx);
        self.status_message = "正在准备六层输入并核验设备配置…".into();
        self.commit_runtime_update();
        Ok(())
    }

    pub(super) fn start_six_layer_restore(&mut self) -> Result<(), WorkbenchError> {
        self.require_awake()?;
        self.last_validated_six_layer_health = None;
        if self.firmware_update.reserved() {
            return Err(WorkbenchError::Routing(
                "固件更新期间不能写入六层配置".into(),
            ));
        }
        if self.six_layer_job.is_some()
            || self.six_layer_state.installation.is_none()
            || self.config.isolated
        {
            return Err(WorkbenchError::Routing(
                "当前没有可执行的六层恢复操作".into(),
            ));
        }
        self.suspend_for_six_layer_operation()?;
        let transport = self.exclusive_usb_transport();
        let budget_registry = Arc::clone(&self.budget_registry);
        let dir = self.config.document_dir.clone();
        let saved = self.six_layer_state.clone();
        let runtime = Arc::clone(&self.tokio_runtime);
        let wake_inbox = self.hardware_event_tx.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = runtime
                .block_on(six_layer_runtime::restore(
                    &dir,
                    saved,
                    transport,
                    budget_registry,
                ))
                .map(|_| None);
            let _ = tx.send(result);
            wake_inbox.notify_wake();
        });
        self.six_layer_job = Some(rx);
        self.status_message = "正在恢复原设备配置，确认后再撤销吞键规则…".into();
        self.commit_runtime_update();
        Ok(())
    }

    pub(super) fn poll_six_layer_runtime(&mut self) {
        let result = self
            .six_layer_job
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        if let Some(result) = result {
            self.six_layer_job = None;
            if let Ok(saved) =
                six_layer_runtime::load(&self.config.document_dir.join("six-layer-runtime.json"))
            {
                self.six_layer_state = saved;
            }
            match result {
                Ok(Some(mut running)) => {
                    let firmware_health = running
                        .observed_firmware_version()
                        .map(|version| {
                            validate_six_layer_installation_health(
                                &running.installation,
                                Some(&version),
                            )
                        })
                        .transpose();
                    if let Err(err) = firmware_health {
                        running.receiver.invalidate(&err);
                        let _ = running.shutdown(&self.tokio_runtime);
                        self.v070_hardware.on_disconnected();
                        self.sa_rgb_coordinator.clear_on_disconnect();
                        self.status_message = err;
                    } else {
                        self.six_layer_auto_resume_attempts = 0;
                        self.six_layer_next_auto_resume_at = None;
                        self.device_session = None;
                        self.connected_candidate = Some(running.candidate.clone());
                        if let Some(serial) = running
                            .candidate
                            .serial_number
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            let _ = self
                                .document_store
                                .set_preferred_device_serial(Some(serial.to_string()));
                        }
                        if self.available_usb_candidates.is_empty() {
                            self.available_usb_candidates = vec![running.candidate.clone()];
                        }
                        self.hardware_rpc_verified = true;
                        running.armed = running.receiver.arm().is_ok();
                        running.set_execution_policy(
                            self.document_store.host_execution_enabled(),
                            self.command_execution_enabled,
                            self.update_now,
                        );
                        running.start_workers(
                            self.session_navigation.dispatch.clone(),
                            self.hardware_event_tx.clone(),
                            Arc::clone(&self.live_executor),
                        );
                        if let Some(version) = running.observed_firmware_version() {
                            if mi_model::supports_v070_hardware_capabilities(&version) {
                                let pl = running.observed_v070_profile_layer();
                                self.v070_hardware.mark_supported(
                                    &version,
                                    pl.map(|(p, _)| p),
                                    pl.map(|(_, l)| l),
                                    None,
                                    None,
                                );
                                let planned_path =
                                    running.installation.backup.join("planned-keymap.json");
                                if self.v070_hardware.projection.active_joystick_mode.is_none()
                                    && planned_path.is_file()
                                {
                                    if let Ok(bytes) = std::fs::read(&planned_path) {
                                        self.v070_hardware.projection.active_joystick_mode =
                                            mi_model::apply::extract_keymap_joystick_hardware_mode(
                                                &bytes,
                                                pl.map(|(p, _)| p),
                                                pl.map(|(_, l)| l),
                                            );
                                    }
                                }
                            }
                        }
                        running.start_vendor_bridge(&self.tokio_runtime);
                        self.last_validated_six_layer_health = None;
                        self.six_layer_running = Some(running);
                        self.six_layer_user_pinned = false;
                        self.sync_six_layer_routing_context();
                        self.status_message = "六层配置已读回，等待首次实体输入验证".into();
                        self.lighting_arbiter.invalidate_hardware_cache();
                        self.refresh_four_app_lighting();
                        self.sync_v070_session_sa_rgb();
                        self.start_mac_usb_discovery_watcher();
                    }
                }
                Ok(None) => {
                    self.status_message = "原设备配置及 Karabiner 设置已恢复".into();
                    self.board_routing = BoardRouting::Legacy;
                    self.v070_hardware.on_disconnected();
                    self.sa_rgb_coordinator.clear_on_disconnect();
                }
                Err(error) => {
                    self.status_message = error;
                    self.six_layer_next_auto_resume_at = Some(
                        self.update_now
                            + six_layer_auto_resume_backoff(
                                self.six_layer_auto_resume_attempts.saturating_sub(1),
                            ),
                    );
                }
            }
            self.commit_runtime_update();
        }
        if self.six_layer_running.is_none() {
            self.last_validated_six_layer_health = None;
            self.try_auto_resume_six_layer(self.update_now);
            return;
        }
        let (mut lighting_changed, need_lighting_resync, v070_pl, v070_ver) = {
            let running = self.six_layer_running.as_ref().unwrap();
            let confirmed = running.confirmed_lighting_digest();
            let changed = self
                .lighting_arbiter
                .reconcile_six_layer_confirmed(confirmed.as_deref());
            (
                changed,
                running.vendor_bridge_needs_lighting_sync(),
                running.observed_v070_profile_layer(),
                running.observed_firmware_version(),
            )
        };
        let mut v070_changed = false;
        if let Some(version) = v070_ver {
            ValidatedSixLayerHealth::refresh(
                &mut self.last_validated_six_layer_health,
                self.six_layer_running.as_ref().unwrap(),
                &version,
                self.update_now,
            );
            if mi_model::supports_v070_hardware_capabilities(&version)
                && !self.v070_hardware.projection.supported
            {
                self.v070_hardware.mark_supported(
                    &version,
                    v070_pl.map(|(p, _)| p),
                    v070_pl.map(|(_, l)| l),
                    None,
                    None,
                );
                v070_changed = true;
            }
        } else {
            self.last_validated_six_layer_health = None;
        }
        if need_lighting_resync {
            let prev_synced = self.lighting_arbiter.hardware_synced;
            let prev_writes = self.lighting_arbiter.hardware_write_count;
            let prev_feedback = self.lighting_arbiter.full_keypad_feedback.clone();
            self.refresh_four_app_lighting();
            if self.lighting_arbiter.hardware_synced != prev_synced
                || self.lighting_arbiter.hardware_write_count != prev_writes
                || self.lighting_arbiter.full_keypad_feedback != prev_feedback
            {
                lighting_changed = true;
            }
        }
        let running = self.six_layer_running.as_ref().unwrap();
        running.set_execution_policy(
            self.document_store.host_execution_enabled(),
            self.command_execution_enabled,
            self.update_now,
        );
        let mut receipts = Vec::new();
        if let Some(rx) = &running.receipts {
            for _ in 0..runtime_inbox::INPUT_BATCH {
                let Ok(receipt) = rx.try_recv() else {
                    break;
                };
                receipts.push(receipt);
            }
        }
        if self.live_executor.has_unconfirmed_cleanup() {
            running
                .receiver
                .invalidate("宿主动作清理未确认，输入已暂停");
        }
        let observed = running.observed_layer.load(Ordering::Acquire);
        let observed_changed =
            self.projection.sidebar.board_layers.observed_layer != Some(observed);
        let first = running.first_event_verified.load(Ordering::Acquire);
        let failure = running.receiver.failure();
        let needs_cleanup = failure.is_some() && !running.is_retired();
        let preserve_specific_cleanup_status = running.is_retired()
            && failure.as_deref() == Some("宿主动作清理未确认，输入已暂停")
            && (self.status_message.starts_with("宿主动作清理未确认 · ")
                || self.status_message.starts_with("原目标释放未确认 · ")
                || self.status_message.starts_with("原目标听写停止未确认 · "));
        let mut changed = lighting_changed
            || v070_changed
            || observed_changed
            || self.projection.sidebar.board_layers.first_event_verified != first
            || failure.as_ref().is_some_and(|failure| {
                !preserve_specific_cleanup_status && &self.status_message != failure
            })
            || !receipts.is_empty();
        let now = self.update_now;
        for receipt in receipts {
            self.apply_host_action_receipt(receipt, None, now);
        }
        if let Some(failure) = failure {
            self.last_validated_six_layer_health = None;
            if !preserve_specific_cleanup_status {
                self.status_message = failure;
            }
        }
        let mut source_synced = false;
        if needs_cleanup {
            let preview_was_busy = self.is_lighting_preview_busy();
            self.end_lighting_preview_blocking(LightingPreviewStopReason::DeviceDisconnected);
            changed |= preview_was_busy;
            self.sa_rgb_coordinator.clear_on_disconnect();
            let stopped = self
                .six_layer_running
                .as_mut()
                .unwrap()
                .quiesce(&self.tokio_runtime);
            let stopped = host_execution::HostCleanup::run(&self.live_executor, stopped);
            if let Err(error) = self.finish_host_cleanup(stopped) {
                let localized = crate::i18n::localize_managed_error_detail(
                    &error,
                    mi_model::ResolvedLocale::ZhHans,
                );
                self.status_message = format!("宿主动作清理未确认 · {localized}");
            }
        } else if observed_changed || v070_changed {
            source_synced = self.sync_live_session_source();
            if !source_synced {
                self.refresh_four_app_lighting();
            }
        }
        if changed && !source_synced {
            self.commit_runtime_update();
        }
        self.try_auto_resume_six_layer(self.update_now);
    }
}

#[cfg(test)]
mod tests;

fn validate_six_layer_installation_health(
    inst: &six_layer_runtime::Installation,
    firmware: Option<&str>,
) -> Result<(), String> {
    if inst.status != InstallationStatus::Applied {
        return Err("六层恢复记录尚未处理，请先恢复原设备配置".into());
    }
    inst.plan.validate_for_firmware(firmware)?;
    let planned_path = inst.backup.join("planned-keymap.json");
    if planned_path.is_file() {
        let planned = std::fs::read(&planned_path).map_err(|e| e.to_string())?;
        let smart_path = inst.backup.join("smart_actions.json");
        let smart = if smart_path.is_file() {
            Some(std::fs::read(&smart_path).map_err(|e| e.to_string())?)
        } else {
            None
        };
        mi_model::apply::verify_active_six_layer_profile_for_firmware(
            &planned,
            smart.as_deref(),
            inst.profile_index,
            firmware,
        )?;
    }
    Ok(())
}
