import AppKit
import Observation

public final class WorkbenchRootView: NSView {
    private let store: CoreStore
    private let workbench: ClassicWorkbenchView
    private var panel: NSPanel?
    private var panelID: String?
    private var overlayView: NSView?

    public init(
        store: CoreStore, navigation: WorkbenchNavigationModel? = nil, updater: SoftwareUpdateController? = nil,
        launchAtLogin: LaunchAtLoginController? = nil
    ) {
        self.store = store
        workbench = ClassicWorkbenchView(
            store: store, navigation: navigation, updater: updater, launchAtLogin: launchAtLogin)
        super.init(frame: NSRect(x: 0, y: 0, width: 1180, height: 740))
        addSubview(workbench)
        observePresentation()
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    public override var fittingSize: NSSize { workbench.fittingSize }
    public override func layout() {
        super.layout()
        for view in subviews { view.frame = bounds }
    }
    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window != nil { updateSheet() } else { endSheet() }
    }
    private func observePresentation() {
        withObservationTracking {
            overlayView?.removeFromSuperview()
            overlayView = nil
            if store.overlay.cheatSheetVisible, let sheet = store.overlay.cheatSheet {
                let overlay = CheatSheetOverlayView(store: store, sheet: sheet)
                overlay.frame = bounds
                addSubview(overlay)
                overlayView = overlay
            }
            updateSheet()
        } onChange: { [weak self] in
            DispatchQueue.main.async { [weak self] in self?.observePresentation() }
        }
    }
    private func endSheet() {
        if let panel { panel.sheetParent?.endSheet(panel) }
        panel = nil
        panelID = nil
    }
    private func updateSheet() {
        let modal = store.activeModal
        let preview = store.statusMenu.pendingImport
        let id = modal?.id ?? preview?.id
        guard let window, id != panelID else { return }
        endSheet()
        guard let id else { return }
        let content: NSView
        let store = self.store
        if let modal {
            let options = EditorOptions()
            content = LiveSection {
                ActiveModalSheetView(store: store, modal: store.activeModal ?? modal, options: options)
            }
        } else if let preview {
            content = StagedPresetImportSheet(store: store, preview: preview)
        } else {
            return
        }
        panelID = id
        panel = presentSheet(content, in: window, width: modal == nil ? 540 : 640)
    }
}

@MainActor @discardableResult
func presentSheet(_ content: NSView, in window: NSWindow, width: CGFloat = 640) -> NSPanel {
    let height = min(max(260, measure(content, width: width).height), max(300, window.frame.height - 80))
    let sheet = NSPanel(
        contentRect: NSRect(x: 0, y: 0, width: width, height: height), styleMask: [.titled], backing: .buffered,
        defer: false)
    sheet.isReleasedWhenClosed = false
    sheet.contentView = FormScrollView(content)
    window.beginSheet(sheet)
    return sheet
}

@MainActor
@Observable
public final class WorkbenchNavigationModel {
    public var destination: WorkbenchDestination
    public var expandAdvancedHardwareLayersOnDevice: Bool = false

    public init(destination: WorkbenchDestination = .keyboard) {
        self.destination = destination
    }

    public func openGeneral() {
        if destination != .general {
            destination = .general
        }
    }

    public func openAdvancedHardwareSettings() {
        expandAdvancedHardwareLayersOnDevice = true
        if destination != .device {
            destination = .device
        }
    }
}

private final class StagedPresetImportSheet: FormStack {
    init(store: CoreStore, preview: PendingPresetImportModel) {
        super.init([], spacing: 16, inset: 20)
        identified(AccessibilityID.modalStagedImport)
        let cancel = { store.send(.statusMenu(.cancelStagedPresetImport)) }
        let scopeTitle = store.tr(preview.scope == "profile" ? "单个应用方案" : preview.scope == "layer" ? "单个按键层" : "整份本地文档")
        let countsSummary =
            store.locale == .en
            ? "\(preview.profileCount) profile(s) · \(preview.layerCount) layer(s) · \(preview.actionCount) action(s)"
            : "\(preview.profileCount) 个方案 · \(preview.layerCount) 个层 · \(preview.actionCount) 个动作"
        addSubview(
            row(
                [sectionTitle(store.tr("确认导入预设预览")), ActionButton("×", AccessibilityID.modalClose, action: cancel)],
                stretch: 0))
        addSubview(
            settingsCard {
                settingsRow(store.tr("预设名称"), subtitle: preview.name, showsDivider: true)
                settingsRow(store.tr("导入来源范围"), subtitle: scopeTitle + " · " + countsSummary, showsDivider: true)
                settingsRow(store.tr("覆盖与权限提醒"), subtitle: store.tr("确认导入将替换当前本地草稿，不会自动写入键盘硬件或启用命令执行。"))
                if preview.containsCompleteArchive {
                    settingsRow(store.tr("完整归档来源提示"), subtitle: store.tr("该预设文件内包含完整源文档归档，请仅导入来自可信来源的预设文件。"))
                }
            })
        addSubview(
            row([
                ActionButton(store.tr("取消"), AccessibilityID.modalCancel, action: cancel),
                ActionButton(store.tr("确认导入草稿"), AccessibilityID.modalConfirm, selected: true) {
                    store.send(.statusMenu(.confirmStagedPresetImport))
                },
            ]))
    }
}

public enum CheatSheetSpatialCell: Equatable, Identifiable {
    case rotaryEncoder(ccw: CheatSheetCellModel?, cw: CheatSheetCellModel?, press: CheatSheetCellModel?)
    case joystick(
        north: CheatSheetCellModel?, west: CheatSheetCellModel?, south: CheatSheetCellModel?, east: CheatSheetCellModel?
    )
    case key(cell: CheatSheetCellModel?, bindingId: String, fallbackName: String, spanCols: Int)
    case statusCluster(profileName: String, routingSummary: String)

    public var id: String {
        switch self {
        case .rotaryEncoder: return "spatial-encoder"
        case .joystick: return "spatial-joystick"
        case .key(_, let bindingId, _, let spanCols): return "spatial-\(bindingId)-\(spanCols)u"
        case .statusCluster: return "spatial-status"
        }
    }

    public var spanCols: Int {
        switch self {
        case .key(_, _, _, let spanCols): return spanCols
        default: return 1
        }
    }

    public var bindingIds: [String] {
        switch self {
        case .rotaryEncoder: return ["AG13", "AG14", "ENC_CLK"]
        case .joystick: return ["AG15", "AG16", "AG17", "AG18"]
        case .key(_, let bindingId, _, _): return [bindingId]
        case .statusCluster: return []
        }
    }
}

public struct CheatSheetSpatialLayout: Equatable {
    public let isSplitBottomRow: Bool
    public let rows: [[CheatSheetSpatialCell]]

    public init(sheet: CheatSheetModel) {
        let lookup = Dictionary(sheet.keyCells.map { ($0.bindingId, $0) }, uniquingKeysWith: { first, _ in first })
        let hasSplit = lookup["AG11"] != nil
        self.isSplitBottomRow = hasSplit

        let row0: [CheatSheetSpatialCell] = [
            .rotaryEncoder(ccw: lookup["AG13"], cw: lookup["AG14"], press: lookup["ENC_CLK"]),
            .key(cell: lookup["AG00"], bindingId: "AG00", fallbackName: "左上键", spanCols: 1),
            .key(cell: lookup["AG01"], bindingId: "AG01", fallbackName: "右上键", spanCols: 1),
            .joystick(north: lookup["AG15"], west: lookup["AG16"], south: lookup["AG17"], east: lookup["AG18"]),
        ]

        let row1: [CheatSheetSpatialCell] = [
            .key(cell: lookup["AG02"], bindingId: "AG02", fallbackName: "按键 03", spanCols: 1),
            .key(cell: lookup["AG03"], bindingId: "AG03", fallbackName: "按键 04", spanCols: 1),
            .key(cell: lookup["AG04"], bindingId: "AG04", fallbackName: "按键 05", spanCols: 1),
            .key(cell: lookup["AG05"], bindingId: "AG05", fallbackName: "按键 06", spanCols: 1),
        ]

        let row2: [CheatSheetSpatialCell] = [
            .key(cell: lookup["AG06"], bindingId: "AG06", fallbackName: "按键 07", spanCols: 1),
            .key(cell: lookup["AG07"], bindingId: "AG07", fallbackName: "按键 08", spanCols: 1),
            .key(cell: lookup["AG08"], bindingId: "AG08", fallbackName: "按键 09", spanCols: 1),
            .key(cell: lookup["AG09"], bindingId: "AG09", fallbackName: "按键 10", spanCols: 1),
        ]

        var row3: [CheatSheetSpatialCell] = [
            .statusCluster(profileName: sheet.profileName, routingSummary: sheet.routingSummary)
        ]
        if hasSplit {
            row3.append(.key(cell: lookup["AG10"], bindingId: "AG10", fallbackName: "底行左键", spanCols: 1))
            row3.append(.key(cell: lookup["AG11"], bindingId: "AG11", fallbackName: "底行中键", spanCols: 1))
        } else {
            row3.append(.key(cell: lookup["AG10"], bindingId: "AG10", fallbackName: "底部宽键 (2U)", spanCols: 2))
        }
        row3.append(.key(cell: lookup["AG12"], bindingId: "AG12", fallbackName: "底行右键", spanCols: 1))

        self.rows = [row0, row1, row2, row3]
    }
}

final class CheatSheetOverlayView: NSView {
    private let card: FormStack
    private let closeSheet: () -> Void
    init(store: CoreStore, sheet: CheatSheetModel) {
        let locale = store.locale
        let subtitle: String = {
            if store.sidebar.unifiedProfileMode {
                if !store.header.hostExecutionEnabled {
                    return store.tr("已暂停软件按键映射")
                }
                let cleaned = sheet.routingSummary
                    .replacingOccurrences(of: "已锁定 · ", with: "")
                    .replacingOccurrences(of: "Locked · ", with: "")
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                return cleaned.isEmpty ? store.tr("按键映射已启用") : cleaned
            }
            return sheet.routingSummary
        }()
        let dismiss = { store.send(.overlay(.closeCheatSheet)) }
        closeSheet = dismiss
        let close = ActionButton("Esc  ×", AccessibilityID.overlayCheatsheetClose, action: dismiss)
        close.keyEquivalent = "\u{1b}"
        let title = sectionTitle(DesktopAgent.displayName(sheet.profileName, locale: locale) + " · " + store.tr("按键速查"))
        card = FormStack(
            [
                row([title, close], stretch: 0), caption(subtitle),
                CheatGrid(sheet: sheet, locale: locale, compact: false),
            ], inset: 20)
        card.fill = UITheme.surface
        super.init(frame: .zero)
        identified(AccessibilityID.overlayCheatsheet)
        addSubview(card)
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override func draw(_ dirtyRect: NSRect) {
        NSColor.black.withAlphaComponent(0.28).setFill()
        bounds.fill()
    }
    override func mouseDown(with event: NSEvent) {
        if !card.frame.contains(convert(event.locationInWindow, from: nil)) { closeSheet() }
    }
    override func layout() {
        super.layout()
        let width = min(754, max(1, bounds.width - 32))
        let height = card.measure(width).height
        card.frame = NSRect(
            x: (bounds.width - width) / 2, y: (bounds.height - height) / 2, width: width, height: height)
    }
}

final class PopoverMiniCheatSheetView: FormStack {
    init(sheet: CheatSheetModel, locale: ResolvedLocale = .zhHans) {
        super.init(
            [
                row(
                    [
                        UITheme.label(L10n.tr("按键速查", locale), font: UITheme.captionMedium),
                        caption(DesktopAgent.displayName(sheet.profileName, locale: locale) + " · 4×4"),
                    ], stretch: 0), CheatGrid(sheet: sheet, locale: locale, compact: true),
            ], spacing: 5)
        preferredWidth = 320
    }
}

private final class CheatGrid: NSView {
    private let compact: Bool
    private var rows: [[(card: NSView, span: Int, columns: Int)]] = []

    init(sheet: CheatSheetModel, locale: ResolvedLocale, compact: Bool) {
        self.compact = compact
        super.init(frame: .zero)
        let hardware = !["logical_sectors", "source"].contains(sheet.joystickMode)
        func action(_ cell: CheatSheetCellModel?, _ prefix: String, header: String? = nil, name: String? = nil) -> NSView {
            let bound = cell.flatMap { $0.label.isEmpty ? nil : $0 }
            let full = bound?.label ?? L10n.tr("未绑定", locale)
            let display = bound.map { compact ? $0.shortLabel : $0.label } ?? "—"
            return CheatItem(
                title: name ?? cell?.controlName ?? prefix, value: full, header: header, text: prefix + display,
                compact: compact, muted: cell?.available != true)
        }
        rows = CheatSheetSpatialLayout(sheet: sheet).rows.map { row in
            row.map { item in
                let card = UITheme.card(radius: 8, fill: UITheme.subtleSurface)
                addSubview(card)
                var columns = 1
                switch item {
                case .key(let cell, let id, let fallback, _):
                    let name = id + " · " + (cell?.controlName ?? L10n.tr(fallback, locale))
                    card.addSubview(action(cell, "", header: compact ? id : name, name: name))
                case .rotaryEncoder(let left, let right, let press):
                    card.subviews = [action(left, "↺ "), action(right, "↻ "), action(press, "● ")]
                case .joystick(let north, let west, let south, let east):
                    if hardware {
                        card.subviews = [action(north, ""), action(east, "→")]
                    } else {
                        columns = 2
                        card.subviews = [action(north, "↑"), action(west, "←"), action(south, "↓"), action(east, "→")]
                    }
                case .statusCluster(let name, let routing):
                    let profile = DesktopAgent.displayName(name, locale: locale)
                    card.addSubview(CheatItem(
                        title: profile, value: routing, text: "● ● ●\n" + profile, compact: compact, muted: true))
                }
                return (card, item.spanCols, columns)
            }
        }
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize {
        compact ? NSSize(width: 320, height: 226) : NSSize(width: 704, height: 438)
    }
    override func layout() {
        super.layout()
        let gap: CGFloat = compact ? 5 : 9
        let w = (bounds.width + gap) / 4
        let h = (bounds.height + gap) / 4
        for (index, row) in rows.enumerated() {
            var x: CGFloat = 0
            for (card, span, columns) in row {
                card.frame = NSRect(x: x, y: CGFloat(index) * h, width: w * CGFloat(span) - gap, height: h - gap)
                x += w * CGFloat(span)
                let width = card.bounds.width / CGFloat(columns)
                let height = card.bounds.height / CGFloat(card.subviews.count / columns)
                for (i, item) in card.subviews.enumerated() {
                    item.frame = NSRect(
                        x: CGFloat(i % columns) * width, y: CGFloat(i / columns) * height, width: width, height: height)
                }
            }
        }
    }
}

// One hit region per binding, even when several bindings share a physical control.
private final class CheatItem: NSView {
    private let header: String?
    private let display: String
    private let compact: Bool
    private let muted: Bool

    init(title: String, value: String, header: String? = nil, text: String, compact: Bool, muted: Bool) {
        self.header = header
        display = text
        self.compact = compact
        self.muted = muted
        super.init(frame: .zero)
        toolTip = value
        setAccessibilityElement(true)
        setAccessibilityRole(.staticText)
        setAccessibilityLabel(title)
        setAccessibilityValue(value)
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override var isFlipped: Bool { true }
    override func draw(_ dirtyRect: NSRect) {
        func text(_ string: String, _ area: NSRect, muted: Bool = false) {
            let style = NSMutableParagraphStyle()
            style.alignment = .center
            style.lineBreakMode = .byWordWrapping
            let attrs: [NSAttributedString.Key: Any] = [
                .font: NSFont.systemFont(ofSize: compact ? 10 : (muted ? 12 : 13), weight: .medium),
                .foregroundColor: muted ? UITheme.textSecondary : UITheme.textPrimary, .paragraphStyle: style,
            ]
            let area = area.insetBy(dx: 2, dy: 0)
            let size = string.boundingRect(
                with: NSSize(width: area.width, height: 1000),
                options: [.usesLineFragmentOrigin, .usesFontLeading], attributes: attrs)
            let offset = max(0, floor((area.height - size.height) / 2) - 1)
            var textRect = area
            textRect.origin.y += offset
            string.draw(
                with: textRect,
                options: [.usesLineFragmentOrigin, .usesFontLeading, .truncatesLastVisibleLine],
                attributes: attrs)
        }
        if let header {
            let parts = bounds.divided(atDistance: compact ? 16 : 32, from: .minYEdge)
            text(header, parts.slice, muted: true)
            text(display, parts.remainder, muted: muted)
        } else {
            text(display, bounds, muted: muted)
        }
    }
}

final class StatusMenuHardwareStrip: FormStack {
    init(
        powerStatus: PowerStatusBadgeModel?, candidates: [CandidateDeviceModel], locale: ResolvedLocale = .zhHans,
        onSelect: @escaping (String) -> Void
    ) {
        super.init()
        horizontal = true
        spacing = 6
        identified(AccessibilityID.popoverHardwareStrip)
        if let powerStatus {
            let badge = UITheme.label(powerStatus.summaryLabel, font: UITheme.micro)
            badge.setAccessibilityValue(powerStatus.summaryLabel)
            addSubview(badge.identified(AccessibilityID.headerHardwarePowerCapsule))
        }
        if candidates.count > 1 {
            let options = candidates.map { dev in
                let roleTag =
                    dev.isConnected
                    ? L10n.tr("已连接", locale)
                    : (dev.isPreferred ? L10n.tr("上次优先", locale) : L10n.tr("可用", locale))
                let subtitle = dev.serialNumber.map { "SN \($0) · \(roleTag)" } ?? roleTag
                return SelectOption(
                    value: dev.selectorKey,
                    title: dev.displayLabel.isEmpty ? dev.product : dev.displayLabel,
                    subtitle: subtitle
                )
            }
            let current =
                candidates.first(where: { $0.isConnected })?.selectorKey
                ?? candidates.first(where: { $0.isPreferred })?.selectorKey
                ?? candidates.first?.selectorKey
                ?? ""
            addSubview(
                SelectDropdown(options: options, selection: current, minTriggerWidth: 112, onSelect: onSelect)
                    .identified(AccessibilityID.headerCandidateDevicePicker))
        }
    }
}

final class SessionTitleRow: FormStack {
    init(
        slotIndex: Int, title: String, sessionSlot: SessionSlotModel?, isSelected: Bool,
        locale: ResolvedLocale = .zhHans, onSelect: @escaping () -> Void
    ) {
        super.init([], spacing: 12, inset: 13)
        horizontal = true
        stretch = 1
        let status = SessionKeycapContent.label(for: sessionSlot, locale: locale)
        let button = ActionButton(
            String(slotIndex + 1), AccessibilityID.sessionsRow(slotIndex), selected: isSelected, action: onSelect)
        button.setAccessibilityLabel(
            (locale == .en ? "Session " : "会话 ") + String(slotIndex + 1) + ", " + title + ", " + status)
        button.setAccessibilityHelp(sessionSlot?.statusDetail)
        addSubview(button)
        addSubview(
            column(spacing: 2) {
                UITheme.label(title, lines: 0)
                if let detail = sessionSlot?.statusDetail, !detail.isEmpty {
                    UITheme.label(
                        detail, font: UITheme.micro, color: UITheme.sessionDetailColor(for: sessionSlot?.kind))
                }
            })
        addSubview(UITheme.label(status, font: UITheme.caption, color: UITheme.textSecondary))
        if isSelected { fill = UITheme.accentSoft }
        addGestureRecognizer(NSClickGestureRecognizer(target: button, action: button.action))
    }
}

@MainActor
public final class WorkbenchWindowHost: NSObject, NSWindowDelegate {
    private let store: CoreStore
    private let navigation: WorkbenchNavigationModel
    private let updater: SoftwareUpdateController
    private let launchAtLogin: LaunchAtLoginController
    private let onBeforeOpen: () -> Void
    private let onWindowBecameKey: () -> Void
    private let onWindowDidDeminiaturize: () -> Void

    private var controller: NSWindowController?
    public var window: NSWindow? { controller?.window }
    public private(set) var lastWindowFrame: NSRect?

    public init(
        store: CoreStore,
        navigation: WorkbenchNavigationModel,
        updater: SoftwareUpdateController,
        launchAtLogin: LaunchAtLoginController,
        onBeforeOpen: @escaping () -> Void = {},
        onWindowBecameKey: @escaping () -> Void = {},
        onWindowDidDeminiaturize: @escaping () -> Void = {}
    ) {
        self.store = store
        self.navigation = navigation
        self.updater = updater
        self.launchAtLogin = launchAtLogin
        self.onBeforeOpen = onBeforeOpen
        self.onWindowBecameKey = onWindowBecameKey
        self.onWindowDidDeminiaturize = onWindowDidDeminiaturize
        super.init()
    }

    public var isMainWindowActive: Bool {
        guard let win = window else { return false }
        return win.isVisible && !win.isMiniaturized
            && (win.isKeyWindow || (win.isMainWindow && NSApp?.isActive == true))
    }

    @discardableResult
    public func openWindow(activateApp: Bool = true) -> NSWindow {
        onBeforeOpen()
        store.setWorkbenchWindowVisible(true)
        if let win = window {
            if win.isMiniaturized {
                win.deminiaturize(nil)
            }
            win.makeKeyAndOrderFront(nil)
            win.makeFirstResponder(nil)
            if activateApp {
                NSApp?.activate(ignoringOtherApps: true)
            }
            store.send(.mainWindowActiveChanged(active: true))
            return win
        }

        let initialRect = lastWindowFrame ?? NSRect(x: 0, y: 0, width: 1180, height: 740)
        let win = NSWindow(
            contentRect: initialRect,
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        win.title = "Micro Input"
        win.isReleasedWhenClosed = false
        win.delegate = self

        let content = NSViewController()
        content.view = WorkbenchRootView(
            store: store, navigation: navigation, updater: updater, launchAtLogin: launchAtLogin)
        win.contentViewController = content
        controller = NSWindowController(window: win)
        win.minSize = NSSize(width: 820, height: 640)
        if let savedFrame = lastWindowFrame {
            win.setFrame(savedFrame, display: false)
        } else {
            win.setContentSize(NSSize(width: 1180, height: 740))
            win.center()
        }

        win.makeKeyAndOrderFront(nil)
        win.makeFirstResponder(nil)
        if activateApp {
            NSApp?.activate(ignoringOtherApps: true)
        }
        win.contentView?.layoutSubtreeIfNeeded()
        IsolatedStartupProbe.emitWorkbenchReadyOnce()
        store.send(.mainWindowActiveChanged(active: true))
        return win
    }

    public func closeAndReleaseWindow() {
        guard let win = window else {
            store.setWorkbenchWindowVisible(false)
            return
        }
        win.close()
        if window === win {
            tearDown(closingWindow: win)
        }
    }

    private func tearDown(closingWindow: NSWindow) {
        lastWindowFrame = closingWindow.frame
        closingWindow.delegate = nil
        closingWindow.contentViewController = nil
        closingWindow.contentView = nil
        controller?.window = nil
        controller = nil
        store.setWorkbenchWindowVisible(false)
        store.send(.mainWindowActiveChanged(active: false))
    }

    public func windowWillClose(_ notification: Notification) {
        guard let closingWindow = notification.object as? NSWindow,
            closingWindow === window
        else {
            return
        }
        tearDown(closingWindow: closingWindow)
    }

    public func windowDidBecomeKey(_ notification: Notification) {
        guard (notification.object as? NSWindow) === window else { return }
        onWindowBecameKey()
        store.send(.mainWindowActiveChanged(active: true))
    }

    public func windowDidResignKey(_ notification: Notification) {
        guard (notification.object as? NSWindow) === window else { return }
        store.send(.mainWindowActiveChanged(active: false))
    }

    public func windowDidMiniaturize(_ notification: Notification) {
        guard (notification.object as? NSWindow) === window else { return }
        store.send(.mainWindowActiveChanged(active: false))
    }

    public func windowDidDeminiaturize(_ notification: Notification) {
        guard (notification.object as? NSWindow) === window else { return }
        onWindowDidDeminiaturize()
        store.send(.mainWindowActiveChanged(active: true))
    }
}
