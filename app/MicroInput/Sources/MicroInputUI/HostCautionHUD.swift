import AppKit
import Foundation
import SwiftUI

public struct HostCautionHUDPayload: Equatable, Sendable {
    public let profileName: String
    public let message: String

    public init(profileName: String, message: String) {
        self.profileName = profileName
        self.message = message
    }
}

public enum HostCautionHUDTransition: Equatable, Sendable {
    case show(HostCautionHUDPayload)
    case hide
    case none
}

public struct HostCautionHUDPolicy: Equatable, Sendable {
    public private(set) var lastObservedNotice: String?
    public private(set) var isVisible: Bool

    public init(initialNotice: String? = nil) {
        self.lastObservedNotice = Self.normalized(initialNotice)
        self.isVisible = false
    }

    public static func normalized(_ notice: String?) -> String? {
        guard let trimmed = notice?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
            return nil
        }
        return trimmed
    }

    public mutating func update(
        notice: String?,
        profileName: String,
        isMainWindowActive: Bool,
        isPopoverShown: Bool
    ) -> HostCautionHUDTransition {
        let normalizedNotice = Self.normalized(notice)
        let previousNotice = lastObservedNotice
        lastObservedNotice = normalizedNotice

        guard let message = normalizedNotice else {
            if isVisible {
                isVisible = false
                return .hide
            }
            return .none
        }

        if isMainWindowActive || isPopoverShown {
            if isVisible {
                isVisible = false
                return .hide
            }
            return .none
        }

        if previousNotice == message {
            return .none
        }

        isVisible = true
        let cleanProfile = profileName.trimmingCharacters(in: .whitespacesAndNewlines)
        return .show(HostCautionHUDPayload(profileName: cleanProfile, message: message))
    }

    public mutating func dismiss() -> HostCautionHUDTransition {
        guard isVisible else { return .none }
        isVisible = false
        return .hide
    }
}

public enum HostCautionHUDLayout {
    public static let topRightInset: CGFloat = 20
    public static let cardWidth: CGFloat = 320
    public static let minCardHeight: CGFloat = 56
    public static let maxCardHeight: CGFloat = 220

    public static func topRightFrame(
        size: NSSize,
        in visibleFrame: NSRect,
        inset: CGFloat = topRightInset
    ) -> NSRect {
        let maxWidth = max(0, visibleFrame.width - inset * 2)
        let maxHeight = max(0, visibleFrame.height - inset * 2)
        let width = min(max(0, size.width), maxWidth)
        let height = min(max(0, size.height), maxHeight)
        let x = max(visibleFrame.minX, visibleFrame.maxX - width - inset)
        let y = max(visibleFrame.minY, visibleFrame.maxY - height - inset)
        return NSRect(x: x, y: y, width: width, height: height)
    }
}

public struct HostCautionToastCardView: View {
    public let payload: HostCautionHUDPayload

    public init(payload: HostCautionHUDPayload) {
        self.payload = payload
    }

    public var body: some View {
        HStack(alignment: .top, spacing: 10) {
            ZStack {
                Circle()
                    .fill(UITheme.statusWarningText.opacity(0.14))
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundStyle(UITheme.statusWarningText)
            }
            .frame(width: 26, height: 26)
            .accessibilityHidden(true)

            VStack(alignment: .leading, spacing: 3) {
                if !payload.profileName.isEmpty {
                    Text(payload.profileName)
                        .font(UITheme.micro)
                        .foregroundStyle(UITheme.textSecondary)
                        .lineLimit(1)
                }
                Text(payload.message)
                    .font(UITheme.captionMedium)
                    .foregroundStyle(UITheme.textPrimary)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineLimit(4)
            }
            .frame(maxWidth: .infinity, minHeight: 26, alignment: .leading)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(width: HostCautionHUDLayout.cardWidth, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous)
                .fill(.regularMaterial)
                .overlay(
                    RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous)
                        .fill(UITheme.surface.opacity(0.76))
                )
        )
        .clipShape(RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: UITheme.Radius.panelOuter, style: .continuous)
                .strokeBorder(UITheme.strongBorder, lineWidth: 1)
        )
    }
}

@MainActor
public final class NonActivatingCautionPanel: NSPanel {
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
    }
}

@MainActor
public final class HostCautionHUDController {
    public typealias AutoHideScheduler = @MainActor (_ delay: TimeInterval, _ workItem: DispatchWorkItem) -> Void

    nonisolated public static let defaultAutoHideDelay: TimeInterval = 2.5
    public static let defaultAutoHideScheduler: AutoHideScheduler = { delay, workItem in
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: workItem)
    }

    public private(set) var policy: HostCautionHUDPolicy
    public private(set) var panel: NonActivatingCautionPanel?
    public private(set) var lastPresentedPayload: HostCautionHUDPayload?
    public private(set) var presentCount: Int = 0
    public private(set) var hideCount: Int = 0
    public var hasPendingAutoHide: Bool { autoHideWorkItem != nil }

    private let autoHideDelay: TimeInterval
    private let screenFrameProvider: @MainActor () -> NSRect
    private let presentPanelInWindowServer: Bool
    private let autoHideScheduler: AutoHideScheduler
    private var autoHideWorkItem: DispatchWorkItem?
    private var hideGeneration: UInt64 = 0

    public convenience init() {
        self.init(
            initialNotice: nil,
            autoHideDelay: Self.defaultAutoHideDelay,
            screenFrameProvider: nil,
            presentPanelInWindowServer: true,
            autoHideScheduler: nil
        )
    }

    public init(
        initialNotice: String? = nil,
        autoHideDelay: TimeInterval = HostCautionHUDController.defaultAutoHideDelay,
        screenFrameProvider: (@MainActor () -> NSRect)? = nil,
        presentPanelInWindowServer: Bool = true,
        autoHideScheduler: AutoHideScheduler? = nil
    ) {
        self.policy = HostCautionHUDPolicy(initialNotice: initialNotice)
        self.autoHideDelay = autoHideDelay
        self.screenFrameProvider = screenFrameProvider ?? {
            Self.activeScreenVisibleFrame()
        }
        self.presentPanelInWindowServer = presentPanelInWindowServer
        self.autoHideScheduler = autoHideScheduler ?? Self.defaultAutoHideScheduler
    }

    deinit {
        if Thread.isMainThread {
            MainActor.assumeIsolated {
                autoHideWorkItem?.cancel()
                autoHideWorkItem = nil
                panel?.orderOut(nil)
                panel = nil
            }
        }
    }

    public static func activeScreenVisibleFrame() -> NSRect {
        if let main = NSScreen.main {
            return main.visibleFrame
        }
        let cursor = NSEvent.mouseLocation
        if let underCursor = NSScreen.screens.first(where: { $0.frame.contains(cursor) }) {
            return underCursor.visibleFrame
        }
        return NSScreen.screens.first?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
    }

    public func seedInitialNotice(_ notice: String?) {
        cancelPendingAutoHide()
        panel?.orderOut(nil)
        policy = HostCautionHUDPolicy(initialNotice: notice)
    }

    @discardableResult
    public func handleNoticeUpdate(
        notice: String?,
        profileName: String,
        isMainWindowActive: Bool,
        isPopoverShown: Bool
    ) -> HostCautionHUDTransition {
        let transition = policy.update(
            notice: notice,
            profileName: profileName,
            isMainWindowActive: isMainWindowActive,
            isPopoverShown: isPopoverShown
        )
        switch transition {
        case .show(let payload):
            present(payload)
        case .hide:
            hidePanel()
        case .none:
            break
        }
        return transition
    }

    @discardableResult
    public func dismiss() -> HostCautionHUDTransition {
        cancelPendingAutoHide()
        let transition = policy.dismiss()
        if transition == .hide {
            hidePanel()
        } else {
            panel?.orderOut(nil)
        }
        return transition
    }

    private func present(_ payload: HostCautionHUDPayload) {
        lastPresentedPayload = payload
        presentCount += 1

        let hostingView = NSHostingView(rootView: HostCautionToastCardView(payload: payload))
        hostingView.frame = NSRect(x: 0, y: 0, width: HostCautionHUDLayout.cardWidth, height: 10)
        hostingView.layoutSubtreeIfNeeded()
        let fitted = hostingView.fittingSize
        let measuredSize = NSSize(
            width: HostCautionHUDLayout.cardWidth,
            height: min(
                max(ceil(fitted.height), HostCautionHUDLayout.minCardHeight),
                HostCautionHUDLayout.maxCardHeight
            )
        )
        let frame = HostCautionHUDLayout.topRightFrame(size: measuredSize, in: screenFrameProvider())
        hostingView.frame = NSRect(origin: .zero, size: frame.size)

        let targetPanel = panel ?? NonActivatingCautionPanel(contentRect: frame)
        panel = targetPanel
        targetPanel.contentView = hostingView
        targetPanel.setFrame(frame, display: true)
        targetPanel.invalidateShadow()
        if presentPanelInWindowServer {
            targetPanel.orderFrontRegardless()
        }

        scheduleAutoHide()
    }

    private func hidePanel() {
        cancelPendingAutoHide()
        hideCount += 1
        panel?.orderOut(nil)
    }

    private func scheduleAutoHide() {
        cancelPendingAutoHide()
        hideGeneration &+= 1
        let expectedGeneration = hideGeneration
        let workItem = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated {
                self?.handleAutoHideFired(generation: expectedGeneration)
            }
        }
        autoHideWorkItem = workItem
        autoHideScheduler(autoHideDelay, workItem)
    }

    private func handleAutoHideFired(generation: UInt64) {
        guard generation == hideGeneration else { return }
        autoHideWorkItem = nil
        if policy.dismiss() == .hide {
            hideCount += 1
            panel?.orderOut(nil)
        }
    }

    private func cancelPendingAutoHide() {
        hideGeneration &+= 1
        autoHideWorkItem?.cancel()
        autoHideWorkItem = nil
    }
}
