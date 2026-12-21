import AppKit
import XCTest
@testable import MicroInputUI

final class WorkspaceLifecycleTests: XCTestCase {
    @MainActor
    func testCompetingInputNotificationsReachCoreUntilStopped() {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let center = NotificationCenter()
        let store = CoreStore(isolatedDirectory: directory.path, workspaceNotificationCenter: center)
        let input = InputApplication()
        func post(_ name: Notification.Name, _ app: NSRunningApplication) {
            center.post(name: name, object: nil, userInfo: [NSWorkspace.applicationUserInfoKey: app])
        }

        post(NSWorkspace.didLaunchApplicationNotification, .current)
        XCTAssertNil(store.statusMenu.competingHostNotice)
        post(NSWorkspace.didLaunchApplicationNotification, input)
        XCTAssertNotNil(store.statusMenu.competingHostNotice)
        post(NSWorkspace.didTerminateApplicationNotification, .current)
        XCTAssertNotNil(store.statusMenu.competingHostNotice)
        post(NSWorkspace.didTerminateApplicationNotification, input)
        XCTAssertNil(store.statusMenu.competingHostNotice)
        store.stopEventLoops()
        post(NSWorkspace.didLaunchApplicationNotification, input)
        XCTAssertNil(store.statusMenu.competingHostNotice)
    }

    @MainActor
    func testSleepNotificationReachesRustCore() throws {
        let directory = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-sleep-test-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: directory) }
        let center = NotificationCenter()
        let store = CoreStore(isolatedDirectory: directory.path, workspaceNotificationCenter: center)
        let before = store.footer.statusMessage
        let revision = store.header.documentRevision

        center.post(name: NSWorkspace.willSleepNotification, object: nil)

        XCTAssertNotEqual(store.footer.statusMessage, before, "Sleep notification must retire the Rust session")
        XCTAssertEqual(store.header.documentRevision, revision)

        center.post(name: NSWorkspace.didWakeNotification, object: nil)
        store.pollHardware()
        center.post(name: NSWorkspace.didWakeNotification, object: nil)
        store.pollHardware()
        XCTAssertFalse(store.header.deviceConnected)
        XCTAssertEqual(store.header.documentRevision, revision)
        store.stopEventLoops()
        let afterStop = store.footer.statusMessage
        center.post(name: NSWorkspace.willSleepNotification, object: nil)
        XCTAssertEqual(store.footer.statusMessage, afterStop)
    }

    @MainActor
    func testNotificationCenterDeliversRepeatedEventsUntilStopped() {
        let center = NotificationCenter()
        var events: [WorkspaceLifecycle.Event] = []
        let lifecycle = WorkspaceLifecycle(center: center) { events.append($0) }
        center.post(name: NSWorkspace.willSleepNotification, object: nil)
        center.post(name: NSWorkspace.didWakeNotification, object: nil)
        center.post(name: NSWorkspace.didWakeNotification, object: nil)
        XCTAssertEqual(events, [.willSleep, .didWake, .didWake])

        lifecycle.stop()
        lifecycle.stop()
        center.post(name: NSWorkspace.willSleepNotification, object: nil)
        center.post(name: NSWorkspace.didWakeNotification, object: nil)
        XCTAssertEqual(events, [.willSleep, .didWake, .didWake])
    }

    @MainActor
    func testStoppedOrDeinitializedObserverRejectsQueuedCallbacks() {
        let center = CapturingNotificationCenter()
        var events: [WorkspaceLifecycle.Event] = []
        var lifecycle: WorkspaceLifecycle? = WorkspaceLifecycle(center: center) { events.append($0) }
        #if swift(>=6.2)
        weak let weakLifecycle = lifecycle
        #else
        weak var weakLifecycle = lifecycle
        #endif
        let callbacks = center.callbacks
        lifecycle?.stop()
        callbacks.forEach { $0(Notification(name: NSWorkspace.willSleepNotification)) }
        XCTAssertTrue(events.isEmpty)
        XCTAssertEqual(center.removedCount, 4)

        lifecycle = nil
        XCTAssertNil(weakLifecycle)
        callbacks.forEach { $0(Notification(name: NSWorkspace.didWakeNotification)) }
        XCTAssertTrue(events.isEmpty)

        var another: WorkspaceLifecycle? = WorkspaceLifecycle(center: center) { events.append($0) }
        #if swift(>=6.2)
        weak let weakAnother = another
        #else
        weak var weakAnother = another
        #endif
        another = nil
        XCTAssertNil(weakAnother)
        XCTAssertEqual(center.removedCount, 8)
        center.callbacks.forEach { $0(Notification(name: NSWorkspace.didWakeNotification)) }
        XCTAssertTrue(events.isEmpty)
    }
}

private final class CapturingNotificationCenter: NotificationCenter, @unchecked Sendable {
    var callbacks: [@Sendable (Notification) -> Void] = []
    var removedCount = 0

    override func addObserver(
        forName name: NSNotification.Name?,
        object obj: Any?,
        queue: OperationQueue?,
        using block: @escaping @Sendable (Notification) -> Void
    ) -> NSObjectProtocol {
        callbacks.append(block)
        return NSObject()
    }

    override func removeObserver(_ observer: Any) {
        removedCount += 1
    }
}

private final class InputApplication: NSRunningApplication, @unchecked Sendable {
    override var bundleIdentifier: String? { "com.worklouder.input" }
}
