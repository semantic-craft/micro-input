use mi_macos::executor::{
    DialScrollRequest, LiveHostActionExecutor, RecordedOsEvent, RecordingOsDriver,
    SimulatedHostActionExecutor,
};
use mi_macos::managed_controls::{
    blocked, AntigravitySidebarGrouping, CaptureScope, CodexReasoningAction, ManagedAxControls,
    ManagedControl, ManagedWindow, ManagedWindowIdentity, ModelPickerConfirmResult,
    ObservedDictationState, SidebarStepDirection, SubagentOpenResult, WindowActivationPolicy,
};
use mi_macos::ManagedAxProvider;
use mi_model::host_router::ResolvedHostAction;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PressEffect {
    Toggle,
    NoChange,
    Finish,
    Hide,
    Replace,
    LoseTarget,
    LoseScope,
}
struct Fixture {
    window: ManagedWindow,
    effect: PressEffect,
    last_shortcut: Option<(u16, Vec<String>)>,
    events: Vec<String>,
    read_pid: Option<i32>,
    capture_error: Option<String>,
    focus_confirmed: bool,
    exited_pids: Vec<i32>,
    enforce_target_cache: bool,
    latest_target: Option<ManagedWindowIdentity>,
    retained_targets: Vec<ManagedWindowIdentity>,
    after_capture: Option<fn(&mut Fixture)>,
    after_focus: Option<fn(&mut Fixture)>,
    after_press: Option<fn(&mut Fixture, &str, u64)>,
    side_panel_delay_reads: Option<usize>,
    finish_reads_remaining: Option<usize>,
    include_fast_mode: bool,
    window_key_error: Option<String>,
}
#[derive(Clone)]
struct Provider(Arc<Mutex<Fixture>>);
impl Provider {
    fn with_target(bundle_id: &str, start_label: &str) -> Self {
        Self(Arc::new(Mutex::new(Fixture {
            window: ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: bundle_id.into(),
                    pid: 100,
                    window_id: 1,
                    scope_id: 0,
                    title: "Test".into(),
                },
                controls: vec![
                    ManagedControl {
                        id: 2,
                        role: "AXCheckBox".into(),
                        label: start_label.into(),
                        enabled: true,
                        pressable: true,
                        editable: false,
                        focused: false,
                        expanded: None,
                    },
                    ManagedControl {
                        id: 3,
                        role: "AXTextArea".into(),
                        label: String::new(),
                        enabled: true,
                        pressable: false,
                        editable: true,
                        focused: false,
                        expanded: None,
                    },
                ],
            },
            effect: PressEffect::Toggle,
            last_shortcut: None,
            events: Vec::new(),
            read_pid: None,
            capture_error: None,
            focus_confirmed: true,
            exited_pids: Vec::new(),
            enforce_target_cache: false,
            latest_target: None,
            retained_targets: Vec::new(),
            after_capture: None,
            after_focus: None,
            after_press: None,
            side_panel_delay_reads: None,
            finish_reads_remaining: None,
            include_fast_mode: true,
            window_key_error: None,
        })))
    }
    fn dsh() -> Self {
        Self::with_target("com.deepseek.dsh", "开始听写")
    }
    fn codex() -> Self {
        Self::with_target("com.openai.codex", "Dictate")
    }
    fn antigravity() -> Self {
        Self::with_target("com.google.antigravity", "Record voice memo")
    }
    fn controls(&self) -> ManagedAxControls<Self> {
        ManagedAxControls::with_readback_timeout(self.clone(), Duration::ZERO)
    }
    fn controls_with_delay(&self, delay: Duration) -> ManagedAxControls<Self> {
        ManagedAxControls::with_timeouts(self.clone(), Duration::ZERO, delay)
    }
    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().events.clone()
    }
}
impl ManagedAxProvider for Provider {
    fn retain_target(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        self.0.lock().unwrap().retained_targets.push(target.clone());
        Ok(())
    }
    fn release_target(&mut self, target: &ManagedWindowIdentity) {
        self.0
            .lock()
            .unwrap()
            .retained_targets
            .retain(|old| old != target);
    }
    fn activate_window(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        state.events.push("activate_window".into());
        Ok(())
    }
    fn process_has_exited(&self, pid: i32) -> bool {
        self.0.lock().unwrap().exited_pids.contains(&pid)
    }
    fn capture(
        &mut self,
        bundle: &str,
        _: CaptureScope,
        _: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let mut state = self.0.lock().unwrap();
        state.events.push(format!("capture:{bundle}"));
        if let Some(error) = &state.capture_error {
            return Err(error.clone());
        }
        let mut window = state.window.clone();
        if state.enforce_target_cache && bundle == "com.google.antigravity" {
            window.identity.bundle_id = bundle.into();
            window.identity.pid = 200;
            window.identity.window_id = 2;
            window.controls[0].label = "开始听写".into();
        }
        state.latest_target = Some(window.identity.clone());
        if let Some(change) = state.after_capture.take() {
            change(&mut state);
        }
        Ok(window)
    }
    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        let mut state = self.0.lock().unwrap();
        if state
            .window
            .controls
            .first()
            .is_some_and(|control| control.label == "Finishing dictation")
        {
            if let Some(remaining) = state.finish_reads_remaining.as_mut() {
                if *remaining == 0 {
                    state.window.controls[0].label = "Dictate".into();
                    state.window.controls[0].enabled = true;
                    state.window.controls[0].pressable = true;
                } else {
                    *remaining -= 1;
                }
            }
        }
        if let Some(remaining) = state.side_panel_delay_reads.as_mut() {
            if *remaining > 0 {
                *remaining -= 1;
            } else if state
                .window
                .controls
                .iter()
                .any(|c| c.id == 10 && c.expanded == Some(false))
            {
                if let Some(btn) = state.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                state.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXButton".into(),
                    label: "Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        }
        if state.enforce_target_cache
            && state.latest_target.as_ref() != Some(target)
            && !state.retained_targets.contains(target)
        {
            return Err("blocked:ax_target_missing".into());
        }
        assert_eq!(
            target.pid, state.window.identity.pid,
            "must not reselect another PID"
        );
        let mut window = state.window.clone();
        if let Some(pid) = state.read_pid {
            window.identity.pid = pid;
        }
        Ok(window)
    }
    fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        std::thread::sleep(Duration::from_millis(2));
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        let effect = state.effect;
        let (old_label, control_id, control_role) = {
            let control = state
                .window
                .controls
                .iter_mut()
                .find(|c| c.id == control)
                .unwrap();
            let old_label = control.label.clone();
            let control_id = control.id;
            let control_role = control.role.clone();
            match effect {
                PressEffect::Toggle | PressEffect::Replace
                    if control_role != "AXMenuItem" && control_role != "AXPopUpButton" =>
                {
                    if let Some(next_label) = match control.label.as_str() {
                        "开始听写" => Some("停止听写"),
                        "停止听写" | "停止并识别" | "Stop and transcribe" => {
                            Some("开始听写")
                        }
                        "Dictate" => Some("Stop dictation"),
                        "Stop dictation" => Some("Dictate"),
                        "Record voice memo" => Some("Stop Recording"),
                        "Stop Recording" => Some("Record voice memo"),
                        "录制语音输入" => Some("停止录制"),
                        "停止录制" => Some("录制语音输入"),
                        "Start Voice mode" => Some("End Voice mode"),
                        "End Voice mode" => Some("Start Voice mode"),
                        "开启语音模式" => Some("结束语音模式"),
                        "结束语音模式" => Some("开启语音模式"),
                        _ => None,
                    } {
                        control.label = next_label.into();
                    }
                    if matches!(effect, PressEffect::Replace) {
                        control.id += 10;
                    }
                }
                PressEffect::Finish => {
                    control.label = "Finishing dictation".into();
                    control.enabled = false;
                    control.pressable = false;
                }
                _ => {}
            }
            if control_role == "AXPopUpButton"
                && effect != PressEffect::NoChange
                && control.expanded == Some(false)
            {
                control.expanded = Some(true);
            }
            if control_role == "AXMenuItem" && effect != PressEffect::NoChange {
                if control.label.contains("fast") {
                    control.label = "Enable standard mode".into();
                } else if control.label.contains("standard") {
                    control.label = "Enable fast mode".into();
                }
            }
            (old_label, control_id, control_role)
        };
        match effect {
            PressEffect::Hide => state.window.controls.retain(|item| item.id != control_id),
            PressEffect::LoseTarget => state.read_pid = Some(999),
            PressEffect::LoseScope => state.window.identity.scope_id += 1,
            _ => {}
        }
        if control_role == "AXPopUpButton" {
            state.window.controls.push(ManagedControl {
                id: 1001,
                role: "AXMenuItem".into(),
                label: "Select model".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
            if state.include_fast_mode {
                state.window.controls.push(ManagedControl {
                    id: 1002,
                    role: "AXMenuItem".into(),
                    label: "Enable fast mode".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        }
        state.events.push(format!("press:{old_label}"));
        if let Some(hook) = state.after_press {
            hook(&mut state, &old_label, control_id);
        }
        Ok(())
    }
    fn focus(&mut self, target: &ManagedWindowIdentity, id: u64) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        let confirmed = state.focus_confirmed;
        state
            .window
            .controls
            .iter_mut()
            .find(|c| c.id == id)
            .unwrap()
            .focused = confirmed;
        state.events.push(format!("focus:{id}"));
        if let Some(change) = state.after_focus.take() {
            change(&mut state);
        }
        Ok(())
    }
    fn scroll(
        &mut self,
        target: &ManagedWindowIdentity,
        request: &DialScrollRequest,
    ) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        assert_eq!(request.target_bundle_id, target.bundle_id);
        if request.sidebar
            && !state
                .window
                .controls
                .iter()
                .any(|c| c.role == "AXScrollArea")
        {
            return Err(blocked("target_scrollbar_or_bottom_control_unavailable"));
        }
        state.events.push("scroll".into());
        Ok(())
    }
    fn send_window_key(
        &mut self,
        target: &ManagedWindowIdentity,
        key_code: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        if let Some(error) = &state.window_key_error {
            return Err(error.clone());
        }
        if key_code == 0x35 || key_code == 0x24 {
            for control in &mut state.window.controls {
                if control.role == "AXPopUpButton" && control.expanded == Some(true) {
                    control.expanded = Some(false);
                }
            }
        }
        if key_code == 0x35 {
            state.window.controls.retain(|c| c.role != "AXMenuItem");
            state.events.push("window_key:escape".into());
        } else if key_code == 0x7B {
            state.events.push("window_key:arrow_left".into());
        } else if key_code == 0x7C {
            state.events.push("window_key:arrow_right".into());
        } else if key_code == 0x7E {
            state.events.push("window_key:arrow_up".into());
        } else if key_code == 0x7D {
            state.events.push("window_key:arrow_down".into());
        } else if key_code == 0x24 {
            state.events.push("window_key:return".into());
        } else if modifiers.is_empty() {
            state.events.push(format!("window_key:{key_code:x}"));
        } else {
            state
                .events
                .push(format!("window_key:{}:{key_code:x}", modifiers.join("+")));
        }
        Ok(())
    }
    fn insert_text(
        &mut self,
        target: &ManagedWindowIdentity,
        _: u64,
        text: &str,
    ) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        state.events.push(format!("insert:{text}"));
        Ok(())
    }
    fn shortcut(
        &mut self,
        target: &ManagedWindowIdentity,
        _: u64,
        key: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        state.last_shortcut = Some((key, modifiers.to_vec()));
        state.events.push("targeted_shortcut".into());
        Ok(())
    }
    fn submit(&mut self, target: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        assert_eq!(*target, state.window.identity);
        assert!(!state.window.controls.iter().any(|control| [
            "停止听写",
            "停止并识别",
            "Stop and transcribe",
            "Stop dictation",
            "Stop Recording",
            "Finishing dictation",
            "正在完成听写"
        ]
        .contains(&control.label.as_str())));
        state.events.push("submit".into());
        Ok(())
    }
}

#[test]
fn toggle_observes_mouse_changes_and_replacement_controls() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    assert_eq!(
        controls.toggle_dictation("dsh-desktop").unwrap(),
        ObservedDictationState::Recording
    );
    provider.0.lock().unwrap().window.controls[0].label = "开始听写".into();
    provider.0.lock().unwrap().effect = PressEffect::Replace;
    assert_eq!(
        controls.toggle_dictation("dsh-desktop").unwrap(),
        ObservedDictationState::Recording
    );
    assert_eq!(
        controls.toggle_dictation("dsh-desktop").unwrap(),
        ObservedDictationState::Idle
    );
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        3
    );
}

#[test]
fn missing_disabled_or_ambiguous_dictation_controls_never_press() {
    for case in 0..5 {
        let provider = Provider::dsh();
        {
            let mut state = provider.0.lock().unwrap();
            match case {
                0 => {
                    state.window.controls.remove(0);
                }
                1 => state.window.controls[0].enabled = false,
                2 => state.window.controls[0].pressable = false,
                3 => {
                    let mut extra = state.window.controls[0].clone();
                    extra.id = 8;
                    state.window.controls.push(extra);
                }
                _ => {
                    let mut extra = state.window.controls[0].clone();
                    extra.id = 8;
                    extra.label = "停止听写".into();
                    state.window.controls.push(extra);
                }
            }
        }
        assert!(provider
            .controls()
            .toggle_dictation("dsh-desktop")
            .unwrap_err()
            .starts_with("blocked:"));
        assert!(!provider.events().iter().any(|e| e.starts_with("press:")));
    }
}

#[test]
fn target_pid_or_bundle_mismatch_never_press() {
    for at_capture in [true, false] {
        let provider = Provider::dsh();
        if at_capture {
            provider.0.lock().unwrap().window.identity.bundle_id = "com.openai.codex".into();
        } else {
            provider.0.lock().unwrap().read_pid = Some(999);
        }
        assert!(provider
            .controls()
            .toggle_dictation("dsh-desktop")
            .unwrap_err()
            .starts_with("blocked:"));
        assert!(!provider.events().iter().any(|e| e.starts_with("press:")));
    }
}

#[test]
fn missing_or_ambiguous_windows_propagate_without_actions() {
    for error in [
        "blocked:target_application_missing",
        "blocked:ambiguous_or_missing_target_window",
        "blocked:accessibility_untrusted",
    ] {
        let provider = Provider::dsh();
        provider.0.lock().unwrap().capture_error = Some(error.into());
        assert_eq!(
            provider
                .controls()
                .toggle_dictation("dsh-desktop")
                .unwrap_err(),
            error
        );
        assert_eq!(provider.events().len(), 1);
    }
}

#[test]
fn unconfirmed_press_is_not_retried_and_never_submits() {
    for effect in [PressEffect::NoChange, PressEffect::LoseTarget] {
        let provider = Provider::dsh();
        {
            let mut state = provider.0.lock().unwrap();
            state.effect = effect;
            state.window.controls[0].label = "停止听写".into();
        }
        assert!(provider
            .controls()
            .submit("dsh-desktop", None)
            .unwrap_err()
            .starts_with("unconfirmed:"));
        let events = provider.events();
        assert_eq!(events.iter().filter(|e| e.starts_with("press:")).count(), 1);
        assert!(!events
            .iter()
            .any(|e| e == "submit" || e.starts_with("focus:")));
    }
}

#[test]
fn submit_stops_then_focuses_and_sends_in_one_captured_window() {
    let provider = Provider::dsh();
    provider.0.lock().unwrap().window.controls[0].label = "停止听写".into();
    provider
        .controls()
        .submit("dsh-desktop", Some("test prompt"))
        .unwrap();
    assert_eq!(
        provider.events(),
        [
            "capture:com.deepseek.dsh",
            "press:停止听写",
            "focus:3",
            "insert:test prompt",
            "submit"
        ]
    );
}

#[test]
fn missing_or_ambiguous_or_unconfirmed_input_cannot_submit_or_send_shortcuts() {
    for case in 0..3 {
        let provider = Provider::dsh();
        {
            let mut state = provider.0.lock().unwrap();
            match case {
                0 => {
                    state.window.controls.remove(1);
                }
                1 => {
                    let mut extra = state.window.controls[1].clone();
                    extra.id = 8;
                    state.window.controls.push(extra);
                }
                _ => state.focus_confirmed = false,
            }
        }
        assert!(provider.controls().submit("dsh-desktop", None).is_err());
        assert!(provider
            .controls()
            .shortcut("dsh-desktop", 0x2d, &["command".into()])
            .is_err());
        assert!(!provider
            .events()
            .iter()
            .any(|e| e == "submit" || e == "targeted_shortcut"));
    }
}

#[test]
fn focused_input_is_selected_when_another_pane_has_an_input() {
    let provider = Provider::dsh();
    {
        let mut state = provider.0.lock().unwrap();
        let mut second = state.window.controls[1].clone();
        second.id = 8;
        second.focused = true;
        state.window.controls.push(second);
    }
    provider.controls().focus_input("dsh-desktop").unwrap();
    assert_eq!(provider.events(), ["capture:com.deepseek.dsh", "focus:8"]);
}

#[test]
fn input_added_after_capture_is_rejected_before_focus() {
    let provider = Provider::dsh();
    provider.0.lock().unwrap().after_capture = Some(|state| {
        let mut extra = state.window.controls[1].clone();
        extra.id = 8;
        state.window.controls.push(extra);
    });
    assert_eq!(
        provider.controls().focus_input("dsh-desktop").unwrap_err(),
        "blocked:ambiguous_or_missing_input"
    );
    assert_eq!(provider.events(), ["capture:com.deepseek.dsh"]);
}

#[test]
fn focus_confirmation_rejects_removed_or_replaced_input() {
    for replace in [false, true] {
        let provider = Provider::dsh();
        provider.0.lock().unwrap().after_focus = Some(if replace {
            |state| state.window.controls[1].id = 8
        } else {
            |state| {
                state.window.controls.remove(1);
            }
        });
        assert_eq!(
            provider.controls().focus_input("dsh-desktop").unwrap_err(),
            "unconfirmed:blocked:ax_control_removed"
        );
        assert_eq!(provider.events(), ["capture:com.deepseek.dsh", "focus:3"]);
    }
}

#[test]
fn focus_confirmation_cannot_follow_changed_window_or_scope() {
    let changes: [fn(&mut Fixture); 4] = [
        |state| state.read_pid = Some(999),
        |state| state.window.identity.window_id += 1,
        |state| state.window.identity.scope_id += 1,
        |state| state.window.identity.title = "replacement".into(),
    ];
    for change in changes {
        let provider = Provider::dsh();
        provider.0.lock().unwrap().after_focus = Some(change);
        assert_eq!(
            provider.controls().focus_input("dsh-desktop").unwrap_err(),
            "unconfirmed:blocked:target_identity_changed"
        );
        assert_eq!(provider.events(), ["capture:com.deepseek.dsh", "focus:3"]);
    }
}

#[test]
fn unconfirmed_focus_never_inserts_text() {
    let provider = Provider::dsh();
    provider.0.lock().unwrap().focus_confirmed = false;
    assert_eq!(
        provider
            .controls()
            .submit("dsh-desktop", Some("must not be inserted"))
            .unwrap_err(),
        "unconfirmed:input_focus"
    );
    assert_eq!(provider.events(), ["capture:com.deepseek.dsh", "focus:3"]);
}

#[test]
fn recording_cannot_migrate_to_another_pane_in_the_same_window() {
    let provider = Provider::dsh();
    provider.0.lock().unwrap().window.identity.scope_id = 10;
    let controls = provider.controls();
    controls.start_dictation("dsh-desktop").unwrap();
    provider.0.lock().unwrap().window.identity.scope_id = 11;
    assert_eq!(
        controls.stop_dictation("dsh-desktop").unwrap_err(),
        "blocked:uncleared_dictation_target_changed"
    );
    assert!(controls
        .stop_owned_dictations()
        .unwrap_err()
        .contains("dictation_target_changed"));
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|event| event.starts_with("press:"))
            .count(),
        1
    );
}

#[test]
fn changed_window_title_leaves_owned_recording_unconfirmed_without_another_press() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    controls.start_dictation("dsh-desktop").unwrap();
    provider.0.lock().unwrap().window.identity.title = "Different conversation".into();
    assert!(controls
        .stop_owned_dictations()
        .unwrap_err()
        .contains("dictation_target_changed"));
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|event| event.starts_with("press:"))
            .count(),
        1
    );
}

#[test]
fn live_voice_uses_the_captured_pane_and_never_retries_after_scope_loss() {
    for lost in [false, true] {
        let provider = Provider::dsh();
        {
            let mut state = provider.0.lock().unwrap();
            state.window.identity.bundle_id = "com.google.antigravity".into();
            state.window.identity.scope_id = 10;
            state.window.controls[0].label = "Start Voice mode".into();
            if lost {
                state.effect = PressEffect::LoseScope;
            }
        }
        let result = provider.controls().toggle_live_voice("antigravity");
        if lost {
            assert_eq!(
                result.unwrap_err(),
                "unconfirmed:blocked:target_identity_changed"
            );
        } else {
            result.unwrap();
        }
        assert_eq!(
            provider.events(),
            ["capture:com.google.antigravity", "press:Start Voice mode"]
        );
    }
}

#[test]
fn ambiguous_live_voice_buttons_never_press_either_pane() {
    let provider = Provider::dsh();
    {
        let mut state = provider.0.lock().unwrap();
        state.window.identity.bundle_id = "com.google.antigravity".into();
        state.window.controls[0].label = "Start Voice mode".into();
        let mut other = state.window.controls[0].clone();
        other.id = 8;
        state.window.controls.push(other);
    }
    assert_eq!(
        provider
            .controls()
            .toggle_live_voice("antigravity")
            .unwrap_err(),
        "blocked:ambiguous_or_missing_live_voice_control"
    );
    assert_eq!(provider.events(), ["capture:com.google.antigravity"]);
}

#[test]
fn bottom_scroll_and_shortcut_remain_on_captured_target() {
    let provider = Provider::dsh();
    provider
        .controls()
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.deepseek.dsh".into(),
            delta_lines: 0,
            jump_to_bottom: true,
            sidebar: false,
        })
        .unwrap();
    provider
        .controls()
        .shortcut("dsh-desktop", 0x2d, &["command".into()])
        .unwrap();
    assert_eq!(
        provider.events(),
        [
            "capture:com.deepseek.dsh",
            "scroll",
            "focus:3",
            "capture:com.deepseek.dsh",
            "focus:3",
            "targeted_shortcut"
        ]
    );
}

#[test]
fn rapid_clicks_serialize_observation_press_and_readback() {
    let provider = Provider::dsh();
    let controls = Arc::new(provider.controls());
    let barrier = Arc::new(Barrier::new(3));
    let threads: Vec<_> = (0..2)
        .map(|_| {
            let controls = controls.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                controls.toggle_dictation("dsh-desktop").unwrap()
            })
        })
        .collect();
    barrier.wait();
    let states: Vec<_> = threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    assert!(states.contains(&ObservedDictationState::Idle));
    assert!(states.contains(&ObservedDictationState::Recording));
    assert_eq!(
        provider.events(),
        [
            "capture:com.deepseek.dsh",
            "press:开始听写",
            "capture:com.deepseek.dsh",
            "press:停止听写"
        ]
    );
}

#[test]
fn live_executor_reports_confirmed_toggle_and_explicit_failure() {
    let provider = Provider::dsh();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    let action = ResolvedHostAction::AgentCommand {
        adapter: "dsh-desktop".into(),
        command: "toggle-dictation".into(),
    };
    let receipt = executor.execute("test", "button", &action);
    assert_eq!(receipt.outcome, "executed");
    assert_eq!(receipt.detail, "dictation_started");
    provider.0.lock().unwrap().effect = PressEffect::NoChange;
    let receipt = executor.execute("test", "button", &action);
    assert_eq!(receipt.outcome, "failed");
    assert_eq!(receipt.detail, "unconfirmed:dictation_readback");
    provider.0.lock().unwrap().window.controls.clear();
    assert_eq!(
        executor.execute("test", "button", &action).outcome,
        "blocked"
    );
}

#[test]
fn live_executor_blocks_unknown_native_and_untrusted_adapters_before_actions() {
    for (adapter, trusted) in [("unknown", true), ("rex", true), ("dsh-desktop", false)] {
        let provider = Provider::dsh();
        let executor = LiveHostActionExecutor::with_managed_controls(
            RecordingOsDriver::new(trusted),
            provider.controls(),
        );
        let receipt = executor.execute(
            "test",
            "button",
            &ResolvedHostAction::AgentCommand {
                adapter: adapter.into(),
                command: "toggle-dictation".into(),
            },
        );
        assert_eq!(receipt.outcome, "blocked");
        assert!(provider.events().is_empty());
    }
}

#[test]
fn live_executor_uses_targeted_paths_for_submit_and_ordinary_shortcuts() {
    let provider = Provider::dsh();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    for command in ["submit", "new-chat", "search", "terminal"] {
        let receipt = executor.execute(
            "test",
            "button",
            &ResolvedHostAction::AgentCommand {
                adapter: "dsh-desktop".into(),
                command: command.into(),
            },
        );
        assert_eq!(receipt.outcome, "executed", "{command}: {}", receipt.detail);
    }
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.as_str() == "targeted_shortcut")
            .count(),
        3
    );
}

#[test]
fn shortcut_and_paste_action_types_never_use_global_input_for_managed_targets() {
    for (bundle, adapter) in [
        ("com.google.antigravity", "antigravity"),
        ("com.deepseek.dsh", "dsh-desktop"),
    ] {
        let provider = Provider::dsh();
        provider.0.lock().unwrap().window.identity.bundle_id = bundle.into();
        let driver = RecordingOsDriver::new(true);
        let executor =
            LiveHostActionExecutor::with_managed_controls(driver.clone(), provider.controls());
        let action = ResolvedHostAction::Shortcut {
            key: "k".into(),
            key_code: 0x28,
            modifiers: vec!["command".into()],
            target_bundle_id: Some(bundle.into()),
        };
        assert_eq!(executor.execute("test", "key", &action).outcome, "executed");
        for (target_bundle_id, adapter, submit) in [
            (Some(bundle.into()), None, false),
            (Some(bundle.into()), Some(adapter.into()), true),
            (None, Some(adapter.into()), false),
        ] {
            let action = ResolvedHostAction::PasteText {
                text: "test\r\n".into(),
                target_bundle_id,
                adapter,
                no_newline: true,
                submit,
            };
            let receipt = executor.execute("test", "key", &action);
            assert_eq!(receipt.outcome, "executed", "{}", receipt.detail);
            assert_eq!(receipt.text_byte_len, Some(4));
        }
        assert_eq!(
            driver.events(),
            vec![RecordedOsEvent::CheckAccessibilityTrusted; 4]
        );
        let events = provider.events();
        assert_eq!(
            events
                .iter()
                .filter(|e| e.as_str() == "targeted_shortcut")
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| e.as_str() == "insert:test")
                .count(),
            3
        );
        assert_eq!(events.iter().filter(|e| e.as_str() == "submit").count(), 1);
        assert!(events
            .iter()
            .filter(|e| e.starts_with("capture:"))
            .all(|e| e == &format!("capture:{bundle}")));
    }
}

#[test]
fn conflicting_paste_target_and_adapter_do_not_touch_either_app() {
    let provider = Provider::dsh();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    for (target, adapter) in [
        ("com.google.antigravity", "dsh-desktop"),
        ("com.apple.TextEdit", "dsh-desktop"),
    ] {
        let receipt = executor.execute(
            "test",
            "key",
            &ResolvedHostAction::PasteText {
                text: "test".into(),
                target_bundle_id: Some(target.into()),
                adapter: Some(adapter.into()),
                no_newline: true,
                submit: false,
            },
        );
        assert_eq!(receipt.outcome, "blocked");
        assert_eq!(receipt.detail, "blocked:managed_target_mismatch");
    }
    assert!(provider.events().is_empty());
}

#[test]
fn absent_voice_capability_does_not_block_submit_but_uncleared_recording_does() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    let voice = provider.0.lock().unwrap().window.controls.remove(0);
    controls.submit("dsh-desktop", None).unwrap();
    provider.0.lock().unwrap().window.controls.insert(0, voice);
    controls.toggle_dictation("dsh-desktop").unwrap();
    provider.0.lock().unwrap().window.controls.remove(0);
    assert!(controls
        .submit("dsh-desktop", None)
        .unwrap_err()
        .starts_with("blocked:"));
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.as_str() == "submit")
            .count(),
        1
    );
}

#[test]
fn an_uncleared_recording_cannot_be_stopped_or_submitted_in_a_replacement_window() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    controls.toggle_dictation("dsh-desktop").unwrap();
    provider.0.lock().unwrap().window.identity.window_id = 20;
    assert_eq!(
        controls.submit("dsh-desktop", None).unwrap_err(),
        "blocked:uncleared_dictation_target_changed"
    );
    assert_eq!(
        controls.toggle_dictation("dsh-desktop").unwrap_err(),
        "blocked:uncleared_dictation_target_changed"
    );
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        1
    );
}

#[test]
fn restarted_app_recovers_only_after_the_previous_process_is_confirmed_exited() {
    for effect in [PressEffect::Toggle, PressEffect::NoChange] {
        let provider = Provider::dsh();
        let controls = provider.controls();
        provider.0.lock().unwrap().effect = effect;
        let _ = controls.toggle_dictation("dsh-desktop");
        {
            let mut state = provider.0.lock().unwrap();
            state.window.identity.pid = 200;
            state.window.identity.window_id = 2;
            state.window.controls[0].label = "开始听写".into();
            state.effect = PressEffect::Toggle;
        }
        assert_eq!(
            controls.toggle_dictation("dsh-desktop").unwrap_err(),
            "blocked:uncleared_dictation_target_changed"
        );
        assert_eq!(
            provider
                .events()
                .iter()
                .filter(|e| e.starts_with("press:"))
                .count(),
            1
        );
        provider.0.lock().unwrap().exited_pids.push(100);
        assert_eq!(
            controls.toggle_dictation("dsh-desktop").unwrap(),
            ObservedDictationState::Recording
        );
        assert_eq!(
            controls.toggle_dictation("dsh-desktop").unwrap(),
            ObservedDictationState::Idle
        );
        assert_eq!(
            provider
                .events()
                .iter()
                .filter(|e| e.starts_with("press:"))
                .count(),
            3
        );
    }
}

#[test]
fn stopping_after_a_confirmed_process_exit_does_not_press_the_new_idle_window() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    controls.toggle_dictation("dsh-desktop").unwrap();
    {
        let mut state = provider.0.lock().unwrap();
        state.window.identity.pid = 200;
        state.window.identity.window_id = 2;
        state.window.controls[0].label = "开始听写".into();
        state.exited_pids.push(100);
    }
    assert!(!controls.stop_dictation("dsh-desktop").unwrap());
    controls.submit("dsh-desktop", None).unwrap();
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        1
    );
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.as_str() == "submit")
            .count(),
        1
    );
}

#[test]
fn current_dsh_labels_are_distinct_from_setup_and_transcription_states() {
    use mi_macos::ManagedAdapter;
    for label in ["开始录音", "Start recording"] {
        assert!(ManagedAdapter::Dsh.matches_start_label(label));
    }
    for label in ["停止并识别", "Stop and transcribe"] {
        assert!(ManagedAdapter::Dsh.matches_stop_label(label));
    }
    for label in [
        "打开语音输入引导",
        "Open voice input setup",
        "下载并准备",
        "正在识别",
    ] {
        assert!(!ManagedAdapter::Dsh.matches_start_label(label));
        assert!(!ManagedAdapter::Dsh.matches_stop_label(label));
    }
}

#[test]
#[ignore = "explicit opt-in only: operates the real macOS AX target; never sends text"]
fn manual_managed_ax_control() {
    use mi_macos::native_ax::NativeAxProvider;
    assert_eq!(std::env::var("MI_LIVE_AX_VERIFY").as_deref(), Ok("1"));
    let adapter = std::env::var("MI_LIVE_AX_ADAPTER").expect("MI_LIVE_AX_ADAPTER is required");
    assert!(matches!(
        adapter.as_str(),
        "antigravity" | "dsh-desktop" | "grokbot"
    ));
    let action = std::env::var("MI_LIVE_AX_ACTION").unwrap_or_else(|_| "inspect".into());
    let driver = ManagedAxControls::new(NativeAxProvider::default());
    match action.as_str() {
        "inspect" => println!(
            "{:?}",
            driver
                .inspect(&adapter)
                .expect("inspect target")
        ),
        "focus" => {
            let started = std::time::Instant::now();
            let result = driver.focus_input(&adapter);
            let elapsed = started.elapsed();
            if std::env::var("MI_LIVE_AX_TIMING").as_deref() == Ok("1") {
                let outcome = match &result {
                    Ok(()) => "success",
                    Err(error) if error.starts_with("unconfirmed:") => "unconfirmed",
                    Err(error) if error.starts_with("blocked:") => "blocked",
                    Err(_) => "error",
                };
                println!(
                    "managed_ax_timing action=focus elapsed_us={} result={outcome} confirmed={}",
                    elapsed.as_micros(),
                    result.is_ok()
                );
            }
            result.expect("focus target input");
        }
        "browser" => {
            let started = std::time::Instant::now();
            let result = driver.open_browser(&adapter);
            let elapsed = started.elapsed();
            let outcome = match &result {
                Ok(()) => "success",
                Err(error) if error.starts_with("unconfirmed:") => "unconfirmed",
                Err(error) if error.starts_with("blocked:") => "blocked",
                Err(_) => "error",
            };
            println!(
                "managed_ax_timing action=browser elapsed_us={} result={outcome} confirmed={}",
                elapsed.as_micros(),
                result.is_ok()
            );
            result.expect("open built-in browser");
        }
        "toggle" => println!(
            "{:?}",
            driver
                .toggle_dictation(&adapter)
                .expect("toggle with AX readback")
        ),
        "scroll-up" | "scroll-down" | "bottom" => driver
            .scroll(&DialScrollRequest {
                target_bundle_id: mi_macos::executor::bundle_id_for_adapter(&adapter)
                    .unwrap()
                    .into(),
                delta_lines: if action == "scroll-up" { -3 } else { 3 },
                jump_to_bottom: action == "bottom",
                sidebar: false,
            })
            .expect("scroll target"),
        "copy-conversation-id" => {
            let started = std::time::Instant::now();
            let result = driver.active_conversation_id(&adapter);
            let elapsed = started.elapsed();
            let outcome = match &result {
                Ok(_) => "success",
                Err(error) if error.starts_with("unconfirmed:") => "unconfirmed",
                Err(error) if error.starts_with("blocked:") => "blocked",
                Err(_) => "error",
            };
            println!(
                "managed_ax_timing action=copy-conversation-id elapsed_us={} result={outcome} cid={:?}",
                elapsed.as_micros(),
                result.as_deref().ok()
            );
            let cid = result.expect("read active conversation id");
            println!("active_conversation_id={cid}");
        }
        _ => panic!(
            "allowed actions: inspect, focus, browser, toggle, scroll-up, scroll-down, bottom, copy-conversation-id"
        ),
    }
}

#[test]
fn submit_updates_held_dictation_even_before_key_up() {
    for effect in [PressEffect::Toggle, PressEffect::NoChange] {
        let provider = Provider::dsh();
        let executor = LiveHostActionExecutor::with_managed_controls(
            RecordingOsDriver::new(true),
            provider.controls(),
        );
        executor
            .start_owned_dictation(
                mi_macos::DictationOrigin {
                    source: mi_macos::DictationSource::Board(42),
                    profile_id: "profile".into(),
                    binding_id: "voice".into(),
                    adapter: "dsh-desktop".into(),
                },
                || true,
            )
            .unwrap();
        provider.0.lock().unwrap().effect = effect;
        let receipt = executor.execute(
            "profile",
            "send",
            &ResolvedHostAction::AgentCommand {
                adapter: "dsh-desktop".into(),
                command: "submit".into(),
            },
        );
        assert_eq!(receipt.succeeded(), effect == PressEffect::Toggle);
        assert_eq!(
            executor.has_unconfirmed_cleanup(),
            effect == PressEffect::NoChange
        );
        assert!(!executor.dictation_active());
        assert_eq!(
            executor.board_origin().is_some(),
            effect == PressEffect::NoChange
        );
        provider.0.lock().unwrap().effect = PressEffect::Toggle;
        executor.stop_owned_actions().unwrap();
        assert!(!executor.has_unconfirmed_cleanup());
    }
}

#[test]
fn executor_retries_only_the_original_generation_and_fences_effects_until_confirmed() {
    let provider = Provider::dsh();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    let origin = mi_macos::DictationOrigin {
        source: mi_macos::DictationSource::SixLayer("current".into()),
        profile_id: "original".into(),
        binding_id: "AG12".into(),
        adapter: "dsh-desktop".into(),
    };
    executor.start_owned_dictation(origin, || true).unwrap();
    assert!(executor.release_six_layer_dictation("retired").is_none());
    assert!(executor.dictation_active());
    provider.0.lock().unwrap().read_pid = Some(999);
    let failed = executor.release_six_layer_dictation("current").unwrap();
    assert_eq!(failed.outcome, "unconfirmed");
    assert!(executor.has_unconfirmed_cleanup());
    assert!(executor
        .with_serialized_host_effect(
            || true,
            |_| -> Result<(), String> { panic!("unconfirmed cleanup must fence navigation") }
        )
        .is_err());
    provider.0.lock().unwrap().read_pid = None;
    let released = executor.release_six_layer_dictation("current").unwrap();
    assert!(released.succeeded());
    assert_eq!(released.profile_id, "original");
    assert_eq!(released.binding_id, "AG12");
    assert!(!executor.has_unconfirmed_cleanup());
    assert!(executor.release_six_layer_dictation("current").is_none());
}

#[test]
fn owned_dictation_cleanup_reads_the_original_target_without_capturing_frontmost() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    controls.start_dictation("dsh-desktop").unwrap();
    provider.0.lock().unwrap().capture_error = Some("frontmost changed".into());
    controls.stop_owned_dictations().unwrap();
    controls.stop_owned_dictations().unwrap();
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.starts_with("capture:"))
            .count(),
        1
    );
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        2
    );
    assert_eq!(
        provider.0.lock().unwrap().window.controls[0].label,
        "开始听写"
    );
}

#[test]
fn owned_dictation_cleanup_keeps_failed_target_and_refuses_replacement() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    controls.start_dictation("dsh-desktop").unwrap();
    provider.0.lock().unwrap().read_pid = Some(999);
    assert!(controls.stop_owned_dictations().is_err());
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        1
    );
    provider.0.lock().unwrap().read_pid = None;
    provider.0.lock().unwrap().effect = PressEffect::NoChange;
    assert!(controls
        .stop_owned_dictations()
        .unwrap_err()
        .contains("unconfirmed"));
    provider.0.lock().unwrap().effect = PressEffect::Toggle;
    controls.stop_owned_dictations().unwrap();
    assert_eq!(
        provider.0.lock().unwrap().window.controls[0].label,
        "开始听写"
    );
}

#[test]
fn rejected_owned_start_never_claims_user_recording_or_unsupported_adapter() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    provider.0.lock().unwrap().window.controls[0].label = "停止听写".into();
    assert!(controls
        .start_dictation("dsh-desktop")
        .unwrap_err()
        .starts_with("blocked:"));
    assert!(controls
        .start_dictation("rex")
        .unwrap_err()
        .starts_with("blocked:"));
    controls.stop_owned_dictations().unwrap();
    assert!(!provider
        .events()
        .iter()
        .any(|event| event.starts_with("press:")));
}

#[test]
fn uncertain_start_keeps_original_target_until_release_and_zero_press_failure_does_not() {
    let provider = Provider::dsh();
    let controls = provider.controls();
    provider.0.lock().unwrap().read_pid = Some(999);
    assert!(controls
        .start_dictation("dsh-desktop")
        .unwrap_err()
        .starts_with("blocked:"));
    provider.0.lock().unwrap().read_pid = None;
    provider.0.lock().unwrap().window.controls[0].label = "停止听写".into();
    controls.stop_owned_dictations().unwrap();
    assert!(!provider
        .events()
        .iter()
        .any(|event| event.starts_with("press:")));
    provider.0.lock().unwrap().window.controls[0].label = "开始听写".into();
    provider.0.lock().unwrap().effect = PressEffect::NoChange;
    assert!(controls
        .start_dictation("dsh-desktop")
        .unwrap_err()
        .starts_with("unconfirmed:"));
    provider.0.lock().unwrap().window.controls[0].label = "停止听写".into();
    provider.0.lock().unwrap().effect = PressEffect::Toggle;
    controls.stop_owned_dictations().unwrap();
    assert_eq!(
        provider.0.lock().unwrap().window.controls[0].label,
        "开始听写"
    );
}

#[test]
fn owned_dictation_survives_another_apps_capture_and_releases_its_native_target() {
    let provider = Provider::dsh();
    provider.0.lock().unwrap().enforce_target_cache = true;
    let controls = provider.controls();
    controls.start_dictation("dsh-desktop").unwrap();
    controls.inspect("antigravity").unwrap();
    assert_eq!(
        provider
            .0
            .lock()
            .unwrap()
            .latest_target
            .as_ref()
            .unwrap()
            .pid,
        200
    );
    controls.stop_owned_dictations().unwrap();
    assert_eq!(
        provider.0.lock().unwrap().window.controls[0].label,
        "开始听写"
    );
    assert!(provider.0.lock().unwrap().retained_targets.is_empty());
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|event| event.starts_with("press:"))
            .count(),
        2
    );
}

#[test]
fn codex_owned_start_release_and_submit_wait_for_transcription_completion() {
    let provider = Provider::codex();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(100));
    controls.focus_input("codex").unwrap();
    controls.start_dictation("codex").unwrap();
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::Finish;
        state.finish_reads_remaining = Some(1);
        state.capture_error = Some("frontmost changed".into());
    }
    controls.stop_owned_dictations().unwrap();
    assert!(provider.0.lock().unwrap().retained_targets.is_empty());
    assert!(!provider.events().iter().any(|event| event == "submit"));
    {
        let mut state = provider.0.lock().unwrap();
        state.capture_error = None;
        state.effect = PressEffect::Toggle;
    }
    controls.start_dictation("codex").unwrap();
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::Finish;
        state.finish_reads_remaining = Some(1);
    }
    controls.submit("codex", Some("message")).unwrap();
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|event| *event == "submit")
            .count(),
        1
    );
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|event| *event == "press:Stop dictation")
            .count(),
        2
    );
    assert_eq!(
        provider.0.lock().unwrap().window.controls[0].label,
        "Dictate"
    );
}

#[test]
fn codex_finishing_or_missing_owned_control_never_sends_or_represses() {
    for pending in ["Finishing dictation", "正在完成听写", ""] {
        let provider = Provider::codex();
        let controls = provider.controls();
        controls.start_dictation("codex").unwrap();
        {
            let mut state = provider.0.lock().unwrap();
            if pending.is_empty() {
                state.window.controls.remove(0);
            } else {
                state.window.controls[0].label = pending.into();
                state.window.controls[0].enabled = false;
                state.window.controls[0].pressable = false;
            }
        }
        assert_eq!(
            controls.submit("codex", None).unwrap_err(),
            "unconfirmed:dictation_readback"
        );
        assert!(controls.stop_owned_dictations().is_err());
        assert!(!provider.0.lock().unwrap().retained_targets.is_empty());
        assert_eq!(
            provider
                .events()
                .iter()
                .filter(|event| event.starts_with("press:"))
                .count(),
            1
        );
        assert!(!provider.events().iter().any(|event| event == "submit"));
    }
}

#[test]
fn codex_ambiguous_input_or_dictation_and_changed_target_never_send() {
    let provider = Provider::codex();
    let controls = provider.controls();
    let input = provider.0.lock().unwrap().window.controls[1].clone();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl { id: 4, ..input });
    assert_eq!(
        controls.submit("codex", None).unwrap_err(),
        "blocked:ambiguous_or_missing_input"
    );
    provider.0.lock().unwrap().window.controls.pop();
    let voice = provider.0.lock().unwrap().window.controls[0].clone();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl { id: 5, ..voice });
    assert!(controls.start_dictation("codex").is_err());
    provider.0.lock().unwrap().window.controls.pop();
    controls.start_dictation("codex").unwrap();
    provider.0.lock().unwrap().window.identity.scope_id = 2;
    assert_eq!(
        controls.submit("codex", None).unwrap_err(),
        "blocked:uncleared_dictation_target_changed"
    );
    assert!(!provider.events().iter().any(|event| event == "submit"));
}

#[test]
fn codex_toggle_and_prompt_actions_use_confirmed_managed_controls() {
    let provider = Provider::codex();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    for command in ["focus-input", "toggle-dictation", "submit-prompt:message"] {
        let receipt = executor.execute(
            "test",
            "button",
            &ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: command.into(),
            },
        );
        assert_eq!(receipt.outcome, "executed", "{command}: {}", receipt.detail);
    }
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|event| *event == "submit")
            .count(),
        1
    );
}

#[test]
fn codex_missing_unowned_dictation_control_does_not_block_prompt_submission() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().window.controls.remove(0);
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    let receipt = executor.execute(
        "test",
        "button",
        &ResolvedHostAction::PasteText {
            text: "message".into(),
            target_bundle_id: Some("com.openai.codex".into()),
            adapter: None,
            no_newline: true,
            submit: true,
        },
    );
    assert_eq!(receipt.outcome, "executed", "{}", receipt.detail);
    assert!(provider
        .events()
        .iter()
        .any(|event| event == "insert:message"));
    assert!(provider.events().iter().any(|event| event == "submit"));
}

#[test]
fn codex_stop_does_not_treat_a_disappeared_control_as_completion() {
    let provider = Provider::codex();
    let controls = provider.controls();
    controls.start_dictation("codex").unwrap();
    provider.0.lock().unwrap().effect = PressEffect::Hide;
    assert_eq!(
        controls.submit("codex", None).unwrap_err(),
        "unconfirmed:dictation_readback"
    );
    assert!(controls.stop_owned_dictations().is_err());
    assert!(!provider.0.lock().unwrap().retained_targets.is_empty());
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|event| event.starts_with("press:"))
            .count(),
        2
    );
    assert!(!provider.events().iter().any(|event| event == "submit"));
}

fn wait_for_escape_count(provider: &Provider, expected: usize) -> usize {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let count = provider
            .events()
            .iter()
            .filter(|e| *e == "window_key:escape")
            .count();
        if count >= expected || std::time::Instant::now() >= deadline {
            return count;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn codex_reasoning_effort_opens_popover_sends_arrow_and_auto_dismisses() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "o3-mini Medium".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls_with_delay(Duration::from_millis(60));
    let started = std::time::Instant::now();
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:o3-mini Medium".to_string()));
    assert!(events.contains(&"window_key:arrow_left".to_string()));
    if started.elapsed() < Duration::from_millis(45) {
        assert!(!events.contains(&"window_key:escape".to_string()));
    }

    assert_eq!(wait_for_escape_count(&provider, 1), 1);
}

#[test]
fn codex_reasoning_effort_repeat_turn_cancels_previous_auto_dismiss() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select effort".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls_with_delay(Duration::from_millis(160));
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();

    std::thread::sleep(Duration::from_millis(50));
    let turn2_started = std::time::Instant::now();
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();

    std::thread::sleep(Duration::from_millis(130));
    if turn2_started.elapsed() < Duration::from_millis(145) {
        let escape_count = provider
            .events()
            .iter()
            .filter(|e| *e == "window_key:escape")
            .count();
        assert_eq!(
            escape_count, 0,
            "turn 1 auto-dismiss must be cancelled by turn 2"
        );
    }

    assert_eq!(
        wait_for_escape_count(&provider, 1),
        1,
        "turn 2 auto-dismiss must fire once"
    );
}

#[test]
fn codex_reasoning_effort_no_op_when_popover_already_closed() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select model".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls_with_delay(Duration::from_millis(60));
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();

    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .retain(|c| c.role != "AXMenuItem");

    std::thread::sleep(Duration::from_millis(100));
    assert!(
        !provider.events().contains(&"window_key:escape".to_string()),
        "auto-dismiss must not send Escape if popover was already closed"
    );
}

#[test]
fn codex_reasoning_fails_closed_when_trigger_missing_or_ambiguous() {
    let provider = Provider::codex();
    let controls = provider.controls();
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap_err();
    assert_eq!(err, "blocked:reasoning_control_unavailable");

    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "o1 High".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 11,
            role: "AXPopUpButton".into(),
            label: "o3-mini Medium".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap_err();
    assert_eq!(err, "blocked:reasoning_control_unavailable");
}

#[test]
fn codex_toggle_fast_mode_flips_label_and_schedules_auto_dismiss() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "GPT-4o Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls_with_delay(Duration::from_millis(60));
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:GPT-4o Standard".to_string()));
    assert!(events.contains(&"press:Enable fast mode".to_string()));

    assert_eq!(wait_for_escape_count(&provider, 1), 1);
}

#[test]
fn codex_toggle_fast_mode_missing_item_closes_popover_and_fails() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().include_fast_mode = false;
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Auto Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls();
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
        .unwrap_err();
    assert_eq!(err, "blocked:fast_mode_unavailable");
    assert!(provider.events().contains(&"window_key:escape".to_string()));
}

#[test]
fn codex_targeted_scroll_without_ax_scroll_area_succeeds_and_rejects_sidebar() {
    let provider = Provider::codex();
    let controls = provider.controls();

    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: -4,
            jump_to_bottom: false,
            sidebar: false,
        })
        .unwrap();

    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: 4,
            jump_to_bottom: false,
            sidebar: false,
        })
        .unwrap();

    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: 120,
            jump_to_bottom: true,
            sidebar: false,
        })
        .unwrap();

    let err = controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.openai.codex".into(),
            delta_lines: 4,
            jump_to_bottom: false,
            sidebar: true,
        })
        .unwrap_err();
    assert_eq!(
        err,
        "blocked:target_scrollbar_or_bottom_control_unavailable"
    );
}

#[test]
fn codex_reasoning_prefers_explicit_effort_over_fallback_and_ignores_non_effort_controls() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().window.controls.extend([
        ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select effort".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 11,
            role: "AXPopUpButton".into(),
            label: "GPT-6 Astra".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 12,
            role: "AXPopUpButton".into(),
            label: "Codex Settings".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 13,
            role: "AXPopUpButton".into(),
            label: "Auto approve".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
    ]);
    let controls = provider.controls_with_delay(Duration::from_millis(60));
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:Select effort".to_string()));
    assert!(!events.contains(&"press:GPT-6 Astra".to_string()));
    assert!(!events.contains(&"press:Codex Settings".to_string()));
    assert!(!events.contains(&"press:Auto approve".to_string()));
}

#[test]
fn codex_reasoning_manually_opened_popover_does_not_schedule_auto_dismiss() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().window.controls.extend([
        ManagedControl {
            id: 1001,
            role: "AXMenuItem".into(),
            label: "Select model".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 1002,
            role: "AXMenuItem".into(),
            label: "Enable fast mode".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
    ]);
    let controls = provider.controls_with_delay(Duration::from_millis(60));
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();

    let events = provider.events();
    assert!(events.contains(&"window_key:arrow_left".to_string()));

    std::thread::sleep(Duration::from_millis(100));
    let events = provider.events();
    assert!(
        !events.contains(&"window_key:escape".to_string()),
        "manually opened popover must not send escape after auto-dismiss delay"
    );
}

#[test]
fn codex_toggle_fast_mode_unconfirmed_flip_fails_closed_and_closes_popover() {
    let provider = Provider::codex();
    provider.0.lock().unwrap().effect = PressEffect::NoChange;
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "o3-mini Medium".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let controls = provider.controls();
    let err = controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
        .unwrap_err();
    assert_eq!(err, "unconfirmed:fast_mode_toggle_readback");
    assert!(provider.events().contains(&"window_key:escape".to_string()));
}

#[test]
fn codex_fast_mode_requires_positive_readback_after_press() {
    for effect in [
        PressEffect::LoseTarget,
        PressEffect::LoseScope,
        PressEffect::Hide,
    ] {
        let provider = Provider::codex();
        {
            let mut state = provider.0.lock().unwrap();
            state.effect = effect;
            state.window.controls = vec![ManagedControl {
                id: 1002,
                role: "AXMenuItem".into(),
                label: "Enable fast mode".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            }];
        }
        let error = provider
            .controls()
            .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::ToggleFastMode)
            .unwrap_err();
        assert_eq!(error, "unconfirmed:fast_mode_toggle_readback");
        assert_eq!(
            provider.events(),
            vec!["capture:com.openai.codex", "press:Enable fast mode"]
        );
    }
}

#[test]
fn model_picker_navigation_keys_deliver_direct_window_keys_without_refocusing_composer() {
    for (bundle, adapter, trigger_label) in [
        (
            "com.google.antigravity",
            "antigravity",
            "Select model, current: Gemini 4 Carbon High",
        ),
        ("com.openai.codex", "codex", "GPT-5.4 Standard"),
        ("com.deepseek.dsh", "dsh-desktop", "DeepSeek-R1"),
    ] {
        let provider = Provider::with_target(bundle, "Dictate");
        provider
            .0
            .lock()
            .unwrap()
            .window
            .controls
            .push(ManagedControl {
                id: 50,
                role: "AXPopUpButton".into(),
                label: trigger_label.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            });
        let executor = LiveHostActionExecutor::with_managed_controls(
            RecordingOsDriver::new(true),
            provider.controls(),
        );
        for (command, expected_event) in [
            ("model-picker-prev", "window_key:arrow_up"),
            ("model-picker-next", "window_key:arrow_down"),
            ("model-picker-effort-right", "window_key:arrow_right"),
            ("model-picker-effort-left", "window_key:arrow_left"),
            ("model-picker-confirm", "window_key:return"),
            ("model-picker-cancel", "window_key:escape"),
        ] {
            let receipt = executor.execute(
                "Local Antigravity",
                "ENC_CW",
                &ResolvedHostAction::AgentCommand {
                    adapter: adapter.into(),
                    command: command.into(),
                },
            );
            assert_eq!(
                receipt.outcome, "executed",
                "{adapter}/{command}: {}",
                receipt.detail
            );
            assert!(
                provider.events().iter().any(|ev| ev == expected_event),
                "missing {expected_event} in {:?}",
                provider.events()
            );
        }
        assert!(
            !provider.events().iter().any(|ev| ev.starts_with("focus:")),
            "popup navigation must never refocus composer for {adapter}: {:?}",
            provider.events()
        );
    }
}

#[test]
fn model_picker_open_supports_antigravity_codex_and_dsh_with_ax_fallbacks() {
    let ag_provider = Provider::with_target("com.google.antigravity", "Start dictation");
    let ag_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_provider.controls(),
    );
    for cmd in ["model", "model-picker-open"] {
        let receipt = ag_executor.execute(
            "Local Antigravity",
            "ENC_CLK",
            &ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: cmd.into(),
            },
        );
        assert_eq!(receipt.outcome, "executed", "{cmd}: {}", receipt.detail);
    }
    assert_eq!(
        ag_provider
            .events()
            .iter()
            .filter(|ev| ev.as_str() == "targeted_shortcut")
            .count(),
        2
    );

    let codex_provider = Provider::codex();
    let codex_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex_provider.controls(),
    );
    let codex_receipt = codex_executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(codex_receipt.outcome, "executed");
    assert!(codex_provider
        .events()
        .contains(&"window_key:control+shift:2e".to_string()));
    assert!(!codex_provider
        .events()
        .iter()
        .any(|ev| ev.starts_with("focus:")));

    let codex_ax_provider = Provider::codex();
    {
        let mut st = codex_ax_provider.0.lock().unwrap();
        st.window_key_error = Some("blocked:window_key_unavailable".into());
        st.window.controls.push(ManagedControl {
            id: 20,
            role: "AXPopUpButton".into(),
            label: "GPT-5.4 Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }
    let codex_ax_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex_ax_provider.controls(),
    );
    let codex_ax_receipt = codex_ax_executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(codex_ax_receipt.outcome, "executed");
    assert!(codex_ax_provider
        .events()
        .contains(&"press:GPT-5.4 Standard".to_string()));
    assert!(codex_ax_provider
        .events()
        .contains(&"press:Select model".to_string()));

    let dsh_provider = Provider::dsh();
    dsh_provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 30,
            role: "AXPopUpButton".into(),
            label: "DeepSeek-R1".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let dsh_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        dsh_provider.controls(),
    );
    let dsh_receipt = dsh_executor.execute(
        "Local DeepSeek",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "model".into(),
        },
    );
    assert_eq!(dsh_receipt.outcome, "executed");
    assert!(dsh_provider
        .events()
        .contains(&"press:DeepSeek-R1".to_string()));
    assert!(!dsh_provider
        .events()
        .iter()
        .any(|ev| ev.starts_with("focus:")));

    let dsh_fallback_provider = Provider::dsh();
    let dsh_fallback_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        dsh_fallback_provider.controls(),
    );
    let dsh_fallback_receipt = dsh_fallback_executor.execute(
        "Local DeepSeek",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "dsh-desktop".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(dsh_fallback_receipt.outcome, "executed");
    assert!(dsh_fallback_provider
        .events()
        .contains(&"targeted_shortcut".to_string()));
}

#[test]
fn host_search_command_resolves_to_active_agent_and_posts_cmd_k() {
    use mi_macos::executor::{RecordedOsEvent, RecordingOsDriver};

    let rec_driver = RecordingOsDriver::new(true);
    let provider = Provider::antigravity();
    let executor =
        LiveHostActionExecutor::with_managed_controls(rec_driver.clone(), provider.controls());

    let receipt_ag = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "search".into(),
        },
    );
    assert_eq!(receipt_ag.outcome, "executed");
    assert!(provider.events().contains(&"targeted_shortcut".into()));
    assert_eq!(
        rec_driver.events(),
        [RecordedOsEvent::CheckAccessibilityTrusted]
    );

    let receipt_codex = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "search".into(),
        },
    );
    assert_eq!(receipt_codex.outcome, "executed");
    let events = rec_driver.events();
    assert!(events.iter().any(|ev| matches!(
        ev,
        RecordedOsEvent::OpenApplication(bundle) if bundle == "com.openai.codex"
    )));
    assert!(events.iter().any(|ev| matches!(
        ev,
        RecordedOsEvent::PostKeyShortcut {
            key_code: 0x28,
            modifiers,
            key_down: true,
        } if modifiers == &["command".to_string()]
    )));
}

#[test]
fn antigravity_direct_step_activates_window_presses_select_model_and_steps_without_focusing_composer(
) {
    let provider = Provider::with_target("com.google.antigravity", "Start dictation");
    let trigger_label = "Select model, current: Gemini 4 Carbon High";
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 40,
            role: "AXPopUpButton".into(),
            label: trigger_label.into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );

    let first_turn = executor.execute(
        "Local Antigravity",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(first_turn.outcome, "executed");
    assert_eq!(first_turn.detail, "antigravity/model-picker-next");
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "activate_window",
            &format!("press:{trigger_label}"),
            "window_key:arrow_down",
        ]
    );
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(true)
    );

    let second_turn = executor.execute(
        "Local Antigravity",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(second_turn.outcome, "executed");
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "activate_window",
            &format!("press:{trigger_label}"),
            "window_key:arrow_down",
            "capture:com.google.antigravity",
            "window_key:arrow_down",
        ]
    );

    let idempotent_open = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(idempotent_open.outcome, "executed");
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|ev| ev.starts_with("press:"))
            .count(),
        1
    );
    assert!(!provider.events().iter().any(|ev| ev.starts_with("focus:")));

    {
        let mut st = provider.0.lock().unwrap();
        st.window.controls[2].expanded = Some(false);
        st.effect = PressEffect::NoChange;
    }
    let unconfirmed_step = executor.execute(
        "Local Antigravity",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(unconfirmed_step.outcome, "failed");
    assert_eq!(
        unconfirmed_step.detail,
        "unconfirmed:model_picker_open_readback"
    );
}

#[test]
fn external_popup_dismissal_reopens_on_next_step_and_confirm_reopens_without_sending_return() {
    let provider = Provider::with_target("com.google.antigravity", "Start dictation");
    let trigger_label = "Select model, current: Gemini 4 Carbon High";
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 41,
            role: "AXPopUpButton".into(),
            label: trigger_label.into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );

    let open = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(open.outcome, "executed");
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(true)
    );

    provider.0.lock().unwrap().window.controls[2].expanded = Some(false);
    provider.0.lock().unwrap().events.clear();

    let step_after_dismiss = executor.execute(
        "Local Antigravity",
        "ENC_CC",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-prev".into(),
        },
    );
    assert_eq!(step_after_dismiss.outcome, "executed");
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "activate_window",
            &format!("press:{trigger_label}"),
            "window_key:arrow_up",
        ]
    );

    provider.0.lock().unwrap().window.controls[2].expanded = Some(false);
    provider.0.lock().unwrap().events.clear();

    let confirm_when_closed = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(confirm_when_closed.outcome, "executed");
    assert_eq!(
        confirm_when_closed.detail,
        "antigravity/model-picker-already-closed"
    );
    assert_eq!(provider.events(), vec!["capture:com.google.antigravity"]);
    assert!(!provider.events().contains(&"window_key:return".to_string()));
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(false)
    );

    provider.0.lock().unwrap().window.controls[2].expanded = Some(true);
    provider.0.lock().unwrap().events.clear();
    let confirm_when_open = executor.execute(
        "Local Antigravity",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(confirm_when_open.outcome, "executed");
    assert_eq!(confirm_when_open.detail, "antigravity/model-picker-confirm");
    assert_eq!(
        provider.events(),
        vec!["capture:com.google.antigravity", "window_key:return"]
    );

    let codex_provider = Provider::codex();
    codex_provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 42,
            role: "AXPopUpButton".into(),
            label: "GPT-5.4 Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let codex_executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex_provider.controls(),
    );
    let codex_closed = codex_executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(codex_closed.outcome, "executed");
    assert_eq!(codex_closed.detail, "codex/model-picker-already-closed");
    assert_eq!(codex_provider.events(), vec!["capture:com.openai.codex"]);
    assert!(!codex_provider
        .events()
        .contains(&"window_key:return".to_string()));
}

#[test]
fn search_navigation_commands_send_direct_window_keys_without_pressing_model_picker() {
    let provider = Provider::with_target("com.google.antigravity", "Start dictation");
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 45,
            role: "AXPopUpButton".into(),
            label: "Select model, current: Gemini 4 Carbon High".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );
    let simulated = SimulatedHostActionExecutor::new();

    for (command, expected_key) in [
        ("search-prev", "window_key:arrow_up"),
        ("search-next", "window_key:arrow_down"),
        ("search-confirm", "window_key:return"),
    ] {
        let action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: command.into(),
        };
        let sim_receipt = simulated.execute("Local Antigravity", "ENC_CW", &action);
        assert_eq!(sim_receipt.outcome, "simulated");
        assert_eq!(sim_receipt.detail, format!("antigravity/{command}"));

        provider.0.lock().unwrap().events.clear();
        let live_receipt = executor.execute("Local Antigravity", "ENC_CW", &action);
        assert_eq!(live_receipt.outcome, "executed");
        assert_eq!(live_receipt.detail, format!("antigravity/{command}"));
        assert_eq!(
            provider.events(),
            vec!["capture:com.google.antigravity", expected_key]
        );
    }
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(false)
    );
}

#[test]
fn codex_modal_focusing_composer_reopens_on_confirm_while_unfocused_composer_steps_and_confirms() {
    let provider = Provider::codex();
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 46,
            role: "AXPopUpButton".into(),
            label: "GPT-5.4 Standard".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        provider.controls(),
    );

    let open_receipt = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(open_receipt.outcome, "executed");
    assert!(provider
        .events()
        .contains(&"window_key:control+shift:2e".to_string()));
    assert_eq!(
        provider.0.lock().unwrap().window.controls[2].expanded,
        Some(false)
    );

    provider.0.lock().unwrap().events.clear();
    let step_receipt = executor.execute(
        "Local Codex",
        "ENC_CW",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-next".into(),
        },
    );
    assert_eq!(step_receipt.outcome, "executed");
    assert_eq!(
        provider.events(),
        vec!["capture:com.openai.codex", "window_key:arrow_down"]
    );

    provider.0.lock().unwrap().events.clear();
    let confirm_receipt = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(confirm_receipt.outcome, "executed");
    assert_eq!(confirm_receipt.detail, "codex/model-picker-confirm");
    assert_eq!(
        provider.events(),
        vec!["capture:com.openai.codex", "window_key:return"]
    );

    let reopen_receipt = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-open".into(),
        },
    );
    assert_eq!(reopen_receipt.outcome, "executed");

    {
        let mut st = provider.0.lock().unwrap();
        st.window.controls[1].focused = true;
        st.events.clear();
    }

    let guarded_confirm = executor.execute(
        "Local Codex",
        "ENC_CLK",
        &ResolvedHostAction::AgentCommand {
            adapter: "codex".into(),
            command: "model-picker-confirm".into(),
        },
    );
    assert_eq!(guarded_confirm.outcome, "executed");
    assert_eq!(guarded_confirm.detail, "codex/model-picker-already-closed");
    assert_eq!(provider.events(), vec!["capture:com.openai.codex"]);
    assert!(!provider.events().contains(&"window_key:return".to_string()));
}

#[test]
fn side_question_flow_opens_closed_side_panel_then_clicks_side_question_and_focuses_input() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXButton".into(),
                    label: "Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXButton".into(),
                    label: "New Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"activate_window".to_string()));
    assert!(events.contains(&"press:Toggle Side Panel".to_string()));
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_flow_clicks_new_tab_in_open_side_panel_then_clicks_side_question_and_focuses() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "New tab" {
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXButton".into(),
                    label: "Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXButton".into(),
                    label: "New Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"activate_window".to_string()));
    assert!(events.contains(&"press:New tab".to_string()));
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_returns_blocked_when_side_question_button_disabled_with_zero_press() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 20,
                role: "AXButton".into(),
                label: "Side Question".into(),
                enabled: false,
                pressable: false,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    let err = controls.open_side_question("antigravity").unwrap_err();
    assert_eq!(err, "blocked:side_question_unavailable");

    let events = provider.events();
    assert!(!events.iter().any(|ev| ev.starts_with("press:")));
}

#[test]
fn side_question_already_open_focuses_composer_directly() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 30,
                role: "AXButton".into(),
                label: "New Side Question".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 31,
                role: "AXTextArea".into(),
                label: "Side Question Input".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    let executor =
        LiveHostActionExecutor::with_managed_controls(RecordingOsDriver::default(), controls);
    assert!(executor
        .execute(
            "test",
            "button",
            &ResolvedHostAction::AgentCommand {
                adapter: "antigravity".into(),
                command: "side-question".into(),
            }
        )
        .succeeded());
    let events = provider.events();
    assert!(!events.iter().any(|ev| ev.starts_with("press:")));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_flow_presses_toggle_side_panel_only_once_during_delayed_expansion() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.side_panel_delay_reads = Some(2);
        state.after_press = Some(|fixture, label, _id| {
            if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXButton".into(),
                    label: "New Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert_eq!(
        events
            .iter()
            .filter(|ev| *ev == "press:Toggle Side Panel")
            .count(),
        1,
        "Toggle Side Panel must be pressed exactly once during delayed expansion"
    );
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_already_open_without_new_side_question_button_focuses_directly_with_zero_press() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 31,
                role: "AXTextArea".into(),
                label: "Side Question Input".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(!events.iter().any(|ev| ev.starts_with("press:")));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_collapsed_toggle_side_panel_precedes_unrelated_new_tab_button() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXButton".into(),
                    label: "Side Question".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Side Question" {
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let controls = provider.controls();
    controls.open_side_question("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"press:Toggle Side Panel".to_string()));
    assert!(!events.contains(&"press:New tab".to_string()));
    assert!(events.contains(&"press:Side Question".to_string()));
    assert!(events.contains(&"focus:31".to_string()));
}

#[test]
fn side_question_pre_press_read_error_preserves_blocked_prefix() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.after_capture = Some(|fixture| {
            fixture.read_pid = Some(999);
        });
    }

    let controls = provider.controls();
    let err = controls.open_side_question("antigravity").unwrap_err();
    assert!(
        err.starts_with("blocked:"),
        "pre-press read failure must stay blocked:*, got {err}"
    );
}

#[test]
fn focus_input_with_primary_and_unfocused_side_question_input_focuses_primary() {
    let provider = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = provider.0.lock().unwrap();
        state.window.controls = vec![
            ManagedControl {
                id: 3,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 31,
                role: "AXTextArea".into(),
                label: "Side Question Input".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
    }

    let controls = provider.controls();
    controls.focus_input("antigravity").unwrap();

    let events = provider.events();
    assert!(events.contains(&"focus:3".to_string()));
    assert!(!events.contains(&"focus:31".to_string()));
}

#[test]
fn subagent_picker_opens_steps_and_confirms_across_antigravity_dsh_and_codex() {
    let ag = Provider::with_target("com.google.antigravity", "开始听写");
    {
        let mut state = ag.0.lock().unwrap();
        state.window.controls.extend([
            ManagedControl {
                id: 50,
                role: "AXButton".into(),
                label: "Stop subagent".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 51,
                role: "AXPopUpButton".into(),
                label: "1 subagent".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
            ManagedControl {
                id: 52,
                role: "AXPopUpButton".into(),
                label: "2 subagents running".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
        ]);
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                if ctrl.role == "AXPopUpButton" {
                    ctrl.expanded = Some(true);
                }
            }
        });
    }
    let ag_exec =
        LiveHostActionExecutor::with_managed_controls(RecordingOsDriver::new(true), ag.controls());
    let r_open = ag_exec.execute(
        "antigravity",
        "logical-0",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent".into(),
        },
    );
    assert_eq!(r_open.outcome, "executed", "{r_open:?}");
    let r_next = ag_exec.execute(
        "antigravity",
        "logical-14",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent-next".into(),
        },
    );
    assert_eq!(r_next.outcome, "executed", "{r_next:?}");
    let r_confirm = ag_exec.execute(
        "antigravity",
        "logical-15",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent-confirm".into(),
        },
    );
    assert_eq!(r_confirm.outcome, "executed", "{r_confirm:?}");
    let ag_events = ag.events();
    assert!(ag_events.contains(&"press:2 subagents running".to_string()));
    assert!(!ag_events.contains(&"press:Stop subagent".to_string()));
    assert!(ag_events.contains(&"window_key:arrow_down".to_string()));
    assert!(ag_events.contains(&"window_key:return".to_string()));

    let dsh = Provider::dsh();
    {
        let mut state = dsh.0.lock().unwrap();
        state.window.controls.extend([
            ManagedControl {
                id: 60,
                role: "AXButton".into(),
                label: "在侧边栏打开".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 61,
                role: "AXButton".into(),
                label: "3 个子智能体".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ]);
    }
    let dsh_controls = dsh.controls();
    dsh_controls.open_subagent_picker("dsh-desktop").unwrap();
    dsh_controls
        .step_subagent_picker("dsh-desktop", 0x7D)
        .unwrap();
    assert_eq!(
        dsh_controls.confirm_subagent_picker("dsh-desktop").unwrap(),
        ModelPickerConfirmResult::Confirmed
    );
    let dsh_events = dsh.events();
    assert_eq!(
        dsh_events
            .iter()
            .filter(|e| *e == "press:3 个子智能体")
            .count(),
        1,
        "step_subagent_picker must not re-press AXButton while subagent dialog is active: {dsh_events:?}"
    );
    assert!(!dsh_events.contains(&"press:在侧边栏打开".to_string()));
    assert!(dsh_events.contains(&"window_key:arrow_down".to_string()));
    assert!(dsh_events.contains(&"window_key:return".to_string()));

    let codex = Provider::codex();
    let codex_controls = codex.controls();
    let err = codex_controls.open_subagent_picker("codex").unwrap_err();
    assert_eq!(err, "blocked:subagent_picker_unavailable");
    assert!(
        !codex.events().iter().any(|e| e.starts_with("press:")),
        "missing subagent picker must never press unrelated controls"
    );

    let ag_zero = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_zero.0.lock().unwrap();
        state.window.controls.extend([
            ManagedControl {
                id: 70,
                role: "AXCheckBox".into(),
                label: "Toggle Overview Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 71,
                role: "AXButton".into(),
                label: "Improvement Coding Worker Stop subagent".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ]);
    }
    let ag_zero_controls = ag_zero.controls();
    assert_eq!(
        ag_zero_controls
            .open_subagent_picker("antigravity")
            .unwrap_err(),
        "blocked:subagent_picker_unavailable"
    );
    assert!(
        !ag_zero.events().iter().any(|e| e.starts_with("press:")),
        "0-subagent conversation must never toggle Overview panel or press Stop subagent"
    );

    let ag_direct = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_direct.0.lock().unwrap();
        state.window.controls.push(ManagedControl {
            id: 80,
            role: "AXButton".into(),
            label: "Open Subagent: Code Quality Auditor & Release Engineer (DeepCoder)".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }
    let ag_direct_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_direct.controls(),
    );
    let r_direct = ag_direct_exec.execute(
        "antigravity",
        "logical-0",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent".into(),
        },
    );
    assert_eq!(r_direct.outcome, "executed");
    assert_eq!(r_direct.detail, "antigravity/subagent-opened-direct");
    let r_direct_confirm = ag_direct_exec.execute(
        "antigravity",
        "logical-15",
        &ResolvedHostAction::AgentCommand {
            adapter: "host".into(),
            command: "subagent-confirm".into(),
        },
    );
    assert_eq!(r_direct_confirm.outcome, "executed");
    assert_eq!(
        r_direct_confirm.detail,
        "antigravity/subagent-picker-already-closed"
    );
    assert!(
        !ag_direct
            .events()
            .contains(&"window_key:return".to_string()),
        "direct subagent button must never fire stray Return into composer"
    );

    let dsh_model = Provider::dsh();
    {
        let mut state = dsh_model.0.lock().unwrap();
        state.window.controls.push(ManagedControl {
            id: 90,
            role: "AXPopUpButton".into(),
            label: "选择模型，当前 DeepSeek-V4.1-Flash，推理等级 High".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                ctrl.expanded = Some(true);
            }
        });
    }
    dsh_model
        .controls()
        .open_model_picker("dsh-desktop")
        .unwrap();
    assert!(dsh_model
        .events()
        .contains(&"press:选择模型，当前 DeepSeek-V4.1-Flash，推理等级 High".to_string()));
}

#[test]
fn antigravity_side_panel_open_and_close_are_directional_idempotent_and_verified() {
    let ag = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 42,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                ctrl.expanded = Some(!ctrl.expanded.unwrap_or(false));
            }
        });
    }
    let exec =
        LiveHostActionExecutor::with_managed_controls(RecordingOsDriver::new(true), ag.controls());
    let open_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "open-side-panel".into(),
    };
    let close_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "close-side-panel".into(),
    };

    let press_events = || -> Vec<String> {
        ag.events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect()
    };

    let r_close_noop = exec.execute("antigravity", "AG18", &close_cmd);
    assert_eq!(r_close_noop.outcome, "executed", "{r_close_noop:?}");
    assert!(press_events().is_empty());

    let r_open = exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_open.outcome, "executed", "{r_open:?}");
    assert_eq!(press_events(), vec!["press:Toggle Side Panel".to_string()]);

    let r_open_noop = exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_open_noop.outcome, "executed", "{r_open_noop:?}");
    assert_eq!(press_events().len(), 1);

    let r_close = exec.execute("antigravity", "AG18", &close_cmd);
    assert_eq!(r_close.outcome, "executed", "{r_close:?}");
    assert_eq!(press_events().len(), 2);

    let ag_unknown = Provider::with_target("com.google.antigravity", "Record voice memo");
    ag_unknown
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 43,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let unknown_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_unknown.controls(),
    );
    let r_unknown = unknown_exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_unknown.outcome, "blocked", "{r_unknown:?}");
    assert_eq!(r_unknown.detail, "blocked:side_panel_state_unknown");
    assert!(!ag_unknown.events().iter().any(|e| e.starts_with("press:")));

    let ag_stuck = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_stuck.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 44,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    }
    let stuck_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ManagedAxControls::with_readback_timeout(
            ag_stuck.clone(),
            std::time::Duration::from_millis(30),
        ),
    );
    let r_stuck = stuck_exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_stuck.outcome, "failed", "{r_stuck:?}");
    assert_eq!(r_stuck.detail, "unconfirmed:side_panel_open");

    let ag_replaced = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag_replaced.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 45,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            fixture.window.controls.retain(|c| c.id != id);
            fixture.window.controls.push(ManagedControl {
                id: 145,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            });
        });
    }
    let replaced_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ag_replaced.controls(),
    );
    let r_replaced = replaced_exec.execute("antigravity", "AG16", &open_cmd);
    assert_eq!(r_replaced.outcome, "executed", "{r_replaced:?}");
}

#[test]
fn antigravity_browser_opens_closed_side_panel_then_clicks_browser_and_confirms_address_bar() {
    let ag = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXTextField".into(),
                    label: "Search for content to open".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: true,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 21,
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 20 && c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    let exec =
        LiveHostActionExecutor::with_managed_controls(RecordingOsDriver::new(true), ag.controls());
    let cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "browser".into(),
    };
    let receipt = exec.execute("antigravity", "AG08", &cmd);
    assert_eq!(receipt.outcome, "executed", "{receipt:?}");
    assert_eq!(receipt.detail, "antigravity/browser");

    let events = ag.events();
    assert!(events.contains(&"activate_window".to_string()));
    assert_eq!(
        events
            .iter()
            .filter(|e| e.starts_with("press:"))
            .cloned()
            .collect::<Vec<_>>(),
        vec![
            "press:Toggle Side Panel".to_string(),
            "press:Browser".to_string(),
        ]
    );
}

#[test]
fn antigravity_browser_from_open_new_tab_clicks_browser_directly_without_toggling_panel() {
    let ag = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 20,
                role: "AXTextField".into(),
                label: "Search for content to open".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 21,
                role: "AXButton".into(),
                label: "Browser".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 20 && c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    ag.controls().open_browser("antigravity").unwrap();
    let presses: Vec<String> = ag
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(presses, vec!["press:Browser".to_string()]);
}

#[test]
fn antigravity_browser_clicks_new_tab_when_other_tab_active_and_confirms_toolbar_marker() {
    let ag = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "New tab" {
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXTextField".into(),
                    label: "Search for content to open".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: true,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 21,
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 20 && c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    ag.controls().open_browser("antigravity").unwrap();
    let presses: Vec<String> = ag
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        presses,
        vec!["press:New tab".to_string(), "press:Browser".to_string()]
    );
}

#[test]
fn antigravity_browser_already_open_is_idempotent_and_collapsed_panel_reopens_without_new_tab() {
    let open = Provider::with_target("com.google.antigravity", "Record voice memo");
    open.0.lock().unwrap().window.controls = vec![
        ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(true),
        },
        ManagedControl {
            id: 30,
            role: "AXComboBox".into(),
            label: "Address bar".into(),
            enabled: true,
            pressable: false,
            editable: true,
            focused: false,
            expanded: None,
        },
    ];
    open.controls().open_browser("antigravity").unwrap();
    assert!(!open.events().iter().any(|e| e.starts_with("press:")));

    let collapsed = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = collapsed.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
            ManagedControl {
                id: 30,
                role: "AXComboBox".into(),
                label: "Address bar".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
            }
        });
    }
    collapsed.controls().open_browser("antigravity").unwrap();
    let presses: Vec<String> = collapsed
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(presses, vec!["press:Toggle Side Panel".to_string()]);
}

#[test]
fn antigravity_browser_clears_new_tab_search_and_does_not_click_new_tab_during_mount_race() {
    let with_query = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = with_query.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 20,
                role: "AXTextField".into(),
                label: "Search for content to open".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 22,
                role: "AXButton".into(),
                label: "Clear search".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Clear search" {
                fixture.window.controls.retain(|c| c.id != 22);
                fixture.window.controls.push(ManagedControl {
                    id: 21,
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 20 && c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    with_query.controls().open_browser("antigravity").unwrap();
    let presses: Vec<String> = with_query
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        presses,
        vec![
            "press:Clear search".to_string(),
            "press:Browser".to_string()
        ]
    );

    let race = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = race.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 20,
                role: "AXTextField".into(),
                label: "Search for content to open".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 21,
                role: "AXButton".into(),
                label: "Browser".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 20 && c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 11,
                    role: "AXButton".into(),
                    label: "New tab".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    let race_bg = race.clone();
    std::thread::spawn(move || loop {
        let pressed = race_bg.events().iter().any(|e| e == "press:Browser");
        if pressed {
            std::thread::sleep(Duration::from_millis(60));
            race_bg
                .0
                .lock()
                .unwrap()
                .window
                .controls
                .push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    });
    race.controls().open_browser("antigravity").unwrap();
    let race_presses: Vec<String> = race
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        race_presses,
        vec!["press:Browser".to_string()],
        "must never press New tab while waiting for Browser pane to mount"
    );
}

#[test]
fn antigravity_browser_preview_fallback_and_fail_closed_boundaries() {
    let preview_ok = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = preview_ok.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 20,
                role: "AXTextField".into(),
                label: "Search for content to open".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 25,
                role: "AXButton".into(),
                label: "Preview".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Preview" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    preview_ok.controls().open_browser("antigravity").unwrap();
    assert_eq!(
        preview_ok
            .events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect::<Vec<_>>(),
        vec!["press:Preview".to_string()]
    );

    let stray_preview = Provider::with_target("com.google.antigravity", "Record voice memo");
    stray_preview.0.lock().unwrap().window.controls = vec![ManagedControl {
        id: 25,
        role: "AXButton".into(),
        label: "Preview".into(),
        enabled: true,
        pressable: true,
        editable: false,
        focused: false,
        expanded: None,
    }];
    let err =
        ManagedAxControls::with_readback_timeout(stray_preview.clone(), Duration::from_millis(20))
            .open_browser("antigravity")
            .unwrap_err();
    assert_eq!(err, "blocked:browser_control_not_found");
    assert!(!stray_preview
        .events()
        .iter()
        .any(|e| e.starts_with("press:")));

    let disabled = Provider::with_target("com.google.antigravity", "Record voice memo");
    disabled.0.lock().unwrap().window.controls = vec![
        ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(true),
        },
        ManagedControl {
            id: 21,
            role: "AXButton".into(),
            label: "Browser".into(),
            enabled: false,
            pressable: false,
            editable: false,
            focused: false,
            expanded: None,
        },
    ];
    assert_eq!(
        disabled.controls().open_browser("antigravity").unwrap_err(),
        "blocked:browser_unavailable"
    );
    assert!(!disabled.events().iter().any(|e| e.starts_with("press:")));

    let stuck = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = stuck.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 21,
                role: "AXButton".into(),
                label: "Browser".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
    }
    let stuck_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ManagedAxControls::with_readback_timeout(stuck.clone(), Duration::from_millis(20)),
    );
    let cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "browser".into(),
    };
    let r_stuck = stuck_exec.execute("antigravity", "AG08", &cmd);
    assert_eq!(r_stuck.outcome, "failed", "{r_stuck:?}");
    assert_eq!(r_stuck.detail, "unconfirmed:browser_open");

    assert_eq!(
        Provider::codex()
            .controls()
            .open_browser("codex")
            .unwrap_err(),
        "blocked:unsupported_browser_adapter"
    );

    let untrusted = Provider::with_target("com.google.antigravity", "Record voice memo");
    let untrusted_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(false),
        untrusted.controls(),
    );
    let r_untrusted = untrusted_exec.execute("antigravity", "AG08", &cmd);
    assert_eq!(r_untrusted.outcome, "blocked", "{r_untrusted:?}");
    assert_eq!(r_untrusted.detail, "accessibility_untrusted");
    assert!(untrusted.events().is_empty());
}

#[test]
fn antigravity_browser_three_step_collapsed_other_tab_to_new_tab_to_browser_and_target_validation()
{
    let ag = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = ag.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 11,
                    role: "AXButton".into(),
                    label: "New tab".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "New tab" {
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXTextField".into(),
                    label: "Search for content to open".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: true,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 21,
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 20 && c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }

    ag.controls().open_browser("antigravity").unwrap();
    let presses: Vec<String> = ag
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        presses,
        vec![
            "press:Toggle Side Panel".to_string(),
            "press:New tab".to_string(),
            "press:Browser".to_string(),
        ]
    );

    let wrong_bundle = Provider::with_target("com.other.app", "Record voice memo");
    let err = wrong_bundle
        .controls()
        .open_browser("antigravity")
        .unwrap_err();
    assert!(
        err.starts_with("blocked:"),
        "wrong bundle must be blocked, got {err}"
    );
    assert!(
        !wrong_bundle
            .events()
            .iter()
            .any(|e| e == "activate_window" || e.starts_with("press:")),
        "must not activate or press mismatched target window: {:?}",
        wrong_bundle.events()
    );

    let post_fail = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = post_fail.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 21,
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                fixture.effect = PressEffect::LoseTarget;
            }
        });
    }
    let err =
        ManagedAxControls::with_readback_timeout(post_fail.clone(), Duration::from_millis(20))
            .open_browser("antigravity")
            .unwrap_err();
    assert!(
        err.starts_with("unconfirmed:"),
        "failure after mutating Side Panel must report unconfirmed, got {err}"
    );
}

#[test]
fn antigravity_browser_post_mutation_unavailable_controls_report_unconfirmed_not_blocked() {
    let make_btn =
        |id: u64, label: &str, enabled: bool, pressable: bool, expanded: Option<bool>| {
            ManagedControl {
                id,
                role: "AXButton".into(),
                label: label.into(),
                enabled,
                pressable,
                editable: false,
                focused: false,
                expanded,
            }
        };

    let disabled_browser = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = disabled_browser.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![make_btn(10, "Toggle Side Panel", true, true, Some(false))];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                fixture.window.controls[0].expanded = Some(true);
                fixture.window.controls.push(ManagedControl {
                    id: 21,
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: false,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    let exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        disabled_browser.controls(),
    );
    let cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "browser".into(),
    };
    let receipt = exec.execute("antigravity", "AG08", &cmd);
    assert_eq!(receipt.outcome, "failed", "{receipt:?}");
    assert_eq!(receipt.detail, "unconfirmed:blocked:browser_unavailable");

    let disabled_preview = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = disabled_preview.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![make_btn(10, "Toggle Side Panel", true, true, Some(false))];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                fixture.window.controls[0].expanded = Some(true);
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXTextField".into(),
                    label: "Search for content to open".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: true,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 25,
                    role: "AXButton".into(),
                    label: "Preview".into(),
                    enabled: true,
                    pressable: false,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    assert_eq!(
        disabled_preview
            .controls()
            .open_browser("antigravity")
            .unwrap_err(),
        "unconfirmed:blocked:browser_unavailable"
    );

    let disabled_new_tab = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = disabled_new_tab.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![make_btn(10, "Toggle Side Panel", true, true, Some(false))];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                fixture.window.controls[0].expanded = Some(true);
                fixture.window.controls.push(ManagedControl {
                    id: 11,
                    role: "AXButton".into(),
                    label: "New tab".into(),
                    enabled: false,
                    pressable: false,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    assert_eq!(
        disabled_new_tab
            .controls()
            .open_browser("antigravity")
            .unwrap_err(),
        "unconfirmed:blocked:browser_unavailable"
    );

    let disabled_collapsed_toggle =
        Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = disabled_collapsed_toggle.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            make_btn(10, "Toggle Side Panel", true, true, Some(true)),
            make_btn(11, "New tab", true, true, None),
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "New tab" {
                fixture.window.controls.retain(|c| c.id != 11);
                fixture.window.controls[0].expanded = Some(false);
                fixture.window.controls[0].enabled = false;
            }
        });
    }
    assert_eq!(
        disabled_collapsed_toggle
            .controls()
            .open_browser("antigravity")
            .unwrap_err(),
        "unconfirmed:blocked:browser_unavailable"
    );

    let stuck_collapsed_toggle =
        Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = stuck_collapsed_toggle.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![make_btn(10, "Toggle Side Panel", true, true, Some(false))];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                fixture.window.controls[0].enabled = false;
            }
        });
    }
    let stuck_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ManagedAxControls::with_readback_timeout(
            stuck_collapsed_toggle.clone(),
            Duration::from_millis(30),
        ),
    );
    let stuck_receipt = stuck_exec.execute("antigravity", "AG08", &cmd);
    assert_eq!(stuck_receipt.outcome, "failed", "{stuck_receipt:?}");
    assert_eq!(stuck_receipt.detail, "unconfirmed:browser_open");

    let disabled_fallback_toggle =
        Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = disabled_fallback_toggle.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            make_btn(10, "Toggle Side Panel", true, true, None),
            make_btn(11, "New tab", true, true, None),
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "New tab" {
                fixture.window.controls.retain(|c| c.id != 11);
                fixture.window.controls[0].enabled = false;
            }
        });
    }
    assert_eq!(
        disabled_fallback_toggle
            .controls()
            .open_browser("antigravity")
            .unwrap_err(),
        "unconfirmed:blocked:browser_unavailable"
    );

    for pre_controls in [
        vec![make_btn(10, "Toggle Side Panel", false, true, Some(false))],
        vec![make_btn(10, "Toggle Side Panel", true, false, None)],
        vec![
            make_btn(10, "Toggle Side Panel", true, true, Some(true)),
            make_btn(11, "New tab", false, false, None),
        ],
    ] {
        let pre = Provider::with_target("com.google.antigravity", "Record voice memo");
        pre.0.lock().unwrap().window.controls = pre_controls;
        assert_eq!(
            pre.controls().open_browser("antigravity").unwrap_err(),
            "blocked:browser_unavailable"
        );
        assert!(
            !pre.events().iter().any(|e| e.starts_with("press:")),
            "pre-mutation unavailable control must never press"
        );
    }
}

#[test]
fn antigravity_browser_pre_mutation_fails_fast_while_preserving_post_mutation_deadline() {
    let home_page = Provider::with_target("com.google.antigravity", "Record voice memo");
    let started = std::time::Instant::now();
    let err = ManagedAxControls::new(home_page.clone())
        .open_browser("antigravity")
        .unwrap_err();
    let elapsed = started.elapsed();
    assert_eq!(err, "blocked:browser_control_not_found");
    assert!(
        !home_page.events().iter().any(|e| e.starts_with("press:")),
        "Home/New Conversation page must perform zero presses"
    );
    assert!(
        elapsed < Duration::from_millis(1200),
        "pre-mutation discovery should fail fast (~250ms), not wait 3500ms; elapsed={elapsed:?}"
    );

    let delayed_mount = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = delayed_mount.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 21,
                role: "AXButton".into(),
                label: "Browser".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 21);
            }
        });
    }
    let bg = delayed_mount.clone();
    let mount_thread = std::thread::spawn(move || loop {
        if bg.events().iter().any(|e| e == "press:Browser") {
            std::thread::sleep(Duration::from_millis(400));
            bg.0.lock().unwrap().window.controls.push(ManagedControl {
                id: 30,
                role: "AXComboBox".into(),
                label: "Address bar".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            });
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    });
    ManagedAxControls::new(delayed_mount.clone())
        .open_browser("antigravity")
        .expect("post-mutation readback must exceed the 250ms pre-mutation discovery window");
    mount_thread.join().unwrap();
    let presses: Vec<String> = delayed_mount
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(presses, vec!["press:Browser".to_string()]);
}

#[test]
fn antigravity_browser_waits_through_transient_mid_animation_disable_on_already_pressed_controls() {
    let animating_panel = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = animating_panel.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "Toggle Side Panel" {
                fixture.window.controls[0].enabled = false;
            } else if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    let bg_panel = animating_panel.clone();
    let panel_thread = std::thread::spawn(move || loop {
        if bg_panel
            .events()
            .iter()
            .any(|e| e == "press:Toggle Side Panel")
        {
            std::thread::sleep(Duration::from_millis(60));
            let mut st = bg_panel.0.lock().unwrap();
            st.window.controls[0].enabled = true;
            st.window.controls[0].expanded = Some(true);
            st.window.controls.push(ManagedControl {
                id: 21,
                role: "AXButton".into(),
                label: "Browser".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    });
    animating_panel
        .controls()
        .open_browser("antigravity")
        .expect("already-pressed Toggle Side Panel disabling mid-animation must recover");
    panel_thread.join().unwrap();
    let panel_presses: Vec<String> = animating_panel
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        panel_presses,
        vec![
            "press:Toggle Side Panel".to_string(),
            "press:Browser".to_string(),
        ]
    );

    let animating_new_tab = Provider::with_target("com.google.antigravity", "Record voice memo");
    {
        let mut state = animating_new_tab.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "New tab" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 11) {
                    btn.enabled = false;
                }
            } else if label == "Browser" {
                fixture.window.controls.retain(|c| c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 31,
                    role: "AXButton".into(),
                    label: "Open in external browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    let bg_new_tab = animating_new_tab.clone();
    let new_tab_thread = std::thread::spawn(move || loop {
        if bg_new_tab.events().iter().any(|e| e == "press:New tab") {
            std::thread::sleep(Duration::from_millis(60));
            let mut st = bg_new_tab.0.lock().unwrap();
            st.window.controls.push(ManagedControl {
                id: 21,
                role: "AXButton".into(),
                label: "Browser".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    });
    animating_new_tab
        .controls()
        .open_browser("antigravity")
        .expect("already-pressed New tab disabling while mounting must recover");
    new_tab_thread.join().unwrap();
    let new_tab_presses: Vec<String> = animating_new_tab
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        new_tab_presses,
        vec!["press:New tab".to_string(), "press:Browser".to_string()]
    );
}

#[test]
fn mouse_stopped_dictation_with_changed_window_title_recovers_on_toggle_submit_and_cleanup() {
    let toggle_provider = Provider::antigravity();
    toggle_provider.0.lock().unwrap().window.identity.title = "Conversation A".into();
    let toggle_controls = toggle_provider.controls();
    assert_eq!(
        toggle_controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording)
    );
    {
        let mut state = toggle_provider.0.lock().unwrap();
        state.window.controls[0].label = "Record voice memo".into();
        state.window.identity.title = "Conversation B".into();
    }
    assert_eq!(
        toggle_controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording),
        "foreground toggle must recover after mouse-stopped dictation and conversation title drift"
    );
    assert_eq!(
        toggle_controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Idle),
        "subsequent toggle must stop dictation cleanly in the updated conversation"
    );
    assert!(
        toggle_provider
            .0
            .lock()
            .unwrap()
            .retained_targets
            .is_empty(),
        "stopping after title-drift recovery must release all retained targets"
    );
    assert_eq!(
        toggle_provider
            .events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect::<Vec<_>>(),
        vec![
            "press:Record voice memo".to_string(),
            "press:Record voice memo".to_string(),
            "press:Stop Recording".to_string(),
        ]
    );

    let submit_provider = Provider::antigravity();
    submit_provider.0.lock().unwrap().window.identity.title = "Conversation A".into();
    let submit_controls = submit_provider.controls();
    assert_eq!(
        submit_controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording)
    );
    {
        let mut state = submit_provider.0.lock().unwrap();
        state.window.controls[0].label = "Record voice memo".into();
        state.window.identity.title = "Conversation B".into();
    }
    assert_eq!(
        submit_controls.submit("antigravity", None),
        Ok(()),
        "foreground submit must recover after mouse-stopped dictation and conversation title drift"
    );
    assert!(
        submit_provider
            .0
            .lock()
            .unwrap()
            .retained_targets
            .is_empty(),
        "submit recovery must release retained dictation targets"
    );
    let submit_events = submit_provider.events();
    assert_eq!(
        submit_events
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        1,
        "submit recovery after mouse stop must not press dictation again: {submit_events:?}"
    );
    assert_eq!(
        submit_events.iter().filter(|e| *e == "submit").count(),
        1,
        "submit recovery must submit cleanly: {submit_events:?}"
    );

    let cleanup_provider = Provider::antigravity();
    cleanup_provider.0.lock().unwrap().window.identity.title = "Conversation A".into();
    let cleanup_controls = cleanup_provider.controls();
    assert_eq!(
        cleanup_controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording)
    );
    {
        let mut state = cleanup_provider.0.lock().unwrap();
        state.window.controls[0].label = "Record voice memo".into();
        state.window.identity.title = "Conversation B".into();
    }
    assert_eq!(
        cleanup_controls.stop_owned_dictations(),
        Ok(()),
        "background cleanup must recover when the same window is idle after conversation title drift"
    );
    assert!(
        cleanup_provider
            .0
            .lock()
            .unwrap()
            .retained_targets
            .is_empty(),
        "background cleanup recovery must release retained dictation targets"
    );
    assert_eq!(
        cleanup_provider
            .events()
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        1,
        "background cleanup recovery after mouse stop must not emit extra press events"
    );
}

#[test]
fn non_dictation_controls_ignore_uncleared_dictation_target_title_change() {
    let provider = Provider::antigravity();
    {
        let mut state = provider.0.lock().unwrap();
        state.window.identity.title = "Conversation A".into();
        state.window.controls.extend([
            ManagedControl {
                id: 40,
                role: "AXPopUpButton".into(),
                label: "Select model, current: Gemini 4 Carbon High".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
            ManagedControl {
                id: 42,
                role: "AXButton".into(),
                label: "Toggle Side Panel".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
            ManagedControl {
                id: 43,
                role: "AXButton".into(),
                label: "New tab".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ]);
        state.after_press = Some(|fixture, label, id| match label {
            "Toggle Side Panel" => {
                if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                    ctrl.expanded = Some(!ctrl.expanded.unwrap_or(false));
                }
            }
            "New tab" => {
                fixture.window.controls.push(ManagedControl {
                    id: 44,
                    role: "AXButton".into(),
                    label: "Browser".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
            "Browser" => {
                fixture.window.controls.retain(|c| c.id != 44);
                fixture.window.controls.push(ManagedControl {
                    id: 45,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
            _ => {}
        });
    }
    let controls = provider.controls();
    assert_eq!(
        controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording)
    );
    provider.0.lock().unwrap().window.identity.title = "Conversation B".into();

    assert_eq!(
        controls.step_model_picker("antigravity", 0x7D),
        Ok(()),
        "model picker stepping must not be blocked by uncleared dictation title drift"
    );
    assert_eq!(
        controls.set_side_panel_open("antigravity", true),
        Ok(()),
        "side panel open must not be blocked by uncleared dictation title drift"
    );
    assert_eq!(
        controls.open_browser("antigravity"),
        Ok(()),
        "browser open must not be blocked by uncleared dictation title drift"
    );
    let events = provider.events();
    assert!(events.contains(&"window_key:arrow_down".to_string()));
    assert!(events.contains(&"press:Toggle Side Panel".to_string()));
    assert!(events.contains(&"press:Browser".to_string()));
    assert!(
        !events.contains(&"press:Stop Recording".to_string()),
        "non-dictation controls must not press the active dictation control: {events:?}"
    );
}

#[test]
fn active_recording_with_changed_window_title_still_blocks_toggle_and_submit_without_press() {
    let provider = Provider::antigravity();
    provider.0.lock().unwrap().window.identity.title = "Conversation A".into();
    let controls = provider.controls();
    assert_eq!(
        controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording)
    );
    assert_eq!(
        provider.0.lock().unwrap().window.controls[0].label,
        "Stop Recording"
    );

    provider.0.lock().unwrap().window.identity.title = "Conversation B".into();

    assert_eq!(
        controls.toggle_dictation("antigravity"),
        Err("blocked:uncleared_dictation_target_changed".into())
    );
    assert_eq!(
        controls.submit("antigravity", None),
        Err("blocked:uncleared_dictation_target_changed".into())
    );
    let cleanup_err = controls
        .stop_owned_dictations()
        .expect_err("cleanup must fail closed while dictation is still actively recording under a changed title");
    assert!(
        cleanup_err.contains("dictation_target_changed"),
        "expected dictation_target_changed error, got {cleanup_err}"
    );
    let blocked_events = provider.events();
    assert_eq!(
        blocked_events
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        1,
        "active recording with changed title must not emit any new press events: {blocked_events:?}"
    );
    assert!(
        !blocked_events.iter().any(|e| e == "submit"),
        "active recording with changed title must never submit: {blocked_events:?}"
    );
    assert!(
        !provider.0.lock().unwrap().retained_targets.is_empty(),
        "active recording target must stay retained while still recording"
    );

    provider.0.lock().unwrap().window.controls[0].label = "Record voice memo".into();
    assert_eq!(
        controls.stop_owned_dictations(),
        Ok(()),
        "cleanup must succeed and clear the retained target once UI reports Idle"
    );
    assert!(
        provider.0.lock().unwrap().retained_targets.is_empty(),
        "cleanup after manual UI stop must release the retained target"
    );
    assert_eq!(
        provider
            .events()
            .iter()
            .filter(|e| e.starts_with("press:"))
            .count(),
        1,
        "cleanup after manual UI stop must not emit any new press events"
    );
}

#[test]
fn codex_finishing_or_missing_control_with_changed_title_stays_strictly_blocked() {
    for pending in ["Finishing dictation", "正在完成听写", ""] {
        let provider = Provider::codex();
        provider.0.lock().unwrap().window.identity.title = "Thread A".into();
        let controls = provider.controls();
        controls.start_dictation("codex").unwrap();
        {
            let mut state = provider.0.lock().unwrap();
            state.window.identity.title = "Thread B".into();
            if pending.is_empty() {
                state.window.controls.remove(0);
            } else {
                state.window.controls[0].label = pending.into();
                state.window.controls[0].enabled = false;
                state.window.controls[0].pressable = false;
            }
        }
        assert_eq!(
            controls.toggle_dictation("codex"),
            Err("blocked:uncleared_dictation_target_changed".into())
        );
        assert_eq!(
            controls.submit("codex", None),
            Err("blocked:uncleared_dictation_target_changed".into())
        );
        let cleanup_err = controls.stop_owned_dictations().expect_err(
            "cleanup must remain blocked while Codex dictation is finishing or missing",
        );
        assert!(
            cleanup_err.contains("dictation_target_changed"),
            "expected dictation_target_changed error, got {cleanup_err}"
        );
        let blocked_events = provider.events();
        assert_eq!(
            blocked_events
                .iter()
                .filter(|e| e.starts_with("press:"))
                .count(),
            1,
            "finishing or missing Codex control under changed title must not emit extra presses: {blocked_events:?}"
        );
        assert!(
            !blocked_events.iter().any(|e| e == "submit"),
            "finishing or missing Codex control under changed title must never submit: {blocked_events:?}"
        );
        assert_eq!(
            provider.0.lock().unwrap().retained_targets.len(),
            1,
            "retained dictation lease must remain held while state is not confirmed Idle"
        );

        {
            let mut state = provider.0.lock().unwrap();
            let idle_control = ManagedControl {
                id: 2,
                role: "AXCheckBox".into(),
                label: "Dictate".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            };
            if pending.is_empty() {
                state.window.controls.insert(0, idle_control);
            } else {
                state.window.controls[0] = idle_control;
            }
        }
        assert_eq!(
            controls.stop_owned_dictations(),
            Ok(()),
            "cleanup must release the stale lease once Codex reports Idle"
        );
        assert!(provider.0.lock().unwrap().retained_targets.is_empty());
        assert_eq!(
            provider
                .events()
                .iter()
                .filter(|e| e.starts_with("press:"))
                .count(),
            1
        );
    }
}

#[test]
fn active_model_picker_stays_active_when_window_title_changes_in_place() {
    let ag_provider = Provider::antigravity();
    {
        let mut state = ag_provider.0.lock().unwrap();
        state.window.identity.title = "Conversation A".into();
        state.window.controls.push(ManagedControl {
            id: 40,
            role: "AXButton".into(),
            label: "Select model".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }
    let ag_controls = ag_provider.controls();
    ag_controls.open_model_picker("antigravity").unwrap();
    ag_provider.0.lock().unwrap().window.identity.title = "Conversation B".into();
    ag_controls.step_model_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        ag_controls.confirm_model_picker("antigravity"),
        Ok(ModelPickerConfirmResult::Confirmed)
    );
    let ag_events = ag_provider.events();
    assert_eq!(
        ag_events
            .iter()
            .filter(|e| *e == "press:Select model")
            .count(),
        1,
        "in-place title drift must not re-open an already active Antigravity model picker: {ag_events:?}"
    );
    assert!(ag_events.contains(&"window_key:arrow_down".to_string()));
    assert!(ag_events.contains(&"window_key:return".to_string()));

    ag_controls.open_model_picker("antigravity").unwrap();
    ag_provider.0.lock().unwrap().window.identity.window_id = 2;
    ag_controls.step_model_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        ag_provider
            .events()
            .iter()
            .filter(|e| *e == "press:Select model")
            .count(),
        3,
        "switching to a different window container must not inherit the prior active picker target"
    );

    let codex_provider = Provider::codex();
    {
        let mut state = codex_provider.0.lock().unwrap();
        state.window.identity.title = "Thread A".into();
        state.window.controls.push(ManagedControl {
            id: 41,
            role: "AXPopUpButton".into(),
            label: "GPT-5".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
    }
    let codex_controls = codex_provider.controls();
    codex_controls.open_model_picker("codex").unwrap();
    codex_provider.0.lock().unwrap().window.identity.title = "Thread B".into();
    codex_controls.step_model_picker("codex", 0x7D).unwrap();
    assert_eq!(
        codex_controls.confirm_model_picker("codex"),
        Ok(ModelPickerConfirmResult::Confirmed),
        "in-place title drift must keep an active Codex model picker confirmable"
    );
    let codex_events = codex_provider.events();
    assert_eq!(
        codex_events
            .iter()
            .filter(|e| *e == "window_key:control+shift:2e")
            .count(),
        1,
        "in-place title drift must not re-send Ctrl+Shift+M on an active Codex picker: {codex_events:?}"
    );
    assert!(codex_events.contains(&"window_key:arrow_down".to_string()));
    assert!(codex_events.contains(&"window_key:return".to_string()));
}

#[test]
fn antigravity_chinese_dictation_toggle_starts_and_stops() {
    let provider = Provider::with_target("com.google.antigravity", "录制语音输入");
    let controls = provider.controls();
    assert_eq!(
        controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording)
    );
    assert_eq!(
        controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Idle)
    );
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "press:录制语音输入",
            "capture:com.google.antigravity",
            "press:停止录制",
        ]
    );
}

#[test]
fn antigravity_chinese_live_voice_toggles() {
    let provider = Provider::with_target("com.google.antigravity", "开启语音模式");
    let driver = RecordingOsDriver::new(true);
    let executor =
        LiveHostActionExecutor::with_managed_controls(driver.clone(), provider.controls());
    for _ in 0..2 {
        assert!(executor
            .execute(
                "test",
                "button",
                &ResolvedHostAction::AgentCommand {
                    adapter: "antigravity".into(),
                    command: "live-voice".into(),
                }
            )
            .succeeded());
    }
    assert_eq!(
        driver.events(),
        vec![RecordedOsEvent::CheckAccessibilityTrusted; 2]
    );
    assert_eq!(
        provider.events(),
        vec![
            "capture:com.google.antigravity",
            "press:开启语音模式",
            "capture:com.google.antigravity",
            "press:结束语音模式",
        ]
    );
}

#[test]
fn antigravity_chinese_model_picker_and_side_panel_and_browser_and_side_question() {
    let model_provider = Provider::with_target("com.google.antigravity", "录制语音输入");
    {
        let mut state = model_provider.0.lock().unwrap();
        state.window.controls.push(ManagedControl {
            id: 40,
            role: "AXButton".into(),
            label: "模型，当前：Gemini 4 Neon High".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
        state.window.controls.push(ManagedControl {
            id: 41,
            role: "AXButton".into(),
            label: "权限模式，当前：全自动放行 (Turbo)".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }
    let model_controls = model_provider.controls();
    model_controls.open_model_picker("antigravity").unwrap();
    model_controls
        .step_model_picker("antigravity", 0x7D)
        .unwrap();
    assert_eq!(
        model_controls.confirm_model_picker("antigravity"),
        Ok(ModelPickerConfirmResult::Confirmed)
    );
    assert!(model_provider
        .events()
        .contains(&"press:模型，当前：Gemini 4 Neon High".to_string()));

    let panel_provider = Provider::with_target("com.google.antigravity", "录制语音输入");
    {
        let mut state = panel_provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "切换侧边面板".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "切换侧边面板" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(!btn.expanded.unwrap_or(false));
                }
            }
        });
    }
    let panel_controls = panel_provider.controls();
    panel_controls
        .set_side_panel_open("antigravity", true)
        .unwrap();
    panel_controls
        .set_side_panel_open("antigravity", false)
        .unwrap();
    assert_eq!(
        panel_provider
            .events()
            .iter()
            .filter(|e| *e == "press:切换侧边面板")
            .count(),
        2
    );

    let browser_provider = Provider::with_target("com.google.antigravity", "录制语音输入");
    {
        let mut state = browser_provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![ManagedControl {
            id: 10,
            role: "AXButton".into(),
            label: "切换侧边面板".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        }];
        state.after_press = Some(|fixture, label, _id| {
            if label == "切换侧边面板" {
                if let Some(btn) = fixture.window.controls.iter_mut().find(|c| c.id == 10) {
                    btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 11,
                    role: "AXButton".into(),
                    label: "新标签页".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "新标签页" {
                fixture.window.controls.push(ManagedControl {
                    id: 20,
                    role: "AXTextField".into(),
                    label: "搜索要打开的内容".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: true,
                    expanded: None,
                });
                fixture.window.controls.push(ManagedControl {
                    id: 21,
                    role: "AXButton".into(),
                    label: "内置浏览器".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "内置浏览器" {
                fixture.window.controls.retain(|c| c.id != 20 && c.id != 21);
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXComboBox".into(),
                    label: "地址栏".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    browser_provider
        .controls()
        .open_browser("antigravity")
        .unwrap();
    let browser_events = browser_provider.events();
    assert!(browser_events.contains(&"press:切换侧边面板".to_string()));
    assert!(browser_events.contains(&"press:新标签页".to_string()));
    assert!(browser_events.contains(&"press:内置浏览器".to_string()));

    let side_question_provider = Provider::with_target("com.google.antigravity", "录制语音输入");
    {
        let mut state = side_question_provider.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls = vec![
            ManagedControl {
                id: 10,
                role: "AXButton".into(),
                label: "切换侧边面板".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(true),
            },
            ManagedControl {
                id: 20,
                role: "AXButton".into(),
                label: "旁路提问".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        state.after_press = Some(|fixture, label, _id| {
            if label == "旁路提问" {
                fixture.window.controls.retain(|c| c.id != 20);
                fixture.window.controls.push(ManagedControl {
                    id: 25,
                    role: "AXButton".into(),
                    label: "新建支线提问".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if label == "新建支线提问" {
                fixture.window.controls.push(ManagedControl {
                    id: 30,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                });
            }
        });
    }
    side_question_provider
        .controls()
        .open_side_question("antigravity")
        .unwrap();
    let sq_events = side_question_provider.events();
    assert!(sq_events.contains(&"press:旁路提问".to_string()));
    assert!(sq_events.contains(&"press:新建支线提问".to_string()));
    assert!(sq_events.contains(&"focus:30".to_string()));
}

#[derive(Clone, Default)]
struct GrokBotTestProvider(Arc<Mutex<GrokBotTestState>>);

struct GrokBotTestState {
    window: ManagedWindow,
    events: Vec<String>,
    retained_targets: Vec<ManagedWindowIdentity>,
    reads_until_idle: usize,
    idle_label: String,
    stop_label: String,
    finishing_label: String,
    send_label: String,
    voice_start_label: String,
    voice_end_label: String,
    reappear_voice_start_on_hangup: bool,
    freeze_on_send: bool,
    on_send_transitions_to_finishing: bool,
}

impl Default for GrokBotTestState {
    fn default() -> Self {
        Self {
            window: ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: "com.anysphere.sand".into(),
                    pid: 9205,
                    window_id: 77,
                    scope_id: 0,
                    title: "Grok Bot".into(),
                },
                controls: Vec::new(),
            },
            events: Vec::new(),
            retained_targets: Vec::new(),
            reads_until_idle: 0,
            idle_label: "Start voice input".into(),
            stop_label: "Stop dictation".into(),
            finishing_label: "Transcribing voice input…".into(),
            send_label: "Send message".into(),
            voice_start_label: "Start voice chat".into(),
            voice_end_label: "Hang up".into(),
            reappear_voice_start_on_hangup: true,
            freeze_on_send: false,
            on_send_transitions_to_finishing: true,
        }
    }
}

impl GrokBotTestProvider {
    fn new(
        idle: &str,
        stop: &str,
        finishing: &str,
        send: &str,
        voice_start: &str,
        voice_end: &str,
    ) -> Self {
        let mut st = GrokBotTestState {
            idle_label: idle.into(),
            stop_label: stop.into(),
            finishing_label: finishing.into(),
            send_label: send.into(),
            voice_start_label: voice_start.into(),
            voice_end_label: voice_end.into(),
            ..Default::default()
        };
        st.window.controls = vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: "Prompt".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: idle.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 3,
                role: "AXButton".into(),
                label: voice_start.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        Self(Arc::new(Mutex::new(st)))
    }

    fn controls(&self) -> ManagedAxControls<Self> {
        ManagedAxControls::with_readback_timeout(self.clone(), Duration::from_millis(160))
    }

    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().events.clone()
    }
}

impl ManagedAxProvider for GrokBotTestProvider {
    fn retain_target(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        st.retained_targets.push(target.clone());
        Ok(())
    }

    fn release_target(&mut self, target: &ManagedWindowIdentity) {
        let mut st = self.0.lock().unwrap();
        st.retained_targets.retain(|t| t != target);
    }

    fn capture(
        &mut self,
        bundle_id: &str,
        scope: CaptureScope,
        _: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let kind = if scope == CaptureScope::FullWindow {
            "capture_full_window"
        } else {
            "capture"
        };
        let mut st = self.0.lock().unwrap();
        st.events.push(format!("{kind}:{bundle_id}"));
        Ok(st.window.clone())
    }

    fn read(&mut self, _target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        let mut st = self.0.lock().unwrap();
        if st.reads_until_idle > 0 {
            st.reads_until_idle -= 1;
            if st.reads_until_idle == 0 {
                let idle_label = st.idle_label.clone();
                let send_label = st.send_label.clone();
                st.window.controls.retain(|c| c.id != 2 && c.id != 4);
                st.window.controls.push(ManagedControl {
                    id: 2,
                    role: "AXButton".into(),
                    label: idle_label,
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
                st.window.controls.push(ManagedControl {
                    id: 4,
                    role: "AXButton".into(),
                    label: send_label,
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        }
        Ok(st.window.clone())
    }

    fn press(&mut self, _target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        let label = st
            .window
            .controls
            .iter()
            .find(|c| c.id == control)
            .map(|c| c.label.clone())
            .ok_or_else(|| "blocked:ax_control_removed".to_string())?;
        st.events.push(format!("press:{label}"));
        if label == st.idle_label {
            let stop_label = st.stop_label.clone();
            let send_label = st.send_label.clone();
            st.window
                .controls
                .retain(|c| c.id != 2 && c.id != 3 && c.id != 4);
            st.window.controls.push(ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: stop_label,
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
            st.window.controls.push(ManagedControl {
                id: 4,
                role: "AXButton".into(),
                label: send_label,
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        } else if label == st.stop_label {
            let idle_label = st.idle_label.clone();
            st.window.controls.retain(|c| c.id != 2 && c.id != 4);
            st.window.controls.push(ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: idle_label,
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        } else if label == st.send_label {
            if !st.freeze_on_send {
                let was_recording = st.window.controls.iter().any(|c| c.label == st.stop_label);
                if was_recording && st.on_send_transitions_to_finishing {
                    let finishing_label = st.finishing_label.clone();
                    st.window.controls.retain(|c| c.id != 2 && c.id != 4);
                    st.window.controls.push(ManagedControl {
                        id: 2,
                        role: "AXGroup".into(),
                        label: finishing_label,
                        enabled: true,
                        pressable: false,
                        editable: false,
                        focused: false,
                        expanded: None,
                    });
                } else {
                    let idle_label = st.idle_label.clone();
                    st.window.controls.retain(|c| c.id != 2 && c.id != 4);
                    st.window.controls.push(ManagedControl {
                        id: 2,
                        role: "AXButton".into(),
                        label: idle_label,
                        enabled: true,
                        pressable: true,
                        editable: false,
                        focused: false,
                        expanded: None,
                    });
                }
            }
        } else if label == st.voice_start_label {
            let end_label = st.voice_end_label.clone();
            st.window.controls.retain(|c| c.id != 3);
            st.window.controls.push(ManagedControl {
                id: 5,
                role: "AXButton".into(),
                label: end_label,
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        } else if label == st.voice_end_label {
            let start_label = st.voice_start_label.clone();
            let reappear = st.reappear_voice_start_on_hangup;
            st.window.controls.retain(|c| c.id != 5);
            if reappear {
                st.window.controls.push(ManagedControl {
                    id: 3,
                    role: "AXButton".into(),
                    label: start_label,
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
        }
        Ok(())
    }

    fn focus(&mut self, _target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        st.events.push(format!("focus:{control}"));
        if let Some(c) = st.window.controls.iter_mut().find(|c| c.id == control) {
            c.focused = true;
        }
        Ok(())
    }

    fn scroll(
        &mut self,
        _target: &ManagedWindowIdentity,
        _request: &DialScrollRequest,
    ) -> Result<(), String> {
        Ok(())
    }

    fn shortcut(
        &mut self,
        _target: &ManagedWindowIdentity,
        _control: u64,
        _key: u16,
        _modifiers: &[String],
    ) -> Result<(), String> {
        Ok(())
    }

    fn insert_text(
        &mut self,
        _target: &ManagedWindowIdentity,
        _control: u64,
        text: &str,
    ) -> Result<(), String> {
        self.0.lock().unwrap().events.push(format!("insert:{text}"));
        Ok(())
    }

    fn submit(&mut self, _target: &ManagedWindowIdentity, _control: u64) -> Result<(), String> {
        self.0.lock().unwrap().events.push("submit".into());
        Ok(())
    }
}

#[test]
fn grokbot_toggle_dictation_supports_trilingual_labels_finishing_guard_and_owned_cleanup() {
    for (idle, stop, finishing, send, vstart, vend) in [
        (
            "Start voice input",
            "Stop dictation",
            "Transcribing voice input…",
            "Send message",
            "Start voice chat",
            "Hang up",
        ),
        (
            "开始语音输入",
            "停止听写",
            "正在转写语音输入…",
            "发送消息",
            "发起语音聊天",
            "挂断",
        ),
        (
            "開始語音輸入",
            "停止聽寫",
            "正在轉錄語音輸入…",
            "傳送訊息",
            "發起語音聊天",
            "掛斷",
        ),
    ] {
        let provider = GrokBotTestProvider::new(idle, stop, finishing, send, vstart, vend);
        let controls = provider.controls();
        assert_eq!(
            controls.toggle_dictation("grokbot").unwrap(),
            ObservedDictationState::Recording
        );
        assert_eq!(provider.0.lock().unwrap().retained_targets.len(), 1);
        assert_eq!(
            controls.toggle_dictation("grok-bot").unwrap(),
            ObservedDictationState::Idle
        );
        assert!(provider.0.lock().unwrap().retained_targets.is_empty());

        controls.start_dictation("grok_bot").unwrap();
        controls.stop_owned_dictations().unwrap();
        assert!(provider.0.lock().unwrap().retained_targets.is_empty());

        provider.0.lock().unwrap().window.controls = vec![ManagedControl {
            id: 2,
            role: "AXGroup".into(),
            label: finishing.into(),
            enabled: true,
            pressable: false,
            editable: false,
            focused: false,
            expanded: None,
        }];
        assert_eq!(
            controls.toggle_dictation("grokbot").unwrap_err(),
            "blocked:dictation_finishing"
        );
    }
}

#[test]
fn grokbot_submit_handles_recording_finishing_idle_and_timeout_lease_retention() {
    let provider = GrokBotTestProvider::new(
        "开始语音输入",
        "停止听写",
        "正在转写语音输入…",
        "发送消息",
        "发起语音聊天",
        "挂断",
    );
    let controls = provider.controls();
    controls.start_dictation("grokbot").unwrap();
    assert_eq!(provider.0.lock().unwrap().retained_targets.len(), 1);

    controls.submit("grokbot", None).unwrap();
    assert!(
        provider.0.lock().unwrap().retained_targets.is_empty(),
        "direct voice-send confirmation must release dictation lease"
    );
    let events = provider.events();
    assert_eq!(
        events.iter().filter(|e| *e == "press:发送消息").count(),
        1,
        "submit while recording must press Send directly once"
    );
    assert!(
        !events.iter().any(|e| e == "press:停止听写"),
        "submit while recording must not press Stop dictation separately"
    );

    let finishing_provider = GrokBotTestProvider::new(
        "Start voice input",
        "Stop dictation",
        "Transcribing voice input…",
        "Send message",
        "Start voice chat",
        "Hang up",
    );
    {
        let mut st = finishing_provider.0.lock().unwrap();
        st.reads_until_idle = 2;
        st.window.controls = vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: "Prompt".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXGroup".into(),
                label: "Transcribing voice input…".into(),
                enabled: true,
                pressable: false,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
    }
    let finishing_controls = finishing_provider.controls();
    finishing_controls.submit("grokbot", None).unwrap();
    assert_eq!(
        finishing_provider
            .events()
            .iter()
            .filter(|e| *e == "press:Send message")
            .count(),
        1
    );

    let idle_provider = GrokBotTestProvider::new(
        "開始語音輸入",
        "停止聽寫",
        "正在轉錄語音輸入…",
        "傳送訊息",
        "發起語音聊天",
        "掛斷",
    );
    idle_provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 4,
            role: "AXButton".into(),
            label: "傳送訊息".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let idle_controls = idle_provider.controls();
    idle_controls.submit("grokbot", None).unwrap();
    assert_eq!(
        idle_provider
            .events()
            .iter()
            .filter(|e| *e == "press:傳送訊息")
            .count(),
        1
    );

    let stuck_provider = GrokBotTestProvider::new(
        "Start voice input",
        "Stop dictation",
        "Transcribing voice input…",
        "Send message",
        "Start voice chat",
        "Hang up",
    );
    let stuck_controls = stuck_provider.controls();
    stuck_controls.start_dictation("grokbot").unwrap();
    stuck_provider.0.lock().unwrap().freeze_on_send = true;
    assert_eq!(
        stuck_controls.submit("grokbot", None).unwrap_err(),
        "unconfirmed:dictation_submit_readback"
    );
    assert!(
        !stuck_provider.0.lock().unwrap().retained_targets.is_empty(),
        "unconfirmed recording submit must retain dictation lease"
    );
}

#[test]
fn grokbot_toggle_live_voice_uses_full_window_handles_draft_hangup_and_ending_guard() {
    let provider = GrokBotTestProvider::new(
        "Start voice input",
        "Stop dictation",
        "Transcribing voice input…",
        "Send message",
        "Start voice chat",
        "Hang up",
    );
    provider.0.lock().unwrap().reappear_voice_start_on_hangup = false;
    let controls = provider.controls();

    controls.toggle_live_voice("grokbot").unwrap();
    assert!(provider
        .events()
        .contains(&"capture_full_window:com.anysphere.sand".to_string()));
    assert!(provider
        .events()
        .contains(&"press:Start voice chat".to_string()));

    controls.toggle_live_voice("grokbot").unwrap();
    assert!(provider.events().contains(&"press:Hang up".to_string()));
    assert!(
        !provider
            .0
            .lock()
            .unwrap()
            .window
            .controls
            .iter()
            .any(|c| c.label == "Start voice chat" || c.label == "Hang up"),
        "hang-up must confirm even when Start voice chat stays hidden due to draft text"
    );

    provider.0.lock().unwrap().window.controls = vec![
        ManagedControl {
            id: 3,
            role: "AXButton".into(),
            label: "发起语音聊天".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
        ManagedControl {
            id: 5,
            role: "AXButton".into(),
            label: "挂断".into(),
            enabled: false,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
    ];
    assert_eq!(
        controls.toggle_live_voice("grokbot").unwrap_err(),
        "blocked:live_voice_control_unavailable"
    );

    let exec_provider = GrokBotTestProvider::new(
        "Start voice input",
        "Stop dictation",
        "Transcribing voice input…",
        "Send message",
        "Start voice chat",
        "Hang up",
    );
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        exec_provider.controls(),
    );
    let start_receipt = executor.execute(
        "Grok Bot",
        "AG06",
        &ResolvedHostAction::AgentCommand {
            adapter: "grokbot".into(),
            command: "live-voice".into(),
        },
    );
    assert_eq!(start_receipt.outcome, "executed");

    exec_provider.0.lock().unwrap().window.controls.clear();
    let blocked_receipt = executor.execute(
        "Grok Bot",
        "AG06",
        &ResolvedHostAction::AgentCommand {
            adapter: "grokbot".into(),
            command: "live-voice".into(),
        },
    );
    assert_eq!(blocked_receipt.outcome, "blocked");
    assert_eq!(
        blocked_receipt.detail,
        "blocked:ambiguous_or_missing_live_voice_control"
    );
}

#[test]
#[ignore = "explicit opt-in only: read-only live AX check against running Grok Bot"]
fn manual_grokbot_readonly_ax_verify() {
    assert_eq!(std::env::var("MI_LIVE_AX_VERIFY").as_deref(), Ok("1"));
    let controls = ManagedAxControls::new(mi_macos::native_ax::NativeAxProvider::default());
    let readiness = controls.inspect("grokbot").expect("inspect Grok Bot");
    assert_eq!(readiness.editable_inputs, 1);
    assert_eq!(readiness.dictation, Ok(ObservedDictationState::Idle));

    let mut provider = mi_macos::native_ax::NativeAxProvider::default();
    let window = provider
        .capture(
            "com.anysphere.sand",
            CaptureScope::FullWindow,
            WindowActivationPolicy::PreserveFocus,
        )
        .expect("capture full Grok Bot window");
    let voice_start_matches: Vec<&ManagedControl> = window
        .controls
        .iter()
        .filter(|c| {
            c.enabled
                && c.pressable
                && matches!(
                    c.label.trim(),
                    "Start voice chat" | "发起语音聊天" | "發起語音聊天"
                )
        })
        .collect();
    assert_eq!(
        voice_start_matches.len(),
        1,
        "expected unique Start voice chat button, found: {:?}",
        voice_start_matches
    );
    println!(
        "grokbot_readonly_ax_verify PASS editable_inputs={} dictation={:?} voice_chat={:?}",
        readiness.editable_inputs, readiness.dictation, voice_start_matches[0].label
    );
}

#[derive(Default)]
struct SidebarAndArchiveFixture {
    events: Vec<String>,
    archive_result: Option<Result<(), String>>,
    step_result: Option<Result<(), String>>,
    active_cid_result: Option<Result<String, String>>,
}

#[derive(Clone, Default)]
struct SidebarAndArchiveProvider(Arc<Mutex<SidebarAndArchiveFixture>>);

impl ManagedAxProvider for SidebarAndArchiveProvider {
    fn capture(
        &mut self,
        bundle_id: &str,
        scope: CaptureScope,
        _: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let kind = if scope == CaptureScope::FullWindow {
            "capture_full_window"
        } else {
            "capture"
        };
        self.0
            .lock()
            .unwrap()
            .events
            .push(format!("{kind}:{bundle_id}"));
        Ok(ManagedWindow {
            identity: ManagedWindowIdentity {
                bundle_id: bundle_id.into(),
                pid: 4242,
                window_id: 9,
                scope_id: 0,
                title: "Antigravity".into(),
            },
            controls: Vec::new(),
        })
    }
    fn capture_window_identity(
        &mut self,
        bundle_id: &str,
        _: WindowActivationPolicy,
    ) -> Result<ManagedWindowIdentity, String> {
        self.0
            .lock()
            .unwrap()
            .events
            .push(format!("capture_window_identity:{bundle_id}"));
        Ok(ManagedWindowIdentity {
            bundle_id: bundle_id.into(),
            pid: 4242,
            window_id: 9,
            scope_id: 0,
            title: "Antigravity".into(),
        })
    }
    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        Ok(ManagedWindow {
            identity: target.clone(),
            controls: Vec::new(),
        })
    }
    fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        Ok(())
    }
    fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        Ok(())
    }
    fn scroll(&mut self, _: &ManagedWindowIdentity, _: &DialScrollRequest) -> Result<(), String> {
        self.0.lock().unwrap().events.push("scroll".into());
        Ok(())
    }
    fn shortcut(
        &mut self,
        _: &ManagedWindowIdentity,
        _: u64,
        _: u16,
        _: &[String],
    ) -> Result<(), String> {
        Ok(())
    }
    fn insert_text(&mut self, _: &ManagedWindowIdentity, _: u64, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        Ok(())
    }
    fn step_sidebar_conversation(
        &mut self,
        target: &ManagedWindowIdentity,
        direction: SidebarStepDirection,
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(target.bundle_id, "com.google.antigravity");
        st.events.push(format!("step_sidebar:{direction:?}"));
        st.step_result.clone().unwrap_or(Ok(()))
    }
    fn archive_conversation(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(target.bundle_id, "com.google.antigravity");
        st.events.push("archive_conversation".into());
        st.archive_result.clone().unwrap_or(Ok(()))
    }
    fn active_conversation_id(&mut self, target: &ManagedWindowIdentity) -> Result<String, String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(target.bundle_id, "com.google.antigravity");
        st.events.push("active_conversation_id".into());
        st.active_cid_result
            .clone()
            .unwrap_or_else(|| Ok("2a74c36b-2003-4686-aa90-8d2b1c138820".into()))
    }
}

#[test]
fn antigravity_archive_conversation_handles_success_running_and_unsupported_adapter() {
    let provider = SidebarAndArchiveProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    assert_eq!(controls.archive_conversation("antigravity"), Ok(()));
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec![
            "capture_full_window:com.google.antigravity",
            "archive_conversation",
        ]
    );

    provider.0.lock().unwrap().archive_result =
        Some(Err(blocked("conversation_running_cannot_archive")));
    assert_eq!(
        controls.archive_conversation("antigravity"),
        Err(blocked("conversation_running_cannot_archive"))
    );

    assert_eq!(
        controls.archive_conversation("codex"),
        Err(blocked("unsupported_agent_adapter"))
    );
    assert_eq!(
        controls.archive_conversation("dsh-desktop"),
        Err(blocked("unsupported_agent_adapter"))
    );
}

#[test]
fn antigravity_sidebar_scroll_routes_to_step_sidebar_conversation() {
    let provider = SidebarAndArchiveProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    let up_req = mi_macos::executor::parse_dial_scroll_command("antigravity", "sidebar-scroll-up")
        .expect("sidebar-scroll-up request");
    let down_req =
        mi_macos::executor::parse_dial_scroll_command("antigravity", "sidebar-scroll-down")
            .expect("sidebar-scroll-down request");

    assert_eq!(controls.scroll(&up_req), Ok(()));
    assert_eq!(controls.scroll(&down_req), Ok(()));
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec![
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Previous",
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Next",
        ]
    );

    provider.0.lock().unwrap().events.clear();
    let main_req = mi_macos::executor::parse_dial_scroll_command("antigravity", "scroll-up")
        .expect("scroll-up request");
    assert_eq!(controls.scroll(&main_req), Ok(()));
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec!["capture:com.google.antigravity", "scroll"]
    );
}

#[test]
fn live_executor_dispatches_archive_conversation_and_surfaces_managed_errors() {
    let provider = SidebarAndArchiveProvider::default();
    let executor = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20)),
    );
    let action = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "archive-conversation".into(),
    };
    let ok = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(ok.outcome, "executed");

    provider.0.lock().unwrap().archive_result =
        Some(Err(blocked("conversation_running_cannot_archive")));
    let running = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(running.outcome, "blocked");
    assert_eq!(
        running.detail,
        "blocked:conversation_running_cannot_archive"
    );

    provider.0.lock().unwrap().archive_result =
        Some(Err("unconfirmed:archive_conversation_readback".into()));
    let unconfirmed = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(unconfirmed.outcome, "failed");
    assert_eq!(
        unconfirmed.detail,
        "unconfirmed:archive_conversation_readback"
    );

    let untrusted = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(false),
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20)),
    );
    let blocked_perm = untrusted.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_perm.outcome, "blocked");
    assert_eq!(blocked_perm.detail, "accessibility_untrusted");
}

#[test]
fn antigravity_active_conversation_id_reads_trimmed_uuid_and_rejects_empty_or_unsupported() {
    let provider = SidebarAndArchiveProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    provider.0.lock().unwrap().active_cid_result =
        Some(Ok("  2a74c36b-2003-4686-aa90-8d2b1c138820 \n ".into()));
    assert_eq!(
        controls.active_conversation_id("antigravity"),
        Ok("2a74c36b-2003-4686-aa90-8d2b1c138820".into())
    );
    assert_eq!(
        provider.0.lock().unwrap().events,
        vec![
            "capture_window_identity:com.google.antigravity",
            "active_conversation_id",
        ]
    );

    for empty in ["", "   \t\n "] {
        provider.0.lock().unwrap().active_cid_result = Some(Ok(empty.into()));
        assert_eq!(
            controls.active_conversation_id("antigravity"),
            Err(blocked("no_active_conversation"))
        );
    }

    provider.0.lock().unwrap().active_cid_result = Some(Err(blocked("no_active_conversation")));
    assert_eq!(
        controls.active_conversation_id("antigravity"),
        Err(blocked("no_active_conversation"))
    );

    for unsupported in ["codex", "dsh-desktop", "cursor"] {
        assert_eq!(
            controls.active_conversation_id(unsupported),
            Err(blocked("unsupported_agent_adapter"))
        );
    }
}

#[test]
fn live_executor_copy_conversation_id_writes_bare_uuid_without_restoring_and_preserves_clipboard_on_errors(
) {
    use mi_macos::executor::{ClipboardItemSnapshot, RecordedOsEvent, RecordingOsDriver};

    let seed_item = |text: &str| {
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())],
        }]
    };
    let clipboard_text = |driver: &RecordingOsDriver| -> String {
        let snap = driver.current_clipboard();
        String::from_utf8(snap.items[0].types_and_bytes[0].1.clone()).unwrap()
    };

    let action = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "copy-conversation-id".into(),
    };

    let driver = RecordingOsDriver::new(true);
    driver.seed_clipboard(seed_item("prior-clipboard-content"), 10);
    driver.set_active_conversation_id_result(Some(Ok(
        " 44056ef1-e4cf-4089-9ceb-8ed6d5ec54af \n".into()
    )));
    let executor = LiveHostActionExecutor::new(driver.clone());
    let ok = executor.execute("Antigravity", "AG07", &action);
    assert_eq!(ok.outcome, "executed");
    assert_eq!(ok.detail, "antigravity/copy-conversation-id");
    assert_eq!(
        clipboard_text(&driver),
        "44056ef1-e4cf-4089-9ceb-8ed6d5ec54af"
    );
    assert_eq!(
        driver.events(),
        vec![
            RecordedOsEvent::CheckAccessibilityTrusted,
            RecordedOsEvent::CopyConversationId("antigravity".into()),
            RecordedOsEvent::WriteClipboardPlainText("44056ef1-e4cf-4089-9ceb-8ed6d5ec54af".into()),
        ]
    );

    let driver_no_conv = RecordingOsDriver::new(true);
    driver_no_conv.seed_clipboard(seed_item("must-stay-untouched"), 20);
    driver_no_conv.set_active_conversation_id_result(Some(Err(blocked("no_active_conversation"))));
    let exec_no_conv = LiveHostActionExecutor::new(driver_no_conv.clone());
    let blocked_no_conv = exec_no_conv.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_no_conv.outcome, "blocked");
    assert_eq!(blocked_no_conv.detail, "blocked:no_active_conversation");
    assert_eq!(clipboard_text(&driver_no_conv), "must-stay-untouched");
    assert_eq!(driver_no_conv.current_clipboard().change_count, 20);

    let driver_blank = RecordingOsDriver::new(true);
    driver_blank.seed_clipboard(seed_item("still-untouched"), 21);
    driver_blank.set_active_conversation_id_result(Some(Ok("   \n ".into())));
    let exec_blank = LiveHostActionExecutor::new(driver_blank.clone());
    let blocked_blank = exec_blank.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_blank.outcome, "blocked");
    assert_eq!(blocked_blank.detail, "blocked:no_active_conversation");
    assert_eq!(clipboard_text(&driver_blank), "still-untouched");
    assert_eq!(driver_blank.current_clipboard().change_count, 21);

    let driver_untrusted = RecordingOsDriver::new(false);
    driver_untrusted.seed_clipboard(seed_item("untrusted-untouched"), 30);
    let exec_untrusted = LiveHostActionExecutor::new(driver_untrusted.clone());
    let blocked_perm = exec_untrusted.execute("Antigravity", "AG07", &action);
    assert_eq!(blocked_perm.outcome, "blocked");
    assert_eq!(blocked_perm.detail, "accessibility_untrusted");
    assert_eq!(clipboard_text(&driver_untrusted), "untrusted-untouched");
    assert_eq!(driver_untrusted.current_clipboard().change_count, 30);

    let driver_write_err = RecordingOsDriver::new(true);
    driver_write_err.seed_clipboard(seed_item("before-write-failure"), 40);
    driver_write_err
        .set_active_conversation_id_result(Some(Ok("44056ef1-e4cf-4089-9ceb-8ed6d5ec54af".into())));
    driver_write_err.set_clipboard_write_error(Some("clipboard_write_failed".into()));
    let exec_write_err = LiveHostActionExecutor::new(driver_write_err.clone());
    let failed = exec_write_err.execute("Antigravity", "AG07", &action);
    assert_eq!(failed.outcome, "failed");
    assert_eq!(failed.detail, "clipboard_write_failed");
    assert_eq!(clipboard_text(&driver_write_err), "before-write-failure");
    assert_eq!(driver_write_err.current_clipboard().change_count, 40);
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RecordedCapture {
    kind: &'static str,
    bundle_id: String,
    policy: WindowActivationPolicy,
}

struct ActivationPolicyFixture {
    window: ManagedWindow,
    is_frontmost: bool,
    require_frontmost_for_scope: bool,
    activation_error: Option<String>,
    captures: Vec<RecordedCapture>,
    events: Vec<String>,
    retained_targets: Vec<ManagedWindowIdentity>,
}

#[derive(Clone)]
struct ActivationPolicyProvider(Arc<Mutex<ActivationPolicyFixture>>);

impl ActivationPolicyProvider {
    fn new(bundle_id: &str, controls: Vec<ManagedControl>) -> Self {
        Self(Arc::new(Mutex::new(ActivationPolicyFixture {
            window: ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: bundle_id.into(),
                    pid: 5150,
                    window_id: 7,
                    scope_id: 0,
                    title: "Multi-Window Target".into(),
                },
                controls,
            },
            is_frontmost: false,
            require_frontmost_for_scope: false,
            activation_error: None,
            captures: Vec::new(),
            events: Vec::new(),
            retained_targets: Vec::new(),
        })))
    }

    fn antigravity_full() -> Self {
        Self::new(
            "com.google.antigravity",
            vec![
                ManagedControl {
                    id: 1,
                    role: "AXButton".into(),
                    label: "Record voice memo".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                },
                ManagedControl {
                    id: 2,
                    role: "AXTextArea".into(),
                    label: String::new(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                },
                ManagedControl {
                    id: 3,
                    role: "AXButton".into(),
                    label: "Start Voice mode".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                },
                ManagedControl {
                    id: 4,
                    role: "AXButton".into(),
                    label: "Toggle Side Panel".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: Some(false),
                },
                ManagedControl {
                    id: 5,
                    role: "AXTextArea".into(),
                    label: "Side Question Input".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                },
                ManagedControl {
                    id: 6,
                    role: "AXComboBox".into(),
                    label: "Address bar".into(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                },
                ManagedControl {
                    id: 7,
                    role: "AXPopUpButton".into(),
                    label: "Select model, current: Gemini 4 Carbon High".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: Some(false),
                },
                ManagedControl {
                    id: 8,
                    role: "AXPopUpButton".into(),
                    label: "Subagents (2)".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: Some(false),
                },
            ],
        )
    }

    fn codex_full() -> Self {
        Self::new(
            "com.openai.codex",
            vec![
                ManagedControl {
                    id: 1,
                    role: "AXButton".into(),
                    label: "Dictate".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                },
                ManagedControl {
                    id: 2,
                    role: "AXTextArea".into(),
                    label: String::new(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: false,
                    expanded: None,
                },
                ManagedControl {
                    id: 3,
                    role: "AXPopUpButton".into(),
                    label: "GPT-5.4 High".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: Some(false),
                },
            ],
        )
    }

    fn grokbot_voice() -> Self {
        Self::new(
            "com.anysphere.sand",
            vec![ManagedControl {
                id: 1,
                role: "AXButton".into(),
                label: "Start voice chat".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            }],
        )
    }

    fn controls(&self) -> ManagedAxControls<Self> {
        ManagedAxControls::with_timeouts(
            self.clone(),
            Duration::from_millis(500),
            Duration::from_secs(10),
        )
    }

    fn reset_trace_and_background(&self) {
        let mut st = self.0.lock().unwrap();
        st.is_frontmost = false;
        st.captures.clear();
        st.events.clear();
    }

    fn captures(&self) -> Vec<RecordedCapture> {
        self.0.lock().unwrap().captures.clone()
    }

    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().events.clone()
    }

    fn handle_capture(
        &mut self,
        kind: &'static str,
        bundle_id: &str,
        policy: WindowActivationPolicy,
        resolve_scope: bool,
    ) -> Result<ManagedWindow, String> {
        let mut st = self.0.lock().unwrap();
        st.captures.push(RecordedCapture {
            kind,
            bundle_id: bundle_id.into(),
            policy,
        });
        st.events.push(format!("capture:{kind}:{policy:?}"));
        if policy == WindowActivationPolicy::InteractiveBringToFront {
            if let Some(err) = &st.activation_error {
                return Err(err.clone());
            }
            st.is_frontmost = true;
            st.events.push("activate_before_scope".into());
        }
        if resolve_scope && st.require_frontmost_for_scope && !st.is_frontmost {
            return Err(blocked("ambiguous_or_missing_focused_pane"));
        }
        if resolve_scope {
            st.events.push("scope_resolved".into());
        }
        Ok(st.window.clone())
    }
}

impl ManagedAxProvider for ActivationPolicyProvider {
    fn retain_target(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        self.0.lock().unwrap().retained_targets.push(target.clone());
        Ok(())
    }

    fn release_target(&mut self, target: &ManagedWindowIdentity) {
        self.0
            .lock()
            .unwrap()
            .retained_targets
            .retain(|old| old != target);
    }

    fn activate_window(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        if let Some(err) = &st.activation_error {
            return Err(err.clone());
        }
        st.is_frontmost = true;
        st.events.push("activate_window".into());
        Ok(())
    }

    fn capture(
        &mut self,
        bundle_id: &str,
        scope: CaptureScope,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let kind = match scope {
            CaptureScope::FocusedPane => "capture",
            CaptureScope::FullWindow | CaptureScope::ProjectSidebar => "capture_full_window",
            CaptureScope::Scroll => "capture_for_scroll",
            CaptureScope::WindowKey => "capture_for_window_key",
        };
        self.handle_capture(
            kind,
            bundle_id,
            activation,
            scope != CaptureScope::FullWindow,
        )
    }

    fn capture_window_identity(
        &mut self,
        bundle_id: &str,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindowIdentity, String> {
        self.handle_capture("capture_window_identity", bundle_id, activation, false)
            .map(|w| w.identity)
    }

    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        let st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        Ok(st.window.clone())
    }

    fn read_container(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("read_container".into());
        Ok(st.window.clone())
    }

    fn press(&mut self, target: &ManagedWindowIdentity, control_id: u64) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        let label = {
            let control = st
                .window
                .controls
                .iter_mut()
                .find(|c| c.id == control_id)
                .unwrap();
            let old = control.label.clone();
            match control.label.as_str() {
                "Record voice memo" => control.label = "Stop Recording".into(),
                "Stop Recording" => control.label = "Record voice memo".into(),
                "Dictate" => control.label = "Stop dictation".into(),
                "Stop dictation" => control.label = "Dictate".into(),
                "Start Voice mode" => control.label = "End Voice mode".into(),
                "End Voice mode" => control.label = "Start Voice mode".into(),
                "Toggle Side Panel" => {
                    control.expanded = Some(!control.expanded.unwrap_or(false));
                }
                _ => {}
            }
            if control.role == "AXPopUpButton" && control.expanded == Some(false) {
                control.expanded = Some(true);
            }
            old
        };
        if label == "Start voice chat" {
            st.window.controls.push(ManagedControl {
                id: 99,
                role: "AXButton".into(),
                label: "Hang up".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        }
        if label == "GPT-5.4 High" {
            st.window.controls.push(ManagedControl {
                id: 98,
                role: "AXMenuItem".into(),
                label: "Enable fast mode".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        }
        st.events.push(format!("press:{label}"));
        Ok(())
    }

    fn focus(&mut self, target: &ManagedWindowIdentity, control_id: u64) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        for c in &mut st.window.controls {
            c.focused = c.id == control_id;
        }
        st.events.push(format!("focus:{control_id}"));
        Ok(())
    }

    fn scroll(
        &mut self,
        target: &ManagedWindowIdentity,
        _request: &DialScrollRequest,
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("scroll".into());
        Ok(())
    }

    fn shortcut(
        &mut self,
        target: &ManagedWindowIdentity,
        _control: u64,
        _key: u16,
        _modifiers: &[String],
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("shortcut".into());
        Ok(())
    }

    fn insert_text(
        &mut self,
        target: &ManagedWindowIdentity,
        _control: u64,
        text: &str,
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push(format!("insert:{text}"));
        Ok(())
    }

    fn submit(&mut self, target: &ManagedWindowIdentity, _control: u64) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("submit".into());
        Ok(())
    }

    fn send_window_key(
        &mut self,
        target: &ManagedWindowIdentity,
        key_code: u16,
        _modifiers: &[String],
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push(format!("window_key:{key_code:x}"));
        Ok(())
    }

    fn step_sidebar_conversation(
        &mut self,
        target: &ManagedWindowIdentity,
        direction: SidebarStepDirection,
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push(format!("step_sidebar:{direction:?}"));
        Ok(())
    }

    fn archive_conversation(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("archive_conversation".into());
        Ok(())
    }

    fn active_conversation_id(&mut self, target: &ManagedWindowIdentity) -> Result<String, String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("active_conversation_id".into());
        Ok("conv-1234".into())
    }
}

#[test]
fn interactive_actions_activate_before_scope_resolution_across_all_managed_commands() {
    let ag = ActivationPolicyProvider::antigravity_full();
    ag.0.lock().unwrap().require_frontmost_for_scope = true;
    let ag_controls = ag.controls();

    let assert_brought_to_front = |provider: &ActivationPolicyProvider, label: &str| {
        let captures = provider.captures();
        assert!(
            !captures.is_empty(),
            "{label}: expected at least one capture"
        );
        assert!(
            captures
                .iter()
                .all(|c| c.policy == WindowActivationPolicy::InteractiveBringToFront),
            "{label}: expected InteractiveBringToFront on all captures, got {captures:?}"
        );
        let events = provider.events();
        let act_pos = events
            .iter()
            .position(|e| e == "activate_before_scope")
            .unwrap_or_else(|| panic!("{label}: missing activate_before_scope in {events:?}"));
        if let Some(scope_pos) = events.iter().position(|e| e == "scope_resolved") {
            assert!(
                act_pos < scope_pos,
                "{label}: activation must precede scope resolution in {events:?}"
            );
        }
    };

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Recording)
    );
    assert_brought_to_front(&ag, "toggle_dictation(start)");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.toggle_dictation("antigravity"),
        Ok(ObservedDictationState::Idle)
    );
    assert_brought_to_front(&ag, "toggle_dictation(stop)");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.start_dictation("antigravity"), Ok(()));
    assert_brought_to_front(&ag, "start_dictation");
    assert_eq!(ag.captures()[0].kind, "capture");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.submit("antigravity", Some("hello")), Ok(()));
    assert_brought_to_front(&ag, "submit");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.toggle_live_voice("antigravity"), Ok(()));
    assert_brought_to_front(&ag, "toggle_live_voice(antigravity)");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.set_side_panel_open("antigravity", true), Ok(()));
    assert_brought_to_front(&ag, "set_side_panel_open");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.open_side_question("antigravity"), Ok(()));
    assert_brought_to_front(&ag, "open_side_question");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.open_browser("antigravity"), Ok(()));
    assert_brought_to_front(&ag, "open_browser");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.archive_conversation("antigravity"), Ok(()));
    assert_brought_to_front(&ag, "archive_conversation");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.active_conversation_id("antigravity"),
        Ok("conv-1234".into())
    );
    assert_brought_to_front(&ag, "active_conversation_id");
    assert_eq!(ag.captures()[0].kind, "capture_window_identity");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.scroll(&DialScrollRequest {
            target_bundle_id: "com.google.antigravity".into(),
            delta_lines: 3,
            jump_to_bottom: false,
            sidebar: false,
        }),
        Ok(())
    );
    assert_brought_to_front(&ag, "scroll(main)");
    assert_eq!(ag.captures()[0].kind, "capture_for_scroll");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.scroll(&DialScrollRequest {
            target_bundle_id: "com.google.antigravity".into(),
            delta_lines: -1,
            jump_to_bottom: false,
            sidebar: true,
        }),
        Ok(())
    );
    assert_brought_to_front(&ag, "scroll(sidebar)");
    assert_eq!(ag.captures()[0].kind, "capture_full_window");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.shortcut("antigravity", 0x28, &["command".into()]),
        Ok(())
    );
    assert_brought_to_front(&ag, "shortcut");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.insert_prompt("antigravity", "prompt"), Ok(()));
    assert_brought_to_front(&ag, "insert_prompt");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.open_model_picker("antigravity"), Ok(()));
    assert_brought_to_front(&ag, "open_model_picker");
    assert_eq!(ag.captures()[0].kind, "capture_for_window_key");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.step_model_picker("antigravity", 0x7D), Ok(()));
    assert_brought_to_front(&ag, "step_model_picker");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.confirm_model_picker("antigravity"),
        Ok(ModelPickerConfirmResult::Confirmed)
    );
    assert_brought_to_front(&ag, "confirm_model_picker");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.send_model_picker_key("antigravity", 0x35),
        Ok(())
    );
    assert_brought_to_front(&ag, "send_model_picker_key");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.open_subagent_picker("antigravity"),
        Ok(SubagentOpenResult::PopupOpened)
    );
    assert_brought_to_front(&ag, "open_subagent_picker");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.step_subagent_picker("antigravity", 0x7D),
        Ok(())
    );
    assert_brought_to_front(&ag, "step_subagent_picker");

    ag.reset_trace_and_background();
    assert_eq!(
        ag_controls.confirm_subagent_picker("antigravity"),
        Ok(ModelPickerConfirmResult::Confirmed)
    );
    assert_brought_to_front(&ag, "confirm_subagent_picker");

    ag.reset_trace_and_background();
    assert_eq!(ag_controls.focus_input("antigravity"), Ok(()));
    assert_brought_to_front(&ag, "focus_input");

    let grok = ActivationPolicyProvider::grokbot_voice();
    let grok_controls = grok.controls();
    grok.reset_trace_and_background();
    assert_eq!(grok_controls.toggle_live_voice("grokbot"), Ok(()));
    assert_brought_to_front(&grok, "toggle_live_voice(grokbot)");

    let codex = ActivationPolicyProvider::codex_full();
    codex.0.lock().unwrap().require_frontmost_for_scope = true;
    let codex_controls = codex.controls();
    codex.reset_trace_and_background();
    assert_eq!(
        codex_controls.codex_reasoning(CodexReasoningAction::IncreaseEffort),
        Ok(())
    );
    assert_brought_to_front(&codex, "codex_reasoning");
}

#[test]
fn inspect_and_dictation_cleanup_preserve_focus_without_activating() {
    let ag = ActivationPolicyProvider::antigravity_full();
    ag.0.lock().unwrap().activation_error = Some(blocked("target_window_not_focused"));
    let ag_controls = ag.controls();

    let readiness = ag_controls.inspect("antigravity").unwrap();
    assert_eq!(readiness.dictation, Ok(ObservedDictationState::Idle));
    assert_eq!(
        ag.captures(),
        vec![RecordedCapture {
            kind: "capture",
            bundle_id: "com.google.antigravity".into(),
            policy: WindowActivationPolicy::PreserveFocus,
        }]
    );
    assert!(
        !ag.events()
            .iter()
            .any(|e| e == "activate_before_scope" || e == "activate_window"),
        "inspect must never activate target window: {:?}",
        ag.events()
    );

    ag.0.lock().unwrap().activation_error = None;
    ag.reset_trace_and_background();
    ag_controls.start_dictation("antigravity").unwrap();

    ag.reset_trace_and_background();
    ag.0.lock().unwrap().activation_error = Some(blocked("target_window_not_focused"));
    assert_eq!(ag_controls.stop_dictation("antigravity"), Ok(true));
    assert_eq!(
        ag.captures(),
        vec![RecordedCapture {
            kind: "capture",
            bundle_id: "com.google.antigravity".into(),
            policy: WindowActivationPolicy::PreserveFocus,
        }]
    );
    assert!(
        !ag.events()
            .iter()
            .any(|e| e == "activate_before_scope" || e == "activate_window"),
        "stop_dictation must never activate target window: {:?}",
        ag.events()
    );

    ag.0.lock().unwrap().activation_error = None;
    ag.reset_trace_and_background();
    ag_controls.start_dictation("antigravity").unwrap();

    ag.reset_trace_and_background();
    ag.0.lock().unwrap().activation_error = Some(blocked("target_window_not_focused"));
    assert_eq!(ag_controls.stop_owned_dictations(), Ok(()));
    assert!(
        ag.captures().is_empty(),
        "stop_owned_dictations must read retained container directly without capture: {:?}",
        ag.captures()
    );
    assert!(
        !ag.events()
            .iter()
            .any(|e| e == "activate_before_scope" || e == "activate_window"),
        "stop_owned_dictations must never activate target window: {:?}",
        ag.events()
    );
    assert!(ag.events().contains(&"read_container".to_string()));
    assert!(ag.events().contains(&"press:Stop Recording".to_string()));
}

#[test]
fn interactive_activation_timeout_blocks_without_mutating_controls() {
    let ag = ActivationPolicyProvider::antigravity_full();
    ag.0.lock().unwrap().activation_error = Some(blocked("target_window_not_focused"));
    let controls = ag.controls();

    let assert_blocked_without_mutation =
        |provider: &ActivationPolicyProvider, label: &str, result: Result<(), String>| {
            assert_eq!(
                result,
                Err(blocked("target_window_not_focused")),
                "{label}: expected activation timeout error"
            );
            let mutations: Vec<_> = provider
                .events()
                .into_iter()
                .filter(|e| {
                    e.starts_with("press:")
                        || e.starts_with("focus:")
                        || e.starts_with("insert:")
                        || e.starts_with("window_key:")
                        || e.starts_with("step_sidebar:")
                        || matches!(
                            e.as_str(),
                            "scroll"
                                | "submit"
                                | "shortcut"
                                | "archive_conversation"
                                | "active_conversation_id"
                        )
                })
                .collect();
            assert!(
                mutations.is_empty(),
                "{label}: activation timeout must never mutate controls: {mutations:?}"
            );
        };

    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "toggle_dictation",
        controls.toggle_dictation("antigravity").map(|_| ()),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "start_dictation",
        controls.start_dictation("antigravity"),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "toggle_live_voice",
        controls.toggle_live_voice("antigravity"),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "set_side_panel_open",
        controls.set_side_panel_open("antigravity", true),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "open_side_question",
        controls.open_side_question("antigravity"),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(&ag, "open_browser", controls.open_browser("antigravity"));
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "archive_conversation",
        controls.archive_conversation("antigravity"),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "active_conversation_id",
        controls.active_conversation_id("antigravity").map(|_| ()),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "scroll",
        controls.scroll(&DialScrollRequest {
            target_bundle_id: "com.google.antigravity".into(),
            delta_lines: 2,
            jump_to_bottom: false,
            sidebar: false,
        }),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(&ag, "submit", controls.submit("antigravity", Some("hi")));
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "shortcut",
        controls.shortcut("antigravity", 0x28, &["command".into()]),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "insert_prompt",
        controls.insert_prompt("antigravity", "hi"),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "open_model_picker",
        controls.open_model_picker("antigravity"),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "open_subagent_picker",
        controls.open_subagent_picker("antigravity").map(|_| ()),
    );
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(&ag, "focus_input", controls.focus_input("antigravity"));
    ag.reset_trace_and_background();
    assert_blocked_without_mutation(
        &ag,
        "set_sidebar_grouping",
        controls.set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status),
    );
}

#[derive(Clone)]
struct SidebarGroupingState {
    window: ManagedWindow,
    events: Vec<String>,
    current_grouping: AntigravitySidebarGrouping,
    chinese_labels: bool,
    open_menu_succeeds: bool,
    press_customize_closes_menu: bool,
    submenu_opens_on_right_arrow: bool,
    option_press_closes_menu: bool,
    option_enabled: bool,
    option_pressable: bool,
    focus_control_error: Option<String>,
    expand_sidebar_succeeds: bool,
    submenu_open: bool,
}

#[derive(Clone)]
struct SidebarGroupingProvider(Arc<Mutex<SidebarGroupingState>>);

impl SidebarGroupingProvider {
    fn new(current_grouping: AntigravitySidebarGrouping) -> Self {
        let mut state = SidebarGroupingState {
            window: ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: "com.google.antigravity".into(),
                    pid: 777,
                    window_id: 9,
                    scope_id: 0,
                    title: "Antigravity".into(),
                },
                controls: Vec::new(),
            },
            events: Vec::new(),
            current_grouping,
            chinese_labels: false,
            open_menu_succeeds: true,
            press_customize_closes_menu: true,
            submenu_opens_on_right_arrow: true,
            option_press_closes_menu: true,
            option_enabled: true,
            option_pressable: true,
            focus_control_error: None,
            expand_sidebar_succeeds: true,
            submenu_open: false,
        };
        state.push_customize_trigger(false, true, true);
        Self(Arc::new(Mutex::new(state)))
    }

    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().events.clone()
    }
}

impl SidebarGroupingState {
    fn customize_label(&self) -> &'static str {
        if self.chinese_labels {
            "自定义侧边栏"
        } else {
            "Customize Sidebar"
        }
    }

    fn group_by_label(&self) -> &'static str {
        match (self.chinese_labels, self.current_grouping) {
            (false, AntigravitySidebarGrouping::Status) => "Group By Status",
            (false, AntigravitySidebarGrouping::Project) => "Group By Project",
            (true, AntigravitySidebarGrouping::Status) => "分组方式：状态",
            (true, AntigravitySidebarGrouping::Project) => "分组方式：项目",
        }
    }

    fn status_label(&self) -> &'static str {
        if self.chinese_labels {
            "状态"
        } else {
            "Status"
        }
    }

    fn project_label(&self) -> &'static str {
        if self.chinese_labels {
            "项目"
        } else {
            "Project"
        }
    }

    fn push_customize_trigger(&mut self, expanded: bool, enabled: bool, pressable: bool) {
        self.window.controls.retain(|c| c.id != 10);
        self.window.controls.push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: self.customize_label().into(),
            enabled,
            pressable,
            editable: false,
            focused: false,
            expanded: Some(expanded),
        });
    }

    fn open_parent_menu(&mut self) {
        if let Some(trigger) = self.window.controls.iter_mut().find(|c| c.id == 10) {
            trigger.expanded = Some(true);
        }
        self.window.controls.retain(|c| c.id != 20);
        self.window.controls.push(ManagedControl {
            id: 20,
            role: "AXMenuItem".into(),
            label: self.group_by_label().into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }

    fn open_submenu(&mut self) {
        self.submenu_open = true;
        self.window.controls.retain(|c| c.id != 30 && c.id != 31);
        self.window.controls.push(ManagedControl {
            id: 30,
            role: "AXMenuItem".into(),
            label: self.status_label().into(),
            enabled: self.option_enabled,
            pressable: self.option_pressable,
            editable: false,
            focused: false,
            expanded: None,
        });
        self.window.controls.push(ManagedControl {
            id: 31,
            role: "AXMenuItem".into(),
            label: self.project_label().into(),
            enabled: self.option_enabled,
            pressable: self.option_pressable,
            editable: false,
            focused: false,
            expanded: None,
        });
    }

    fn close_all_menus(&mut self) {
        self.submenu_open = false;
        self.window
            .controls
            .retain(|c| c.id != 20 && c.id != 30 && c.id != 31);
        if let Some(trigger) = self.window.controls.iter_mut().find(|c| c.id == 10) {
            trigger.expanded = Some(false);
        }
    }
}

impl ManagedAxProvider for SidebarGroupingProvider {
    fn activate_window(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("activate_window".into());
        Ok(())
    }

    fn capture(
        &mut self,
        bundle_id: &str,
        _: CaptureScope,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let mut st = self.0.lock().unwrap();
        st.events
            .push(format!("capture_full:{bundle_id}:{activation:?}"));
        Ok(st.window.clone())
    }

    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        let st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        Ok(st.window.clone())
    }

    fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        let label = st
            .window
            .controls
            .iter()
            .find(|c| c.id == control)
            .map(|c| c.label.clone())
            .ok_or_else(|| blocked("ax_control_removed"))?;
        st.events.push(format!("press:{label}"));
        match control {
            5 => {
                if let Some(btn) = st.window.controls.iter_mut().find(|c| c.id == 5) {
                    if btn.expanded == Some(false) {
                        btn.expanded = Some(true);
                    }
                }
                if st.expand_sidebar_succeeds {
                    st.push_customize_trigger(false, true, true);
                }
            }
            10 => {
                let was_open = st
                    .window
                    .controls
                    .iter()
                    .any(|c| c.id == 10 && c.expanded == Some(true));
                if was_open {
                    if st.press_customize_closes_menu {
                        st.close_all_menus();
                    }
                } else if st.open_menu_succeeds {
                    st.open_parent_menu();
                }
            }
            30 => {
                st.current_grouping = AntigravitySidebarGrouping::Status;
                if st.option_press_closes_menu {
                    st.close_all_menus();
                }
            }
            31 => {
                st.current_grouping = AntigravitySidebarGrouping::Project;
                if st.option_press_closes_menu {
                    st.close_all_menus();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        unreachable!("sidebar grouping must use focus_control, not editable focus")
    }

    fn focus_control(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push(format!("focus_control:{control}"));
        if let Some(err) = st.focus_control_error.clone() {
            return Err(err);
        }
        Ok(())
    }

    fn scroll(&mut self, _: &ManagedWindowIdentity, _: &DialScrollRequest) -> Result<(), String> {
        unreachable!()
    }

    fn shortcut(
        &mut self,
        _: &ManagedWindowIdentity,
        _: u64,
        _: u16,
        _: &[String],
    ) -> Result<(), String> {
        unreachable!()
    }

    fn insert_text(&mut self, _: &ManagedWindowIdentity, _: u64, _: &str) -> Result<(), String> {
        unreachable!()
    }

    fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        unreachable!()
    }

    fn send_window_key(
        &mut self,
        target: &ManagedWindowIdentity,
        key_code: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        assert!(modifiers.is_empty());
        st.events.push(format!("window_key:0x{key_code:02x}"));
        if key_code == 0x7C && st.submenu_opens_on_right_arrow {
            st.open_submenu();
        } else if key_code == 0x35 {
            if st.submenu_open {
                st.submenu_open = false;
                st.window.controls.retain(|c| c.id != 30 && c.id != 31);
            } else {
                st.close_all_menus();
            }
        }
        Ok(())
    }
}

#[test]
fn sidebar_grouping_rejects_non_antigravity_adapters_without_touching_provider() {
    let provider = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);

    for adapter in [
        "codex",
        "dsh",
        "dsh-desktop",
        "grokbot",
        "cursor",
        "unknown",
    ] {
        let err = controls
            .set_sidebar_grouping(adapter, AntigravitySidebarGrouping::Status)
            .unwrap_err();
        assert_eq!(err, "blocked:unsupported_sidebar_grouping_adapter");
    }
    assert!(provider.events().is_empty());
}

#[test]
fn sidebar_grouping_auto_expands_collapsed_sidebar_and_switches_en_and_zh() {
    for (chinese, toggle_label, toggle_expanded, target_grouping, expected_option) in [
        (
            false,
            "Toggle Sidebar",
            Some(false),
            AntigravitySidebarGrouping::Status,
            "Status",
        ),
        (
            false,
            "Open Sidebar",
            None,
            AntigravitySidebarGrouping::Project,
            "Project",
        ),
        (
            true,
            "切换侧边栏",
            Some(false),
            AntigravitySidebarGrouping::Project,
            "项目",
        ),
    ] {
        let initial = match target_grouping {
            AntigravitySidebarGrouping::Status => AntigravitySidebarGrouping::Project,
            AntigravitySidebarGrouping::Project => AntigravitySidebarGrouping::Status,
        };
        let provider = SidebarGroupingProvider::new(initial);
        {
            let mut st = provider.0.lock().unwrap();
            st.chinese_labels = chinese;
            st.window.controls.clear();
            st.window.controls.push(ManagedControl {
                id: 5,
                role: "AXButton".into(),
                label: toggle_label.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: toggle_expanded,
            });
        }
        let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);
        controls
            .set_sidebar_grouping("antigravity", target_grouping)
            .expect("sidebar grouping should expand collapsed sidebar and switch");

        let st = provider.0.lock().unwrap();
        assert_eq!(st.current_grouping, target_grouping);
        assert!(
            !st.window.controls.iter().any(|c| c.role == "AXMenuItem"),
            "all grouping menus must be closed after switch"
        );
        let customize_label = st.customize_label();
        assert_eq!(
            st.events,
            vec![
                "capture_full:com.google.antigravity:InteractiveBringToFront".to_string(),
                format!("press:{toggle_label}"),
                format!("press:{customize_label}"),
                "focus_control:20".to_string(),
                "activate_window".to_string(),
                "window_key:0x7c".to_string(),
                format!("press:{expected_option}"),
            ]
        );
    }
}

#[test]
fn sidebar_grouping_short_circuits_idempotently_and_falls_back_to_escape_close() {
    let provider = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Status);
    let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);
    controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
        .expect("already-selected Status should close menu cleanly");
    assert_eq!(
        provider.events(),
        vec![
            "capture_full:com.google.antigravity:InteractiveBringToFront",
            "press:Customize Sidebar",
            "press:Customize Sidebar",
        ]
    );
    assert!(provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .iter()
        .all(|c| c.role != "AXMenuItem" && c.expanded != Some(true)));

    let fallback = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    fallback.0.lock().unwrap().press_customize_closes_menu = false;
    let fallback_controls =
        ManagedAxControls::with_readback_timeout(fallback.clone(), Duration::from_millis(60));
    fallback_controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Project)
        .expect("idempotent close should fall back to Escape");
    assert_eq!(
        fallback.events(),
        vec![
            "capture_full:com.google.antigravity:InteractiveBringToFront",
            "press:Customize Sidebar",
            "press:Customize Sidebar",
            "window_key:0x35",
        ]
    );
    assert!(fallback
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .iter()
        .all(|c| c.role != "AXMenuItem" && c.expanded != Some(true)));
}

#[test]
fn sidebar_grouping_presses_option_directly_when_submenu_is_already_open() {
    let provider = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    {
        let mut st = provider.0.lock().unwrap();
        st.open_parent_menu();
        st.open_submenu();
    }
    let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);
    controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
        .expect("already-open submenu should press target option directly");
    assert_eq!(
        provider.0.lock().unwrap().current_grouping,
        AntigravitySidebarGrouping::Status
    );
    assert_eq!(
        provider.events(),
        vec![
            "capture_full:com.google.antigravity:InteractiveBringToFront",
            "press:Status",
        ]
    );
}

#[test]
fn sidebar_grouping_blocks_on_missing_or_disabled_controls_and_cleans_up_open_menus() {
    let missing = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    missing.0.lock().unwrap().window.controls.clear();
    let controls = ManagedAxControls::with_readback_timeout(missing.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:sidebar_customize_control_not_found"
    );

    let disabled_trigger = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    disabled_trigger
        .0
        .lock()
        .unwrap()
        .push_customize_trigger(false, false, true);
    let controls =
        ManagedAxControls::with_readback_timeout(disabled_trigger.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:sidebar_customize_unavailable"
    );
    assert!(!disabled_trigger
        .events()
        .iter()
        .any(|e| e.starts_with("press:")));

    let disabled_option = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    disabled_option.0.lock().unwrap().option_enabled = false;
    let controls =
        ManagedAxControls::with_readback_timeout(disabled_option.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:sidebar_grouping_option_unavailable"
    );
    let escape_count = disabled_option
        .events()
        .iter()
        .filter(|e| e.as_str() == "window_key:0x35")
        .count();
    assert_eq!(escape_count, 2);

    let unfocusable = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    unfocusable.0.lock().unwrap().focus_control_error = Some(blocked("ax_control_not_focusable"));
    let controls = ManagedAxControls::with_readback_timeout(unfocusable.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:ax_control_not_focusable"
    );
    assert!(unfocusable.events().iter().any(|e| e == "window_key:0x35"));
}

#[test]
fn sidebar_grouping_timeouts_report_exact_unconfirmed_codes_and_send_escape_cleanup() {
    let menu_stuck = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    menu_stuck.0.lock().unwrap().open_menu_succeeds = false;
    let controls =
        ManagedAxControls::with_readback_timeout(menu_stuck.clone(), Duration::from_millis(35));
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "unconfirmed:sidebar_customize_menu_open"
    );

    let submenu_stuck = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    submenu_stuck.0.lock().unwrap().submenu_opens_on_right_arrow = false;
    let controls =
        ManagedAxControls::with_readback_timeout(submenu_stuck.clone(), Duration::from_millis(35));
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "unconfirmed:sidebar_grouping_submenu_open"
    );
    assert_eq!(
        submenu_stuck
            .events()
            .iter()
            .filter(|e| e.as_str() == "window_key:0x35")
            .count(),
        2
    );

    let readback_stuck = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    readback_stuck.0.lock().unwrap().option_press_closes_menu = false;
    let controls =
        ManagedAxControls::with_readback_timeout(readback_stuck.clone(), Duration::from_millis(35));
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "unconfirmed:sidebar_grouping_readback"
    );
    assert_eq!(
        readback_stuck
            .events()
            .iter()
            .filter(|e| e.as_str() == "window_key:0x35")
            .count(),
        2
    );
}

#[test]
fn live_executor_dispatches_sidebar_grouping_and_preserves_sidebar_scroll() {
    let driver = RecordingOsDriver::new(true);
    let groups = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    let executor = LiveHostActionExecutor::with_managed_controls(
        driver.clone(),
        ManagedAxControls::new(groups.clone()),
    );
    let sidebar = SidebarAndArchiveProvider::default();
    let scroll = LiveHostActionExecutor::with_managed_controls(
        driver.clone(),
        ManagedAxControls::new(sidebar.clone()),
    );

    let status_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-group-by-status".into(),
    };
    let project_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-group-by-project".into(),
    };
    let scroll_up_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-scroll-up".into(),
    };
    let scroll_down_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-scroll-down".into(),
    };
    let wrong_adapter_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "sidebar-group-by-status".into(),
    };

    let r_status = executor.execute("antigravity", "AG15", &status_cmd);
    assert_eq!(r_status.outcome, "executed", "{r_status:?}");

    let r_project = executor.execute("antigravity", "AG17", &project_cmd);
    assert_eq!(r_project.outcome, "executed", "{r_project:?}");

    let r_scroll_up = scroll.execute("antigravity", "AG15", &scroll_up_cmd);
    assert_eq!(r_scroll_up.outcome, "executed", "{r_scroll_up:?}");

    let r_scroll_down = scroll.execute("antigravity", "AG17", &scroll_down_cmd);
    assert_eq!(r_scroll_down.outcome, "executed", "{r_scroll_down:?}");

    let r_wrong = executor.execute("codex", "CX15", &wrong_adapter_cmd);
    assert_eq!(r_wrong.outcome, "blocked", "{r_wrong:?}");
    assert_eq!(r_wrong.detail, "unsupported_agent_command");

    assert!(groups.events().contains(&"press:Status".into()));
    assert!(groups.events().contains(&"press:Project".into()));
    assert_eq!(
        sidebar.0.lock().unwrap().events,
        [
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Previous",
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Next",
        ]
    );
    assert_eq!(
        driver.events(),
        vec![RecordedOsEvent::CheckAccessibilityTrusted; 4]
    );
    let untrusted_driver = RecordingOsDriver::new(false);
    let untrusted_exec = LiveHostActionExecutor::new(untrusted_driver.clone());
    let r_untrusted = untrusted_exec.execute("antigravity", "AG15", &status_cmd);
    assert_eq!(r_untrusted.outcome, "blocked", "{r_untrusted:?}");
    assert_eq!(r_untrusted.detail, "accessibility_untrusted");
    assert_eq!(
        untrusted_driver.events(),
        [RecordedOsEvent::CheckAccessibilityTrusted]
    );
}

#[test]
fn new_conversation_in_project_prefers_web_title_then_first_visible_or_targeted_cmd_n() {
    for (title, expected) in [
        (
            "Chat - responsay-macos - Antigravity",
            "press:New Conversation in Workspace",
        ),
        ("micro-input - Antigravity", "press:在项目中新建对话"),
        ("Other - Antigravity", "press:New Conversation in Project"),
        ("", "press:在项目中新建对话"),
    ] {
        let provider = Provider::antigravity();
        {
            let mut state = provider.0.lock().unwrap();
            state.window.identity.title = "micro-input - Antigravity".into();
            for (idx, (role, label)) in [
                ("AXWebArea", title),
                ("AXButton", "agent-fleet"),
                ("AXPopUpButton", "Project options"),
                ("AXLink", "New Conversation in Project"),
                ("AXButton", "responsay-macos"),
                ("AXLink", "New Conversation in Workspace"),
                ("AXButton", "micro-input"),
                ("AXButton", "项目选项"),
                ("AXButton", "在项目中新建对话"),
            ]
            .into_iter()
            .enumerate()
            {
                state.window.controls.push(ManagedControl {
                    id: idx as u64 + 10,
                    role: role.into(),
                    label: label.into(),
                    enabled: true,
                    pressable: true,
                    focused: false,
                    editable: false,
                    expanded: None,
                });
            }
        }
        let driver = RecordingOsDriver::new(true);
        let executor =
            LiveHostActionExecutor::with_managed_controls(driver.clone(), provider.controls());
        let action = ResolvedHostAction::AgentCommand {
            adapter: "antigravity".into(),
            command: "new-conversation-in-project".into(),
        };
        let receipt = executor.execute("test", "button", &action);
        assert_eq!(receipt.outcome, "executed", "{receipt:?}");
        assert_eq!(
            provider.events(),
            ["capture:com.google.antigravity", expected]
        );
        assert_eq!(
            driver.events(),
            [
                RecordedOsEvent::CheckAccessibilityTrusted,
                RecordedOsEvent::OpenApplication("com.google.antigravity".into())
            ]
        );
        if title == "micro-input - Antigravity" {
            for (enabled, pressable) in [(false, true), (true, false)] {
                {
                    let mut state = provider.0.lock().unwrap();
                    let active = state.window.controls.last_mut().unwrap();
                    active.enabled = enabled;
                    active.pressable = pressable;
                }
                assert!(executor.execute("test", "button", &action).succeeded());
                assert_eq!(provider.events().last().unwrap(), "targeted_shortcut");
            }
        }
        provider.0.lock().unwrap().window.controls.truncate(2);
        assert!(executor.execute("test", "button", &action).succeeded());
        assert_eq!(provider.events().last().unwrap(), "targeted_shortcut");
        assert_eq!(
            provider.0.lock().unwrap().last_shortcut,
            Some((0x2D, vec!["command".into()]))
        );
        driver.set_accessibility_trusted(false);
        let before = provider.events();
        assert_eq!(
            executor.execute("test", "button", &action).detail,
            "accessibility_untrusted"
        );
        assert_eq!(provider.events(), before);
    }
}

#[test]
fn codex_dial_commands_use_the_managed_popover_without_global_keys() {
    for (command, event) in [
        ("effort-down", "window_key:arrow_left"),
        ("effort-up", "window_key:arrow_right"),
        ("toggle-fast-mode", "press:Enable fast mode"),
    ] {
        let provider = Provider::codex();
        provider
            .0
            .lock()
            .unwrap()
            .window
            .controls
            .push(ManagedControl {
                id: 10,
                role: "AXPopUpButton".into(),
                label: "GPT-4o Standard".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        let driver = RecordingOsDriver::new(true);
        let executor =
            LiveHostActionExecutor::with_managed_controls(driver.clone(), provider.controls());
        let receipt = executor.execute(
            "Codex",
            "AG00",
            &ResolvedHostAction::AgentCommand {
                adapter: "codex".into(),
                command: command.into(),
            },
        );
        assert!(receipt.succeeded(), "{receipt:?}");
        assert_eq!(receipt.detail, format!("codex/{command}"));
        assert!(
            provider.events().contains(&event.to_owned()),
            "{:?}",
            provider.events()
        );
        assert_eq!(
            driver.events(),
            [RecordedOsEvent::CheckAccessibilityTrusted]
        );
    }
}

#[test]
fn focus_input_fast_path_skips_full_crawls_when_focused_textarea_is_already_valid() {
    struct FastPathState {
        identity: ManagedWindowIdentity,
        focused_input: Option<ManagedControl>,
        window_controls: Vec<ManagedControl>,
        captures: usize,
        reads: usize,
        fast_captures: usize,
        fast_reads: usize,
        read_controls: usize,
        focus_calls: Vec<u64>,
        read_control_unfocused_remaining: usize,
    }

    #[derive(Clone)]
    struct FastPathProvider(Arc<Mutex<FastPathState>>);

    impl ManagedAxProvider for FastPathProvider {
        fn capture(
            &mut self,
            bundle_id: &str,
            _scope: CaptureScope,
            activation: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            assert_eq!(activation, WindowActivationPolicy::InteractiveBringToFront);
            let mut st = self.0.lock().unwrap();
            assert_eq!(bundle_id, st.identity.bundle_id);
            st.captures += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.window_controls.clone(),
            })
        }

        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            assert_eq!(*target, st.identity);
            st.reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.window_controls.clone(),
            })
        }

        fn read_control(
            &mut self,
            target: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            let mut st = self.0.lock().unwrap();
            assert_eq!(*target, st.identity);
            st.read_controls += 1;
            let mut item = st
                .window_controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| blocked("ax_control_removed"))?;
            if st.read_control_unfocused_remaining > 0 {
                st.read_control_unfocused_remaining -= 1;
                item.focused = false;
            } else {
                item.focused = true;
            }
            Ok(item)
        }

        fn read_focused_input(
            &mut self,
            target: &ManagedWindowIdentity,
        ) -> Result<Option<ManagedControl>, String> {
            let mut st = self.0.lock().unwrap();
            assert_eq!(*target, st.identity);
            st.fast_reads += 1;
            Ok(st.focused_input.clone())
        }

        fn try_capture_focused_input(
            &mut self,
            bundle_id: &str,
            activation: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindowIdentity, ManagedControl)>, String> {
            assert_eq!(activation, WindowActivationPolicy::InteractiveBringToFront);
            let mut st = self.0.lock().unwrap();
            assert_eq!(bundle_id, st.identity.bundle_id);
            st.fast_captures += 1;
            Ok(st
                .focused_input
                .clone()
                .map(|control| (st.identity.clone(), control)))
        }

        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }

        fn focus(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            assert_eq!(*target, st.identity);
            st.focus_calls.push(control);
            Ok(())
        }

        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }

        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }

        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }

        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
    }

    let focused_textarea = ManagedControl {
        id: 42,
        role: "AXTextArea".into(),
        label: String::new(),
        enabled: true,
        pressable: false,
        editable: true,
        focused: true,
        expanded: None,
    };
    let provider = FastPathProvider(Arc::new(Mutex::new(FastPathState {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 30483,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        focused_input: Some(focused_textarea.clone()),
        window_controls: vec![focused_textarea],
        captures: 0,
        reads: 0,
        fast_captures: 0,
        fast_reads: 0,
        read_controls: 0,
        focus_calls: Vec::new(),
        read_control_unfocused_remaining: 0,
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(200));

    // 1. focus_input hits try_capture_focused_input and skips BOTH full crawls.
    controls.focus_input("antigravity").unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.fast_captures, 1);
        assert_eq!(
            st.captures, 0,
            "must bypass full capture crawl on focused input"
        );
        assert_eq!(st.reads, 0, "must bypass full read crawl on focused input");
        assert_eq!(st.focus_calls, vec![42]);
        assert_eq!(st.read_controls, 1);
    }

    // 2. shortcut and insert_prompt hit try_capture_focused_input, skipping full capture AND
    // skipping redundant confirm_focused_input (provider.shortcut / insert_text verify live focus).
    controls
        .shortcut("antigravity", 0x28, &["command".into()])
        .unwrap();
    controls.insert_prompt("antigravity", "hello").unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.fast_captures, 3);
        assert_eq!(
            st.captures, 0,
            "focused shortcut and insert_prompt must bypass full capture crawl"
        );
        assert_eq!(st.reads, 0);
        assert_eq!(
            st.focus_calls,
            vec![42],
            "focused shortcut and insert_prompt must not run redundant focus()"
        );
        assert_eq!(
            st.read_controls, 1,
            "focused shortcut and insert_prompt must not run redundant read_control()"
        );
    }

    // 2b. scroll(jump_to_bottom) hits read_focused_input inside focus_in_window, avoiding 2nd full crawl.
    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.google.antigravity".into(),
            delta_lines: 0,
            jump_to_bottom: true,
            sidebar: false,
        })
        .unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.captures, 1);
        assert_eq!(st.fast_reads, 1);
        assert_eq!(st.reads, 0, "focus_in_window must bypass full read crawl");
    }

    // 3. Adaptive short backoff confirms on 2nd read_control well below the old 25ms first sleep.
    {
        let mut st = provider.0.lock().unwrap();
        st.read_control_unfocused_remaining = 1;
        st.read_controls = 0;
    }
    let started = std::time::Instant::now();
    controls.focus_input("antigravity").unwrap();
    let elapsed = started.elapsed();
    assert_eq!(provider.0.lock().unwrap().read_controls, 2);
    assert!(
        elapsed < Duration::from_millis(20),
        "adaptive short backoff should confirm well under 25ms, took {elapsed:?}"
    );

    // 4. When no input is focused, fast path falls back to full capture + read and rejects ambiguity.
    {
        let mut st = provider.0.lock().unwrap();
        st.focused_input = None;
        st.window_controls = vec![
            ManagedControl {
                id: 10,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 11,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: false,
                expanded: None,
            },
        ];
        st.reads = 0;
    }
    assert_eq!(
        controls.focus_input("antigravity").unwrap_err(),
        "blocked:ambiguous_or_missing_input"
    );
    assert_eq!(provider.0.lock().unwrap().reads, 1);
}

#[test]
fn antigravity_submit_while_recording_or_finalizing_presses_send_directly_and_releases_lease() {
    #[derive(Clone)]
    struct AgVoiceState {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        events: Vec<String>,
        retained: Vec<ManagedWindowIdentity>,
        send_clears_recording: bool,
    }
    #[derive(Clone)]
    struct AgVoiceProvider(Arc<Mutex<AgVoiceState>>);
    impl ManagedAxProvider for AgVoiceProvider {
        fn capture(
            &mut self,
            bundle_id: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.events.push(format!("capture:{bundle_id}"));
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            let label = st
                .controls
                .iter()
                .find(|c| c.id == control)
                .map(|c| c.label.clone())
                .unwrap_or_default();
            st.events.push(format!("press:{label}"));
            if label == "Record voice memo" {
                if let Some(c) = st.controls.iter_mut().find(|c| c.id == control) {
                    c.label = "Stop recording".into();
                }
            } else if label == "Stop recording" {
                if let Some(c) = st.controls.iter_mut().find(|c| c.id == control) {
                    c.label = "Record voice memo".into();
                }
            } else if label == "Send" && st.send_clears_recording {
                st.controls.retain(|c| c.label != "Stop recording");
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if let Some(c) = st.controls.iter_mut().find(|c| c.id == control) {
                c.focused = true;
            }
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            self.0.lock().unwrap().events.push("submit".into());
            Ok(())
        }
        fn retain_target(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
            self.0.lock().unwrap().retained.push(target.clone());
            Ok(())
        }
        fn release_target(&mut self, target: &ManagedWindowIdentity) {
            self.0.lock().unwrap().retained.retain(|t| t != target);
        }
    }

    let make_controls = |mic_label: &str, include_send: bool| {
        let mut ctrls = vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: mic_label.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
        if include_send {
            ctrls.push(ManagedControl {
                id: 3,
                role: "AXButton".into(),
                label: "Send".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        }
        ctrls
    };

    // 1. Recording + enabled Send: presses Send directly and releases dictation lease.
    let provider = AgVoiceProvider(Arc::new(Mutex::new(AgVoiceState {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 30483,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: make_controls("Record voice memo", true),
        events: Vec::new(),
        retained: Vec::new(),
        send_clears_recording: true,
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(80));
    controls.start_dictation("antigravity").unwrap();
    assert_eq!(provider.0.lock().unwrap().retained.len(), 1);
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert!(
            st.retained.is_empty(),
            "direct voice-send must release dictation lease"
        );
        assert!(st.events.iter().any(|e| e == "press:Send"));
        assert!(
            !st.events.iter().any(|e| e == "press:Stop recording"),
            "must press Send directly instead of stopping separately"
        );
    }

    // 2. Finalizing + enabled Send: presses Send directly without timing out on dictation readback.
    {
        let mut st = provider.0.lock().unwrap();
        st.events.clear();
        st.controls = vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXGroup".into(),
                label: "Finalizing...".into(),
                enabled: true,
                pressable: false,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 3,
                role: "AXButton".into(),
                label: "Send".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ];
    }
    controls.submit("antigravity", None).unwrap();
    assert!(provider
        .0
        .lock()
        .unwrap()
        .events
        .iter()
        .any(|e| e == "press:Send"));

    // 3. Recording + NO Send button: falls back to stopping dictation first, then submitting.
    {
        let mut st = provider.0.lock().unwrap();
        st.events.clear();
        st.controls = make_controls("Stop recording", false);
    }
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert!(st.events.iter().any(|e| e == "press:Stop recording"));
        assert!(st.events.iter().any(|e| e == "submit"));
    }

    // 4. Direct voice-send readback timeout retains dictation lease fail-closed.
    {
        let mut st = provider.0.lock().unwrap();
        st.events.clear();
        st.controls = make_controls("Stop recording", true);
        st.send_clears_recording = false;
    }
    let err = controls.submit("antigravity", None).unwrap_err();
    assert_eq!(err, "unconfirmed:dictation_submit_readback");
    assert!(!provider.0.lock().unwrap().retained.is_empty());
}

#[test]
fn focused_composer_fast_path_bypasses_full_capture_and_read_for_submit_dictation_and_live_voice() {
    #[derive(Clone)]
    struct ComposerFastState {
        identity: ManagedWindowIdentity,
        composer_controls: Vec<ManagedControl>,
        composer_enabled: bool,
        full_captures: usize,
        full_reads: usize,
        composer_captures: usize,
        composer_reads: usize,
        submits: usize,
    }
    #[derive(Clone)]
    struct ComposerFastProvider(Arc<Mutex<ComposerFastState>>);
    impl ManagedAxProvider for ComposerFastProvider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_captures += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.composer_controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.composer_controls.clone(),
            })
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            let st = self.0.lock().unwrap();
            st.composer_controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_captures += 1;
            if !st.composer_enabled {
                return Ok(None);
            }
            Ok(Some((
                ManagedWindow {
                    identity: st.identity.clone(),
                    controls: st.composer_controls.clone(),
                },
                10,
            )))
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.composer_controls.clone(),
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if let Some(c) = st.composer_controls.iter_mut().find(|c| c.id == control) {
                match c.label.as_str() {
                    "Record voice memo" => c.label = "Stop recording".into(),
                    "Stop recording" => c.label = "Record voice memo".into(),
                    "Start Voice mode" => c.label = "End Voice mode".into(),
                    "End Voice mode" => c.label = "Start Voice mode".into(),
                    _ => {}
                }
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            self.0.lock().unwrap().submits += 1;
            Ok(())
        }
    }

    let provider = ComposerFastProvider(Arc::new(Mutex::new(ComposerFastState {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 30483,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        composer_controls: vec![
            ManagedControl {
                id: 10,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "Record voice memo".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 12,
                role: "AXButton".into(),
                label: "Start Voice mode".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 13,
                role: "AXButton".into(),
                label: "Send".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ],
        composer_enabled: true,
        full_captures: 0,
        full_reads: 0,
        composer_captures: 0,
        composer_reads: 0,
        submits: 0,
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(200));

    // 1. submit(None) uses composer fast path with zero full captures, zero full reads, and zero duplicate composer reads.
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.full_captures, 0);
        assert_eq!(st.full_reads, 0);
        assert_eq!(st.composer_captures, 1);
        assert_eq!(
            st.composer_reads, 0,
            "clean idle focused submit must reuse fresh composer snapshot without duplicate read_composer"
        );
        assert_eq!(st.submits, 1);
    }

    // 2. toggle_dictation uses composer fast path with zero full captures and zero full reads.
    assert_eq!(
        controls.toggle_dictation("antigravity").unwrap(),
        ObservedDictationState::Recording
    );
    assert_eq!(
        controls.toggle_dictation("antigravity").unwrap(),
        ObservedDictationState::Idle
    );
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.full_captures, 0);
        assert_eq!(st.full_reads, 0);
        assert_eq!(st.composer_captures, 3);
    }

    // 3. toggle_live_voice uses composer fast path with zero full captures and zero full reads.
    controls.toggle_live_voice("antigravity").unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.full_captures, 0);
        assert_eq!(st.full_reads, 0);
        assert_eq!(st.composer_captures, 4);
    }

    // 4. When composer fast path returns None, submit falls back cleanly to full capture.
    provider.0.lock().unwrap().composer_enabled = false;
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.full_captures, 1);
        assert_eq!(st.submits, 2);
    }
}

#[test]
fn submit_extends_readback_while_dictation_is_finishing_and_skips_redundant_focus_read() {
    use std::time::Instant;

    #[derive(Clone)]
    struct FinishingState {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        finishing_until: Option<Instant>,
        read_controls: usize,
        submits: usize,
        presses: Vec<u64>,
    }
    #[derive(Clone)]
    struct FinishingProvider(Arc<Mutex<FinishingState>>);
    impl ManagedAxProvider for FinishingProvider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.read_composer(&ManagedWindowIdentity {
                bundle_id: String::new(),
                pid: 0,
                window_id: 0,
                scope_id: 0,
                title: String::new(),
            })
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            if let Some(until) = st.finishing_until {
                if Instant::now() >= until {
                    st.finishing_until = None;
                    if let Some(c) = st.controls.iter_mut().find(|c| c.id == 2) {
                        c.label = "Record voice memo".into();
                        c.pressable = true;
                    }
                }
            }
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let st = self.0.lock().unwrap();
            Ok(Some((
                ManagedWindow {
                    identity: st.identity.clone(),
                    controls: st.controls.clone(),
                },
                1,
            )))
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            let mut st = self.0.lock().unwrap();
            st.read_controls += 1;
            st.controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            st.presses.push(control);
            if control == 2 {
                if let Some(c) = st.controls.iter_mut().find(|c| c.id == 2) {
                    c.label = "Finalizing...".into();
                    c.pressable = false;
                }
                st.finishing_until = Some(Instant::now() + Duration::from_millis(140));
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            self.0.lock().unwrap().submits += 1;
            Ok(())
        }
    }

    let base_controls = |mic_label: &str, focused: bool| {
        vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: mic_label.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ]
    };

    // 1. Idle focused composer skips redundant read_control before provider.submit.
    let provider = FinishingProvider(Arc::new(Mutex::new(FinishingState {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 30483,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: base_controls("Record voice memo", true),
        finishing_until: None,
        read_controls: 0,
        submits: 0,
        presses: Vec::new(),
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(100));
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.submits, 1);
        assert_eq!(
            st.read_controls, 0,
            "idle focused composer must skip redundant confirm_focused_input read_control"
        );
    }

    // 2. When focus is lost before stop_in_window completes, submit still falls back to read_control.
    {
        let mut st = provider.0.lock().unwrap();
        st.controls = base_controls("Record voice memo", false);
    }
    assert!(controls.submit("antigravity", None).is_err());
    assert!(
        provider.0.lock().unwrap().read_controls > 0,
        "lost focus must still invoke confirm_focused_input validation"
    );

    // 3. When Stop Recording transitions to Finalizing... beyond the 100ms base timeout (140ms),
    // confirm_dictation_state extends the finishing budget and submits cleanly once Idle returns.
    {
        let mut st = provider.0.lock().unwrap();
        st.controls = base_controls("Stop recording voice memo", true);
        st.submits = 0;
        st.presses.clear();
    }
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.presses, vec![2]);
        assert_eq!(st.submits, 1);
    }
}

#[test]
fn submit_rediscovers_remounted_input_after_stop_and_avoids_full_read_in_unfocused_focus_in_window()
{
    use std::time::Instant;

    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        composer_capture_enabled: bool,
        finishing_until: Option<Instant>,
        remount_on_idle: bool,
        full_captures: usize,
        full_reads: usize,
        composer_reads: usize,
        submitted_controls: Vec<u64>,
    }
    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);
    impl ManagedAxProvider for Provider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_captures += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_reads += 1;
            if let Some(until) = st.finishing_until {
                if Instant::now() >= until {
                    st.finishing_until = None;
                    if let Some(c) = st.controls.iter_mut().find(|c| c.id == 2) {
                        c.label = "Record voice memo".into();
                        c.enabled = true;
                        c.pressable = true;
                    }
                    if st.remount_on_idle {
                        st.remount_on_idle = false;
                        // Simulate React remounting the textarea with a new element ID after stop.
                        st.controls.retain(|c| c.id != 1);
                        st.controls.push(ManagedControl {
                            id: 99,
                            role: "AXTextArea".into(),
                            label: String::new(),
                            enabled: true,
                            pressable: false,
                            editable: true,
                            focused: false,
                            expanded: None,
                        });
                    }
                }
            }
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let st = self.0.lock().unwrap();
            if !st.composer_capture_enabled {
                return Ok(None);
            }
            let focused_id = st
                .controls
                .iter()
                .find(|c| c.role == "AXTextArea" && c.focused)
                .map(|c| c.id);
            Ok(focused_id.map(|id| {
                (
                    ManagedWindow {
                        identity: st.identity.clone(),
                        controls: st.controls.clone(),
                    },
                    id,
                )
            }))
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            let st = self.0.lock().unwrap();
            st.controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if let Some(c) = st.controls.iter_mut().find(|c| c.id == control) {
                match c.label.as_str() {
                    "Stop recording" => {
                        // Transition to disabled idle button while transcribing (> 100ms base timeout).
                        c.label = "Record voice memo".into();
                        c.enabled = false;
                        c.pressable = false;
                        st.finishing_until = Some(Instant::now() + Duration::from_millis(140));
                    }
                    "Record voice memo" => {
                        c.label = "Stop recording".into();
                    }
                    _ => {}
                }
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            let Some(c) = st.controls.iter_mut().find(|c| c.id == control) else {
                return Err("blocked:ax_control_removed".into());
            };
            c.focused = true;
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            self.0.lock().unwrap().submitted_controls.push(control);
            Ok(())
        }
    }

    let make_controls = |mic_label: &str, focused: bool| {
        vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: mic_label.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ]
    };

    // 1. Stop recording transitions to disabled "Record voice memo" for 140ms (> 100ms timeout)
    // and remounts AXTextArea from id=1 to id=99. Submit must extend finishing budget and
    // rediscover id=99 via focus_in_window instead of failing with blocked:ax_control_removed.
    let provider = Provider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 30483,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: make_controls("Stop recording", true),
        composer_capture_enabled: true,
        finishing_until: None,
        remount_on_idle: true,
        full_captures: 0,
        full_reads: 0,
        composer_reads: 0,
        submitted_controls: Vec::new(),
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(100));
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.submitted_controls, vec![99]);
        assert_eq!(st.full_captures, 0);
        assert_eq!(st.full_reads, 0);
    }

    // 2. Unfocused fallback path: capture runs once, focus_in_window uses read_composer with 0 full reads.
    {
        let mut st = provider.0.lock().unwrap();
        st.controls = make_controls("Record voice memo", false);
        st.composer_capture_enabled = false;
        st.full_captures = 0;
        st.full_reads = 0;
        st.composer_reads = 0;
        st.submitted_controls.clear();
    }
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.full_captures, 1);
        assert_eq!(
            st.full_reads, 0,
            "focus_in_window must use read_composer instead of a second full-window read"
        );
        assert!(st.composer_reads >= 2);
        assert_eq!(st.submitted_controls, vec![1]);
    }

    // 3. start_dictation and stop_dictation use focused composer fast path with 0 full captures.
    {
        let mut st = provider.0.lock().unwrap();
        st.controls = make_controls("Record voice memo", true);
        st.composer_capture_enabled = true;
        st.full_captures = 0;
        st.full_reads = 0;
    }
    controls.start_dictation("antigravity").unwrap();
    assert!(controls.stop_dictation("antigravity").unwrap());
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.full_captures, 0);
        assert_eq!(st.full_reads, 0);
    }
}

#[test]
fn shortcut_and_insert_prompt_fast_path_bypass_full_capture_and_fall_back_on_invalid_or_unfocused_input(
) {
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        fast_result: Option<(ManagedWindowIdentity, ManagedControl)>,
        window_controls: Vec<ManagedControl>,
        full_captures: usize,
        full_reads: usize,
        fast_captures: usize,
        focus_calls: Vec<u64>,
        read_controls: usize,
        shortcuts: Vec<(u64, u16, Vec<String>)>,
        inserts: Vec<(u64, String)>,
    }

    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);

    impl ManagedAxProvider for Provider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_captures += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.window_controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.window_controls.clone(),
            })
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            let mut st = self.0.lock().unwrap();
            st.read_controls += 1;
            st.window_controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn try_capture_focused_input(
            &mut self,
            _: &str,
            activation: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindowIdentity, ManagedControl)>, String> {
            assert_eq!(activation, WindowActivationPolicy::InteractiveBringToFront);
            let mut st = self.0.lock().unwrap();
            st.fast_captures += 1;
            Ok(st.fast_result.clone())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            st.focus_calls.push(control);
            if let Some(c) = st.window_controls.iter_mut().find(|c| c.id == control) {
                c.focused = true;
            }
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
            key: u16,
            modifiers: &[String],
        ) -> Result<(), String> {
            self.0
                .lock()
                .unwrap()
                .shortcuts
                .push((control, key, modifiers.to_vec()));
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
            text: &str,
        ) -> Result<(), String> {
            self.0
                .lock()
                .unwrap()
                .inserts
                .push((control, text.to_string()));
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
    }

    let identity = ManagedWindowIdentity {
        bundle_id: "com.google.antigravity".into(),
        pid: 4242,
        window_id: 1,
        scope_id: 0,
        title: "Antigravity".into(),
    };
    let focused_textarea = ManagedControl {
        id: 77,
        role: "AXTextArea".into(),
        label: String::new(),
        enabled: true,
        pressable: false,
        editable: true,
        focused: true,
        expanded: None,
    };
    let provider = Provider(Arc::new(Mutex::new(State {
        identity: identity.clone(),
        fast_result: Some((identity.clone(), focused_textarea.clone())),
        window_controls: vec![focused_textarea.clone()],
        full_captures: 0,
        full_reads: 0,
        fast_captures: 0,
        focus_calls: Vec::new(),
        read_controls: 0,
        shortcuts: Vec::new(),
        inserts: Vec::new(),
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(200));

    // 1. Live focused AXTextArea: 0 full captures, 0 full reads, 0 focus(), 0 read_control().
    controls
        .shortcut("antigravity", 0x2d, &["command".into()])
        .unwrap();
    controls.insert_prompt("antigravity", "ping").unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.fast_captures, 2);
        assert_eq!(st.full_captures, 0);
        assert_eq!(st.full_reads, 0);
        assert!(st.focus_calls.is_empty());
        assert_eq!(st.read_controls, 0);
        assert_eq!(st.shortcuts, vec![(77, 0x2d, vec!["command".to_string()])]);
        assert_eq!(st.inserts, vec![(77, "ping".to_string())]);
    }

    // 2. Fallback when try_capture_focused_input returns None, wrong bundle, or unfocused control.
    let bad_cases = [
        None,
        Some((
            ManagedWindowIdentity {
                bundle_id: "com.openai.codex".into(),
                ..identity.clone()
            },
            focused_textarea.clone(),
        )),
        Some((
            identity.clone(),
            ManagedControl {
                focused: false,
                ..focused_textarea.clone()
            },
        )),
        Some((
            identity.clone(),
            ManagedControl {
                role: "AXTextField".into(),
                ..focused_textarea.clone()
            },
        )),
    ];
    for (idx, bad) in bad_cases.into_iter().enumerate() {
        {
            let mut st = provider.0.lock().unwrap();
            st.fast_result = bad;
            st.window_controls = vec![ManagedControl {
                focused: false,
                ..focused_textarea.clone()
            }];
            st.full_captures = 0;
            st.focus_calls.clear();
            st.read_controls = 0;
        }
        controls
            .shortcut("antigravity", 0x2d, &["command".into()])
            .unwrap();
        {
            let st = provider.0.lock().unwrap();
            assert_eq!(st.full_captures, 1, "case {idx} must fall back to capture");
            assert_eq!(st.focus_calls, vec![77], "case {idx} must confirm focus");
            assert!(st.read_controls >= 1, "case {idx} must read back focus");
        }
    }
}

#[test]
fn submit_still_reads_composer_when_dictation_lease_is_active() {
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        composer_captures: usize,
        composer_reads: usize,
        submits: usize,
    }
    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);
    impl ManagedAxProvider for Provider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.read_composer(target)
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_captures += 1;
            Ok(Some((
                ManagedWindow {
                    identity: st.identity.clone(),
                    controls: st.controls.clone(),
                },
                10,
            )))
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            self.0
                .lock()
                .unwrap()
                .controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if let Some(c) = st.controls.iter_mut().find(|c| c.id == control) {
                match c.label.as_str() {
                    "Record voice memo" => c.label = "Stop recording".into(),
                    "Stop recording" => c.label = "Record voice memo".into(),
                    _ => {}
                }
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            self.0.lock().unwrap().submits += 1;
            Ok(())
        }
    }

    let provider = Provider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 5151,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![
            ManagedControl {
                id: 10,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "Record voice memo".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ],
        composer_captures: 0,
        composer_reads: 0,
        submits: 0,
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(200));

    // Acquire an active dictation lease, then externally return button to Idle (e.g. user clicked stop).
    controls.start_dictation("antigravity").unwrap();
    {
        let mut st = provider.0.lock().unwrap();
        st.controls[1].label = "Record voice memo".into();
        st.composer_captures = 0;
        st.composer_reads = 0;
    }

    // With an active lease, submit must still re-read composer rather than skipping read_composer.
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.composer_captures, 1);
        assert_eq!(
            st.composer_reads, 1,
            "active dictation lease must still trigger live read_composer verification"
        );
        assert_eq!(st.submits, 1);
    }

    // Now that the lease is released, a clean idle submit skips duplicate read_composer.
    {
        let mut st = provider.0.lock().unwrap();
        st.composer_captures = 0;
        st.composer_reads = 0;
    }
    controls.submit("antigravity", None).unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.composer_captures, 1);
        assert_eq!(st.composer_reads, 0);
        assert_eq!(st.submits, 2);
    }
}

#[test]
fn antigravity_disabled_idle_dictation_control_does_not_block_unowned_submit_and_waits_when_owned()
{
    use std::time::Instant;
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        finishing_until: Option<Instant>,
        submits: usize,
        composer_reads: usize,
        retained: Vec<ManagedWindowIdentity>,
    }
    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);
    impl ManagedAxProvider for Provider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.read_composer(target)
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_reads += 1;
            if let Some(until) = st.finishing_until {
                if Instant::now() >= until {
                    st.finishing_until = None;
                    if let Some(c) = st.controls.iter_mut().find(|c| c.id == 2) {
                        c.label = "Record voice memo".into();
                        c.enabled = true;
                        c.pressable = true;
                    }
                }
            }
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let st = self.0.lock().unwrap();
            Ok(Some((
                ManagedWindow {
                    identity: st.identity.clone(),
                    controls: st.controls.clone(),
                },
                1,
            )))
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            self.0
                .lock()
                .unwrap()
                .controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if let Some(c) = st.controls.iter_mut().find(|c| c.id == control) {
                match c.label.as_str() {
                    "Record voice memo" => c.label = "Stop recording".into(),
                    "Stop recording" => c.label = "Record voice memo".into(),
                    _ => {}
                }
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            self.0.lock().unwrap().submits += 1;
            Ok(())
        }
        fn retain_target(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
            self.0.lock().unwrap().retained.push(target.clone());
            Ok(())
        }
        fn release_target(&mut self, target: &ManagedWindowIdentity) {
            self.0.lock().unwrap().retained.retain(|t| t != target);
        }
    }

    let provider = Provider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 30483,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: "Record voice memo".into(),
                enabled: false,
                pressable: false,
                editable: false,
                focused: false,
                expanded: None,
            },
        ],
        finishing_until: None,
        submits: 0,
        composer_reads: 0,
        retained: Vec::new(),
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(100));

    // 1. Unowned permanently disabled idle mic button must NOT block sending typed text.
    controls
        .submit("antigravity", None)
        .expect("unowned disabled Record voice memo must not block submit");
    assert_eq!(provider.0.lock().unwrap().submits, 1);
    assert_eq!(provider.0.lock().unwrap().composer_reads, 0);

    // Starting dictation itself must still fail closed when mic button is disabled.
    assert_eq!(
        controls.start_dictation("antigravity"),
        Err("blocked:dictation_control_unavailable".into())
    );

    // 2. Owned dictation lease where mic button transitioned to disabled "Record voice memo"
    // while finalizing (> 100ms base timeout) must wait for Idle and then submit.
    {
        let mut st = provider.0.lock().unwrap();
        st.controls[1].enabled = true;
        st.controls[1].pressable = true;
    }
    controls.start_dictation("antigravity").unwrap();
    {
        let mut st = provider.0.lock().unwrap();
        st.controls[1].label = "Record voice memo".into();
        st.controls[1].enabled = false;
        st.controls[1].pressable = false;
        st.finishing_until = Some(Instant::now() + Duration::from_millis(140));
    }
    controls
        .submit("antigravity", None)
        .expect("owned disabled Record voice memo while finalizing must wait and submit");
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.submits, 2);
        assert!(st.retained.is_empty(), "lease must be released after Idle");
        assert!(
            st.controls[1].enabled,
            "must have waited until mic re-enabled"
        );
    }
}

#[test]
fn antigravity_direct_voice_send_waits_through_finishing_before_releasing_lease() {
    use std::time::Instant;
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        finishing_until: Option<Instant>,
        retained: Vec<ManagedWindowIdentity>,
    }
    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);
    impl ManagedAxProvider for Provider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.read_composer(target)
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            if let Some(until) = st.finishing_until {
                if Instant::now() >= until {
                    st.finishing_until = None;
                    if let Some(c) = st.controls.iter_mut().find(|c| c.id == 2) {
                        c.label = "Record voice memo".into();
                        c.enabled = true;
                        c.pressable = true;
                    }
                }
            }
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            let label = st
                .controls
                .iter()
                .find(|c| c.id == control)
                .map(|c| c.label.clone())
                .unwrap_or_default();
            if label == "Record voice memo" {
                if let Some(c) = st.controls.iter_mut().find(|c| c.id == control) {
                    c.label = "Stop recording".into();
                }
            } else if label == "Send" {
                if let Some(c) = st.controls.iter_mut().find(|c| c.id == 2) {
                    c.label = "Finalizing...".into();
                    c.enabled = false;
                    c.pressable = false;
                }
                st.finishing_until = Some(Instant::now() + Duration::from_millis(140));
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn retain_target(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
            self.0.lock().unwrap().retained.push(target.clone());
            Ok(())
        }
        fn release_target(&mut self, target: &ManagedWindowIdentity) {
            self.0.lock().unwrap().retained.retain(|t| t != target);
        }
    }

    let provider = Provider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 30483,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: "Record voice memo".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
            ManagedControl {
                id: 3,
                role: "AXButton".into(),
                label: "Send".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ],
        finishing_until: None,
        retained: Vec::new(),
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(100));
    controls.start_dictation("antigravity").unwrap();
    controls.submit("antigravity", None).unwrap();
    let st = provider.0.lock().unwrap();
    assert_eq!(
        st.controls[1].label, "Record voice memo",
        "direct voice-send must wait until Finalizing... clears before returning and releasing lease"
    );
    assert!(st.retained.is_empty());
}

#[test]
fn submit_with_prompt_uses_focused_composer_fast_path_without_full_capture_or_redundant_focus() {
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        full_captures: usize,
        composer_captures: usize,
        composer_reads: usize,
        focus_calls: usize,
        read_controls: usize,
        inserted: Vec<String>,
        submits: usize,
    }
    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);
    impl ManagedAxProvider for Provider {
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_captures += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_captures += 1;
            Ok(Some((
                ManagedWindow {
                    identity: st.identity.clone(),
                    controls: st.controls.clone(),
                },
                10,
            )))
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            let mut st = self.0.lock().unwrap();
            st.read_controls += 1;
            st.controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            self.0.lock().unwrap().focus_calls += 1;
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            text: &str,
        ) -> Result<(), String> {
            self.0.lock().unwrap().inserted.push(text.to_string());
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            self.0.lock().unwrap().submits += 1;
            Ok(())
        }
    }

    let provider = Provider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 5151,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![
            ManagedControl {
                id: 10,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 11,
                role: "AXButton".into(),
                label: "Record voice memo".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            },
        ],
        full_captures: 0,
        composer_captures: 0,
        composer_reads: 0,
        focus_calls: 0,
        read_controls: 0,
        inserted: Vec::new(),
        submits: 0,
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(100));
    controls.submit("antigravity", Some("continue")).unwrap();
    let st = provider.0.lock().unwrap();
    assert_eq!(st.composer_captures, 1);
    assert_eq!(
        st.full_captures, 0,
        "focused submit(Some(prompt)) must bypass full capture crawl"
    );
    assert_eq!(
        st.focus_calls, 0,
        "focused submit(Some(prompt)) must skip redundant confirm_focused_input"
    );
    assert_eq!(st.read_controls, 0);
    assert_eq!(
        st.composer_reads, 1,
        "only the post-insert stop_in_window should read composer"
    );
    assert_eq!(st.inserted, vec!["continue"]);
    assert_eq!(st.submits, 1);
}

#[test]
fn open_side_question_reuses_initial_capture_without_extra_read() {
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        reads: usize,
        focuses: usize,
    }
    #[derive(Clone)]
    struct FastSideQuestionProvider(Arc<Mutex<State>>);
    impl ManagedAxProvider for FastSideQuestionProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.reads += 1;
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: st.controls.clone(),
            })
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            id: u64,
        ) -> Result<ManagedControl, String> {
            let st = self.0.lock().unwrap();
            st.controls
                .iter()
                .find(|c| c.id == id)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, id: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            st.focuses += 1;
            if let Some(c) = st.controls.iter_mut().find(|c| c.id == id) {
                c.focused = true;
            }
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
    }

    let provider = FastSideQuestionProvider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 7001,
            window_id: 1,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![ManagedControl {
            id: 42,
            role: "AXTextArea".into(),
            label: "Side Question Input".into(),
            enabled: true,
            pressable: false,
            editable: true,
            focused: false,
            expanded: None,
        }],
        reads: 0,
        focuses: 0,
    })));
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(120));
    controls.open_side_question("antigravity").unwrap();
    let st = provider.0.lock().unwrap();
    assert_eq!(st.focuses, 1);
    assert_eq!(
        st.reads, 0,
        "open_side_question must reuse initial capture without an immediate full read()"
    );
}

#[test]
fn archive_sidebar_scroll_and_model_picker_keys_skip_full_window_crawls() {
    #[derive(Default)]
    struct State {
        captures: Vec<CaptureScope>,
        identity_captures: usize,
        try_identity_captures: usize,
        archives: usize,
        sidebar_steps: Vec<SidebarStepDirection>,
        window_keys: Vec<u16>,
    }
    #[derive(Clone, Default)]
    struct FastIdentityProvider(Arc<Mutex<State>>);
    impl FastIdentityProvider {
        fn identity(bundle_id: &str) -> ManagedWindowIdentity {
            ManagedWindowIdentity {
                bundle_id: bundle_id.into(),
                pid: 7002,
                window_id: 3,
                scope_id: 0,
                title: "Antigravity".into(),
            }
        }
    }
    impl ManagedAxProvider for FastIdentityProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            bundle_id: &str,
            scope: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            self.0.lock().unwrap().captures.push(scope);
            Ok(ManagedWindow {
                identity: Self::identity(bundle_id),
                controls: vec![],
            })
        }
        fn capture_window_identity(
            &mut self,
            bundle_id: &str,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindowIdentity, String> {
            self.0.lock().unwrap().identity_captures += 1;
            Ok(Self::identity(bundle_id))
        }
        fn try_capture_window_identity(
            &mut self,
            bundle_id: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<ManagedWindowIdentity>, String> {
            self.0.lock().unwrap().try_identity_captures += 1;
            Ok(Some(Self::identity(bundle_id)))
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(ManagedWindow {
                identity: target.clone(),
                controls: vec![],
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn send_window_key(
            &mut self,
            _: &ManagedWindowIdentity,
            key_code: u16,
            _: &[String],
        ) -> Result<(), String> {
            self.0.lock().unwrap().window_keys.push(key_code);
            Ok(())
        }
        fn archive_conversation(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            self.0.lock().unwrap().archives += 1;
            Ok(())
        }
        fn step_sidebar_conversation(
            &mut self,
            _: &ManagedWindowIdentity,
            direction: SidebarStepDirection,
        ) -> Result<(), String> {
            self.0.lock().unwrap().sidebar_steps.push(direction);
            Ok(())
        }
    }

    let provider = FastIdentityProvider::default();
    let controls = ManagedAxControls::new(provider.clone());
    controls.archive_conversation("antigravity").unwrap();
    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.google.antigravity".into(),
            delta_lines: -3,
            sidebar: true,
            jump_to_bottom: false,
        })
        .unwrap();
    controls.send_model_picker_key("antigravity", 0x7E).unwrap();
    controls.send_model_picker_key("antigravity", 0x35).unwrap();

    let st = provider.0.lock().unwrap();
    assert!(
        st.captures.is_empty(),
        "archive, sidebar scroll, and direct window keys must perform 0 tree crawls, got {:?}",
        st.captures
    );
    assert_eq!(st.try_identity_captures, 2);
    assert_eq!(st.identity_captures, 2);
    assert_eq!(st.archives, 1);
    assert_eq!(st.sidebar_steps, vec![SidebarStepDirection::Previous]);
    assert_eq!(st.window_keys, vec![0x7E, 0x35]);
}

#[test]
fn picker_composer_and_active_trigger_fast_paths_bypass_full_window_crawls() {
    struct State {
        identity: ManagedWindowIdentity,
        model_trigger: ManagedControl,
        subagent_trigger: ManagedControl,
        include_model_in_composer: bool,
        captures: Vec<CaptureScope>,
        composer_captures: usize,
        trigger_fast_reads: usize,
        window_keys: Vec<u16>,
    }
    #[derive(Clone)]
    struct FastPickerProvider(Arc<Mutex<State>>);
    impl ManagedAxProvider for FastPickerProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            scope: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.captures.push(scope);
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: vec![st.model_trigger.clone(), st.subagent_trigger.clone()],
            })
        }
        fn capture_window_identity(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindowIdentity, String> {
            Ok(self.0.lock().unwrap().identity.clone())
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_captures += 1;
            let mut controls = vec![ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: String::new(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            }];
            if st.include_model_in_composer {
                controls.push(st.model_trigger.clone());
            }
            Ok(Some((
                ManagedWindow {
                    identity: st.identity.clone(),
                    controls,
                },
                1,
            )))
        }
        fn try_read_active_picker_trigger(
            &mut self,
            _: &str,
            _: &ManagedWindowIdentity,
            trigger_id: u64,
            _: WindowActivationPolicy,
        ) -> Result<Option<ManagedControl>, String> {
            let mut st = self.0.lock().unwrap();
            st.trigger_fast_reads += 1;
            if trigger_id == st.model_trigger.id {
                Ok(Some(st.model_trigger.clone()))
            } else if trigger_id == st.subagent_trigger.id {
                Ok(Some(st.subagent_trigger.clone()))
            } else {
                Ok(None)
            }
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let st = self.0.lock().unwrap();
            Ok(ManagedWindow {
                identity: st.identity.clone(),
                controls: vec![st.model_trigger.clone(), st.subagent_trigger.clone()],
            })
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            id: u64,
        ) -> Result<ManagedControl, String> {
            let st = self.0.lock().unwrap();
            if id == st.model_trigger.id {
                Ok(st.model_trigger.clone())
            } else if id == st.subagent_trigger.id {
                Ok(st.subagent_trigger.clone())
            } else {
                Err("blocked:ax_control_removed".into())
            }
        }
        fn press(&mut self, _: &ManagedWindowIdentity, id: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if id == st.model_trigger.id {
                st.model_trigger.expanded = Some(true);
            } else if id == st.subagent_trigger.id {
                st.subagent_trigger.expanded = Some(true);
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn send_window_key(
            &mut self,
            _: &ManagedWindowIdentity,
            key_code: u16,
            _: &[String],
        ) -> Result<(), String> {
            self.0.lock().unwrap().window_keys.push(key_code);
            Ok(())
        }
    }

    let provider = FastPickerProvider(Arc::new(Mutex::new(State {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 7003,
            window_id: 4,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        model_trigger: ManagedControl {
            id: 20,
            role: "AXPopUpButton".into(),
            label: "Select model: Gemini 2.5 Pro".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        },
        subagent_trigger: ManagedControl {
            id: 30,
            role: "AXPopUpButton".into(),
            label: "Subagents (2)".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        },
        include_model_in_composer: true,
        captures: Vec::new(),
        composer_captures: 0,
        trigger_fast_reads: 0,
        window_keys: Vec::new(),
    })));
    let controls = ManagedAxControls::new(provider.clone());

    // 1. open_model_picker -> effort key -> step -> confirm: ZERO full captures!
    controls.open_model_picker("antigravity").unwrap();
    controls.send_model_picker_key("antigravity", 0x7C).unwrap();
    controls.step_model_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        controls.confirm_model_picker("antigravity").unwrap(),
        ModelPickerConfirmResult::Confirmed
    );
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.composer_captures, 1);
        assert!(
            st.captures.is_empty(),
            "open/effort/step/confirm with active trigger must do 0 full captures, got {:?}",
            st.captures
        );
        assert_eq!(st.trigger_fast_reads, 3);
        assert_eq!(st.window_keys, vec![0x7C, 0x7D, 0x24]);
    }

    // 2. If user closed popup externally (expanded == false), confirm falls back cleanly.
    provider.0.lock().unwrap().model_trigger.expanded = Some(false);
    controls.open_model_picker("antigravity").unwrap();
    provider.0.lock().unwrap().model_trigger.expanded = Some(false);
    assert_eq!(
        controls.confirm_model_picker("antigravity").unwrap(),
        ModelPickerConfirmResult::PopupAlreadyClosed
    );
    assert_eq!(provider.0.lock().unwrap().captures.len(), 1);

    // 3. Subagent picker step + confirm also hit try_read_active_picker_trigger with 0 extra captures.
    provider.0.lock().unwrap().captures.clear();
    provider.0.lock().unwrap().trigger_fast_reads = 0;
    assert_eq!(
        controls.open_subagent_picker("antigravity").unwrap(),
        SubagentOpenResult::PopupOpened
    );
    controls.step_subagent_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        controls.confirm_subagent_picker("antigravity").unwrap(),
        ModelPickerConfirmResult::Confirmed
    );
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.captures, vec![CaptureScope::WindowKey]);
        assert_eq!(st.trigger_fast_reads, 2);
    }
}

#[test]
fn open_subagent_picker_skips_duplicate_full_window_capture_when_scope_is_already_full() {
    #[derive(Default)]
    struct State {
        scope_id: u64,
        captures: Vec<CaptureScope>,
        pressed: Vec<u64>,
    }
    #[derive(Clone, Default)]
    struct ScopeProvider(Arc<Mutex<State>>);
    impl ManagedAxProvider for ScopeProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            bundle_id: &str,
            scope: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.captures.push(scope);
            let controls = if scope == CaptureScope::FullWindow || st.scope_id == 0 {
                vec![ManagedControl {
                    id: 88,
                    role: "AXButton".into(),
                    label: "Open Subagent: Worker".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                }]
            } else {
                vec![]
            };
            Ok(ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: bundle_id.into(),
                    pid: 7004,
                    window_id: 5,
                    scope_id: if scope == CaptureScope::FullWindow {
                        0
                    } else {
                        st.scope_id
                    },
                    title: "Antigravity".into(),
                },
                controls,
            })
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(ManagedWindow {
                identity: target.clone(),
                controls: vec![],
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, id: u64) -> Result<(), String> {
            self.0.lock().unwrap().pressed.push(id);
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
    }

    // Full-window scope (scope_id == 0): only 1 capture, no redundant FullWindow re-capture.
    let full_scope = ScopeProvider(Arc::new(Mutex::new(State {
        scope_id: 0,
        ..Default::default()
    })));
    let controls = ManagedAxControls::new(full_scope.clone());
    assert_eq!(
        controls.open_subagent_picker("antigravity").unwrap(),
        SubagentOpenResult::OpenedDirectly
    );
    assert_eq!(
        full_scope.0.lock().unwrap().captures,
        vec![CaptureScope::WindowKey]
    );
    assert_eq!(full_scope.0.lock().unwrap().pressed, vec![88]);

    // Pane-scoped (scope_id == 7): still widens to FullWindow.
    let pane_scope = ScopeProvider(Arc::new(Mutex::new(State {
        scope_id: 7,
        ..Default::default()
    })));
    let pane_controls = ManagedAxControls::new(pane_scope.clone());
    assert_eq!(
        pane_controls.open_subagent_picker("antigravity").unwrap(),
        SubagentOpenResult::OpenedDirectly
    );
    assert_eq!(
        pane_scope.0.lock().unwrap().captures,
        vec![CaptureScope::WindowKey, CaptureScope::FullWindow]
    );
    assert_eq!(pane_scope.0.lock().unwrap().pressed, vec![88]);
}

#[test]
fn fast_scroll_propagates_unconfirmed_without_double_scroll_and_jump_bypasses_fast_path() {
    struct State {
        fast_result: Option<Result<(), String>>,
        fast_calls: usize,
        captures: usize,
        scrolls: usize,
    }
    #[derive(Clone)]
    struct FastScrollProvider(Arc<Mutex<State>>);
    impl ManagedAxProvider for FastScrollProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            bundle_id: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            self.0.lock().unwrap().captures += 1;
            Ok(ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: bundle_id.into(),
                    pid: 7005,
                    window_id: 6,
                    scope_id: 0,
                    title: "Antigravity".into(),
                },
                controls: vec![ManagedControl {
                    id: 1,
                    role: "AXTextArea".into(),
                    label: String::new(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: true,
                    expanded: None,
                }],
            })
        }
        fn try_fast_scroll(
            &mut self,
            _: &str,
            _: &DialScrollRequest,
            _: WindowActivationPolicy,
        ) -> Option<Result<(), String>> {
            let mut st = self.0.lock().unwrap();
            st.fast_calls += 1;
            st.fast_result.clone()
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(ManagedWindow {
                identity: target.clone(),
                controls: vec![ManagedControl {
                    id: 1,
                    role: "AXTextArea".into(),
                    label: String::new(),
                    enabled: true,
                    pressable: false,
                    editable: true,
                    focused: true,
                    expanded: None,
                }],
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            self.0.lock().unwrap().scrolls += 1;
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
    }

    let provider = FastScrollProvider(Arc::new(Mutex::new(State {
        fast_result: Some(Err("unconfirmed:scroll_dispatched".into())),
        fast_calls: 0,
        captures: 0,
        scrolls: 0,
    })));
    let controls = ManagedAxControls::new(provider.clone());
    let err = controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.google.antigravity".into(),
            delta_lines: 4,
            sidebar: false,
            jump_to_bottom: false,
        })
        .unwrap_err();
    assert_eq!(err, "unconfirmed:scroll_dispatched");
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.fast_calls, 1);
        assert_eq!(
            st.captures, 0,
            "unconfirmed:scroll_dispatched must NOT fall back and double-scroll"
        );
        assert_eq!(st.scrolls, 0);
    }

    // jump_to_bottom must bypass try_fast_scroll.
    controls
        .scroll(&DialScrollRequest {
            target_bundle_id: "com.google.antigravity".into(),
            delta_lines: 0,
            sidebar: false,
            jump_to_bottom: true,
        })
        .unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.fast_calls, 1);
        assert_eq!(st.captures, 1);
        assert_eq!(st.scrolls, 1);
    }
}

#[test]
fn apply_model_via_ax_fallback_ignores_expanded_side_panel_and_uses_picker_menu() {
    struct PickerMenuProvider {
        initial: ManagedWindow,
        reads: std::collections::VecDeque<ManagedWindow>,
        picker_captures: usize,
        picker_reads: usize,
        standard_captures: usize,
        standard_reads: usize,
        pressed: Vec<u64>,
        keys: Vec<(u16, Vec<String>)>,
    }
    impl ManagedAxProvider for PickerMenuProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            self.standard_captures += 1;
            Ok(self.initial.clone())
        }
        fn capture_picker_menu(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            self.picker_captures += 1;
            Ok(self.initial.clone())
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.standard_reads += 1;
            Ok(self.initial.clone())
        }
        fn read_picker_menu(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.picker_reads += 1;
            Ok(self
                .reads
                .pop_front()
                .unwrap_or_else(|| self.initial.clone()))
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            self.pressed.push(control);
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn send_window_key(
            &mut self,
            _: &ManagedWindowIdentity,
            key_code: u16,
            modifiers: &[String],
        ) -> Result<(), String> {
            self.keys.push((key_code, modifiers.to_vec()));
            Ok(())
        }
    }

    let id = ManagedWindowIdentity {
        bundle_id: "com.google.antigravity".into(),
        pid: 7006,
        window_id: 8,
        scope_id: 0,
        title: "Antigravity".into(),
    };
    let noise_controls = vec![
        ManagedControl {
            id: 1,
            role: "AXButton".into(),
            label: "Toggle Side Panel".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(true),
        },
        ManagedControl {
            id: 2,
            role: "AXPopUpButton".into(),
            label: "Customize sidebar".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(true),
        },
        ManagedControl {
            id: 3,
            role: "AXMenuItem".into(),
            label: "Group by".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        },
    ];
    let closed_with_noise = ManagedWindow {
        identity: id.clone(),
        controls: noise_controls.clone(),
    };
    let mut open_controls = noise_controls;
    open_controls.push(ManagedControl {
        id: 55,
        role: "AXMenuItem".into(),
        label: "Gemini 2.5 Pro".into(),
        enabled: true,
        pressable: true,
        editable: false,
        focused: false,
        expanded: None,
    });
    let open_menu = ManagedWindow {
        identity: id,
        controls: open_controls,
    };

    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.google.antigravity".into()));
    let mut provider = PickerMenuProvider {
        initial: closed_with_noise.clone(),
        reads: std::collections::VecDeque::from([open_menu, closed_with_noise]),
        picker_captures: 0,
        picker_reads: 0,
        standard_captures: 0,
        standard_reads: 0,
        pressed: Vec::new(),
        keys: Vec::new(),
    };
    let req = mi_macos::executor::AxModelFallbackRequest {
        adapter: "antigravity",
        bundle_id: "com.google.antigravity",
        model_id: "Gemini 2.5 Pro",
        effort: None,
    };
    let detail =
        mi_macos::executor::apply_model_via_ax_fallback(&driver, &mut provider, &req).unwrap();
    assert_eq!(detail, "antigravity/model-apply-ax:Gemini 2.5 Pro:");
    assert_eq!(provider.picker_captures, 1);
    assert_eq!(provider.picker_reads, 2);
    assert_eq!(provider.standard_captures, 0);
    assert_eq!(provider.standard_reads, 0);
    assert_eq!(
        provider.keys.len(),
        1,
        "must open picker despite expanded Toggle Side Panel / Customize sidebar"
    );
    assert_eq!(provider.pressed, vec![55]);
}

#[test]
fn executor_skips_open_application_when_target_already_frontmost() {
    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.apple.TextEdit".into()));
    let executor = LiveHostActionExecutor::new(driver.clone());

    let shortcut_receipt = executor.execute(
        "General",
        "K01",
        &ResolvedHostAction::Shortcut {
            key_code: 0x08,
            modifiers: vec!["command".into()],
            target_bundle_id: Some("com.apple.TextEdit".into()),
            key: "C".into(),
        },
    );
    assert_eq!(shortcut_receipt.outcome, "executed", "{shortcut_receipt:?}");

    let paste_receipt = executor.execute(
        "General",
        "K02",
        &ResolvedHostAction::PasteText {
            text: "hello".into(),
            target_bundle_id: Some("com.apple.TextEdit".into()),
            adapter: None,
            no_newline: false,
            submit: false,
        },
    );
    assert_eq!(paste_receipt.outcome, "executed", "{paste_receipt:?}");
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "already-frontmost Shortcut/PasteText must skip open_application: {:?}",
        driver.events()
    );

    // OpenApp always calls open_application even when frontmost (e.g. to reopen closed window).
    let open_receipt = executor.execute(
        "General",
        "K03",
        &ResolvedHostAction::OpenApp {
            bundle_id: "com.apple.TextEdit".into(),
        },
    );
    assert_eq!(open_receipt.outcome, "executed", "{open_receipt:?}");
    assert!(driver.events().contains(&RecordedOsEvent::OpenApplication(
        "com.apple.TextEdit".into()
    )));

    // Different frontmost app -> Shortcut MUST call open_application.
    let other_driver = RecordingOsDriver::new(true);
    other_driver.set_frontmost_bundle_id(Some("com.apple.Safari".into()));
    let other_exec = LiveHostActionExecutor::new(other_driver.clone());
    let switched = other_exec.execute(
        "General",
        "K01",
        &ResolvedHostAction::Shortcut {
            key_code: 0x08,
            modifiers: vec!["command".into()],
            target_bundle_id: Some("com.apple.TextEdit".into()),
            key: "C".into(),
        },
    );
    assert_eq!(switched.outcome, "executed", "{switched:?}");
    assert!(other_driver
        .events()
        .contains(&RecordedOsEvent::OpenApplication(
            "com.apple.TextEdit".into()
        )));
}

#[test]
fn send_model_picker_effort_key_preserves_active_trigger_cache_without_capture_window_identity() {
    struct State {
        window: ManagedWindow,
        cache_valid: bool,
        full_captures: usize,
        identity_captures: usize,
        trigger_probes: usize,
        keys: Vec<u16>,
    }
    #[derive(Clone)]
    struct CacheSensitiveProvider(std::sync::Arc<std::sync::Mutex<State>>);
    impl ManagedAxProvider for CacheSensitiveProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.full_captures += 1;
            st.cache_valid = true;
            Ok(st.window.clone())
        }
        fn capture_window_identity(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindowIdentity, String> {
            let mut st = self.0.lock().unwrap();
            st.identity_captures += 1;
            // Mirrors NativeAxProvider::register_captured_window clearing elements/control_paths.
            st.cache_valid = false;
            Ok(st.window.identity.clone())
        }
        fn try_capture_focused_composer(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<Option<(ManagedWindow, u64)>, String> {
            let mut st = self.0.lock().unwrap();
            st.cache_valid = true;
            Ok(Some((st.window.clone(), 1)))
        }
        fn try_read_active_picker_trigger(
            &mut self,
            _: &str,
            _: &ManagedWindowIdentity,
            trigger_id: u64,
            _: WindowActivationPolicy,
        ) -> Result<Option<ManagedControl>, String> {
            let mut st = self.0.lock().unwrap();
            st.trigger_probes += 1;
            if !st.cache_valid {
                return Ok(None);
            }
            Ok(st
                .window
                .controls
                .iter()
                .find(|c| c.id == trigger_id)
                .cloned())
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(self.0.lock().unwrap().window.clone())
        }
        fn read_control(
            &mut self,
            _: &ManagedWindowIdentity,
            control: u64,
        ) -> Result<ManagedControl, String> {
            self.0
                .lock()
                .unwrap()
                .window
                .controls
                .iter()
                .find(|c| c.id == control)
                .cloned()
                .ok_or_else(|| "blocked:ax_control_removed".into())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if let Some(c) = st.window.controls.iter_mut().find(|c| c.id == control) {
                c.expanded = Some(true);
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn send_window_key(
            &mut self,
            _: &ManagedWindowIdentity,
            key_code: u16,
            _: &[String],
        ) -> Result<(), String> {
            self.0.lock().unwrap().keys.push(key_code);
            Ok(())
        }
    }

    let window = ManagedWindow {
        identity: ManagedWindowIdentity {
            bundle_id: "com.google.antigravity".into(),
            pid: 7101,
            window_id: 9,
            scope_id: 0,
            title: "Antigravity".into(),
        },
        controls: vec![
            ManagedControl {
                id: 1,
                role: "AXTextArea".into(),
                label: "Ask anything".into(),
                enabled: true,
                pressable: false,
                editable: true,
                focused: true,
                expanded: None,
            },
            ManagedControl {
                id: 42,
                role: "AXPopUpButton".into(),
                label: "Select model: Gemini 2.5 Pro".into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: Some(false),
            },
        ],
    };
    let provider = CacheSensitiveProvider(std::sync::Arc::new(std::sync::Mutex::new(State {
        window,
        cache_valid: false,
        full_captures: 0,
        identity_captures: 0,
        trigger_probes: 0,
        keys: Vec::new(),
    })));
    let controls = ManagedAxControls::new(provider.clone());

    controls.open_model_picker("antigravity").unwrap();
    controls.send_model_picker_key("antigravity", 0x7C).unwrap();
    controls.step_model_picker("antigravity", 0x7D).unwrap();
    assert_eq!(
        controls.confirm_model_picker("antigravity").unwrap(),
        ModelPickerConfirmResult::Confirmed
    );

    let st = provider.0.lock().unwrap();
    assert_eq!(st.full_captures, 0, "must never fall back to full capture");
    assert_eq!(
        st.identity_captures, 0,
        "effort key must not invoke destructive capture_window_identity while picker is open"
    );
    assert_eq!(
        st.trigger_probes, 3,
        "effort key, step, and confirm must all use O(1) trigger probe"
    );
    assert_eq!(st.keys, vec![0x7C, 0x7D, 0x24]);
}

#[test]
fn apply_model_via_ax_fallback_reuses_after_model_snapshot_when_effort_not_pressed() {
    struct RowPickerProvider {
        initial: ManagedWindow,
        reads: std::collections::VecDeque<ManagedWindow>,
        picker_reads: usize,
        pressed: Vec<u64>,
    }
    impl ManagedAxProvider for RowPickerProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            Ok(self.initial.clone())
        }
        fn capture_picker_menu(
            &mut self,
            _: &str,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            Ok(self.initial.clone())
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(self.initial.clone())
        }
        fn read_picker_menu(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.picker_reads += 1;
            Ok(self
                .reads
                .pop_front()
                .unwrap_or_else(|| self.initial.clone()))
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            self.pressed.push(control);
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn send_window_key(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
    }

    let id = ManagedWindowIdentity {
        bundle_id: "com.openai.codex".into(),
        pid: 7102,
        window_id: 10,
        scope_id: 0,
        title: "Codex".into(),
    };
    let closed = ManagedWindow {
        identity: id.clone(),
        controls: vec![],
    };
    let open_row_menu = ManagedWindow {
        identity: id,
        controls: vec![ManagedControl {
            id: 88,
            role: "AXRow".into(),
            label: "GPT-5.4".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        }],
    };
    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.openai.codex".into()));
    let mut provider = RowPickerProvider {
        initial: closed.clone(),
        reads: std::collections::VecDeque::from([open_row_menu, closed]),
        picker_reads: 0,
        pressed: Vec::new(),
    };
    let req = mi_macos::executor::AxModelFallbackRequest {
        adapter: "codex",
        bundle_id: "com.openai.codex",
        model_id: "GPT-5.4",
        effort: Some("high"),
    };
    let detail =
        mi_macos::executor::apply_model_via_ax_fallback(&driver, &mut provider, &req).unwrap();
    assert_eq!(detail, "codex/model-apply-ax:GPT-5.4:high");
    assert_eq!(provider.pressed, vec![88]);
    assert_eq!(
        provider.picker_reads, 2,
        "after_model already closed must be reused without a 3rd full read_picker_menu"
    );
}

#[test]
fn codex_reasoning_consecutive_effort_turns_use_fast_popover_probe_and_fallback_when_closed() {
    struct State {
        window: ManagedWindow,
        captures: usize,
        trigger_probes: usize,
        keys: Vec<u16>,
    }
    #[derive(Clone)]
    struct CodexFastProvider(std::sync::Arc<std::sync::Mutex<State>>);
    impl ManagedAxProvider for CodexFastProvider {
        fn activate_window(&mut self, _: &ManagedWindowIdentity) -> Result<(), String> {
            Ok(())
        }
        fn capture(
            &mut self,
            _: &str,
            _: CaptureScope,
            _: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.captures += 1;
            Ok(st.window.clone())
        }
        fn try_read_active_picker_trigger(
            &mut self,
            _: &str,
            _: &ManagedWindowIdentity,
            trigger_id: u64,
            _: WindowActivationPolicy,
        ) -> Result<Option<ManagedControl>, String> {
            let mut st = self.0.lock().unwrap();
            st.trigger_probes += 1;
            Ok(st
                .window
                .controls
                .iter()
                .find(|c| c.id == trigger_id)
                .cloned())
        }
        fn read(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(self.0.lock().unwrap().window.clone())
        }
        fn press(&mut self, _: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
            let mut st = self.0.lock().unwrap();
            if control == 10 {
                st.window.controls.push(ManagedControl {
                    id: 90,
                    role: "AXMenuItem".into(),
                    label: "Enable Fast mode".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            }
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn send_window_key(
            &mut self,
            _: &ManagedWindowIdentity,
            key_code: u16,
            _: &[String],
        ) -> Result<(), String> {
            self.0.lock().unwrap().keys.push(key_code);
            Ok(())
        }
    }

    let window = ManagedWindow {
        identity: ManagedWindowIdentity {
            bundle_id: "com.openai.codex".into(),
            pid: 7103,
            window_id: 11,
            scope_id: 0,
            title: "Codex".into(),
        },
        controls: vec![ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: "Select effort".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        }],
    };
    let provider = CodexFastProvider(std::sync::Arc::new(std::sync::Mutex::new(State {
        window,
        captures: 0,
        trigger_probes: 0,
        keys: Vec::new(),
    })));
    let controls =
        ManagedAxControls::with_auto_dismiss_delay(provider.clone(), Duration::from_secs(10));

    // Turn 1 opens popover via full capture.
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();
    // Turn 2 hits O(1) popover item probe with zero full capture.
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::DecreaseEffort)
        .unwrap();
    {
        let st = provider.0.lock().unwrap();
        assert_eq!(st.captures, 1, "turn 2 must skip full capture");
        assert_eq!(st.trigger_probes, 1);
        assert_eq!(st.keys, vec![0x7C, 0x7B]);
    }

    // Externally close popover -> turn 3 probes, misses, falls back to capture and reopens.
    provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .retain(|c| c.role != "AXMenuItem");
    controls
        .codex_reasoning(mi_macos::managed_controls::CodexReasoningAction::IncreaseEffort)
        .unwrap();
    let st = provider.0.lock().unwrap();
    assert_eq!(st.captures, 2, "closed popover must fall back to capture");
    assert_eq!(st.trigger_probes, 2);
    assert_eq!(st.keys, vec![0x7C, 0x7B, 0x7C]);
}

#[test]
fn executor_legacy_agent_commands_skip_open_application_when_frontmost() {
    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.openai.atlas".into()));
    let executor = LiveHostActionExecutor::new(driver.clone());

    let submit_receipt = executor.execute(
        "ChatGPT",
        "K01",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "submit".into(),
        },
    );
    assert_eq!(submit_receipt.outcome, "executed", "{submit_receipt:?}");

    let insert_receipt = executor.execute(
        "ChatGPT",
        "K02",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "prompt:hello".into(),
        },
    );
    assert_eq!(insert_receipt.outcome, "executed", "{insert_receipt:?}");

    let shortcut_receipt = executor.execute(
        "ChatGPT",
        "K03",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "new-chat".into(),
        },
    );
    assert_eq!(shortcut_receipt.outcome, "executed", "{shortcut_receipt:?}");

    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "frontmost legacy agent submit/insert/shortcut must skip open_application: {:?}",
        driver.events()
    );

    // Non-frontmost app must still call open_application.
    let other_driver = RecordingOsDriver::new(true);
    other_driver.set_frontmost_bundle_id(Some("com.apple.Safari".into()));
    let other_exec = LiveHostActionExecutor::new(other_driver.clone());
    let switched = other_exec.execute(
        "ChatGPT",
        "K01",
        &ResolvedHostAction::AgentCommand {
            adapter: "chatgpt".into(),
            command: "submit".into(),
        },
    );
    assert_eq!(switched.outcome, "executed", "{switched:?}");
    assert!(other_driver
        .events()
        .contains(&RecordedOsEvent::OpenApplication("com.openai.atlas".into())));
}

#[test]
fn managed_controls_active_codex_deeplink_preserves_focus_and_validates_output() {
    #[derive(Default)]
    struct CodexDeeplinkState {
        captures: Vec<(String, WindowActivationPolicy)>,
        result: Option<Result<String, String>>,
    }

    #[derive(Clone, Default)]
    struct CodexDeeplinkProvider(Arc<Mutex<CodexDeeplinkState>>);

    impl ManagedAxProvider for CodexDeeplinkProvider {
        fn capture(
            &mut self,
            bundle_id: &str,
            _: CaptureScope,
            activation: WindowActivationPolicy,
        ) -> Result<ManagedWindow, String> {
            self.0
                .lock()
                .unwrap()
                .captures
                .push((bundle_id.to_string(), activation));
            Ok(ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: bundle_id.to_string(),
                    pid: 4242,
                    window_id: 9,
                    scope_id: 0,
                    title: "Codex Thread".into(),
                },
                controls: vec![],
            })
        }
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            Ok(ManagedWindow {
                identity: target.clone(),
                controls: vec![],
            })
        }
        fn press(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn scroll(
            &mut self,
            _: &ManagedWindowIdentity,
            _: &DialScrollRequest,
        ) -> Result<(), String> {
            Ok(())
        }
        fn shortcut(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: u16,
            _: &[String],
        ) -> Result<(), String> {
            Ok(())
        }
        fn insert_text(
            &mut self,
            _: &ManagedWindowIdentity,
            _: u64,
            _: &str,
        ) -> Result<(), String> {
            Ok(())
        }
        fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn active_codex_deeplink(
            &mut self,
            target: &ManagedWindowIdentity,
        ) -> Result<String, String> {
            assert_eq!(target.bundle_id, "com.openai.codex");
            self.0
                .lock()
                .unwrap()
                .result
                .clone()
                .unwrap_or_else(|| Err(blocked("no_active_conversation")))
        }
    }

    let provider = CodexDeeplinkProvider::default();
    let controls =
        ManagedAxControls::with_readback_timeout(provider.clone(), Duration::from_millis(20));

    provider.0.lock().unwrap().result = Some(Ok(
        "  codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0 \n ".into(),
    ));
    assert_eq!(
        controls.active_codex_deeplink(),
        Ok("codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0".into())
    );
    assert_eq!(
        provider.0.lock().unwrap().captures,
        vec![(
            "com.openai.codex".into(),
            WindowActivationPolicy::PreserveFocus
        )]
    );

    for blank in ["", "   \n\t "] {
        provider.0.lock().unwrap().result = Some(Ok(blank.into()));
        assert_eq!(
            controls.active_codex_deeplink(),
            Err(blocked("no_active_conversation"))
        );
    }

    provider.0.lock().unwrap().result = Some(Err(blocked("codex_thread_ambiguous")));
    assert_eq!(
        controls.active_codex_deeplink(),
        Err(blocked("codex_thread_ambiguous"))
    );

    // Provider that does not override active_codex_deeplink falls back to unsupported_agent_adapter.
    let default_provider = SidebarAndArchiveProvider::default();
    let default_controls =
        ManagedAxControls::with_readback_timeout(default_provider, Duration::from_millis(20));
    assert_eq!(
        default_controls.active_codex_deeplink(),
        Err(blocked("unsupported_agent_adapter"))
    );
}

#[test]
fn live_executor_codex_copy_deeplink_writes_clipboard_without_restoring_and_preserves_on_errors() {
    use mi_macos::executor::{
        ClipboardItemSnapshot, RecordedOsEvent, RecordingOsDriver, SimulatedHostActionExecutor,
    };

    let seed_item = |text: &str| {
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())],
        }]
    };
    let clipboard_text = |driver: &RecordingOsDriver| -> String {
        let snap = driver.current_clipboard();
        String::from_utf8(snap.items[0].types_and_bytes[0].1.clone()).unwrap()
    };

    let action = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "copy-deeplink".into(),
    };

    let sim = SimulatedHostActionExecutor::new().execute("Codex", "AG07", &action);
    assert_eq!(sim.outcome, "simulated");
    assert_eq!(sim.detail, "codex/copy-deeplink");

    let driver = RecordingOsDriver::new(true);
    driver.seed_clipboard(seed_item("prior-clipboard"), 10);
    driver.set_active_codex_deeplink_result(Some(Ok(
        " codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0?hostId=remote-ssh%3Adevbox \n"
            .into(),
    )));
    let executor = LiveHostActionExecutor::new(driver.clone());
    let ok = executor.execute("Codex", "AG07", &action);
    assert_eq!(ok.outcome, "executed");
    assert_eq!(ok.detail, "codex/copy-deeplink");
    assert_eq!(
        clipboard_text(&driver),
        "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0?hostId=remote-ssh%3Adevbox"
    );
    assert_eq!(
        driver.events(),
        vec![
            RecordedOsEvent::CheckAccessibilityTrusted,
            RecordedOsEvent::CopyCodexDeeplink,
            RecordedOsEvent::WriteClipboardPlainText(
                "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0?hostId=remote-ssh%3Adevbox"
                    .into()
            ),
        ]
    );
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "codex/copy-deeplink must never activate Codex"
    );

    for (err_code, expected_outcome) in [
        ("blocked:no_active_conversation", "blocked"),
        ("blocked:codex_thread_ambiguous", "blocked"),
        ("blocked:codex_resume_error", "blocked"),
    ] {
        let err_driver = RecordingOsDriver::new(true);
        err_driver.seed_clipboard(seed_item("untouched-clipboard"), 20);
        err_driver.set_active_codex_deeplink_result(Some(Err(err_code.into())));
        let exec = LiveHostActionExecutor::new(err_driver.clone());
        let receipt = exec.execute("Codex", "AG07", &action);
        assert_eq!(receipt.outcome, expected_outcome);
        assert_eq!(receipt.detail, err_code);
        assert_eq!(clipboard_text(&err_driver), "untouched-clipboard");
        assert_eq!(err_driver.current_clipboard().change_count, 20);
    }

    let untrusted = RecordingOsDriver::new(false);
    untrusted.seed_clipboard(seed_item("untrusted-stay"), 30);
    let exec_untrusted = LiveHostActionExecutor::new(untrusted.clone());
    let blocked_perm = exec_untrusted.execute("Codex", "AG07", &action);
    assert_eq!(blocked_perm.outcome, "blocked");
    assert_eq!(blocked_perm.detail, "accessibility_untrusted");
    assert_eq!(clipboard_text(&untrusted), "untrusted-stay");
    assert_eq!(untrusted.current_clipboard().change_count, 30);

    let write_err = RecordingOsDriver::new(true);
    write_err.seed_clipboard(seed_item("before-write-fail"), 40);
    write_err.set_active_codex_deeplink_result(Some(Ok(
        "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0".into(),
    )));
    write_err.set_clipboard_write_error(Some("clipboard_write_failed".into()));
    let exec_write_err = LiveHostActionExecutor::new(write_err.clone());
    let failed = exec_write_err.execute("Codex", "AG07", &action);
    assert_eq!(failed.outcome, "failed");
    assert_eq!(failed.detail, "clipboard_write_failed");
    assert_eq!(clipboard_text(&write_err), "before-write-fail");
    assert_eq!(write_err.current_clipboard().change_count, 40);
}

#[test]
fn live_executor_host_insert_codex_deeplink_pastes_without_enter_restores_clipboard_and_never_activates_codex(
) {
    use mi_macos::executor::{
        ClipboardItemSnapshot, RecordedOsEvent, RecordingOsDriver, SimulatedHostActionExecutor,
    };

    let seed_item = |text: &str| {
        vec![ClipboardItemSnapshot {
            types_and_bytes: vec![("public.utf8-plain-text".into(), text.as_bytes().to_vec())],
        }]
    };
    let clipboard_text = |driver: &RecordingOsDriver| -> String {
        let snap = driver.current_clipboard();
        String::from_utf8(snap.items[0].types_and_bytes[0].1.clone()).unwrap()
    };

    let action = ResolvedHostAction::AgentCommand {
        adapter: "host".into(),
        command: "insert-codex-deeplink".into(),
    };
    let deeplink = "codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0";

    let sim = SimulatedHostActionExecutor::new().execute("Antigravity", "K08", &action);
    assert_eq!(sim.outcome, "simulated");
    assert_eq!(sim.target, "host");
    assert_eq!(sim.detail, "host/insert-codex-deeplink");

    let driver = RecordingOsDriver::new(true);
    driver.set_frontmost_bundle_id(Some("com.google.antigravity".into()));
    driver.seed_clipboard(seed_item("my-copied-code-snippet"), 10);
    driver.set_active_codex_deeplink_result(Some(Ok(deeplink.into())));
    let executor = LiveHostActionExecutor::new(driver.clone());
    let ok = executor.execute("Antigravity", "K08", &action);
    assert_eq!(ok.outcome, "executed");
    assert_eq!(ok.action_type, "agent_command");
    assert_eq!(ok.target, "host");
    assert_eq!(ok.detail, "host/insert-codex-deeplink");
    assert_eq!(ok.text_byte_len, Some(deeplink.len()));
    assert_eq!(clipboard_text(&driver), "my-copied-code-snippet");
    assert_eq!(
        driver.events(),
        vec![
            RecordedOsEvent::CheckAccessibilityTrusted,
            RecordedOsEvent::CopyCodexDeeplink,
            RecordedOsEvent::SnapshotClipboard {
                max_bytes: 4_194_304,
            },
            RecordedOsEvent::WriteClipboardPlainText(deeplink.into()),
            RecordedOsEvent::PostKeyShortcut {
                key_code: 9,
                modifiers: vec!["command".into()],
                key_down: true,
            },
            RecordedOsEvent::PostKeyShortcut {
                key_code: 9,
                modifiers: vec!["command".into()],
                key_down: false,
            },
            RecordedOsEvent::RestoreClipboard {
                expected_change_count: 11,
                restored: true,
            },
        ]
    );
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::OpenApplication(_))),
        "host/insert-codex-deeplink must never activate Codex or switch windows"
    );
    assert!(
        !driver
            .events()
            .iter()
            .any(|e| matches!(e, RecordedOsEvent::PostKeyShortcut { key_code: 36, .. })),
        "host/insert-codex-deeplink must never press Return"
    );

    // Resolution failure leaves clipboard and keyboard completely untouched
    let err_driver = RecordingOsDriver::new(true);
    err_driver.seed_clipboard(seed_item("preserve-on-resolve-error"), 25);
    err_driver.set_active_codex_deeplink_result(Some(Err("blocked:codex_thread_ambiguous".into())));
    let exec_err = LiveHostActionExecutor::new(err_driver.clone());
    let blocked_res = exec_err.execute("Cursor", "K08", &action);
    assert_eq!(blocked_res.outcome, "blocked");
    assert_eq!(blocked_res.detail, "blocked:codex_thread_ambiguous");
    assert_eq!(clipboard_text(&err_driver), "preserve-on-resolve-error");
    assert_eq!(err_driver.current_clipboard().change_count, 25);
    assert!(
        !err_driver.events().iter().any(|e| matches!(
            e,
            RecordedOsEvent::PostKeyShortcut { .. }
                | RecordedOsEvent::SnapshotClipboard { .. }
                | RecordedOsEvent::WriteClipboardPlainText(_)
                | RecordedOsEvent::OpenApplication(_)
        )),
        "resolution failure must emit zero clipboard/key/activation side effects"
    );

    // Accessibility untrusted blocks before resolving or touching clipboard
    let untrusted = RecordingOsDriver::new(false);
    untrusted.seed_clipboard(seed_item("untrusted-preserve"), 35);
    let exec_untrusted = LiveHostActionExecutor::new(untrusted.clone());
    let denied = exec_untrusted.execute("其他软件", "K08", &action);
    assert_eq!(denied.outcome, "blocked");
    assert_eq!(denied.detail, "accessibility_untrusted");
    assert_eq!(clipboard_text(&untrusted), "untrusted-preserve");
    assert_eq!(untrusted.current_clipboard().change_count, 35);
    assert_eq!(
        untrusted.events(),
        vec![RecordedOsEvent::CheckAccessibilityTrusted]
    );
}

#[test]
fn codex_sidebar_activity_and_project_view_switch_idempotently_and_expand_collapsed_sidebar() {
    let codex = Provider::with_target("com.openai.codex", "Start voice mode");
    {
        let mut state = codex.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 501,
            role: "AXCheckBox".into(),
            label: "Activity view".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                ctrl.expanded = Some(!ctrl.expanded.unwrap_or(false));
            }
        });
    }
    let exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex.controls(),
    );
    let activity_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "sidebar-activity-view".into(),
    };
    let project_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "sidebar-project-view".into(),
    };
    let press_events = || -> Vec<String> {
        codex
            .events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect()
    };

    let r_project_noop = exec.execute("Codex · Micro Input", "AG17", &project_cmd);
    assert_eq!(r_project_noop.outcome, "executed", "{r_project_noop:?}");
    assert!(press_events().is_empty());

    let r_activity = exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_activity.outcome, "executed", "{r_activity:?}");
    assert_eq!(press_events(), vec!["press:Activity view".to_string()]);

    let r_activity_noop = exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_activity_noop.outcome, "executed", "{r_activity_noop:?}");
    assert_eq!(press_events().len(), 1);

    let r_project = exec.execute("Codex · Micro Input", "AG17", &project_cmd);
    assert_eq!(r_project.outcome, "executed", "{r_project:?}");
    assert_eq!(press_events().len(), 2);

    // Collapsed left sidebar expands via "显示侧边栏" before enabling "活动视图".
    let collapsed = Provider::with_target("com.openai.codex", "Start voice mode");
    {
        let mut state = collapsed.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 601,
            role: "AXButton".into(),
            label: "显示侧边栏".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if id == 601 {
                if let Some(sidebar_btn) = fixture.window.controls.iter_mut().find(|c| c.id == 601)
                {
                    sidebar_btn.label = "隐藏侧边栏".into();
                    sidebar_btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 602,
                    role: "AXCheckBox".into(),
                    label: "查看活动".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if id == 602 {
                if let Some(act_btn) = fixture.window.controls.iter_mut().find(|c| c.id == 602) {
                    act_btn.label = "关闭活动视图".into();
                    act_btn.expanded = Some(true);
                }
            }
        });
    }
    let collapsed_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        collapsed.controls(),
    );
    let r_collapsed = collapsed_exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_collapsed.outcome, "executed", "{r_collapsed:?}");
    let collapsed_presses: Vec<String> = collapsed
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        collapsed_presses,
        vec!["press:显示侧边栏".to_string(), "press:查看活动".to_string()]
    );

    // Unknown neutral state fails closed without toggling blindly.
    let unknown = Provider::with_target("com.openai.codex", "Start voice mode");
    unknown
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 701,
            role: "AXCheckBox".into(),
            label: "Activity view".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let unknown_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        unknown.controls(),
    );
    let r_unknown = unknown_exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_unknown.outcome, "blocked", "{r_unknown:?}");
    assert_eq!(
        r_unknown.detail,
        "blocked:codex_activity_view_state_unknown"
    );
    assert!(!unknown.events().iter().any(|e| e.starts_with("press:")));

    // Wrong adapter is rejected.
    let wrong_adapter = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-activity-view".into(),
    };
    let r_wrong = exec.execute("Antigravity", "AG15", &wrong_adapter);
    assert_eq!(r_wrong.outcome, "blocked", "{r_wrong:?}");
    assert_eq!(r_wrong.detail, "unsupported_agent_command");
}

#[test]
fn codex_side_panel_opens_and_closes_idempotently_across_split_and_full_tab_views() {
    let codex = Provider::with_target("com.openai.codex", "Start voice mode");
    {
        let mut state = codex.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 801,
            role: "AXCheckBox".into(),
            label: "Show tabs".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                match ctrl.label.as_str() {
                    "Show tabs" => {
                        ctrl.label = "Hide tabs".into();
                        ctrl.expanded = Some(true);
                    }
                    "Hide tabs" | "Close panel" => {
                        ctrl.label = "Show tabs".into();
                        ctrl.expanded = Some(false);
                    }
                    "Enter split view" => {
                        ctrl.label = "Hide tabs".into();
                        ctrl.expanded = Some(true);
                    }
                    _ => {}
                }
            }
        });
    }
    let exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex.controls(),
    );
    let open_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "open-side-panel".into(),
    };
    let close_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "close-side-panel".into(),
    };
    let press_events = || -> Vec<String> {
        codex
            .events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect()
    };

    let r_close_noop = exec.execute("Codex · Micro Input", "AG18", &close_cmd);
    assert_eq!(r_close_noop.outcome, "executed", "{r_close_noop:?}");
    assert!(press_events().is_empty());

    let r_open = exec.execute("Codex · Micro Input", "AG16", &open_cmd);
    assert_eq!(r_open.outcome, "executed", "{r_open:?}");
    assert_eq!(press_events(), vec!["press:Show tabs".to_string()]);

    let r_open_noop = exec.execute("Codex · Micro Input", "AG16", &open_cmd);
    assert_eq!(r_open_noop.outcome, "executed", "{r_open_noop:?}");
    assert_eq!(press_events().len(), 1);

    let r_close = exec.execute("Codex · Micro Input", "AG18", &close_cmd);
    assert_eq!(r_close.outcome, "executed", "{r_close:?}");
    assert_eq!(
        press_events(),
        vec!["press:Show tabs".to_string(), "press:Hide tabs".to_string()]
    );

    // Full tab view ("Enter split view") steps through split view to closed on close-side-panel.
    {
        let mut state = codex.0.lock().unwrap();
        state.events.clear();
        let ctrl = state
            .window
            .controls
            .iter_mut()
            .find(|c| c.id == 801)
            .unwrap();
        ctrl.label = "Enter split view".into();
        ctrl.expanded = Some(true);
    }
    let r_open_full_noop = exec.execute("Codex · Micro Input", "AG16", &open_cmd);
    assert_eq!(r_open_full_noop.outcome, "executed", "{r_open_full_noop:?}");
    assert!(press_events().is_empty());

    let r_close_full = exec.execute("Codex · Micro Input", "AG18", &close_cmd);
    assert_eq!(r_close_full.outcome, "executed", "{r_close_full:?}");
    assert_eq!(
        press_events(),
        vec![
            "press:Enter split view".to_string(),
            "press:Hide tabs".to_string()
        ]
    );
}
