use super::*;

#[derive(Debug, Clone)]
pub(super) struct CapturedWindow {
    pub(super) bundle_id: String,
    pub(super) pid: i32,
    pub(super) application: Owned,
    pub(super) element: Owned,
    pub(super) title: String,
}
impl CapturedWindow {
    pub(super) fn capture(bundle: &str, prefer_focused: bool) -> Result<Self, String> {
        Self::capture_matching(bundle, prefer_focused, |_| Ok(true))
    }

    pub(super) fn capture_matching(
        bundle: &str,
        prefer_focused: bool,
        mut include: impl FnMut(&Owned) -> Result<bool, String>,
    ) -> Result<Self, String> {
        if !accessibility_trusted() {
            return Err(blocked("accessibility_untrusted"));
        }
        let pid = crate::platform::find_pid_for_bundle_id(bundle)
            .ok_or_else(|| blocked("target_application_missing"))?;
        let application = unsafe { Owned::from_create(AXUIElementCreateApplication(pid)) }
            .ok_or_else(|| blocked("ax_application_unavailable"))?;
        let deadline = Instant::now() + Duration::from_secs(2);
        if unsafe { AXUIElementSetMessagingTimeout(application.0, 0.2) } != 0 {
            return Err(blocked("ax_timeout_unavailable"));
        }
        enable_application_accessibility(pid, &application)?;
        let mut attrs = application
            .attributes(&["AXWindows", "AXFocusedWindow", "AXMainWindow"], deadline)?
            .into_iter();
        let windows = attrs
            .next()
            .flatten()
            .ok_or_else(|| blocked("target_window_missing"))?
            .array()?;
        let focused = attrs.next().flatten();
        let main_window = attrs.next().flatten();
        let mut visible = Vec::new();
        for element in windows {
            let mut attrs = element
                .attributes(&["AXRole", "AXMinimized", "AXTitle"], deadline)?
                .into_iter();
            let role = text_attribute(attrs.next().flatten())?
                .ok_or_else(|| blocked("ax_role_unavailable"))?;
            let minimized = bool_attribute(attrs.next().flatten())?.unwrap_or(false);
            let title = text_attribute(attrs.next().flatten())?.unwrap_or_default();
            if role == "AXWindow" && !minimized && include(&element)? {
                visible.push((element, title));
            }
        }
        let focused_index = focused.as_ref().and_then(|focused| {
            visible
                .iter()
                .position(|(window, _)| unsafe { CFEqual(window.0, focused.0) } != 0)
        });
        let main_index = main_window.as_ref().and_then(|main_window| {
            visible
                .iter()
                .position(|(window, _)| unsafe { CFEqual(window.0, main_window.0) } != 0)
        });
        let index =
            select_target_window_index(visible.len(), focused_index, main_index, prefer_focused)
                .ok_or_else(|| blocked("ambiguous_or_missing_target_window"))?;
        let (element, title) = visible.swap_remove(index);
        let window = Self {
            bundle_id: bundle.into(),
            pid,
            application,
            element,
            title,
        };
        window.validate(None)?;
        Ok(window)
    }
    pub(super) fn validate_container(&self) -> Result<String, String> {
        if !accessibility_trusted() {
            return Err(blocked("accessibility_untrusted"));
        }
        if self.application.pid() != Some(self.pid)
            || self.element.pid() != Some(self.pid)
            || crate::platform::find_pid_for_bundle_id(&self.bundle_id) != Some(self.pid)
        {
            return Err(blocked("target_pid_mismatch"));
        }
        let windows = self
            .application
            .attr("AXWindows")?
            .ok_or_else(|| blocked("target_window_lost"))?
            .array()?;
        if !windows
            .iter()
            .any(|window| unsafe { CFEqual(window.0, self.element.0) } != 0)
        {
            return Err(blocked("target_window_changed"));
        }
        let mut attrs = self
            .element
            .attributes(
                &["AXMinimized", "AXTitle"],
                Instant::now() + Duration::from_millis(400),
            )?
            .into_iter();
        if bool_attribute(attrs.next().flatten())? == Some(true) {
            return Err(blocked("target_window_changed"));
        }
        Ok(text_attribute(attrs.next().flatten())?.unwrap_or_default())
    }
    pub(super) fn validate(&self, expected_title: Option<&str>) -> Result<(), String> {
        let title = self.validate_container()?;
        if expected_title.is_some_and(|expected| expected != title) {
            return Err(blocked("target_window_changed"));
        }
        Ok(())
    }
}

pub(crate) fn activate_focused_codex_window() -> Result<i32, String> {
    let window = CapturedWindow::capture(ManagedAdapter::Codex.bundle_id(), true)?;
    activate_window_with(
        || {
            window.validate(None)?;
            Ok(())
        },
        |_| {
            let mut attrs = window
                .application
                .attributes(
                    &["AXFrontmost", "AXFocusedWindow"],
                    Instant::now() + Duration::from_millis(200),
                )?
                .into_iter();
            let frontmost = bool_attribute(attrs.next().flatten())? == Some(true);
            let focused = attrs.next().flatten();
            Ok(frontmost
                && focused
                    .as_ref()
                    .is_some_and(|focused| unsafe { CFEqual(focused.0, window.element.0) != 0 }))
        },
        |_| {
            window
                .application
                .set("AXFrontmost", unsafe { kCFBooleanTrue })?;
            window.element.action("AXRaise")
        },
        Duration::from_secs(2),
        Duration::from_millis(5),
    )?;
    Ok(window.pid)
}

pub(crate) fn observe_pid_focused_window(pid: i32) -> Option<PidFocusedWindow> {
    if pid <= 0 || !accessibility_trusted() {
        return None;
    }
    let application = unsafe { Owned::from_create(AXUIElementCreateApplication(pid)) }?;
    let deadline = Instant::now() + Duration::from_millis(150);
    if unsafe { AXUIElementSetMessagingTimeout(application.0, 0.15) } != 0 {
        return None;
    }
    let focused = application
        .attributes(&["AXFocusedWindow"], deadline)
        .ok()?
        .into_iter()
        .next()
        .flatten()?;
    if Instant::now() >= deadline {
        return None;
    }
    let mut attrs = focused
        .attributes(
            &["AXRole", "AXSubrole", "AXTitle", "AXSheets", "AXChildren"],
            deadline,
        )
        .ok()?
        .into_iter();
    let role = text_attribute(attrs.next().flatten()).ok().flatten();
    let subrole = text_attribute(attrs.next().flatten()).ok().flatten();
    let title = text_attribute(attrs.next().flatten()).ok().flatten();
    let sheets = attrs.next().flatten().and_then(|value| value.array().ok());
    let children = attrs.next().flatten().and_then(|value| value.array().ok());
    let mut has_sheet = sheets.is_some_and(|items| !items.is_empty());
    if !has_sheet {
        if let Some(children) = children {
            for child in children.into_iter().take(64) {
                if Instant::now() >= deadline {
                    break;
                }
                let child_role = child
                    .attributes(&["AXRole"], deadline)
                    .ok()
                    .and_then(|mut values| values.pop().flatten())
                    .and_then(|value| value.string());
                if child_role.as_deref() == Some("AXSheet") {
                    has_sheet = true;
                    break;
                }
            }
        }
    }
    Some(PidFocusedWindow {
        role,
        subrole,
        title,
        has_sheet,
    })
}
