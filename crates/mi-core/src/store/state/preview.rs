use crate::six_layer_runtime::VendorBridgePreviewLease;
use crate::store::*;
const LIGHTING_PREVIEW_BLOCKING_STOP_TIMEOUT: Duration = Duration::from_millis(1500);
#[derive(Default)]
pub(crate) enum LightingPreviewState {
    #[default]
    Idle,
    Starting {
        generation: u64,
        profile_id: String,
        layer_id: String,
        abort_handle: tokio::task::AbortHandle,
        lease: Option<VendorBridgePreviewLease>,
        latest_lights: Lighting,
        lights_dirty: bool,
    },
    Active {
        generation: u64,
        profile_id: String,
        layer_id: String,
        handle: Box<dyn LightingPreviewHandle>,
        lease: Option<VendorBridgePreviewLease>,
        deadline: Instant,
    },
    Stopping {
        layer_id: String,
        generation: u64,
        join_handle: tokio::task::JoinHandle<()>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LightingPreviewStopReason {
    UserRequested,
    Expired,
    ModalClosed,
    ContextChanged,
    LayerProtected,
    LightingRemoved,
    DeviceDisconnected,
    ExclusiveDeviceTransition,
    SystemSleep,
    SystemTerminate,
}

impl WorkbenchStore {
    pub(crate) fn is_lighting_preview_busy(&self) -> bool {
        !matches!(self.lighting_preview_state, LightingPreviewState::Idle)
    }

    pub(in crate::store) fn preview_layer_id(&self) -> Option<&str> {
        match &self.lighting_preview_state {
            LightingPreviewState::Starting { layer_id, .. }
            | LightingPreviewState::Active { layer_id, .. }
            | LightingPreviewState::Stopping { layer_id, .. } => Some(layer_id),
            LightingPreviewState::Idle => None,
        }
    }

    pub(in crate::store) fn refresh_preview_modal(
        &mut self,
        layer_id: &str,
        error: Option<String>,
    ) {
        if self.selected_layer_id() == Some(layer_id) {
            self.refresh_open_lighting_modal(error);
        }
    }

    pub(in crate::store) fn refresh_open_lighting_modal(
        &mut self,
        validation_error: Option<String>,
    ) {
        if matches!(
            self.active_modal,
            Some(EditorModalProjection::LightingEditor(_))
        ) {
            match self.build_lighting_modal_projection(validation_error) {
                Ok(proj) => {
                    self.active_modal = Some(EditorModalProjection::LightingEditor(proj));
                }
                Err(_) => {
                    self.active_modal = None;
                }
            }
        }
    }

    pub(in crate::store) fn apply_preview_stop_copy(
        &mut self,
        reason: LightingPreviewStopReason,
        layer_id: &str,
    ) {
        match reason {
            LightingPreviewStopReason::UserRequested
            | LightingPreviewStopReason::LightingRemoved => {
                self.status_message = "硬件灯光预览已停止（未自动恢复设备运行态灯效）".to_string();
                self.refresh_preview_modal(layer_id, None);
            }
            LightingPreviewStopReason::Expired => {
                self.status_message =
                    "30 秒硬件灯光预览已自动停止（未自动恢复设备运行态灯效）".to_string();
                self.refresh_preview_modal(layer_id, None);
            }
            LightingPreviewStopReason::DeviceDisconnected => {
                self.refresh_preview_modal(
                    layer_id,
                    Some("设备连接已断开，灯光预览已停止（未自动恢复原灯效）".to_string()),
                );
            }
            LightingPreviewStopReason::ModalClosed
            | LightingPreviewStopReason::ContextChanged
            | LightingPreviewStopReason::LayerProtected
            | LightingPreviewStopReason::ExclusiveDeviceTransition
            | LightingPreviewStopReason::SystemSleep
            | LightingPreviewStopReason::SystemTerminate => {
                self.refresh_preview_modal(layer_id, None);
            }
        }
    }

    fn block_on_preview_teardown(
        &self,
        fut: impl std::future::Future<Output = ()> + Send + 'static,
    ) {
        if tokio::runtime::Handle::try_current().is_ok() {
            let rt = Arc::clone(&self.tokio_runtime);
            let _ = std::thread::spawn(move || rt.block_on(fut)).join();
        } else {
            self.tokio_runtime.block_on(fut);
        }
    }

    pub(crate) fn end_lighting_preview_blocking(&mut self, reason: LightingPreviewStopReason) {
        let target = self.preview_layer_id().map(str::to_owned);
        let state = std::mem::replace(&mut self.lighting_preview_state, LightingPreviewState::Idle);

        match state {
            LightingPreviewState::Idle => {}
            LightingPreviewState::Starting {
                abort_handle,
                lease,
                ..
            } => {
                abort_handle.abort();
                drop(lease);
            }
            LightingPreviewState::Active { handle, lease, .. } => {
                let fut = async move {
                    let _ = tokio::time::timeout(
                        LIGHTING_PREVIEW_BLOCKING_STOP_TIMEOUT,
                        handle.end_future(),
                    )
                    .await;
                    handle.detach_on_drop();
                    drop(handle);
                    drop(lease);
                };
                self.block_on_preview_teardown(fut);
            }
            LightingPreviewState::Stopping {
                mut join_handle, ..
            } => {
                let fut = async move {
                    let abort = join_handle.abort_handle();
                    if tokio::time::timeout(
                        LIGHTING_PREVIEW_BLOCKING_STOP_TIMEOUT,
                        &mut join_handle,
                    )
                    .await
                    .is_err()
                    {
                        abort.abort();
                        let _ = tokio::time::timeout(Duration::from_millis(50), join_handle).await;
                    }
                };
                self.block_on_preview_teardown(fut);
            }
        }
        self.lighting_preview_active = false;
        self.lighting_preview_remaining_secs = 0;
        if let Some(lid) = target {
            self.apply_preview_stop_copy(reason, &lid);
        }
    }

    pub(crate) fn detach_lighting_preview_on_drop(&mut self) {
        let state = std::mem::replace(&mut self.lighting_preview_state, LightingPreviewState::Idle);
        match state {
            LightingPreviewState::Idle => {}
            LightingPreviewState::Starting {
                abort_handle,
                lease,
                ..
            } => {
                abort_handle.abort();
                drop(lease);
            }
            LightingPreviewState::Active { handle, lease, .. } => {
                handle.detach_on_drop();
                drop(handle);
                drop(lease);
            }
            LightingPreviewState::Stopping { join_handle, .. } => {
                join_handle.abort();
            }
        }
        self.lighting_preview_active = false;
        self.lighting_preview_remaining_secs = 0;
    }

    pub(in crate::store) fn build_lighting_modal_projection(
        &self,
        validation_error: Option<String>,
    ) -> Result<LightingEditorModalProjection, WorkbenchError> {
        let (pid, lid) = self.require_selected_profile_and_layer()?;
        let doc = &self.document_store.draft.document;
        let layer_name = doc
            .editable
            .graph
            .layers
            .get(&lid)
            .map(|l| l.name.clone())
            .unwrap_or_else(|| "默认层".to_string());
        let lighting_opt = doc.lighting(&lid).ok();
        let has_lighting = lighting_opt.is_some();
        let backlight = lighting_opt.as_ref().map(|l| {
            build_zone_projection(
                LightingZone::Backlight,
                "按键背光 (Backlight)",
                &l.backlight,
            )
        });
        let underglow = lighting_opt.as_ref().map(|l| {
            build_zone_projection(
                LightingZone::Underglow,
                "底灯环绕 (Underglow)",
                &l.underglow,
            )
        });
        let preview_active =
            self.lighting_preview_active && self.preview_layer_id() == Some(lid.as_str());
        Ok(LightingEditorModalProjection {
            profile_id: pid,
            layer_id: lid.clone(),
            layer_name,
            apply_to_all_layers: self.lighting_apply_to_all_layers,
            can_add_lighting: !doc.is_protected_oai_layer(&lid) && !has_lighting,
            has_lighting,
            backlight,
            underglow,
            preview_active,
            preview_remaining_secs: if preview_active {
                self.lighting_preview_remaining_secs
            } else {
                0
            },
            validation_error,
        })
    }
}
fn build_zone_projection(
    zone: LightingZone,
    zone_title: &str,
    raw: &Value,
) -> LightingZoneProjection {
    let effect: Option<LightingEffect> = raw
        .get("effect")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let brightness_percent = raw
        .get("brightness")
        .and_then(|v| v.as_f64())
        .map(|f| (f.clamp(0.0, 1.0) * 100.0).round() as u8)
        .unwrap_or(100);
    let speed_percent = raw
        .get("speed")
        .and_then(|v| v.as_f64())
        .map(|f| (f.clamp(0.0, 1.0) * 100.0).round() as u8)
        .unwrap_or(50);
    let magic_percent = raw
        .get("magic")
        .and_then(|v| v.as_f64())
        .map(|f| (f.clamp(0.0, 1.0) * 100.0).round() as u8)
        .unwrap_or(50);
    let color_u32 = raw
        .get("color")
        .and_then(|v| v.as_u64())
        .map(|n| (n as u32) & 0x00FF_FFFF)
        .unwrap_or(0x00FF_FFFF);
    let color_hex = format!("#{color_u32:06X}");
    let (can_edit_color, can_edit_brightness, can_edit_speed, can_edit_magic) = match effect {
        Some(LightingEffect::Off) => (false, false, false, false),
        Some(LightingEffect::Solid) => (true, true, false, false),
        Some(LightingEffect::Gradient) => (true, true, false, true),
        Some(LightingEffect::Snake) => (true, true, true, false),
        Some(LightingEffect::Rainbow) => (false, true, true, true),
        Some(LightingEffect::Breath) => (true, true, true, true),
        None => (false, false, false, false),
    };
    LightingZoneProjection {
        zone,
        zone_title: zone_title.to_string(),
        effect,
        brightness_percent,
        speed_percent,
        magic_percent,
        color_hex,
        can_edit_color,
        can_edit_brightness,
        can_edit_speed,
        can_edit_magic,
    }
}
