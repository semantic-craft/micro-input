use crate::store::*;
/// Carry the original input through asynchronous shutdown for its receipt.
pub(super) struct HostCleanup {
    pub(super) origin: Option<mi_macos::DictationOrigin>,
    result: Result<(), String>,
}

impl HostCleanup {
    pub(super) fn run(
        executor: &mi_macos::LiveHostActionExecutor,
        prior: Result<(), String>,
    ) -> Self {
        let (origin, stopped) = executor.stop_owned_actions_with_origin();
        let result = prior.and(stopped);
        Self { origin, result }
    }
}

impl From<Result<(), String>> for HostCleanup {
    fn from(result: Result<(), String>) -> Self {
        Self {
            origin: None,
            result,
        }
    }
}

impl WorkbenchStore {
    pub(crate) fn can_retry_host_cleanup(&self) -> bool {
        self.live_executor.has_unconfirmed_cleanup()
            || matches!(self.system_lifecycle, SystemLifecycle::CleanupFailed(_))
    }

    pub(super) fn update_host_caution_from_receipt(
        &mut self,
        receipt: &HostActionReceipt,
        now: Instant,
    ) {
        if receipt.succeeded() {
            if self
                .host_caution
                .as_ref()
                .is_some_and(|c| !c.is_sticky_cleanup)
            {
                self.host_caution = None;
            }
        } else if receipt.outcome != "simulated" {
            let sticky_active = self
                .host_caution
                .as_ref()
                .is_some_and(|c| c.is_sticky_cleanup);
            if !sticky_active {
                self.host_caution = Some(HostActionCaution {
                    detail_code: receipt.detail.clone(),
                    is_sticky_cleanup: false,
                    expires_at: Some(now + HOST_CAUTION_TTL),
                });
            }
        }
    }

    pub(super) fn apply_host_action_receipt(
        &mut self,
        receipt: HostActionReceipt,
        binding_prefix: Option<&str>,
        now: Instant,
    ) {
        let localized_detail = crate::i18n::localize_managed_error_detail(
            &receipt.detail,
            mi_model::ResolvedLocale::ZhHans,
        );
        self.status_message = if let Some(binding_id) = binding_prefix {
            if receipt.succeeded() {
                format!("已触发 {binding_id} · {localized_detail}")
            } else {
                format!("未执行 {binding_id} · {localized_detail}")
            }
        } else {
            format!(
                "{} · {}",
                match receipt.outcome.as_str() {
                    "unconfirmed" => "动作读回未确认",
                    _ if receipt.succeeded() => "已执行",
                    _ => "未执行",
                },
                localized_detail
            )
        };
        self.update_host_caution_from_receipt(&receipt, now);
        self.record_host_action_receipt(receipt);
    }

    pub(super) fn finish_host_cleanup(
        &mut self,
        cleanup: impl Into<HostCleanup>,
    ) -> Result<(), String> {
        let HostCleanup {
            origin,
            result: stopped,
        } = cleanup.into();
        if self.lifecycle_cleanup.is_none() {
            self.live_executor.finish_retirement(&stopped);
        }
        if let Some(held) = origin {
            self.finish_dictation(held, stopped.clone());
        }
        match &stopped {
            Ok(()) => {
                if self.lifecycle_cleanup.is_none()
                    && !self.live_executor.has_unconfirmed_cleanup()
                    && matches!(self.system_lifecycle, SystemLifecycle::CleanupFailed(_))
                {
                    self.lifecycle_epoch.fetch_add(1, Ordering::AcqRel);
                    self.system_lifecycle = SystemLifecycle::Awake;
                    self.v070_hardware.set_host_sleep_status("awake");
                }
                if !self.can_retry_host_cleanup()
                    && self
                        .host_caution
                        .as_ref()
                        .is_some_and(|c| c.is_sticky_cleanup)
                {
                    self.host_caution = None;
                }
            }
            Err(error) => {
                self.host_caution = Some(HostActionCaution {
                    detail_code: error.clone(),
                    is_sticky_cleanup: true,
                    expires_at: None,
                });
                let localized = crate::i18n::localize_managed_error_detail(
                    error,
                    mi_model::ResolvedLocale::ZhHans,
                );
                self.status_message = format!("原目标释放未确认 · {localized}");
            }
        }
        stopped
    }

    pub(super) fn finish_dictation(
        &mut self,
        held: mi_macos::DictationOrigin,
        stopped: Result<(), String>,
    ) -> HostActionReceipt {
        let (outcome, detail, status_message) = match stopped {
            Ok(()) => {
                if !self.can_retry_host_cleanup()
                    && self
                        .host_caution
                        .as_ref()
                        .is_some_and(|c| c.is_sticky_cleanup)
                {
                    self.host_caution = None;
                }
                let msg = format!("已结束原目标听写 ({}, {})", held.binding_id, held.adapter);
                ("executed", msg.clone(), msg)
            }
            Err(error) => {
                self.host_caution = Some(HostActionCaution {
                    detail_code: error.clone(),
                    is_sticky_cleanup: true,
                    expires_at: None,
                });
                let localized = crate::i18n::localize_managed_error_detail(
                    &error,
                    mi_model::ResolvedLocale::ZhHans,
                );
                (
                    "unconfirmed",
                    format!("原目标听写停止未确认 · {error}"),
                    format!("原目标听写停止未确认 · {localized}"),
                )
            }
        };
        let receipt = HostActionReceipt {
            action_type: "agent_command".into(),
            binding_id: held.binding_id,
            profile_id: held.profile_id,
            target: held.adapter,
            outcome: outcome.into(),
            detail,
            text_byte_len: None,
            timestamp_ms: 0,
        };
        self.status_message = status_message;
        self.record_host_action_receipt(receipt.clone());
        self.commit_runtime_update();
        receipt
    }

    pub(super) fn record_host_action_receipt(&mut self, receipt: HostActionReceipt) {
        if let Some(audit_path) = env::var_os("MI_HOST_AUDIT_LOG") {
            let path = PathBuf::from(audit_path);
            let _ = receipt.append_to_audit_log(&path);
        }
        self.last_host_action_receipt = Some(receipt.clone());
        self.dispatched_receipts.push(receipt);
    }
}
