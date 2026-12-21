use serde_json::{json, Value};
pub mod input_kit;
pub mod lighting_candidate;
pub mod mutation;
mod native;
pub mod v070_capabilities;
pub use native::{validate_read_only, NativeFramer};
#[derive(Debug, Clone, thiserror::Error)]
pub enum ProtoError {
    #[error("协议未验证：{0}")]
    Unverified(&'static str),
    #[error("无效 RPC：{0}")]
    Invalid(String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    SysVersion,
    DeviceStatus,
    FsList,
    FsRead,
    FsReadbin,
}
impl Method {
    pub const fn name(self) -> &'static str {
        match self {
            Self::SysVersion => "sys.version",
            Self::DeviceStatus => "device.status",
            Self::FsList => "fs.list",
            Self::FsRead => "fs.read",
            Self::FsReadbin => "fs.readbin",
        }
    }
}
#[derive(Debug, Clone)]
pub struct RpcRequest {
    pub method: Method,
    pub params: Value,
    id: u16,
}
impl RpcRequest {
    pub fn new(method: Method, params: Value, id: u16) -> Result<Self, ProtoError> {
        if id >= 999 {
            return Err(ProtoError::Invalid("id must be < 999".into()));
        }
        Ok(Self { method, params, id })
    }
    pub fn id(&self) -> u16 {
        self.id
    }
}
#[derive(Debug, Clone)]
pub struct RpcResponse {
    pub id: u16,
    pub raw: Value,
}
#[derive(Debug, Clone)]
pub struct Notification {
    pub method: String,
    pub raw: Value,
}
#[derive(Debug, Clone)]
pub enum Incoming {
    Response(RpcResponse),
    Notification(Notification),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RpcTrafficClass {
    ReadOnly,
    ConfigChunk,
    ControlWrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityTier {
    ReadOnly,
    NativeMutation,
    V070Capability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RpcMethod {
    pub wire_name: &'static str,
    pub default_traffic: RpcTrafficClass,
    pub tier: CapabilityTier,
    pub read_method: Option<Method>,
    supports_query: bool,
}

impl RpcMethod {
    const fn read(method: Method) -> Self {
        Self {
            wire_name: method.name(),
            default_traffic: RpcTrafficClass::ReadOnly,
            tier: CapabilityTier::ReadOnly,
            read_method: Some(method),
            supports_query: false,
        }
    }

    const fn new(
        wire_name: &'static str,
        default_traffic: RpcTrafficClass,
        tier: CapabilityTier,
    ) -> Self {
        Self {
            wire_name,
            default_traffic,
            tier,
            read_method: None,
            supports_query: false,
        }
    }

    const fn with_query(mut self) -> Self {
        self.supports_query = true;
        self
    }

    pub const ALL: &'static [Self] = {
        use v070_capabilities::*;
        use CapabilityTier::{NativeMutation, V070Capability};
        use RpcTrafficClass::{ConfigChunk, ControlWrite, ReadOnly};
        &[
            Self::read(Method::SysVersion),
            Self::read(Method::DeviceStatus),
            Self::read(Method::FsList),
            Self::read(Method::FsRead),
            Self::read(Method::FsReadbin),
            // Recognized response echo only. No native request builder.
            Self::new("fs.list_txs", ControlWrite, CapabilityTier::ReadOnly),
            Self::new("fs.writebin", ConfigChunk, NativeMutation),
            Self::new("fs.txbegin", ConfigChunk, NativeMutation),
            Self::new("fs.txcommit", ConfigChunk, NativeMutation),
            Self::new("lights.preview", ControlWrite, NativeMutation),
            Self::new("v.oai.thstatus", ControlWrite, NativeMutation),
            Self::new("v.oai.rgbcfg", ControlWrite, NativeMutation),
            Self::new("sys.bootloader", ControlWrite, NativeMutation),
            Self::new(MOUSE_CONFIG_METHOD, ControlWrite, V070Capability).with_query(),
            Self::new(JOYSTICK_DEADZONE_METHOD, ControlWrite, V070Capability).with_query(),
            Self::new(PROFILE_LAYER_SET_METHOD, ControlWrite, V070Capability),
            Self::new(PM_CONFIG_METHOD, ControlWrite, V070Capability).with_query(),
            Self::new(PM_STATE_METHOD, ReadOnly, V070Capability),
            Self::new(DEVICE_NAME_METHOD, ControlWrite, V070Capability).with_query(),
            Self::new(SA_RGB_METHOD, ControlWrite, V070Capability),
        ]
    };

    pub fn lookup(wire_name: &str) -> Option<&'static Self> {
        Self::ALL.iter().find(|m| m.wire_name == wire_name)
    }

    pub fn traffic(&self, is_write: bool) -> RpcTrafficClass {
        if self.supports_query && !is_write {
            RpcTrafficClass::ReadOnly
        } else {
            self.default_traffic
        }
    }

    fn accepts_echo(&self) -> bool {
        // fs.read is reserved and rejected by validate_read_only.
        self.read_method != Some(Method::FsRead)
    }
}

pub fn response_id(line: &[u8]) -> Result<Option<u64>, ProtoError> {
    let v: Value = serde_json::from_slice(line)
        .map_err(|_| ProtoError::Invalid("invalid JSON object".into()))?;
    if !v.is_object() {
        return Err(ProtoError::Invalid("expected object".into()));
    }
    if v.get("result").is_none() && v.get("error").is_none() {
        return Ok(None);
    }
    let id = alias(&v, "id", "i")?
        .and_then(Value::as_u64)
        .ok_or_else(|| ProtoError::Invalid("invalid response id".into()))?;
    Ok(Some(id))
}
pub fn is_unmatched_response(
    line: &[u8],
    pending: Option<(u16, &str)>,
) -> Result<bool, ProtoError> {
    let v: Value = serde_json::from_slice(line)
        .map_err(|_| ProtoError::Invalid("invalid JSON object".into()))?;
    if !v.is_object() {
        return Err(ProtoError::Invalid("expected object".into()));
    }
    if v.get("result").is_none() && v.get("error").is_none() {
        return Ok(false);
    }
    let Some((id, method)) = pending else {
        return Ok(true);
    };
    if !["id", "i"]
        .iter()
        .any(|key| v.get(key).and_then(Value::as_u64) == Some(u64::from(id)))
    {
        return Ok(true);
    }
    alias(&v, "id", "i")?;
    Ok(alias(&v, "method", "m")?
        .and_then(Value::as_str)
        .is_some_and(|echo| echo != method))
}
pub struct JsonCodec;

// The hardware integration harness still imports RpcCodec and calls
// JsonCodec.decode by value. Keep that syntax without a pluggable codec:
// the blanket impl always dispatches to the concrete JSON decoder.
#[doc(hidden)]
pub trait LegacyJsonDecode: Into<JsonCodec> {
    fn decode(self, line: &[u8]) -> Result<Incoming, ProtoError> {
        JsonCodec::decode(&self.into(), line)
    }
}
impl<T: Into<JsonCodec>> LegacyJsonDecode for T {}
#[doc(hidden)]
pub use LegacyJsonDecode as RpcCodec;

impl JsonCodec {
    pub fn encode(&self, r: &RpcRequest) -> Result<Vec<u8>, ProtoError> {
        let s = json!({"method":r.method.name(),"params":r.params,"id":r.id}).to_string();
        let mut out = String::new();
        for c in s.chars() {
            if c.is_ascii() {
                out.push(c)
            } else {
                let mut b = [0; 2];
                for u in c.encode_utf16(&mut b) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
        }
        Ok(out.into_bytes())
    }
    pub fn decode(&self, line: &[u8]) -> Result<Incoming, ProtoError> {
        let v: Value =
            serde_json::from_slice(line).map_err(|e| ProtoError::Invalid(e.to_string()))?;
        if !v.is_object() {
            return Err(ProtoError::Invalid("expected object".into()));
        }
        let method = alias(&v, "method", "m")?;
        let is_response = v.get("result").is_some() || v.get("error").is_some();
        if let Some(method) = method {
            let method = method
                .as_str()
                .ok_or_else(|| ProtoError::Invalid("invalid method".into()))?
                .to_owned();
            if !is_response {
                return Ok(Incoming::Notification(Notification { method, raw: v }));
            }
            if !RpcMethod::lookup(&method).is_some_and(RpcMethod::accepts_echo)
                || v.get("params").is_some()
                || v.get("p").is_some()
            {
                return Err(ProtoError::Invalid("invalid response method echo".into()));
            }
        }
        let id = alias(&v, "id", "i")?
            .and_then(Value::as_u64)
            .filter(|n| *n < 999)
            .ok_or_else(|| ProtoError::Invalid("invalid response id".into()))?;
        if v.get("result").is_some() == v.get("error").is_some() {
            return Err(ProtoError::Invalid(
                "expected exactly one result/error".into(),
            ));
        }
        if let Some(e) = v.get("error") {
            if e.get("code").and_then(Value::as_i64).is_none()
                || e.get("message").and_then(Value::as_str).is_none()
            {
                return Err(ProtoError::Invalid("invalid RPC error".into()));
            }
        }
        Ok(Incoming::Response(RpcResponse {
            id: id as u16,
            raw: v,
        }))
    }
}
fn alias<'a>(v: &'a Value, long: &str, short: &str) -> Result<Option<&'a Value>, ProtoError> {
    if let (Some(a), Some(b)) = (v.get(long), v.get(short)) {
        if a != b {
            return Err(ProtoError::Invalid("conflicting aliases".into()));
        }
    }
    Ok(v.get(long).or_else(|| v.get(short)))
}
pub type Report = Vec<u8>;
pub type Line = Vec<u8>;
pub trait Framer: Send {
    fn encode(&self, payload: &[u8]) -> Result<Vec<Report>, ProtoError>;
    fn feed(&mut self, report: &[u8]) -> Result<Vec<Line>, ProtoError>;
    fn clear(&mut self);
}
pub struct UnimplementedFramer;
impl Framer for UnimplementedFramer {
    fn encode(&self, _: &[u8]) -> Result<Vec<Report>, ProtoError> {
        Err(ProtoError::Unverified("UNKNOWN-01 HID framing"))
    }
    fn feed(&mut self, _: &[u8]) -> Result<Vec<Line>, ProtoError> {
        Err(ProtoError::Unverified("UNKNOWN-01 HID framing"))
    }
    fn clear(&mut self) {}
}
#[derive(Debug, Clone)]
pub enum Identity {
    Unknown(Value),
}
#[derive(Debug, Clone)]
pub enum HostNotification {
    InsertText(Value),
    Exec(Value),
    OpenApp(Value),
    OpenUrl(Value),
    Radial(Value),
    CheatSheetShow(Value),
    CheatSheetHide(Value),
    CheatSheetToggle(Value),
    ProfileLayer(Value),
    Unknown(Value),
}
impl From<Notification> for HostNotification {
    fn from(n: Notification) -> Self {
        match n.method.as_str() {
            "kb.sa.inserttext" => Self::InsertText(n.raw),
            "kb.sa.exec" => Self::Exec(n.raw),
            "kb.sa.openapp" => Self::OpenApp(n.raw),
            "kb.sa.openurl" => Self::OpenUrl(n.raw),
            "kb.radial" => Self::Radial(n.raw),
            "kb.cs.show" => Self::CheatSheetShow(n.raw),
            "kb.cs.hide" => Self::CheatSheetHide(n.raw),
            "kb.cs.toggle" => Self::CheatSheetToggle(n.raw),
            "kb.pl" => Self::ProfileLayer(n.raw),
            _ => Self::Unknown(n.raw),
        }
    }
}
pub enum HostAction {
    FocusedAppUnknown(Value),
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rpc_registry_has_unique_wire_names_and_preserves_echo_policy() {
        let mut names = std::collections::HashSet::new();
        for method in RpcMethod::ALL {
            assert!(names.insert(method.wire_name), "duplicate {method:?}");
            let reply = json!({"id": 7, "m": method.wire_name, "result": null});
            assert_eq!(
                JsonCodec.decode(reply.to_string().as_bytes()).is_ok(),
                method.wire_name != "fs.read",
                "{method:?}"
            );
            if let Some(read) = method.read_method {
                assert_eq!(method.tier, CapabilityTier::ReadOnly);
                assert_eq!(read.name(), method.wire_name);
            }
        }
        assert!(RpcMethod::lookup("fs.list_txs")
            .unwrap()
            .read_method
            .is_none());
        assert!(RpcMethod::lookup("kb.pl").is_none());
    }

    #[test]
    fn response_can_echo_method_without_becoming_a_device_request() {
        assert!(
            matches!(JsonCodec.decode(br#"{"id":7,"method":"device.status","result":{"version":"synthetic"}}"#).unwrap(),Incoming::Response(r) if r.id==7)
        );
        assert!(matches!(
            JsonCodec
                .decode(br#"{"id":7,"method":"host.focused_app","params":{}}"#)
                .unwrap(),
            Incoming::Notification(_)
        ));
        assert!(JsonCodec
            .decode(br#"{"id":7,"method":"host.focused_app","result":{}}"#)
            .is_err());
        assert!(matches!(
            JsonCodec
                .decode(br#"{"id":1,"method":"sys.bootloader","result":null}"#)
                .unwrap(),
            Incoming::Response(r) if r.id == 1
        ));
    }
    #[test]
    fn native_frames_and_object_boundaries() {
        for (length, sizes) in [
            (61, vec![61]),
            (62, vec![61, 1]),
            (122, vec![61, 61]),
            (123, vec![61, 61, 1]),
        ] {
            let frames = NativeFramer::default().encode(&vec![b'x'; length]).unwrap();
            assert_eq!(frames.iter().map(|f| f[2]).collect::<Vec<_>>(), sizes);
            assert!(frames
                .iter()
                .all(|f| f.len() == 64 && f[0] == 6 && f[1] == 2));
        }
        let source =
            "{\"id\":1,\"result\":\"中😀\"}\r\n{\"m\":\"kb.radial\"}{\"i\":2,\"result\":null}";
        let mut reader = NativeFramer::default();
        let mut out = vec![];
        for part in source.as_bytes().chunks(2) {
            let mut report = vec![0; 64];
            report[0] = 6;
            report[1] = 2;
            report[2] = part.len() as u8;
            report[3..3 + part.len()].copy_from_slice(part);
            out.extend(reader.feed(&report).unwrap());
        }
        assert_eq!(out.len(), 3);
        assert_eq!(
            serde_json::from_slice::<Value>(&out[0]).unwrap()["result"],
            "中😀"
        );
        assert!(reader.feed(&[6, 2, 62]).is_err());
        let mut reader = NativeFramer::default();
        for _ in 0..1075 {
            let mut r = vec![b' '; 64];
            r[0] = 6;
            r[1] = 2;
            r[2] = 61;
            r[3] = b'{';
            if reader.feed(&r).is_err() {
                return;
            }
        }
        panic!("unbounded accumulator");
    }
    #[test]
    fn production_exit_is_strictly_read_only() {
        assert!(validate_read_only(
            &RpcRequest::new(Method::DeviceStatus, Value::Null, 0).unwrap()
        )
        .is_ok());
        for (method, params) in [
            (Method::FsRead, json!({"file":"keymap.json"})),
            (
                Method::FsReadbin,
                json!({"file":"private.json","offset":0,"len":1}),
            ),
            (Method::DeviceStatus, json!({"activate":true})),
            (
                Method::FsReadbin,
                json!({"file":"keymap.json","offset":0,"len":1,"write":true}),
            ),
        ] {
            assert!(validate_read_only(&RpcRequest::new(method, params, 0).unwrap()).is_err());
        }
    }
    #[test]
    fn strict_response_envelopes_and_compact_ids() {
        assert!(matches!(
            JsonCodec
                .decode(br#"{"id":7,"method":"host.focused_app","params":{}}"#)
                .unwrap(),
            Incoming::Notification(_)
        ));
        assert!(
            matches!(JsonCodec.decode(br#"{"i":7,"result":{"version":"0.6.3"}}"#).unwrap(), Incoming::Response(r) if r.id == 7)
        );
        for invalid in [
            br#"{"id":7}"#.as_slice(),
            br#"{"id":7,"result":{},"error":null}"#,
            br#"{"id":7,"error":{"code":"bad","message":"error"}}"#,
            br#"{"id":7,"i":8,"result":{}}"#,
        ] {
            assert!(JsonCodec.decode(invalid).is_err());
        }
    }
    #[test]
    fn blocked_framer() {
        assert!(matches!(
            UnimplementedFramer.encode(b"{}"),
            Err(ProtoError::Unverified(_))
        ));
    }
    #[test]
    fn codec() {
        let r = RpcRequest::new(Method::SysVersion, json!({"synthetic":"中😀"}), 998).unwrap();
        let bytes = JsonCodec.encode(&r).unwrap();
        assert!(bytes.is_ascii());
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()["params"]["synthetic"],
            "中😀"
        );
        assert!(RpcRequest::new(Method::FsList, Value::Null, 999).is_err());
        assert!(matches!(
            JsonCodec.decode(br#"{"m":"kb.radial"}"#).unwrap(),
            Incoming::Notification(_)
        ));
        assert!(JsonCodec.decode(b"[]").is_err());
    }
}
