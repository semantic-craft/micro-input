use super::*;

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
    let started = mi_test_support::Latency::start();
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
fn submit_rediscovers_remounted_input_after_stop_and_avoids_full_read_in_unfocused_focus_in_window()
{
    #[derive(Clone)]
    struct State {
        identity: ManagedWindowIdentity,
        controls: Vec<ManagedControl>,
        composer_capture_enabled: bool,
        elapsed: Duration,
        finishing_until: Option<Duration>,
        remount_on_idle: bool,
        full_captures: usize,
        full_reads: usize,
        composer_reads: usize,
        submitted_controls: Vec<u64>,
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
                if st.elapsed >= until {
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
                        st.finishing_until = Some(st.elapsed + Duration::from_millis(140));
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
        elapsed: Duration::ZERO,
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
