use super::*;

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
