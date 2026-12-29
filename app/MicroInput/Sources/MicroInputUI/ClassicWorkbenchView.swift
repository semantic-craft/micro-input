import AppKit
import Observation
import UniformTypeIdentifiers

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

final class ClassicWorkbenchView: NSView {
    private let store: CoreStore
    private let navigation: WorkbenchNavigationModel
    private let updater: SoftwareUpdateController
    private let login: LaunchAtLoginController
    private let sidebar = FormStack([], spacing: 18, inset: 14)
    private let version: ActionButton
    private let header: WorkbenchHeaderBarView
    private let badges: LiveSection
    private let footer: LiveSection
    private let scroll = FormScrollView(FormStack())

    init(
        store: CoreStore, navigation: WorkbenchNavigationModel? = nil, updater: SoftwareUpdateController? = nil,
        launchAtLogin: LaunchAtLoginController? = nil
    ) {
        self.store = store
        let nav = navigation ?? WorkbenchNavigationModel()
        self.navigation = nav
        self.updater = updater ?? SoftwareUpdateController()
        login = launchAtLogin ?? LaunchAtLoginController()
        version = ActionButton("", AccessibilityID.navVersionBadge) { nav.openGeneral() }
        header = WorkbenchHeaderBarView(store: store)
        badges = LiveSection {
            if store.sidebar.unifiedProfileMode && store.sessionStrip.unifiedInboxMode {
                return inboxBadges(store, compact: false).insetBy(6)
            }
            return FormStack()
        }
        footer = LiveSection {
            let label = UITheme.label(store.footer.statusMessage, font: UITheme.micro, color: UITheme.textSecondary)
            label.isSelectable = true
            label.toolTip = label.stringValue
            return label
        }
        super.init(frame: NSRect(x: 0, y: 0, width: 1180, height: 740))
        for view in [sidebar, version, header, badges, scroll, footer] as [NSView] { addSubview(view) }
        observeNavigation()
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override var isFlipped: Bool { true }
    private let footerHeight: CGFloat = 32

    override var fittingSize: NSSize {
        let left = UITheme.Layout.sidebarWidth
        let width = max(1, bounds.width - left)
        let bar = header.measure(width)
        let strip = badges.measure(width)
        let document = scroll.documentView.map { measure($0, width: width) } ?? .zero
        // Only the document can scroll. All navigation and header rows must fit.
        let pageHeight = bar.height + strip.height + min(document.height, scroll.intrinsicContentSize.height)
        let navigationHeight = 8 + sidebar.measure(left).height + version.intrinsicContentSize.height + 16
        return NSSize(
            width: left + max(bar.width, strip.width, document.width),
            height: max(navigationHeight, pageHeight) + footerHeight)
    }

    private func observeNavigation() {
        let (destination, locale) = withObservationTracking {
            (navigation.destination, store.locale)
        } onChange: { [weak self] in
            DispatchQueue.main.async { [weak self] in self?.observeNavigation() }
        }
        let nav = navigation
        let store = self.store
        let groups: [(String, [WorkbenchDestination])] = [
            (store.tr("小键盘"), [.keyboard, .lighting, .device]), (store.tr("自定义"), [.profiles, .radial]),
            ("Micro Input", [.general]),
        ]
        sidebar.subviews = [UITheme.label("Micro Input", font: UITheme.heading).insetBy(8)]
        for (name, items) in groups {
            let group = FormStack([caption(name).insetBy(6)], spacing: 4)
            for item in items {
                let button = ActionButton(
                    L10n.destinationTitle(item.rawValue, locale), AccessibilityID.navItem(symbol: item.symbol),
                    symbol: item.symbol, selected: item == destination
                ) { nav.destination = item }
                button.plain = true
                button.alignment = .left
                button.buttonHeight = UITheme.Layout.sidebarRowHeight
                button.font = UITheme.bodyMedium
                button.setAccessibilitySelected(item == destination)
                group.addSubview(button)
            }
            sidebar.addSubview(group)
        }
        version.title = store.tr("版本") + "   " + updater.identity.displayVersionLabel
        let page: NSView
        if destination == .keyboard {
            page = CreatorMicroStageView(store: store, navigation: nav)
        } else {
            let settings = WorkbenchSettings(store: store, navigation: nav, updater: updater, login: login)
            page = column(spacing: 22) {
                UITheme.label(L10n.destinationTitle(destination.rawValue, locale), font: UITheme.title)
                settings.page(destination)
            }
        }
        let document = page.insetBy(UITheme.Layout.pagePadding)
        document.preferredWidth = UITheme.Layout.contentMaxWidth
        scroll.documentView = document
        scroll.contentView.scroll(to: .zero)
        scroll.needsLayout = true
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let left = UITheme.Layout.sidebarWidth
        let width = max(1, bounds.width - left)
        let bottom = max(0, bounds.height - footerHeight)
        sidebar.frame = NSRect(x: 0, y: 8, width: left, height: bottom - 8)
        version.frame = NSRect(x: 14, y: bottom - 48, width: left - 28, height: 32)
        header.frame = NSRect(x: left, y: 0, width: width, height: header.measure(width).height)
        badges.frame = NSRect(x: left, y: header.frame.maxY, width: width, height: badges.measure(width).height)
        let top = badges.frame.maxY
        scroll.frame = NSRect(x: left, y: top, width: width, height: max(0, bottom - top))
        footer.frame = NSRect(x: 16, y: bottom + 8, width: max(1, bounds.width - 32), height: 20)
        needsDisplay = true
    }
    override func draw(_ dirtyRect: NSRect) {
        UITheme.pageBackground.setFill()
        bounds.fill()
        UITheme.surface.setFill()
        NSRect(x: 0, y: 0, width: UITheme.Layout.sidebarWidth, height: bounds.height).fill()
        UITheme.hairlineBorder.setFill()
        NSRect(x: UITheme.Layout.sidebarWidth - 1, y: 0, width: 1, height: bounds.height).fill()
        NSRect(x: 0, y: bounds.height - footerHeight, width: bounds.width, height: 1).fill()
    }
}

final class WorkbenchHeaderBarView: FormStack {
    init(store: CoreStore) {
        super.init([], inset: 10)
        fill = UITheme.surface
        radius = 0
        divider = true
        addSubview(
            LiveSection {
                let h = store.header
                let sessions = store.sessionStrip
                let status = UITheme.label(
                    "●  " + h.readyText, font: UITheme.captionMedium,
                    color: h.readyKind == "Ready" ? UITheme.statusSuccess : UITheme.textSecondary)
                status.toolTip = h.readyText
                let info = row([status], stretch: 0)
                if store.sidebar.unifiedProfileMode && sessions.unifiedInboxMode, let slug = sessions.intentBoundAgent,
                    !slug.isEmpty
                {
                    info.addSubview(intentBadge(slug))
                }
                if h.showConnectButton {
                    info.addSubview(
                        ActionButton(store.tr("连接键盘"), AccessibilityID.headerConnect) {
                            store.send(.header(.connectKeyboard))
                        })
                }
                if h.powerStatus != nil || h.candidateDevices.count > 1 {
                    info.addSubview(
                        StatusMenuHardwareStrip(
                            powerStatus: h.powerStatus, candidates: h.candidateDevices, locale: store.locale,
                            onSelect: store.selectHeaderCandidateDevice))
                }
                let undo = ActionButton("↶", AccessibilityID.headerUndo, enabled: h.canUndo) {
                    store.send(.header(.undo))
                }
                undo.keyEquivalent = "z"
                undo.keyEquivalentModifierMask = .command
                undo.setAccessibilityLabel(store.tr("撤销"))
                undo.toolTip = store.tr("撤销上一步修改 (⌘Z)")
                let redo = ActionButton("↷", AccessibilityID.headerRedo, enabled: h.canRedo) {
                    store.send(.header(.redo))
                }
                redo.keyEquivalent = "z"
                redo.keyEquivalentModifierMask = [.command, .shift]
                redo.setAccessibilityLabel(store.tr("重做"))
                redo.toolTip = store.tr("重做上一步修改 (⇧⌘Z)")
                let cheat = ActionButton(
                    store.tr(h.cheatSheetVisible ? "隐藏速查" : "按键速查"), AccessibilityID.headerCheatsheet,
                    symbol: "square.grid.2x2"
                ) { store.send(.overlay(.toggleCheatSheet)) }
                cheat.valueText = h.cheatSheetVisible ? "on" : "off"
                let toggle = CheckButton(store.tr("按键映射"), on: h.hostExecutionEnabled, focusable: false) {
                    store.send(.header(.setExecutionEnabled($0)))
                }
                return row(
                    [info, toggle.identified(AccessibilityID.headerExecutionToggle), undo, redo, cheat], stretch: 0)
            })
    }
}

final class CommandMenu: NSPopUpButton {
    private var handlers: [() -> Void] = []
    init(_ title: String, _ id: String) {
        super.init(frame: .zero, pullsDown: true)
        addItem(withTitle: title)
        setAccessibilityIdentifier(id)
        autoenablesItems = false
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    func add(_ title: String, enabled: Bool = true, perform: @escaping () -> Void) {
        let item = NSMenuItem(title: title, action: #selector(invoke(_:)), keyEquivalent: "")
        item.target = self
        item.tag = handlers.count
        item.isEnabled = enabled
        handlers.append(perform)
        menu?.addItem(item)
    }
    @objc private func invoke(_ item: NSMenuItem) { handlers[item.tag]() }
}

@MainActor
func promptName(_ store: CoreStore, title: String, initial: String? = nil, submit: @escaping (String) -> Void) {
    let alert = NSAlert()
    alert.messageText = store.tr(title)
    let input = NSTextField(frame: NSRect(x: 0, y: 0, width: 280, height: 26))
    input.stringValue = initial ?? ""
    alert.accessoryView = input
    alert.window.initialFirstResponder = input
    alert.addButton(withTitle: store.tr(initial == nil ? "创建" : "保存"))
    alert.addButton(withTitle: store.tr("取消"))
    if alert.runModal() == .alertFirstButtonReturn {
        let name = input.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        if initial == nil || !name.isEmpty { submit(name) }
    }
}

@MainActor
private struct WorkbenchSettings {
    let store: CoreStore
    let navigation: WorkbenchNavigationModel
    let updater: SoftwareUpdateController
    let login: LaunchAtLoginController

    func page(_ destination: WorkbenchDestination) -> NSView {
        switch destination {
        case .keyboard: return CreatorMicroStageView(store: store, navigation: navigation)
        case .profiles: return LiveSection { profiles() }
        case .general:
            return column(spacing: 20) {
                StartupAndLanguageSettingsSection(store: store, launchAtLogin: login)
                sectionTitle(store.tr("硬件与指针"))
                settingsCard {
                    settingsRow(store.tr("鼠标速度与摇杆死区"), subtitle: store.tr("在「设备」页调整摇杆鼠标四档预设、无级速度滑块与死区")) {
                        ActionButton(store.tr("前往调整"), AccessibilityID.settingsOpenMouseSpeed) {
                            navigation.destination = .device
                        }
                    }
                }
                AboutAndUpdatesSettingsSection(
                    updater: updater, engineVersion: store.header.engineVersion, locale: store.locale)
                sectionTitle(store.tr("系统权限"))
                LiveSection {
                    let trusted = store.header.accessibilityTrusted
                    return settingsCard {
                        settingsRow(
                            store.tr("辅助功能权限"),
                            subtitle: store.tr(trusted ? "已授权，可正常向目标软件发送快捷键与指令" : "缺少 macOS 辅助功能权限，软件按键映射将被系统拦截")
                        ) {
                            if trusted { return caption(store.tr("已就绪")) }
                            return ActionButton(store.tr("打开辅助功能设置"), AccessibilityID.settingsOpenAccessibility) {
                                store.send(.header(.openAccessibilitySettings))
                            }
                        }
                    }
                }
            }
        case .lighting:
            return column(spacing: 18) {
                SimpleLightingControlCard(store: store)
                sectionTitle(store.tr("按键层灯光"))
                LiveSection {
                    settingsCard {
                        settingsRow(
                            store.tr("按键层双区 RGB 灯效"),
                            subtitle: store.tr(
                                store.canvas.canAddLighting ? "独立配置所选按键层的键帽背光与底盘光效参数。" : "当前层由原生应用控制灯光，请在键盘页面选择可编辑的层。")
                        ) {
                            ActionButton(
                                store.tr("编辑层灯光"), AccessibilityID.lightingEditLayer,
                                enabled: store.canvas.canAddLighting
                            ) { store.send(.editor(.openLightingEditor)) }
                        }
                    }
                }
            }
        case .device: return device()
        case .radial:
            return LiveSection {
                let menu = store.statusMenu
                let directions = L10n.radialDirections(store.locale)
                return column {
                    sectionTitle(store.tr("八向轮盘"))
                    caption(store.tr("当前展示内置的固定八向快捷动作"))
                    settingsCard {
                        settingsRow(
                            store.tr("启用轮盘菜单"),
                            subtitle: store.tr(
                                menu.radialConfirmMode == "spring_back" ? "移动摇杆选择，回到中心确认。" : "移动摇杆选择，按下旋钮确认；回到中心取消。"),
                            showsDivider: true
                        ) {
                            CheckButton(on: menu.radialMenuEnabled) {
                                store.send(.statusMenu(.setRadialMenuEnabled($0)))
                            }.identified(AccessibilityID.radialEnabledToggle)
                        }
                        for slot in menu.radialSlots {
                            settingsRow(directions[max(0, min(7, slot.id))], showsDivider: true) {
                                caption(slot.label.isEmpty ? store.tr("未分配") : slot.label)
                            }
                        }
                    }
                }
            }
        }
    }

    private func device() -> NSView {
        var expanded = navigation.expandAdvancedHardwareLayersOnDevice || !store.sidebar.unifiedProfileMode
        navigation.expandAdvancedHardwareLayersOnDevice = false
        let hardware = V070HardwareSettingsSection(
            model: store.v070Hardware, locale: store.locale,
            showJoystickFirmwareModeRow: !store.sidebar.unifiedProfileMode
        ) { store.send(.v070Hardware($0)) }
        return column(spacing: 18) {
            sectionTitle(store.tr("连接"))
            LiveSection {
                settingsCard {
                    settingsRow(store.tr("当前设备状态"), subtitle: store.header.deviceSummary) {
                        ActionButton(store.tr("查找键盘"), AccessibilityID.deviceConnect) {
                            store.send(.header(.connectKeyboard))
                        }
                    }
                    if !store.sidebar.unifiedProfileMode {
                        settingsRow(store.tr("当前档位状态"), subtitle: store.sidebar.boardLayers.observedStatus)
                    }
                }
            }
            sectionTitle(store.tr("硬件键帽布局"))
            LiveSection {
                settingsCard {
                    settingsRow(store.tr("底行按键形态"), subtitle: store.tr("匹配物理拆分为两颗 1u 按键或合并为单颗 2u 宽键")) {
                        SelectDropdown(
                            options: [
                                SelectOption(value: "split", title: store.tr("双 1u 分体")),
                                SelectOption(value: "merged", title: store.tr("单 2u 合并")),
                            ], selection: store.canvas.bottomRowLayout
                        ) {
                            if let layout = CoreCommand.BottomRowLayout(rawValue: $0) {
                                store.send(.canvas(.setBottomRowLayout(layout)))
                            }
                        }.identified(AccessibilityID.deviceBottomRowLayout)
                    }
                }
            }
            LiveSection(defersWhileEditing: false) {
                hardware.update(store.v070Hardware, showMode: !store.sidebar.unifiedProfileMode)
                return hardware
            }
            LiveSection {
                FirmwareUpdateSettingsSection(
                    model: store.firmware, locale: store.locale,
                    onConnectKeyboard: { store.send(.header(.connectKeyboard)) }
                ) { store.send(.firmware($0)) }
            }
            LiveSection {
                let s = store.sidebar
                let hw = store.v070Hardware
                return settingsCard {
                    DisclosureSection(
                        store.tr("硬件与脱机层（高级）"), id: AccessibilityID.deviceAdvancedLayersDisclosure, expanded: expanded,
                        changed: { expanded = $0 }
                    ) {
                        column {
                            settingsRow(
                                store.tr("使用传统六层板载档位模式"),
                                subtitle: store.tr("关闭时自动按当前方案同步硬件（推荐）；开启后恢复传统 1–6 档位物理路由与锁定控制。")
                            ) {
                                CheckButton(on: !s.unifiedProfileMode) { store.setUnifiedProfileMode(!$0) }.identified(
                                    AccessibilityID.deviceLegacyBoardLayersToggle)
                            }
                            settingsRow(store.tr("当前硬件层状态"), subtitle: s.boardLayers.observedStatus)
                            if s.unifiedProfileMode && hw.supported {
                                HardwareForm(model: hw, locale: store.locale, send: { store.send(.v070Hardware($0)) })
                                    .modeRow
                            }
                            if !s.boardLayers.layers.isEmpty { BoardLayersPanel(store: store, board: s.boardLayers) }
                        }
                    }
                }
            }
            sectionTitle(store.tr("诊断与支持"))
            settingsCard {
                settingsRow(store.tr("运行诊断归档"), subtitle: store.tr("导出脱敏连接与状态诊断快照，并在 Finder 中显示")) {
                    ActionButton(store.tr("导出诊断"), AccessibilityID.deviceExportDiagnostics) {
                        store.send(.device(.exportDiagnostics))
                        let env = ProcessInfo.processInfo.environment
                        if let path = store.footer.lastExportedDiagnosticsPath, !path.isEmpty,
                            env["XCTestConfigurationFilePath"] == nil, env["MI_SYNTHETIC_SCENARIO"] == nil
                        {
                            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
                        }
                    }
                }
            }
        }
    }

    private func profiles() -> NSView {
        let s = store.sidebar
        let manage = CommandMenu(store.tr("方案管理"), AccessibilityID.profilesManageMenu)
        manage.add(store.tr("新建配置…")) {
            promptName(store, title: "新建软件方案") {
                store.send(.sidebar(.profile(.create(name: $0.isEmpty ? "新建方案" : $0))))
            }
        }
        if let pid = s.selectedProfileId {
            manage.add(store.tr("重命名配置…")) {
                promptName(store, title: "重命名当前方案", initial: s.selectedRawName) {
                    store.send(.sidebar(.profile(.rename(profileId: pid, name: $0))))
                }
            }
            manage.add(store.tr("复制配置")) { store.send(.sidebar(.profile(.duplicate(profileId: pid, name: "")))) }
            manage.add(store.tr("上移配置"), enabled: s.canMoveUp) {
                store.send(.sidebar(.profile(.moveUp(profileId: pid))))
            }
            manage.add(store.tr("下移配置"), enabled: s.canMoveDown) {
                store.send(.sidebar(.profile(.moveDown(profileId: pid))))
            }
            manage.add(store.tr("删除配置…"), enabled: s.canDelete) {
                store.send(.sidebar(.profile(.delete(profileId: pid))))
            }
        }
        manage.add(store.tr("补齐内置软件方案")) { store.send(.sidebar(.profile(.installCodingAgentPresets))) }
        let backup = CommandMenu(store.tr("导入与备份"), AccessibilityID.profilesImportExportMenu)
        backup.add(store.tr("导入预设文件…")) {
            let panel = NSOpenPanel()
            if panel.runModal() == .OK, let url = panel.url, let data = try? Data(contentsOf: url) {
                store.stagePresetImport(data: data)
            }
        }
        backup.add(store.tr("导出整个本地文档…")) {
            exportPreset(profileId: nil, layerId: nil, defaultName: "micro-input-document.json")
        }
        if let pid = s.selectedProfileId {
            backup.add(store.tr("导出当前配置…")) {
                exportPreset(profileId: pid, layerId: nil, defaultName: "micro-input-profile.json")
            }
            if let lid = s.selectedLayerId {
                backup.add(store.tr("导出当前层…")) {
                    exportPreset(profileId: pid, layerId: lid, defaultName: "micro-input-layer.json")
                }
            }
        }
        return column(spacing: 16) {
            row([sectionTitle(store.tr("软件方案")), manage, backup], stretch: 0)
            settingsCard {
                for item in s.sidebarRows {
                    profileRow(item, s)
                }
            }.identified(AccessibilityID.profilesList)
            if s.unifiedProfileMode {
                sideButton(s)
            } else if !s.boardLayers.layers.isEmpty {
                BoardLayersPanel(store: store, board: s.boardLayers)
            }
            sectionTitle(store.tr("方案选项"))
            settingsCard {
                if s.unifiedProfileMode {
                    settingsRow(
                        store.tr("跨 Agent 统一收件箱"),
                        subtitle: store.tr("将 Antigravity、Codex、Rex 与 Cursor 会话按紧急度合并至顶排 6 键，并按意图锁定下排快捷键"),
                        showsDivider: true
                    ) {
                        CheckButton(on: store.sessionStrip.unifiedInboxMode) {
                            store.send(.sessionStrip(.setUnifiedInboxMode($0)))
                        }.identified(AccessibilityID.sessionsUnifiedInboxToggle)
                    }
                }
                settingsRow(store.tr("显示其他自定义方案"), subtitle: store.tr("在上方列表中一并显示原厂备份与自建方案")) {
                    CheckButton(on: s.showOtherProfiles) { store.send(.sidebar(.setShowOtherProfiles($0))) }.identified(
                        AccessibilityID.profilesShowOtherToggle)
                }
                if !s.unifiedProfileMode && (store.v070Hardware.supported || store.v070Hardware.autoLayerSyncEnabled) {
                    settingsRow(store.tr("同步切换小键盘档位"), subtitle: store.tr("在电脑切换或激活方案时，同步切换已连接小键盘的档位")) {
                        CheckButton(
                            on: store.v070Hardware.autoLayerSyncEnabled, enabled: !store.v070Hardware.busy,
                            change: store.setV070AutoLayerSync
                        ).identified(AccessibilityID.profilesV070AutoLayerSync)
                    }
                }
            }
        }
    }

    private func profileRow(_ item: SidebarRowModel, _ s: SidebarSliceModel) -> NSView {
        let id = item.profileId
        let title =
            DesktopAgent.displayName(item.displayName, locale: store.locale)
            + (item.isActiveHost ? "  ·  " + store.tr("使用中") : "")
        let button = ActionButton(title, AccessibilityID.profilesRow(id), selected: item.isSelected) {
            if s.unifiedProfileMode {
                store.send(.sidebar(.selectProfile(id)))
            } else {
                store.send(.sidebar(.browseProfile(id)))
            }
            navigation.destination = .keyboard
        }
        button.valueText = item.isActiveHost ? "active" : (item.isSelected ? "selected" : "idle")
        button.setAccessibilitySelected(item.isSelected)
        button.alignment = .left
        button.plain = true
        let line = row([button], stretch: 0)
        line.inset = 5
        if s.unifiedProfileMode && !item.isProtectedOai {
            let member = s.quickSwitchProfileIds.contains(id)
            let star = ActionButton(member ? "★" : "☆", AccessibilityID.profilesQuickSwitchStar(id)) {
                store.toggleQuickSwitchProfile(id)
            }
            star.valueText = member ? "on" : "off"
            star.toolTip = store.tr(member ? "移出常用轮切方案" : "加入常用轮切方案")
            star.setAccessibilityLabel(star.toolTip)
            line.addSubview(star)
        }
        return line
    }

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
    private func sideButton(_ sidebar: SidebarSliceModel) -> NSView {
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
        return column {
            sectionTitle(store.tr("常用方案与侧键切换"))
            settingsCard {
                settingsRow(store.tr("物理侧键行为"), subtitle: cycleSubtitle, showsDivider: true) {
                    SelectDropdown(
                        options: behaviorOptions, selection: sidebar.sideButtonBehavior,
                        onSelect: store.setSideButtonBehavior
                    ).identified(AccessibilityID.profilesSideButtonBehavior)
                }
                for item in editableRows {
                    settingsRow(DesktopAgent.displayName(item.displayName, locale: locale)) {
                        CheckButton(on: sidebar.quickSwitchProfileIds.contains(item.profileId)) { _ in
                            store.toggleQuickSwitchProfile(item.profileId)
                        }.identified(AccessibilityID.profilesQuickSwitchMember(item.profileId))
                    }
                }
            }
        }.identified(AccessibilityID.profilesSideButtonCard)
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

extension SidebarSliceModel {
    fileprivate func boardLabel(_ profileId: String?, fallback: String) -> String {
        guard let profileId, let row = sidebarRows.first(where: { $0.profileId == profileId }) else {
            return fallback
        }
        // Keep native and local profiles distinguishable when both appear in the picker.
        if boardLayers.profileChoices.contains(where: { $0.profileId != profileId && $0.displayName == row.displayName }
        ) {
            return fallback
        }
        return row.displayName
    }
}

final class BoardLayersPanel: FormStack {
    init(store: CoreStore, board: BoardLayersModel) {
        super.init()
        let empty = "__unassigned__"
        let options =
            [SelectOption(value: empty, title: store.tr("未分配"))]
            + board.profileChoices.map {
                SelectOption(
                    value: $0.profileId, title: store.sidebar.boardLabel($0.profileId, fallback: $0.displayName))
            }
        addSubview(
            row(
                [
                    sectionTitle(store.tr("小键盘档位")),
                    ActionButton(store.tr("默认"), AccessibilityID.deviceBoardReset) {
                        store.send(.sidebar(.resetBoardLayerPlan))
                    },
                ], stretch: 0))
        addSubview(
            settingsCard {
                for layer in board.layers {
                    settingsRow(
                        L10n.layerNumber(layer.layer, store.locale),
                        subtitle: layer.assignmentIssue ?? {
                            switch layer.owner {
                            case "MicroInput": return store.tr("切到此档位时由 Micro Input 接管")
                            case "Unassigned": return store.tr("未分配")
                            default: return nil
                            }
                        }(), showsDivider: true
                    ) {
                        row([
                            ActionButton(
                                store.tr("预览"), AccessibilityID.deviceBoardPreview(layer.layer),
                                selected: layer.isPreviewSelected
                            ) {
                                if let index = CoreCommand.BoardLayer(rawValue: layer.layer) {
                                    store.send(.sidebar(.previewBoardLayer(index)))
                                }
                            },
                            SelectDropdown(
                                options: options, selection: layer.profileId ?? empty,
                                overrideLabel: store.sidebar.boardLabel(layer.profileId, fallback: layer.displayName),
                                minTriggerWidth: 148
                            ) { value in
                                guard let index = CoreCommand.BoardLayer(rawValue: layer.layer) else { return }
                                store.send(
                                    .sidebar(
                                        .setBoardLayerProfile(layer: index, profileId: value == empty ? nil : value)))
                            }.identified(AccessibilityID.deviceBoardAssignment(layer.layer)),
                        ])
                    }
                }
                settingsRow(store.tr("USB 默认方案"), subtitle: board.observedStatus, showsDivider: true) {
                    row([
                        ActionButton(
                            store.tr("预览"), AccessibilityID.deviceBoardUsbPreview, selected: board.usbPreviewSelected
                        ) { store.send(.sidebar(.previewUsbStartup)) },
                        SelectDropdown(
                            options: options, selection: board.usbStartupProfileId ?? empty,
                            overrideLabel: store.sidebar.boardLabel(
                                board.usbStartupProfileId, fallback: board.usbStartupDisplayName),
                            minTriggerWidth: 148
                        ) { store.send(.sidebar(.setUsbStartupProfile($0 == empty ? nil : $0))) }.identified(
                            AccessibilityID.deviceBoardUsbStartup),
                    ])
                }
                settingsRow(
                    store.tr("写入小键盘"),
                    subtitle: board.applyBlockReason.isEmpty
                        ? store.tr("需保持 Karabiner 运行，托管档位才会生效。") : board.applyBlockReason
                ) {
                    let buttons = row([])
                    if board.restoreAvailable {
                        buttons.addSubview(
                            ActionButton(store.tr("恢复原键盘配置"), AccessibilityID.deviceBoardRestore) {
                                store.send(.sidebar(.restoreBoardLayers))
                            })
                    }
                    buttons.addSubview(
                        ActionButton(store.tr("应用到键盘"), AccessibilityID.deviceBoardApply, enabled: board.canApply) {
                            store.send(.sidebar(.provisionBoardLayers))
                        })
                    return buttons
                }
            })
    }
}

final class BoardLayerOverview: FormStack {
    init(store: CoreStore, board: BoardLayersModel) {
        super.init()
        addSubview(sectionTitle(store.tr("小键盘档位")))
        addSubview(
            gridRows(
                board.layers.map { layer in
                    let current = board.runtimeReady && board.observedLayer == layer.layer
                    let name = store.sidebar.boardLabel(layer.profileId, fallback: layer.displayName)
                    let button = ActionButton(
                        (current ? "● " : "") + L10n.layerNumber(layer.layer, store.locale) + " · " + name,
                        AccessibilityID.boardLayerOverview(layer.layer),
                        selected: layer.isPreviewSelected && layer.profileId == store.sidebar.selectedProfileId
                    ) {
                        if let id = CoreCommand.BoardLayer(rawValue: layer.layer) {
                            store.send(.sidebar(.previewBoardLayer(id)))
                        }
                    }
                    button.toolTip = name + " " + layer.leds.map { $0 ? "●" : "○" }.joined()
                    return button
                }, columns: 3))
    }
}
