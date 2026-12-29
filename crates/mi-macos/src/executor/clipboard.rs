use super::*;

pub(super) trait ClipboardBackend: Send + Sync + std::fmt::Debug {
    fn change_count(&self) -> u64;
    fn snapshot(&self, max_bytes: usize) -> (ClipboardSnapshot, bool);
    fn write_plain_text(&self, text: &str) -> Result<u64, String>;
    fn restore_items(&self, snapshot: &ClipboardSnapshot) -> Result<bool, String>;
    fn clear_contents(&self) -> Result<(), String>;
    fn restore_delay(&self) -> Duration;
}

pub(super) fn pbcopy_plain_text_with_binary(program: &Path, text: &str) -> Result<(), String> {
    let mut child = Command::new(program)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("clipboard write spawn failed: {e}"))?;
    let write_res = if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes())
    } else {
        Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "pbcopy stdin unavailable",
        ))
    };
    let output = child
        .wait_with_output()
        .map_err(|e| format!("clipboard write wait failed: {e}"))?;
    if let Err(err) = write_res {
        return Err(format!("clipboard write stdin failed: {err}"));
    }
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("clipboard write failed with status {}", output.status)
        } else {
            format!("clipboard write failed ({}): {stderr}", output.status)
        });
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[derive(Debug)]
pub(super) struct LiveMacOsClipboardBackend {
    pub(super) pasteboard: macos_pasteboard::PasteboardRef,
}

#[cfg(target_os = "macos")]
impl LiveMacOsClipboardBackend {
    pub(super) fn general() -> Self {
        Self {
            pasteboard: macos_pasteboard::PasteboardRef::general(),
        }
    }

    #[cfg(test)]
    pub(super) fn unique_for_test() -> Option<Self> {
        macos_pasteboard::PasteboardRef::unique_for_test().map(|pasteboard| Self { pasteboard })
    }
}

#[cfg(target_os = "macos")]
impl ClipboardBackend for LiveMacOsClipboardBackend {
    fn change_count(&self) -> u64 {
        self.pasteboard.change_count()
    }

    fn snapshot(&self, max_bytes: usize) -> (ClipboardSnapshot, bool) {
        self.pasteboard.snapshot(max_bytes)
    }

    fn write_plain_text(&self, text: &str) -> Result<u64, String> {
        let before_cc = self.pasteboard.change_count();
        if self.pasteboard.is_general() {
            pbcopy_plain_text_with_binary(Path::new("/usr/bin/pbcopy"), text)?;
            let after_cc = self.pasteboard.change_count();
            if after_cc == before_cc {
                return Err("clipboard changeCount did not advance after write".into());
            }
            Ok(after_cc)
        } else {
            let item = ClipboardItemSnapshot {
                types_and_bytes: vec![(
                    "public.utf8-plain-text".to_string(),
                    text.as_bytes().to_vec(),
                )],
            };
            self.pasteboard.write_items(&[item])
        }
    }

    fn restore_items(&self, snapshot: &ClipboardSnapshot) -> Result<bool, String> {
        self.pasteboard.write_items(&snapshot.items)?;
        Ok(true)
    }

    fn clear_contents(&self) -> Result<(), String> {
        self.pasteboard.clear_contents()
    }

    fn restore_delay(&self) -> Duration {
        Duration::from_millis(80)
    }
}

#[derive(Debug)]
pub(super) struct InMemoryClipboardBackend {
    pub(super) state: Mutex<ClipboardSnapshot>,
}

impl Default for InMemoryClipboardBackend {
    fn default() -> Self {
        Self {
            state: Mutex::new(ClipboardSnapshot {
                change_count: 1,
                items: Vec::new(),
            }),
        }
    }
}

impl ClipboardBackend for InMemoryClipboardBackend {
    fn change_count(&self) -> u64 {
        self.state.lock().unwrap().change_count
    }

    fn snapshot(&self, max_bytes: usize) -> (ClipboardSnapshot, bool) {
        let st = self.state.lock().unwrap();
        if st.items.iter().any(|item| {
            item.types_and_bytes
                .iter()
                .any(|(uti, _)| is_sensitive_pasteboard_type(uti))
        }) {
            return (
                ClipboardSnapshot {
                    change_count: st.change_count,
                    items: Vec::new(),
                },
                true,
            );
        }
        let was_empty = st.items.is_empty();
        let mut total = 0usize;
        let mut items = Vec::new();
        for item in &st.items {
            let item_bytes = item.total_bytes();
            if total.saturating_add(item_bytes) <= max_bytes {
                total += item_bytes;
                items.push(item.clone());
            } else {
                break;
            }
        }
        (
            ClipboardSnapshot {
                change_count: st.change_count,
                items,
            },
            was_empty,
        )
    }

    fn write_plain_text(&self, text: &str) -> Result<u64, String> {
        let mut st = self.state.lock().unwrap();
        st.change_count += 1;
        st.items = vec![ClipboardItemSnapshot {
            types_and_bytes: vec![(
                "public.utf8-plain-text".to_string(),
                text.as_bytes().to_vec(),
            )],
        }];
        Ok(st.change_count)
    }

    fn restore_items(&self, snapshot: &ClipboardSnapshot) -> Result<bool, String> {
        let mut st = self.state.lock().unwrap();
        st.change_count += 1;
        st.items = snapshot.items.clone();
        Ok(true)
    }

    fn clear_contents(&self) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        st.change_count += 1;
        st.items.clear();
        Ok(())
    }

    fn restore_delay(&self) -> Duration {
        Duration::ZERO
    }
}
