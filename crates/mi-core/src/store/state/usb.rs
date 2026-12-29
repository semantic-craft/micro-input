use crate::lighting_arbiter::HardwareLightingSyncPayload;
use crate::store::*;

impl WorkbenchStore {
    pub fn start_mac_usb_discovery_watcher(&mut self) {
        self.discovery_enabled = true;
        if self.system_lifecycle != SystemLifecycle::Awake {
            return;
        }
        if self.config.isolated || self.mac_watcher_transport.is_some() {
            return;
        }
        let transport = Arc::new(if self.discovery_is_descriptor_only() {
            mi_transport::MacTransport::new()
        } else {
            mi_transport::MacTransport::exclusive_vendor()
        });
        let mut rx = mi_transport::HidTransport::subscribe(transport.as_ref());
        let tx = self.hardware_event_tx.clone();
        let epoch = self.lifecycle_epoch.load(Ordering::Acquire);
        self.tokio_runtime.spawn(async move {
            while rx.recv().await.is_ok() {
                if tx
                    .send(HardwareLoopEvent::DiscoveryChanged { epoch })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.mac_watcher_transport = Some(transport);
    }

    pub(in crate::store) fn exclusive_usb_transport(&mut self) -> Arc<mi_transport::MacTransport> {
        self.resume_requires_explicit_connect = false;
        if self
            .mac_watcher_transport
            .as_ref()
            .is_some_and(|transport| !transport.is_exclusive_vendor())
        {
            if let Some(transport) = self.mac_watcher_transport.take() {
                mi_transport::HidTransport::stop_discovery(transport.as_ref());
            }
        }
        self.start_mac_usb_discovery_watcher();
        self.mac_watcher_transport
            .get_or_insert_with(|| Arc::new(mi_transport::MacTransport::exclusive_vendor()))
            .clone()
    }
}
pub(in crate::store) async fn sync_hardware_lighting_to_session(
    session: &DeviceSession,
    payload: &HardwareLightingSyncPayload,
) -> (bool, bool, bool) {
    let HardwareLightingSyncPayload { preview, entries } = payload;
    let rgbcfg_ok = session.send_oai_rgbcfg(preview).await.is_ok();
    let preview_ok = session.send_lights_preview(preview).await.is_ok();
    let thstatus_ok = if entries.is_empty() {
        true
    } else {
        session.send_oai_thstatus(entries).await.is_ok()
    };
    (rgbcfg_ok, preview_ok, thstatus_ok)
}
