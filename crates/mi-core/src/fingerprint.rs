use mi_macos::ScreenRect;
use mi_model::navigation_history::NavigationPlace;
#[derive(Clone, Copy)]
pub(crate) struct Fnv1a(u64);

impl Fnv1a {
    pub(crate) const fn new() -> Self {
        Self(0xcbf29ce484222325)
    }

    pub(crate) fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }

    pub(crate) fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    pub(crate) fn write_bool(&mut self, v: bool) {
        self.write_u8(u8::from(v));
    }

    pub(crate) fn write_u16(&mut self, v: u16) {
        self.write_bytes(&v.to_le_bytes());
    }

    pub(crate) fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    pub(crate) fn write_f64(&mut self, v: f64) {
        let bits = if v == 0.0 { 0 } else { v.to_bits() };
        self.write_u64(bits);
    }

    pub(crate) fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    pub(crate) fn write_opt_str(&mut self, s: Option<&str>) {
        match s {
            Some(val) => {
                self.write_u8(1);
                self.write_str(val);
            }
            None => self.write_u8(0),
        }
    }

    pub(crate) fn write_rect(&mut self, rect: ScreenRect) {
        self.write_f64(rect.x);
        self.write_f64(rect.y);
        self.write_f64(rect.width);
        self.write_f64(rect.height);
    }

    pub(crate) fn write_candidate(&mut self, c: &mi_transport::HidCandidate) {
        self.write_str(&c.path);
        self.write_opt_str(c.serial_number.as_deref());
        self.write_str(&c.product);
        self.write_u16(c.vid);
        self.write_u16(c.pid);
    }

    pub(crate) fn write_place(&mut self, place: &NavigationPlace) {
        match place {
            NavigationPlace::App { bundle_id } => {
                self.write_u8(0);
                self.write_str(bundle_id);
            }
            NavigationPlace::Session { adapter, session } => {
                self.write_u8(1);
                self.write_str(adapter);
                self.write_str(session);
            }
            NavigationPlace::Antigravity {
                conversation_id,
                workspace_path,
            } => {
                self.write_u8(2);
                self.write_str(conversation_id);
                self.write_str(workspace_path);
            }
            NavigationPlace::Dsh {
                session_id,
                workspace_id,
                host_id,
            } => {
                self.write_u8(3);
                self.write_str(session_id);
                self.write_str(workspace_id);
                self.write_str(host_id);
            }
            NavigationPlace::Codex {
                thread_id,
                host_id,
                workspace_path,
            } => {
                self.write_u8(4);
                self.write_str(thread_id);
                self.write_str(host_id);
                self.write_str(workspace_path);
            }
        }
    }

    pub(crate) const fn finish(self) -> u64 {
        self.0
    }
}

pub(crate) fn fnv1a_str(s: &str) -> u64 {
    let mut h = Fnv1a::new();
    h.write_str(s);
    h.finish()
}
