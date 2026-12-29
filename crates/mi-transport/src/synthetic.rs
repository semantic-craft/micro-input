use super::*;
pub struct SyntheticDiscovery {
    files: Arc<Mutex<Option<SyntheticFiles>>>,
    state: Mutex<u8>,
    identity: std::sync::atomic::AtomicU8,
    configuration: Arc<std::sync::atomic::AtomicU8>,
    input_inject: Mutex<Option<tokio::sync::mpsc::UnboundedSender<Vec<u8>>>>,
    requests: Arc<Mutex<Vec<String>>>,
    events: broadcast::Sender<()>,
}
impl Default for SyntheticDiscovery {
    fn default() -> Self {
        let (events, _) = broadcast::channel(16);
        Self {
            state: Mutex::new(0),
            files: Arc::new(Mutex::new(None)),
            identity: std::sync::atomic::AtomicU8::new(0),
            configuration: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            input_inject: Mutex::new(None),
            requests: Arc::new(Mutex::new(vec![])),
            events,
        }
    }
}
impl HidTransport for SyntheticDiscovery {
    fn enumerate(&self) -> Result<Vec<HidCandidate>, TransportError> {
        let state = *self.state.lock().unwrap();
        match state {
            0 => Ok(vec![]),
            1 | 3 => Ok((0..if state == 3 { 1 } else { 2 })
                .map(|i| HidCandidate {
                    vid: 0x303a,
                    pid: if i == 0 { 0x8298 } else { 0x8297 },
                    usage_page: 1,
                    usage: 6,
                    usage_pairs: vec![
                        UsagePair { page: 1, usage: 6 },
                        UsagePair {
                            page: 0xff00,
                            usage: 1,
                        },
                    ],
                    transport_hint: TransportHint::Usb,
                    product: "合成 Creator Micro".into(),
                    path: if state == 3 {
                        "synthetic-reconnected-interface-0".into()
                    } else {
                        format!("synthetic-interface-{i}")
                    },
                    serial_number: None,
                    location_id: None,
                })
                .collect()),
            _ => Err(TransportError::Unavailable("合成枚举失败".into())),
        }
    }
    fn subscribe(&self) -> broadcast::Receiver<()> {
        self.events.subscribe()
    }
    fn open(&self, id: &str) -> Result<Arc<dyn HidLink>, TransportError> {
        let state = *self.state.lock().unwrap();
        if !((state == 1 && id == "synthetic-interface-0")
            || (state == 3 && id == "synthetic-reconnected-interface-0"))
        {
            return Err(TransportError::Unsupported);
        }
        let (link, mut incoming) = MockLink::new();
        let scenario = self.identity.load(Ordering::SeqCst);
        let configuration = self.configuration.clone();
        let files = self.files.clone();
        let requests = self.requests.clone();
        let inject = link.inject.clone();
        *self.input_inject.lock().unwrap() = Some(inject.clone());
        tokio::spawn(async move {
            let mut bytes = vec![];
            let mut lists = 0;
            while let Some(report) = incoming.recv().await {
                if report.len() != 64 || report[0] != 6 || report[1] != 2 || report[2] > 61 {
                    break;
                }
                bytes.extend_from_slice(&report[3..3 + report[2] as usize]);
                let Ok(request) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                    continue;
                };
                bytes.clear();
                let method = request["method"].as_str().unwrap_or("");
                requests.lock().unwrap().push(method.to_owned());
                let config = configuration.load(Ordering::SeqCst);
                let mutable_reply = if [
                    "fs.list",
                    "fs.readbin",
                    "fs.writebin",
                    "synthetic.lights.read",
                    "synthetic.lights.set",
                ]
                .contains(&method)
                {
                    files.lock().unwrap().as_mut().map(|f| f.respond(&request))
                } else {
                    None
                };
                let response = if let Some(reply) = mutable_reply {
                    let Some(reply) = reply else { continue };
                    reply
                } else if method == "fs.writebin" {
                    serde_json::json!({"id":request["id"],"error":{"code":403,"message":"synthetic writes not enabled"}})
                } else if method == "fs.list" || method == "fs.readbin" {
                    use base64::Engine;
                    let keymap: &[u8] = if config == 4 {
                        include_bytes!(
                            "../../mi-model/fixtures/device/synthetic-keymap-reconnected.json"
                        )
                    } else {
                        include_bytes!(
                            "../../mi-model/fixtures/device/synthetic-keymap-multichunk.json"
                        )
                    };
                    let smart = include_bytes!(
                        "../../mi-model/fixtures/device/synthetic-smart-actions-object.json"
                    );
                    let result = if method == "fs.list" {
                        lists += 1;
                        serde_json::json!([
                            {"name":"keymap.json","size":if config==2 && lists%2==0 {1} else {12466},"checksum":if config==4 {"8629249fa26f62ab5cbe37dbbacf8b6813e6560a"}else{"29982c129d7250b624d483d1bf2a29544271507e"}},
                            {"name":"smart_actions.json","size":738,"checksum":"e60e82aba8a5f71ba7726febac9310e4007ed2ab"}
                        ])
                    } else {
                        let file: &[u8] = if request["params"]["file"] == "keymap.json" {
                            keymap
                        } else {
                            smart
                        };
                        let offset = request["params"]["offset"].as_u64().unwrap_or(0) as usize;
                        let len = request["params"]["len"].as_u64().unwrap_or(0) as usize;
                        let chunk = file
                            .get(offset..offset.saturating_add(len))
                            .unwrap_or_default();
                        serde_json::json!({"total_size":file.len(),"data":if config==3 {"!invalid".into()} else {base64::engine::general_purpose::STANDARD.encode(chunk)}})
                    };
                    if config == 0 {
                        serde_json::json!({"id":request["id"],"error":{"code":503,"message":"synthetic configuration unavailable"}})
                    } else {
                        serde_json::json!({"id":request["id"],"result":result})
                    }
                } else if scenario == 3 {
                    serde_json::json!({"id":request["id"],"result":{"version":"synthetic-0.6.3","profile_index":0,"layer_index":0}})
                } else if scenario == 2 {
                    serde_json::json!({"id":request["id"],"error":{"code":500,"message":"synthetic identity failure"}})
                } else if method == "device.status" && scenario == 1 {
                    serde_json::json!({"id":request["id"],"result":{"profile_index":-1,"layer_index":1.5}})
                } else {
                    serde_json::json!({"id":request["id"],"result":{"version":"synthetic-0.6.3","profile_index":2,"layer_index":1}})
                };
                for part in response.to_string().as_bytes().chunks(61) {
                    let mut r = vec![0; 64];
                    r[0] = 6;
                    r[1] = 2;
                    r[2] = part.len() as u8;
                    r[3..3 + part.len()].copy_from_slice(part);
                    if inject.send(r).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Arc::new(SyntheticLink(link)))
    }
    fn emit_synthetic_input(&self, count: u16) -> Result<(), TransportError> {
        if count > 1024 {
            return Err(TransportError::Unsupported);
        }
        let inject = self.input_inject.lock().unwrap();
        let inject = inject.as_ref().ok_or(TransportError::Disconnected)?;
        let bytes = br#"{"m":"test.synthetic","p":"private payload must not cross FFI"}"#;
        for _ in 0..count {
            for part in bytes.chunks(61) {
                let mut report = vec![0; 64];
                report[0] = 6;
                report[1] = 2;
                report[2] = part.len() as u8;
                report[3..3 + part.len()].copy_from_slice(part);
                inject
                    .send(report)
                    .map_err(|_| TransportError::Disconnected)?;
            }
        }
        Ok(())
    }
    fn emit_synthetic_input_case(&self, input_case: u8) -> Result<(), TransportError> {
        let messages = match input_case {
            0 => vec![
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":0}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG13","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG13","act":0}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG11","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG10","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG10","act":0}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG11","act":0}}),
            ],
            1 => vec![
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":2}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG19","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"ENC_CW","act":2}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"AG00","act":true}}),
                serde_json::json!({"m":"test.synthetic","p":"private payload must not cross FFI"}),
            ],
            2 => vec![serde_json::json!({"m":"v.oai.rad","p":{"a":0.0,"d":0.0}})],
            3..=10 => vec![
                serde_json::json!({"m":"v.oai.rad","p":{"a":f64::from(input_case - 3) / 8.0,"d":0.9}}),
            ],
            11 => vec![serde_json::json!({"m":"v.oai.rad","p":{"a":0.125,"d":0.4}})],
            12 => vec![
                serde_json::json!({"m":"v.oai.hid","p":{"k":"ENC_CLK","act":1}}),
                serde_json::json!({"m":"v.oai.hid","p":{"k":"ENC_CLK","act":0}}),
            ],
            _ => return Err(TransportError::Unsupported),
        };
        let inject = self.input_inject.lock().unwrap();
        let inject = inject.as_ref().ok_or(TransportError::Disconnected)?;
        for message in messages {
            for part in message.to_string().as_bytes().chunks(61) {
                let mut report = vec![0; 64];
                report[0] = 6;
                report[1] = 2;
                report[2] = part.len() as u8;
                report[3..3 + part.len()].copy_from_slice(part);
                inject
                    .send(report)
                    .map_err(|_| TransportError::Disconnected)?;
            }
        }
        Ok(())
    }
    fn emit_synthetic_binding(
        &self,
        binding_id: &str,
        pressed: bool,
    ) -> Result<(), TransportError> {
        let valid_ag = binding_id.strip_prefix("AG").is_some_and(|digits| {
            digits.len() == 2
                && digits.bytes().all(|b| b.is_ascii_digit())
                && digits.parse::<u8>().is_ok_and(|n| n <= 18)
        });
        let valid_enc = matches!(binding_id, "ENC_CLK" | "ENC_CW" | "ENC_CC");
        if !valid_ag && !valid_enc {
            return Err(TransportError::Unsupported);
        }
        let message = serde_json::json!({"m":"v.oai.hid","p":{"k":binding_id,"act":if pressed { 1 } else { 0 }}});
        let inject = self.input_inject.lock().unwrap();
        let inject = inject.as_ref().ok_or(TransportError::Disconnected)?;
        for part in message.to_string().as_bytes().chunks(61) {
            let mut report = vec![0; 64];
            report[0] = 6;
            report[1] = 2;
            report[2] = part.len() as u8;
            report[3..3 + part.len()].copy_from_slice(part);
            inject
                .send(report)
                .map_err(|_| TransportError::Disconnected)?;
        }
        Ok(())
    }
    fn set_synthetic_identity(&self, scenario: u8) -> Result<(), TransportError> {
        self.identity.store(scenario, Ordering::SeqCst);
        Ok(())
    }
    fn set_synthetic_config(&self, scenario: u8) -> Result<(), TransportError> {
        self.configuration.store(scenario, Ordering::SeqCst);
        Ok(())
    }
    fn synthetic_requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
    fn set_synthetic_discovery(&self, state: u8) -> Result<(), TransportError> {
        *self.state.lock().unwrap() = state;
        let _ = self.events.send(());
        Ok(())
    }
}

struct SyntheticLink(Arc<MockLink>);
#[async_trait::async_trait]
impl HidLink for SyntheticLink {
    fn backend(&self) -> LinkBackend {
        LinkBackend::SyntheticNumbered
    }
    async fn write(&self, r: &[u8]) -> Result<(), TransportError> {
        self.0.write(r).await
    }
    async fn read(&self) -> Result<Vec<u8>, TransportError> {
        self.0.read().await
    }
    fn close(&self) {
        self.0.close();
    }
}

#[derive(Clone, Debug)]
pub enum SyntheticWriteResponse {
    Result(serde_json::Value),
    MissingResult,
    ResultAndError,
    WrongId,
    Error,
}

#[derive(Clone)]
pub struct SyntheticFiles {
    pub keymap: Vec<u8>,
    pub smart_actions: Option<Vec<u8>>,
    pub reject_offset: Option<usize>,
    pub lose_ack_offset: Option<usize>,
    pub ignore_writes: bool,
    pub write_response: SyntheticWriteResponse,
    pub corrupt_completed: bool,
    pub missing_keymap: bool,
    pub bad_checksum: bool,
    pub fail_read: bool,
    pub preview_target: u64,
    pub preview_lights: serde_json::Value,
    pub fail_preview: bool,
    next_offset: usize,
}
impl SyntheticFiles {
    pub fn new(keymap: Vec<u8>, smart_actions: Option<Vec<u8>>) -> Self {
        Self {
            keymap,
            smart_actions,
            reject_offset: None,
            lose_ack_offset: None,
            ignore_writes: false,
            write_response: SyntheticWriteResponse::Result(serde_json::Value::Null),
            corrupt_completed: false,
            missing_keymap: false,
            bad_checksum: false,
            fail_read: false,
            preview_target: 0,
            preview_lights: serde_json::Value::Null,
            fail_preview: false,
            next_offset: 0,
        }
    }
    fn respond(&mut self, request: &serde_json::Value) -> Option<serde_json::Value> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use serde_json::json;
        use sha1::{Digest, Sha1};
        let params = &request["params"];
        let result: Result<serde_json::Value, ()> = (|| match request["method"].as_str() {
            Some("synthetic.lights.read" | "synthetic.lights.set") => {
                if self.fail_preview {
                    return Err(());
                }
                if self.preview_lights.is_null() {
                    let source: serde_json::Value =
                        serde_json::from_slice(&self.keymap).map_err(|_| ())?;
                    self.preview_lights = source["profiles"][0]["layers"][0]["lights"].clone();
                }
                if request["method"] == "synthetic.lights.set" {
                    if params["target"].as_u64() != Some(self.preview_target)
                        || params.get("expected") != Some(&self.preview_lights)
                    {
                        return Err(());
                    }
                    self.preview_lights = params["lights"].clone();
                }
                Ok(json!({"target":self.preview_target,"lights":self.preview_lights}))
            }

            Some("fs.list") => {
                let mut files = vec![
                    json!({"name":"keymap.json","size":self.keymap.len(),"checksum":format!("{:x}",Sha1::digest(&self.keymap))}),
                ];
                if self.missing_keymap {
                    files.clear();
                } else if self.bad_checksum {
                    files[0]["checksum"] = json!("0000000000000000000000000000000000000000");
                }
                if let Some(smart) = &self.smart_actions {
                    files.push(json!({"name":"smart_actions.json","size":smart.len(),"checksum":format!("{:x}",Sha1::digest(smart))}));
                }
                Ok(json!(files))
            }
            Some("fs.readbin") => {
                if self.fail_read {
                    return Err(());
                }
                let bytes = match params["file"].as_str() {
                    Some("keymap.json") => &self.keymap,
                    Some("smart_actions.json") => self.smart_actions.as_ref().ok_or(())?,
                    _ => return Err(()),
                };
                let offset =
                    usize::try_from(params["offset"].as_u64().ok_or(())?).map_err(|_| ())?;
                let len = usize::try_from(params["len"].as_u64().ok_or(())?).map_err(|_| ())?;
                if len == 0 || len > 3072 || offset > bytes.len() {
                    return Err(());
                }
                Ok(
                    json!({"total_size":bytes.len(),"data":STANDARD.encode(&bytes[offset..offset.saturating_add(len).min(bytes.len())])}),
                )
            }
            Some("fs.writebin") => {
                if params.as_object().is_none_or(|p| p.len() != 5)
                    || params["file"] != "keymap.json"
                    || params["append"] != true
                {
                    return Err(());
                }
                let offset =
                    usize::try_from(params["offset"].as_u64().ok_or(())?).map_err(|_| ())?;
                let complete = params["completed"].as_bool().ok_or(())?;
                let data = STANDARD
                    .decode(params["data"].as_str().ok_or(())?)
                    .map_err(|_| ())?;
                if self.reject_offset == Some(offset)
                    || data.is_empty()
                    || data.len() > 3072
                    || offset.saturating_add(data.len()) > 4 * 1024 * 1024
                    || (offset != 0 && offset != self.next_offset)
                {
                    return Err(());
                }
                if offset == 0 {
                    if !self.ignore_writes {
                        self.keymap.clear();
                    }
                    self.next_offset = 0;
                }
                if !self.ignore_writes {
                    self.keymap.extend_from_slice(&data);
                }
                self.next_offset = offset + data.len();
                if complete {
                    self.next_offset = 0;
                    if self.corrupt_completed && !self.ignore_writes {
                        self.keymap.push(b'!');
                    }
                }
                Ok(serde_json::Value::Null)
            }
            _ => Err(()),
        })();
        if request["method"] == "fs.writebin"
            && result.is_ok()
            && self.lose_ack_offset == params["offset"].as_u64().map(|n| n as usize)
        {
            return None;
        }
        if request["method"] == "fs.writebin" && result.is_ok() {
            return Some(match &self.write_response {
                SyntheticWriteResponse::Result(result) => {
                    json!({"id":request["id"],"result":result})
                }
                SyntheticWriteResponse::MissingResult => json!({"id":request["id"]}),
                SyntheticWriteResponse::ResultAndError => {
                    json!({"id":request["id"],"result":null,"error":{"code":500,"message":"synthetic response fault"}})
                }
                SyntheticWriteResponse::WrongId => {
                    json!({"id":(request["id"].as_u64().unwrap() + 1) % 999,"result":null})
                }
                SyntheticWriteResponse::Error => {
                    json!({"id":request["id"],"error":{"code":500,"message":"synthetic response fault"}})
                }
            });
        }
        Some(match result {
            Ok(result) => json!({"id":request["id"],"result":result}),
            Err(()) => {
                json!({"id":request["id"],"error":{"code":500,"message":"synthetic file fault"}})
            }
        })
    }
}
impl SyntheticDiscovery {
    pub fn set_files(&self, files: SyntheticFiles) {
        *self.files.lock().unwrap() = Some(files);
    }
    pub fn files(&self) -> Option<SyntheticFiles> {
        self.files.lock().unwrap().clone()
    }
}
