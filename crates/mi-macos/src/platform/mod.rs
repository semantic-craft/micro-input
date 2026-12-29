pub const APPLE_FN_KEY_CODE: u16 = 0x3F;
pub const KEY_CODE_V: u16 = 0x09;
pub const KEY_CODE_RETURN: u16 = 0x24;
pub const KEY_CODE_N: u16 = 0x2D;
pub const CG_EVENT_TYPE_FLAGS_CHANGED: u32 = 12;
pub const CG_EVENT_FLAG_MASK_SECONDARY_FN: u64 = 0x0080_0000;
pub fn is_bundle_running(bundle_id: &str) -> bool {
    let trimmed = bundle_id.trim();
    if trimmed.is_empty() || trimmed == "*" {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        find_pid_for_bundle_id(trimmed).is_some()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn is_bundle_frontmost(bundle_id: &str) -> bool {
    let trimmed = bundle_id.trim();
    if trimmed.is_empty() || trimmed == "*" {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        appkit::frontmost_application_bundle_id()
            .is_some_and(|front| front.eq_ignore_ascii_case(trimmed))
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn find_pid_for_bundle_id(bundle_id: &str) -> Option<i32> {
    let trimmed = bundle_id.trim();
    if trimmed.is_empty() || trimmed == "*" {
        return None;
    }
    appkit::running_application_pid_for_bundle_id(trimmed)
}

#[cfg(target_os = "macos")]
pub(crate) fn frontmost_application_pid() -> Option<i32> {
    appkit::frontmost_application_pid()
}

pub fn modifiers_to_cg_flags(modifiers: &[String]) -> u64 {
    let mut flags = 0u64;
    for raw in modifiers {
        match raw.trim().to_ascii_lowercase().as_str() {
            "command" | "cmd" | "super" | "meta" => flags |= 0x0010_0000,
            "shift" => flags |= 0x0002_0000,
            "option" | "alt" => flags |= 0x0008_0000,
            "control" | "ctrl" => flags |= 0x0004_0000,
            "fn" | "globe" => flags |= CG_EVENT_FLAG_MASK_SECONDARY_FN,
            _ => {}
        }
    }
    flags
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardItemSnapshot {
    pub types_and_bytes: Vec<(String, Vec<u8>)>,
}

impl ClipboardItemSnapshot {
    pub fn total_bytes(&self) -> usize {
        self.types_and_bytes.iter().map(|(_, b)| b.len()).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardSnapshot {
    pub change_count: u64,
    pub items: Vec<ClipboardItemSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialScrollRequest {
    pub target_bundle_id: String,
    pub delta_lines: i32,
    pub jump_to_bottom: bool,
    pub sidebar: bool,
}

impl DialScrollRequest {
    pub fn clamped_delta_lines(&self) -> i32 {
        if self.jump_to_bottom {
            self.delta_lines.clamp(-1000, 1000)
        } else {
            self.delta_lines.clamp(-100, 100)
        }
    }
}

pub(crate) fn is_sensitive_pasteboard_type(uti: &str) -> bool {
    uti.eq_ignore_ascii_case("org.nspasteboard.ConcealedType")
        || uti.eq_ignore_ascii_case("org.nspasteboard.TransientType")
}

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
