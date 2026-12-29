use super::*;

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
