use super::*;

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
fn submit_extends_readback_while_dictation_is_finishing_and_skips_redundant_focus_read() {
    #[derive(Clone)]
    struct FinishingState {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        elapsed: Duration,
        finishing_until: Option<Duration>,
        read_controls: usize,
        submits: usize,
        presses: Vec<u64>,
    }
    #[derive(Clone)]
    struct FinishingProvider(Arc<Mutex<FinishingState>>);
    impl ManagedAxProvider for FinishingProvider {
        fn readback_now(&self) -> std::time::Instant {
            mi_test_support::epoch() + self.0.lock().unwrap().elapsed
        }
        fn wait_for_readback(&mut self, delay: Duration) {
            self.0.lock().unwrap().elapsed += delay;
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
                if st.elapsed >= until {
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
                st.finishing_until = Some(st.elapsed + Duration::from_millis(140));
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
        elapsed: Duration::ZERO,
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
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        elapsed: Duration,
        finishing_until: Option<Duration>,
        submits: usize,
        composer_reads: usize,
        retained: Vec<ManagedWindowIdentity>,
    }
    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);
    impl ManagedAxProvider for Provider {
        fn readback_now(&self) -> std::time::Instant {
            mi_test_support::epoch() + self.0.lock().unwrap().elapsed
        }
        fn wait_for_readback(&mut self, delay: Duration) {
            self.0.lock().unwrap().elapsed += delay;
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
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.read_composer(target)
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            st.composer_reads += 1;
            if let Some(until) = st.finishing_until {
                if st.elapsed >= until {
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
        elapsed: Duration::ZERO,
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
        st.finishing_until = Some(st.elapsed + Duration::from_millis(140));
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
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        elapsed: Duration,
        finishing_until: Option<Duration>,
        retained: Vec<ManagedWindowIdentity>,
    }
    #[derive(Clone)]
    struct Provider(Arc<Mutex<State>>);
    impl ManagedAxProvider for Provider {
        fn readback_now(&self) -> std::time::Instant {
            mi_test_support::epoch() + self.0.lock().unwrap().elapsed
        }
        fn wait_for_readback(&mut self, delay: Duration) {
            self.0.lock().unwrap().elapsed += delay;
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
        fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            self.read_composer(target)
        }
        fn read_composer(&mut self, _: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
            let mut st = self.0.lock().unwrap();
            if let Some(until) = st.finishing_until {
                if st.elapsed >= until {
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
                st.finishing_until = Some(st.elapsed + Duration::from_millis(140));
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
        elapsed: Duration::ZERO,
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
