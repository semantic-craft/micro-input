use super::*;

pub trait ManagedAxProvider: Send {
    /// Use the same monotonic clock for a readback deadline and its retry delays.
    fn readback_now(&self) -> Instant {
        Instant::now()
    }
    fn wait_for_readback(&mut self, delay: Duration) {
        std::thread::sleep(delay);
    }

    fn retain_target(&mut self, _target: &ManagedWindowIdentity) -> Result<(), String> {
        Ok(())
    }
    fn release_target(&mut self, _target: &ManagedWindowIdentity) {}
    fn activate_window(&mut self, _target: &ManagedWindowIdentity) -> Result<(), String> {
        Ok(())
    }

    fn process_has_exited(&self, _pid: i32) -> bool {
        false
    }
    fn capture(
        &mut self,
        bundle_id: &str,
        scope: CaptureScope,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String>;
    fn capture_window_identity(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindowIdentity, String> {
        self.capture(bundle_id, CaptureScope::FullWindow, activation)
            .map(|window| window.identity)
    }
    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String>;
    fn read_container(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        self.read(target)
    }
    fn read_control(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
    ) -> Result<ManagedControl, String> {
        read(self, target)?
            .controls
            .into_iter()
            .find(|item| item.id == control)
            .ok_or_else(|| blocked("ax_control_removed"))
    }
    fn read_focused_input(
        &mut self,
        _target: &ManagedWindowIdentity,
    ) -> Result<Option<ManagedControl>, String> {
        Ok(None)
    }
    fn try_capture_focused_input(
        &mut self,
        _bundle_id: &str,
        _activation: WindowActivationPolicy,
    ) -> Result<Option<(ManagedWindowIdentity, ManagedControl)>, String> {
        Ok(None)
    }
    fn try_capture_focused_composer(
        &mut self,
        _bundle_id: &str,
        _activation: WindowActivationPolicy,
    ) -> Result<Option<(ManagedWindow, u64)>, String> {
        Ok(None)
    }
    fn read_composer(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        self.read(target)
    }
    fn try_capture_window_identity(
        &mut self,
        _bundle_id: &str,
        _activation: WindowActivationPolicy,
    ) -> Result<Option<ManagedWindowIdentity>, String> {
        Ok(None)
    }
    fn try_read_active_picker_trigger(
        &mut self,
        _bundle_id: &str,
        _target: &ManagedWindowIdentity,
        _trigger_id: u64,
        _activation: WindowActivationPolicy,
    ) -> Result<Option<ManagedControl>, String> {
        Ok(None)
    }
    fn try_fast_scroll(
        &mut self,
        _bundle_id: &str,
        _request: &DialScrollRequest,
        _activation: WindowActivationPolicy,
    ) -> Option<Result<(), String>> {
        None
    }
    fn capture_picker_menu(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        self.capture(bundle_id, CaptureScope::WindowKey, activation)
    }
    fn read_picker_menu(
        &mut self,
        target: &ManagedWindowIdentity,
    ) -> Result<ManagedWindow, String> {
        self.read(target)
    }
    fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
    fn focus(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
    fn focus_control(
        &mut self,
        _target: &ManagedWindowIdentity,
        _control: u64,
    ) -> Result<(), String> {
        Ok(())
    }
    fn scroll(
        &mut self,
        target: &ManagedWindowIdentity,
        request: &DialScrollRequest,
    ) -> Result<(), String>;
    fn shortcut(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
        key: u16,
        modifiers: &[String],
    ) -> Result<(), String>;
    fn insert_text(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
        text: &str,
    ) -> Result<(), String>;
    fn submit(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String>;
    fn send_window_key(
        &mut self,
        _target: &ManagedWindowIdentity,
        _key_code: u16,
        _modifiers: &[String],
    ) -> Result<(), String> {
        Err(blocked("window_key_unavailable"))
    }
    fn step_sidebar_conversation(
        &mut self,
        _target: &ManagedWindowIdentity,
        _direction: SidebarStepDirection,
    ) -> Result<(), String> {
        Err(blocked("sidebar_conversations_unavailable"))
    }
    fn archive_conversation(&mut self, _target: &ManagedWindowIdentity) -> Result<(), String> {
        Err(blocked("archive_control_unavailable"))
    }
    fn active_conversation_id(
        &mut self,
        _target: &ManagedWindowIdentity,
    ) -> Result<String, String> {
        Err(blocked("no_active_conversation"))
    }
    fn active_codex_deeplink(&mut self, _target: &ManagedWindowIdentity) -> Result<String, String> {
        Err(blocked("unsupported_agent_adapter"))
    }
}
