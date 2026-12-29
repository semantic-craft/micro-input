use super::*;

#[derive(Clone)]
struct SidebarGroupingState {
    window: ManagedWindow,
    events: Vec<String>,
    current_grouping: AntigravitySidebarGrouping,
    chinese_labels: bool,
    open_menu_succeeds: bool,
    press_customize_closes_menu: bool,
    submenu_opens_on_right_arrow: bool,
    option_press_closes_menu: bool,
    option_enabled: bool,
    option_pressable: bool,
    focus_control_error: Option<String>,
    expand_sidebar_succeeds: bool,
    submenu_open: bool,
}

#[derive(Clone)]
struct SidebarGroupingProvider(Arc<Mutex<SidebarGroupingState>>);

impl SidebarGroupingProvider {
    fn new(current_grouping: AntigravitySidebarGrouping) -> Self {
        let mut state = SidebarGroupingState {
            window: ManagedWindow {
                identity: ManagedWindowIdentity {
                    bundle_id: "com.google.antigravity".into(),
                    pid: 777,
                    window_id: 9,
                    scope_id: 0,
                    title: "Antigravity".into(),
                },
                controls: Vec::new(),
            },
            events: Vec::new(),
            current_grouping,
            chinese_labels: false,
            open_menu_succeeds: true,
            press_customize_closes_menu: true,
            submenu_opens_on_right_arrow: true,
            option_press_closes_menu: true,
            option_enabled: true,
            option_pressable: true,
            focus_control_error: None,
            expand_sidebar_succeeds: true,
            submenu_open: false,
        };
        state.push_customize_trigger(false, true, true);
        Self(Arc::new(Mutex::new(state)))
    }

    fn events(&self) -> Vec<String> {
        self.0.lock().unwrap().events.clone()
    }
}

impl SidebarGroupingState {
    fn customize_label(&self) -> &'static str {
        if self.chinese_labels {
            "自定义侧边栏"
        } else {
            "Customize Sidebar"
        }
    }

    fn group_by_label(&self) -> &'static str {
        match (self.chinese_labels, self.current_grouping) {
            (false, AntigravitySidebarGrouping::Status) => "Group By Status",
            (false, AntigravitySidebarGrouping::Project) => "Group By Project",
            (true, AntigravitySidebarGrouping::Status) => "分组方式：状态",
            (true, AntigravitySidebarGrouping::Project) => "分组方式：项目",
        }
    }

    fn status_label(&self) -> &'static str {
        if self.chinese_labels {
            "状态"
        } else {
            "Status"
        }
    }

    fn project_label(&self) -> &'static str {
        if self.chinese_labels {
            "项目"
        } else {
            "Project"
        }
    }

    fn push_customize_trigger(&mut self, expanded: bool, enabled: bool, pressable: bool) {
        self.window.controls.retain(|c| c.id != 10);
        self.window.controls.push(ManagedControl {
            id: 10,
            role: "AXPopUpButton".into(),
            label: self.customize_label().into(),
            enabled,
            pressable,
            editable: false,
            focused: false,
            expanded: Some(expanded),
        });
    }

    fn open_parent_menu(&mut self) {
        if let Some(trigger) = self.window.controls.iter_mut().find(|c| c.id == 10) {
            trigger.expanded = Some(true);
        }
        self.window.controls.retain(|c| c.id != 20);
        self.window.controls.push(ManagedControl {
            id: 20,
            role: "AXMenuItem".into(),
            label: self.group_by_label().into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    }

    fn open_submenu(&mut self) {
        self.submenu_open = true;
        self.window.controls.retain(|c| c.id != 30 && c.id != 31);
        self.window.controls.push(ManagedControl {
            id: 30,
            role: "AXMenuItem".into(),
            label: self.status_label().into(),
            enabled: self.option_enabled,
            pressable: self.option_pressable,
            editable: false,
            focused: false,
            expanded: None,
        });
        self.window.controls.push(ManagedControl {
            id: 31,
            role: "AXMenuItem".into(),
            label: self.project_label().into(),
            enabled: self.option_enabled,
            pressable: self.option_pressable,
            editable: false,
            focused: false,
            expanded: None,
        });
    }

    fn close_all_menus(&mut self) {
        self.submenu_open = false;
        self.window
            .controls
            .retain(|c| c.id != 20 && c.id != 30 && c.id != 31);
        if let Some(trigger) = self.window.controls.iter_mut().find(|c| c.id == 10) {
            trigger.expanded = Some(false);
        }
    }
}

impl ManagedAxProvider for SidebarGroupingProvider {
    fn activate_window(&mut self, target: &ManagedWindowIdentity) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push("activate_window".into());
        Ok(())
    }

    fn capture(
        &mut self,
        bundle_id: &str,
        _: CaptureScope,
        activation: WindowActivationPolicy,
    ) -> Result<ManagedWindow, String> {
        let mut st = self.0.lock().unwrap();
        st.events
            .push(format!("capture_full:{bundle_id}:{activation:?}"));
        Ok(st.window.clone())
    }

    fn read(&mut self, target: &ManagedWindowIdentity) -> Result<ManagedWindow, String> {
        let st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        Ok(st.window.clone())
    }

    fn press(&mut self, target: &ManagedWindowIdentity, control: u64) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        let label = st
            .window
            .controls
            .iter()
            .find(|c| c.id == control)
            .map(|c| c.label.clone())
            .ok_or_else(|| blocked("ax_control_removed"))?;
        st.events.push(format!("press:{label}"));
        match control {
            5 => {
                if let Some(btn) = st.window.controls.iter_mut().find(|c| c.id == 5) {
                    if btn.expanded == Some(false) {
                        btn.expanded = Some(true);
                    }
                }
                if st.expand_sidebar_succeeds {
                    st.push_customize_trigger(false, true, true);
                }
            }
            10 => {
                let was_open = st
                    .window
                    .controls
                    .iter()
                    .any(|c| c.id == 10 && c.expanded == Some(true));
                if was_open {
                    if st.press_customize_closes_menu {
                        st.close_all_menus();
                    }
                } else if st.open_menu_succeeds {
                    st.open_parent_menu();
                }
            }
            30 => {
                st.current_grouping = AntigravitySidebarGrouping::Status;
                if st.option_press_closes_menu {
                    st.close_all_menus();
                }
            }
            31 => {
                st.current_grouping = AntigravitySidebarGrouping::Project;
                if st.option_press_closes_menu {
                    st.close_all_menus();
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn focus(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        unreachable!("sidebar grouping must use focus_control, not editable focus")
    }

    fn focus_control(
        &mut self,
        target: &ManagedWindowIdentity,
        control: u64,
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        st.events.push(format!("focus_control:{control}"));
        if let Some(err) = st.focus_control_error.clone() {
            return Err(err);
        }
        Ok(())
    }

    fn scroll(&mut self, _: &ManagedWindowIdentity, _: &DialScrollRequest) -> Result<(), String> {
        unreachable!()
    }

    fn shortcut(
        &mut self,
        _: &ManagedWindowIdentity,
        _: u64,
        _: u16,
        _: &[String],
    ) -> Result<(), String> {
        unreachable!()
    }

    fn insert_text(&mut self, _: &ManagedWindowIdentity, _: u64, _: &str) -> Result<(), String> {
        unreachable!()
    }

    fn submit(&mut self, _: &ManagedWindowIdentity, _: u64) -> Result<(), String> {
        unreachable!()
    }

    fn send_window_key(
        &mut self,
        target: &ManagedWindowIdentity,
        key_code: u16,
        modifiers: &[String],
    ) -> Result<(), String> {
        let mut st = self.0.lock().unwrap();
        assert_eq!(*target, st.window.identity);
        assert!(modifiers.is_empty());
        st.events.push(format!("window_key:0x{key_code:02x}"));
        if key_code == 0x7C && st.submenu_opens_on_right_arrow {
            st.open_submenu();
        } else if key_code == 0x35 {
            if st.submenu_open {
                st.submenu_open = false;
                st.window.controls.retain(|c| c.id != 30 && c.id != 31);
            } else {
                st.close_all_menus();
            }
        }
        Ok(())
    }
}

#[test]
fn sidebar_grouping_rejects_non_antigravity_adapters_without_touching_provider() {
    let provider = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);

    for adapter in [
        "codex",
        "dsh",
        "dsh-desktop",
        "grokbot",
        "cursor",
        "unknown",
    ] {
        let err = controls
            .set_sidebar_grouping(adapter, AntigravitySidebarGrouping::Status)
            .unwrap_err();
        assert_eq!(err, "blocked:unsupported_sidebar_grouping_adapter");
    }
    assert!(provider.events().is_empty());
}

#[test]
fn sidebar_grouping_auto_expands_collapsed_sidebar_and_switches_en_and_zh() {
    for (chinese, toggle_label, toggle_expanded, target_grouping, expected_option) in [
        (
            false,
            "Toggle Sidebar",
            Some(false),
            AntigravitySidebarGrouping::Status,
            "Status",
        ),
        (
            false,
            "Open Sidebar",
            None,
            AntigravitySidebarGrouping::Project,
            "Project",
        ),
        (
            true,
            "切换侧边栏",
            Some(false),
            AntigravitySidebarGrouping::Project,
            "项目",
        ),
    ] {
        let initial = match target_grouping {
            AntigravitySidebarGrouping::Status => AntigravitySidebarGrouping::Project,
            AntigravitySidebarGrouping::Project => AntigravitySidebarGrouping::Status,
        };
        let provider = SidebarGroupingProvider::new(initial);
        {
            let mut st = provider.0.lock().unwrap();
            st.chinese_labels = chinese;
            st.window.controls.clear();
            st.window.controls.push(ManagedControl {
                id: 5,
                role: "AXButton".into(),
                label: toggle_label.into(),
                enabled: true,
                pressable: true,
                editable: false,
                focused: false,
                expanded: toggle_expanded,
            });
        }
        let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);
        controls
            .set_sidebar_grouping("antigravity", target_grouping)
            .expect("sidebar grouping should expand collapsed sidebar and switch");

        let st = provider.0.lock().unwrap();
        assert_eq!(st.current_grouping, target_grouping);
        assert!(
            !st.window.controls.iter().any(|c| c.role == "AXMenuItem"),
            "all grouping menus must be closed after switch"
        );
        let customize_label = st.customize_label();
        assert_eq!(
            st.events,
            vec![
                "capture_full:com.google.antigravity:InteractiveBringToFront".to_string(),
                format!("press:{toggle_label}"),
                format!("press:{customize_label}"),
                "focus_control:20".to_string(),
                "activate_window".to_string(),
                "window_key:0x7c".to_string(),
                format!("press:{expected_option}"),
            ]
        );
    }
}

#[test]
fn sidebar_grouping_short_circuits_idempotently_and_falls_back_to_escape_close() {
    let provider = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Status);
    let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);
    controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
        .expect("already-selected Status should close menu cleanly");
    assert_eq!(
        provider.events(),
        vec![
            "capture_full:com.google.antigravity:InteractiveBringToFront",
            "press:Customize Sidebar",
            "press:Customize Sidebar",
        ]
    );
    assert!(provider
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .iter()
        .all(|c| c.role != "AXMenuItem" && c.expanded != Some(true)));

    let fallback = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    fallback.0.lock().unwrap().press_customize_closes_menu = false;
    let fallback_controls =
        ManagedAxControls::with_readback_timeout(fallback.clone(), Duration::from_millis(60));
    fallback_controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Project)
        .expect("idempotent close should fall back to Escape");
    assert_eq!(
        fallback.events(),
        vec![
            "capture_full:com.google.antigravity:InteractiveBringToFront",
            "press:Customize Sidebar",
            "press:Customize Sidebar",
            "window_key:0x35",
        ]
    );
    assert!(fallback
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .iter()
        .all(|c| c.role != "AXMenuItem" && c.expanded != Some(true)));
}

#[test]
fn sidebar_grouping_presses_option_directly_when_submenu_is_already_open() {
    let provider = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    {
        let mut st = provider.0.lock().unwrap();
        st.open_parent_menu();
        st.open_submenu();
    }
    let controls = ManagedAxControls::with_readback_timeout(provider.clone(), Duration::ZERO);
    controls
        .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
        .expect("already-open submenu should press target option directly");
    assert_eq!(
        provider.0.lock().unwrap().current_grouping,
        AntigravitySidebarGrouping::Status
    );
    assert_eq!(
        provider.events(),
        vec![
            "capture_full:com.google.antigravity:InteractiveBringToFront",
            "press:Status",
        ]
    );
}

#[test]
fn sidebar_grouping_blocks_on_missing_or_disabled_controls_and_cleans_up_open_menus() {
    let missing = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    missing.0.lock().unwrap().window.controls.clear();
    let controls = ManagedAxControls::with_readback_timeout(missing.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:sidebar_customize_control_not_found"
    );

    let disabled_trigger = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    disabled_trigger
        .0
        .lock()
        .unwrap()
        .push_customize_trigger(false, false, true);
    let controls =
        ManagedAxControls::with_readback_timeout(disabled_trigger.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:sidebar_customize_unavailable"
    );
    assert!(!disabled_trigger
        .events()
        .iter()
        .any(|e| e.starts_with("press:")));

    let disabled_option = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    disabled_option.0.lock().unwrap().option_enabled = false;
    let controls =
        ManagedAxControls::with_readback_timeout(disabled_option.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:sidebar_grouping_option_unavailable"
    );
    let escape_count = disabled_option
        .events()
        .iter()
        .filter(|e| e.as_str() == "window_key:0x35")
        .count();
    assert_eq!(escape_count, 2);

    let unfocusable = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    unfocusable.0.lock().unwrap().focus_control_error = Some(blocked("ax_control_not_focusable"));
    let controls = ManagedAxControls::with_readback_timeout(unfocusable.clone(), Duration::ZERO);
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "blocked:ax_control_not_focusable"
    );
    assert!(unfocusable.events().iter().any(|e| e == "window_key:0x35"));
}

#[test]
fn sidebar_grouping_timeouts_report_exact_unconfirmed_codes_and_send_escape_cleanup() {
    let menu_stuck = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    menu_stuck.0.lock().unwrap().open_menu_succeeds = false;
    let controls =
        ManagedAxControls::with_readback_timeout(menu_stuck.clone(), Duration::from_millis(35));
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "unconfirmed:sidebar_customize_menu_open"
    );

    let submenu_stuck = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    submenu_stuck.0.lock().unwrap().submenu_opens_on_right_arrow = false;
    let controls =
        ManagedAxControls::with_readback_timeout(submenu_stuck.clone(), Duration::from_millis(35));
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "unconfirmed:sidebar_grouping_submenu_open"
    );
    assert_eq!(
        submenu_stuck
            .events()
            .iter()
            .filter(|e| e.as_str() == "window_key:0x35")
            .count(),
        2
    );

    let readback_stuck = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    readback_stuck.0.lock().unwrap().option_press_closes_menu = false;
    let controls =
        ManagedAxControls::with_readback_timeout(readback_stuck.clone(), Duration::from_millis(35));
    assert_eq!(
        controls
            .set_sidebar_grouping("antigravity", AntigravitySidebarGrouping::Status)
            .unwrap_err(),
        "unconfirmed:sidebar_grouping_readback"
    );
    assert_eq!(
        readback_stuck
            .events()
            .iter()
            .filter(|e| e.as_str() == "window_key:0x35")
            .count(),
        2
    );
}

#[test]
fn live_executor_dispatches_sidebar_grouping_and_preserves_sidebar_scroll() {
    let driver = RecordingOsDriver::new(true);
    let groups = SidebarGroupingProvider::new(AntigravitySidebarGrouping::Project);
    let executor = LiveHostActionExecutor::with_managed_controls(
        driver.clone(),
        ManagedAxControls::new(groups.clone()),
    );
    let sidebar = SidebarAndArchiveProvider::default();
    let scroll = LiveHostActionExecutor::with_managed_controls(
        driver.clone(),
        ManagedAxControls::new(sidebar.clone()),
    );

    let status_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-group-by-status".into(),
    };
    let project_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-group-by-project".into(),
    };
    let scroll_up_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-scroll-up".into(),
    };
    let scroll_down_cmd = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-scroll-down".into(),
    };
    let wrong_adapter_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "sidebar-group-by-status".into(),
    };

    let r_status = executor.execute("antigravity", "AG15", &status_cmd);
    assert_eq!(r_status.outcome, "executed", "{r_status:?}");

    let r_project = executor.execute("antigravity", "AG17", &project_cmd);
    assert_eq!(r_project.outcome, "executed", "{r_project:?}");

    let r_scroll_up = scroll.execute("antigravity", "AG15", &scroll_up_cmd);
    assert_eq!(r_scroll_up.outcome, "executed", "{r_scroll_up:?}");

    let r_scroll_down = scroll.execute("antigravity", "AG17", &scroll_down_cmd);
    assert_eq!(r_scroll_down.outcome, "executed", "{r_scroll_down:?}");

    let r_wrong = executor.execute("codex", "CX15", &wrong_adapter_cmd);
    assert_eq!(r_wrong.outcome, "blocked", "{r_wrong:?}");
    assert_eq!(r_wrong.detail, "unsupported_agent_command");

    assert!(groups.events().contains(&"press:Status".into()));
    assert!(groups.events().contains(&"press:Project".into()));
    assert_eq!(
        sidebar.0.lock().unwrap().events,
        [
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Previous",
            "capture_full_window:com.google.antigravity",
            "step_sidebar:Next",
        ]
    );
    assert_eq!(
        driver.events(),
        vec![RecordedOsEvent::CheckAccessibilityTrusted; 4]
    );
    let untrusted_driver = RecordingOsDriver::new(false);
    let untrusted_exec = LiveHostActionExecutor::new(untrusted_driver.clone());
    let r_untrusted = untrusted_exec.execute("antigravity", "AG15", &status_cmd);
    assert_eq!(r_untrusted.outcome, "blocked", "{r_untrusted:?}");
    assert_eq!(r_untrusted.detail, "accessibility_untrusted");
    assert_eq!(
        untrusted_driver.events(),
        [RecordedOsEvent::CheckAccessibilityTrusted]
    );
}

#[test]
fn codex_sidebar_activity_and_project_view_switch_idempotently_and_expand_collapsed_sidebar() {
    let codex = Provider::with_target("com.openai.codex", "Start voice mode");
    {
        let mut state = codex.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 501,
            role: "AXCheckBox".into(),
            label: "Activity view".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if let Some(ctrl) = fixture.window.controls.iter_mut().find(|c| c.id == id) {
                ctrl.expanded = Some(!ctrl.expanded.unwrap_or(false));
            }
        });
    }
    let exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        codex.controls(),
    );
    let activity_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "sidebar-activity-view".into(),
    };
    let project_cmd = ResolvedHostAction::AgentCommand {
        adapter: "codex".into(),
        command: "sidebar-project-view".into(),
    };
    let press_events = || -> Vec<String> {
        codex
            .events()
            .into_iter()
            .filter(|e| e.starts_with("press:"))
            .collect()
    };

    let r_project_noop = exec.execute("Codex · Micro Input", "AG17", &project_cmd);
    assert_eq!(r_project_noop.outcome, "executed", "{r_project_noop:?}");
    assert!(press_events().is_empty());

    let r_activity = exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_activity.outcome, "executed", "{r_activity:?}");
    assert_eq!(press_events(), vec!["press:Activity view".to_string()]);

    let r_activity_noop = exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_activity_noop.outcome, "executed", "{r_activity_noop:?}");
    assert_eq!(press_events().len(), 1);

    let r_project = exec.execute("Codex · Micro Input", "AG17", &project_cmd);
    assert_eq!(r_project.outcome, "executed", "{r_project:?}");
    assert_eq!(press_events().len(), 2);

    // Collapsed left sidebar expands via "显示侧边栏" before enabling "活动视图".
    let collapsed = Provider::with_target("com.openai.codex", "Start voice mode");
    {
        let mut state = collapsed.0.lock().unwrap();
        state.effect = PressEffect::NoChange;
        state.window.controls.push(ManagedControl {
            id: 601,
            role: "AXButton".into(),
            label: "显示侧边栏".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: Some(false),
        });
        state.after_press = Some(|fixture, _label, id| {
            if id == 601 {
                if let Some(sidebar_btn) = fixture.window.controls.iter_mut().find(|c| c.id == 601)
                {
                    sidebar_btn.label = "隐藏侧边栏".into();
                    sidebar_btn.expanded = Some(true);
                }
                fixture.window.controls.push(ManagedControl {
                    id: 602,
                    role: "AXCheckBox".into(),
                    label: "查看活动".into(),
                    enabled: true,
                    pressable: true,
                    editable: false,
                    focused: false,
                    expanded: None,
                });
            } else if id == 602 {
                if let Some(act_btn) = fixture.window.controls.iter_mut().find(|c| c.id == 602) {
                    act_btn.label = "关闭活动视图".into();
                    act_btn.expanded = Some(true);
                }
            }
        });
    }
    let collapsed_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        collapsed.controls(),
    );
    let r_collapsed = collapsed_exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_collapsed.outcome, "executed", "{r_collapsed:?}");
    let collapsed_presses: Vec<String> = collapsed
        .events()
        .into_iter()
        .filter(|e| e.starts_with("press:"))
        .collect();
    assert_eq!(
        collapsed_presses,
        vec!["press:显示侧边栏".to_string(), "press:查看活动".to_string()]
    );

    // Unknown neutral state fails closed without toggling blindly.
    let unknown = Provider::with_target("com.openai.codex", "Start voice mode");
    unknown
        .0
        .lock()
        .unwrap()
        .window
        .controls
        .push(ManagedControl {
            id: 701,
            role: "AXCheckBox".into(),
            label: "Activity view".into(),
            enabled: true,
            pressable: true,
            editable: false,
            focused: false,
            expanded: None,
        });
    let unknown_exec = LiveHostActionExecutor::with_managed_controls(
        RecordingOsDriver::new(true),
        unknown.controls(),
    );
    let r_unknown = unknown_exec.execute("Codex · Micro Input", "AG15", &activity_cmd);
    assert_eq!(r_unknown.outcome, "blocked", "{r_unknown:?}");
    assert_eq!(
        r_unknown.detail,
        "blocked:codex_activity_view_state_unknown"
    );
    assert!(!unknown.events().iter().any(|e| e.starts_with("press:")));

    // Wrong adapter is rejected.
    let wrong_adapter = ResolvedHostAction::AgentCommand {
        adapter: "antigravity".into(),
        command: "sidebar-activity-view".into(),
    };
    let r_wrong = exec.execute("Antigravity", "AG15", &wrong_adapter);
    assert_eq!(r_wrong.outcome, "blocked", "{r_wrong:?}");
    assert_eq!(r_wrong.detail, "unsupported_agent_command");
}
