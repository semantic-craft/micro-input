use mi_proto::v070_capabilities::SaRgbEffect;
use mi_session::DeviceSession;

use crate::store::{HardwareLoopEvent, SystemLifecycle, WorkbenchError, WorkbenchStore};
use crate::v070_hardware::{
    format_hex_color, parse_v070_action, ParsedV070Action, V070BridgeOutcome, V070HardwareAction,
    V070HardwareProjection, V070HostPreference, V070MouseConfigProjection, V070PmStateProjection,
    V070SaRgbProjection, ValidatedV070DeviceCommand,
};
use crate::v070_session_sa_rgb::{
    resolve_desired_for_device_layer, resolve_desired_for_document_layer, DesiredTarget,
    LayerLightingResolution, ManualSaRgbWrite, SaRgbLitStyle, UrgentClearReason,
};

pub(crate) use crate::runtime::device::{
    execute_v070_command_on_session, fetch_v070_snapshot_on_session, record_keymap_parses,
    V070BridgeCommand,
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedKeymapModeCache {
    pub path: std::path::PathBuf,
    pub profile: Option<u8>,
    pub len: u64,
    pub modified: Option<std::time::SystemTime>,
    pub modes: [Option<String>; 6],
}

pub(super) fn cached_active_mode(
    session: &DeviceSession,
    profile: Option<u8>,
    layer: Option<u8>,
) -> Option<String> {
    let mode = session.cached_joystick_hardware_mode(profile, layer);
    record_keymap_parses(session);
    mode
}

pub(crate) fn resolve_transport_layer_for_joystick_mode(
    desired_mode: &str,
    layer_modes: &[Option<String>; 6],
    current_layer: Option<u8>,
) -> Option<u8> {
    let find_mode = |order: &[u8], expected: &str| -> Option<u8> {
        order.iter().copied().find(|&layer| {
            layer_modes
                .get(usize::from(layer - 1))
                .and_then(|m| m.as_deref())
                == Some(expected)
        })
    };
    match desired_mode.trim().to_ascii_lowercase().as_str() {
        "logical_sectors" | "radial" | "sectors" => find_mode(&[2, 4, 3, 1], "radial"),
        "mouse" => find_mode(&[3, 1, 2, 4], "mouse"),
        "scroll" => find_mode(&[4, 3, 2, 1], "scroll"),
        "source" => {
            if matches!(current_layer, Some(5 | 6)) {
                [2_u8, 3, 4, 1].into_iter().find(|&layer| {
                    layer_modes
                        .get(usize::from(layer - 1))
                        .and_then(|m| m.as_ref())
                        .is_some()
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct V070HardwareController {
    pub projection: V070HardwareProjection,
    pub next_seq: u64,
    pub in_flight_seq: Option<u64>,
    pub last_snapshot_session_id: Option<u64>,
    pub expected_layer_echo: Option<(u8, std::time::Instant)>,
    pub pending_auto_layer_sync: Option<u8>,
    pub device_layer_override: Option<u8>,
    pub planned_mode_cache: Option<PlannedKeymapModeCache>,
    pub scroll_channel_available: bool,
}

impl V070HardwareController {
    pub fn allocate_seq(&mut self) -> u64 {
        self.next_seq = self.next_seq.saturating_add(1);
        self.next_seq
    }

    pub fn set_host_sleep_status(&mut self, status: &str) {
        self.projection.host_sleep_status = status.to_string();
    }

    pub fn consume_expected_layer_echo(&mut self, layer: u8, now: std::time::Instant) -> bool {
        if let Some((expected, deadline)) = self.expected_layer_echo {
            if now > deadline {
                self.expected_layer_echo = None;
                return false;
            }
            if expected == layer {
                self.expected_layer_echo = None;
                return true;
            }
        }
        false
    }

    pub fn has_layer_sync_in_flight(&self, now: std::time::Instant) -> bool {
        self.pending_auto_layer_sync.is_some()
            || self
                .expected_layer_echo
                .is_some_and(|(_, deadline)| now <= deadline)
    }

    pub fn on_disconnected(&mut self) {
        self.projection.supported = false;
        self.projection.busy = false;
        self.projection.synced = false;
        self.projection.active_profile = None;
        self.projection.active_layer = None;
        self.projection.active_joystick_mode = None;
        self.projection.battery_percent = None;
        self.projection.is_charging = None;
        self.projection.last_error = None;
        self.projection.status_message = "需连接 0.7.0-rc.16+ 独占固件设备".into();
        self.in_flight_seq = None;
        self.last_snapshot_session_id = None;
        self.expected_layer_echo = None;
        self.pending_auto_layer_sync = None;
        self.device_layer_override = None;
    }

    pub fn mark_supported(
        &mut self,
        version: &str,
        profile_index: Option<u8>,
        layer_index: Option<u8>,
        battery_percent: Option<u8>,
        is_charging: Option<bool>,
    ) {
        self.projection.supported = true;
        if profile_index.is_some() {
            self.projection.active_profile = profile_index;
        }
        if layer_index.is_some() {
            self.projection.active_layer = layer_index;
        }
        if battery_percent.is_some() {
            self.projection.battery_percent = battery_percent;
        }
        if is_charging.is_some() {
            self.projection.is_charging = is_charging;
        }
        if !self.projection.synced {
            self.projection.status_message = format!("已识别 {version} 硬件能力，等待同步");
        }
    }

    pub fn apply_profile_layer_notification(&mut self, profile_index: u8, layer_index: u8) {
        self.projection.active_profile = Some(profile_index);
        self.projection.active_layer = Some(layer_index);
        self.projection.last_error = None;
        self.projection.status_message =
            format!("板载层已同步至 P{profile_index} · 第 {layer_index} 层");
    }

    pub fn apply_outcome(&mut self, seq: u64, result: Result<V070BridgeOutcome, String>) {
        if seq == 0 && self.in_flight_seq.is_some() && self.projection.synced {
            return;
        }
        if seq != 0 {
            if let Some(in_flight) = self.in_flight_seq {
                if seq < in_flight {
                    return;
                }
            }
        }
        if Some(seq) == self.in_flight_seq || (seq == 0 && self.in_flight_seq.is_none()) {
            self.projection.busy = false;
            self.in_flight_seq = None;
        }
        match result {
            Ok(V070BridgeOutcome::Snapshot(snap)) => {
                self.projection.supported = true;
                self.projection.synced = true;
                self.projection.last_error = None;
                self.last_snapshot_session_id = Some(snap.session_id);
                if snap.active_profile.is_some() {
                    self.projection.active_profile = snap.active_profile;
                }
                if snap.active_layer.is_some() {
                    self.projection.active_layer = snap.active_layer;
                }
                self.projection.active_joystick_mode = snap.active_joystick_mode;
                if snap.battery_percent.is_some() {
                    self.projection.battery_percent = snap.battery_percent;
                }
                if snap.is_charging.is_some() {
                    self.projection.is_charging = snap.is_charging;
                }
                self.projection.mouse =
                    V070MouseConfigProjection::from_mouse_config(&snap.mouse, snap.deadzone);
                self.projection.pm_config = snap.pm_config;
                self.projection.pm_state = V070PmStateProjection::from_pm_state(&snap.pm_state);
                self.projection.device_name = snap.device_name;
                self.projection.status_message =
                    format!("0.7.0 硬件能力已同步（{}）", snap.version);
            }
            Ok(V070BridgeOutcome::ProfileLayer {
                profile_index,
                layer_index,
            }) => {
                if let Some(profile) = profile_index {
                    self.projection.active_profile = Some(profile);
                }
                self.projection.active_layer = Some(layer_index);
                self.projection.last_error = None;
                self.projection.status_message =
                    format!("已切换当前板载层至第 {layer_index} 层（不写入闪存）");
            }
            Ok(V070BridgeOutcome::JoystickHardwareModeUpdated {
                mode,
                active_profile,
                active_layer,
            }) => {
                if let Some(profile) = active_profile {
                    self.projection.active_profile = Some(profile);
                }
                if let Some(layer) = active_layer {
                    self.projection.active_layer = Some(layer);
                }
                let mode_label = match mode.as_str() {
                    "mouse" => "硬件鼠标（MOUSE）",
                    "scroll" => "硬件滚轮（SCROLL）",
                    "vendor" => "原生通道（VENDOR）",
                    "radial" => "四向扇区（RADIAL）",
                    other => other,
                };
                self.projection.active_joystick_mode = Some(mode.clone());
                self.projection.last_error = None;
                self.projection.status_message = format!("已同步板载摇杆硬件模式为{mode_label}");
            }
            Ok(V070BridgeOutcome::MouseConfigUpdated { mouse }) => {
                self.projection.mouse = V070MouseConfigProjection::from_mouse_config(
                    &mouse,
                    self.projection.mouse.deadzone,
                );
                self.projection.last_error = None;
                self.projection.status_message =
                    format!("已更新硬件鼠标参数（{}）", self.projection.mouse.preset);
            }
            Ok(V070BridgeOutcome::DeadzoneUpdated { deadzone }) => {
                self.projection.mouse.deadzone = deadzone;
                self.projection.last_error = None;
                self.projection.status_message = format!("已更新摇杆防漂移死区（{deadzone:.2}）");
            }
            Ok(V070BridgeOutcome::PmConfigUpdated { pm_config }) => {
                self.projection.pm_config = pm_config;
                self.projection.last_error = None;
                self.projection.status_message = "已更新电源管理设置".into();
            }
            Ok(V070BridgeOutcome::DeviceRenamed { device_name }) => {
                let updated_name = device_name.name.clone();
                self.projection.device_name = device_name;
                self.projection.last_error = None;
                self.projection.status_message = format!("设备名称已更新为 {updated_name}");
            }
            Ok(V070BridgeOutcome::SaRgbApplied {
                sa,
                rgb,
                brightness,
                speed,
                effect,
            }) => {
                self.projection.sa_rgb = V070SaRgbProjection {
                    sa: Some(sa.get()),
                    color_hex: format_hex_color(rgb),
                    brightness,
                    speed,
                    effect: effect.as_u8(),
                };
                self.projection.last_error = None;
                self.projection.status_message = format!("已更新 SA #{} 独立灯效", sa.get());
            }
            Ok(V070BridgeOutcome::SaRgbReset { sa }) => {
                self.projection.sa_rgb.sa = Some(sa.get());
                self.projection.sa_rgb.effect = SaRgbEffect::Off.as_u8();
                self.projection.last_error = None;
                self.projection.status_message = format!("已恢复 SA #{} 默认背景灯效", sa.get());
            }
            Err(error) => {
                self.projection.last_error = Some(error.clone());
                self.projection.status_message = error;
            }
        }
    }
}

fn map_layer_lighting_resolution(res: LayerLightingResolution) -> DesiredTarget {
    match res {
        LayerLightingResolution::Active(map) => DesiredTarget::Active(map),
        LayerLightingResolution::ProtectedOai => {
            DesiredTarget::UrgentClear(UrgentClearReason::ProtectedLayer)
        }
        LayerLightingResolution::MissingLayer => {
            DesiredTarget::Active(std::collections::BTreeMap::new())
        }
    }
}

enum V070CommandTarget {
    SixLayerBridge(std::sync::Arc<DeviceSession>),
    DirectSession(std::sync::Arc<DeviceSession>),
}

impl V070CommandTarget {
    fn into_session(self) -> std::sync::Arc<DeviceSession> {
        match self {
            Self::SixLayerBridge(session) | Self::DirectSession(session) => session,
        }
    }
}

impl WorkbenchStore {
    fn resolve_v070_command_target(&self) -> Result<V070CommandTarget, String> {
        if let Some(running) = &self.six_layer_running {
            if running.receiver.failure().is_some() {
                return Err("USB 专用桥接当前未连接".into());
            }
            let session = running
                .live_vendor_session()
                .ok_or_else(|| "USB 专用桥接当前未连接".to_string())?;
            session.require_v070_capable().map_err(|e| e.to_string())?;
            return Ok(V070CommandTarget::SixLayerBridge(session));
        }
        let session = self
            .device_session
            .as_ref()
            .ok_or_else(|| "未连接支持 0.7.0 硬件能力的 USB 专用设备".to_string())?;
        session.require_v070_capable().map_err(|e| e.to_string())?;
        Ok(V070CommandTarget::DirectSession(std::sync::Arc::clone(
            session,
        )))
    }

    pub fn live_v070_session(&self) -> Option<std::sync::Arc<DeviceSession>> {
        self.resolve_v070_command_target()
            .ok()
            .map(V070CommandTarget::into_session)
    }

    pub(crate) fn teardown_v070_session_sa_rgb(&mut self) {
        let session = self.live_v070_session();
        self.sa_rgb_coordinator
            .teardown_blocking(&self.tokio_runtime, session);
    }

    pub(crate) fn sync_v070_session_sa_rgb(&mut self) {
        if self.system_lifecycle != SystemLifecycle::Awake
            || self.firmware_update.reserved()
            || self.is_lighting_preview_busy()
        {
            self.sa_rgb_coordinator
                .sync(DesiredTarget::Inactive, None, &self.tokio_runtime);
            return;
        }
        let Some(session) = self.live_v070_session() else {
            self.sa_rgb_coordinator
                .sync(DesiredTarget::Inactive, None, &self.tokio_runtime);
            return;
        };
        if !self.document_store.v070_session_sa_rgb_sync_enabled() {
            self.sa_rgb_coordinator.sync(
                DesiredTarget::Inactive,
                Some(session),
                &self.tokio_runtime,
            );
            return;
        }
        let target = self.resolve_v070_session_sa_rgb_target();
        self.sa_rgb_coordinator
            .sync(target, Some(session), &self.tokio_runtime);
    }

    pub fn preview_v070_session_sa_rgb_target(&self) -> DesiredTarget {
        self.resolve_v070_session_sa_rgb_target()
    }

    fn resolve_v070_session_sa_rgb_target(&self) -> DesiredTarget {
        if !self.lighting_arbiter.view().settings.lighting_enabled {
            return DesiredTarget::UrgentClear(UrgentClearReason::OptInDisabled);
        }
        let glow_on_working = self
            .lighting_arbiter
            .view()
            .settings
            .glow_on_working_sessions;
        let unified_active = self.effective_unified_inbox();
        let unified_slot_kinds = || {
            self.session_navigation
                .unified_slot_table
                .slot_session_kinds(self.lighting_arbiter.view().acknowledged_watermarks)
                .map(|kind| {
                    crate::v070_session_sa_rgb::filter_session_kind_for_lighting(
                        kind,
                        glow_on_working,
                    )
                })
        };
        let slot_kinds_for_source = |source: crate::store::LiveSessionSource| {
            self.slot_table_for_source(source)
                .slot_session_kinds(self.lighting_arbiter.view().acknowledged_watermarks)
                .map(|kind| {
                    crate::v070_session_sa_rgb::filter_session_kind_for_lighting(
                        kind,
                        glow_on_working,
                    )
                })
        };
        let source_for_board_route = |route: &mi_model::board_layers::BoardLayerRoute| match route {
            mi_model::board_layers::BoardLayerRoute::HostProfile { profile_id } => {
                self.source_for_profile_id(profile_id)
            }
            mi_model::board_layers::BoardLayerRoute::Native {
                owner: mi_model::board_layers::NativeLayerOwner::Codex,
                ..
            } => crate::store::LiveSessionSource::Codex,
            _ => self.desired_live_session_source(),
        };
        let fallback_sa = self
            .v070_hardware
            .projection
            .sa_rgb
            .sa
            .and_then(mi_model::SaId::new);

        if let Some(running) = &self.six_layer_running {
            let Some(l) = self
                .v070_hardware
                .projection
                .active_layer
                .or_else(|| {
                    Some(
                        running
                            .observed_layer
                            .load(std::sync::atomic::Ordering::Acquire),
                    )
                })
                .filter(|l| (1..=6).contains(l))
            else {
                return DesiredTarget::UrgentClear(UrgentClearReason::ProtectedLayer);
            };
            let Ok(board_layer) = mi_model::board_layers::BoardLayer::try_from(l) else {
                return DesiredTarget::UrgentClear(UrgentClearReason::ProtectedLayer);
            };
            let route = self
                .document_store
                .board_layer_plan()
                .map(|p| p.route(board_layer))
                .unwrap_or_else(|| running.installation.plan.desired.route(board_layer));
            if matches!(
                route,
                mi_model::board_layers::BoardLayerRoute::Native { .. }
            ) {
                return DesiredTarget::UrgentClear(UrgentClearReason::ProtectedLayer);
            }
            let slot_kinds = if unified_active {
                unified_slot_kinds()
            } else {
                let board_source = if self.document_store.unified_profile_mode() {
                    self.document_store
                        .locked_profile_id()
                        .or_else(|| self.document_store.host_active_profile_id())
                        .map(|pid| self.source_for_profile_id(&pid))
                        .unwrap_or_else(|| source_for_board_route(route))
                } else if let Some(locked_id) = self.document_store.locked_profile_id() {
                    self.source_for_profile_id(&locked_id)
                } else if self.six_layer_user_pinned {
                    self.document_store
                        .host_active_profile_id()
                        .map(|pid| self.source_for_profile_id(&pid))
                        .unwrap_or_else(|| source_for_board_route(route))
                } else {
                    source_for_board_route(route)
                };
                slot_kinds_for_source(board_source)
            };
            let compiled_layer = running.installation.plan.compiled_board_layer(board_layer);
            return map_layer_lighting_resolution(resolve_desired_for_device_layer(
                &compiled_layer,
                &slot_kinds,
                None,
            ));
        }

        let doc = &self.document_store.draft.document;
        let is_device_snapshot = doc.origin["kind"] == "device-snapshot";
        let resolve_snapshot_board_layer = |layer_1_based: u8| -> Option<DesiredTarget> {
            if !is_device_snapshot || layer_1_based < 1 {
                return None;
            }
            let p = self.v070_hardware.projection.active_profile?;
            let dev_layer = self
                .document_store
                .draft
                .config
                .profiles
                .get(usize::from(p))
                .and_then(|prof| prof.layers.get(usize::from(layer_1_based - 1)))?;
            let slot_kinds = if unified_active {
                unified_slot_kinds()
            } else {
                let board_source = mi_model::board_layers::BoardLayer::try_from(layer_1_based)
                    .ok()
                    .and_then(|bl| {
                        self.document_store
                            .board_layer_plan()
                            .map(|plan| source_for_board_route(plan.route(bl)))
                    })
                    .unwrap_or_else(|| self.desired_live_session_source());
                slot_kinds_for_source(board_source)
            };
            Some(map_layer_lighting_resolution(
                resolve_desired_for_device_layer(dev_layer, &slot_kinds, fallback_sa),
            ))
        };

        if is_device_snapshot && doc.editable.graph.profiles.is_empty() {
            let target_layer = self
                .v070_hardware
                .device_layer_override
                .or(self.v070_hardware.projection.active_layer);
            return target_layer
                .and_then(resolve_snapshot_board_layer)
                .unwrap_or_else(|| DesiredTarget::Active(std::collections::BTreeMap::new()));
        }

        let Some(active_pid) = self
            .effective_resolved_active_profile_id()
            .or_else(|| self.selected_profile_id.clone())
        else {
            return DesiredTarget::Active(std::collections::BTreeMap::new());
        };
        let Some(profile) = doc.editable.graph.profiles.get(&active_pid) else {
            return DesiredTarget::Active(std::collections::BTreeMap::new());
        };
        let slot_kinds = if unified_active {
            unified_slot_kinds()
        } else {
            slot_kinds_for_source(self.source_for_profile_id(&active_pid))
        };

        if let Some(l) = self.v070_hardware.device_layer_override.filter(|&l| l >= 1) {
            if let Some(lid) = profile.layer_order.get(usize::from(l - 1)) {
                return map_layer_lighting_resolution(resolve_desired_for_document_layer(
                    doc,
                    lid,
                    &slot_kinds,
                    fallback_sa,
                ));
            }
            return resolve_snapshot_board_layer(l)
                .unwrap_or_else(|| DesiredTarget::Active(std::collections::BTreeMap::new()));
        }

        if self.is_active_lighting_protected() {
            return DesiredTarget::UrgentClear(UrgentClearReason::ProtectedLayer);
        }

        let active_lid = if self.selected_profile_id.as_deref() == Some(active_pid.as_str()) {
            self.selected_layer_id
                .as_ref()
                .filter(|lid| profile.layer_order.iter().any(|id| id == *lid))
                .or_else(|| profile.layer_order.first())
        } else {
            profile.layer_order.first()
        };
        let Some(lid) = active_lid else {
            return DesiredTarget::Active(std::collections::BTreeMap::new());
        };
        map_layer_lighting_resolution(resolve_desired_for_document_layer(
            doc,
            lid,
            &slot_kinds,
            fallback_sa,
        ))
    }

    pub(super) fn has_active_v070_device(&self) -> bool {
        self.resolve_v070_command_target().is_ok()
    }

    pub(super) fn schedule_v070_refresh(&mut self) -> Result<(), String> {
        self.dispatch_v070_hardware_action(V070HardwareAction::Refresh)
    }

    pub(super) fn trigger_v070_session_snapshot_if_supported(
        &mut self,
        session: &std::sync::Arc<DeviceSession>,
    ) {
        let Ok(version) = session.require_v070_capable() else {
            return;
        };
        let observed_pl = session.observed_profile_layer();
        let (battery, charging) = session.observed_battery_status();
        self.v070_hardware.mark_supported(
            &version,
            observed_pl.map(|(p, _)| p),
            observed_pl.map(|(_, l)| l),
            battery,
            charging,
        );
        if self.v070_hardware.last_snapshot_session_id == Some(session.id) {
            return;
        }
        self.v070_hardware.last_snapshot_session_id = Some(session.id);
        let session_clone = std::sync::Arc::clone(session);
        let inbox = self.hardware_event_tx.clone();
        self.tokio_runtime.spawn(async move {
            let mut notif_rx = session_clone.notifications();
            let snap_result = fetch_v070_snapshot_on_session(&session_clone, false)
                .await
                .map(Box::new)
                .map(V070BridgeOutcome::Snapshot);
            let _ = inbox.send(HardwareLoopEvent::V070CapabilityOutcome {
                session_id: session_clone.id,
                seq: 0,
                result: snap_result,
            });
            loop {
                tokio::select! {
                    _ = session_clone.wait_disconnected() => break,
                    received = notif_rx.recv() => {
                        match received {
                            Ok(msg) => {
                                if let mi_proto::HostNotification::ProfileLayer(ref raw) = msg.notification {
                                    if let Some((profile_index, layer_index)) =
                                        mi_proto::v070_capabilities::parse_profile_layer_notification(raw)
                                    {
                                        let _ = inbox.send(HardwareLoopEvent::V070ProfileLayerChanged {
                                            session_id: session_clone.id,
                                            profile_index,
                                            layer_index,
                                        });
                                    }
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            }
        });
    }

    pub(crate) fn installed_board_layer_joystick_modes(&mut self) -> [Option<String>; 6] {
        let installation = self
            .six_layer_running
            .as_ref()
            .map(|running| &running.installation)
            .or(self.six_layer_state.installation.as_ref());
        let live = self.live_v070_session();
        // A direct session's verified snapshot is also the fallback without an installation.
        let session = live.as_ref().or_else(|| {
            self.device_session
                .as_ref()
                .filter(|_| installation.is_none())
        });
        if let Some(session) = session {
            let modes =
                session.cached_joystick_layer_modes(self.v070_hardware.projection.active_profile);
            record_keymap_parses(session);
            if modes.iter().any(Option::is_some) {
                return modes;
            }
        }
        if let Some(inst) = installation {
            let profile = u8::try_from(inst.profile_index).ok();
            let planned_path = inst.backup.join("planned-keymap.json");
            if let Ok(meta) = std::fs::metadata(&planned_path) {
                if meta.is_file() {
                    let len = meta.len();
                    let modified = meta.modified().ok();
                    let hit = self
                        .v070_hardware
                        .planned_mode_cache
                        .as_ref()
                        .filter(|cache| {
                            cache.path == planned_path
                                && cache.profile == profile
                                && cache.len == len
                                && cache.modified == modified
                        });
                    if let Some(cache) = hit {
                        if cache.modes.iter().any(Option::is_some) {
                            return cache.modes.clone();
                        }
                    } else if let Ok(bytes) = std::fs::read(&planned_path) {
                        mi_macos::perf::inc_keymap_joystick_parses();
                        let modes =
                            mi_model::apply::extract_keymap_layer_joystick_modes(&bytes, profile);
                        self.v070_hardware.planned_mode_cache = Some(PlannedKeymapModeCache {
                            path: planned_path,
                            profile,
                            len,
                            modified,
                            modes: modes.clone(),
                        });
                        if modes.iter().any(Option::is_some) {
                            return modes;
                        }
                    }
                }
            }
            let raw = inst.plan.board_layer_joystick_modes();
            return std::array::from_fn(|idx| match raw[idx] {
                Some(mode) => Some(mode.to_ascii_lowercase()),
                None if idx == 0 => Some("vendor".to_string()),
                None => Some("radial".to_string()),
            });
        }
        Default::default()
    }

    pub(crate) fn refresh_installed_board_layer_mode_cache(&mut self) {
        let resolved = self.installed_board_layer_joystick_modes();
        self.v070_hardware.scroll_channel_available =
            resolve_transport_layer_for_joystick_mode("scroll", &resolved, None).is_some();
    }

    pub(crate) fn resolve_safe_auto_sync_board_layer(&mut self) -> Option<u8> {
        if self.system_lifecycle != SystemLifecycle::Awake
            || self.firmware_update.reserved()
            || self.six_layer_job.is_some()
        {
            return None;
        }
        if !self.has_active_v070_device()
            || self.v070_hardware.projection.host_sleep_status != "awake"
        {
            return None;
        }
        if !self.document_store.host_execution_enabled() {
            return None;
        }
        let doc = &self.document_store.host_store().draft.document;
        if self.document_store.unified_profile_mode() {
            let target_pid = self
                .document_store
                .locked_profile_id()
                .or_else(|| self.document_store.host_active_profile_id())
                .or_else(|| {
                    self.find_canonical_profile_id(crate::sidebar::CanonicalAgent::Antigravity)
                })?;
            let profile = doc.editable.graph.profiles.get(&target_pid)?;
            if profile
                .layer_order
                .iter()
                .any(|lid| doc.is_protected_oai_layer(lid))
            {
                return None;
            }
            let desired_mode = profile
                .layer_order
                .first()
                .and_then(|lid| doc.editable.graph.layers.get(lid))
                .and_then(|layer| layer.control_settings.as_ref())
                .map(|settings| settings.joystick_mode.as_str())
                .unwrap_or("logical_sectors")
                .to_owned();
            let layer_modes = self.installed_board_layer_joystick_modes();
            return resolve_transport_layer_for_joystick_mode(
                &desired_mode,
                &layer_modes,
                self.v070_hardware.projection.active_layer,
            );
        }
        if !self.document_store.v070_auto_layer_sync_enabled() {
            return None;
        }
        let target_pid = if let Some(locked_pid) = self.document_store.locked_profile_id() {
            locked_pid
        } else if self.six_layer_running.is_none() || self.six_layer_user_pinned {
            self.document_store.host_active_profile_id()?
        } else {
            return None;
        };
        let profile = doc.editable.graph.profiles.get(&target_pid)?;
        if profile
            .layer_order
            .iter()
            .any(|lid| doc.is_protected_oai_layer(lid))
        {
            return None;
        }
        let plan = self.document_store.board_layer_plan()?;
        let installed_plan = self
            .six_layer_running
            .as_ref()
            .map(|running| &running.installation.plan.desired);
        for layer in mi_model::board_layers::BoardLayer::ALL {
            let plan_matches = matches!(
                plan.route(layer),
                mi_model::board_layers::BoardLayerRoute::HostProfile { profile_id }
                    if profile_id == &target_pid
            );
            if !plan_matches {
                continue;
            }
            if let Some(desired) = installed_plan {
                let desired_matches = matches!(
                    desired.route(layer),
                    mi_model::board_layers::BoardLayerRoute::HostProfile { profile_id }
                        if profile_id == &target_pid
                );
                if !desired_matches {
                    continue;
                }
            }
            return Some(layer.number());
        }
        None
    }

    pub(crate) fn maybe_sync_v070_active_profile_layer(&mut self) -> bool {
        self.maybe_sync_v070_active_profile_layer_inner(false)
    }

    fn maybe_sync_v070_active_profile_layer_inner(&mut self, force: bool) -> bool {
        if self.is_lighting_preview_busy() {
            return false;
        }
        let Some(layer) = self.resolve_safe_auto_sync_board_layer() else {
            self.v070_hardware.pending_auto_layer_sync = None;
            return false;
        };
        if !force
            && !self.v070_hardware.projection.busy
            && self.v070_hardware.projection.active_layer == Some(layer)
        {
            self.v070_hardware.pending_auto_layer_sync = None;
            return false;
        }
        if self.v070_hardware.projection.busy {
            self.v070_hardware.pending_auto_layer_sync = Some(layer);
            return false;
        }
        self.v070_hardware.pending_auto_layer_sync = None;
        if self
            .dispatch_v070_hardware_action(V070HardwareAction::SelectLayer { layer })
            .is_err()
        {
            self.v070_hardware.expected_layer_echo = None;
            return false;
        }
        true
    }

    pub(super) fn dispatch_v070_hardware(
        &mut self,
        action: V070HardwareAction,
    ) -> Result<(), WorkbenchError> {
        let result = self
            .require_awake()
            .map_err(|e| e.to_string())
            .and_then(|()| {
                if self.firmware_update.is_busy() {
                    return Err("固件操作正在进行，请等待完成".into());
                }
                self.dispatch_v070_hardware_action(action)
            });
        if let Err(error) = &result {
            self.v070_hardware.projection.last_error = Some(error.clone());
            self.v070_hardware.projection.status_message = error.clone();
        }
        self.commit_runtime_update();
        result.map_err(WorkbenchError::Routing)
    }

    pub(super) fn dispatch_v070_hardware_action(
        &mut self,
        action: V070HardwareAction,
    ) -> Result<(), String> {
        if self.firmware_update.reserved() {
            return Err("固件更新流程正在占用设备，请结束后再试".into());
        }
        let parsed = parse_v070_action(
            action,
            &self.v070_hardware.projection.mouse,
            self.v070_hardware.projection.device_name.max_length,
        )?;
        match parsed {
            ParsedV070Action::HostPreference(V070HostPreference::AutoLayerSync { enabled }) => {
                self.document_store
                    .set_v070_auto_layer_sync_enabled(enabled)?;
                self.v070_hardware.projection.last_error = None;
                if enabled {
                    self.v070_hardware.projection.status_message =
                        "已开启方案切层联动（仅 RAM 零擦写）".into();
                    let _ = self.maybe_sync_v070_active_profile_layer();
                } else {
                    self.v070_hardware.pending_auto_layer_sync = None;
                    self.v070_hardware.expected_layer_echo = None;
                    self.v070_hardware.projection.status_message = "已关闭方案切层联动".into();
                }
                Ok(())
            }
            ParsedV070Action::HostPreference(V070HostPreference::SessionSaRgbSync { enabled }) => {
                self.document_store
                    .set_v070_session_sa_rgb_sync_enabled(enabled)?;
                self.v070_hardware.projection.last_error = None;
                if enabled {
                    self.v070_hardware.projection.status_message =
                        "已开启 AI 会话状态自动映灯".into();
                    self.sync_v070_session_sa_rgb();
                } else {
                    if self.is_lighting_preview_busy() {
                        self.sa_rgb_coordinator.sync(
                            DesiredTarget::Inactive,
                            None,
                            &self.tokio_runtime,
                        );
                    } else {
                        let session = self.live_v070_session();
                        self.sa_rgb_coordinator.sync(
                            DesiredTarget::UrgentClear(UrgentClearReason::OptInDisabled),
                            session,
                            &self.tokio_runtime,
                        );
                    }
                    self.v070_hardware.projection.status_message =
                        "已关闭 AI 会话状态自动映灯".into();
                }
                Ok(())
            }
            ParsedV070Action::DeviceCommand(command) => {
                if self.v070_hardware.projection.busy {
                    return Err("上一条 0.7.0 硬件指令尚未完成".into());
                }
                let _ = self.resolve_v070_command_target()?;
                if self.is_lighting_preview_busy() {
                    self.end_lighting_preview_blocking(
                        crate::store::lighting_preview_store::LightingPreviewStopReason::ExclusiveDeviceTransition,
                    );
                }
                let document_dir = self.config.document_dir.clone();
                let active_six_layer_backup = self
                    .six_layer_running
                    .as_ref()
                    .map(|running| running.installation.backup.clone())
                    .or_else(|| {
                        self.six_layer_state
                            .installation
                            .as_ref()
                            .filter(|inst| {
                                inst.status == crate::six_layer_runtime::InstallationStatus::Applied
                            })
                            .map(|inst| inst.backup.clone())
                    });
                let echo_target = match &command {
                    ValidatedV070DeviceCommand::SelectLayer { layer } => {
                        Some((*layer, std::time::Duration::from_secs(2)))
                    }
                    ValidatedV070DeviceCommand::ApplyJoystickHardwareMode { .. } => self
                        .v070_hardware
                        .projection
                        .active_layer
                        .map(|layer| (layer, std::time::Duration::from_secs(5))),
                    _ => None,
                };
                match self.resolve_v070_command_target()? {
                    V070CommandTarget::SixLayerBridge(_) => {
                        let seq = self.v070_hardware.allocate_seq();
                        let cmd = V070BridgeCommand {
                            seq,
                            command,
                            document_dir,
                            active_six_layer_backup,
                        };
                        self.six_layer_running
                            .as_ref()
                            .ok_or_else(|| "USB 专用桥接当前未连接".to_string())?
                            .send_v070_command(cmd)?;
                        self.v070_hardware.projection.busy = true;
                        self.v070_hardware.in_flight_seq = Some(seq);
                        self.v070_hardware.projection.last_error = None;
                        if let Some((layer, ttl)) = echo_target {
                            self.v070_hardware.expected_layer_echo =
                                Some((layer, self.update_now + ttl));
                        }
                        Ok(())
                    }
                    V070CommandTarget::DirectSession(session) => {
                        let seq = self.v070_hardware.allocate_seq();
                        let cmd = V070BridgeCommand {
                            seq,
                            command,
                            document_dir,
                            active_six_layer_backup,
                        };
                        self.v070_hardware.projection.busy = true;
                        self.v070_hardware.in_flight_seq = Some(seq);
                        self.v070_hardware.projection.last_error = None;
                        if let Some((layer, ttl)) = echo_target {
                            self.v070_hardware.expected_layer_echo =
                                Some((layer, self.update_now + ttl));
                        }
                        let inbox = self.hardware_event_tx.clone();
                        self.tokio_runtime.spawn(async move {
                            let result = execute_v070_command_on_session(&session, &cmd).await;
                            let _ = inbox.send(HardwareLoopEvent::V070CapabilityOutcome {
                                session_id: session.id,
                                seq,
                                result,
                            });
                        });
                        Ok(())
                    }
                }
            }
        }
    }

    pub(super) fn owns_v070_session_id(&self, session_id: u64) -> bool {
        let owns_six_layer = self
            .six_layer_running
            .as_ref()
            .is_some_and(|running| running.vendor_session_id() == Some(session_id));
        let owns_direct = self
            .device_session
            .as_ref()
            .is_some_and(|session| session.id == session_id);
        owns_six_layer || owns_direct
    }

    pub(super) fn handle_v070_capability_outcome(
        &mut self,
        session_id: u64,
        seq: u64,
        result: Result<V070BridgeOutcome, String>,
    ) {
        if !self.owns_v070_session_id(session_id) {
            return;
        }
        let mut is_manual_sa_rgb = false;
        if let Ok(ref outcome) = result {
            let sync_enabled = self.document_store.v070_session_sa_rgb_sync_enabled();
            match outcome {
                V070BridgeOutcome::SaRgbApplied {
                    sa,
                    rgb,
                    brightness,
                    speed,
                    effect,
                } => {
                    is_manual_sa_rgb = true;
                    let style =
                        SaRgbLitStyle::from_manual_apply(*rgb, *brightness, *speed, effect.as_u8());
                    self.sa_rgb_coordinator.note_manual_sa_rgb_write(
                        session_id,
                        ManualSaRgbWrite::Applied { sa: *sa, style },
                        sync_enabled,
                    );
                }
                V070BridgeOutcome::SaRgbReset { sa } => {
                    is_manual_sa_rgb = true;
                    self.sa_rgb_coordinator.note_manual_sa_rgb_write(
                        session_id,
                        ManualSaRgbWrite::Reset { sa: *sa },
                        sync_enabled,
                    );
                }
                V070BridgeOutcome::ProfileLayer { layer_index, .. } => {
                    self.v070_hardware.device_layer_override = Some(*layer_index);
                }
                V070BridgeOutcome::JoystickHardwareModeUpdated {
                    mode, active_layer, ..
                } => {
                    if let Some(layer) = active_layer {
                        self.v070_hardware.expected_layer_echo =
                            Some((*layer, self.update_now + std::time::Duration::from_secs(2)));
                    }
                    self.v070_hardware.planned_mode_cache = None;
                    let plan_hw_mode = match mode.as_str() {
                        "mouse" => Some("MOUSE".to_string()),
                        "scroll" => Some("SCROLL".to_string()),
                        _ => None,
                    };
                    if let Some(running) = self.six_layer_running.as_mut() {
                        running.installation.plan.codex_joystick_mode = plan_hw_mode.clone();
                        for host in &mut running.installation.plan.hosts {
                            host.joystick_mode = plan_hw_mode.clone();
                        }
                    }
                    if let Some(inst) = self.six_layer_state.installation.as_mut() {
                        inst.plan.codex_joystick_mode = plan_hw_mode.clone();
                        for host in &mut inst.plan.hosts {
                            host.joystick_mode = plan_hw_mode.clone();
                        }
                        if !self.config.isolated {
                            let state_path =
                                self.config.document_dir.join("six-layer-runtime.json");
                            if state_path.is_file() {
                                let _ = crate::six_layer_runtime::save(
                                    &state_path,
                                    &self.six_layer_state,
                                );
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let is_profile_layer = matches!(result, Ok(V070BridgeOutcome::ProfileLayer { .. }));
        let is_snapshot = matches!(result, Ok(V070BridgeOutcome::Snapshot(_)));
        let succeeded = result.is_ok();
        self.v070_hardware.apply_outcome(seq, result);
        if is_profile_layer {
            if let Some(session) = self.live_v070_session() {
                if let Some(cached_mode) = cached_active_mode(
                    &session,
                    self.v070_hardware.projection.active_profile,
                    self.v070_hardware.projection.active_layer,
                ) {
                    self.v070_hardware.projection.active_joystick_mode = Some(cached_mode);
                }
            }
        }
        if succeeded {
            if !self.v070_hardware.projection.busy {
                let pending = self.v070_hardware.pending_auto_layer_sync.take();
                if pending.is_some() {
                    let _ = self.maybe_sync_v070_active_profile_layer_inner(true);
                } else if seq == 0 || is_snapshot {
                    let _ = self.maybe_sync_v070_active_profile_layer();
                }
            }
            if !is_manual_sa_rgb {
                self.sync_v070_session_sa_rgb();
            }
        } else {
            self.v070_hardware.pending_auto_layer_sync = None;
            self.v070_hardware.expected_layer_echo = None;
        }
        self.commit_runtime_update();
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod sa_rgb_tests;
