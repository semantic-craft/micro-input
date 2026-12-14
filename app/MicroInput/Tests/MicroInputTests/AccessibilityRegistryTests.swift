import AppKit
import ApplicationServices
import Foundation
import SwiftUI
import XCTest
@testable import MicroInputUI

final class AccessibilityRegistryTests: XCTestCase {
    @MainActor
    private static var didFinishAppKitLaunch = false

    private func makeIsolatedTempDir(_ name: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-ax-test-\(name)-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    @MainActor
    private func ensureAppKitReady() {
        if !Self.didFinishAppKitLaunch {
            let app = NSApplication.shared
            app.setActivationPolicy(.accessory)
            app.finishLaunching()
            Self.didFinishAppKitLaunch = true
        }
    }

    @MainActor
    private func makeHostedWindow<V: View>(
        _ rootView: V,
        width: CGFloat,
        height: CGFloat
    ) -> (NSWindow, NSHostingView<V>, String) {
        ensureAppKitReady()
        let title = "mi-ax-test-\(UUID().uuidString)"
        let host = NSHostingView(rootView: rootView)
        host.frame = NSRect(x: 0, y: 0, width: width, height: height)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: width, height: height),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        window.title = title
        window.alphaValue = 0
        window.contentView = host
        window.orderFrontRegardless()
        host.layoutSubtreeIfNeeded()
        if let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) {
            host.cacheDisplay(in: host.bounds, to: rep)
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        host.layoutSubtreeIfNeeded()
        return (window, host, title)
    }

    private func axAttribute(_ element: AXUIElement, _ attribute: String) -> AnyObject? {
        var value: CFTypeRef?
        let err = AXUIElementCopyAttributeValue(element, attribute as CFString, &value)
        guard err == .success else { return nil }
        return value
    }

    private func axString(_ element: AXUIElement, _ attribute: String) -> String? {
        axAttribute(element, attribute) as? String
    }

    private func axBoolState(_ element: AXUIElement) -> Bool? {
        guard let value = axAttribute(element, kAXValueAttribute) else { return nil }
        if let number = value as? NSNumber {
            return number.intValue != 0
        }
        if let text = value as? String {
            switch text.lowercased() {
            case "1", "on", "true":
                return true
            case "0", "off", "false":
                return false
            default:
                return nil
            }
        }
        return nil
    }

    private func axActions(_ element: AXUIElement) -> [String] {
        var names: CFArray?
        guard AXUIElementCopyActionNames(element, &names) == .success,
              let list = names as? [String]
        else {
            return []
        }
        return list
    }

    @MainActor
    private func findAXWindow(titled title: String) -> AXUIElement? {
        let appElement = AXUIElementCreateApplication(ProcessInfo.processInfo.processIdentifier)
        guard let windows = axAttribute(appElement, kAXWindowsAttribute) as? [AXUIElement] else {
            return nil
        }
        return windows.first { axString($0, kAXTitleAttribute) == title }
    }

    private func collectAXElements(in root: AXUIElement) -> [AXUIElement] {
        var result: [AXUIElement] = []
        var stack: [AXUIElement] = [root]
        while let current = stack.popLast() {
            result.append(current)
            if let children = axAttribute(current, kAXChildrenAttribute) as? [AXUIElement] {
                for child in children.reversed() {
                    stack.append(child)
                }
            }
        }
        return result
    }

    private func findAXElement(id: String, in root: AXUIElement) -> AXUIElement? {
        collectAXElements(in: root).first { axString($0, kAXIdentifierAttribute) == id }
    }

    private func allAXIdentifiers(in root: AXUIElement) -> Set<String> {
        Set(
            collectAXElements(in: root)
                .compactMap { axString($0, kAXIdentifierAttribute) }
                .filter { !$0.isEmpty }
        )
    }

    func testAllStaticIDsAreUniqueLowercaseDottedWithMIPrefix() throws {
        let ids = AccessibilityID.allStaticIDs
        XCTAssertGreaterThan(ids.count, 100)

        var seen = Set<String>()
        let pattern = try NSRegularExpression(pattern: #"^mi\.[a-z0-9-]+(?:\.[a-z0-9-]+)+$"#)
        for id in ids {
            XCTAssertFalse(id.isEmpty)
            XCTAssertTrue(id.hasPrefix("mi."), "Identifier must start with mi.: \(id)")
            XCTAssertEqual(id, id.lowercased(), "Identifier must be lowercase: \(id)")
            let range = NSRange(id.startIndex..<id.endIndex, in: id)
            XCTAssertNotNil(
                pattern.firstMatch(in: id, range: range),
                "Identifier does not match dotted namespace convention: \(id)"
            )
            XCTAssertTrue(seen.insert(id).inserted, "Duplicate static AccessibilityID: \(id)")
        }
    }

    func testDynamicIDHelpersProduceDeterministicMIPrefixedIdentifiers() {
        XCTAssertEqual(AccessibilityID.navItem(symbol: "keyboard"), "mi.nav.keyboard")
        XCTAssertEqual(AccessibilityID.boardKey(0), "mi.board.key.0")
        XCTAssertEqual(AccessibilityID.boardKey(12), "mi.board.key.12")
        XCTAssertEqual(AccessibilityID.boardQuickSwitch("antigravity"), "mi.board.quick-switch.antigravity")
        XCTAssertEqual(AccessibilityID.boardLayerOverview(3), "mi.board.layer-overview.3")
        XCTAssertEqual(AccessibilityID.sessionsRow(2), "mi.sessions.row.2")
        XCTAssertEqual(AccessibilityID.inspectorMousePreset("fast"), "mi.inspector.mouse-preset.fast")
        XCTAssertEqual(AccessibilityID.inspectorKeycapGlyph("Mic"), "mi.inspector.keycap-glyph.Mic")
        XCTAssertEqual(AccessibilityID.inspectorCatalogAction("act-1"), "mi.inspector.catalog-action.act-1")
        XCTAssertEqual(AccessibilityID.lightingTestPreview("thinking"), "mi.lighting.test-preview.thinking")
        XCTAssertEqual(AccessibilityID.profilesRow("codex"), "mi.profiles.row.codex")
        XCTAssertEqual(AccessibilityID.profilesQuickSwitchStar("codex"), "mi.profiles.quick-switch-star.codex")
        XCTAssertEqual(AccessibilityID.profilesQuickSwitchMember("codex"), "mi.profiles.quick-switch-member.codex")
        XCTAssertEqual(AccessibilityID.deviceBoardPreview(1), "mi.device.board-preview.1")
        XCTAssertEqual(AccessibilityID.deviceBoardAssignment(6), "mi.device.board-assignment.6")
        XCTAssertEqual(AccessibilityID.deviceV070MousePreset("precise"), "mi.device.v070.mouse-preset.precise")
        XCTAssertEqual(AccessibilityID.deviceV070CurveSlider("move-delta"), "mi.device.v070.curve-slider.move-delta")
        XCTAssertEqual(AccessibilityID.deviceV070JoystickMode("mouse"), "mi.device.v070.joystick-mode.mouse")
        XCTAssertEqual(AccessibilityID.popoverFavorite(1), "mi.popover.favorite.1")
        XCTAssertEqual(AccessibilityID.modalMultiBranch("DoubleTap"), "mi.modal.multi.branch.doubletap")
        XCTAssertEqual(AccessibilityID.modalLightingZoneEffect("backlight"), "mi.modal.lighting.backlight.effect")
        XCTAssertEqual(AccessibilityID.modalLightingZoneColor("backlight", "#3B82F6"), "mi.modal.lighting.backlight.color.3b82f6")
        XCTAssertEqual(AccessibilityID.dropdownOption(value: "stable", index: 0), "mi.dropdown.option.0.stable")
        XCTAssertEqual(AccessibilityID.dropdownOption(value: "全部", index: 0), "mi.dropdown.option.item-0")
    }

    func testNeutralTrackSliderSteppingAndFormatting() {
        XCTAssertEqual(NeutralTrackSlider.resolvedStep(for: 0...100, explicitStep: nil), 1.0, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.resolvedStep(for: 0.02...0.45, explicitStep: nil), 0.01, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.resolvedStep(for: 0...100, explicitStep: 5.0), 5.0, accuracy: 1e-9)

        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.15, delta: 0.01, in: 0.02...0.45), 0.16, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.45, delta: 0.01, in: 0.02...0.45), 0.45, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.02, delta: -0.01, in: 0.02...0.45), 0.02, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 24, delta: 1, in: 1...40), 25, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 100, delta: 1, in: 0...100), 100, accuracy: 1e-9)

        XCTAssertEqual(
            NeutralTrackSlider.formattedAccessibilityValue(68, in: 0...100, step: 1, showsPercentage: true),
            "68%"
        )
        XCTAssertEqual(
            NeutralTrackSlider.formattedAccessibilityValue(24, in: 1...40, step: 1, showsPercentage: false),
            "24"
        )
        XCTAssertEqual(
            NeutralTrackSlider.formattedAccessibilityValue(0.15, in: 0.02...0.45, step: 0.01, showsPercentage: false),
            "0.15"
        )
    }

    @MainActor
    func testCustomControlsExposeAccessibilityValuesAndActions() throws {
        var focusableOn = true
        var nonFocusableOn = false
        var deadzone = 0.15
        var editingEvents: [Bool] = []
        var selectedOption = "stable"

        let panel = VStack(spacing: 12) {
            Toggle(
                "Focusable",
                isOn: Binding(get: { focusableOn }, set: { focusableOn = $0 })
            )
            .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: true))
            .accessibilityIdentifier(AccessibilityID.settingsLaunchAtLogin)

            Toggle(
                "NonFocusable",
                isOn: Binding(get: { nonFocusableOn }, set: { nonFocusableOn = $0 })
            )
            .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: false))
            .accessibilityIdentifier(AccessibilityID.headerExecutionToggle)

            NeutralTrackSlider(
                value: Binding(get: { deadzone }, set: { deadzone = $0 }),
                in: 0.02...0.45,
                step: 0.01,
                trackWidth: 132,
                showsPercentage: false,
                onEditingChanged: { editingEvents.append($0) }
            )
            .accessibilityIdentifier(AccessibilityID.deviceV070DeadzoneSlider)

            SelectDropdown(
                options: [
                    SelectOption(value: "stable", title: "Stable"),
                    SelectOption(value: "prerelease", title: "Prerelease"),
                ],
                selection: Binding(get: { selectedOption }, set: { selectedOption = $0 })
            )
            .accessibilityIdentifier(AccessibilityID.firmwareChannel)

            DropdownMenuCardView(
                options: [
                    SelectOption(value: "stable", title: "Stable"),
                    SelectOption(value: "prerelease", title: "Prerelease"),
                ],
                selectedValue: selectedOption
            ) { selectedOption = $0 }
        }
        .padding(16)

        let (window, _, title) = makeHostedWindow(panel, width: 320, height: 340)
        defer { window.orderOut(nil) }

        let axWindow = try XCTUnwrap(findAXWindow(titled: title))
        let focusableSwitch = try XCTUnwrap(findAXElement(id: AccessibilityID.settingsLaunchAtLogin, in: axWindow))
        let nonFocusableSwitch = try XCTUnwrap(findAXElement(id: AccessibilityID.headerExecutionToggle, in: axWindow))
        let slider = try XCTUnwrap(findAXElement(id: AccessibilityID.deviceV070DeadzoneSlider, in: axWindow))
        let dropdown = try XCTUnwrap(findAXElement(id: AccessibilityID.firmwareChannel, in: axWindow))

        XCTAssertEqual(axString(focusableSwitch, kAXRoleAttribute), kAXCheckBoxRole)
        XCTAssertEqual(axBoolState(focusableSwitch), true)
        XCTAssertEqual(AXUIElementPerformAction(focusableSwitch, kAXPressAction as CFString), .success)
        XCTAssertFalse(focusableOn)

        XCTAssertEqual(axString(nonFocusableSwitch, kAXRoleAttribute), kAXCheckBoxRole)
        XCTAssertEqual(axBoolState(nonFocusableSwitch), false)
        XCTAssertEqual(AXUIElementPerformAction(nonFocusableSwitch, kAXPressAction as CFString), .success)
        XCTAssertTrue(nonFocusableOn)

        XCTAssertEqual(axString(slider, kAXRoleAttribute), kAXSliderRole)
        XCTAssertEqual(axString(slider, kAXValueDescriptionAttribute), "0.15")
        XCTAssertTrue(axActions(slider).contains(kAXIncrementAction))
        XCTAssertTrue(axActions(slider).contains(kAXDecrementAction))

        XCTAssertEqual(AXUIElementPerformAction(slider, kAXIncrementAction as CFString), .success)
        XCTAssertEqual(deadzone, 0.16, accuracy: 1e-6)
        XCTAssertEqual(editingEvents, [true, false])

        XCTAssertEqual(AXUIElementPerformAction(slider, kAXDecrementAction as CFString), .success)
        XCTAssertEqual(deadzone, 0.15, accuracy: 1e-6)
        XCTAssertEqual(editingEvents, [true, false, true, false])

        XCTAssertEqual(axString(dropdown, kAXValueAttribute), "Stable")

        let menuIds = allAXIdentifiers(in: axWindow)
        XCTAssertTrue(menuIds.contains(AccessibilityID.dropdownMenu))
        XCTAssertTrue(menuIds.contains(AccessibilityID.dropdownOption(value: "stable", index: 0)))
        XCTAssertTrue(menuIds.contains(AccessibilityID.dropdownOption(value: "prerelease", index: 1)))
    }

    @MainActor
    func testWorkbenchPopoverAndModalsExposeCentralizedIdentifiers() throws {
        let dir = try makeIsolatedTempDir("views")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        let (wbWin, _, wbTitle) = makeHostedWindow(
            WorkbenchRootView(store: store),
            width: 1180,
            height: 740
        )
        defer { wbWin.orderOut(nil) }

        let wbAX = try XCTUnwrap(findAXWindow(titled: wbTitle))
        let wbIds = allAXIdentifiers(in: wbAX)
        for required in [
            AccessibilityID.navVersionBadge,
            AccessibilityID.navItem(symbol: "keyboard"),
            AccessibilityID.headerExecutionToggle,
            AccessibilityID.headerUndo,
            AccessibilityID.headerRedo,
            AccessibilityID.headerCheatsheet,
            AccessibilityID.boardChassis,
            AccessibilityID.boardEncoder,
            AccessibilityID.boardJoystick,
            AccessibilityID.boardKey(0),
            AccessibilityID.boardShowLabels,
            AccessibilityID.boardLayoutOptions,
            AccessibilityID.inspectorRoot,
            AccessibilityID.inspectorMoreActions,
            AccessibilityID.inspectorBindMacro,
        ] {
            XCTAssertTrue(wbIds.contains(required), "Workbench missing AX identifier: \(required)")
        }

        let (popWin, _, popTitle) = makeHostedWindow(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348,
            height: 640
        )
        defer { popWin.orderOut(nil) }

        let popAX = try XCTUnwrap(findAXWindow(titled: popTitle))
        let popIds = allAXIdentifiers(in: popAX)
        for required in [
            AccessibilityID.popoverRoot,
            AccessibilityID.popoverExecutionToggle,
            AccessibilityID.popoverRadialToggle,
            AccessibilityID.popoverLightingToggle,
            AccessibilityID.popoverOpenWorkbench,
            AccessibilityID.popoverOpenSettings,
            AccessibilityID.popoverCheckUpdates,
            AccessibilityID.popoverQuit,
        ] {
            XCTAssertTrue(popIds.contains(required), "StatusMenuPopoverView missing AX identifier: \(required)")
        }

        store.dispatch("overlay", "ToggleCheatSheet")
        let sheet = try XCTUnwrap(store.overlay.cheatSheet)
        let (csWin, _, csTitle) = makeHostedWindow(
            CheatSheetOverlayView(store: store, sheet: sheet),
            width: 860,
            height: 640
        )
        defer { csWin.orderOut(nil) }
        let csAX = try XCTUnwrap(findAXWindow(titled: csTitle))
        let csIds = allAXIdentifiers(in: csAX)
        XCTAssertTrue(csIds.contains(AccessibilityID.overlayCheatsheet))
        XCTAssertTrue(csIds.contains(AccessibilityID.overlayCheatsheetClose))
    }
}
