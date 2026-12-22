import AppKit
import Foundation
import SwiftUI

public enum ModelPickerHUDTransition: Equatable, Sendable {
    case shown
    case updated
    case hidden
    case unchanged
}

public enum ModelPickerHUDLayout {
    public static let cardWidth: CGFloat = 340
    public static let minCardHeight: CGFloat = 112
    public static let maxCardHeight: CGFloat = 360
    public static let maxVisibleModelRows: Int = 6
    public static let screenEdgeInset: CGFloat = 24
    public static let lowerThirdCenterFraction: CGFloat = 0.28

    public static func clampedIndex(_ index: Int, count: Int) -> Int {
        guard count > 0 else { return 0 }
        return min(max(0, index), count - 1)
    }

    public static func visibleModelWindow(
        models: [ModelHudRow],
        selectedIndex: Int,
        maxVisible: Int = maxVisibleModelRows
    ) -> [(offset: Int, row: ModelHudRow)] {
        guard !models.isEmpty, maxVisible > 0 else { return [] }
        let clamped = clampedIndex(selectedIndex, count: models.count)
        if models.count <= maxVisible {
            return models.enumerated().map { (offset: $0.offset, row: $0.element) }
        }
        let half = maxVisible / 2
        let maxStart = models.count - maxVisible
        let start = min(max(0, clamped - half), maxStart)
        let end = start + maxVisible
        return (start..<end).map { (offset: $0, row: models[$0]) }
    }

    public static func centeredLowerThirdFrame(
        size: NSSize,
        in visibleFrame: NSRect,
        inset: CGFloat = screenEdgeInset
    ) -> NSRect {
        let maxWidth = max(0, visibleFrame.width - inset * 2)
        let maxHeight = max(0, visibleFrame.height - inset * 2)
        let width = min(max(0, size.width), maxWidth)
        let height = min(max(0, size.height), maxHeight)

        let minX = visibleFrame.minX + inset
        let maxX = max(minX, visibleFrame.maxX - width - inset)
        let centeredX = visibleFrame.minX + floor((visibleFrame.width - width) * 0.5)
        let x = min(max(centeredX, minX), maxX)

        let minY = visibleFrame.minY + inset
        let maxY = max(minY, visibleFrame.maxY - height - inset)
        let targetCenterY = visibleFrame.minY + visibleFrame.height * lowerThirdCenterFraction
        let rawY = floor(targetCenterY - height * 0.5)
        let y = min(max(rawY, minY), maxY)

        return NSRect(x: x, y: y, width: width, height: height)
    }

    public static func agentMonogram(agentId: String, agentLabel: String) -> String {
        switch agentId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "antigravity":
            return "AG"
        case "codex":
            return "CX"
        case "rex":
            return "RX"
        case "cursor":
            return "CU"
        case "dsh", "dsh-desktop", "deepseek_harness", "deepseek-harness":
            return "DSH"
        default:
            let source = agentLabel.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                ? agentId.trimmingCharacters(in: .whitespacesAndNewlines)
                : agentLabel.trimmingCharacters(in: .whitespacesAndNewlines)
            let letters = source.filter { $0.isLetter || $0.isNumber }
            let prefix = String(letters.prefix(2)).uppercased()
            return prefix.isEmpty ? "AI" : prefix
        }
    }
}

public struct ModelPickerHUDCardView: View {
    public let projection: ModelEffortHudProjection
    public var locale: ResolvedLocale

    public init(projection: ModelEffortHudProjection, locale: ResolvedLocale = .zhHans) {
        self.projection = projection
        self.locale = locale
    }

    public var body: some View {
        let clampedModelIndex = ModelPickerHUDLayout.clampedIndex(
            projection.selectedModelIndex,
            count: projection.models.count
        )
        let clampedEffortIndex = ModelPickerHUDLayout.clampedIndex(
            projection.selectedEffortIndex,
            count: projection.efforts.count
        )
        let visibleRows = ModelPickerHUDLayout.visibleModelWindow(
            models: projection.models,
            selectedIndex: clampedModelIndex
        )
        let monogram = ModelPickerHUDLayout.agentMonogram(
            agentId: projection.agentId,
            agentLabel: projection.agentLabel
        )
        let agentTitle = projection.agentLabel.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? L10n.tr("模型选择", locale)
            : projection.agentLabel
        let capabilityText = projection.isAxFallback
            ? L10n.tr("AX 确认", locale)
            : L10n.tr("Enter 确认", locale)
        let cleanHint = projection.hintText.trimmingCharacters(in: .whitespacesAndNewlines)

        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                HStack(spacing: 6) {
                    Text(monogram)
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundStyle(UITheme.controlPrimaryText)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 2)
                        .background(
                            RoundedRectangle(cornerRadius: 5, style: .continuous)
                                .fill(UITheme.controlPrimaryFill)
                        )
                    Text(agentTitle)
                        .font(UITheme.captionMedium)
                        .foregroundStyle(UITheme.textPrimary)
                        .lineLimit(1)
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier(AccessibilityID.hudModelPickerAgentBadge)

                Spacer(minLength: 4)

                if projection.models.count > ModelPickerHUDLayout.maxVisibleModelRows {
                    Text("\(clampedModelIndex + 1)/\(projection.models.count)")
                        .font(UITheme.monoBadge)
                        .foregroundStyle(UITheme.textMuted)
                }

                HStack(spacing: 4) {
                    Image(systemName: projection.isAxFallback ? "hand.tap" : "return")
                        .font(.system(size: 9.5, weight: .semibold))
                        .foregroundStyle(UITheme.textSecondary)
                    Text(capabilityText)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(UITheme.textSecondary)
                        .lineLimit(1)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 3)
                .background(Capsule().fill(UITheme.subtleSurface))
                .overlay(Capsule().strokeBorder(UITheme.hairlineBorder, lineWidth: 1))
                .clipShape(Capsule())
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier(AccessibilityID.hudModelPickerFallbackHint)
                .accessibilityValue(projection.isAxFallback ? "ax_fallback" : "direct_rpc")
            }

            Rectangle()
                .fill(UITheme.rowDivider)
                .frame(height: 1)

            if visibleRows.isEmpty {
                Text(L10n.tr("暂无可选模型", locale))
                    .font(UITheme.caption)
                    .foregroundStyle(UITheme.textMuted)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 6)
            } else {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(visibleRows, id: \.offset) { item in
                        let isSelected = item.offset == clampedModelIndex
                        HStack(spacing: 8) {
                            Group {
                                if isSelected {
                                    Image(systemName: "chevron.right")
                                        .font(.system(size: 9.5, weight: .bold))
                                        .foregroundStyle(UITheme.controlPrimaryText)
                                } else if item.row.isCurrent {
                                    Circle()
                                        .fill(UITheme.textSecondary)
                                        .frame(width: 5, height: 5)
                                } else {
                                    Color.clear
                                }
                            }
                            .frame(width: 10, height: 10)
                            .accessibilityHidden(true)

                            Text(item.row.label.isEmpty ? item.row.id : item.row.label)
                                .font(.system(size: 13, weight: isSelected ? .semibold : .regular))
                                .foregroundStyle(isSelected ? UITheme.controlPrimaryText : UITheme.textPrimary)
                                .lineLimit(1)
                                .truncationMode(.tail)

                            Spacer(minLength: 4)

                            if item.row.isCurrent {
                                Text(L10n.tr("当前", locale))
                                    .font(.system(size: 10.5, weight: .medium))
                                    .foregroundStyle(
                                        isSelected
                                            ? UITheme.controlPrimaryText.opacity(0.82)
                                            : UITheme.textMuted
                                    )
                            }
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 6)
                        .background(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .fill(isSelected ? UITheme.controlPrimaryFill : Color.clear)
                        )
                        .accessibilityElement(children: .combine)
                        .accessibilityIdentifier(AccessibilityID.hudModelPickerRow(item.row.id))
                        .accessibilityAddTraits(isSelected ? .isSelected : [])
                    }
                }
            }

            if !projection.efforts.isEmpty {
                Rectangle()
                    .fill(UITheme.rowDivider)
                    .frame(height: 1)

                HStack(spacing: 6) {
                    Text(L10n.tr("推理力度", locale))
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(UITheme.textSecondary)
                        .fixedSize()

                    Spacer(minLength: 4)

                    HStack(spacing: 4) {
                        ForEach(Array(projection.efforts.enumerated()), id: \.offset) { idx, effort in
                            let isSelected = idx == clampedEffortIndex
                            Text(effort)
                                .font(.system(size: 11, weight: isSelected ? .semibold : .medium, design: .monospaced))
                                .foregroundStyle(isSelected ? UITheme.controlPrimaryText : UITheme.textSecondary)
                                .lineLimit(1)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 3)
                                .background(
                                    Capsule().fill(isSelected ? UITheme.controlPrimaryFill : UITheme.subtleSurface)
                                )
                                .overlay(
                                    Capsule().strokeBorder(
                                        isSelected ? UITheme.controlPrimaryFill : UITheme.hairlineBorder,
                                        lineWidth: 1
                                    )
                                )
                                .clipShape(Capsule())
                                .accessibilityElement(children: .combine)
                                .accessibilityIdentifier(AccessibilityID.hudModelPickerEffortChip(effort))
                                .accessibilityAddTraits(isSelected ? .isSelected : [])
                        }
                    }
                }
            }

            if !cleanHint.isEmpty {
                Text(cleanHint)
                    .font(.system(size: 11, weight: .regular))
                    .foregroundStyle(UITheme.textMuted)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(width: ModelPickerHUDLayout.cardWidth, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous)
                .fill(.regularMaterial)
                .overlay(
                    RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous)
                        .fill(UITheme.surface.opacity(0.82))
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous)
                .strokeBorder(UITheme.strongBorder, lineWidth: 1)
        )
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.hudModelPickerPanel)
    }
}

@MainActor
public final class NonActivatingModelPickerPanel: NSPanel {
    public override var canBecomeKey: Bool { false }
    public override var canBecomeMain: Bool { false }

    public init(contentRect: NSRect) {
        super.init(
            contentRect: contentRect,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        level = .floating
        ignoresMouseEvents = true
        hidesOnDeactivate = false
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        isMovable = false
        isMovableByWindowBackground = false
        isReleasedWhenClosed = false
        setAccessibilityIdentifier(AccessibilityID.hudModelPickerPanel)
    }
}

/// Manages the non-activating floating Model/Effort Picker HUD.
/// Lifecycle and auto-dismiss are driven 100% by Rust `HotSlice` `overlay.content`
/// transitions with zero Swift timers.
@MainActor
public final class ModelPickerHUDController {
    public private(set) var panel: NonActivatingModelPickerPanel?
    public private(set) var currentProjection: ModelEffortHudProjection?
    public private(set) var isVisible: Bool = false
    public private(set) var showCount: Int = 0
    public private(set) var updateCount: Int = 0
    public private(set) var hideCount: Int = 0

    public var hasActiveHostingView: Bool {
        hostingView != nil && panel?.contentView != nil
    }

    private var hostingView: NSHostingView<ModelPickerHUDCardView>?
    private var lastLocale: ResolvedLocale = .zhHans
    private let screenFrameProvider: @MainActor () -> NSRect
    private let presentPanelInWindowServer: Bool

    public convenience init() {
        self.init(
            screenFrameProvider: nil,
            presentPanelInWindowServer: true
        )
    }

    public init(
        screenFrameProvider: (@MainActor () -> NSRect)? = nil,
        presentPanelInWindowServer: Bool = true
    ) {
        self.screenFrameProvider = screenFrameProvider ?? {
            Self.activeScreenVisibleFrame()
        }
        self.presentPanelInWindowServer = presentPanelInWindowServer
    }

    deinit {
        if Thread.isMainThread {
            MainActor.assumeIsolated {
                panel?.orderOut(nil)
                panel?.contentView = nil
                hostingView = nil
                panel = nil
            }
        }
    }

    public static func activeScreenVisibleFrame() -> NSRect {
        let cursor = NSEvent.mouseLocation
        if let underCursor = NSScreen.screens.first(where: { $0.frame.contains(cursor) }) {
            return underCursor.visibleFrame
        }
        if let main = NSScreen.main {
            return main.visibleFrame
        }
        return NSScreen.screens.first?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
    }

    @discardableResult
    public func sync(
        content: ActiveHudContent,
        locale: ResolvedLocale = .zhHans
    ) -> ModelPickerHUDTransition {
        switch content {
        case .modelEffortPicker(let projection):
            return presentOrUpdate(projection, locale: locale)
        case .hidden, .suppressedByActiveWorkbench, .passiveToast, .interactiveCheatSheet:
            return hide()
        }
    }

    @discardableResult
    public func hide() -> ModelPickerHUDTransition {
        let wasVisible = isVisible
        panel?.orderOut(nil)
        panel?.contentView = nil
        hostingView = nil
        currentProjection = nil
        isVisible = false
        if wasVisible {
            hideCount += 1
            return .hidden
        }
        return .unchanged
    }

    private func presentOrUpdate(
        _ projection: ModelEffortHudProjection,
        locale: ResolvedLocale
    ) -> ModelPickerHUDTransition {
        if isVisible, currentProjection == projection, lastLocale == locale, hostingView != nil {
            return .unchanged
        }

        let cardView = ModelPickerHUDCardView(projection: projection, locale: locale)
        let wasVisible = isVisible
        currentProjection = projection
        lastLocale = locale

        let targetHost: NSHostingView<ModelPickerHUDCardView>
        if let existingHost = hostingView, wasVisible {
            existingHost.rootView = cardView
            targetHost = existingHost
        } else {
            let freshHost = NSHostingView(rootView: cardView)
            freshHost.frame = NSRect(x: 0, y: 0, width: ModelPickerHUDLayout.cardWidth, height: 10)
            hostingView = freshHost
            targetHost = freshHost
        }

        targetHost.layoutSubtreeIfNeeded()
        let fitted = targetHost.fittingSize
        let measuredSize = NSSize(
            width: ModelPickerHUDLayout.cardWidth,
            height: min(
                max(ceil(fitted.height), ModelPickerHUDLayout.minCardHeight),
                ModelPickerHUDLayout.maxCardHeight
            )
        )
        let frame = ModelPickerHUDLayout.centeredLowerThirdFrame(
            size: measuredSize,
            in: screenFrameProvider()
        )
        targetHost.frame = NSRect(origin: .zero, size: frame.size)

        let targetPanel = panel ?? NonActivatingModelPickerPanel(contentRect: frame)
        panel = targetPanel
        if targetPanel.contentView !== targetHost {
            targetPanel.contentView = targetHost
        }
        if !wasVisible || abs(targetPanel.frame.height - frame.height) > 0.5
            || abs(targetPanel.frame.origin.x - frame.origin.x) > 0.5
            || abs(targetPanel.frame.origin.y - frame.origin.y) > 0.5
        {
            targetPanel.setFrame(frame, display: true)
            targetPanel.invalidateShadow()
        }

        isVisible = true
        if !wasVisible {
            showCount += 1
            if presentPanelInWindowServer {
                targetPanel.orderFrontRegardless()
            }
            return .shown
        } else {
            updateCount += 1
            return .updated
        }
    }
}
