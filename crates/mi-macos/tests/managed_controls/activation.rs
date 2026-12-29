use super::*;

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
