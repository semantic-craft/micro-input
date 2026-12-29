mod firmware;
pub mod firmware_flash;
mod input;
pub use input::*;
use mi_model::{DeviceConfig, Source};
use mi_proto::{
    CapabilityTier, Framer, HostNotification, Incoming, JsonCodec, Method, ProtoError, RpcMethod,
    RpcRequest,
};
use mi_transport::{
    budget::{BudgetAcquireError, DeviceWriteBudget, WriteBudgetPolicy, WritePriority},
    HidLink, TransportError,
};
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::sync::{broadcast, oneshot, Mutex as AsyncMutex, Notify};
static SESSION_ID: AtomicU64 = AtomicU64::new(1);

pub use mi_proto::RpcTrafficClass;

pub fn classify_rpc_call(method: &str, is_write: bool) -> RpcTrafficClass {
    RpcMethod::lookup(method).map_or(RpcTrafficClass::ControlWrite, |m| m.traffic(is_write))
}

pub fn classify_rpc_method(method: &str) -> RpcTrafficClass {
    classify_rpc_call(method, true)
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum SessionError {
    #[error(transparent)]
    Protocol(#[from] ProtoError),
    #[error(transparent)]
    Transport(#[from] TransportError),
    #[error("设备已断开；会话已失效")]
    Disconnected,
    #[error("request id space exhausted; reconnect")]
    RequestIdExhausted,
    #[error("请求超时（本地策略，设备默认值待确认）")]
    Timeout,
    #[error("配置读取失败：{0}")]
    Config(String),
    #[error("设备写入限流（{method}，请约 {} ms 后重试）", retry_after.as_millis())]
    DeviceRateLimited {
        method: &'static str,
        retry_after: Duration,
    },
}
#[derive(Clone)]
pub struct SessionConfig {
    pub timeout: Duration,
    pub interval: Duration,
}
impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            interval: Duration::from_millis(50),
        }
    }
}
mod files;
pub use files::*;
pub trait DeviceSchema: Send + Sync {
    fn identity_request(&self) -> Result<(Method, Value), ProtoError>;
    fn list_request(&self) -> Result<(Method, Value), ProtoError>;
    fn files(&self, response: &Value) -> Result<Vec<FileMeta>, ProtoError>;
    fn read_request(
        &self,
        file: ConfigFile,
        offset: u64,
        len: u32,
    ) -> Result<(Method, Value), ProtoError>;
    fn chunk(&self, response: &Value) -> Result<ReadChunk, ProtoError>;
    fn parse(&self, keymap: &[u8], smart: Option<&[u8]>) -> Result<DeviceConfig, SessionError>;
}
pub struct UnverifiedSchema;
impl DeviceSchema for UnverifiedSchema {
    fn identity_request(&self) -> Result<(Method, Value), ProtoError> {
        Err(ProtoError::Unverified("UNKNOWN-03 identity schema"))
    }
    fn list_request(&self) -> Result<(Method, Value), ProtoError> {
        Err(ProtoError::Unverified("UNKNOWN-04 fs schema"))
    }
    fn files(&self, _: &Value) -> Result<Vec<FileMeta>, ProtoError> {
        Err(ProtoError::Unverified("UNKNOWN-04 fs schema"))
    }
    fn read_request(&self, _: ConfigFile, _: u64, _: u32) -> Result<(Method, Value), ProtoError> {
        Err(ProtoError::Unverified("UNKNOWN-04 fs schema"))
    }
    fn chunk(&self, _: &Value) -> Result<ReadChunk, ProtoError> {
        Err(ProtoError::Unverified("UNKNOWN-04 fs schema"))
    }
    fn parse(&self, _: &[u8], _: Option<&[u8]>) -> Result<DeviceConfig, SessionError> {
        Err(ProtoError::Unverified("UNKNOWN-06 device config schema").into())
    }
}
#[derive(Debug, Clone)]
pub struct IdentityInfo {
    pub session_id: u64,
    pub version: Option<String>,
    pub profile_index: Option<u32>,
    pub layer_index: Option<u32>,
    pub battery: Option<u8>,
    pub is_charging: Option<bool>,
    pub source_method: String,
    pub raw: Value,
}
fn identity_result(v: &Value) -> Result<&Value, SessionError> {
    if let Some(error) = v.get("error") {
        return Err(
            ProtoError::Invalid(format!("identity RPC error code {}", error["code"])).into(),
        );
    }
    v.get("result")
        .filter(|v| v.is_object())
        .ok_or_else(|| ProtoError::Invalid("identity result must be an object".into()).into())
}
fn firmware(v: &Value) -> Option<String> {
    v.get("version")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}
struct Pending {
    id: u16,
    method: &'static str,
    sender: oneshot::Sender<Result<Value, SessionError>>,
}
struct PendingLease {
    id: u16,
    pending: Arc<Mutex<Option<Pending>>>,
}
impl Drop for PendingLease {
    fn drop(&mut self) {
        let mut p = self.pending.lock().unwrap();
        if p.as_ref().is_some_and(|p| p.id == self.id) {
            p.take();
        }
    }
}
/// Runs the cancellation action unless a write reaches its completion boundary.
struct IncompleteWrite<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> IncompleteWrite<F> {
    fn new(on_abort: F) -> Self {
        Self(Some(on_abort))
    }

    fn complete(&mut self) {
        self.0 = None;
    }
}

impl<F: FnOnce()> Drop for IncompleteWrite<F> {
    fn drop(&mut self) {
        if let Some(on_abort) = self.0.take() {
            on_abort();
        }
    }
}
struct Queue {
    framer: Arc<Mutex<Box<dyn Framer>>>,
    next_id: u16,
    last: Option<tokio::time::Instant>,
}
#[derive(Clone)]
pub struct Snapshot {
    pub config: DeviceConfig,
    pub stale: bool,
    pub files: DeviceFiles,
}
#[derive(Clone, Debug)]
pub struct ReceivedNotification {
    pub ingress_sequence: u64,
    pub notification: HostNotification,
}
pub struct DeviceSession {
    pub id: u64,
    pub connection_nonce: String,
    link: Arc<dyn HidLink>,
    queue: AsyncMutex<Queue>,
    invalid: Arc<AtomicBool>,
    changed: Arc<Notify>,
    pending: Arc<Mutex<Option<Pending>>>,
    terminal: Arc<Mutex<Option<SessionError>>>,
    reader: Mutex<Option<tokio::task::JoinHandle<()>>>,
    config: SessionConfig,
    read_gate: AsyncMutex<()>,
    firmware: Mutex<Option<String>>,
    battery_status: Mutex<(Option<u8>, Option<bool>)>,
    profile_layer: Arc<Mutex<Option<(u8, u8)>>>,
    device_name_max_length: Mutex<Option<usize>>,
    schema: Arc<dyn DeviceSchema>,
    snapshot: Arc<Mutex<Option<Snapshot>>>,
    notifications: broadcast::Sender<ReceivedNotification>,
    ingress_sequence: Arc<AtomicU64>,
    keymap_cache: Mutex<Option<v070_hardware::SessionKeymapCache>>,
    keymap_joystick_parses: AtomicU64,
    sent_requests: AtomicU64,
    firmware_bootloader_requested: AtomicBool,
    write_budget: Arc<DeviceWriteBudget>,
}
impl DeviceSession {
    pub fn new(
        link: Arc<dyn HidLink>,
        framer: Box<dyn Framer>,
        schema: Arc<dyn DeviceSchema>,
        config: SessionConfig,
    ) -> Arc<Self> {
        let policy = if config.interval.is_zero() {
            WriteBudgetPolicy::unbounded()
        } else {
            WriteBudgetPolicy::usb()
        };
        Self::new_with_budget(
            link,
            framer,
            schema,
            config,
            Arc::new(DeviceWriteBudget::new(policy)),
        )
    }

    pub fn new_with_budget(
        link: Arc<dyn HidLink>,
        framer: Box<dyn Framer>,
        schema: Arc<dyn DeviceSchema>,
        config: SessionConfig,
        write_budget: Arc<DeviceWriteBudget>,
    ) -> Arc<Self> {
        let (notifications, _) = broadcast::channel(256);
        let ingress_sequence = Arc::new(AtomicU64::new(0));
        let framer = Arc::new(Mutex::new(framer));
        let invalid = Arc::new(AtomicBool::new(false));
        let changed = Arc::new(Notify::new());
        let pending = Arc::new(Mutex::new(None::<Pending>));
        let terminal = Arc::new(Mutex::new(None));
        let snapshot = Arc::new(Mutex::new(None::<Snapshot>));
        let profile_layer = Arc::new(Mutex::new(None::<(u8, u8)>));
        let reader = {
            let terminal = terminal.clone();
            let ingress_sequence = ingress_sequence.clone();
            let (link, framer, invalid, changed, pending, notifications, snapshot, profile_layer) = (
                link.clone(),
                framer.clone(),
                invalid.clone(),
                changed.clone(),
                pending.clone(),
                notifications.clone(),
                snapshot.clone(),
                profile_layer.clone(),
            );
            tokio::spawn(async move {
                let outcome: Result<(), SessionError> = async {
                    loop {
                        if invalid.load(Ordering::SeqCst) {
                            break;
                        }
                        let report = link.read().await?;
                        if invalid.load(Ordering::SeqCst) {
                            break;
                        }
                        let lines = framer.lock().unwrap().feed(&report)?;
                        for line in lines {
                            let unmatched = {
                                let held = pending.lock().unwrap();
                                mi_proto::is_unmatched_response(
                                    &line,
                                    held.as_ref().map(|p| (p.id, p.method)),
                                )?
                            };
                            if unmatched {
                                continue;
                            }
                            match JsonCodec.decode(&line)? {
                                Incoming::Response(r) => {
                                    let mut held = pending.lock().unwrap();
                                    if held.as_ref().is_some_and(|p| {
                                        p.id == r.id
                                            && r.raw
                                                .get("method")
                                                .or_else(|| r.raw.get("m"))
                                                .and_then(Value::as_str)
                                                .is_none_or(|m| m == p.method)
                                    }) {
                                        if let Some(p) = held.take() {
                                            let _ = p.sender.send(Ok(r.raw));
                                        }
                                    }
                                }
                                Incoming::Notification(n) => {
                                    let sequence =
                                        ingress_sequence.fetch_add(1, Ordering::SeqCst) + 1;
                                    let host_notif = HostNotification::from(n);
                                    if let HostNotification::ProfileLayer(ref raw) = host_notif {
                                        if let Some((p, l)) =
                                            mi_proto::v070_capabilities::parse_profile_layer_notification(raw)
                                        {
                                            *profile_layer.lock().unwrap() = Some((p, l));
                                        }
                                    }
                                    let _ = notifications.send(ReceivedNotification {
                                        ingress_sequence: sequence,
                                        notification: host_notif,
                                    });
                                }
                            }
                        }
                    }
                    Ok(())
                }
                .await;
                if !invalid.load(Ordering::SeqCst) {
                    let mut terminal = terminal.lock().unwrap();
                    if terminal.is_none() {
                        *terminal = outcome.as_ref().err().cloned();
                    }
                }
                invalid.store(true, Ordering::SeqCst);
                if let Some(p) = pending.lock().unwrap().take() {
                    let _ = p
                        .sender
                        .send(Err(outcome.err().unwrap_or(SessionError::Disconnected)));
                }
                framer.lock().unwrap().clear();
                if let Some(s) = snapshot.lock().unwrap().as_mut() {
                    s.stale = true;
                }
                link.close();
                changed.notify_waiters();
            })
        };
        Arc::new(Self {
            id: SESSION_ID.fetch_add(1, Ordering::SeqCst),
            connection_nonce: mi_model::document::new_id(),
            link,
            queue: AsyncMutex::new(Queue {
                framer,
                next_id: 0,
                last: None,
            }),
            invalid,
            changed,
            pending,
            terminal,
            reader: Mutex::new(Some(reader)),
            config,
            read_gate: AsyncMutex::new(()),
            firmware: Mutex::new(None),
            battery_status: Mutex::new((None, None)),
            profile_layer,
            device_name_max_length: Mutex::new(None),
            schema,
            snapshot,
            notifications,
            ingress_sequence,
            keymap_cache: Mutex::new(None),
            keymap_joystick_parses: AtomicU64::new(0),
            sent_requests: AtomicU64::new(0),
            firmware_bootloader_requested: AtomicBool::new(false),
            write_budget,
        })
    }

    fn uses_backend(&self, expected: mi_transport::LinkBackend) -> bool {
        self.link.backend() == expected
    }

    // Keep the request sequence exclusive through readback, including slow writes.
    async fn begin_exchange(&self) -> tokio::sync::MutexGuard<'_, Queue> {
        self.queue.lock().await
    }

    pub fn next_write_at(&self, now: Instant, priority: WritePriority) -> Option<Instant> {
        self.write_budget.next_ready_at(now, priority)
    }

    pub fn write_budget(&self) -> &Arc<DeviceWriteBudget> {
        &self.write_budget
    }

    fn require_native_mutation_link(&self) -> Result<(), SessionError> {
        let synthetic = {
            #[cfg(feature = "synthetic-backend")]
            {
                self.link.backend() == mi_transport::LinkBackend::SyntheticNumbered
            }
            #[cfg(not(feature = "synthetic-backend"))]
            {
                false
            }
        };
        let native_exclusive = self.link.backend()
            == mi_transport::LinkBackend::MacHidapi267Numbered
            && self.link.is_exclusive_vendor();
        if !synthetic && !native_exclusive {
            return Err(ProtoError::Unverified(
                "native mutations require exclusive 64-byte vendor link",
            )
            .into());
        }
        Ok(())
    }

    // Budget admission and sleep_until must agree on the same Tokio clock.
    fn budget_now() -> Instant {
        tokio::time::Instant::now().into_std()
    }

    pub(crate) async fn acquire_write_budget(
        &self,
        method: &'static str,
        priority: WritePriority,
    ) -> Result<(), SessionError> {
        let deadline = Self::budget_now() + self.config.timeout;
        loop {
            if self.is_disconnected() {
                return Err(self.disconnection_error());
            }
            let now = Self::budget_now();
            match self.write_budget.try_acquire(now, priority) {
                Ok(_) => return Ok(()),
                Err(BudgetAcquireError::SpacingWait { ready_at }) => {
                    if ready_at > deadline {
                        return Err(SessionError::DeviceRateLimited {
                            method,
                            retry_after: ready_at.saturating_duration_since(now),
                        });
                    }
                    let changed = self.changed.notified();
                    tokio::pin!(changed);
                    changed.as_mut().enable();
                    if self.is_disconnected() {
                        return Err(self.disconnection_error());
                    }
                    tokio::select! {
                        biased;
                        _ = changed => return Err(self.disconnection_error()),
                        _ = tokio::time::sleep_until(tokio::time::Instant::from_std(ready_at)) => {}
                    }
                }
                Err(BudgetAcquireError::WindowExhausted { retry_at }) => {
                    return Err(SessionError::DeviceRateLimited {
                        method,
                        retry_after: retry_at.saturating_duration_since(now),
                    });
                }
            }
        }
    }

    pub(crate) async fn wait_for_write_capacity(
        &self,
        method: &'static str,
        priority: WritePriority,
    ) -> Result<(), SessionError> {
        let deadline = Self::budget_now() + self.config.timeout;
        loop {
            if self.is_disconnected() {
                return Err(self.disconnection_error());
            }
            let now = Self::budget_now();
            match self.write_budget.check_batch_capacity(now, 1, priority) {
                Ok(()) => return Ok(()),
                Err(BudgetAcquireError::SpacingWait { ready_at }) => {
                    if ready_at > deadline {
                        return Err(SessionError::DeviceRateLimited {
                            method,
                            retry_after: ready_at.saturating_duration_since(now),
                        });
                    }
                    let changed = self.changed.notified();
                    tokio::pin!(changed);
                    changed.as_mut().enable();
                    if self.is_disconnected() {
                        return Err(self.disconnection_error());
                    }
                    tokio::select! {
                        biased;
                        _ = changed => return Err(self.disconnection_error()),
                        _ = tokio::time::sleep_until(tokio::time::Instant::from_std(ready_at)) => {}
                    }
                }
                Err(BudgetAcquireError::WindowExhausted { retry_at }) => {
                    return Err(SessionError::DeviceRateLimited {
                        method,
                        retry_after: retry_at.saturating_duration_since(now),
                    });
                }
            }
        }
    }

    pub(crate) fn charge_logical_config_write(
        &self,
        method: &'static str,
    ) -> Result<(), SessionError> {
        let now = Self::budget_now();
        self.write_budget
            .try_acquire(now, WritePriority::Normal)
            .map(|_| ())
            .map_err(|err| SessionError::DeviceRateLimited {
                method,
                retry_after: err.retry_at().saturating_duration_since(now),
            })
    }

    pub fn request_count(&self) -> u64 {
        self.queue
            .try_lock()
            .map(|q| u64::from(q.next_id))
            .unwrap_or_else(|_| self.sent_requests.load(Ordering::Acquire))
    }
    pub async fn shutdown(&self) {
        self.disconnect();
        let reader = self.reader.lock().unwrap().take();
        if let Some(reader) = reader {
            let _ = reader.await;
        }
    }

    pub async fn wait_disconnected(&self) {
        let changed = self.changed.notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        if !self.invalid.load(Ordering::SeqCst) {
            changed.await;
        }
    }

    pub fn terminal_failure(&self) -> Option<SessionError> {
        self.terminal.lock().unwrap().clone()
    }
    fn disconnection_error(&self) -> SessionError {
        self.terminal_failure()
            .unwrap_or(SessionError::Disconnected)
    }
    pub fn is_disconnected(&self) -> bool {
        self.invalid.load(Ordering::SeqCst)
    }
    pub fn observed_firmware_version(&self) -> Option<String> {
        let version = self.firmware.lock().unwrap().clone();
        if self.is_disconnected() {
            None
        } else {
            version
        }
    }
    pub fn has_exclusive_vendor_link(&self) -> bool {
        !self.is_disconnected() && self.link.is_exclusive_vendor()
    }
    pub fn backend_name(&self) -> &'static str {
        match self.link.backend() {
            mi_transport::LinkBackend::MacHidapi267Numbered => "hidapi-2.6.7/macOS/numbered-0x06",
            #[cfg(feature = "synthetic-backend")]
            mi_transport::LinkBackend::SyntheticNumbered => "synthetic/numbered-0x06",
            _ => "unverified",
        }
    }
    pub fn input_watermark(&self) -> u64 {
        self.ingress_sequence.load(Ordering::SeqCst)
    }
    pub fn notifications(&self) -> broadcast::Receiver<ReceivedNotification> {
        self.notifications.subscribe()
    }
    pub fn snapshot(&self) -> Option<Snapshot> {
        self.snapshot.lock().unwrap().clone()
    }
    pub fn disconnect(&self) {
        self.invalid.store(true, Ordering::SeqCst);
        if let Some(pending) = self.pending.lock().unwrap().take() {
            let _ = pending.sender.send(Err(self.disconnection_error()));
        }
        self.link.close();
        if let Some(s) = self.snapshot.lock().unwrap().as_mut() {
            s.stale = true;
        }
        self.changed.notify_waiters();
        if let Ok(q) = self.queue.try_lock() {
            q.framer.lock().unwrap().clear();
        }
    }
    async fn exchange(
        &self,
        q: &mut Queue,
        method: Method,
        params: Value,
    ) -> Result<Value, SessionError> {
        let request = RpcRequest::new(method, params, q.next_id.min(998))?;
        mi_proto::validate_read_only(&request)?;
        self.exchange_encoded(q, method.name(), JsonCodec.encode(&request)?)
            .await
    }
    async fn exchange_encoded(
        &self,
        q: &mut Queue,
        method: &'static str,
        encoded: Vec<u8>,
    ) -> Result<Value, SessionError> {
        self.exchange_authorized(q, method, encoded, None).await
    }
    async fn exchange_keymap_with_tx(
        &self,
        q: &mut Queue,
        candidate: &[u8],
        offset: usize,
        tx: Option<u32>,
    ) -> Result<Value, SessionError> {
        let encoded = mi_proto::mutation::keymap_chunk_with_tx(candidate, offset, tx, q.next_id)?;
        self.invalidate_keymap();
        self.exchange_authorized(q, "fs.writebin", encoded, Some("fs.writebin"))
            .await
    }
    async fn exchange_tx_begin(&self, q: &mut Queue) -> Result<u32, SessionError> {
        let expected_id = q.next_id;
        let encoded = mi_proto::mutation::tx_begin_candidate(expected_id)?;
        let reply = self
            .exchange_authorized(q, "fs.txbegin", encoded, Some("fs.txbegin"))
            .await?;
        Ok(mi_proto::mutation::extract_tx_id(&reply, expected_id)?)
    }
    async fn exchange_tx_commit(&self, q: &mut Queue, tx: u32) -> Result<Value, SessionError> {
        let expected_id = q.next_id;
        let encoded = mi_proto::mutation::tx_commit_candidate(tx, expected_id)?;
        let reply = self
            .exchange_authorized(q, "fs.txcommit", encoded, Some("fs.txcommit"))
            .await?;
        mi_proto::mutation::validate_mutation_response_candidate(&reply, expected_id)?;
        Ok(reply)
    }
    async fn exchange_lighting(
        &self,
        q: &mut Queue,
        lights: &mi_proto::lighting_candidate::LightingPreviewCandidate,
    ) -> Result<Value, SessionError> {
        let encoded =
            mi_proto::lighting_candidate::encode_lighting_preview_candidate(lights, q.next_id)?;
        let id = q.next_id;
        let result = self
            .exchange_authorized(q, "lights.preview", encoded, Some("lights.preview"))
            .await?;
        mi_proto::mutation::validate_mutation_response_candidate(&result, id)?;
        Ok(result)
    }
    pub async fn send_lights_preview(
        &self,
        lights: &mi_proto::lighting_candidate::LightingPreviewCandidate,
    ) -> Result<Value, SessionError> {
        self.require_native_mutation_link()?;
        mi_proto::lighting_candidate::encode_lighting_preview_candidate(lights, 0)?;
        if classify_rpc_method("lights.preview") == RpcTrafficClass::ControlWrite {
            self.acquire_write_budget("lights.preview", WritePriority::Normal)
                .await?;
        }
        let mut q = self.queue.lock().await;
        self.exchange_lighting(&mut q, lights).await
    }
    pub async fn send_oai_thstatus(
        &self,
        entries: &[mi_proto::lighting_candidate::OaiKeyStatusEntry],
    ) -> Result<Value, SessionError> {
        self.require_native_mutation_link()?;
        mi_proto::lighting_candidate::encode_oai_thstatus_candidate(entries, 0)?;
        if classify_rpc_method("v.oai.thstatus") == RpcTrafficClass::ControlWrite {
            self.acquire_write_budget("v.oai.thstatus", WritePriority::Normal)
                .await?;
        }
        let mut q = self.queue.lock().await;
        let id = q.next_id;
        let encoded = mi_proto::lighting_candidate::encode_oai_thstatus_candidate(entries, id)?;
        let result = self
            .exchange_authorized(&mut q, "v.oai.thstatus", encoded, Some("v.oai.thstatus"))
            .await?;
        mi_proto::mutation::validate_mutation_response_candidate(&result, id)?;
        Ok(result)
    }
    pub async fn send_oai_rgbcfg(
        &self,
        lights: &mi_proto::lighting_candidate::LightingPreviewCandidate,
    ) -> Result<Value, SessionError> {
        self.require_native_mutation_link()?;
        mi_proto::lighting_candidate::encode_oai_rgbcfg_candidate(lights, 0)?;
        if classify_rpc_method("v.oai.rgbcfg") == RpcTrafficClass::ControlWrite {
            self.acquire_write_budget("v.oai.rgbcfg", WritePriority::Normal)
                .await?;
        }
        let mut q = self.queue.lock().await;
        let id = q.next_id;
        let encoded = mi_proto::lighting_candidate::encode_oai_rgbcfg_candidate(lights, id)?;
        let result = self
            .exchange_authorized(&mut q, "v.oai.rgbcfg", encoded, Some("v.oai.rgbcfg"))
            .await?;
        mi_proto::mutation::validate_mutation_response_candidate(&result, id)?;
        Ok(result)
    }
    async fn exchange_authorized(
        &self,
        q: &mut Queue,
        method: &'static str,
        mut encoded: Vec<u8>,
        mutation: Option<&'static str>,
    ) -> Result<Value, SessionError> {
        if self.invalid.load(Ordering::SeqCst) {
            q.framer.lock().unwrap().clear();
            return Err(self.disconnection_error());
        }
        if q.next_id >= 999 {
            let error = SessionError::RequestIdExhausted;
            *self.terminal.lock().unwrap() = Some(error.clone());
            self.disconnect();
            return Err(error);
        }
        let synthetic = {
            #[cfg(feature = "synthetic-backend")]
            {
                self.link.backend() == mi_transport::LinkBackend::SyntheticNumbered
            }
            #[cfg(not(feature = "synthetic-backend"))]
            {
                false
            }
        };
        let descriptor = RpcMethod::lookup(method);
        let tier = descriptor.map(|m| m.tier);
        let v070_capability = tier == Some(CapabilityTier::V070Capability);
        let native_mutation =
            tier == Some(CapabilityTier::NativeMutation) && mutation == Some(method);
        if v070_capability {
            if mutation != Some(method) {
                return Err(ProtoError::Unverified("expected typed 0.7.0 command").into());
            }
            self.require_v070_capable()?;
        } else if native_mutation {
            self.require_native_mutation_link()?;
            if method == "sys.bootloader" {
                self.validate_firmware_bootloader_request(q.next_id, &encoded)?;
            }
        } else if !synthetic {
            let readonly = descriptor
                .and_then(|m| m.read_method)
                .ok_or(ProtoError::Unverified("native mutations remain disabled"))?;
            let request: Value = serde_json::from_slice(&encoded)
                .map_err(|_| ProtoError::Invalid("invalid encoded request".into()))?;
            if request
                != serde_json::json!({"id":q.next_id,"method":method,"params":request["params"]})
            {
                return Err(ProtoError::Invalid(
                    "encoded request does not match queue ownership".into(),
                )
                .into());
            }
            let request = RpcRequest::new(readonly, request["params"].clone(), q.next_id)?;
            mi_proto::validate_read_only(&request)?;
            encoded = JsonCodec.encode(&request)?;
        }
        let id = q.next_id;
        q.next_id += 1;
        self.sent_requests
            .store(u64::from(q.next_id), Ordering::Release);
        let reports = q.framer.lock().unwrap().encode(&encoded)?;
        if let Some(last) = q.last {
            tokio::time::sleep_until(last + self.config.interval).await;
        }
        if self.invalid.load(Ordering::SeqCst) {
            return Err(self.disconnection_error());
        }
        let (sender, receiver) = oneshot::channel();
        *self.pending.lock().unwrap() = Some(Pending { id, method, sender });
        let _lease = PendingLease {
            pending: self.pending.clone(),
            id,
        };
        let deadline = tokio::time::Instant::now() + self.config.timeout;
        let mut sending = IncompleteWrite::new(|| self.disconnect());
        let result = tokio::time::timeout_at(deadline, async {
            self.link.write_batch(&reports).await?;
            Ok::<_, TransportError>(())
        })
        .await;
        match result {
            Ok(Ok(())) => sending.complete(),
            error => {
                let error = match error {
                    Ok(Err(error)) => SessionError::Transport(error),
                    Err(_) => SessionError::Timeout,
                    Ok(Ok(())) => unreachable!(),
                };
                *self.terminal.lock().unwrap() = Some(error.clone());
                return Err(error);
            }
        }
        q.last = Some(tokio::time::Instant::now());
        let reply = tokio::time::timeout_at(deadline, receiver)
            .await
            .map_err(|_| SessionError::Timeout)?
            .map_err(|_| self.disconnection_error())??;
        if v070_capability {
            if let Some(m) = reply.get("method").or_else(|| reply.get("m")) {
                if m.as_str() != Some(method) {
                    return Err(ProtoError::Invalid(format!(
                        "unexpected reply method {m} for {method}"
                    ))
                    .into());
                }
            }
            if let Some(error) = reply.get("error").filter(|v| !v.is_null()) {
                let detail = error
                    .get("message")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| error.to_string());
                return Err(ProtoError::Invalid(format!("{method} rpc error: {detail}")).into());
            }
        }
        Ok(reply)
    }

    async fn guarded<T>(
        &self,
        f: impl std::future::Future<Output = Result<T, SessionError>>,
    ) -> Result<T, SessionError> {
        let n = self.changed.notified();
        tokio::pin!(n);
        n.as_mut().enable();
        if self.invalid.load(Ordering::SeqCst) {
            return Err(self.disconnection_error());
        }
        tokio::select! {biased;_=n=>{self.queue.lock().await.framer.lock().unwrap().clear();Err(self.disconnection_error())},r=f=>{if matches!(r,Err(SessionError::Transport(TransportError::Disconnected))){self.disconnect();}r}}
    }
    pub async fn request(&self, method: Method, params: Value) -> Result<Value, SessionError> {
        self.guarded(async {
            let mut q = self.queue.lock().await;
            self.exchange(&mut q, method, params).await
        })
        .await
    }
    pub async fn read_identity_info(&self) -> Result<IdentityInfo, SessionError> {
        *self.firmware.lock().unwrap() = None;
        *self.battery_status.lock().unwrap() = (None, None);
        *self.profile_layer.lock().unwrap() = None;
        self.guarded(async {
            let mut q = self.queue.lock().await;
            let status = self
                .exchange(&mut q, Method::DeviceStatus, Value::Null)
                .await;
            if self.is_disconnected() {
                return Err(self.disconnection_error());
            }
            let status_value = status
                .as_ref()
                .ok()
                .and_then(|v| identity_result(v).ok())
                .cloned();
            let mut version = status_value.as_ref().and_then(firmware);
            let mut raw = serde_json::json!({"status":status_value});
            let mut source_method = "device.status";
            if version.is_none() {
                let reply = self
                    .exchange(&mut q, Method::SysVersion, Value::Null)
                    .await?;
                let result = identity_result(&reply)?;
                version = firmware(result);
                if version.is_none() {
                    return Err(
                        ProtoError::Invalid("sys.version has no valid version".into()).into(),
                    );
                }
                raw["version"] = result.clone();
                source_method = "sys.version";
            }
            let index = |key: &str| {
                status_value
                    .as_ref()
                    .and_then(|v| v.get(key))
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
            };
            let profile_index = index("profile_index");
            let layer_index = index("layer_index");
            let battery = status_value
                .as_ref()
                .and_then(|v| v.get("battery"))
                .and_then(Value::as_u64)
                .and_then(|n| u8::try_from(n).ok())
                .filter(|&b| b <= 100);
            let is_charging = status_value
                .as_ref()
                .and_then(|v| v.get("is_charging"))
                .and_then(Value::as_bool);
            *self.firmware.lock().unwrap() = version.clone();
            *self.battery_status.lock().unwrap() = (battery, is_charging);
            *self.profile_layer.lock().unwrap() = profile_index
                .and_then(|p| u8::try_from(p).ok())
                .zip(layer_index.and_then(|l| u8::try_from(l).ok()));
            Ok(IdentityInfo {
                session_id: self.id,
                version,
                profile_index,
                layer_index,
                battery,
                is_charging,
                source_method: source_method.into(),
                raw,
            })
        })
        .await
    }
    pub async fn read_identity(&self) -> Result<Value, SessionError> {
        let (m, p) = self.schema.identity_request()?;
        self.request(m, p).await
    }
    async fn read_file(
        &self,
        q: &mut Queue,
        meta: &FileMeta,
    ) -> Result<VerifiedFile, SessionError> {
        use sha1::{Digest, Sha1};
        let mut bytes = Vec::with_capacity(meta.size as usize);
        while (bytes.len() as u64) < meta.size {
            let offset = bytes.len() as u64;
            let len = (meta.size - offset).min(3072) as u32;
            let (m, p) = self.schema.read_request(meta.file, offset, len)?;
            let chunk = self.schema.chunk(&self.exchange(q, m, p).await?)?;
            if chunk.total_size != meta.size
                || chunk.data.is_empty()
                || chunk.data.len() > len as usize
                || offset
                    .checked_add(chunk.data.len() as u64)
                    .is_none_or(|end| end > meta.size)
            {
                return Err(SessionError::Config(
                    "分块大小无效或读取期间发生变化".into(),
                ));
            }
            bytes.extend_from_slice(&chunk.data);
        }
        let actual: [u8; 20] = Sha1::digest(&bytes).into();
        if actual != meta.checksum {
            return Err(SessionError::Config("原始文件 SHA-1 校验失败".into()));
        }
        Ok(VerifiedFile {
            meta: meta.clone(),
            bytes: bytes.into(),
        })
    }
    async fn read_files_locked(&self, q: &mut Queue) -> Result<DeviceFiles, SessionError> {
        let files = self.read_files_for_verification_locked(q).await?;
        self.cache_verified_keymap(&files.keymap);
        Ok(files)
    }

    // Writes must also compare the readback to the candidate before publishing it.
    async fn read_files_for_verification_locked(
        &self,
        q: &mut Queue,
    ) -> Result<DeviceFiles, SessionError> {
        let (m, p) = self.schema.list_request()?;
        let first = self.schema.files(&self.exchange(q, m, p).await?)?;
        let key = first
            .iter()
            .find(|m| m.file == ConfigFile::Keymap)
            .ok_or_else(|| SessionError::Config("缺少 keymap.json".into()))?;
        let smart = first.iter().find(|m| m.file == ConfigFile::SmartActions);
        let total = first.iter().try_fold(0u64, |sum, m| {
            if m.size > 4 * 1024 * 1024 {
                None
            } else {
                sum.checked_add(m.size)
            }
        });
        if total.is_none_or(|n| n > 8 * 1024 * 1024) {
            return Err(SessionError::Config("配置超过本地读取预算".into()));
        }
        let smart_actions = match smart {
            Some(m) => Some(self.read_file(q, m).await?),
            None => None,
        };
        let keymap = self.read_file(q, key).await?;
        let (m, p) = self.schema.list_request()?;
        let second = self.schema.files(&self.exchange(q, m, p).await?)?;
        if first != second {
            return Err(SessionError::Config(
                "前后文件元数据不同；本次快照未更新".into(),
            ));
        }
        Ok(DeviceFiles {
            keymap,
            smart_actions,
        })
    }
    pub async fn read_config_snapshot(&self) -> Result<DeviceConfig, SessionError> {
        let _lease = self
            .read_gate
            .try_lock()
            .map_err(|_| SessionError::Config("配置正在读取".into()))?;
        if let Some(old) = self.snapshot.lock().unwrap().as_mut() {
            old.stale = true;
        }
        let read_firmware = self.firmware.lock().unwrap().clone();
        let is_synthetic_backend = match self.link.backend() {
            #[cfg(feature = "synthetic-backend")]
            mi_transport::LinkBackend::SyntheticNumbered => true,
            _ => false,
        };
        let supported = read_firmware
            .as_deref()
            .is_some_and(mi_model::is_supported_native_firmware)
            || (is_synthetic_backend && read_firmware.as_deref() == Some("synthetic-0.6.3"));
        if !supported {
            return Err(ProtoError::Unverified(
                "UNKNOWN-04 configuration requires explicit supported identity read",
            )
            .into());
        }
        tokio::time::timeout(
            Duration::from_secs(60),
            self.guarded(async {
                let mut q = self.queue.lock().await;
                let DeviceFiles {
                    keymap,
                    smart_actions,
                } = self.read_files_locked(&mut q).await?;
                let mut parsed = self.schema.parse(
                    &keymap.bytes,
                    smart_actions.as_ref().map(|f| f.bytes.as_ref()),
                )?;
                parsed.source = if matches!(
                    self.link.backend(),
                    mi_transport::LinkBackend::MacHidapi267Numbered
                ) {
                    Source::DeviceSnapshot
                } else {
                    Source::Imported
                };
                parsed.firmware = read_firmware;
                parsed.device_files = Some(
                    std::iter::once(&keymap)
                        .chain(smart_actions.iter())
                        .map(|f| mi_model::FileVerification {
                            name: f.meta.file.name().into(),
                            size: f.meta.size,
                            sha1: f.meta.checksum_hex(),
                        })
                        .collect(),
                );
                let mut held = self.snapshot.lock().unwrap();
                if self.invalid.load(Ordering::SeqCst) {
                    return Err(self.disconnection_error());
                }
                *held = Some(Snapshot {
                    config: parsed.clone(),
                    stale: false,
                    files: DeviceFiles {
                        keymap,
                        smart_actions,
                    },
                });
                Ok(parsed)
            }),
        )
        .await
        .map_err(|_| SessionError::Timeout)?
    }
}
impl Drop for DeviceSession {
    fn drop(&mut self) {
        self.link.close();
    }
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod file_tests;

pub mod config_write;
pub use config_write::SixLayerSnapshotCheck;

pub mod lighting_preview;
pub mod v070_hardware;

// Shared by the session and workbench test devices. Keep HID reports on
// the link and expose complete JSON messages only to the mock responders.
#[doc(hidden)]
pub mod test_support {
    use mi_proto::{Framer, NativeFramer};
    use tokio::sync::mpsc::{error::SendError, UnboundedSender};

    pub fn send_frames(
        tx: &UnboundedSender<Vec<u8>>,
        payload: impl AsRef<[u8]>,
    ) -> Result<(), SendError<Vec<u8>>> {
        for report in NativeFramer::default().encode(payload.as_ref()).unwrap() {
            assert_eq!(report.len(), 64);
            tx.send(report)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) async fn recv_request(
        rx: &mut tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        let requests = NativeRequests::default();
        while let Some(report) = rx.recv().await {
            let mut lines = requests.feed(&report);
            if let Some(line) = lines.pop() {
                assert!(lines.is_empty(), "expected one request per batch");
                return Some(line);
            }
        }
        None
    }

    #[derive(Default)]
    pub struct NativeRequests(std::sync::Mutex<NativeFramer>);

    impl NativeRequests {
        pub fn feed(&self, report: &[u8]) -> Vec<Vec<u8>> {
            assert_eq!(report.len(), 64);
            self.0.lock().unwrap().feed(report).unwrap()
        }
    }
}
