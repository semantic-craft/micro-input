import AppKit

@MainActor
let testApplication: NSApplication = {
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    app.finishLaunching()
    return app
}()

@MainActor
func makeAccessibilityWindow(
    _ view: NSView, width: CGFloat, height: CGFloat
) -> (NSWindow, NSView, String) {
    _ = testApplication
    view.frame = NSRect(x: 0, y: 0, width: width, height: height)
    let window = NSWindow(contentRect: view.frame, styleMask: .titled, backing: .buffered, defer: false)
    window.title = "mi-ax-test-\(UUID().uuidString)"
    window.alphaValue = 0
    window.contentView = view
    window.orderFrontRegardless()
    view.layoutSubtreeIfNeeded()
    if let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) {
        view.cacheDisplay(in: view.bounds, to: rep)
    }
    RunLoop.main.run(until: Date().addingTimeInterval(0.05))
    view.layoutSubtreeIfNeeded()
    return (window, view, window.title)
}

extension NSView {
    func visibleSubviews<T: NSView>(ofType type: T.Type) -> [T] {
        subviews.filter { !$0.isHidden }.flatMap { child in
            let matches = (child as? T).map { [$0] } ?? []
            return matches + child.visibleSubviews(ofType: type)
        }
    }

    func button(withID id: String) -> NSButton? {
        visibleSubviews(ofType: NSButton.self).first { $0.accessibilityIdentifier() == id }
    }

    func sizedForTest(width: CGFloat, height: CGFloat? = nil) -> Self {
        frame.size.width = width
        frame.size.height = height ?? fittingSize.height
        return self
    }
}

@MainActor
func drainProjection() async {
    // LiveSection schedules its observation refresh on the main queue.
    await withCheckedContinuation { continuation in
        DispatchQueue.main.async { continuation.resume() }
    }
}
