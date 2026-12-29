use serde::{Deserialize, Serialize};
pub const LOCAL_SECTOR_LIMIT: u32 = 32;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ControlSettings {
    pub joystick_mode: String,
    pub active_sectors: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder_hold_action_id: Option<String>,
}
impl ControlSettings {
    pub fn validate(&self) -> Result<(), String> {
        if !["source", "logical_sectors", "mouse", "scroll"].contains(&self.joystick_mode.as_str())
        {
            return Err("摇杆模式：未知本地意图；原值保留".into());
        }
        if self.active_sectors > LOCAL_SECTOR_LIMIT {
            return Err("活动扇区数：应为 0–32（本机编辑器限制，非设备容量）".into());
        }
        Ok(())
    }
}
