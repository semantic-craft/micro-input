use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedOsEvent {
    CheckAccessibilityTrusted,
    OpenApplication(String),
    PostKeyShortcut {
        key_code: u16,
        modifiers: Vec<String>,
        key_down: bool,
    },
    PostAppleFnFlags {
        event_type: u32,
        key_code: u16,
        flags: u64,
        key_down: bool,
    },
    SnapshotClipboard {
        max_bytes: usize,
    },
    WriteClipboardPlainText(String),
    RestoreClipboard {
        expected_change_count: u64,
        restored: bool,
    },
    OpenUrl(String),
    FocusAgentInput(String),
    StopActiveDictation(String),
    ScrollWindow(DialScrollRequest),
    MoveCursorBy {
        dx: i32,
        dy: i32,
    },
    ClickMouseButton(MouseButtonKind),
    ScrollCursorWheel {
        dx_lines: i32,
        dy_lines: i32,
    },
    CopyConversationId(String),
    CopyCodexDeeplink,
}

#[derive(Debug)]
struct RecordingState {
    pub(super) dictation_active: bool,
    secure_input_enabled: bool,
    pub(super) frontmost_bundle_id: Option<String>,
    pub(super) clipboard: ClipboardSnapshot,
    clipboard_write_error: Option<String>,
    active_conversation_id_result: Option<Result<String, String>>,
    active_codex_deeplink_result: Option<Result<String, String>>,
    pub(super) events: Vec<RecordedOsEvent>,
}

#[derive(Debug, Clone)]
pub struct RecordingOsDriver {
    accessibility_trusted: Arc<AtomicBool>,
    state: Arc<Mutex<RecordingState>>,
}

impl Default for RecordingOsDriver {
    fn default() -> Self {
        Self::new(true)
    }
}

impl RecordingOsDriver {
    pub fn new(trusted: bool) -> Self {
        Self {
            accessibility_trusted: Arc::new(AtomicBool::new(trusted)),
            state: Arc::new(Mutex::new(RecordingState {
                dictation_active: false,
                secure_input_enabled: false,
                frontmost_bundle_id: None,
                clipboard: ClipboardSnapshot {
                    change_count: 1,
                    items: Vec::new(),
                },
                clipboard_write_error: None,
                active_conversation_id_result: None,
                active_codex_deeplink_result: None,
                events: Vec::new(),
            })),
        }
    }

    pub fn set_clipboard_write_error(&self, err: Option<String>) {
        self.state.lock().unwrap().clipboard_write_error = err;
    }

    pub fn set_active_conversation_id_result(&self, result: Option<Result<String, String>>) {
        self.state.lock().unwrap().active_conversation_id_result = result;
    }

    pub fn set_active_codex_deeplink_result(&self, result: Option<Result<String, String>>) {
        self.state.lock().unwrap().active_codex_deeplink_result = result;
    }

    pub fn set_accessibility_trusted(&self, trusted: bool) {
        self.accessibility_trusted.store(trusted, Ordering::SeqCst);
    }

    pub fn set_dictation_active(&self, active: bool) {
        self.state.lock().unwrap().dictation_active = active;
    }

    pub fn set_secure_input_enabled(&self, enabled: bool) {
        self.state.lock().unwrap().secure_input_enabled = enabled;
    }

    pub fn set_frontmost_bundle_id(&self, bundle_id: Option<String>) {
        self.state.lock().unwrap().frontmost_bundle_id = bundle_id;
    }

    pub fn seed_clipboard(&self, items: Vec<ClipboardItemSnapshot>, change_count: u64) {
        let mut st = self.state.lock().unwrap();
        st.clipboard = ClipboardSnapshot {
            change_count,
            items,
        };
    }

    pub fn current_clipboard(&self) -> ClipboardSnapshot {
        self.state.lock().unwrap().clipboard.clone()
    }

    pub fn events(&self) -> Vec<RecordedOsEvent> {
        self.state.lock().unwrap().events.clone()
    }
}

impl HostOsDriver for RecordingOsDriver {
    fn is_accessibility_trusted(&self) -> bool {
        let mut st = self.state.lock().unwrap();
        st.events.push(RecordedOsEvent::CheckAccessibilityTrusted);
        self.accessibility_trusted.load(Ordering::SeqCst)
    }

    fn is_secure_input_enabled(&self) -> bool {
        self.state.lock().unwrap().secure_input_enabled
    }

    fn frontmost_bundle_id(&self) -> Option<String> {
        self.state.lock().unwrap().frontmost_bundle_id.clone()
    }

    fn open_accessibility_settings(&self) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .events
            .push(RecordedOsEvent::OpenApplication(
                "com.apple.systempreferences.accessibility".to_string(),
            ));
        Ok(())
    }

    fn open_application(&self, bundle_id: &str) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .events
            .push(RecordedOsEvent::OpenApplication(bundle_id.to_string()));
        Ok(())
    }

    fn post_key_shortcut(
        &self,
        key_code: u16,
        modifiers: &[String],
        key_down: bool,
    ) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        if !self.accessibility_trusted.load(Ordering::SeqCst) {
            return Err("accessibility_untrusted".to_string());
        }
        st.events.push(RecordedOsEvent::PostKeyShortcut {
            key_code,
            modifiers: modifiers.to_vec(),
            key_down,
        });
        Ok(())
    }

    fn post_apple_fn_flags(&self, key_down: bool) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        if !self.accessibility_trusted.load(Ordering::SeqCst) {
            return Err("accessibility_untrusted".to_string());
        }
        let flags = if key_down {
            CG_EVENT_FLAG_MASK_SECONDARY_FN
        } else {
            0
        };
        st.events.push(RecordedOsEvent::PostAppleFnFlags {
            event_type: CG_EVENT_TYPE_FLAGS_CHANGED,
            key_code: APPLE_FN_KEY_CODE,
            flags,
            key_down,
        });
        Ok(())
    }

    fn snapshot_clipboard(&self, max_bytes: usize) -> ClipboardSnapshot {
        let mut st = self.state.lock().unwrap();
        st.events
            .push(RecordedOsEvent::SnapshotClipboard { max_bytes });
        let mut total = 0usize;
        let mut items = Vec::new();
        for item in &st.clipboard.items {
            let item_bytes = item.total_bytes();
            if total + item_bytes <= max_bytes {
                total += item_bytes;
                items.push(item.clone());
            }
        }
        ClipboardSnapshot {
            change_count: st.clipboard.change_count,
            items,
        }
    }

    fn write_clipboard_plain_text_checked(&self, text: &str) -> Result<u64, String> {
        let mut st = self.state.lock().unwrap();
        if let Some(err) = st.clipboard_write_error.clone() {
            return Err(err);
        }
        st.events
            .push(RecordedOsEvent::WriteClipboardPlainText(text.to_string()));
        st.clipboard.change_count += 1;
        st.clipboard.items = vec![ClipboardItemSnapshot {
            types_and_bytes: vec![(
                "public.utf8-plain-text".to_string(),
                text.as_bytes().to_vec(),
            )],
        }];
        Ok(st.clipboard.change_count)
    }

    fn restore_clipboard(&self, snapshot: &ClipboardSnapshot, expected_change_count: u64) -> bool {
        let mut st = self.state.lock().unwrap();
        let restored = if st.clipboard.change_count == expected_change_count {
            st.clipboard.change_count += 1;
            st.clipboard.items = snapshot.items.clone();
            true
        } else {
            false
        };
        st.events.push(RecordedOsEvent::RestoreClipboard {
            expected_change_count,
            restored,
        });
        restored
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .events
            .push(RecordedOsEvent::OpenUrl(url.to_string()));
        Ok(())
    }

    fn scroll_window(&self, req: &DialScrollRequest) -> Result<(), String> {
        let mut clamped = req.clone();
        clamped.delta_lines = req.clamped_delta_lines();
        self.state
            .lock()
            .unwrap()
            .events
            .push(RecordedOsEvent::ScrollWindow(clamped));
        Ok(())
    }

    fn move_cursor_by(&self, dx: f64, dy: f64) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        if !self.accessibility_trusted.load(Ordering::SeqCst) {
            return Err("accessibility_untrusted".to_string());
        }
        st.events.push(RecordedOsEvent::MoveCursorBy {
            dx: dx.round() as i32,
            dy: dy.round() as i32,
        });
        Ok(())
    }

    fn click_mouse_button(&self, button: MouseButtonKind) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        if !self.accessibility_trusted.load(Ordering::SeqCst) {
            return Err("accessibility_untrusted".to_string());
        }
        st.events.push(RecordedOsEvent::ClickMouseButton(button));
        Ok(())
    }

    fn scroll_cursor_wheel(&self, dx_lines: i32, dy_lines: i32) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        if !self.accessibility_trusted.load(Ordering::SeqCst) {
            return Err("accessibility_untrusted".to_string());
        }
        st.events
            .push(RecordedOsEvent::ScrollCursorWheel { dx_lines, dy_lines });
        Ok(())
    }
}

// The recording backend shares only the event log and synthetic clipboard
// with the OS driver. It never contacts the foreground application.
impl ManagedAxProvider for RecordingOsDriver {
    fn capture(
        &mut self,
        bundle: &str,
        _: CaptureScope,
        _: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        self.read(&ManagedWindowIdentity {
            bundle_id: bundle.into(),
            pid: 1,
            window_id: 1,
            scope_id: 0,
            title: String::new(),
        })
    }

    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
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
        if target.bundle_id == "com.google.antigravity" {
            controls.push(ManagedControl {
                id: 2,
                role: "AXButton".into(),
                label: if self.state.lock().unwrap().dictation_active {
                    "Stop Recording"
                } else {
                    "Record voice memo"
                }
                .into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: None,
            });
        }
        Ok(ManagedWindow {
            identity: target.clone(),
            controls,
        })
    }

    fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        if control != 2 {
            return Err("blocked:ax_control_removed".into());
        }
        state.dictation_active = !state.dictation_active;
        if !state.dictation_active {
            state.events.push(RecordedOsEvent::StopActiveDictation(
                recorded_adapter(target)?.into(),
            ));
        }
        Ok(())
    }

    fn focus(&mut self, target: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .events
            .push(RecordedOsEvent::FocusAgentInput(
                recorded_adapter(target)?.into(),
            ));
        Ok(())
    }

    fn scroll(
        &mut self,
        _: &ManagedWindowIdentity,
        request: &DialScrollRequest,
    ) -> Result<(), String> {
        self.scroll_window(request)
    }

    fn shortcut(
        &mut self,
        _: &ManagedWindowIdentity,
        _: u64,
        key: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        self.post_key_shortcut(key, modifiers, true)?;
        self.post_key_shortcut(key, modifiers, false)
    }

    fn insert_text(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
        text: &str,
    ) -> Result<(), String> {
        let snapshot = self.snapshot_clipboard(MAX_CLIPBOARD_STASH_BYTES);
        let written = self.write_clipboard_plain_text_checked(text)?;
        let result = self.shortcut(target, control, KEY_CODE_V, &["command".into()]);
        self.restore_clipboard(&snapshot, written);
        result
    }

    fn submit(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        self.shortcut(
            target,
            control,
            KEY_CODE_RETURN,
            &submit_modifiers_for_adapter(recorded_adapter(target)?),
        )
    }

    fn active_conversation_id(&mut self, target: &ManagedWindowIdentity) -> Result<String, String> {
        let mut state = self.state.lock().unwrap();
        state.events.push(RecordedOsEvent::CopyConversationId(
            recorded_adapter(target)?.into(),
        ));
        state
            .active_conversation_id_result
            .clone()
            .unwrap_or_else(|| Ok("recorded-conversation-id".into()))
    }

    fn active_codex_deeplink(&mut self, target: &ManagedWindowIdentity) -> Result<String, String> {
        let _ = recorded_adapter(target)?;
        let mut state = self.state.lock().unwrap();
        state.events.push(RecordedOsEvent::CopyCodexDeeplink);
        state
            .active_codex_deeplink_result
            .clone()
            .unwrap_or_else(|| Ok("codex://threads/01a1c5b2-d0fd-7001-96e4-f8395067a8f0".into()))
    }
}

fn recorded_adapter(target: &ManagedWindowIdentity) -> Result<&'static str, String> {
    managed_adapter_for_bundle(&target.bundle_id)
        .ok_or_else(|| "blocked:unsupported_agent_adapter".into())
}
