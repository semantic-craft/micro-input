import AppKit
import XCTest
@testable import MicroInputUI

final class AppKitFoundationTests: XCTestCase {
    @MainActor
    private func find(_ id: String, in root: NSView) -> NSView? {
        guard !root.isHidden else { return nil }
        if root.accessibilityIdentifier() == id { return root }
        for child in root.subviews {
            if let match = find(id, in: child) { return match }
        }
        return nil
    }

    @MainActor
    private func drainProjection() async {
        await withCheckedContinuation { continuation in
            DispatchQueue.main.async { continuation.resume() }
        }
    }

    @MainActor
    private func capture(_ view: NSView, name: String) throws {
        guard let output = ProcessInfo.processInfo.environment["MI_LAYOUT_OUTPUT"], !output.isEmpty else { return }
        let directory = URL(fileURLWithPath: output, isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        view.layoutSubtreeIfNeeded()
        let bitmap = try XCTUnwrap(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let data = try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
        try data.write(to: directory.appendingPathComponent("\(name).png"))
    }

    @MainActor
    func testBoardTracksProjectionAndDispatchesThroughNativeControls() async throws {
        _ = NSApplication.shared
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        store.send(.canvas(.setBottomRowLayout(.split)))
        let board = CreatorMicroBoardView(store: store, agentKind: .codex)
        board.frame = NSRect(x: 0, y: 0, width: 536, height: 420)
        let window = NSWindow(contentRect: board.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.contentView = board
        defer { window.orderOut(nil) }
        board.layoutSubtreeIfNeeded()
        let chassis = try XCTUnwrap(find(AccessibilityID.boardChassis, in: board))
        let keys = try (0...12).map { try XCTUnwrap(find(AccessibilityID.boardKey($0), in: chassis) as? NSButton) }
        let encoder = try XCTUnwrap(find(AccessibilityID.boardEncoder, in: chassis) as? NSButton)
        let joystick = try XCTUnwrap(find(AccessibilityID.boardJoystick, in: chassis) as? NSButton)
        let status = try XCTUnwrap(find(AccessibilityID.boardStatusIndicatorCluster, in: chassis))
        let cells = [encoder, keys[0], keys[1], joystick] + Array(keys[2...9]) + [status, keys[10], keys[11], keys[12]]
        for (index, cell) in cells.enumerated() {
            let rect = cell.convert(cell.bounds, to: chassis)
            XCTAssertTrue(chassis.bounds.contains(rect))
            XCTAssertEqual(rect.midX, 46 + CGFloat(index % 4) * 76, accuracy: 0.5)
            XCTAssertEqual(rect.midY, 46 + CGFloat(index / 4) * 76, accuracy: 0.5)
        }
        window.appearance = NSAppearance(named: .aqua)
        try capture(board, name: "board-split")
        keys[6].performClick(nil)
        XCTAssertEqual(store.canvas.selectedSurface, "Key6")
        for expected in ["EncoderCcw", "EncoderCw", "EncoderPress", "EncoderHold", "EncoderCcw"] {
            encoder.performClick(nil)
            XCTAssertEqual(store.canvas.selectedSurface, expected)
        }
        await drainProjection()
        XCTAssertEqual(encoder.accessibilityValue() as? String, "EncoderCcw")
        store.setUiLanguage(.en)
        store.send(.canvas(.setBottomRowLayout(.merged)))
        store.send(.canvas(.setShowKeycapLabels(true)))
        await drainProjection()
        window.appearance = NSAppearance(named: .darkAqua)
        try capture(board, name: "board-merged")
        joystick.performClick(nil)
        XCTAssertEqual(store.canvas.selectedSurface, "Joystick")
        store.send(.inspector(.setJoystickMode(.logicalSectors)))
        store.send(.canvas(.selectJoystickDirection(.north)))
        for expected in ["West", "South", "East", "North"] {
            joystick.performClick(nil)
            XCTAssertEqual(store.canvas.selectedJoystickDirection, expected)
        }
        store.setUiLanguage(.zhHans)
        let menu = board.layoutMenu()
        let preset = try XCTUnwrap(menu.item(withTitle: store.tr("摇杆鼠标 + 旋钮滚轮")))
        menu.performActionForItem(at: menu.index(of: preset))
        XCTAssertEqual(store.canvas.encoderCcwLabel, "鼠标滚轮向上")
        XCTAssertEqual(store.canvas.encoderCwLabel, "鼠标滚轮向下")
        let toggle = try XCTUnwrap(find(AccessibilityID.boardShowLabels, in: board) as? NSButton)
        let previous = store.canvas.showKeycapLabels
        toggle.performClick(nil)
        XCTAssertNotEqual(store.canvas.showKeycapLabels, previous)
        store.send(.canvas(.setBottomRowLayout(.merged)))
        await drainProjection()
        board.layoutSubtreeIfNeeded()
        XCTAssertNil(find(AccessibilityID.boardKey(11), in: chassis))
        let wide = try XCTUnwrap(find(AccessibilityID.boardKey(10), in: chassis) as? NSButton)
        XCTAssertEqual(wide.bounds.width, 144, accuracy: 0.5)
        wide.performClick(nil)
        XCTAssertEqual(store.canvas.selectedSurface, "Key10")
        // The default merged binding resolves to AG11, despite its physical Key10 surface.
        XCTAssertEqual(store.canvas.selectedLogicalSlot, 11)
        await drainProjection()
        XCTAssertTrue(find(AccessibilityID.boardKey(11), in: chassis) === wide)
        store.send(.canvas(.setBottomRowLayout(.split)))
        await drainProjection()
        XCTAssertNotNil(find(AccessibilityID.boardKey(11), in: chassis))
    }

    @MainActor
    func testEveryGlyphDrawsDistinctInk() throws {
        _ = NSApplication.shared
        var drawings = Set<Data>()
        for key in CodexKeycapId.allCases {
            let glyph = CodexKeycapGlyphView(keycap: key, size: 40)
            let bitmap = try XCTUnwrap(glyph.bitmapImageRepForCachingDisplay(in: glyph.bounds))
            glyph.cacheDisplay(in: glyph.bounds, to: bitmap)
            let png = try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
            XCTAssertTrue(drawings.insert(png).inserted, key.rawValue)
        }
    }

    @MainActor
    func testCautionPanelMeasuresWrappedNativeContent() throws {
        _ = NSApplication.shared
        let hud = HostCautionHUDController(presentPanelInWindowServer: false)
        func show(_ message: String) throws -> CGFloat {
            hud.handleNoticeUpdate(notice: message, profileName: "Codex", isMainWindowActive: false, isPopoverShown: false)
            let panel = try XCTUnwrap(hud.panel)
            let fields = try XCTUnwrap(panel.contentView).subviews.compactMap { $0 as? NSTextField }
            XCTAssertTrue(fields.contains { $0.stringValue == message })
            return panel.frame.height
        }
        let short = try show("Notice")
        let long = try show(String(repeating: "Long warning ", count: 25) + "end")
        XCTAssertGreaterThan(long, short)
        XCTAssertLessThanOrEqual(long, HostCautionHUDLayout.maxCardHeight)
    }
}
