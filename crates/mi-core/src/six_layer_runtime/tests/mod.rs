use super::connection::connect;
use super::encoder_dispatch::{execute_clicks, execute_clicks_with_encoder_picker};
use super::lifecycle::{
    merge_previous_original_into_backup, prepare_apply_karabiner_patch, with_verification_session,
};
use super::vendor_bridge::{handle_vendor_slot_notification, record_v070_bridge_observation};
use super::*;
use crate::karabiner::{self, ConfigPatch};
use mi_model::board_layers::BoardLayerPlan;
use mi_model::direct_controls::CONTROL_BINDINGS;
use mi_model::host_router::BottomRowLayout;
use mi_transport::ActivationPayload;
use std::os::unix::net::UnixDatagram;

#[test]
fn verification_session_is_closed_on_success_and_failure() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    for outcome in [Ok(()), Err("readback mismatch".to_string())] {
        let session = {
            let _entered = runtime.enter();
            let (link, _) = mi_transport::MockLink::new();
            DeviceSession::new(
                link,
                Box::new(mi_proto::NativeFramer::default()),
                Arc::new(mi_session::ReadOnlySchema),
                mi_session::SessionConfig::default(),
            )
        };
        let expected = outcome.clone();
        let result = runtime.block_on(with_verification_session(&session, async { outcome }));
        assert_eq!(result, expected);
        assert!(session.is_disconnected());
    }
}

#[test]
fn executor_runs_after_verification_rpc_closes_and_stops_on_input_loss() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let (link, _) = mi_transport::MockLink::new();
    let session = {
        let _entered = runtime.enter();
        DeviceSession::new(
            link.clone(),
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig::default(),
        )
    };
    let mut running = RunningSixLayer::isolated(session.clone(), directory.path());
    running.readiness.configuration_observed = true;
    running.readiness.keyboard_grabbed = true;
    runtime
        .block_on(with_verification_session(&session, async { Ok(()) }))
        .unwrap();
    assert!(session.is_disconnected());
    running.receiver.arm().unwrap();
    running.set_execution_policy(
        true,
        true,
        mi_test_support::epoch() - Duration::from_secs(1),
    );
    running.foreground_changed(Some("com.google.antigravity"));
    let driver = mi_macos::RecordingOsDriver::default();
    running.start_executor(Arc::new(mi_macos::LiveHostActionExecutor::new(
        driver.clone(),
    )));
    send(&running.receiver, 40);
    send(&running.receiver, 7);
    let receipt = running
        .receipts
        .as_ref()
        .unwrap()
        .recv_timeout(Duration::from_secs(3))
        .unwrap();
    assert_eq!(receipt.outcome, "executed");
    assert_eq!(receipt.detail, "antigravity/copy-conversation-id");
    assert_eq!(
        receipt.profile_id,
        running.installation.plan.hosts[0].profile_id
    );
    assert_eq!(
        driver.events(),
        vec![
            mi_macos::executor::RecordedOsEvent::CheckAccessibilityTrusted,
            mi_macos::executor::RecordedOsEvent::CopyConversationId("antigravity".into()),
            mi_macos::executor::RecordedOsEvent::WriteClipboardPlainText(
                "recorded-conversation-id".into()
            ),
        ]
    );
    let clip = driver.current_clipboard();
    assert_eq!(
        clip.items[0].types_and_bytes[0].1,
        b"recorded-conversation-id"
    );
    assert!(link.writes.lock().unwrap().is_empty());
    assert!(running.receiver.failure().is_none());
    assert!(!check_input_connection(&running.receiver, false, || Err(
        "USB target changed".into()
    )));
    send(&running.receiver, 7);
    running.executor.take().unwrap().join().unwrap().unwrap();
    assert!(running.receipts.as_ref().unwrap().try_recv().is_err());
    assert_eq!(driver.events().len(), 3);
    running.shutdown(&runtime).unwrap();
}

#[test]
fn input_monitor_ticks_do_not_need_vendor_rpc_and_fail_closed_on_readiness_loss() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (link, _) = mi_transport::MockLink::new();
    let session = {
        let _entered = runtime.enter();
        DeviceSession::new(
            link.clone(),
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig::default(),
        )
    };
    runtime.block_on(session.shutdown());
    let receiver = UserCommandReceiver::bind().unwrap();
    receiver.arm().unwrap();
    for _ in 0..1000 {
        assert!(check_input_connection(&receiver, false, || Ok(())));
    }
    assert!(link.writes.lock().unwrap().is_empty());
    assert!(receiver.failure().is_none());
    assert!(!check_input_connection(&receiver, false, || Err(
        "USB target changed".into()
    )));
    assert_eq!(receiver.failure().as_deref(), Some("USB target changed"));
    assert!(receiver.next().is_err());
    let receiver = UserCommandReceiver::bind().unwrap();
    assert!(!check_input_connection(&receiver, true, || panic!(
        "sleep stops before recheck"
    )));
    assert!(receiver.failure().unwrap().contains("睡眠"));
}

fn send(receiver: &UserCommandReceiver, control: u8) {
    let payload =
        serde_json::to_vec(&ActivationPayload::new(receiver.generation(), control)).unwrap();
    UnixDatagram::unbound()
        .unwrap()
        .send_to(&payload, receiver.path())
        .unwrap();
}

fn test_plan() -> AppliedSixLayerPlan {
    let mut draft = mi_model::draft::Draft::default();
    mi_model::preset::install_agent_starter_profiles(&mut draft).unwrap();
    let id = |name: &str| {
        draft
            .document
            .editable
            .graph
            .profiles
            .iter()
            .find(|(_, profile)| profile.name == name)
            .unwrap()
            .0
            .clone()
    };
    let desired =
        BoardLayerPlan::recommended(id("Codex"), id("Antigravity"), id("DeepSeek Coder (DSH)"));
    AppliedSixLayerPlan::compile(&desired, &draft.document, BottomRowLayout::Split, true).unwrap()
}

mod migration;
mod routing;
mod vendor_routing;
struct MockVendorLink {
    inner: Arc<mi_transport::MockLink>,
    exclusive: bool,
}

impl mi_transport::HidLink for MockVendorLink {
    fn backend(&self) -> mi_transport::LinkBackend {
        mi_transport::LinkBackend::MacHidapi267Numbered
    }
    fn is_exclusive_vendor(&self) -> bool {
        self.exclusive
    }
    fn write<'life0, 'life1, 'async_trait>(
        &'life0 self,
        report: &'life1 [u8],
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<(), mi_transport::TransportError>>
                + Send
                + 'async_trait,
        >,
    >
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
        Self: 'async_trait,
    {
        self.inner.write(report)
    }
    fn read<'life0, 'async_trait>(
        &'life0 self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<u8>, mi_transport::TransportError>>
                + Send
                + 'async_trait,
        >,
    >
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        self.inner.read()
    }
    fn close(&self) {
        self.inner.close()
    }
}

use self::{test_b64_decode as b64_decode, test_b64_encode as b64_encode};

mod installation;
fn make_firmware_rpc_session(
    rt: &tokio::runtime::Runtime,
    firmware: &'static str,
) -> Arc<DeviceSession> {
    use mi_proto::Framer;
    let (link, mut writes) = mi_transport::MockLink::new();
    let inject = link.inject.clone();
    let session = {
        let _entered = rt.enter();
        DeviceSession::new(
            link,
            Box::new(mi_proto::NativeFramer::default()),
            Arc::new(mi_session::ReadOnlySchema),
            mi_session::SessionConfig {
                timeout: Duration::from_secs(2),
                interval: Duration::ZERO,
            },
        )
    };
    rt.spawn(async move {
        let mut in_framer = mi_proto::NativeFramer::default();
        let out_framer = mi_proto::NativeFramer::default();
        while let Some(report) = writes.recv().await {
            let Ok(messages) = in_framer.feed(&report) else {
                break;
            };
            for msg in messages {
                let Ok(req) = serde_json::from_slice::<serde_json::Value>(&msg) else {
                    continue;
                };
                let result_val = if req["method"].as_str() == Some("v.oai.thstatus") {
                    serde_json::Value::Null
                } else {
                    serde_json::json!({
                        "version": firmware,
                        "profile_index": 1,
                        "layer_index": 1
                    })
                };
                let reply = serde_json::json!({
                    "id": req["id"],
                    "result": result_val
                });
                let mut wire = reply.to_string();
                wire.push('\n');
                for frame in out_framer.encode(wire.as_bytes()).unwrap() {
                    let _ = inject.send(frame);
                }
            }
        }
    });
    session
}

mod encoder_gestures;
mod firmware;
#[cfg(test)]
pub(crate) fn test_b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b2 & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
pub(crate) fn test_b64_decode(raw: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let clean: Vec<u8> = raw.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::new();
    for chunk in clean.chunks(4) {
        let a = val(chunk[0]).unwrap();
        let b = val(chunk[1]).unwrap();
        out.push((a << 2) | (b >> 4));
        if chunk.get(2).copied() != Some(b'=') {
            if let Some(c) = chunk.get(2).copied().and_then(val) {
                out.push((b << 4) | (c >> 2));
                if chunk.get(3).copied() != Some(b'=') {
                    if let Some(d) = chunk.get(3).copied().and_then(val) {
                        out.push((c << 6) | d);
                    }
                }
            }
        }
    }
    out
}

#[cfg(unix)]
#[test]
fn runtime_state_load_and_backup_path_containment_enforce_private_fs_boundaries() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let temp = tempfile::tempdir().unwrap();
    let doc_dir = temp.path().join("doc");
    let external_dir = temp.path().join("external");
    fs::create_dir_all(&doc_dir).unwrap();
    fs::create_dir_all(&external_dir).unwrap();
    fs::set_permissions(&doc_dir, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(&external_dir, fs::Permissions::from_mode(0o700)).unwrap();

    let state_path = doc_dir.join("six-layer-runtime.json");
    assert_eq!(load(&state_path).unwrap().version, 1);

    let target = doc_dir.join("real.json");
    fs::write(&target, br#"{"version":1}"#).unwrap();
    symlink(&target, &state_path).unwrap();
    assert!(load(&state_path).is_err());
    fs::remove_file(&state_path).unwrap();

    let big = fs::File::create(&state_path).unwrap();
    big.set_len(2 * 1024 * 1024).unwrap();
    drop(big);
    assert!(load(&state_path).is_err());
    fs::remove_file(&state_path).unwrap();

    fs::set_permissions(&doc_dir, fs::Permissions::from_mode(0o777)).unwrap();
    fs::write(&state_path, br#"{"version":1}"#).unwrap();
    assert!(load(&state_path).is_err());
    fs::set_permissions(&doc_dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(load(&state_path).unwrap().version, 1);

    let valid_backup = doc_dir.join("six-layer-recovery/b1");
    fs::create_dir_all(&valid_backup).unwrap();
    fs::set_permissions(
        doc_dir.join("six-layer-recovery"),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    fs::set_permissions(&valid_backup, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(lifecycle::validate_backup_within_document_dir(&doc_dir, &valid_backup).is_ok());

    let ext_backup = external_dir.join("b2");
    fs::create_dir_all(&ext_backup).unwrap();
    fs::set_permissions(&ext_backup, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(lifecycle::validate_backup_within_document_dir(&doc_dir, &ext_backup).is_err());

    let traversal = doc_dir.join("../external/b2");
    assert!(lifecycle::validate_backup_within_document_dir(&doc_dir, &traversal).is_err());

    let sym_backup = doc_dir.join("six-layer-recovery/sym");
    symlink(&ext_backup, &sym_backup).unwrap();
    assert!(lifecycle::validate_backup_within_document_dir(&doc_dir, &sym_backup).is_err());
}

mod encoder_dispatch;
mod vendor_lease;
