import AppKit
import ApplicationServices
import Darwin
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
        XCTAssertFalse(seen.contains("mi.header.settings"))
        XCTAssertFalse(seen.contains("mi.header.return-to-host"))
        XCTAssertTrue(seen.contains(AccessibilityID.deviceV070AdvancedCurvesDisclosure))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorShortcutRecorderCancel))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorPresetCodexScrollChat))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorPresetCodexReasoningEffort))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorPresetCycleWorkingBlueDot))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorPresetDualScroll))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorPresetMousePointerAndScroll))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorJoystickPresetDualScroll))
        XCTAssertTrue(seen.contains(AccessibilityID.inspectorJoystickPresetMousePointer))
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
        XCTAssertEqual(AccessibilityID.inspectorShortcutQuickChord("r"), "mi.inspector.shortcut-quick-chord.r")
        XCTAssertEqual(AccessibilityID.modalMacroLibraryEditMacro("m1"), "mi.modal.macro-library.macro.m1.edit")
        XCTAssertEqual(AccessibilityID.modalMacroLibraryBindMacro("m1"), "mi.modal.macro-library.macro.m1.bind")
        XCTAssertEqual(AccessibilityID.modalMacroLibraryEditMulti("u1"), "mi.modal.macro-library.multi.u1.edit")
        XCTAssertEqual(AccessibilityID.modalMacroLibraryBindMulti("u1"), "mi.modal.macro-library.multi.u1.bind")
        XCTAssertEqual(AccessibilityID.modalMacroStepMoveUp(1), "mi.modal.macro.step.1.move-up")
        XCTAssertEqual(AccessibilityID.modalMacroStepMoveDown(0), "mi.modal.macro.step.0.move-down")
        XCTAssertEqual(AccessibilityID.modalMacroStepRemove(2), "mi.modal.macro.step.2.remove")
        XCTAssertEqual(
            AccessibilityID.disclosure(.deviceV070AdvancedCurves),
            AccessibilityID.deviceV070AdvancedCurvesDisclosure
        )
        XCTAssertEqual(
            AccessibilityID.deviceV070CurveSlider(.moveDelta),
            "mi.device.v070.curve-slider.move-delta"
        )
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

        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.0, delta: 0.15, in: 0.0...1.0), 0.15, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.15, delta: 0.15, in: 0.0...1.0), 0.30, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.30, delta: 0.15, in: 0.0...1.0), 0.45, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.45, delta: -0.15, in: 0.0...1.0), 0.30, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.90, delta: 0.15, in: 0.0...0.95), 0.95, accuracy: 1e-9)

        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 0.0, delta: 1.5, in: 0.0...10.0), 1.5, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 1.5, delta: 1.5, in: 0.0...10.0), 3.0, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 3.0, delta: -1.5, in: 0.0...10.0), 1.5, accuracy: 1e-9)
        XCTAssertEqual(NeutralTrackSlider.steppedValue(from: 1.0, delta: 1.5, in: 1.0...10.0), 2.5, accuracy: 1e-9)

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
        XCTAssertEqual(
            NeutralTrackSlider.formattedAccessibilityValue(0.30, in: 0.0...1.0, step: 0.15, showsPercentage: false),
            "0.30"
        )
        XCTAssertEqual(
            NeutralTrackSlider.formattedAccessibilityValue(1.5, in: 0.0...10.0, step: 1.5, showsPercentage: false),
            "1.50"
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

        let (actionWin, _, actionTitle) = makeHostedWindow(
            ClassicActionLibrarySheet(store: store),
            width: 640,
            height: 520
        )
        defer { actionWin.orderOut(nil) }
        let actionAX = try XCTUnwrap(findAXWindow(titled: actionTitle))
        let actionIds = allAXIdentifiers(in: actionAX)
        XCTAssertTrue(actionIds.contains(AccessibilityID.modalActionLibrary))
        XCTAssertTrue(actionIds.contains(AccessibilityID.modalClose))
        XCTAssertFalse(actionIds.contains(AccessibilityID.modalCancel))

        let (libWin, _, libTitle) = makeHostedWindow(
            ClassicMacroAndMultiLibrarySheet(store: store),
            width: 640,
            height: 520
        )
        defer { libWin.orderOut(nil) }
        let libAX = try XCTUnwrap(findAXWindow(titled: libTitle))
        let libIds = allAXIdentifiers(in: libAX)
        XCTAssertTrue(libIds.contains(AccessibilityID.modalMacroLibrary))
        XCTAssertTrue(libIds.contains(AccessibilityID.modalClose))
        XCTAssertFalse(libIds.contains(AccessibilityID.modalCancel))

        store.dispatch("editor", ["OpenMacroEditor": ["macro_id": NSNull()]])
        store.dispatch("editor", ["MacroSetName": "Smoke Macro"])
        store.dispatch("editor", ["MacroAddTapKey": ["key": "a", "delay_ms": 20]])
        store.dispatch("editor", ["MacroAddTapKey": ["key": "b", "delay_ms": 30]])
        guard case .macroEditor(let macroModel) = store.activeModal else {
            return XCTFail("Expected active macroEditor modal")
        }
        let (macroWin, _, macroTitle) = makeHostedWindow(
            MacroEditorSheet(store: store, model: macroModel),
            width: 640,
            height: 560
        )
        defer { macroWin.orderOut(nil) }
        let macroAX = try XCTUnwrap(findAXWindow(titled: macroTitle))
        let macroIds = allAXIdentifiers(in: macroAX)
        XCTAssertTrue(macroIds.contains(AccessibilityID.modalMacro))
        XCTAssertTrue(macroIds.contains(AccessibilityID.modalClose))
        XCTAssertTrue(macroIds.contains(AccessibilityID.modalMacroStepMoveDown(0)))
        XCTAssertTrue(macroIds.contains(AccessibilityID.modalMacroStepMoveUp(1)))
        XCTAssertTrue(macroIds.contains(AccessibilityID.modalMacroStepRemove(0)))
        XCTAssertTrue(macroIds.contains(AccessibilityID.modalMacroStepRemove(1)))
        let moveUp = try XCTUnwrap(findAXElement(id: AccessibilityID.modalMacroStepMoveUp(1), in: macroAX))
        let moveDown = try XCTUnwrap(findAXElement(id: AccessibilityID.modalMacroStepMoveDown(0), in: macroAX))
        XCTAssertFalse((axString(moveUp, kAXDescriptionAttribute) ?? axString(moveUp, kAXTitleAttribute) ?? "").isEmpty)
        XCTAssertFalse((axString(moveDown, kAXDescriptionAttribute) ?? axString(moveDown, kAXTitleAttribute) ?? "").isEmpty)

        store.dispatch("editor", ["MacroSave": ["bind_to_selected_slot": false]])
        let savedMacroId = try XCTUnwrap(store.inspector.editableInspector?.macros.first?.id)
        let (savedLibWin, _, savedLibTitle) = makeHostedWindow(
            ClassicMacroAndMultiLibrarySheet(store: store),
            width: 640,
            height: 520
        )
        defer { savedLibWin.orderOut(nil) }
        let savedLibAX = try XCTUnwrap(findAXWindow(titled: savedLibTitle))
        let savedLibIds = allAXIdentifiers(in: savedLibAX)
        XCTAssertTrue(savedLibIds.contains(AccessibilityID.modalMacroLibraryEditMacro(savedMacroId)))
        XCTAssertTrue(savedLibIds.contains(AccessibilityID.modalMacroLibraryBindMacro(savedMacroId)))

        store.dispatch("canvas", ["SelectLogicalSlot": 6])
        store.dispatch("inspector", "StartShortcutRecording")
        let (recWin, _, recTitle) = makeHostedWindow(
            WorkbenchRootView(store: store),
            width: 1180,
            height: 740
        )
        defer { recWin.orderOut(nil) }
        let recAX = try XCTUnwrap(findAXWindow(titled: recTitle))
        let recIds = allAXIdentifiers(in: recAX)
        XCTAssertTrue(recIds.contains(AccessibilityID.inspectorShortcutQuickChord("r")))
        XCTAssertTrue(recIds.contains(AccessibilityID.inspectorShortcutQuickChord("k")))
        XCTAssertTrue(recIds.contains(AccessibilityID.inspectorShortcutQuickChord("l")))
        XCTAssertTrue(recIds.contains(AccessibilityID.inspectorShortcutRecorderCancel))
        store.dispatch("inspector", "CancelShortcutRecording")

        store.dispatch("canvas", ["SelectSurface": "EncoderCw"])
        let (encWin, _, encTitle) = makeHostedWindow(
            WorkbenchRootView(store: store),
            width: 1180,
            height: 740
        )
        defer { encWin.orderOut(nil) }
        let encAX = try XCTUnwrap(findAXWindow(titled: encTitle))
        let encIds = allAXIdentifiers(in: encAX)
        XCTAssertTrue(encIds.contains(AccessibilityID.inspectorPresetModelSelection))
        XCTAssertTrue(encIds.contains(AccessibilityID.inspectorPresetMousePointerAndScroll))

        store.dispatch("canvas", ["SelectSurface": "Joystick"])
        let (joyWin, _, joyTitle) = makeHostedWindow(
            WorkbenchRootView(store: store),
            width: 1180,
            height: 740
        )
        defer { joyWin.orderOut(nil) }
        let joyAX = try XCTUnwrap(findAXWindow(titled: joyTitle))
        let joyIds = allAXIdentifiers(in: joyAX)
        XCTAssertTrue(joyIds.contains(AccessibilityID.inspectorJoystickPresetMousePointer))
    }

    @MainActor
    func testDisclosureSectionsExposePressableToggleValueAndPreserveChildIdentifiers() throws {
        struct StatefulDisclosureHost: View {
            @State var expanded = false
            @State var legacyOn = false

            var body: some View {
                NeutralDisclosureSection(
                    "硬件与脱机层（高级）",
                    isExpanded: $expanded,
                    disclosure: .deviceAdvancedLayers
                ) {
                    Toggle("Legacy", isOn: $legacyOn)
                        .toggleStyle(NeutralSwitchToggleStyle())
                        .accessibilityIdentifier(AccessibilityID.deviceLegacyBoardLayersToggle)
                }
                .padding(16)
            }
        }

        let (discWin, discHost, discTitle) = makeHostedWindow(
            StatefulDisclosureHost(),
            width: 380,
            height: 220
        )
        defer { discWin.orderOut(nil) }
        let discAX = try XCTUnwrap(findAXWindow(titled: discTitle))
        let discToggle = try XCTUnwrap(findAXElement(id: AccessibilityID.deviceAdvancedLayersDisclosure, in: discAX))
        XCTAssertEqual(axString(discToggle, kAXRoleAttribute), kAXButtonRole)
        XCTAssertEqual(axString(discToggle, kAXValueAttribute), "collapsed")
        XCTAssertTrue(axActions(discToggle).contains(kAXPressAction))
        XCTAssertNil(findAXElement(id: AccessibilityID.deviceLegacyBoardLayersToggle, in: discAX))

        XCTAssertEqual(AXUIElementPerformAction(discToggle, kAXPressAction as CFString), .success)
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        discHost.layoutSubtreeIfNeeded()

        let expandedToggle = try XCTUnwrap(findAXElement(id: AccessibilityID.deviceAdvancedLayersDisclosure, in: discAX))
        XCTAssertEqual(axString(expandedToggle, kAXValueAttribute), "expanded")
        let childToggle = try XCTUnwrap(findAXElement(id: AccessibilityID.deviceLegacyBoardLayersToggle, in: discAX))
        XCTAssertEqual(axString(childToggle, kAXRoleAttribute), kAXCheckBoxRole)

        var firmwareModel = FirmwareSliceModel()
        firmwareModel.releaseTag = "v0.7.0"
        firmwareModel.releaseNotes = "Release notes body"
        let (fwWin, fwHost, fwTitle) = makeHostedWindow(
            FirmwareUpdateSettingsSection(model: firmwareModel, locale: .zhHans, onConnectKeyboard: nil) { _ in },
            width: 560,
            height: 620
        )
        defer { fwWin.orderOut(nil) }
        let fwAX = try XCTUnwrap(findAXWindow(titled: fwTitle))
        let fwDisclosure = try XCTUnwrap(findAXElement(id: AccessibilityID.firmwareReleaseNotes, in: fwAX))
        XCTAssertEqual(axString(fwDisclosure, kAXRoleAttribute), kAXButtonRole)
        XCTAssertEqual(axString(fwDisclosure, kAXValueAttribute), "collapsed")
        XCTAssertTrue(axActions(fwDisclosure).contains(kAXPressAction))
        XCTAssertEqual(AXUIElementPerformAction(fwDisclosure, kAXPressAction as CFString), .success)
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        fwHost.layoutSubtreeIfNeeded()
        let fwExpanded = try XCTUnwrap(findAXElement(id: AccessibilityID.firmwareReleaseNotes, in: fwAX))
        XCTAssertEqual(axString(fwExpanded, kAXValueAttribute), "expanded")

        var v070Model = V070HardwareSliceModel()
        v070Model.supported = true
        v070Model.synced = true
        let (v070Win, v070Host, v070Title) = makeHostedWindow(
            ScrollView {
                V070HardwareSettingsSection(model: v070Model, locale: .zhHans) { _ in }
            },
            width: 640,
            height: 980
        )
        defer { v070Win.orderOut(nil) }
        let v070AX = try XCTUnwrap(findAXWindow(titled: v070Title))
        let curvesDisclosure = try XCTUnwrap(
            findAXElement(id: AccessibilityID.deviceV070AdvancedCurvesDisclosure, in: v070AX)
        )
        XCTAssertEqual(axString(curvesDisclosure, kAXRoleAttribute), kAXButtonRole)
        XCTAssertEqual(axString(curvesDisclosure, kAXValueAttribute), "collapsed")
        XCTAssertTrue(axActions(curvesDisclosure).contains(kAXPressAction))
        XCTAssertNil(findAXElement(id: AccessibilityID.deviceV070CurveSlider(.moveDelta), in: v070AX))

        XCTAssertEqual(AXUIElementPerformAction(curvesDisclosure, kAXPressAction as CFString), .success)
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        v070Host.layoutSubtreeIfNeeded()

        let curvesExpanded = try XCTUnwrap(
            findAXElement(id: AccessibilityID.deviceV070AdvancedCurvesDisclosure, in: v070AX)
        )
        XCTAssertEqual(axString(curvesExpanded, kAXValueAttribute), "expanded")
        let moveDeltaSlider = try XCTUnwrap(
            findAXElement(id: AccessibilityID.deviceV070CurveSlider(.moveDelta), in: v070AX)
        )
        XCTAssertEqual(axString(moveDeltaSlider, kAXRoleAttribute), kAXSliderRole)
        XCTAssertNotNil(findAXElement(id: AccessibilityID.deviceV070MouseApply, in: v070AX))
    }

    func testIsolatedStartupProbeGatingAndNoFollowAtomicWrite() throws {
        let baseDir = try makeIsolatedTempDir("startup-probe")
        defer { try? FileManager.default.removeItem(at: baseDir) }

        let fakeHome = baseDir.appendingPathComponent("home")
        let fakeProd = fakeHome.appendingPathComponent("Library/Application Support/MicroInput")
        let safeRun = baseDir.appendingPathComponent("qa-run")
        let safeDocs = safeRun.appendingPathComponent("documents")
        let safeEvidence = safeRun.appendingPathComponent("evidence")
        try FileManager.default.createDirectory(at: fakeProd, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: safeDocs, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: safeEvidence, withIntermediateDirectories: true)

        let validEnv = [
            "MI_HOST_AUDIT_LOG": safeEvidence.appendingPathComponent("audit.jsonl").path,
            "MI_DOCUMENT_DIR": safeDocs.path,
        ]

        XCTAssertNil(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: nil,
                environment: validEnv,
                homeDirectory: fakeHome
            )
        )
        XCTAssertNil(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: "com.semanticcraft.microinput",
                environment: validEnv,
                homeDirectory: fakeHome
            )
        )
        XCTAssertNil(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: "com.semanticcraft.microinput.qa-spoof",
                environment: validEnv,
                homeDirectory: fakeHome
            )
        )
        XCTAssertEqual(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: "com.semanticcraft.microinput.qa",
                environment: validEnv,
                homeDirectory: fakeHome
            )?.path,
            safeEvidence.path
        )
        XCTAssertEqual(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: "com.semanticcraft.microinput.qa.abc123",
                environment: validEnv,
                homeDirectory: fakeHome
            )?.path,
            safeEvidence.path
        )

        XCTAssertNil(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: "com.semanticcraft.microinput.qa",
                environment: ["MI_HOST_AUDIT_LOG": validEnv["MI_HOST_AUDIT_LOG"]!],
                homeDirectory: fakeHome
            )
        )
        XCTAssertNil(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: "com.semanticcraft.microinput.qa",
                environment: [
                    "MI_HOST_AUDIT_LOG": "relative/evidence/audit.jsonl",
                    "MI_DOCUMENT_DIR": safeDocs.path,
                ],
                homeDirectory: fakeHome
            )
        )
        for badAudit in [
            "/tmp/mi-qa/audit.jsonl",
            "/private/tmp/mi-qa/audit.jsonl",
            "/TMP/mi-qa/audit.jsonl",
            fakeProd.appendingPathComponent("audit.jsonl").path,
        ] {
            XCTAssertNil(
                IsolatedStartupProbe.resolveEvidenceDirectory(
                    bundleIdentifier: "com.semanticcraft.microinput.qa",
                    environment: [
                        "MI_HOST_AUDIT_LOG": badAudit,
                        "MI_DOCUMENT_DIR": safeDocs.path,
                    ],
                    homeDirectory: fakeHome
                ),
                "Expected probe to reject audit path: \(badAudit)"
            )
        }
        for badDocs in [
            "/tmp/mi-docs",
            "/private/tmp/mi-docs",
            fakeProd.path,
            fakeProd.appendingPathComponent("nested").path,
        ] {
            XCTAssertNil(
                IsolatedStartupProbe.resolveEvidenceDirectory(
                    bundleIdentifier: "com.semanticcraft.microinput.qa",
                    environment: [
                        "MI_HOST_AUDIT_LOG": validEnv["MI_HOST_AUDIT_LOG"]!,
                        "MI_DOCUMENT_DIR": badDocs,
                    ],
                    homeDirectory: fakeHome
                ),
                "Expected probe to reject document path: \(badDocs)"
            )
        }

        let symlinkToProd = baseDir.appendingPathComponent("link-to-prod")
        try FileManager.default.createSymbolicLink(at: symlinkToProd, withDestinationURL: fakeProd)
        XCTAssertNil(
            IsolatedStartupProbe.resolveEvidenceDirectory(
                bundleIdentifier: "com.semanticcraft.microinput.qa",
                environment: [
                    "MI_HOST_AUDIT_LOG": symlinkToProd.appendingPathComponent("audit.jsonl").path,
                    "MI_DOCUMENT_DIR": safeDocs.path,
                ],
                homeDirectory: fakeHome
            )
        )

        let victimFile = baseDir.appendingPathComponent("victim.txt")
        try Data("untouched".utf8).write(to: victimFile)
        let prePlantedSymlink = safeEvidence.appendingPathComponent(".preplanted.tmp")
        try FileManager.default.createSymbolicLink(at: prePlantedSymlink, withDestinationURL: victimFile)

        let payload = Data("{\"trigger\":\"workbench_ready\"}".utf8)
        XCTAssertFalse(
            IsolatedStartupProbe.writeAtomically(
                payload,
                to: safeEvidence,
                fileName: "app-ready.json",
                candidateTempNames: [".preplanted.tmp"]
            )
        )
        XCTAssertEqual(try String(contentsOf: victimFile, encoding: .utf8), "untouched")
        var linkStat = stat()
        XCTAssertEqual(lstat(prePlantedSymlink.path, &linkStat), 0)
        XCTAssertEqual(linkStat.st_mode & S_IFMT, S_IFLNK)

        XCTAssertTrue(
            IsolatedStartupProbe.writeAtomically(
                payload,
                to: safeEvidence,
                fileName: "app-ready.json",
                candidateTempNames: [".preplanted.tmp", ".fresh-\(UUID().uuidString).tmp"]
            )
        )
        XCTAssertEqual(try String(contentsOf: victimFile, encoding: .utf8), "untouched")
        let writtenURL = safeEvidence.appendingPathComponent("app-ready.json")
        XCTAssertEqual(try Data(contentsOf: writtenURL), payload)
        var targetStat = stat()
        XCTAssertEqual(lstat(writtenURL.path, &targetStat), 0)
        XCTAssertEqual(targetStat.st_mode & 0o777, 0o600)

        let symlinkEvidence = baseDir.appendingPathComponent("evidence-link")
        try FileManager.default.createSymbolicLink(at: symlinkEvidence, withDestinationURL: safeEvidence)
        XCTAssertFalse(
            IsolatedStartupProbe.writeAtomically(
                payload,
                to: symlinkEvidence,
                fileName: "should-not-write.json"
            )
        )
    }
}
