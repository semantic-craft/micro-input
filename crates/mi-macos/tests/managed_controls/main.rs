mod activation;
mod browser;
mod composer;
mod conversation;
mod dictation;
mod execution;
mod fast_paths;
mod grokbot;
mod localization;
mod picker;
mod reasoning;
mod side_panel;
mod sidebar;
mod voice_submit;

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
    elapsed: Duration,
    mount: Option<(&'static str, Duration, fn(&mut Fixture))>,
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
            elapsed: Duration::ZERO,
            mount: None,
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
    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().events.clone()
    }
}
impl ManagedAxProvider for Provider {
    fn readback_now(&self) -> std::time::Instant {
        mi_test_support::epoch() + self.0.lock().unwrap().elapsed
    }
    fn wait_for_readback(&mut self, delay: Duration) {
        let mut st = self.0.lock().unwrap();
        st.elapsed += delay;
        if let Some((trigger, remaining, mount)) = st.mount {
            if st.events.iter().any(|e| e == trigger) {
                if delay >= remaining {
                    st.mount = None;
                    mount(&mut st);
                } else {
                    st.mount = Some((trigger, remaining - delay, mount));
                }
            }
        }
    }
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
            let started = mi_test_support::Latency::start();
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
            let started = mi_test_support::Latency::start();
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
            let started = mi_test_support::Latency::start();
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
