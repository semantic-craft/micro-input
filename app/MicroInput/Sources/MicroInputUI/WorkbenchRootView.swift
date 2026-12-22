import AppKit
import SwiftUI

public struct WorkbenchRootView: View {
    let store: CoreStore
    private let injectedNavigation: WorkbenchNavigationModel?
    private let injectedUpdater: SoftwareUpdateController?
    private let injectedLaunchAtLogin: LaunchAtLoginController?
    @State private var fallbackNavigation: WorkbenchNavigationModel?
    @State private var fallbackUpdater: SoftwareUpdateController?
    @State private var fallbackLaunchAtLogin: LaunchAtLoginController?

    @MainActor
    public init(
        store: CoreStore,
        navigation: WorkbenchNavigationModel? = nil,
        updater: SoftwareUpdateController? = nil,
        launchAtLogin: LaunchAtLoginController? = nil
    ) {
        self.store = store
        self.injectedNavigation = navigation
        self.injectedUpdater = updater
        self.injectedLaunchAtLogin = launchAtLogin
        self._fallbackNavigation = State(initialValue: navigation == nil ? WorkbenchNavigationModel() : nil)
        self._fallbackUpdater = State(initialValue: updater == nil ? SoftwareUpdateController() : nil)
        self._fallbackLaunchAtLogin = State(initialValue: launchAtLogin == nil ? LaunchAtLoginController() : nil)
    }

    public var body: some View {
        let navigation = injectedNavigation ?? fallbackNavigation ?? WorkbenchNavigationModel()
        let updater = injectedUpdater ?? fallbackUpdater ?? SoftwareUpdateController()
        let launchAtLogin = injectedLaunchAtLogin ?? fallbackLaunchAtLogin ?? LaunchAtLoginController()
        let overlay = store.overlay
        let modal = store.activeModal
        ZStack {
            ClassicWorkbenchView(
                store: store,
                navigation: navigation,
                updater: updater,
                launchAtLogin: launchAtLogin
            )
            .background(StagedPresetImportPresenter(store: store))

            if overlay.cheatSheetVisible, let cs = overlay.cheatSheet {
                CheatSheetOverlayView(store: store, sheet: cs)
            }
        }
        .frame(minWidth: 820, minHeight: 640)
        .sheet(
            item: Binding(
                get: { modal },
                set: { newVal in
                    if newVal == nil {
                        store.send(.editor(.closeModal))
                    }
                }
            )
        ) { activeModal in
            ActiveModalSheetView(store: store, modal: activeModal)
        }
    }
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

private struct StagedPresetImportPresenter: View {
    let store: CoreStore

    var body: some View {
        Color.clear
            .frame(width: 0, height: 0)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .sheet(
                item: Binding(
                    get: { store.statusMenu.pendingImport },
                    set: { newVal in
                        if newVal == nil {
                            store.send(.statusMenu(.cancelStagedPresetImport))
                        }
                    }
                )
            ) { preview in
                StagedPresetImportSheet(store: store, preview: preview)
            }
    }
}

private struct StagedPresetImportSheet: View {
    let store: CoreStore
    let preview: PendingPresetImportModel

    private var scopeTitle: String {
        switch preview.scope {
        case "profile":
            return store.tr("单个应用方案")
        case "layer":
            return store.tr("单个按键层")
        default:
            return store.tr("整份本地文档")
        }
    }

    private var countsSummary: String {
        if store.locale == .en {
            return "\(preview.profileCount) profile(s) · \(preview.layerCount) layer(s) · \(preview.actionCount) action(s)"
        }
        return "\(preview.profileCount) 个方案 · \(preview.layerCount) 个层 · \(preview.actionCount) 个动作"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(store.tr("确认导入预设预览"))
                    .font(UITheme.heading)
                    .foregroundStyle(UITheme.textPrimary)
                Spacer()
                Button {
                    store.send(.statusMenu(.cancelStagedPresetImport))
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            SettingsCard {
                SettingsRow(store.tr("预设名称"), showsDivider: true) {
                    Text(preview.name)
                        .font(UITheme.bodySemibold)
                        .foregroundStyle(UITheme.textPrimary)
                }
                SettingsRow(store.tr("导入来源范围"), subtitle: countsSummary, showsDivider: true) {
                    Text(scopeTitle)
                        .font(UITheme.monoBadge)
                        .foregroundStyle(UITheme.textSecondary)
                }
                SettingsRow(
                    store.tr("覆盖与权限提醒"),
                    subtitle: store.tr("确认导入将替换当前本地草稿，不会自动写入键盘硬件或启用命令执行。"),
                    showsDivider: preview.containsCompleteArchive
                )
                if preview.containsCompleteArchive {
                    SettingsRow(
                        store.tr("完整归档来源提示"),
                        subtitle: store.tr("该预设文件内包含完整源文档归档，请仅导入来自可信来源的预设文件。")
                    )
                }
            }

            HStack(spacing: 8) {
                Spacer()
                Button(store.tr("取消")) {
                    store.send(.statusMenu(.cancelStagedPresetImport))
                }
                .surfaceButton(.ghost)
                .accessibilityIdentifier(AccessibilityID.modalCancel)
                Button(store.tr("确认导入草稿")) {
                    store.send(.statusMenu(.confirmStagedPresetImport))
                }
                .surfaceButton(.primary)
                .accessibilityIdentifier(AccessibilityID.modalConfirm)
            }
        }
        .padding(20)
        .frame(width: 540)
        .background(UITheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalStagedImport)
    }
}

public enum CheatSheetSpatialCell: Equatable, Identifiable {
    case rotaryEncoder(ccw: CheatSheetCellModel?, cw: CheatSheetCellModel?, press: CheatSheetCellModel?)
    case joystick(north: CheatSheetCellModel?, west: CheatSheetCellModel?, south: CheatSheetCellModel?, east: CheatSheetCellModel?)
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
            .statusCluster(profileName: sheet.profileName, routingSummary: sheet.routingSummary),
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

struct CheatSheetOverlayView: View {
    let store: CoreStore
    let sheet: CheatSheetModel

    private let unitWidth: CGFloat = 164
    private let unitHeight: CGFloat = 104
    private let gridSpacing: CGFloat = 10

    var body: some View {
        let locale = store.locale
        let layout = CheatSheetSpatialLayout(sheet: sheet)
        let chassisWidth = unitWidth * 4 + gridSpacing * 3 + 28
        ZStack {
            Color.black.opacity(0.28)
                .ignoresSafeArea()
                .contentShape(Rectangle())
                .onTapGesture {
                    store.send(.overlay(.closeCheatSheet))
                }

            VStack(alignment: .leading, spacing: 16) {
                HStack(alignment: .center, spacing: 12) {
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
                    VStack(alignment: .leading, spacing: 3) {
                        Text("\(DesktopAgent.displayName(sheet.profileName, locale: locale)) · \(store.tr("按键速查"))")
                            .font(.system(size: 18, weight: .semibold))
                            .foregroundStyle(UITheme.textPrimary)
                        Text(subtitle)
                            .font(UITheme.caption)
                            .foregroundStyle(UITheme.textSecondary)
                    }
                    Spacer()
                    Text("ESC")
                        .font(UITheme.monoBadge)
                        .foregroundStyle(UITheme.textMuted)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(UITheme.subtleSurface))
                        .overlay(RoundedRectangle(cornerRadius: 6, style: .continuous).stroke(UITheme.hairlineBorder, lineWidth: 1))

                    Button {
                        store.send(.overlay(.closeCheatSheet))
                    } label: {
                        Image(systemName: "xmark")
                    }
                    .surfaceButton(.icon)
                    .keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier(AccessibilityID.overlayCheatsheetClose)
                }
                .frame(width: chassisWidth)

                VStack(spacing: gridSpacing) {
                    ForEach(Array(layout.rows.enumerated()), id: \.offset) { _, row in
                        HStack(spacing: gridSpacing) {
                            ForEach(row) { item in
                                spatialCellView(item)
                            }
                        }
                    }
                }
                .padding(14)
                .background(
                    RoundedRectangle(cornerRadius: 20, style: .continuous)
                        .fill(UITheme.subtleSurface)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 20, style: .continuous)
                        .stroke(UITheme.hairlineBorder, lineWidth: 1)
                )
            }
            .padding(22)
            .background(
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .fill(UITheme.surface)
                    .shadow(color: Color.black.opacity(0.14), radius: 24, x: 0, y: 10)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .stroke(UITheme.hairlineBorder, lineWidth: 1)
            )
        }
        .onExitCommand {
            store.send(.overlay(.closeCheatSheet))
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.overlayCheatsheet)
    }

    @ViewBuilder
    private func spatialCellView(_ item: CheatSheetSpatialCell) -> some View {
        switch item {
        case .rotaryEncoder(let ccw, let cw, let press):
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 6) {
                    Image(systemName: "dial.low")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(UITheme.textSecondary)
                    Text(store.tr("无极旋钮"))
                        .font(UITheme.micro)
                        .foregroundStyle(UITheme.textSecondary)
                    Spacer()
                }
                compactSubBindingRow(prefix: "↺", label: ccw?.label)
                compactSubBindingRow(prefix: "↻", label: cw?.label)
                compactSubBindingRow(prefix: "⏺", label: press?.label)
            }
            .padding(10)
            .frame(width: unitWidth, height: unitHeight, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(UITheme.surface))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(UITheme.strongBorder, lineWidth: 1))

        case .joystick(let north, let west, let south, let east):
            let isHwMode = sheet.joystickMode != "logical_sectors" && sheet.joystickMode != "source"
            VStack(alignment: .leading, spacing: isHwMode ? 5 : 3) {
                HStack(spacing: 5) {
                    Image(systemName: isHwMode ? "cursorarrow.motionlines" : "dpad")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(UITheme.textSecondary)
                    Text(isHwMode ? (north?.controlName ?? store.tr("硬件摇杆")) : store.tr("四向摇杆"))
                        .font(UITheme.micro)
                        .foregroundStyle(UITheme.textSecondary)
                        .lineLimit(1)
                    Spacer()
                }
                if isHwMode {
                    Text(north?.shortLabel ?? store.tr("鼠标指针"))
                        .font(.system(size: 12.5, weight: .medium))
                        .foregroundStyle(UITheme.textPrimary)
                        .lineLimit(1)
                    compactSubBindingRow(prefix: "→", label: east?.label)
                } else {
                    compactSubBindingRow(prefix: "↑", label: north?.label)
                    compactSubBindingRow(prefix: "↓", label: south?.label)
                    compactSubBindingRow(prefix: "←", label: west?.label)
                    compactSubBindingRow(prefix: "→", label: east?.label)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .frame(width: unitWidth, height: unitHeight, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(UITheme.surface))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(UITheme.strongBorder, lineWidth: 1))

        case .key(let cell, let bindingId, let fallbackName, let spanCols):
            let cellWidth = spanCols == 2 ? (unitWidth * 2 + gridSpacing) : unitWidth
            let title = (cell?.label.isEmpty == false) ? cell!.label : store.tr("未绑定")
            let isAvailable = cell?.available ?? false
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 4) {
                    Text(bindingId)
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundStyle(UITheme.textMuted)
                    Spacer(minLength: 4)
                    Text(cell?.controlName ?? store.tr(fallbackName))
                        .font(.system(size: 11, weight: .regular))
                        .foregroundStyle(UITheme.textSecondary)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
                Text(title)
                    .font(.system(size: 13.5, weight: isAvailable ? .medium : .regular))
                    .foregroundStyle(isAvailable ? UITheme.textPrimary : UITheme.textMuted)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(10)
            .frame(width: cellWidth, height: unitHeight, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(UITheme.surface))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(UITheme.hairlineBorder, lineWidth: 1))

        case .statusCluster(let profileName, _):
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 5) {
                    ForEach(0..<3, id: \.self) { _ in
                        Circle()
                            .fill(UITheme.textPrimary)
                            .frame(width: 5, height: 5)
                    }
                    Spacer()
                    Text("4×4")
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundStyle(UITheme.textMuted)
                }
                Spacer(minLength: 0)
                Text(DesktopAgent.displayName(profileName, locale: store.locale))
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(UITheme.textPrimary)
                    .lineLimit(1)
                Text(store.tr("物理坐标对齐"))
                    .font(.system(size: 11.5))
                    .foregroundStyle(UITheme.textSecondary)
            }
            .padding(10)
            .frame(width: unitWidth, height: unitHeight, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(UITheme.mutedSurface.opacity(0.65)))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).stroke(UITheme.hairlineBorder, lineWidth: 1))
        }
    }

    private func compactSubBindingRow(prefix: String, label: String?) -> some View {
        let display = (label?.isEmpty == false) ? label! : "—"
        return HStack(spacing: 4) {
            Text(prefix)
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .foregroundStyle(UITheme.textMuted)
            Text(display)
                .font(.system(size: 11.5, weight: .medium))
                .foregroundStyle((label?.isEmpty == false) ? UITheme.textPrimary : UITheme.textMuted)
                .lineLimit(1)
            Spacer(minLength: 0)
        }
    }
}

public struct PopoverMiniCheatSheetView: View {
    public let sheet: CheatSheetModel
    public let locale: ResolvedLocale

    private let unitWidth: CGFloat = 72
    private let unitHeight: CGFloat = 56
    private let gridSpacing: CGFloat = 5

    public init(sheet: CheatSheetModel, locale: ResolvedLocale = .zhHans) {
        self.sheet = sheet
        self.locale = locale
    }

    public var body: some View {
        let layout = CheatSheetSpatialLayout(sheet: sheet)
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Text(L10n.tr("按键速查", locale))
                    .font(UITheme.micro)
                    .foregroundStyle(UITheme.textSecondary)
                Spacer(minLength: 4)
                Text("\(DesktopAgent.displayName(sheet.profileName, locale: locale)) · 4×4")
                    .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                    .foregroundStyle(UITheme.textMuted)
                    .lineLimit(1)
            }

            VStack(spacing: gridSpacing) {
                ForEach(Array(layout.rows.enumerated()), id: \.offset) { _, row in
                    HStack(spacing: gridSpacing) {
                        ForEach(row) { item in
                            miniSpatialCell(item)
                        }
                    }
                }
            }
            .padding(8)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(UITheme.subtleSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .stroke(UITheme.hairlineBorder, lineWidth: 1)
            )
        }
    }

    @ViewBuilder
    private func miniSpatialCell(_ item: CheatSheetSpatialCell) -> some View {
        switch item {
        case .rotaryEncoder(let ccw, let cw, let press):
            VStack(alignment: .leading, spacing: 1.5) {
                HStack(spacing: 3) {
                    Image(systemName: "dial.low")
                        .font(.system(size: 8.5, weight: .semibold))
                        .foregroundStyle(UITheme.textMuted)
                    Text(L10n.tr("旋钮", locale))
                        .font(.system(size: 8.5, weight: .medium))
                        .foregroundStyle(UITheme.textSecondary)
                    Spacer(minLength: 0)
                }
                miniRotaryRow(prefix: "↺", cell: ccw)
                miniRotaryRow(prefix: "↻", cell: cw)
                miniRotaryRow(prefix: "⏺", cell: press)
            }
            .padding(.horizontal, 5)
            .padding(.vertical, 3.5)
            .frame(width: unitWidth, height: unitHeight, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).fill(UITheme.surface))
            .overlay(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).stroke(UITheme.strongBorder, lineWidth: 1))

        case .joystick(let north, let west, let south, let east):
            let isHwMode = sheet.joystickMode != "logical_sectors" && sheet.joystickMode != "source"
            Group {
                if isHwMode {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(north?.shortLabel ?? L10n.tr("鼠标指针", locale))
                            .font(.system(size: 9.5, weight: .semibold))
                            .foregroundStyle(UITheme.textPrimary)
                            .lineLimit(1)
                        miniRotaryRow(prefix: "→", cell: east)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, 5)
                    .padding(.vertical, 4)
                    .frame(width: unitWidth, height: unitHeight, alignment: .topLeading)
                } else {
                    VStack(spacing: 2) {
                        HStack(spacing: 2) {
                            miniJoystickQuadrant(arrow: "↑", cell: north)
                            miniJoystickQuadrant(arrow: "↓", cell: south)
                        }
                        HStack(spacing: 2) {
                            miniJoystickQuadrant(arrow: "←", cell: west)
                            miniJoystickQuadrant(arrow: "→", cell: east)
                        }
                    }
                    .padding(3)
                    .frame(width: unitWidth, height: unitHeight)
                }
            }
            .background(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).fill(UITheme.surface))
            .overlay(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).stroke(UITheme.strongBorder, lineWidth: 1))

        case .key(let cell, let bindingId, _, let spanCols):
            let cellWidth = spanCols == 2 ? (unitWidth * 2 + gridSpacing) : unitWidth
            let isAvailable = cell?.available ?? false
            let unbound = L10n.tr("未绑定", locale)
            let title = (cell?.shortLabel.isEmpty == false) ? cell!.shortLabel : unbound
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 3) {
                    Text(bindingId)
                        .font(.system(size: 9, weight: .medium, design: .monospaced))
                        .foregroundStyle(UITheme.textMuted)
                    if spanCols == 2 {
                        Spacer(minLength: 2)
                        Text("2U")
                            .font(.system(size: 8.5, weight: .medium, design: .monospaced))
                            .foregroundStyle(UITheme.textMuted)
                    }
                }
                Spacer(minLength: 0)
                Text(title)
                    .font(.system(size: 10.5, weight: isAvailable ? .medium : .regular))
                    .foregroundStyle(isAvailable ? UITheme.textPrimary : UITheme.textMuted)
                    .lineLimit(2)
                    .lineSpacing(0)
                    .minimumScaleFactor(0.82)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 6)
            .padding(.vertical, 5)
            .frame(width: cellWidth, height: unitHeight, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).fill(UITheme.surface))
            .overlay(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).stroke(UITheme.hairlineBorder, lineWidth: 1))
            .help(cell?.label ?? unbound)

        case .statusCluster(let profileName, _):
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 3.5) {
                    ForEach(0..<3, id: \.self) { _ in
                        Circle()
                            .fill(UITheme.textPrimary)
                            .frame(width: 4, height: 4)
                    }
                    Spacer(minLength: 2)
                    Text("4×4")
                        .font(.system(size: 8.5, weight: .medium, design: .monospaced))
                        .foregroundStyle(UITheme.textMuted)
                }
                Spacer(minLength: 0)
                Text(DesktopAgent.displayName(profileName, locale: locale))
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(UITheme.textPrimary)
                    .lineLimit(2)
                    .minimumScaleFactor(0.82)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 6)
            .padding(.vertical, 5)
            .frame(width: unitWidth, height: unitHeight, alignment: .topLeading)
            .background(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).fill(UITheme.mutedSurface.opacity(0.65)))
            .overlay(RoundedRectangle(cornerRadius: UITheme.Radius.keycapInner, style: .continuous).stroke(UITheme.hairlineBorder, lineWidth: 1))
        }
    }

    private func miniRotaryRow(prefix: String, cell: CheatSheetCellModel?) -> some View {
        let isAvailable = cell?.available ?? false
        let text = (isAvailable && cell?.shortLabel.isEmpty == false) ? cell!.shortLabel : "—"
        return HStack(spacing: 2.5) {
            Text(prefix)
                .font(.system(size: 8.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(UITheme.textMuted)
            Text(text)
                .font(.system(size: 9, weight: .medium))
                .foregroundStyle(isAvailable ? UITheme.textPrimary : UITheme.textMuted)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
            Spacer(minLength: 0)
        }
        .help(cell?.label ?? L10n.tr("未绑定", locale))
    }

    private func miniJoystickQuadrant(arrow: String, cell: CheatSheetCellModel?) -> some View {
        let isAvailable = cell?.available ?? false
        let text = (isAvailable && cell?.shortLabel.isEmpty == false) ? cell!.shortLabel : "—"
        return HStack(alignment: .top, spacing: 1.5) {
            Text(arrow)
                .font(.system(size: 8, weight: .semibold, design: .monospaced))
                .foregroundStyle(UITheme.textMuted)
            Text(text)
                .font(.system(size: 8, weight: .medium))
                .foregroundStyle(isAvailable ? UITheme.textPrimary : UITheme.textMuted)
                .lineLimit(2)
                .lineSpacing(-1)
                .minimumScaleFactor(0.75)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 2)
        .padding(.vertical, 1.5)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(RoundedRectangle(cornerRadius: 4, style: .continuous).fill(UITheme.subtleSurface.opacity(0.7)))
        .help(cell?.label ?? L10n.tr("未绑定", locale))
    }
}

struct HardwarePowerStatusCapsule: View {
    let badge: PowerStatusBadgeModel

    var body: some View {
        HStack(spacing: 6) {
            if badge.isCharging == true || badge.usbHostHold {
                Circle()
                    .fill(UITheme.statusSuccess)
                    .frame(width: 6, height: 6)
            } else {
                Image(systemName: badge.linePowered ? "cable.connector" : "battery.75")
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(UITheme.textSecondary)
            }
            Text(badge.summaryLabel)
                .font(UITheme.micro)
                .foregroundStyle(UITheme.textPrimary)
                .lineLimit(1)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 5)
        .background(Capsule().fill(UITheme.subtleSurface))
        .overlay(Capsule().stroke(UITheme.hairlineBorder, lineWidth: 1))
        .fixedSize()
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier(AccessibilityID.headerHardwarePowerCapsule)
        .accessibilityValue(badge.summaryLabel)
    }
}

struct CandidateDevicePickerPill: View {
    let candidates: [CandidateDeviceModel]
    var locale: ResolvedLocale = .zhHans
    let onSelect: (String) -> Void

    var body: some View {
        let options = candidates.map { dev in
            let roleTag = dev.isConnected
                ? L10n.tr("已连接", locale)
                : (dev.isPreferred ? L10n.tr("上次优先", locale) : L10n.tr("可用", locale))
            let subtitle = dev.serialNumber.map { "SN \($0) · \(roleTag)" } ?? roleTag
            return SelectOption(
                value: dev.selectorKey,
                title: dev.displayLabel.isEmpty ? dev.product : dev.displayLabel,
                subtitle: subtitle
            )
        }
        let current = candidates.first(where: { $0.isConnected })?.selectorKey
            ?? candidates.first(where: { $0.isPreferred })?.selectorKey
            ?? candidates.first?.selectorKey
            ?? ""
        SelectDropdown(
            options: options,
            selection: current,
            minTriggerWidth: 112,
            onSelect: onSelect
        )
        .accessibilityIdentifier(AccessibilityID.headerCandidateDevicePicker)
    }
}

struct StatusMenuHardwareStrip: View {
    let powerStatus: PowerStatusBadgeModel?
    let candidates: [CandidateDeviceModel]
    var locale: ResolvedLocale = .zhHans
    let onSelect: (String) -> Void

    var body: some View {
        if powerStatus != nil || candidates.count > 1 {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 6) {
                    stripItems
                    Spacer(minLength: 0)
                }
                VStack(alignment: .leading, spacing: 6) {
                    stripItems
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier(AccessibilityID.popoverHardwareStrip)
        }
    }

    @ViewBuilder
    private var stripItems: some View {
        if let powerStatus {
            HardwarePowerStatusCapsule(badge: powerStatus)
        }
        if candidates.count > 1 {
            CandidateDevicePickerPill(candidates: candidates, locale: locale, onSelect: onSelect)
        }
    }
}

struct SessionTitleRow: View {
    let slotIndex: Int
    let title: String
    let sessionSlot: SessionSlotModel?
    let isSelected: Bool
    var locale: ResolvedLocale = .zhHans
    var onSelect: () -> Void

    var body: some View {
        let detailText = sessionSlot?.statusDetail?.isEmpty == false ? sessionSlot?.statusDetail : nil
        Button(action: onSelect) {
            HStack(alignment: .top, spacing: 12) {
                Text("\(slotIndex + 1)")
                    .font(UITheme.bodySemibold)
                    .foregroundStyle(isSelected ? UITheme.textPrimary : UITheme.textSecondary)
                    .frame(width: 28, height: 28)
                    .background(UITheme.subtleSurface, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(UITheme.body)
                        .foregroundStyle(UITheme.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    if let detailText {
                        Text(detailText)
                            .font(UITheme.micro)
                            .foregroundStyle(UITheme.sessionDetailColor(for: sessionSlot?.kind))
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 4)
                SessionKeyStatusView(sessionSlot: sessionSlot, locale: locale)
                    .font(UITheme.caption)
                    .fixedSize()
                    .padding(.top, 4)
            }
            .padding(12)
            .background(isSelected ? UITheme.accentSoft : Color.clear, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .help(detailText ?? "")
        .accessibilityHint(detailText ?? "")
        .accessibilityIdentifier(AccessibilityID.sessionsRow(slotIndex))
        .accessibilityLabel(locale == .en
            ? "Session \(slotIndex + 1), \(title), \(SessionKeyStatusView.label(for: sessionSlot, locale: locale))"
            : "会话 \(slotIndex + 1)，\(title)，\(SessionKeyStatusView.label(for: sessionSlot, locale: locale))")
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

struct SessionKeycapContent: View {
    let slotIndex: Int
    let sessionSlot: SessionSlotModel?
    let showLabels: Bool
    var locale: ResolvedLocale = .zhHans

    var body: some View {
        VStack(spacing: 6) {
            Text("\(slotIndex + 1)")
                .font(UITheme.heading)
                .foregroundStyle(UITheme.textPrimary)
            if showLabels {
                SessionKeyStatusView(sessionSlot: sessionSlot, locale: locale)
                    .font(UITheme.caption)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct SessionKeyStatusView: View {
    let sessionSlot: SessionSlotModel?
    var locale: ResolvedLocale = .zhHans

    nonisolated static func label(for slot: SessionSlotModel?, locale: ResolvedLocale = .zhHans) -> String {
        guard let slot else { return L10n.tr("未分配", locale) }
        if slot.title.isEmpty && !slot.hasAssignedPlace { return L10n.tr("未分配", locale) }
        switch slot.kind {
        case "Working": return L10n.tr("进行中", locale)
        case "BlueDotCompleted": return L10n.tr("已完成", locale)
        case "NeedsAttention": return L10n.tr("待回应", locale)
        case "Error": return L10n.tr("执行异常", locale)
        case "Idle": return L10n.tr("就绪", locale)
        default: return L10n.tr("状态未知", locale)
        }
    }

    var body: some View {
        Text(Self.label(for: sessionSlot, locale: locale))
            .foregroundStyle(sessionSlot?.isUnreadBlueDot == true ? UITheme.textPrimary : UITheme.textSecondary)
    }
}

/// Manages lazy creation and full SwiftUI/AppKit teardown of the main workbench
/// window so silent menu-bar boot and post-close residency do not pin
/// NSHostingController, CoreAnimation layers, or Metal textures in memory.
@MainActor
public final class WorkbenchWindowHost: NSObject, NSWindowDelegate {
    private let store: CoreStore
    private let navigation: WorkbenchNavigationModel
    private let updater: SoftwareUpdateController
    private let launchAtLogin: LaunchAtLoginController
    private let onBeforeOpen: () -> Void
    private let onWindowBecameKey: () -> Void
    private let onWindowDidDeminiaturize: () -> Void

    public private(set) var window: NSWindow?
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
        return win.isVisible && !win.isMiniaturized && (win.isKeyWindow || (win.isMainWindow && NSApp?.isActive == true))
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

        let hosting = NSHostingController(
            rootView: WorkbenchRootView(
                store: store,
                navigation: navigation,
                updater: updater,
                launchAtLogin: launchAtLogin
            )
            .onAppear {
                IsolatedStartupProbe.emitWorkbenchReadyOnce()
            }
        )
        hosting.sizingOptions = []
        win.contentViewController = hosting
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
        self.window = win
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
        window = nil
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
