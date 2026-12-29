use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ObservedModelPickerPopupState {
    Open,
    Closed,
    Unknown,
}

pub(super) fn select_unique_model_trigger(
    window: &ManagedWindow,
    matches_label: fn(&str) -> bool,
) -> Result<Option<&ManagedControl>, String> {
    let popup_candidates: Vec<&ManagedControl> = window
        .controls
        .iter()
        .filter(|c| {
            c.enabled && c.pressable && c.role == "AXPopUpButton" && matches_label(&c.label)
        })
        .collect();
    if let [trigger] = popup_candidates.as_slice() {
        return Ok(Some(*trigger));
    }
    if popup_candidates.len() > 1 {
        return Err(blocked("ambiguous_model_picker_control"));
    }
    let button_candidates: Vec<&ManagedControl> = window
        .controls
        .iter()
        .filter(|c| c.enabled && c.pressable && c.role == "AXButton" && matches_label(&c.label))
        .collect();
    if let [trigger] = button_candidates.as_slice() {
        return Ok(Some(*trigger));
    }
    if button_candidates.len() > 1 {
        return Err(blocked("ambiguous_model_picker_control"));
    }
    Ok(None)
}

fn has_codex_popover_menu_items(window: &ManagedWindow) -> bool {
    window
        .controls
        .iter()
        .any(|c| c.role == "AXMenuItem" && is_codex_popover_menu_item(&c.label))
}

pub(super) fn unique_codex_model_trigger(window: &ManagedWindow) -> Option<&ManagedControl> {
    // Prefer a model popup, then a model button, then an effort popup.
    // Ambiguity at the highest available priority blocks lower priorities.
    let mut candidates = [Vec::new(), Vec::new(), Vec::new()];
    for c in window.controls.iter().filter(|c| c.enabled && c.pressable) {
        let role = c.role.as_str();
        let class = classify_ax_control(
            Some(ManagedAdapter::Codex),
            role,
            &c.label,
            c.pressable,
            c.editable,
        );
        match (role, class) {
            ("AXPopUpButton", Some(AxControlClass::ModelPicker)) => candidates[0].push(c),
            ("AXButton", Some(AxControlClass::ModelPicker)) => candidates[1].push(c),
            ("AXPopUpButton", Some(AxControlClass::Reasoning)) => candidates[2].push(c),
            _ => {}
        }
    }
    let best = candidates.iter().find(|items| !items.is_empty())?;
    match best.as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}

pub(super) fn is_codex_model_popover_visible(window: &ManagedWindow) -> bool {
    has_codex_popover_menu_items(window)
        || unique_codex_model_trigger(window).is_some_and(|c| c.expanded == Some(true))
}

pub(super) fn observe_model_picker_popup_state(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> Result<ObservedModelPickerPopupState, String> {
    match adapter {
        ManagedAdapter::Antigravity => {
            let trigger = select_unique_model_trigger(window, ag::is_model_picker_trigger)?;
            Ok(match trigger.and_then(|c| c.expanded) {
                Some(true) => ObservedModelPickerPopupState::Open,
                Some(false) => ObservedModelPickerPopupState::Closed,
                None => ObservedModelPickerPopupState::Unknown,
            })
        }
        ManagedAdapter::Dsh => {
            let trigger = select_unique_model_trigger(window, is_dsh_model_picker_trigger)?;
            Ok(match trigger.and_then(|c| c.expanded) {
                Some(true) => ObservedModelPickerPopupState::Open,
                Some(false) => ObservedModelPickerPopupState::Closed,
                None => ObservedModelPickerPopupState::Unknown,
            })
        }
        ManagedAdapter::Codex => {
            if is_codex_model_popover_visible(window) {
                return Ok(ObservedModelPickerPopupState::Open);
            }
            if unique_codex_model_trigger(window).and_then(|c| c.expanded) == Some(false) {
                return Ok(ObservedModelPickerPopupState::Closed);
            }
            Ok(ObservedModelPickerPopupState::Unknown)
        }
        ManagedAdapter::GrokBot => Ok(ObservedModelPickerPopupState::Unknown),
    }
}

pub(super) fn confirm_popup_expansion_with_reason<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    control_id: u64,
    timeout: Duration,
    unconfirmed_reason: &str,
) -> Result<bool, String> {
    let deadline = Instant::now() + timeout;
    let mut backoff_ms = 2u64;
    loop {
        let ctrl = provider
            .read_control(target, control_id)
            .map_err(|error| format!("unconfirmed:{error}"))?;
        match ctrl.expanded {
            Some(true) => return Ok(true),
            None => return Ok(false),
            Some(false) => {
                let now = Instant::now();
                if now >= deadline {
                    return Err(format!("unconfirmed:{unconfirmed_reason}"));
                }
                let remaining = deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms).min(15);
            }
        }
    }
}

pub(super) fn confirm_popup_expansion<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    control_id: u64,
    timeout: Duration,
) -> Result<bool, String> {
    confirm_popup_expansion_with_reason(
        provider,
        target,
        control_id,
        timeout,
        "model_picker_open_readback",
    )
}

pub(super) fn poll_optional_popup_expansion<P: provider::ManagedAxProvider>(
    provider: &mut P,
    target: &ManagedWindowIdentity,
    control_id: u64,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    let mut backoff_ms = 2u64;
    loop {
        let Ok(ctrl) = provider.read_control(target, control_id) else {
            return false;
        };
        match ctrl.expanded {
            Some(true) => return true,
            None => return false,
            Some(false) => {
                let now = Instant::now();
                if now >= deadline {
                    return false;
                }
                let remaining = deadline.saturating_duration_since(now);
                std::thread::sleep(remaining.min(Duration::from_millis(backoff_ms)));
                backoff_ms = next_readback_backoff_ms(backoff_ms).min(15);
            }
        }
    }
}

pub(super) fn select_latest_subagent_trigger(
    window: &ManagedWindow,
    matches_popup_label: fn(&str) -> bool,
    matches_button_label: Option<fn(&str) -> bool>,
) -> Option<&ManagedControl> {
    if let Some(popup) = window.controls.iter().rfind(|c| {
        c.enabled && c.pressable && c.role == "AXPopUpButton" && matches_popup_label(&c.label)
    }) {
        return Some(popup);
    }
    let button_matcher = matches_button_label?;
    window
        .controls
        .iter()
        .rfind(|c| c.enabled && c.pressable && c.role == "AXButton" && button_matcher(&c.label))
}

pub(super) fn observe_subagent_picker_popup_state(
    window: &ManagedWindow,
    adapter: ManagedAdapter,
) -> ObservedModelPickerPopupState {
    let trigger = match adapter {
        ManagedAdapter::Antigravity => {
            select_latest_subagent_trigger(window, ag::is_subagent_popup_trigger, None)
        }
        ManagedAdapter::Dsh => select_latest_subagent_trigger(
            window,
            is_dsh_subagent_picker_trigger,
            Some(is_dsh_subagent_picker_trigger),
        ),
        ManagedAdapter::Codex => select_latest_subagent_trigger(
            window,
            is_codex_subagent_picker_trigger,
            Some(is_codex_subagent_picker_trigger),
        ),
        ManagedAdapter::GrokBot => None,
    };
    match trigger.and_then(|c| c.expanded) {
        Some(true) => ObservedModelPickerPopupState::Open,
        Some(false) => ObservedModelPickerPopupState::Closed,
        None => ObservedModelPickerPopupState::Unknown,
    }
}
