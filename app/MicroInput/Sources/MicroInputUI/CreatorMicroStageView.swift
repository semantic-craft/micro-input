import AppKit
import SwiftUI

struct CreatorMicroStageView: View {
    let store: CoreStore
    var onOpenFullActionLibrary: () -> Void
    var onOpenMacroLibrary: () -> Void
    var onPromptNewLayer: () -> Void
    var onPromptRenameLayer: () -> Void
    var onOpenAdvancedHardwareSettings: (() -> Void)? = nil

    var body: some View {
        let s = store.sidebar
        let h = store.header
        let locale = store.locale
        let agentKind = AgentProfileKind.from(
            row: s.sidebarRows.first(where: { $0.isSelected }),
            fallback: s.selectedDisplayName
        )
        let activeTitle = s.effectiveActiveProfileDisplayName
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 6) {
                    Text(store.tr("当前控制"))
                        .font(SwiftTheme.caption)
                        .foregroundStyle(SwiftTheme.textSecondary)
                    Text(h.hostExecutionEnabled ? activeTitle : store.tr("已暂停软件按键映射"))
                        .font(SwiftTheme.title)
                        .foregroundStyle(SwiftTheme.textPrimary)
                    Text(s.stageStatusSubtitle(deviceConnected: h.deviceConnected, locale: locale))
                        .font(SwiftTheme.caption)
                        .foregroundStyle(SwiftTheme.textSecondary)
                }
                Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)
                if s.unifiedProfileMode {
                    QuickSwitchProfileStripView(
                        store: store,
                        items: s.quickSwitchStripItems(),
                        sideButtonCycles: s.sideButtonBehavior == "cycle_quick_profiles"
                    )
                } else {
                    BoardLayerOverview(store: store, board: s.boardLayers)
                }
                if h.bannerKind != "Ready" { healthWarningBanner(h: h) }
                if s.selectedProfileId != nil {
                    HStack(alignment: .center, spacing: 10) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(s.selectedDisplayName)
                                .font(SwiftTheme.sectionHeader)
                                .foregroundStyle(SwiftTheme.textPrimary)
                            Text(locale == .en ? "Editing · \(s.inspectorLayerName)" : "正在编辑 · \(s.inspectorLayerName)")
                                .font(SwiftTheme.caption)
                                .foregroundStyle(SwiftTheme.textSecondary)
                        }
                        Spacer(minLength: 0)
                        Menu {
                            ForEach(s.layerTabs) { tab in
                                Button(tab.name) { store.send(.canvas(.selectLayer(tab.id))) }
                            }
                            Divider()
                            Button(store.tr("新建层")) { onPromptNewLayer() }
                            Button(store.tr("重命名当前层")) { onPromptRenameLayer() }.disabled(s.isProtectedLayer)
                            Button(store.tr("复制当前层")) {
                                store.send(.inspector(.duplicateSelectedLayer(name: "")))
                            }
                            Button(store.tr("删除当前层"), role: .destructive) { store.send(.inspector(.deleteSelectedLayer)) }
                                .disabled(s.isProtectedLayer || s.layerTabs.count <= 1)
                        } label: {
                            CapsuleMenuLabel(store.tr("按键层"), icon: "square.3.layers.3d")
                        }
                        .menuStyle(.borderlessButton)
                        .menuIndicator(.hidden)
                        .focusEffectDisabled()
                        .fixedSize()
                        .accessibilityIdentifier(AccessibilityID.boardLayerMenu)
                        .accessibilityValue(s.inspectorLayerName)

                        if let profileId = s.selectedProfileId, profileId != s.activeHostProfileId {
                            Button(store.tr("启用此方案")) {
                                store.send(.sidebar(.selectProfile(profileId)))
                            }
                            .surfaceButton(.primary)
                            .accessibilityIdentifier(AccessibilityID.boardActivateProfile)
                        }
                        if s.showsProfileLockControls, s.selectedProfileId != nil {
                            let isLockedToSelected = s.isProfileLocked && s.lockedProfileId == s.selectedProfileId
                            Button(isLockedToSelected ? store.tr("已锁定（点击解锁）") : store.tr("锁定此方案")) {
                                store.send(.sidebar(.setProfileLocked(!isLockedToSelected)))
                            }
                            .surfaceButton(isLockedToSelected ? .primary : .secondary)
                            .accessibilityIdentifier(AccessibilityID.boardLockProfile)
                            .accessibilityValue(isLockedToSelected ? "locked" : "unlocked")
                        }
                        if let agent = agentKind.desktopAgent {
                            Button(store.tr("打开应用")) {
                                if let url = DesktopAgent.cachedAppURL(for: agent.bundleID) {
                                    NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
                                }
                            }
                            .surfaceButton(.secondary)
                            .accessibilityIdentifier(AccessibilityID.boardOpenApp)
                        }
                    }
                    BoardHost(store: store, agentKind: agentKind)
                        .id(ObjectIdentifier(store))
                        .frame(maxWidth: .infinity)
                        .frame(height: 420)
                    CreatorMicroSessionListView(store: store, agentKind: agentKind)
                    CreatorMicroInlineInspectorView(
                        store: store,
                        agentKind: agentKind,
                        onOpenFullActionLibrary: onOpenFullActionLibrary,
                        onOpenMacroLibrary: onOpenMacroLibrary,
                        onOpenAdvancedHardwareSettings: onOpenAdvancedHardwareSettings
                    )
                    .frame(minHeight: 400, idealHeight: 540, maxHeight: 540)
                    .background(SwiftTheme.surface, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 16, style: .continuous)
                            .stroke(SwiftTheme.hairlineBorder, lineWidth: 1)
                    )
                } else if s.unifiedProfileMode {
                    SettingsCard {
                        SettingsRow(
                            store.tr("尚未选择应用方案"),
                            subtitle: store.tr("在应用方案中选择或新建方案后，即可查看与编辑对应按键。")
                        )
                    }
                } else {
                    SettingsCard {
                        SettingsRow(store.tr("此档位尚未分配应用"), subtitle: store.tr("在应用方案中分配后，即可查看与编辑对应按键。"))
                    }
                }
            }
            .padding(UITheme.Layout.pagePadding)
            .frame(maxWidth: UITheme.Layout.contentMaxWidth, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .top)
        }
        .background(SwiftTheme.pageBackground)
    }

    private func healthWarningBanner(h: HeaderSliceModel) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "exclamationmark.circle")
                .foregroundStyle(SwiftTheme.textSecondary)
            Text(h.bannerText)
                .font(SwiftTheme.caption)
                .foregroundStyle(SwiftTheme.textPrimary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer()
            if !h.accessibilityTrusted {
                Button(store.tr("授权辅助功能")) {
                    store.send(.header(.openAccessibilitySettings))
                }
                .surfaceButton(.primary)
                .accessibilityIdentifier(AccessibilityID.boardBannerAccessibility)
            }
            if h.canRetryHostCleanup {
                Button(store.tr("重试清理")) {
                    store.send(.header(.retryHostCleanup))
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.boardBannerRetryCleanup)
            }
            if !h.deviceConnected {
                Button(store.tr("重新检测键盘")) {
                    store.send(.header(.connectKeyboard))
                }
                .surfaceButton(.primary)
                .accessibilityIdentifier(AccessibilityID.boardBannerConnect)
            }
            if !h.hostExecutionEnabled {
                Button(store.tr("开启按键映射")) {
                    store.send(.header(.setExecutionEnabled(true)))
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.boardBannerEnableExecution)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .background(SwiftTheme.surface, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .stroke(SwiftTheme.hairlineBorder, lineWidth: 1)
        )
    }
}

struct QuickSwitchProfileStripView: View {
    let store: CoreStore
    let items: [QuickSwitchStripItem]
    let sideButtonCycles: Bool

    var body: some View {
        let locale = store.locale
        if !items.isEmpty {
            VStack(alignment: .leading, spacing: 10) {
                SettingsSectionHeader(store.tr("快速切换")) {
                    if sideButtonCycles {
                        Text(store.tr("支持侧键轮切"))
                            .font(SwiftTheme.micro)
                            .foregroundStyle(SwiftTheme.textMuted)
                    }
                }
                ViewThatFits(in: .horizontal) {
                    pillRow(locale: locale)
                    ScrollView(.horizontal, showsIndicators: false) {
                        pillRow(locale: locale)
                            .padding(.vertical, 2)
                    }
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier(AccessibilityID.boardQuickSwitchStrip)
        }
    }

    private func pillRow(locale: ResolvedLocale) -> some View {
        HStack(spacing: 8) {
            ForEach(items) { item in
                QuickSwitchProfilePillButton(item: item, locale: locale) {
                    store.send(.sidebar(.selectProfile(item.profileId)))
                }
            }
        }
    }
}

private struct QuickSwitchProfilePillButton: View {
    let item: QuickSwitchStripItem
    let locale: ResolvedLocale
    let onSelect: () -> Void
    @State private var isHovered = false

    var body: some View {
        let highlighted = item.isActive || item.isSelected
        Button(action: onSelect) {
            HStack(spacing: 8) {
                AgentBadge(name: item.rawName, size: 18)
                Text(DesktopAgent.displayName(item.displayName, locale: locale))
                    .font(.system(size: 13, weight: highlighted ? .semibold : .medium))
                    .foregroundStyle(SwiftTheme.textPrimary)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                if item.isActive {
                    Circle()
                        .fill(SwiftTheme.statusSuccess)
                        .frame(width: 6, height: 6)
                }
            }
            .padding(.horizontal, 13)
            .padding(.vertical, 8)
            .background(
                Capsule().fill(
                    highlighted
                        ? SwiftTheme.surface
                        : (isHovered ? SwiftTheme.controlHoverFill : SwiftTheme.subtleSurface)
                )
            )
            .overlay(
                Capsule().strokeBorder(
                    highlighted ? SwiftTheme.textPrimary : SwiftTheme.hairlineBorder,
                    lineWidth: highlighted ? 1.5 : 1
                )
            )
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .onHover { isHovered = $0 }
        .accessibilityIdentifier(AccessibilityID.boardQuickSwitch(item.profileId))
        .accessibilityAddTraits(highlighted ? .isSelected : [])
    }
}

struct SimpleLightingControlCard: View {
    let store: CoreStore
    var compact: Bool = false

    var body: some View {
        let locale = store.locale
        let ss = store.sessionStrip
        let lp = ss.simpleLighting

        VStack(alignment: .leading, spacing: compact ? 14 : 24) {
            VStack(alignment: .leading, spacing: 10) {
                SettingsSectionHeader(store.tr("会话灯光")) {
                    HStack(spacing: 8) {
                        if ss.attentionCount > 0 {
                            Circle().fill(Color(hex: "#FFAA00")).frame(width: 6, height: 6)
                            Text(locale == .en ? "\(ss.attentionCount) Needs Response" : "\(ss.attentionCount) 待回应")
                                .font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textPrimary)
                            Text("·").foregroundStyle(SwiftTheme.textMuted)
                        }
                        Circle()
                            .fill(ss.unreadCompletedCount > 0 ? SwiftTheme.textPrimary : SwiftTheme.textMuted.opacity(0.55))
                            .frame(width: 6, height: 6)
                        Text(locale == .en ? "Unread \(ss.unreadCompletedCount)" : "未读 \(ss.unreadCompletedCount)")
                            .font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textSecondary)
                        Text("·").foregroundStyle(SwiftTheme.textMuted)
                        Circle()
                            .fill(ss.workingCount > 0 ? SwiftTheme.statusSuccess : SwiftTheme.textMuted.opacity(0.55))
                            .frame(width: 6, height: 6)
                        Text(locale == .en ? "Running \(ss.workingCount)" : "进行中 \(ss.workingCount)")
                            .font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textSecondary)
                    }
                }

                SettingsCard {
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

                        let showSessionSaRgbSync = !compact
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
                            SettingsRow(
                                store.tr("单键状态灯同步"),
                                subtitle: store.tr("按会话状态自动映射自定义单键灯效，退出或休眠时自动恢复默认"),
                                showsDivider: false
                            ) {
                                Toggle(
                                    "",
                                    isOn: Binding(
                                        get: { store.v070Hardware.sessionSaRgbSyncEnabled },
                                        set: { store.setV070SessionSaRgbSync($0) }
                                    )
                                )
                                .labelsHidden()
                                .toggleStyle(NeutralSwitchToggleStyle())
                                .disabled(store.v070Hardware.busy)
                                .accessibilityIdentifier(AccessibilityID.lightingV070SaRgbSync)
                            }
                        }
                    }
                }
            }

            if lp.lightingEnabled {
                VStack(alignment: .leading, spacing: 10) {
                    if !compact { SettingsSectionHeader(store.tr("灯效选项")) }
                    SettingsCard {
                        SettingsRow(store.tr("完成与空闲时的颜色"), subtitle: compact ? nil : store.tr("会话完成待检视或空闲待机时的默认灯光"), showsDivider: true) {
                            SelectDropdown(
                                options: L10n.ambientLightingColors(locale),
                                selection: Binding(
                                    get: { lp.ambientColor },
                                    set: {
                                        guard let value = CoreCommand.AmbientColorPreset(rawValue: $0) else { return }
                                        store.send(.sessionStrip(.setAmbientColor(value)))
                                    }
                                )
                            )
                            .accessibilityIdentifier(AccessibilityID.lightingAmbientColor)
                        }
                        SettingsRow(store.tr("进行中时的颜色"), subtitle: compact ? nil : store.tr("后台代理持续生成或执行工具时的灯光"), showsDivider: true) {
                            SelectDropdown(
                                options: L10n.workingLightingColors(locale),
                                selection: Binding(
                                    get: { lp.workingColor },
                                    set: {
                                        guard let value = CoreCommand.AmbientColorPreset(rawValue: $0) else { return }
                                        store.send(.sessionStrip(.setWorkingColor(value)))
                                    }
                                )
                            )
                            .accessibilityIdentifier(AccessibilityID.lightingWorkingColor)
                        }
                        SettingsRow(store.tr("整体亮度"), subtitle: compact ? nil : store.tr("调节 Creator Micro 会话灯光的整体亮度"), showsDivider: true) {
                            SelectDropdown(
                                options: L10n.brightnessOptions(locale),
                                selection: Binding(
                                    get: { lp.brightness },
                                    set: {
                                        guard let value = CoreCommand.LightingBrightnessPreset(rawValue: $0) else { return }
                                        store.send(.sessionStrip(.setBrightnessPreset(value)))
                                    }
                                ),
                                minTriggerWidth: 116
                            )
                            .accessibilityIdentifier(AccessibilityID.lightingBrightness)
                        }
                        SettingsRow(store.tr("自动熄灯"), subtitle: compact ? nil : store.tr("无操作后自动熄灭灯光，按键或会话变化时自动亮起")) {
                            SelectDropdown(
                                options: L10n.autoOffOptions(locale),
                                selection: Binding(
                                    get: { lp.autoOffTimeout },
                                    set: {
                                        guard let value = CoreCommand.LightingTimeoutPreset(rawValue: $0) else { return }
                                        store.send(.sessionStrip(.setAutoOffTimeout(value)))
                                    }
                                ),
                                minTriggerWidth: 116
                            )
                            .accessibilityIdentifier(AccessibilityID.lightingTimeout)
                        }
                    }
                }

                SettingsCard {
                    if compact {
                        VStack(alignment: .leading, spacing: 10) {
                            HStack {
                                Text(store.tr("在键盘上预览")).font(.system(size: 13, weight: .medium)).foregroundStyle(SwiftTheme.textPrimary)
                                Spacer()
                                Button(store.tr("恢复自动")) { store.send(.sessionStrip(.triggerTestLighting(nil))) }
                                    .surfaceButton(.ghost)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewAuto)
                            }
                            HStack(spacing: 6) {
                                Button(store.tr("完成与空闲")) { store.send(.sessionStrip(.triggerTestLighting(.completed))) }
                                    .surfaceButton(.secondary)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewCompleted)
                                Button(store.tr("进行中")) { store.send(.sessionStrip(.triggerTestLighting(.thinking))) }
                                    .surfaceButton(.secondary)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewThinking)
                                Button(store.tr("待确认")) { store.send(.sessionStrip(.triggerTestLighting(.awaitingInput))) }
                                    .surfaceButton(.secondary)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewAwaitingInput)
                            }
                            Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)
                            HStack {
                                Text(store.tr("未读提醒")).font(.system(size: 13, weight: .medium)).foregroundStyle(SwiftTheme.textPrimary)
                                Spacer()
                                Button(store.tr("全部标为已读")) { store.send(.sessionStrip(.acknowledgeAllCompleted)) }
                                    .surfaceButton(.ghost)
                                    .accessibilityIdentifier(AccessibilityID.lightingAcknowledgeAll)
                            }
                        }
                        .padding(16)
                    } else {
                        SettingsRow(store.tr("在键盘上预览"), subtitle: store.tr("临时点亮不同会话状态灯以核对色彩层次"), showsDivider: true) {
                            HStack(spacing: 6) {
                                Button(store.tr("完成与空闲")) { store.send(.sessionStrip(.triggerTestLighting(.completed))) }
                                    .surfaceButton(.secondary)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewCompleted)
                                Button(store.tr("进行中")) { store.send(.sessionStrip(.triggerTestLighting(.thinking))) }
                                    .surfaceButton(.secondary)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewThinking)
                                Button(store.tr("待确认")) { store.send(.sessionStrip(.triggerTestLighting(.awaitingInput))) }
                                    .surfaceButton(.secondary)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewAwaitingInput)
                                Button(store.tr("恢复自动")) { store.send(.sessionStrip(.triggerTestLighting(nil))) }
                                    .surfaceButton(.ghost)
                                    .accessibilityIdentifier(AccessibilityID.lightingTestPreviewAuto)
                            }
                        }
                        SettingsRow(store.tr("未读完成灯状态"), subtitle: store.tr("清除所有已完成会话的未读蓝灯提示")) {
                            Button(store.tr("全部标为已读")) { store.send(.sessionStrip(.acknowledgeAllCompleted)) }
                                .surfaceButton(.secondary)
                                .accessibilityIdentifier(AccessibilityID.lightingAcknowledgeAll)
                        }
                    }
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.lightingCard)
    }

    private func lightingSwitchRow(
        _ title: String,
        subtitle: String?,
        showsDivider: Bool,
        value: Bool,
        control: AccessibilityID.LightingToggle,
        onChange: @escaping @Sendable @MainActor (Bool) -> Void
    ) -> some View {
        SettingsRow(title, subtitle: subtitle, showsDivider: showsDivider) {
            Toggle("", isOn: Binding(get: { value }, set: { newValue in
                MainActor.assumeIsolated { onChange(newValue) }
            }))
                .labelsHidden()
                .toggleStyle(NeutralSwitchToggleStyle())
                .accessibilityIdentifier(AccessibilityID.lightingToggle(control))
        }
    }
}

struct CreatorMicroSessionListView: View {
    let store: CoreStore
    let agentKind: AgentProfileKind
    @State private var isLightingPopoverPresented = false

    var body: some View {
        let locale = store.locale
        let canvas = store.canvas
        let sessions = store.sessionStrip
        let keys = canvas.keycapCells.filter {
            canvas.protectedLock == nil && agentKind.supportsLiveSessionSlots && $0.slotRole == "TaskKey" && (0..<6).contains($0.primarySlot)
        }
        if !keys.isEmpty {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 10) {
                    Text(store.tr("会话"))
                        .font(SwiftTheme.sectionHeader)
                        .foregroundStyle(SwiftTheme.textPrimary)
                    if sessions.attentionCount > 0 || sessions.workingCount > 0 || sessions.unreadCompletedCount > 0 {
                        let statusText: String = {
                            var parts: [String] = []
                            if sessions.attentionCount > 0 {
                                parts.append(locale == .en ? "\(sessions.attentionCount) Needs Response" : "\(sessions.attentionCount) 待回应")
                            }
                            if sessions.workingCount > 0 || sessions.unreadCompletedCount > 0 {
                                parts.append(locale == .en
                                    ? "Running \(sessions.workingCount) · Completed \(sessions.unreadCompletedCount)"
                                    : "进行中 \(sessions.workingCount) · 已完成 \(sessions.unreadCompletedCount)")
                            }
                            return parts.joined(separator: " · ")
                        }()
                        Text(statusText)
                            .font(SwiftTheme.caption)
                            .foregroundStyle(sessions.attentionCount > 0 ? SwiftTheme.textPrimary : SwiftTheme.textSecondary)
                    }
                    Spacer()
                    if sessions.unreadCompletedCount > 0 {
                        Button(store.tr("已读熄灯")) {
                            store.send(.sessionStrip(.acknowledgeAllCompleted))
                        }
                        .surfaceButton(.ghost)
                        .accessibilityIdentifier(AccessibilityID.sessionsAcknowledgeAll)
                    }
                    Button {
                        isLightingPopoverPresented.toggle()
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "lightbulb")
                                .font(.system(size: 12, weight: .medium))
                            Text(store.tr("灯光筛选"))
                        }
                    }
                    .surfaceButton(.secondary)
                    .accessibilityIdentifier(AccessibilityID.sessionsLightingFilter)
                    .popover(isPresented: $isLightingPopoverPresented, arrowEdge: .bottom) {
                        ScrollView {
                            SimpleLightingControlCard(store: store, compact: true)
                                .padding(14)
                        }
                        .frame(width: 380, height: 430)
                        .background(SwiftTheme.pageBackground)
                    }
                }
                SettingsCard {
                    VStack(spacing: 0) {
                        ForEach(Array(keys.enumerated()), id: \.element.id) { idx, key in
                            let session = sessions.sessionSlots.first { $0.slotIndex == key.primarySlot }
                            SessionTitleRow(
                                slotIndex: key.primarySlot,
                                title: session?.title.isEmpty == false ? session!.title : store.tr("尚未分配会话"),
                                sessionSlot: session,
                                isSelected: canvas.selectedSurface == key.surface,
                                locale: locale,
                                onSelect: {
                                    guard let value = CoreCommand.ControlSurfaceId(rawValue: key.surface) else { return }
                                    store.send(.canvas(.selectSurface(value)))
                                }
                            )
                            if idx + 1 < keys.count {
                                Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1).padding(.horizontal, 16)
                            }
                        }
                    }
                }
            }
        }
    }
}
