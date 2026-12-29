import AppKit
import SwiftUI
import UniformTypeIdentifiers

public struct ClassicWorkbenchView: View {
    let store: CoreStore
    @Bindable var navigation: WorkbenchNavigationModel
    let updater: SoftwareUpdateController
    let launchAtLogin: LaunchAtLoginController
    @State private var showFullActionLibrarySheet = false
    @State private var showMacroLibrarySheet = false
    @State private var showNewProfileDialog = false
    @State private var newProfileDraftName = ""
    @State private var showRenameProfileDialog = false
    @State private var renameProfileDraftName = ""
    @State private var showNewLayerDialog = false
    @State private var newLayerDraftName = ""
    @State private var showRenameLayerDialog = false
    @State private var renameLayerDraftName = ""

    @MainActor
    public init(
        store: CoreStore,
        navigation: WorkbenchNavigationModel? = nil,
        updater: SoftwareUpdateController? = nil,
        launchAtLogin: LaunchAtLoginController? = nil
    ) {
        self.store = store
        self.navigation = navigation ?? WorkbenchNavigationModel()
        self.updater = updater ?? SoftwareUpdateController()
        self.launchAtLogin = launchAtLogin ?? LaunchAtLoginController()
    }

    public var body: some View {
        let destination = navigation.destination
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                WorkbenchNavigationView(
                    selection: $navigation.destination,
                    versionLabel: updater.identity.displayVersionLabel,
                    locale: store.locale
                )
                    .frame(width: UITheme.Layout.sidebarWidth)
                Rectangle().fill(SwiftTheme.hairlineBorder).frame(width: 1)
                VStack(spacing: 0) {
                    WorkbenchHeaderBarView(store: store)
                    Rectangle().fill(SwiftTheme.hairlineBorder).frame(height: 1)
                    if store.sidebar.unifiedProfileMode && store.sessionStrip.unifiedInboxMode {
                        UnifiedInboxSlotBadgesRow(
                            slots: store.sessionStrip.sessionSlots,
                            urgentCount: store.sessionStrip.inboxUrgentCount,
                            compact: false,
                            locale: store.locale
                        ) { slotIndex in
                            guard let index = UInt(exactly: slotIndex) else { return }
                            store.send(.sessionStrip(.activateSlot(index)))
                        }
                        .padding(.horizontal, 16)
                        .padding(.vertical, 6)
                        .background(SwiftTheme.subtleSurface)
                        Rectangle().fill(SwiftTheme.hairlineBorder).frame(height: 1)
                    }
                    if destination == .keyboard {
                        CreatorMicroStageView(
                            store: store,
                            onOpenFullActionLibrary: { showFullActionLibrarySheet = true },
                            onOpenMacroLibrary: { showMacroLibrarySheet = true },
                            onPromptNewLayer: { newLayerDraftName = ""; showNewLayerDialog = true },
                            onPromptRenameLayer: {
                                renameLayerDraftName = store.sidebar.inspectorLayerName
                                showRenameLayerDialog = true
                            },
                            onOpenAdvancedHardwareSettings: {
                                navigation.openAdvancedHardwareSettings()
                            }
                        )
                    } else if destination == .profiles {
                        ScrollView {
                            VStack(alignment: .leading, spacing: 24) {
                                Text(store.tr("应用方案")).font(SwiftTheme.title).foregroundStyle(SwiftTheme.textPrimary)
                                WorkbenchSidebarView(
                                    store: store,
                                    onBrowseProfile: { navigation.destination = .keyboard },
                                    onPromptNewProfile: { newProfileDraftName = ""; showNewProfileDialog = true },
                                    onPromptRenameProfile: {
                                        renameProfileDraftName = store.sidebar.selectedRawName
                                        showRenameProfileDialog = true
                                    }
                                )
                            }
                            .padding(UITheme.Layout.pagePadding)
                            .frame(maxWidth: UITheme.Layout.contentMaxWidth, alignment: .leading)
                            .frame(maxWidth: .infinity, alignment: .top)
                        }
                    } else {
                        WorkbenchSettingsPage(
                            store: store,
                            navigation: navigation,
                            updater: updater,
                            launchAtLogin: launchAtLogin,
                            destination: destination,
                            onSelectDestination: { navigation.destination = $0 }
                        )
                    }
                }
            }
            Rectangle().fill(SwiftTheme.hairlineBorder).frame(height: 1)
            WorkbenchFooterBarView(store: store)
        }
        .background(SwiftTheme.pageBackground)
        .font(SwiftTheme.body)
        .tint(SwiftTheme.accent)
        .sheet(isPresented: $showFullActionLibrarySheet) {
            ClassicActionLibrarySheet(store: store)
        }
        .sheet(isPresented: $showMacroLibrarySheet) {
            ClassicMacroAndMultiLibrarySheet(store: store)
        }
        .alert(store.tr("新建软件方案"), isPresented: $showNewProfileDialog) {
            TextField(store.tr("方案名称"), text: $newProfileDraftName)
            Button(store.tr("取消"), role: .cancel) {}
            Button(store.tr("创建")) {
                let name = newProfileDraftName.trimmingCharacters(in: .whitespacesAndNewlines)
                store.send(.sidebar(.profile(.create(name: name.isEmpty ? "新建方案" : name))))
            }
        }
        .alert(store.tr("重命名当前方案"), isPresented: $showRenameProfileDialog) {
            TextField(store.tr("新方案名称"), text: $renameProfileDraftName)
            Button(store.tr("取消"), role: .cancel) {}
            Button(store.tr("保存")) {
                let name = renameProfileDraftName.trimmingCharacters(in: .whitespacesAndNewlines)
                if let pid = store.sidebar.selectedProfileId, !name.isEmpty {
                    store.send(.sidebar(.profile(.rename(profileId: pid, name: name))))
                }
            }
        }
        .alert(store.tr("新建按键层"), isPresented: $showNewLayerDialog) {
            TextField(store.tr("层名称"), text: $newLayerDraftName)
            Button(store.tr("取消"), role: .cancel) {}
            Button(store.tr("创建")) {
                let name = newLayerDraftName.trimmingCharacters(in: .whitespacesAndNewlines)
                store.send(.inspector(.createCustomLayer(name: name.isEmpty ? "自定义层" : name)))
            }
        }
        .alert(store.tr("重命名当前按键层"), isPresented: $showRenameLayerDialog) {
            TextField(store.tr("新层名称"), text: $renameLayerDraftName)
            Button(store.tr("取消"), role: .cancel) {}
            Button(store.tr("保存")) {
                let name = renameLayerDraftName.trimmingCharacters(in: .whitespacesAndNewlines)
                if !name.isEmpty {
                    store.send(.inspector(.renameSelectedLayer(name: name)))
                }
            }
        }
    }
}

struct WorkbenchHeaderBarView: View {
    let store: CoreStore

    var body: some View {
        let h = store.header
        let ss = store.sessionStrip
        let isReady = (h.readyKind == "Ready")
        let intentBoundSlug = ss.intentBoundAgent?.trimmingCharacters(in: .whitespacesAndNewlines)

        HStack(spacing: 10) {
            HStack(spacing: 7) {
                Circle()
                    .fill(isReady ? SwiftTheme.statusSuccess : SwiftTheme.textMuted)
                    .frame(width: 7, height: 7)
                Text(h.readyText)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(isReady ? SwiftTheme.textPrimary : SwiftTheme.textSecondary)
                    .lineLimit(1)
            }
            .padding(.horizontal, 11)
            .padding(.vertical, 6)
            .background(Capsule().fill(SwiftTheme.subtleSurface))
            .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))

            if store.sidebar.unifiedProfileMode,
               ss.unifiedInboxMode,
               let boundSlug = intentBoundSlug,
               !boundSlug.isEmpty
            {
                IntentBoundAgentPill(agentSlug: boundSlug, locale: store.locale, compact: false)
            }

            if h.showConnectButton {
                Button(store.tr("连接键盘")) {
                    store.send(.header(.connectKeyboard))
                }
                .surfaceButton(.primary)
                .fixedSize()
                .accessibilityIdentifier(AccessibilityID.headerConnect)
            }

            if let powerStatus = h.powerStatus {
                HardwarePowerStatusCapsule(badge: powerStatus)
            }
            if h.candidateDevices.count > 1 {
                CandidateDevicePickerPill(candidates: h.candidateDevices, locale: store.locale) {
                    store.selectHeaderCandidateDevice($0)
                }
            }

            Spacer(minLength: 8)

            Toggle(
                store.tr("按键映射"),
                isOn: Binding(
                    get: { h.hostExecutionEnabled },
                    set: { store.send(.header(.setExecutionEnabled($0))) }
                )
            )
            .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: false))
            .fixedSize()
            .accessibilityIdentifier(AccessibilityID.headerExecutionToggle)

            HStack(spacing: 6) {
                Button {
                    store.send(.header(.undo))
                } label: {
                    Image(systemName: "arrow.uturn.backward")
                }
                .surfaceButton(.icon)
                .disabled(!h.canUndo)
                .keyboardShortcut("z", modifiers: [.command])
                .help(store.tr("撤销上一步修改 (⌘Z)"))
                .accessibilityLabel(store.tr("撤销"))
                .accessibilityIdentifier(AccessibilityID.headerUndo)

                Button {
                    store.send(.header(.redo))
                } label: {
                    Image(systemName: "arrow.uturn.forward")
                }
                .surfaceButton(.icon)
                .disabled(!h.canRedo)
                .keyboardShortcut("z", modifiers: [.command, .shift])
                .help(store.tr("重做上一步修改 (⇧⌘Z)"))
                .accessibilityLabel(store.tr("重做"))
                .accessibilityIdentifier(AccessibilityID.headerRedo)

                Button {
                    store.send(.overlay(.toggleCheatSheet))
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "square.grid.2x2")
                            .font(.system(size: 12, weight: .medium))
                        Text(h.cheatSheetVisible ? store.tr("隐藏速查") : store.tr("按键速查"))
                    }
                }
                .surfaceButton(.secondary)
                .fixedSize()
                .accessibilityIdentifier(AccessibilityID.headerCheatsheet)
                .accessibilityValue(h.cheatSheetVisible ? "on" : "off")
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(SwiftTheme.surface)
    }
}

private struct WorkbenchSidebarView: View {
    let store: CoreStore
    var onBrowseProfile: () -> Void
    var onPromptNewProfile: () -> Void
    var onPromptRenameProfile: () -> Void

    var body: some View {
        let s = store.sidebar
        let locale = store.locale
        VStack(alignment: .leading, spacing: 24) {
            VStack(alignment: .leading, spacing: 10) {
                SettingsSectionHeader(store.tr("软件方案")) {
                    HStack(spacing: 8) {
                        Menu {
                            Button(store.tr("新建配置…")) { onPromptNewProfile() }
                            if let pid = s.selectedProfileId {
                                Button(store.tr("重命名配置…")) { onPromptRenameProfile() }
                                Button(store.tr("复制配置")) {
                                    store.send(.sidebar(.profile(.duplicate(profileId: pid, name: ""))))
                                }
                                Divider()
                                Button(store.tr("上移配置")) {
                                    store.send(.sidebar(.profile(.moveUp(profileId: pid))))
                                }
                                .disabled(!s.canMoveUp)
                                Button(store.tr("下移配置")) {
                                    store.send(.sidebar(.profile(.moveDown(profileId: pid))))
                                }
                                .disabled(!s.canMoveDown)
                                Divider()
                                Button(store.tr("删除配置…"), role: .destructive) {
                                    store.send(.sidebar(.profile(.delete(profileId: pid))))
                                }
                                .disabled(!s.canDelete)
                            }
                            Divider()
                            Button(store.tr("补齐内置软件方案")) {
                                store.send(.sidebar(.profile(.installCodingAgentPresets)))
                            }
                        } label: {
                            CapsuleMenuLabel(store.tr("方案管理"))
                        }
                        .menuStyle(.borderlessButton)
                        .menuIndicator(.hidden)
                        .focusEffectDisabled()
                        .fixedSize()
                        .accessibilityIdentifier(AccessibilityID.profilesManageMenu)

                        Menu {
                            Button(store.tr("导入预设文件…")) {
                                let panel = NSOpenPanel()
                                panel.canChooseFiles = true
                                panel.canChooseDirectories = false
                                if panel.runModal() == .OK,
                                   let url = panel.url,
                                   let data = try? Data(contentsOf: url)
                                {
                                    store.stagePresetImport(data: data)
                                }
                            }
                            Divider()
                            Button(store.tr("导出整个本地文档…")) {
                                exportPreset(profileId: nil, layerId: nil, defaultName: "micro-input-document.json")
                            }
                            if let pid = s.selectedProfileId {
                                Button(store.tr("导出当前配置…")) {
                                    exportPreset(profileId: pid, layerId: nil, defaultName: "micro-input-profile.json")
                                }
                                if let lid = s.selectedLayerId {
                                    Button(store.tr("导出当前层…")) {
                                        exportPreset(profileId: pid, layerId: lid, defaultName: "micro-input-layer.json")
                                    }
                                }
                            }
                        } label: {
                            CapsuleMenuLabel(store.tr("导入与备份"))
                        }
                        .menuStyle(.borderlessButton)
                        .menuIndicator(.hidden)
                        .focusEffectDisabled()
                        .fixedSize()
                        .accessibilityIdentifier(AccessibilityID.profilesImportExportMenu)
                    }
                }

                SettingsCard {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(s.sidebarRows) { row in
                            SidebarProfileRowButton(
                                store: store,
                                row: row,
                                locale: locale,
                                unifiedProfileMode: s.unifiedProfileMode,
                                isQuickSwitchMember: s.quickSwitchProfileIds.contains(row.profileId),
                                onBrowse: onBrowseProfile
                            )
                            .equatable()
                        }
                    }
                    .padding(8)
                }
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier(AccessibilityID.profilesList)
            }

            if s.unifiedProfileMode {
                QuickSwitchSideButtonSettingsCard(store: store, sidebar: s)

                VStack(alignment: .leading, spacing: 10) {
                    SettingsSectionHeader(store.tr("方案选项"))
                    SettingsCard {
                        SettingsRow(
                            store.tr("跨 Agent 统一收件箱"),
                            subtitle: store.tr("将 Antigravity、Codex、Rex 与 Cursor 会话按紧急度合并至顶排 6 键，并按意图锁定下排快捷键"),
                            showsDivider: true
                        ) {
                            Toggle(
                                "",
                                isOn: Binding(
                                    get: { store.sessionStrip.unifiedInboxMode },
                                    set: { store.send(.sessionStrip(.setUnifiedInboxMode($0))) }
                                )
                            )
                            .labelsHidden()
                            .toggleStyle(NeutralSwitchToggleStyle(allowsKeyboardFocus: false))
                            .accessibilityIdentifier(AccessibilityID.sessionsUnifiedInboxToggle)
                        }
                        SettingsRow(
                            store.tr("显示其他自定义方案"),
                            subtitle: store.tr("在上方列表中一并显示原厂备份与自建方案"),
                            showsDivider: false
                        ) {
                            Toggle(
                                "",
                                isOn: Binding(
                                    get: { s.showOtherProfiles },
                                    set: { store.send(.sidebar(.setShowOtherProfiles($0))) }
                                )
                            )
                            .labelsHidden()
                            .toggleStyle(NeutralSwitchToggleStyle())
                            .accessibilityIdentifier(AccessibilityID.profilesShowOtherToggle)
                        }
                    }
                }
            } else {
                if !s.boardLayers.layers.isEmpty {
                    BoardLayersPanel(store: store, board: s.boardLayers)
                }

                let showHardwareLayerSync = store.v070Hardware.supported || store.v070Hardware.autoLayerSyncEnabled
                VStack(alignment: .leading, spacing: 10) {
                    SettingsSectionHeader(store.tr("方案与档位选项"))
                    SettingsCard {
                        SettingsRow(
                            store.tr("显示其他自定义方案"),
                            subtitle: store.tr("在上方列表中一并显示原厂备份与自建方案"),
                            showsDivider: showHardwareLayerSync
                        ) {
                            Toggle(
                                "",
                                isOn: Binding(
                                    get: { s.showOtherProfiles },
                                    set: { store.send(.sidebar(.setShowOtherProfiles($0))) }
                                )
                            )
                            .labelsHidden()
                            .toggleStyle(NeutralSwitchToggleStyle())
                            .accessibilityIdentifier(AccessibilityID.profilesShowOtherToggle)
                        }
                        if showHardwareLayerSync {
                            SettingsRow(
                                store.tr("同步切换小键盘档位"),
                                subtitle: store.tr("在电脑切换或激活方案时，同步切换已连接小键盘的档位"),
                                showsDivider: false
                            ) {
                                Toggle(
                                    "",
                                    isOn: Binding(
                                        get: { store.v070Hardware.autoLayerSyncEnabled },
                                        set: { store.setV070AutoLayerSync($0) }
                                    )
                                )
                                .labelsHidden()
                                .toggleStyle(NeutralSwitchToggleStyle())
                                .disabled(store.v070Hardware.busy)
                                .accessibilityIdentifier(AccessibilityID.profilesV070AutoLayerSync)
                            }
                        }
                    }
                }
            }
        }
    }

    private func exportPreset(profileId: String?, layerId: String?, defaultName: String) {
        store.send(.sidebar(.backup(.exportPreset(profileId: profileId, layerId: layerId))))
        guard let text = store.sidebar.lastExportedPreset else { return }
        let env = ProcessInfo.processInfo.environment
        guard env["XCTestConfigurationFilePath"] == nil, env["MI_SYNTHETIC_SCENARIO"] == nil else {
            return
        }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.json]
        panel.nameFieldStringValue = defaultName
        if panel.runModal() == .OK, let url = panel.url {
            try? text.write(to: url, atomically: true, encoding: .utf8)
        }
    }
}

private struct WorkbenchFooterBarView: View {
    let store: CoreStore

    var body: some View {
        let f = store.footer
        HStack {
            Text(f.statusMessage)
                .font(SwiftTheme.caption)
                .foregroundStyle(SwiftTheme.textSecondary)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
            Spacer()
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .background(SwiftTheme.surface)
    }
}

private struct QuickSwitchSideButtonSettingsCard: View {
    let store: CoreStore
    let sidebar: SidebarSliceModel

    private var behaviorOptions: [SelectOption<String>] {
        [
            .init(
                value: "cycle_quick_profiles",
                title: store.tr("按侧键轮切常用方案"),
                subtitle: store.tr("按下物理侧键，在下方已勾选的常用方案间循环切换")
            ),
            .init(
                value: "ignore",
                title: store.tr("忽略物理侧键"),
                subtitle: store.tr("按下物理侧键时保持当前方案不变")
            ),
        ]
    }

    var body: some View {
        let locale = store.locale
        let editableRows = sidebar.sidebarRows.filter { !$0.isProtectedOai }
        let rowsById = Dictionary(editableRows.map { ($0.profileId, $0) }, uniquingKeysWith: { first, _ in first })
        let orderedNames = sidebar.quickSwitchProfileIds.compactMap { id -> String? in
            rowsById[id].map { DesktopAgent.displayName($0.displayName, locale: locale) }
        }
        let cycleSubtitle: String = {
            if orderedNames.isEmpty {
                return store.tr("勾选后将显示在主页快速切换栏中，并参与物理侧键轮切")
            }
            let joined = orderedNames.joined(separator: " → ")
            return locale == .en ? "Cycle order: \(joined)" : "当前轮切顺序：\(joined)"
        }()

        VStack(alignment: .leading, spacing: 10) {
            SettingsSectionHeader(store.tr("常用方案与侧键切换"))
            SettingsCard {
                SettingsRow(
                    store.tr("物理侧键行为"),
                    subtitle: sidebar.sideButtonBehavior == "ignore"
                        ? store.tr("按下物理侧键时保持当前方案不变")
                        : store.tr("按下物理侧键时，在下方常用方案之间依次轮切"),
                    showsDivider: !editableRows.isEmpty
                ) {
                    SelectDropdown(
                        options: behaviorOptions,
                        selection: Binding(
                            get: { sidebar.sideButtonBehavior == "ignore" ? "ignore" : "cycle_quick_profiles" },
                            set: { store.setSideButtonBehavior($0) }
                        ),
                        minTriggerWidth: 168
                    )
                    .accessibilityIdentifier(AccessibilityID.profilesSideButtonBehavior)
                }

                if !editableRows.isEmpty {
                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(store.tr("参与侧键轮切的常用方案"))
                                .font(.system(size: 14, weight: .medium))
                                .foregroundStyle(SwiftTheme.textPrimary)
                            Text(cycleSubtitle)
                                .font(.system(size: 13, weight: .regular))
                                .foregroundStyle(SwiftTheme.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }

                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 205), spacing: 8)], spacing: 8) {
                            ForEach(editableRows) { row in
                                let isMember = sidebar.quickSwitchProfileIds.contains(row.profileId)
                                Button {
                                    store.toggleQuickSwitchProfile(row.profileId)
                                } label: {
                                    HStack(spacing: 7) {
                                        AgentBadge(name: row.rawName, size: 16)
                                        Text(DesktopAgent.displayName(row.displayName, locale: locale))
                                            .font(.system(size: 13, weight: isMember ? .semibold : .regular))
                                            .foregroundStyle(SwiftTheme.textPrimary)
                                            .lineLimit(1)
                                        Spacer(minLength: 4)
                                        Image(systemName: isMember ? "checkmark.circle.fill" : "circle")
                                            .font(.system(size: 13, weight: .medium))
                                            .foregroundStyle(isMember ? SwiftTheme.textPrimary : SwiftTheme.textMuted)
                                    }
                                    .padding(.horizontal, 11)
                                    .padding(.vertical, 8)
                                    .background(
                                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                                            .fill(isMember ? SwiftTheme.subtleSurface : SwiftTheme.surface)
                                    )
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                                            .stroke(isMember ? SwiftTheme.textPrimary : SwiftTheme.hairlineBorder, lineWidth: isMember ? 1.5 : 1)
                                    )
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .focusEffectDisabled()
                                .accessibilityIdentifier(AccessibilityID.profilesQuickSwitchMember(row.profileId))
                                .accessibilityAddTraits(isMember ? .isSelected : [])
                            }
                        }
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 14)
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.profilesSideButtonCard)
    }
}

private struct SidebarProfileRowButton: View, Equatable {
    let store: CoreStore
    let row: SidebarRowModel
    let locale: ResolvedLocale
    let unifiedProfileMode: Bool
    let isQuickSwitchMember: Bool
    var onBrowse: () -> Void

    nonisolated static func == (lhs: SidebarProfileRowButton, rhs: SidebarProfileRowButton) -> Bool {
        lhs.row == rhs.row
            && lhs.locale == rhs.locale
            && lhs.unifiedProfileMode == rhs.unifiedProfileMode
            && lhs.isQuickSwitchMember == rhs.isQuickSwitchMember
    }

    var body: some View {
        HStack(spacing: 6) {
            Button {
                if unifiedProfileMode {
                    store.send(.sidebar(.selectProfile(row.profileId)))
                } else {
                    store.send(.sidebar(.browseProfile(row.profileId)))
                }
                onBrowse()
            } label: {
                HStack(spacing: 10) {
                    AgentBadge(name: row.rawName, size: 22)
                    Text(DesktopAgent.displayName(row.displayName, locale: locale))
                        .font(row.isSelected ? SwiftTheme.bodySemibold : SwiftTheme.body)
                        .foregroundStyle(SwiftTheme.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 4)
                    if row.isActiveHost {
                        HStack(spacing: 5) {
                            Circle()
                                .fill(SwiftTheme.statusSuccess)
                                .frame(width: 6, height: 6)
                            Text(L10n.tr("使用中", locale))
                                .font(SwiftTheme.micro)
                                .foregroundStyle(SwiftTheme.textPrimary)
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(SwiftTheme.subtleSurface))
                        .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 9)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .focusEffectDisabled()
            .accessibilityIdentifier(AccessibilityID.profilesRow(row.profileId))
            .accessibilityAddTraits(row.isSelected ? .isSelected : [])
            .accessibilityValue(row.isActiveHost ? "active" : (row.isSelected ? "selected" : "idle"))

            if unifiedProfileMode && !row.isProtectedOai {
                Button {
                    store.toggleQuickSwitchProfile(row.profileId)
                } label: {
                    Image(systemName: isQuickSwitchMember ? "star.fill" : "star")
                        .font(.system(size: 12.5, weight: .medium))
                        .foregroundStyle(isQuickSwitchMember ? SwiftTheme.textPrimary : SwiftTheme.textMuted)
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .padding(.trailing, 6)
                .help(L10n.tr(isQuickSwitchMember ? "移出常用轮切方案" : "加入常用轮切方案", locale))
                .accessibilityLabel(L10n.tr(isQuickSwitchMember ? "移出常用轮切方案" : "加入常用轮切方案", locale))
                .accessibilityIdentifier(AccessibilityID.profilesQuickSwitchStar(row.profileId))
                .accessibilityValue(isQuickSwitchMember ? "on" : "off")
            }
        }
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(row.isSelected ? SwiftTheme.subtleSurface : Color.clear)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .stroke(row.isSelected ? SwiftTheme.strongBorder : Color.clear, lineWidth: 1)
        )
    }
}

private extension SidebarSliceModel {
    func boardLabel(_ profileId: String?, fallback: String) -> String {
        guard let profileId, let row = sidebarRows.first(where: { $0.profileId == profileId }) else {
            return fallback
        }
        // Keep native and local profiles distinguishable when both appear in the picker.
        if boardLayers.profileChoices.contains(where: { $0.profileId != profileId && $0.displayName == row.displayName }) {
            return fallback
        }
        return row.displayName
    }
}

struct BoardLayersPanel: View {
    let store: CoreStore
    let board: BoardLayersModel
    private static let unassignedValue = "__unassigned__"

    private func assign(_ layer: Int, _ profileId: String?) {
        guard let index = CoreCommand.BoardLayer(rawValue: layer) else { return }
        store.send(.sidebar(.setBoardLayerProfile(layer: index, profileId: profileId)))
    }

    private var profileOptions: [SelectOption<String>] {
        return [.init(value: Self.unassignedValue, title: store.tr("未分配"))]
            + board.profileChoices.map {
                .init(value: $0.profileId, title: store.sidebar.boardLabel($0.profileId, fallback: $0.displayName))
            }
    }

    var body: some View {
        let locale = store.locale
        let options = profileOptions
        VStack(alignment: .leading, spacing: 10) {
            SettingsSectionHeader(store.tr("小键盘档位")) {
                Button(store.tr("默认")) {
                    store.send(.sidebar(.resetBoardLayerPlan))
                }
                .surfaceButton(.ghost)
                .help(store.tr("档位 1 未接管时保留原厂按键，接管后按当前方案执行；档位 2 / 3 / 4 默认为 Antigravity / DeepSeek Harness / Cursor，档位 5 / 6 留空"))
                .accessibilityIdentifier(AccessibilityID.deviceBoardReset)
            }

            SettingsCard {
                ForEach(Array(board.layers.enumerated()), id: \.element.id) { idx, row in
                    VStack(alignment: .leading, spacing: 0) {
                        HStack(spacing: 12) {
                            Button {
                                guard let index = CoreCommand.BoardLayer(rawValue: row.layer) else { return }
                                store.send(.sidebar(.previewBoardLayer(index)))
                            } label: {
                                VStack(alignment: .leading, spacing: 3) {
                                    HStack(spacing: 6) {
                                        Text(L10n.layerNumber(row.layer, locale))
                                            .font(.system(size: 14, weight: row.isPreviewSelected ? .semibold : .medium))
                                            .foregroundStyle(SwiftTheme.textPrimary)
                                        HStack(spacing: 4) {
                                            ForEach(Array(row.leds.enumerated()), id: \.offset) { led in
                                                Circle()
                                                    .fill(led.element ? SwiftTheme.textPrimary : SwiftTheme.strongBorder)
                                                    .frame(width: 4.5, height: 4.5)
                                            }
                                        }
                                    }
                                    if let issue = row.assignmentIssue {
                                        Text(issue)
                                            .font(.system(size: 12.5))
                                            .foregroundStyle(SwiftTheme.textSecondary)
                                            .fixedSize(horizontal: false, vertical: true)
                                    } else if row.owner == "MicroInput" {
                                        Text(store.tr("切到此档位时由 Micro Input 接管"))
                                            .font(.system(size: 12.5))
                                            .foregroundStyle(SwiftTheme.textSecondary)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .focusEffectDisabled()
                            .accessibilityIdentifier(AccessibilityID.deviceBoardPreview(row.layer))

                            SelectDropdown(
                                options: options,
                                selection: row.profileId ?? Self.unassignedValue,
                                overrideLabel: store.sidebar.boardLabel(row.profileId, fallback: row.displayName),
                                minTriggerWidth: 148
                            ) { chosen in
                                assign(row.layer, chosen == Self.unassignedValue ? nil : chosen)
                            }
                            .accessibilityIdentifier(AccessibilityID.deviceBoardAssignment(row.layer))
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 12)
                        .background(row.isPreviewSelected ? SwiftTheme.subtleSurface.opacity(0.65) : Color.clear)

                        Rectangle()
                            .fill(SwiftTheme.rowDivider)
                            .frame(height: 1)
                            .padding(.horizontal, 20)
                    }
                }

                SettingsRow(store.tr("USB 默认方案"), subtitle: board.observedStatus, showsDivider: true) {
                    HStack(spacing: 8) {
                        Button(store.tr("预览")) {
                            store.send(.sidebar(.previewUsbStartup))
                        }
                        .surfaceButton(.ghost)
                        .accessibilityIdentifier(AccessibilityID.deviceBoardUsbPreview)

                        SelectDropdown(
                            options: options,
                            selection: board.usbStartupProfileId ?? Self.unassignedValue,
                            overrideLabel: store.sidebar.boardLabel(board.usbStartupProfileId, fallback: board.usbStartupDisplayName),
                            minTriggerWidth: 148
                        ) { chosen in
                            let payload = chosen == Self.unassignedValue ? nil : chosen
                            store.send(.sidebar(.setUsbStartupProfile(payload)))
                        }
                        .accessibilityIdentifier(AccessibilityID.deviceBoardUsbStartup)
                    }
                }

                SettingsRow(
                    store.tr("写入小键盘"),
                    subtitle: board.applyBlockReason.isEmpty ? store.tr("需保持 Karabiner 运行，托管档位才会生效。") : board.applyBlockReason
                ) {
                    HStack(spacing: 8) {
                        if board.restoreAvailable {
                            Button(store.tr("恢复原键盘配置")) {
                                store.send(.sidebar(.restoreBoardLayers))
                            }
                            .surfaceButton(.ghost)
                            .accessibilityIdentifier(AccessibilityID.deviceBoardRestore)
                        }
                        Button(store.tr("应用到键盘")) {
                            store.send(.sidebar(.provisionBoardLayers))
                        }
                        .surfaceButton(.primary)
                        .disabled(!board.canApply)
                        .accessibilityIdentifier(AccessibilityID.deviceBoardApply)
                    }
                }
            }
        }
    }
}

public enum WorkbenchDestination: String, CaseIterable, Identifiable {
    case keyboard = "Creator Micro"
    case lighting = "灯光"
    case device = "设备与连接"
    case profiles = "应用方案"
    case radial = "轮盘菜单"
    case general = "通用"

    public var id: String { rawValue }
    public var symbol: String {
        switch self {
        case .keyboard: return "keyboard"
        case .lighting: return "lightbulb"
        case .device: return "cable.connector"
        case .profiles: return "square.stack"
        case .radial: return "arrow.up.left.and.arrow.down.right"
        case .general: return "gearshape"
        }
    }
}

private struct WorkbenchNavigationView: View {
    @Binding var selection: WorkbenchDestination
    let versionLabel: String
    let locale: ResolvedLocale

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            Text("Micro Input")
                .font(SwiftTheme.bodySemibold)
                .foregroundStyle(SwiftTheme.textPrimary)
                .padding(.horizontal, 12)
            navigationGroup(L10n.tr("小键盘", locale), [.keyboard, .lighting, .device])
            navigationGroup(L10n.tr("自定义", locale), [.profiles, .radial])
            navigationGroup("Micro Input", [.general])
            Spacer(minLength: 0)
            Button { selection = .general } label: {
                HStack(spacing: 6) {
                    Text(L10n.tr("版本", locale)).font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textMuted)
                    Spacer(minLength: 4)
                    Text(versionLabel).font(SwiftTheme.monoBadge).foregroundStyle(SwiftTheme.textSecondary)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(selection == .general ? SwiftTheme.surface : Color.clear))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .focusEffectDisabled()
            .accessibilityIdentifier(AccessibilityID.navVersionBadge)
            .accessibilityValue(versionLabel)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 24)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(SwiftTheme.subtleSurface)
    }

    private func navigationGroup(_ title: String, _ destinations: [WorkbenchDestination]) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(SwiftTheme.textSecondary)
                .padding(.horizontal, 12)
                .padding(.bottom, 4)
            ForEach(destinations) { item in
                let isSelected = (selection == item)
                Button {
                    selection = item
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: item.symbol)
                            .font(.system(size: 13.5, weight: isSelected ? .medium : .regular))
                            .foregroundStyle(isSelected ? SwiftTheme.textPrimary : SwiftTheme.textSecondary)
                            .frame(width: 18)
                        Text(L10n.destinationTitle(item.rawValue, locale))
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                    }
                    .font(isSelected ? SwiftTheme.bodyMedium : SwiftTheme.body)
                    .foregroundStyle(SwiftTheme.textPrimary)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .fill(isSelected ? SwiftTheme.surface : Color.clear)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .stroke(isSelected ? SwiftTheme.hairlineBorder : Color.clear, lineWidth: 1)
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .accessibilityIdentifier(AccessibilityID.navItem(symbol: item.symbol))
                .accessibilityAddTraits(isSelected ? .isSelected : [])
            }
        }
    }
}

private struct WorkbenchSettingsPage: View {
    let store: CoreStore
    @Bindable var navigation: WorkbenchNavigationModel
    let updater: SoftwareUpdateController
    let launchAtLogin: LaunchAtLoginController
    let destination: WorkbenchDestination
    var onSelectDestination: (WorkbenchDestination) -> Void = { _ in }
    @State private var showAdvancedHardwareLayers: Bool

    init(
        store: CoreStore,
        navigation: WorkbenchNavigationModel,
        updater: SoftwareUpdateController,
        launchAtLogin: LaunchAtLoginController,
        destination: WorkbenchDestination,
        onSelectDestination: @escaping (WorkbenchDestination) -> Void = { _ in }
    ) {
        self.store = store
        self.navigation = navigation
        self.updater = updater
        self.launchAtLogin = launchAtLogin
        self.destination = destination
        self.onSelectDestination = onSelectDestination
        _showAdvancedHardwareLayers = State(
            initialValue: navigation.expandAdvancedHardwareLayersOnDevice || !store.sidebar.unifiedProfileMode
        )
    }

    var body: some View {
        let locale = store.locale
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                Text(L10n.destinationTitle(destination.rawValue, locale))
                    .font(SwiftTheme.title)
                    .foregroundStyle(SwiftTheme.textPrimary)

                switch destination {
                case .lighting:
                    SimpleLightingControlCard(store: store)
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsSectionHeader(store.tr("按键层灯光"))
                        SettingsCard {
                            SettingsRow(
                                store.tr("按键层双区 RGB 灯效"),
                                subtitle: store.canvas.canAddLighting
                                    ? store.tr("独立配置所选按键层的键帽背光与底盘光效参数。")
                                    : (store.sidebar.selectedProfileId == nil
                                        ? store.tr("先选择已分配的层或应用方案。")
                                        : store.tr("当前层由原生应用控制灯光，请在键盘页面选择可编辑的层。"))
                            ) {
                                Button(store.tr("编辑层灯光")) {
                                    store.send(.editor(.openLightingEditor))
                                }
                                .surfaceButton(.secondary)
                                .disabled(!store.canvas.canAddLighting)
                                .accessibilityIdentifier(AccessibilityID.lightingEditLayer)
                            }
                        }
                    }

                case .device:
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsSectionHeader(store.tr("连接"))
                        SettingsCard {
                            SettingsRow(
                                store.tr("当前设备状态"),
                                subtitle: store.header.deviceSummary,
                                showsDivider: !store.sidebar.unifiedProfileMode
                            ) {
                                Button(store.tr("查找键盘")) {
                                    store.send(.header(.connectKeyboard))
                                }
                                .surfaceButton(.primary)
                                .accessibilityIdentifier(AccessibilityID.deviceConnect)
                            }
                            if !store.sidebar.unifiedProfileMode {
                                SettingsRow(store.tr("当前档位状态"), subtitle: store.sidebar.boardLayers.observedStatus)
                            }
                        }
                    }
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsSectionHeader(store.tr("硬件键帽布局"))
                        SettingsCard {
                            SettingsRow(store.tr("底行按键形态"), subtitle: store.tr("匹配物理拆分为两颗 1u 按键或合并为单颗 2u 宽键")) {
                                SelectDropdown(
                                    options: [
                                        .init(value: "split", title: store.tr("双 1u 分体")),
                                        .init(value: "merged", title: store.tr("单 2u 合并")),
                                    ],
                                    selection: Binding(
                                        get: { store.canvas.bottomRowLayout },
                                        set: {
                                            guard let value = CoreCommand.BottomRowLayout(rawValue: $0) else { return }
                                            store.send(.canvas(.setBottomRowLayout(value)))
                                        }
                                    ),
                                    minTriggerWidth: 128
                                )
                                .accessibilityIdentifier(AccessibilityID.deviceBottomRowLayout)
                            }
                        }
                    }
                    V070HardwareSettingsSection(
                        model: store.v070Hardware,
                        locale: locale,
                        showJoystickFirmwareModeRow: !store.sidebar.unifiedProfileMode
                    ) {
                        store.send(.v070Hardware($0))
                    }
                    FirmwareUpdateSettingsSection(
                        model: store.firmware,
                        locale: locale,
                        onConnectKeyboard: { store.send(.header(.connectKeyboard)) }
                    ) { store.send(.firmware($0)) }
                    SettingsCard {
                        NeutralDisclosureSection(
                            store.tr("硬件与脱机层（高级）"),
                            isExpanded: $showAdvancedHardwareLayers,
                            disclosure: .deviceAdvancedLayers
                        ) {
                            VStack(alignment: .leading, spacing: 0) {
                                Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1).padding(.top, 10)

                                HStack(alignment: .center, spacing: 16) {
                                    VStack(alignment: .leading, spacing: 3) {
                                        Text(store.tr("使用传统六层板载档位模式"))
                                            .font(.system(size: 14, weight: .medium))
                                            .foregroundStyle(SwiftTheme.textPrimary)
                                            .fixedSize(horizontal: false, vertical: true)
                                        Text(store.tr("关闭时自动按当前方案同步硬件（推荐）；开启后恢复传统 1–6 档位物理路由与锁定控制。"))
                                            .font(.system(size: 13, weight: .regular))
                                            .foregroundStyle(SwiftTheme.textSecondary)
                                            .fixedSize(horizontal: false, vertical: true)
                                    }
                                    Spacer(minLength: 16)
                                    Toggle(
                                        "",
                                        isOn: Binding(
                                            get: { !store.sidebar.unifiedProfileMode },
                                            set: { store.setUnifiedProfileMode(!$0) }
                                        )
                                    )
                                    .labelsHidden()
                                    .toggleStyle(NeutralSwitchToggleStyle())
                                    .accessibilityIdentifier(AccessibilityID.deviceLegacyBoardLayersToggle)
                                }
                                .padding(.vertical, 12)

                                Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)

                                VStack(alignment: .leading, spacing: 3) {
                                    Text(store.tr("当前硬件层状态"))
                                        .font(.system(size: 14, weight: .medium))
                                        .foregroundStyle(SwiftTheme.textPrimary)
                                    Text(store.sidebar.boardLayers.observedStatus)
                                        .font(.system(size: 13, weight: .regular))
                                        .foregroundStyle(SwiftTheme.textSecondary)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                                .padding(.vertical, 12)

                                if store.sidebar.unifiedProfileMode && store.v070Hardware.supported {
                                    Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)
                                    V070JoystickFirmwareModeRow(
                                        model: store.v070Hardware,
                                        locale: locale,
                                        showsDivider: false,
                                        insetHorizontally: false
                                    ) {
                                        store.send(.v070Hardware($0))
                                    }
                                }

                                if !store.sidebar.boardLayers.layers.isEmpty {
                                    Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)
                                    BoardLayersPanel(store: store, board: store.sidebar.boardLayers)
                                        .padding(.top, 14)
                                }
                            }
                        }
                        .padding(.horizontal, 20)
                        .padding(.vertical, 14)
                    }
                    .onAppear {
                        if navigation.expandAdvancedHardwareLayersOnDevice {
                            showAdvancedHardwareLayers = true
                            navigation.expandAdvancedHardwareLayersOnDevice = false
                        }
                    }
                    .onChange(of: navigation.expandAdvancedHardwareLayersOnDevice) { _, shouldExpand in
                        if shouldExpand {
                            showAdvancedHardwareLayers = true
                            navigation.expandAdvancedHardwareLayersOnDevice = false
                        }
                    }
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsSectionHeader(store.tr("诊断与支持"))
                        SettingsCard {
                            SettingsRow(store.tr("运行诊断归档"), subtitle: store.tr("导出脱敏连接与状态诊断快照，并在 Finder 中显示")) {
                                Button(store.tr("导出诊断")) {
                                    store.send(.device(.exportDiagnostics))
                                    if let path = store.footer.lastExportedDiagnosticsPath?
                                        .trimmingCharacters(in: .whitespacesAndNewlines),
                                       !path.isEmpty
                                    {
                                        let env = ProcessInfo.processInfo.environment
                                        if env["XCTestConfigurationFilePath"] == nil,
                                           env["MI_SYNTHETIC_SCENARIO"] == nil
                                        {
                                            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
                                        }
                                    }
                                }
                                .surfaceButton(.secondary)
                                .accessibilityIdentifier(AccessibilityID.deviceExportDiagnostics)
                            }
                        }
                    }

                case .radial:
                    let slots = store.statusMenu.radialSlots
                    let directions = L10n.radialDirections(locale)
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsSectionHeader(store.tr("八向轮盘"))
                        Text(store.tr("当前展示内置的固定八向快捷动作"))
                            .font(SwiftTheme.caption)
                            .foregroundStyle(SwiftTheme.textSecondary)
                        SettingsCard {
                            SettingsRow(
                                store.tr("启用轮盘菜单"),
                                subtitle: store.statusMenu.radialConfirmMode == "spring_back"
                                    ? store.tr("移动摇杆选择，回到中心确认。")
                                    : store.tr("移动摇杆选择，按下旋钮确认；回到中心取消。"),
                                showsDivider: !slots.isEmpty
                            ) {
                                Toggle(
                                    "",
                                    isOn: Binding(
                                        get: { store.statusMenu.radialMenuEnabled },
                                        set: { store.send(.statusMenu(.setRadialMenuEnabled($0))) }
                                    )
                                )
                                .labelsHidden()
                                .toggleStyle(NeutralSwitchToggleStyle())
                                .accessibilityIdentifier(AccessibilityID.radialEnabledToggle)
                            }
                            ForEach(Array(slots.enumerated()), id: \.element.id) { idx, slot in
                                let dirName = directions[max(0, min(7, slot.id))]
                                SettingsRow(dirName, showsDivider: idx + 1 < slots.count) {
                                    Text(slot.label.isEmpty ? store.tr("未分配") : slot.label)
                                        .font(SwiftTheme.captionMedium)
                                        .foregroundStyle(slot.label.isEmpty ? SwiftTheme.textMuted : SwiftTheme.textPrimary)
                                }
                            }
                        }
                    }

                case .general:
                    StartupAndLanguageSettingsSection(store: store, launchAtLogin: launchAtLogin)
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsSectionHeader(store.tr("硬件与指针"))
                        SettingsCard {
                            SettingsRow(
                                store.tr("鼠标速度与摇杆死区"),
                                subtitle: store.tr("在「设备」页调整摇杆鼠标四档预设、无级速度滑块与死区")
                            ) {
                                Button(store.tr("前往调整")) {
                                    onSelectDestination(.device)
                                }
                                .surfaceButton(.secondary)
                                .accessibilityIdentifier(AccessibilityID.settingsOpenMouseSpeed)
                            }
                        }
                    }
                    AboutAndUpdatesSettingsSection(
                        updater: updater,
                        engineVersion: store.header.engineVersion,
                        locale: locale
                    )
                    VStack(alignment: .leading, spacing: 10) {
                        SettingsSectionHeader(store.tr("系统权限"))
                        SettingsCard {
                            SettingsRow(
                                store.tr("辅助功能权限"),
                                subtitle: store.header.accessibilityTrusted
                                    ? store.tr("已授权，可正常向目标软件发送快捷键与指令")
                                    : store.tr("缺少 macOS 辅助功能权限，软件按键映射将被系统拦截")
                            ) {
                                if store.header.accessibilityTrusted {
                                    HStack(spacing: 6) {
                                        Circle()
                                            .fill(SwiftTheme.statusSuccess)
                                            .frame(width: 7, height: 7)
                                        Text(store.tr("已就绪"))
                                            .font(SwiftTheme.captionMedium)
                                            .foregroundStyle(SwiftTheme.textPrimary)
                                    }
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 5)
                                    .background(Capsule().fill(SwiftTheme.subtleSurface))
                                    .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                                } else {
                                    Button(store.tr("打开辅助功能设置")) {
                                        store.send(.header(.openAccessibilitySettings))
                                    }
                                    .surfaceButton(.primary)
                                    .accessibilityIdentifier(AccessibilityID.settingsOpenAccessibility)
                                }
                            }
                        }
                    }

                case .keyboard, .profiles:
                    EmptyView()
                }
            }
            .padding(UITheme.Layout.pagePadding)
            .frame(maxWidth: UITheme.Layout.contentMaxWidth, alignment: .leading)
            .frame(maxWidth: .infinity, alignment: .top)
        }
    }
}

struct BoardLayerOverview: View {
    let store: CoreStore
    let board: BoardLayersModel

    var body: some View {
        let locale = store.locale
        VStack(alignment: .leading, spacing: 12) {
            SettingsSectionHeader(store.tr("小键盘档位"))
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 104), spacing: 8)], spacing: 10) {
                ForEach(board.layers) { layer in
                    let isCurrent = layer.isPreviewSelected && layer.profileId == store.sidebar.selectedProfileId
                    Button {
                        guard let index = CoreCommand.BoardLayer(rawValue: layer.layer) else { return }
                        store.send(.sidebar(.previewBoardLayer(index)))
                    } label: {
                        VStack(spacing: 8) {
                            HStack(spacing: 4) {
                                ForEach(Array(layer.leds.enumerated()), id: \.offset) { led in
                                    Circle()
                                        .fill(led.element ? SwiftTheme.textPrimary : SwiftTheme.strongBorder)
                                        .frame(width: 5, height: 5)
                                }
                            }
                            .accessibilityHidden(true)
                            Text(L10n.layerNumber(layer.layer, locale))
                                .font(SwiftTheme.caption)
                                .foregroundStyle(SwiftTheme.textSecondary)
                            Text(store.sidebar.boardLabel(layer.profileId, fallback: layer.displayName))
                                .font(SwiftTheme.bodySemibold)
                                .foregroundStyle(SwiftTheme.textPrimary)
                                .fixedSize(horizontal: false, vertical: true)
                                .multilineTextAlignment(.center)
                            if board.runtimeReady && board.observedLayer == layer.layer {
                                HStack(spacing: 4) {
                                    Circle().fill(SwiftTheme.statusSuccess).frame(width: 5, height: 5)
                                    Text(store.tr("使用中")).font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textPrimary)
                                }
                            }
                        }
                        .padding(12)
                        .frame(maxWidth: .infinity, minHeight: 104)
                        .background(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .fill(isCurrent ? SwiftTheme.subtleSurface : SwiftTheme.surface)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .stroke(isCurrent ? SwiftTheme.textPrimary : SwiftTheme.hairlineBorder, lineWidth: isCurrent ? 1.5 : 1)
                        )
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .accessibilityIdentifier(AccessibilityID.boardLayerOverview(layer.layer))
                    .accessibilityAddTraits(isCurrent ? .isSelected : [])
                }
            }
        }
    }
}
