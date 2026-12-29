import AppKit
import Observation

final class CreatorMicroStageView: FormStack {
    let store: CoreStore
    let navigation: WorkbenchNavigationModel
    private let board: CreatorMicroBoardView

    init(store: CoreStore, navigation: WorkbenchNavigationModel) {
        self.store = store
        self.navigation = navigation
        board = CreatorMicroBoardView(store: store, agentKind: .custom)
        super.init([], spacing: 20)
        observeProfiles()
    }
    private func observeProfiles() {
        let store = self.store
        let s = withObservationTracking {
            store.sidebar
        } onChange: { [weak self] in
            DispatchQueue.main.async { [weak self] in self?.observeProfiles() }
        }
        let kind = AgentProfileKind.from(
            row: s.sidebarRows.first(where: { $0.isSelected }), fallback: s.selectedDisplayName)
        board.agentKind = kind
        subviews = [
            LiveSection {
                let h = store.header
                return column(spacing: 5) {
                    caption(store.tr("当前控制"))
                    UITheme.label(
                        h.hostExecutionEnabled ? s.effectiveActiveProfileDisplayName : store.tr("已暂停软件按键映射"),
                        font: UITheme.title)
                    caption(s.stageStatusSubtitle(deviceConnected: h.deviceConnected, locale: store.locale))
                }
            }
        ]
        if s.unifiedProfileMode {
            let items = s.quickSwitchStripItems()
            if !items.isEmpty {
                let strip = FormStack([
                    row(
                        [
                            sectionTitle(store.tr("快速切换")),
                            caption(s.sideButtonBehavior == "cycle_quick_profiles" ? store.tr("支持侧键轮切") : ""),
                        ], stretch: 0)
                ])
                let pills = items.map { item in
                    let name = DesktopAgent.displayName(item.displayName, locale: store.locale)
                    let button = ActionButton(
                        (item.isActive ? "● " : "") + name, AccessibilityID.boardQuickSwitch(item.profileId),
                        selected: item.isActive || item.isSelected
                    ) {
                        store.send(.sidebar(.selectProfile(item.profileId)))
                    }
                    button.toolTip = name
                    button.setAccessibilitySelected(item.isActive || item.isSelected)
                    return button
                }
                strip.addSubview(gridRows(pills, columns: 4))
                addSubview(strip.identified(AccessibilityID.boardQuickSwitchStrip))
            }
        } else {
            addSubview(BoardLayerOverview(store: store, board: s.boardLayers))
        }
        addSubview(LiveSection { Self.warning(store) })
        if s.selectedProfileId != nil {
            addSubview(layerControls(s, kind))
            addSubview(board)
            addSubview(LiveSection { Self.sessions(store, kind) })
            addSubview(
                CreatorMicroInlineInspectorView(
                    store: store, agentKind: kind,
                    onOpenFullActionLibrary: { [weak self] in
                        if let window = self?.window {
                            presentSheet(ClassicActionLibrarySheet(store: store), in: window)
                        }
                    },
                    onOpenMacroLibrary: { [weak self] in
                        if let window = self?.window {
                            presentSheet(ClassicMacroAndMultiLibrarySheet(store: store), in: window)
                        }
                    }, onOpenAdvancedHardwareSettings: navigation.openAdvancedHardwareSettings))
        } else {
            addSubview(
                settingsCard {
                    settingsRow(
                        store.tr(s.unifiedProfileMode ? "尚未选择应用方案" : "此档位尚未分配应用"),
                        subtitle: store.tr("在应用方案中选择或新建方案后，即可查看与编辑对应按键。"))
                })
        }
        invalidateForm()
    }

    private func layerControls(_ s: SidebarSliceModel, _ kind: AgentProfileKind) -> NSView {
        let store = self.store
        let layers = CommandMenu(store.tr("按键层"), AccessibilityID.boardLayerMenu)
        layers.setAccessibilityValue(s.inspectorLayerName)
        for tab in s.layerTabs { layers.add(tab.name) { store.send(.canvas(.selectLayer(tab.id))) } }
        layers.menu?.addItem(.separator())
        layers.add(store.tr("新建层")) {
            promptName(store, title: "新建按键层") {
                store.send(.inspector(.createCustomLayer(name: $0.isEmpty ? "自定义层" : $0)))
            }
        }
        layers.add(store.tr("重命名当前层"), enabled: !s.isProtectedLayer) {
            promptName(store, title: "重命名当前按键层", initial: s.inspectorLayerName) {
                store.send(.inspector(.renameSelectedLayer(name: $0)))
            }
        }
        layers.add(store.tr("复制当前层")) { store.send(.inspector(.duplicateSelectedLayer(name: ""))) }
        layers.add(store.tr("删除当前层"), enabled: !s.isProtectedLayer && s.layerTabs.count > 1) {
            store.send(.inspector(.deleteSelectedLayer))
        }
        let line = row(
            [
                FormStack(
                    [
                        sectionTitle(s.selectedDisplayName),
                        caption((store.locale == .en ? "Editing · " : "正在编辑 · ") + s.inspectorLayerName),
                    ], spacing: 4), layers,
            ], stretch: 0)
        if let pid = s.selectedProfileId, pid != s.activeHostProfileId {
            line.addSubview(
                ActionButton(store.tr("启用此方案"), AccessibilityID.boardActivateProfile) {
                    store.send(.sidebar(.selectProfile(pid)))
                })
        }
        if s.showsProfileLockControls {
            let locked = s.isProfileLocked && s.lockedProfileId == s.selectedProfileId
            let lock = ActionButton(
                store.tr(locked ? "已锁定（点击解锁）" : "锁定此方案"), AccessibilityID.boardLockProfile, selected: locked
            ) {
                store.send(.sidebar(.setProfileLocked(!locked)))
            }
            lock.valueText = locked ? "locked" : "unlocked"
            line.addSubview(lock)
        }
        if let agent = kind.desktopAgent {
            line.addSubview(
                ActionButton(store.tr("打开应用"), AccessibilityID.boardOpenApp) {
                    if let url = DesktopAgent.cachedAppURL(for: agent.bundleID) {
                        NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
                    }
                })
        }
        return line
    }

    private static func warning(_ store: CoreStore) -> NSView {
        let h = store.header
        guard h.bannerKind != "Ready" else { return FormStack() }
        let banner = row([caption(h.bannerText)], stretch: 0)
        banner.inset = 12
        banner.fill = UITheme.surface
        if !h.accessibilityTrusted {
            banner.addSubview(
                ActionButton(store.tr("授权辅助功能"), AccessibilityID.boardBannerAccessibility, selected: true) {
                    store.send(.header(.openAccessibilitySettings))
                })
        }
        if h.canRetryHostCleanup {
            banner.addSubview(
                ActionButton(store.tr("重试清理"), AccessibilityID.boardBannerRetryCleanup) {
                    store.send(.header(.retryHostCleanup))
                })
        }
        if !h.deviceConnected {
            banner.addSubview(
                ActionButton(store.tr("重新检测键盘"), AccessibilityID.boardBannerConnect) {
                    store.send(.header(.connectKeyboard))
                })
        }
        if !h.hostExecutionEnabled {
            banner.addSubview(
                ActionButton(store.tr("开启按键映射"), AccessibilityID.boardBannerEnableExecution) {
                    store.send(.header(.setExecutionEnabled(true)))
                })
        }
        return banner
    }

    private static func sessions(_ store: CoreStore, _ agentKind: AgentProfileKind) -> NSView {
        let locale = store.locale
        let canvas = store.canvas
        let sessions = store.sessionStrip
        let keys = canvas.keycapCells.filter {
            canvas.protectedLock == nil && agentKind.supportsLiveSessionSlots && $0.slotRole == "TaskKey"
                && (0..<6).contains($0.primarySlot)
        }
        guard !keys.isEmpty else { return FormStack() }
        let controls = row([sectionTitle(store.tr("会话")), caption(sessionSummary(sessions, locale))], stretch: 1)
        if sessions.unreadCompletedCount > 0 {
            controls.addSubview(
                ActionButton(store.tr("已读熄灯"), AccessibilityID.sessionsAcknowledgeAll) {
                    store.send(.sessionStrip(.acknowledgeAllCompleted))
                })
        }
        let filter = ActionButton(store.tr("灯光筛选"), AccessibilityID.sessionsLightingFilter, symbol: "lightbulb") {}
        let popover = NSPopover()
        popover.behavior = .transient
        filter.perform = { [weak filter] in
            guard let filter else { return }
            let controller = NSViewController()
            controller.view = FormScrollView(SimpleLightingControlCard(store: store, compact: true).insetBy(14))
            popover.contentViewController = controller
            popover.contentSize = NSSize(width: 380, height: 430)
            popover.show(relativeTo: filter.bounds, of: filter, preferredEdge: .minY)
        }
        controls.addSubview(filter)
        return column {
            controls
            settingsCard {
                for key in keys {
                    let slot = sessions.sessionSlots.first { $0.slotIndex == key.primarySlot }
                    SessionTitleRow(
                        slotIndex: key.primarySlot,
                        title: slot?.title.isEmpty == false ? slot!.title : store.tr("尚未分配会话"), sessionSlot: slot,
                        isSelected: canvas.selectedSurface == key.surface, locale: locale
                    ) {
                        if let surface = CoreCommand.ControlSurfaceId(rawValue: key.surface) {
                            store.send(.canvas(.selectSurface(surface)))
                        }
                    }
                }
            }
        }
    }
}

private func sessionSummary(_ sessions: SessionStripSliceModel, _ locale: ResolvedLocale) -> String {
    if locale == .en {
        return
            "\(sessions.attentionCount) Needs Response · Running \(sessions.workingCount) · Unread \(sessions.unreadCompletedCount)"
    }
    return "\(sessions.attentionCount) 待回应 · 进行中 \(sessions.workingCount) · 未读 \(sessions.unreadCompletedCount)"
}

final class SimpleLightingControlCard: FormStack {
    init(store: CoreStore, compact: Bool = false) {
        super.init()
        identified(AccessibilityID.lightingCard)
        addSubview(
            LiveSection {
                let locale = store.locale
                let ss = store.sessionStrip
                let lp = ss.simpleLighting
                return column {
                    row([sectionTitle(store.tr("会话灯光")), caption(sessionSummary(ss, locale))], stretch: 1)

                    settingsCard {
                        lightingSwitchRow(
                            store.tr("开启灯光"),
                            subtitle: compact ? nil : store.tr("启用小键盘会话状态灯与环境底光反馈"),
                            showsDivider: lp.lightingEnabled,
                            value: lp.lightingEnabled,
                            control: .enabled
                        ) { store.send(.sessionStrip(.setLightingEnabled($0))) }

                        if lp.lightingEnabled {
                            lightingSwitchRow(
                                store.tr("随会话状态变色"),
                                subtitle: compact ? nil : store.tr("按进行中、待确认与已完成状态自动切换灯光颜色"),
                                showsDivider: true,
                                value: lp.autoSessionColor,
                                control: .autoSessionColor
                            ) { store.send(.sessionStrip(.setAutoSessionColor($0))) }

                            let showSessionSaRgbSync =
                                !compact
                                && (store.v070Hardware.supported || store.v070Hardware.sessionSaRgbSyncEnabled)
                            lightingSwitchRow(
                                store.tr("仅点亮待响应会话"),
                                subtitle: compact ? nil : store.tr("待审批呼吸并点亮底光，已完成常亮"),
                                showsDivider: true,
                                value: lp.onlyGlowOnAttentionOrCompleted,
                                control: .onlyAttention
                            ) { store.send(.sessionStrip(.setOnlyGlowOnAttentionOrCompleted($0))) }

                            lightingSwitchRow(
                                store.tr("进行中的会话也亮呼吸灯"),
                                subtitle: compact ? nil : store.tr("任务运行期间以柔和呼吸灯效提示后台进展"),
                                showsDivider: showSessionSaRgbSync,
                                value: lp.glowOnWorking,
                                control: .glowOnWorking
                            ) { store.send(.sessionStrip(.setGlowOnWorking($0))) }

                            if showSessionSaRgbSync {
                                settingsRow(store.tr("单键状态灯同步"), subtitle: store.tr("按会话状态自动映射自定义单键灯效，退出或休眠时自动恢复默认")) {
                                    CheckButton(
                                        on: store.v070Hardware.sessionSaRgbSyncEnabled,
                                        enabled: !store.v070Hardware.busy, change: store.setV070SessionSaRgbSync
                                    ).identified(AccessibilityID.lightingV070SaRgbSync)
                                }
                            }
                        }
                    }
                    if lp.lightingEnabled {
                        if !compact { sectionTitle(store.tr("灯效选项")) }
                        settingsCard {
                            settingsRow(
                                store.tr("完成与空闲时的颜色"), subtitle: compact ? nil : store.tr("会话完成待检视或空闲待机时的默认灯光"),
                                showsDivider: true
                            ) {
                                SelectDropdown(
                                    options: L10n.ambientLightingColors(locale),
                                    selection: lp.ambientColor
                                ) {
                                    guard let value = CoreCommand.AmbientColorPreset(rawValue: $0) else { return }
                                    store.send(.sessionStrip(.setAmbientColor(value)))
                                }.identified(AccessibilityID.lightingAmbientColor)
                            }
                            settingsRow(
                                store.tr("进行中时的颜色"), subtitle: compact ? nil : store.tr("后台代理持续生成或执行工具时的灯光"),
                                showsDivider: true
                            ) {
                                SelectDropdown(
                                    options: L10n.workingLightingColors(locale),
                                    selection: lp.workingColor
                                ) {
                                    guard let value = CoreCommand.AmbientColorPreset(rawValue: $0) else { return }
                                    store.send(.sessionStrip(.setWorkingColor(value)))
                                }.identified(AccessibilityID.lightingWorkingColor)
                            }
                            settingsRow(
                                store.tr("整体亮度"), subtitle: compact ? nil : store.tr("调节 Creator Micro 会话灯光的整体亮度"),
                                showsDivider: true
                            ) {
                                SelectDropdown(
                                    options: L10n.brightnessOptions(locale),
                                    selection: lp.brightness
                                ) {
                                    guard let value = CoreCommand.LightingBrightnessPreset(rawValue: $0) else { return }
                                    store.send(.sessionStrip(.setBrightnessPreset(value)))
                                }.identified(AccessibilityID.lightingBrightness)
                            }
                            settingsRow(store.tr("自动熄灯"), subtitle: compact ? nil : store.tr("无操作后自动熄灭灯光，按键或会话变化时自动亮起"))
                            {
                                SelectDropdown(
                                    options: L10n.autoOffOptions(locale),
                                    selection: lp.autoOffTimeout
                                ) {
                                    guard let value = CoreCommand.LightingTimeoutPreset(rawValue: $0) else { return }
                                    store.send(.sessionStrip(.setAutoOffTimeout(value)))
                                }.identified(AccessibilityID.lightingTimeout)
                            }
                        }
                        settingsCard {
                            settingsRow(
                                store.tr("在键盘上预览"), subtitle: compact ? nil : store.tr("临时点亮不同会话状态灯以核对色彩层次"),
                                showsDivider: true
                            ) {
                                gridRows(
                                    [
                                        ActionButton(store.tr("完成与空闲"), AccessibilityID.lightingTestPreviewCompleted) {
                                            store.send(.sessionStrip(.triggerTestLighting(.completed)))
                                        },
                                        ActionButton(store.tr("进行中"), AccessibilityID.lightingTestPreviewThinking) {
                                            store.send(.sessionStrip(.triggerTestLighting(.thinking)))
                                        },
                                        ActionButton(store.tr("待确认"), AccessibilityID.lightingTestPreviewAwaitingInput)
                                        { store.send(.sessionStrip(.triggerTestLighting(.awaitingInput))) },
                                        ActionButton(store.tr("恢复自动"), AccessibilityID.lightingTestPreviewAuto) {
                                            store.send(.sessionStrip(.triggerTestLighting(nil)))
                                        },
                                    ], columns: compact ? 2 : 4)
                            }
                            settingsRow(store.tr("未读完成灯状态"), subtitle: compact ? nil : store.tr("清除所有已完成会话的未读蓝灯提示")) {
                                ActionButton(store.tr("全部标为已读"), AccessibilityID.lightingAcknowledgeAll) {
                                    store.send(.sessionStrip(.acknowledgeAllCompleted))
                                }
                            }
                        }
                    }
                }
            })
    }
}

@MainActor private func lightingSwitchRow(
    _ title: String, subtitle: String?, showsDivider: Bool, value: Bool, control: AccessibilityID.LightingToggle,
    onChange: @escaping (Bool) -> Void
) -> NSView {
    settingsRow(title, subtitle: subtitle, showsDivider: showsDivider) {
        CheckButton(on: value, change: onChange).identified(AccessibilityID.lightingToggle(control))
    }
}
