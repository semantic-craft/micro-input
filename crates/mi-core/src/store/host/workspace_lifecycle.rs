use crate::store::*;

impl WorkbenchStore {
    pub fn system_will_sleep(&mut self) {
        if self.system_lifecycle != SystemLifecycle::Awake {
            if self.system_lifecycle == SystemLifecycle::Waking {
                self.system_lifecycle = SystemLifecycle::Sleeping;
            }
            return;
        }
        self.cancel_session_navigation();
        self.session_navigation.catalog = None;
        self.session_navigation.antigravity_catalog = None;
        self.session_navigation.codex_catalog = None;
        self.end_lighting_preview_blocking(LightingPreviewStopReason::SystemSleep);
        self.teardown_v070_session_sa_rgb();
        self.system_lifecycle = SystemLifecycle::Sleeping;
        self.v070_hardware.on_disconnected();
        self.v070_hardware.set_host_sleep_status("sleeping");
        self.lifecycle_epoch.fetch_add(1, Ordering::AcqRel);
        self.resume_requires_explicit_connect = true;
        self.live_executor.begin_retirement();
        self.cancel_encoder_model_picker();
        self.board_decoder.store(false, Ordering::Release);
        self.board_routing = BoardRouting::Unverified;
        self.radial_state.cancel();
        self.radial_readiness = RadialInputReadiness::Disconnected;
        self.overlay_controller.hide();
        self.busy = false;
        self.document_store.cancel_apply_preview();
        if let Some(EditorModalProjection::ReconnectComparison(modal)) = &self.active_modal {
            let _ = self.document_store.resolve_comparison(
                &modal.token,
                mi_model::comparison::Choice::Cancel,
                &Value::Null,
            );
        }
        if matches!(
            self.active_modal,
            Some(
                EditorModalProjection::ReconnectComparison(_)
                    | EditorModalProjection::ApplyPreparation(_)
            )
        ) {
            self.active_modal = None;
        }
        self.connected_candidate = None;
        self.available_usb_candidates.clear();
        self.hardware_rpc_verified = false;
        self.last_hardware_auto_acceptance = None;
        self.lighting_arbiter.invalidate_hardware_cache();
        let session = self.device_session.take();
        if let Some(session) = &session {
            session.disconnect();
        }
        self.last_validated_six_layer_health = None;
        let running = self.six_layer_running.take();
        if let Some(running) = &running {
            running.retire();
        }
        let pending = self.six_layer_job.take();
        if let Some(transport) = self.mac_watcher_transport.take() {
            mi_transport::HidTransport::stop_discovery(transport.as_ref());
        }
        let executor = Arc::clone(&self.live_executor);
        let runtime = Arc::clone(&self.tokio_runtime);
        let wake_inbox = self.hardware_event_tx.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut result = Ok(());
            if let Some(session) = session {
                runtime.block_on(session.shutdown());
            }
            if let Some(running) = running {
                result = result.and(running.shutdown(&runtime));
            }
            if let Some(pending) = pending {
                match pending.recv() {
                    Ok(Ok(Some(running))) => {
                        result = result.and(running.shutdown(&runtime));
                    }
                    Ok(Ok(None)) | Ok(Err(_)) => {}
                    Err(_) => result = result.and(Err("旧设备操作清理未确认".into())),
                }
            }
            let _ = tx.send(host_execution::HostCleanup::run(&executor, result));
            wake_inbox.notify_wake();
        });
        self.lifecycle_cleanup = Some(rx);
        self.status_message = "系统睡眠 · 旧会话已失效，正在释放资源".into();
        self.commit_runtime_update();
    }

    pub fn system_did_wake(&mut self) {
        if self.system_lifecycle == SystemLifecycle::Sleeping {
            self.system_lifecycle = SystemLifecycle::Waking;
            self.v070_hardware.set_host_sleep_status("waking");
            self.status_message = "系统已唤醒 · 等待旧会话释放".into();
            self.commit_runtime_update();
        }
        self.poll_workspace_lifecycle();
    }

    pub(super) fn poll_workspace_lifecycle(&mut self) {
        let mut completed = false;
        if let Some(rx) = &self.lifecycle_cleanup {
            match rx.try_recv() {
                Ok(result) => {
                    self.lifecycle_cleanup = None;
                    completed = true;
                    if let Err(error) = self.finish_host_cleanup(result) {
                        let localized = crate::i18n::localize_managed_error_detail(
                            &error,
                            mi_model::ResolvedLocale::ZhHans,
                        );
                        self.status_message =
                            format!("旧会话清理未确认 · {localized}；宿主输入保持暂停");
                        self.system_lifecycle = SystemLifecycle::CleanupFailed(error);
                        self.commit_runtime_update();
                        return;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.lifecycle_cleanup = None;
                    let error = "清理任务已中断".to_string();
                    let _ = self.finish_host_cleanup(Err(error.clone()));
                    self.system_lifecycle = SystemLifecycle::CleanupFailed(error);
                    self.status_message = "清理任务已中断 · 宿主输入保持暂停".into();
                    self.commit_runtime_update();
                    return;
                }
            }
        }
        if self.system_lifecycle != SystemLifecycle::Waking {
            if completed {
                self.commit_runtime_update();
            }
            return;
        }
        self.lifecycle_epoch.fetch_add(1, Ordering::AcqRel);
        self.system_lifecycle = SystemLifecycle::Awake;
        self.wake_live_session_poller();
        self.v070_hardware.set_host_sleep_status("awake");
        self.status_message = if self.discovery_enabled {
            self.start_mac_usb_discovery_watcher();
            self.discovery_refresh_count += 1;
            if let Some(transport) = &self.mac_watcher_transport {
                let _ = mi_transport::HidTransport::enumerate(transport.as_ref());
            }
            "系统已唤醒 · 设备发现已刷新，请明确重新连接"
        } else {
            "系统已唤醒 · USB 发现尚未开始"
        }
        .into();
        if self.has_active_v070_device() && !self.v070_hardware.projection.busy {
            let _ = self.schedule_v070_refresh();
        }
        if !self.config.isolated
            && self.config.auto_connect_usb
            && self
                .six_layer_state
                .installation
                .as_ref()
                .is_some_and(|inst| {
                    inst.status == crate::six_layer_runtime::InstallationStatus::Applied
                        && inst.plan.validate_current().is_ok()
                })
        {
            self.six_layer_auto_resume_attempts = 0;
            self.six_layer_next_auto_resume_at = None;
            self.try_auto_resume_six_layer(self.update_now);
        }
        self.commit_runtime_update();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mi_transport::{HidLink, LinkBackend, TransportError};
    use std::{future::Future, pin::Pin, sync::atomic::AtomicUsize};

    struct DelayedReader {
        entered: tokio::sync::Notify,
        closes: AtomicUsize,
        release: tokio::sync::Notify,
    }

    impl HidLink for DelayedReader {
        fn backend(&self) -> LinkBackend {
            LinkBackend::MacHidapi267Numbered
        }
        fn read<'a, 'b>(
            &'a self,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, TransportError>> + Send + 'b>>
        where
            'a: 'b,
            Self: 'b,
        {
            Box::pin(async move {
                self.entered.notify_one();
                self.release.notified().await;
                Err(TransportError::Disconnected)
            })
        }
        fn write<'a, 'c, 'b>(
            &'a self,
            _: &'c [u8],
        ) -> Pin<Box<dyn Future<Output = Result<(), TransportError>> + Send + 'b>>
        where
            'a: 'b,
            'c: 'b,
            Self: 'b,
        {
            Box::pin(async { Ok(()) })
        }
        fn close(&self) {
            self.closes.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[test]
    fn wake_waits_for_old_reader_and_rejects_late_callbacks_without_reconnecting() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        store.start_mac_usb_discovery_watcher();
        let link = Arc::new(DelayedReader {
            entered: tokio::sync::Notify::new(),
            closes: AtomicUsize::new(0),
            release: tokio::sync::Notify::new(),
        });
        let old = {
            let _entered = store.tokio_runtime.enter();
            DeviceSession::new(
                link.clone(),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        store.tokio_runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(3), link.entered.notified())
                .await
                .unwrap()
        });
        store.device_session = Some(old.clone());
        store.hardware_rpc_verified = true;
        let old_epoch = store.lifecycle_epoch.load(Ordering::Acquire);
        store.system_will_sleep();
        assert!(old.is_disconnected());
        assert!(link.closes.load(Ordering::Acquire) > 0);
        assert!(store.device_session.is_none());
        store.system_did_wake();
        store.system_did_wake();
        store.poll_hardware_events();
        assert_eq!(store.system_lifecycle, SystemLifecycle::Waking);
        assert_eq!(store.discovery_refresh_count, 0);
        assert!(store.require_awake().is_err());
        link.release.notify_one();
        let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
        wake.until(Duration::from_secs(3), || {
            store.poll_hardware_events();
            store.system_lifecycle == SystemLifecycle::Awake
        });
        let awake_epoch = store.lifecycle_epoch.load(Ordering::Acquire);
        assert!(awake_epoch > old_epoch + 1);
        assert_eq!(store.discovery_refresh_count, 1);
        assert!(store.discovery_is_descriptor_only());
        store.system_did_wake();
        assert_eq!(store.discovery_refresh_count, 1);
        assert_eq!(store.lifecycle_epoch.load(Ordering::Acquire), awake_epoch);
        let message = store.status_message().to_string();
        for epoch in [old_epoch, old_epoch + 1, awake_epoch] {
            store.handle_hardware_loop_event(
                HardwareLoopEvent::DiscoveryChanged { epoch },
                mi_test_support::epoch(),
            );
        }
        store.handle_hardware_loop_event(
            HardwareLoopEvent::Disconnected { session_id: old.id },
            mi_test_support::epoch(),
        );
        assert!(store.device_session.is_none());
        assert!(!store.hardware_rpc_verified);
        assert_eq!(store.status_message(), message);
    }

    #[test]
    fn old_receipts_cannot_overwrite_a_new_connection_or_its_persisted_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let old_epoch = store.lifecycle_epoch.load(Ordering::Acquire);
        store.system_will_sleep();
        store.system_did_wake();
        let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
        wake.until(Duration::from_secs(3), || {
            store.poll_hardware_events();
            store.system_lifecycle == SystemLifecycle::Awake
        });
        let link = Arc::new(DelayedReader {
            entered: tokio::sync::Notify::new(),
            closes: AtomicUsize::new(0),
            release: tokio::sync::Notify::new(),
        });
        let current = {
            let _entered = store.tokio_runtime.enter();
            DeviceSession::new(
                link.clone(),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        store.tokio_runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(3), link.entered.notified())
                .await
                .unwrap()
        });
        store.device_session = Some(current.clone());
        let receipt = HardwareAutoAcceptanceReceipt {
            schema_version: 1,
            status: "PASS".into(),
            session_id: current.id,
            backend: "synthetic".into(),
            exclusive_vendor: false,
            product: "current".into(),
            vid_pid: "303A:8298".into(),
            device_path: "synthetic".into(),
            firmware_version: "0.6.3".into(),
            profile_index: Some(0),
            layer_index: Some(1),
            keymap_size: 0,
            keymap_sha1: "fixture".into(),
            keymap_sha256: "fixture".into(),
            smart_actions_present: false,
            smart_actions_size: None,
            smart_actions_sha1: None,
            lighting_rgbcfg_synced: false,
            lighting_preview_synced: false,
            lighting_thstatus_synced: false,
            timestamp_ms: 0,
        };
        store.handle_hardware_loop_event(
            HardwareLoopEvent::HardwareAutoAccepted {
                session_id: current.id,
                receipt: receipt.clone(),
                synced_lighting_digest: None,
            },
            mi_test_support::epoch(),
        );
        let path = dir.path().join("hardware-auto-acceptance.json");
        let saved = fs::read(&path).unwrap();
        let status = store.status_message().to_string();
        let old_session_id = current.id.wrapping_add(1000);
        let mut stale = receipt.clone();
        stale.product = "old".into();
        stale.session_id = old_session_id;
        let input = InputEvent {
            session_id: old_session_id,
            board_layer: None,
            sequence: 1,
            ingress_sequence: 1,
            radial_center: None,
            radial_position: None,
            timestamp_ms: 0,
            kind: InputEventKind::Pressed,
            logical_switch: None,
            binding_id: Some("AG11".into()),
            physical_control: None,
            keycap_group: None,
            action_role: None,
            lost_count: 0,
            action_eligible: true,
        };
        for event in [
            HardwareLoopEvent::HardwareAutoAccepted {
                session_id: old_session_id,
                receipt: stale,
                synced_lighting_digest: None,
            },
            HardwareLoopEvent::Input(input),
            HardwareLoopEvent::Disconnected {
                session_id: old_session_id,
            },
            HardwareLoopEvent::DiscoveryChanged { epoch: old_epoch },
        ] {
            assert!(store
                .handle_hardware_loop_event(event, mi_test_support::epoch())
                .is_none());
        }
        assert_eq!(store.device_session.as_ref().unwrap().id, current.id);
        assert!(store.hardware_rpc_verified);
        assert_eq!(store.last_hardware_auto_acceptance, Some(receipt));
        assert_eq!(fs::read(path).unwrap(), saved);
        assert_eq!(store.status_message(), status);
        assert!(!store.live_executor.dictation_active());
        current.disconnect();
        link.release.notify_one();
        store.tokio_runtime.block_on(current.shutdown());
    }

    #[test]
    fn late_six_layer_job_is_drained_before_wake_and_never_installed() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        store.six_layer_job = Some(rx);
        store.system_will_sleep();
        store.system_did_wake();
        store.poll_hardware_events();
        assert_eq!(store.system_lifecycle, SystemLifecycle::Waking);
        assert!(store.six_layer_job.is_none());
        let link = Arc::new(DelayedReader {
            entered: tokio::sync::Notify::new(),
            closes: AtomicUsize::new(0),
            release: tokio::sync::Notify::new(),
        });
        let session = {
            let _entered = store.tokio_runtime.enter();
            DeviceSession::new(
                link.clone(),
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        store.tokio_runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(3), link.entered.notified())
                .await
                .unwrap()
        });
        let running =
            crate::six_layer_runtime::RunningSixLayer::isolated(session.clone(), dir.path());
        let receiver = running.receiver.clone();
        tx.send(Ok(Some(running))).unwrap();
        store.tokio_runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(3), session.wait_disconnected())
                .await
                .unwrap()
        });
        store.poll_hardware_events();
        assert_eq!(store.system_lifecycle, SystemLifecycle::Waking);
        assert!(receiver.failure().is_some());
        link.release.notify_one();
        let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
        wake.until(Duration::from_secs(3), || {
            store.poll_hardware_events();
            store.system_lifecycle == SystemLifecycle::Awake
        });
        assert!(store.six_layer_running.is_none());
        assert!(store.device_session.is_none());
        assert_eq!(store.discovery_refresh_count, 0);
        assert!(store.status_message().contains("USB 发现尚未开始"));
    }

    #[test]
    fn sleep_during_pending_wake_cannot_reopen_and_failed_stop_stays_closed() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        store.six_layer_job = Some(rx);
        store.system_will_sleep();
        store.system_did_wake();
        store.system_will_sleep();
        tx.send(Ok(None)).unwrap();
        let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
        wake.until(Duration::from_secs(3), || {
            store.poll_hardware_events();
            store.lifecycle_cleanup.is_none()
        });
        assert_eq!(store.system_lifecycle, SystemLifecycle::Sleeping);
        store.system_did_wake();
        assert_eq!(store.system_lifecycle, SystemLifecycle::Awake);
        store.six_layer_job = Some(std::sync::mpsc::channel().1);
        store.system_will_sleep();
        store.system_did_wake();
        let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
        wake.until(Duration::from_secs(3), || {
            store.poll_hardware_events();
            store.lifecycle_cleanup.is_none()
        });
        assert!(matches!(
            store.system_lifecycle,
            SystemLifecycle::CleanupFailed(_)
        ));
        store.system_did_wake();
        assert!(store.require_awake().is_err());
        assert!(store.live_executor.has_unconfirmed_cleanup());
        assert!(store.status_message().contains("未确认"));
        assert!(store
            .dispatch_session_strip_action(SessionStripAction::ActivateSlot(0))
            .is_err());
    }

    #[test]
    fn retry_host_cleanup_after_wake_failure_recovers_system_lifecycle_to_awake() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = WorkbenchStore::open_isolated(dir.path()).unwrap();

        store.six_layer_job = Some(std::sync::mpsc::channel().1);
        store.system_will_sleep();
        store.system_did_wake();
        let wake = mi_test_support::Wake::register(|hook| store.set_wake_callback(Some(hook)));
        wake.until(Duration::from_secs(3), || {
            store.poll_hardware_events();
            store.lifecycle_cleanup.is_none()
        });
        assert!(matches!(
            store.system_lifecycle,
            SystemLifecycle::CleanupFailed(_)
        ));
        assert!(store.require_awake().is_err());
        assert!(store.projection().status_menu.can_retry_host_cleanup);
        assert!(store.projection().header.can_retry_host_cleanup);
        assert_eq!(
            store
                .projection()
                .status_menu
                .host_caution_notice
                .as_deref(),
            Some("旧设备操作清理未确认")
        );

        store.retry_host_cleanup();
        assert_eq!(store.system_lifecycle, SystemLifecycle::Awake);
        assert!(store.require_awake().is_ok());
        assert!(!store.live_executor.has_unconfirmed_cleanup());
        assert!(!store.projection().status_menu.can_retry_host_cleanup);
        assert!(!store.projection().header.can_retry_host_cleanup);
        assert!(store.projection().status_menu.host_caution_notice.is_none());
        assert!(!store.projection().header.banner.is_caution());

        let (tx, rx) = std::sync::mpsc::channel();
        store.system_lifecycle = SystemLifecycle::Waking;
        store.lifecycle_cleanup = Some(rx);
        drop(tx);
        store.poll_workspace_lifecycle();
        assert!(matches!(
            store.system_lifecycle,
            SystemLifecycle::CleanupFailed(_)
        ));
        assert!(store.live_executor.has_unconfirmed_cleanup());
        assert!(store.projection().status_menu.can_retry_host_cleanup);
        assert_eq!(
            store
                .projection()
                .status_menu
                .host_caution_notice
                .as_deref(),
            Some("清理任务已中断")
        );

        store.set_host_execution_enabled(true).unwrap();
        assert_eq!(store.system_lifecycle, SystemLifecycle::Awake);
        assert!(store.require_awake().is_ok());
        assert!(!store.projection().status_menu.can_retry_host_cleanup);
        assert!(store.projection().status_menu.host_caution_notice.is_none());
        assert_eq!(store.status_message(), "已启用软件按键映射");
    }
}
