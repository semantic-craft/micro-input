import AppKit

private final class DropdownMonitorBag: @unchecked Sendable {
    var localMouseMonitor: Any?
    var globalMouseMonitor: Any?
    var scrollMonitor: Any?
    var keyMonitor: Any?
    var resignObserver: NSObjectProtocol?
    var closeObserver: NSObjectProtocol?

    func removeAll() {
        if !Thread.isMainThread {
            DispatchQueue.main.async { self.removeAll() }
            return
        }
        if let m = localMouseMonitor { NSEvent.removeMonitor(m); localMouseMonitor = nil }
        if let m = globalMouseMonitor { NSEvent.removeMonitor(m); globalMouseMonitor = nil }
        if let m = scrollMonitor { NSEvent.removeMonitor(m); scrollMonitor = nil }
        if let m = keyMonitor { NSEvent.removeMonitor(m); keyMonitor = nil }
        if let o = resignObserver { NotificationCenter.default.removeObserver(o); resignObserver = nil }
        if let o = closeObserver { NotificationCenter.default.removeObserver(o); closeObserver = nil }
    }

    deinit {
        removeAll()
    }
}

@MainActor
final class DropdownPanelController {
    private static weak var activeController: DropdownPanelController?
    static let horizontalInset: CGFloat = 22
    static let topInset: CGFloat = 12
    static let bottomInset: CGFloat = 28

    private(set) var panel: NSPanel?
    private let monitors = DropdownMonitorBag()
    var onClose: (() -> Void)?
    var isOpen: Bool { panel != nil }

    deinit {
        monitors.removeAll()
        if Thread.isMainThread {
            MainActor.assumeIsolated {
                if let popup = panel {
                    popup.parent?.removeChildWindow(popup)
                    popup.orderOut(nil)
                    panel = nil
                }
                if Self.activeController === self { Self.activeController = nil }
            }
        }
    }

    func present(from anchorView: NSView, content: NSView) {
        if Self.activeController !== self { Self.activeController?.close() }
        close()
        guard let parentWindow = anchorView.window else { return }
        Self.activeController = self

        let triggerScreenRect = parentWindow.convertToScreen(anchorView.convert(anchorView.bounds, to: nil))
        content.layoutSubtreeIfNeeded()
        let visible = parentWindow.screen?.visibleFrame ?? NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let rawSize = content.fittingSize
        let maxAllowedHeight = max(120, visible.height - 16 + Self.topInset + Self.bottomInset)
        let panelSize = NSSize(width: rawSize.width, height: min(rawSize.height, maxAllowedHeight))

        var panelX = triggerScreenRect.maxX - (panelSize.width - Self.horizontalInset)
        let minX = visible.minX + 8 - Self.horizontalInset
        let maxX = visible.maxX - 8 - (panelSize.width - Self.horizontalInset)
        if minX <= maxX { panelX = min(max(panelX, minX), maxX) }

        var panelY = triggerScreenRect.minY - 6 - (panelSize.height - Self.topInset)
        if panelY + Self.bottomInset < visible.minY + 8 {
            panelY = triggerScreenRect.maxY + 6 - Self.bottomInset
        }
        let minY = visible.minY + 8 - Self.bottomInset
        let maxY = visible.maxY - 8 - (panelSize.height - Self.topInset)
        if minY <= maxY {
            panelY = min(max(panelY, minY), maxY)
        } else {
            panelY = minY
        }

        let popup = NSPanel(
            contentRect: NSRect(x: panelX, y: panelY, width: panelSize.width, height: panelSize.height),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        popup.isOpaque = false
        popup.backgroundColor = .clear
        popup.hasShadow = false
        popup.level = .popUpMenu
        popup.hidesOnDeactivate = true
        popup.appearance = anchorView.effectiveAppearance
        popup.contentView = content
        parentWindow.addChildWindow(popup, ordered: .above)
        popup.orderFront(nil)
        self.panel = popup

        monitors.localMouseMonitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self, weak anchorView] event in
            guard let self, let popup = self.panel else { return event }
            if event.window === popup { return event }
            if let anchorView, event.window === anchorView.window,
               anchorView.bounds.contains(anchorView.convert(event.locationInWindow, from: nil)) {
                self.close()
                return nil
            }
            self.close()
            return event
        }
        monitors.globalMouseMonitor = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] _ in
            Task { @MainActor in self?.close() }
        }
        monitors.scrollMonitor = NSEvent.addLocalMonitorForEvents(matching: .scrollWheel) { [weak self] event in
            guard let self, let popup = self.panel else { return event }
            if event.window !== popup {
                self.close()
            }
            return event
        }
        monitors.keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.panel != nil else { return event }
            if event.keyCode == 53 { self.close(); return nil }
            return event
        }
        monitors.resignObserver = NotificationCenter.default.addObserver(forName: NSWindow.didResignKeyNotification, object: parentWindow, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.close() }
        }
        monitors.closeObserver = NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: parentWindow, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.close() }
        }
    }

    func close() {
        monitors.removeAll()
        if let popup = panel {
            popup.parent?.removeChildWindow(popup)
            popup.orderOut(nil)
            panel = nil
            onClose?()
        }
        if Self.activeController === self { Self.activeController = nil }
    }
}
