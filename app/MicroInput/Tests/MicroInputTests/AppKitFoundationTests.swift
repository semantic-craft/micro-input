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
    private func adjust(_ slider: NSSlider, to value: Double) {
        slider.doubleValue = value
        XCTAssertTrue(slider.sendAction(slider.action, to: slider.target))
    }

    @MainActor
    func testStickSpeedRowsShareDisplayedAndSubmittedValue() throws {
        var model = V070HardwareSliceModel()
        model.supported = true
        var submitted: UInt16?
        let section = V070HardwareSettingsSection(model: model) {
            if case .applyMouseConfig(_, _, _, _, let speed, _) = $0 { submitted = speed }
        }
        let normal = try XCTUnwrap(find(AccessibilityID.deviceV070StickSpeedSlider, in: section) as? NSSlider)
        let save = try XCTUnwrap(section.button(withID: AccessibilityID.deviceV070StickSpeedSave))
        adjust(normal, to: 30)
        try XCTUnwrap(section.button(withID: AccessibilityID.deviceV070AdvancedCurvesDisclosure)).performClick(nil)
        let advanced = try XCTUnwrap(find(AccessibilityID.deviceV070CurveSlider(.stickSpeed), in: section) as? NSSlider)
        XCTAssertEqual(advanced.doubleValue, 30)
        adjust(advanced, to: 10)
        XCTAssertEqual(normal.doubleValue, 10)
        XCTAssertEqual(normal.superview?.visibleSubviews(ofType: NSTextField.self).first?.stringValue, "10")
        try captureLayout(section.sizedForTest(width: 800), name: "speed")
        save.performClick(nil)
        XCTAssertEqual(submitted, 10)
        adjust(normal, to: 24)
        XCTAssertEqual(advanced.doubleValue, 24)
        XCTAssertEqual(advanced.superview?.visibleSubviews(ofType: NSTextField.self).first?.stringValue, "24 px/tick")
        XCTAssertFalse(save.isEnabled)
        adjust(advanced, to: 12)
        XCTAssertTrue(save.isEnabled)
    }

    @MainActor
    func testAdvancedSpeedReopensWithFullDeviceRange() throws {
        var model = V070HardwareSliceModel()
        model.supported = true
        model.mouse.stickSpeed = 80
        let section = V070HardwareSettingsSection(model: model) { _ in }
        let speed = try XCTUnwrap(find(AccessibilityID.deviceV070StickSpeedSlider, in: section) as? NSSlider)
        adjust(speed, to: 10)
        try XCTUnwrap(section.button(withID: AccessibilityID.deviceV070AdvancedCurvesDisclosure)).performClick(nil)
        let advanced = try XCTUnwrap(find(AccessibilityID.deviceV070CurveSlider(.stickSpeed), in: section) as? NSSlider)
        adjust(speed, to: 70)
        XCTAssertEqual(advanced.doubleValue, 70)
    }

    @MainActor
    func testInspectorRetainsSpeedDraftAcrossHardwareStatusUpdates() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        var payload = WorkbenchSlicesPayload()
        payload.header.candidateDevices = [.init(path: "first", product: "Pad", isConnected: true)]
        payload.inspector.selectedSurface = "Joystick"
        payload.inspector.selectedLogicalSlot = 16
        payload.inspector.editableInspector?.joystickMode = "mouse"
        payload.v070Hardware.supported = true
        store.commitDomainSlices(from: payload)
        let inspector = CreatorMicroInlineInspectorView(
            store: store, agentKind: .codex, onOpenFullActionLibrary: {}, onOpenMacroLibrary: {})
        let speedID = AccessibilityID.inspectorStickSpeedSlider
        adjust(try XCTUnwrap(find(speedID, in: inspector) as? NSSlider), to: 31)
        payload.v070Hardware.statusMessage = "Updated"
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertEqual((find(speedID, in: inspector) as? NSSlider)?.doubleValue, 31)
        XCTAssertTrue(try XCTUnwrap(inspector.button(withID: AccessibilityID.inspectorStickSpeedSave)).isEnabled)
        payload.v070Hardware.mouse.stickSpeed = 22
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertEqual((find(speedID, in: inspector) as? NSSlider)?.doubleValue, 22)
        adjust(try XCTUnwrap(find(speedID, in: inspector) as? NSSlider), to: 34)
        payload.header.candidateDevices = [.init(path: "other", product: "Pad", isConnected: true)]
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertEqual((find(speedID, in: inspector) as? NSSlider)?.doubleValue, 22)
    }

    @MainActor
    func testInspectorSwitchResetsDeadzoneWhileActionSearchIsFocused() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        var payload = WorkbenchSlicesPayload()
        payload.header.candidateDevices = [.init(path: "A", product: "Pad", isConnected: true)]
        payload.inspector.selectedSurface = "Joystick"
        payload.inspector.selectedLogicalSlot = 16
        payload.inspector.editableInspector?.joystickMode = "logical_sectors"
        payload.inspector.editableInspector?.actionSearchQuery = "Copy"
        payload.v070Hardware.supported = true
        payload.v070Hardware.mouse.deadzone = 0.15
        store.commitDomainSlices(from: payload)
        let inspector = CreatorMicroInlineInspectorView(
            store: store, agentKind: .codex, onOpenFullActionLibrary: {}, onOpenMacroLibrary: {})
        let (window, _, _) = makeAccessibilityWindow(inspector, width: 720, height: 720)
        defer { window.orderOut(nil) }
        let sliderID = AccessibilityID.inspectorDeadzoneSlider
        let saveID = AccessibilityID.inspectorDeadzoneSave
        adjust(try XCTUnwrap(find(sliderID, in: inspector) as? NSSlider), to: 0.32)
        let save = try XCTUnwrap(inspector.button(withID: saveID) as? ActionButton)
        XCTAssertTrue(save.isEnabled)
        let search = try XCTUnwrap(find(AccessibilityID.inspectorActionSearch, in: inspector) as? InputField)
        search.scrollToVisible(search.bounds)
        XCTAssertTrue(window.makeFirstResponder(search))
        let editor = try XCTUnwrap(search.currentEditor() as? NSTextView)
        let selection = NSRange(location: 1, length: 2)
        editor.setSelectedRange(selection)

        // Only the connected device changes. Both devices report the same settings.
        payload.header.candidateDevices = [.init(path: "B", product: "Pad", isConnected: true)]
        store.commitDomainSlices(from: payload)
        // Exercise the old action both before and after the queued UI refresh.
        save.perform()
        XCTAssertEqual(store.v070Hardware.connectedSelector, "B")
        await drainProjection()
        XCTAssertTrue(search.currentEditor() === editor)
        XCTAssertEqual(editor.string, "Copy")
        XCTAssertEqual(editor.selectedRange(), selection)
        XCTAssertEqual((find(sliderID, in: inspector) as? NSSlider)?.doubleValue, 0.15)
        XCTAssertFalse(try XCTUnwrap(inspector.button(withID: saveID)).isEnabled)
        try captureLayout(inspector, name: "inspector-switch")
        save.perform()
        XCTAssertEqual(store.v070Hardware.connectedSelector, "B")
    }

    @MainActor
    func testHardwareDraftsSurviveIndependentProjectionChanges() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        var payload = WorkbenchSlicesPayload()
        payload.v070Hardware.supported = true
        payload.v070Hardware.deviceName.name = "Original"
        store.commitDomainSlices(from: payload)
        let view = ClassicWorkbenchView(store: store, navigation: .init(destination: .device))
        let nameID = AccessibilityID.deviceV070NameField
        let deltaID = AccessibilityID.deviceV070CurveSlider(.moveDelta)
        let name = try XCTUnwrap(find(nameID, in: view) as? InputField)
        name.stringValue = "Edited"
        name.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: name))
        try XCTUnwrap(view.button(withID: AccessibilityID.deviceV070AdvancedCurvesDisclosure)).performClick(nil)
        let delta = try XCTUnwrap(find(deltaID, in: view) as? NSSlider)
        adjust(delta, to: 27)
        payload.v070Hardware.batteryPercent = 73
        payload.v070Hardware.statusMessage = "Refreshed"
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertTrue(find(nameID, in: view) === name)
        XCTAssertTrue(find(deltaID, in: view) === delta)
        XCTAssertTrue(view.visibleSubviews(ofType: NSTextField.self).contains { $0.stringValue == "Refreshed" })
        payload.v070Hardware.mouse.stickSpeed = 12
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertEqual((find(nameID, in: view) as? InputField)?.stringValue, "Edited")
        XCTAssertEqual((find(deltaID, in: view) as? NSSlider)?.doubleValue, 27)
        XCTAssertEqual((find(AccessibilityID.deviceV070StickSpeedSlider, in: view) as? NSSlider)?.doubleValue, 12)
        payload.v070Hardware.deviceName.name = "Renamed"
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertEqual((find(nameID, in: view) as? InputField)?.stringValue, "Renamed")
        XCTAssertEqual((find(deltaID, in: view) as? NSSlider)?.doubleValue, 27)
        payload.v070Hardware.mouse.moveDelta = 16
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertEqual((find(deltaID, in: view) as? NSSlider)?.doubleValue, 16)
    }

    @MainActor
    func testMultiTermKeepsFieldEditorUntilCommit() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        store.send(.canvas(.selectLogicalSlot(6)))
        store.send(.editor(.openMultiEditor(multiId: nil)))
        store.send(.editor(.multiSetTermMs(200)))
        let section = LiveSection {
            guard case .multiEditor(let model) = store.activeModal else { return NSView() }
            return MultiEditorSheet(store: store, model: model, options: EditorOptions())
        }
        let (window, _, _) = makeAccessibilityWindow(section, width: 640, height: 600)
        defer { window.orderOut(nil) }
        let field = try XCTUnwrap(find(AccessibilityID.modalMultiTerm, in: section) as? InputField)
        XCTAssertTrue(window.makeFirstResponder(field))
        let editor = try XCTUnwrap(field.currentEditor() as? NSTextView)
        editor.selectAll(nil)
        for text in ["3", "30", "300"] {
            editor.insertText(String(text.suffix(1)), replacementRange: editor.selectedRange())
            store.send(.editor(.multiSetName("Test " + text)))
            await drainProjection()
            XCTAssertTrue(find(AccessibilityID.modalMultiTerm, in: section) === field)
            XCTAssertTrue(field.currentEditor() === editor)
            XCTAssertEqual(editor.string, text)
            guard case .multiEditor(let model) = store.activeModal else { return XCTFail() }
            XCTAssertEqual(model.termMs, 200)
        }
        XCTAssertTrue(window.makeFirstResponder(nil))
        await drainProjection()
        guard case .multiEditor(let model) = store.activeModal else { return XCTFail() }
        XCTAssertEqual(model.termMs, 300)
        let updated = try XCTUnwrap(find(AccessibilityID.modalMultiTerm, in: section) as? InputField)
        XCTAssertEqual(updated.stringValue, "300")
        XCTAssertTrue(window.makeFirstResponder(updated))
        let nextEditor = try XCTUnwrap(updated.currentEditor() as? NSTextView)
        nextEditor.selectAll(nil)
        nextEditor.insertText("3", replacementRange: nextEditor.selectedRange())
        XCTAssertEqual(nextEditor.string, "3")
        XCTAssertTrue(window.makeFirstResponder(nil))
        await drainProjection()
        guard case .multiEditor(let clamped) = store.activeModal else { return XCTFail() }
        XCTAssertEqual(clamped.termMs, 50)
        XCTAssertEqual((find(AccessibilityID.modalMultiTerm, in: section) as? InputField)?.stringValue, "50")
    }

    @MainActor
    func testReconnectComparisonExplainsIdentityDifferencesAndAgreement() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        store.setUiLanguage(.zhHans)
        let diff = ComparisonRowModel(path: "key", label: "Key", baseSummary: "A", localSummary: "B",
                                      deviceSummary: "C", resultBadge: "Conflict", isConflict: true)
        func sheet(_ rows: [ComparisonRowModel]) -> NSView {
            let model = ReconnectComparisonModel(
                token: "test", revision: 1, identityMatches: rows.isEmpty, identityConflict: false,
                identityConfirmationRequired: !rows.isEmpty, identityUserConfirmed: false, canMerge: rows.isEmpty,
                conflicts: [], rows: rows, errorMessage: nil)
            return ReconnectComparisonSheet(store: store, model: model).sizedForTest(width: 640)
        }
        let comparison = sheet([diff])
        try captureLayout(comparison, name: "comparison")
        let labels = comparison.visibleSubviews(ofType: NSTextField.self).map(\.stringValue)
        XCTAssertTrue(labels.contains("检测到 USB 接口路径变化"))
        XCTAssertTrue(labels.contains("请先确认当前连接设备与原基线为同一台 Creator Micro。"))
        XCTAssertTrue(labels.contains("基线：A → 本地：B ｜ 设备：C"))
        let same = sheet([]).visibleSubviews(ofType: NSTextField.self).map(\.stringValue)
        XCTAssertTrue(same.contains("配置完全一致"))
        XCTAssertTrue(same.contains("基线、本地草稿与设备端配置无差异"))
        store.setUiLanguage(.en)
        XCTAssertTrue(sheet([diff]).visibleSubviews(ofType: NSTextField.self).contains {
            $0.stringValue == "Base: A → Local: B | Device: C"
        })
    }

    @MainActor
    func testProfileAndFavoriteAndRecorderAccessibilityStates() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        store.send(.canvas(.selectLogicalSlot(6)))
        let inspector = CreatorMicroInlineInspectorView(
            store: store, agentKind: .codex, onOpenFullActionLibrary: {}, onOpenMacroLibrary: {})
        let recorderID = AccessibilityID.inspectorShortcutRecorder
        let recorder = try XCTUnwrap(inspector.button(withID: recorderID))
        let edit = try XCTUnwrap(store.inspector.editableInspector)
        XCTAssertEqual(recorder.accessibilityValue() as? String, edit.shortcutRecorder.previewBadge)
        recorder.performClick(nil)
        await drainProjection()
        XCTAssertEqual(find(recorderID, in: inspector)?.accessibilityValue() as? String, "recording")

        var payload = WorkbenchSlicesPayload()
        payload.sidebar.unifiedProfileMode = true
        payload.sidebar.quickSwitchProfileIds = ["active"]
        let states = ["active", "selected", "idle"]
        payload.sidebar.sidebarRows = states.map {
            SidebarRowModel(profileId: $0, rawName: $0, displayName: $0, badgeMonogram: "P",
                            isSelected: $0 == "selected", isActiveHost: $0 == "active")
        }
        payload.statusMenu.favorites2x2 = [
            .init(slotIndex: 0, profileId: "active", title: "One", isActive: true),
            .init(slotIndex: 1, profileId: "idle", title: "Two", isActive: false),
        ]
        store.commitDomainSlices(from: payload)
        let profiles = ClassicWorkbenchView(store: store, navigation: .init(destination: .profiles))
        for state in states {
            let profile = try XCTUnwrap(profiles.button(withID: AccessibilityID.profilesRow(state)))
            XCTAssertEqual(profile.accessibilityValue() as? String, state)
            XCTAssertEqual(profile.isAccessibilitySelected(), state == "selected")
            let star = try XCTUnwrap(profiles.button(withID: AccessibilityID.profilesQuickSwitchStar(state)))
            XCTAssertEqual(star.accessibilityValue() as? String, state == "active" ? "on" : "off")
            XCTAssertEqual(star.accessibilityLabel(), store.tr(state == "active" ? "移出常用轮切方案" : "加入常用轮切方案"))
        }
        let popover = StatusMenuPopoverView(store: store, onOpenMainWindow: {})
        for (index, state) in ["active", "inactive"].enumerated() {
            let favorite = try XCTUnwrap(popover.button(withID: AccessibilityID.popoverFavorite(index)))
            XCTAssertEqual(favorite.accessibilityValue() as? String, state)
            XCTAssertEqual(favorite.isAccessibilitySelected(), index == 0)
        }
    }

    @MainActor
    func testInspectorSearchRefreshesResultsWithoutReplacingEditor() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        store.send(.canvas(.selectLogicalSlot(6)))
        let inspector = CreatorMicroInlineInspectorView(
            store: store, agentKind: .codex, onOpenFullActionLibrary: {}, onOpenMacroLibrary: {})
        let (window, _, _) = makeAccessibilityWindow(inspector, width: 720, height: 600)
        defer { window.orderOut(nil) }
        let first = try XCTUnwrap(store.inspector.editableInspector?.filteredActions.first)
        let actionID = AccessibilityID.inspectorCatalogAction(first.actionId)
        XCTAssertNotNil(inspector.button(withID: actionID))
        let field = try XCTUnwrap(find(AccessibilityID.inspectorActionSearch, in: inspector) as? InputField)
        XCTAssertTrue(window.makeFirstResponder(field))
        let editor = try XCTUnwrap(field.currentEditor() as? NSTextView)
        editor.insertText("no-matching-action", replacementRange: editor.selectedRange())
        await drainProjection()
        XCTAssertTrue(field.currentEditor() === editor)
        XCTAssertNil(inspector.button(withID: actionID))
        editor.selectAll(nil)
        editor.deleteBackward(nil)
        await drainProjection()
        XCTAssertTrue(field.currentEditor() === editor)
        XCTAssertNotNil(inspector.button(withID: actionID))
    }

    @MainActor
    func testActionLibraryCategorySelectionOnReopen() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        store.send(.canvas(.selectLogicalSlot(6)))
        let library = ClassicActionLibrarySheet(store: store)
        let (window, _, _) = makeAccessibilityWindow(library, width: 640, height: 600)
        defer { window.orderOut(nil) }
        let categoryID = AccessibilityID.modalActionLibraryCategory
        func openOptions() throws -> [ActionButton] {
            try XCTUnwrap(library.button(withID: categoryID)).performClick(nil)
            let popup = try XCTUnwrap(window.childWindows?.first?.contentView)
            return popup.visibleSubviews(ofType: ActionButton.self)
        }
        let options = try openOptions()
        let choice = try XCTUnwrap(options.first { !$0.selected })
        choice.performClick(nil)
        XCTAssertEqual(store.inspector.editableInspector?.actionCategoryFilter, choice.title)
        XCTAssertEqual(library.button(withID: categoryID)?.accessibilityValue() as? String, choice.title)
        XCTAssertEqual(try openOptions().filter(\.selected).map(\.title), [choice.title])
        await drainProjection()
        XCTAssertEqual(try openOptions().filter(\.selected).map(\.title), [choice.title])
        store.send(.inspector(.setActionCategoryFilter(store.tr("全部"))))
        await drainProjection()
        XCTAssertEqual(try openOptions().filter(\.selected).map(\.title), [store.tr("全部")])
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
        try captureLayout(board, name: "board-split")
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
        try captureLayout(board, name: "board-merged")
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

extension AppKitFoundationTests {
    @MainActor
    func testHardwareSwitchResetsDraftsEvenWhenBothDevicesReportIdenticalSettings() throws {
        var model = V070HardwareSliceModel()
        model.supported = true
        model.preferredDeviceSerial = "A"
        model.deviceName.name = "Pad"
        model.mouse.preset = "custom"
        var submitted: UInt16?
        let section = V070HardwareSettingsSection(model: model) {
            if case .applyMouseConfig(let delta, _, _, _, _, _) = $0 { submitted = delta }
        }
        let deltaID = AccessibilityID.deviceV070CurveSlider(.moveDelta)
        let zoneID = AccessibilityID.deviceV070DeadzoneSlider
        let nameID = AccessibilityID.deviceV070NameField
        adjust(try XCTUnwrap(find(deltaID, in: section) as? NSSlider), to: 27)
        adjust(try XCTUnwrap(find(zoneID, in: section) as? NSSlider), to: 0.32)
        let name = try XCTUnwrap(find(nameID, in: section) as? InputField)
        name.stringValue = "Edited"
        name.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: name))

        model.preferredDeviceSerial = "B"
        section.update(model, showMode: true)
        XCTAssertEqual((find(nameID, in: section) as? InputField)?.stringValue, "Pad")
        XCTAssertEqual((find(deltaID, in: section) as? NSSlider)?.doubleValue, 14)
        XCTAssertEqual((find(zoneID, in: section) as? NSSlider)?.doubleValue, 0.15)
        adjust(try XCTUnwrap(find(AccessibilityID.deviceV070StickSpeedSlider, in: section) as? NSSlider), to: 32)
        try XCTUnwrap(section.button(withID: AccessibilityID.deviceV070StickSpeedSave)).performClick(nil)
        XCTAssertEqual(submitted, 14)
    }

    @MainActor
    func testFocusedDeviceNameFollowsProjectionUnlessEdited() async throws {
        var model = V070HardwareSliceModel()
        model.supported = true
        model.deviceName.name = "Original"
        var submitted: String?
        let section = V070HardwareSettingsSection(model: model) {
            if case .renameDevice(let name) = $0 { submitted = name }
        }
        let (window, _, _) = makeAccessibilityWindow(section, width: 800, height: 800)
        defer { window.orderOut(nil) }
        let nameID = AccessibilityID.deviceV070NameField
        let renameID = AccessibilityID.deviceV070Rename
        let field = try XCTUnwrap(find(nameID, in: section) as? InputField)
        XCTAssertTrue(window.makeFirstResponder(field))
        let editor = try XCTUnwrap(field.currentEditor())
        model.deviceName.name = "Pad"
        model.deviceName.maxLength = 4
        section.update(model, showMode: true)
        XCTAssertTrue(field.currentEditor() === editor)
        XCTAssertEqual(editor.string, "Pad")
        XCTAssertTrue(try XCTUnwrap(section.button(withID: renameID)).isEnabled)
        XCTAssertTrue(window.makeFirstResponder(nil))
        await drainProjection()
        let refreshed = try XCTUnwrap(find(nameID, in: section) as? InputField)
        XCTAssertEqual(refreshed.stringValue, "Pad")
        try captureLayout(section, name: "name-refresh")

        XCTAssertTrue(window.makeFirstResponder(refreshed))
        let active = try XCTUnwrap(refreshed.currentEditor() as? NSTextView)
        active.selectAll(nil)
        active.insertText("Mine", replacementRange: active.selectedRange())
        model.deviceName.name = "New"
        section.update(model, showMode: true)
        XCTAssertTrue(refreshed.currentEditor() === active)
        XCTAssertEqual(active.string, "Mine")
        XCTAssertTrue(window.makeFirstResponder(nil))
        await drainProjection()
        XCTAssertEqual((find(nameID, in: section) as? InputField)?.stringValue, "Mine")
        try XCTUnwrap(section.button(withID: renameID)).performClick(nil)
        XCTAssertEqual(submitted, "Mine")
        model.deviceName.name = "Mine"
        section.update(model, showMode: true)
        model.deviceName.name = "Next"
        section.update(model, showMode: true)
        XCTAssertEqual((find(nameID, in: section) as? InputField)?.stringValue, "Next")
    }

    @MainActor
    func testHardwareRefreshWhileEditingNameUpdatesPresetAvailability() async throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        var payload = WorkbenchSlicesPayload()
        payload.v070Hardware.supported = true
        payload.v070Hardware.deviceName.name = "Pad"
        store.commitDomainSlices(from: payload)
        let view = ClassicWorkbenchView(store: store, navigation: .init(destination: .device))
        let (window, _, _) = makeAccessibilityWindow(view, width: 1180, height: 740)
        defer { window.orderOut(nil) }
        let id = AccessibilityID.deviceV070MousePreset("fast")
        let field = try XCTUnwrap(find(AccessibilityID.deviceV070NameField, in: view) as? InputField)
        XCTAssertTrue(window.makeFirstResponder(field))
        let editor = try XCTUnwrap(field.currentEditor() as? NSTextView)
        editor.selectAll(nil)
        editor.insertText("Draft", replacementRange: editor.selectedRange())
        XCTAssertTrue(try XCTUnwrap(view.button(withID: id)).isEnabled)
        for busy in [true, false] {
            payload.v070Hardware.busy = busy
            store.commitDomainSlices(from: payload)
            await drainProjection()
            XCTAssertTrue(field.currentEditor() === editor)
            XCTAssertEqual(editor.string, "Draft")
            view.layoutSubtreeIfNeeded()
            let preset = try XCTUnwrap(view.button(withID: id))
            XCTAssertEqual(preset.isEnabled, !busy)
            XCTAssertGreaterThanOrEqual(preset.bounds.width, preset.intrinsicContentSize.width)
            XCTAssertTrue(preset.bounds.intersects(preset.visibleRect))
            XCTAssertEqual(view.button(withID: AccessibilityID.deviceV070Rename)?.isEnabled, !busy)
            if busy { try captureLayout(view, name: "busy") }
        }
        payload.v070Hardware.supported = false
        store.commitDomainSlices(from: payload)
        await drainProjection()
        XCTAssertNil(view.button(withID: id))
    }

    @MainActor
    func testLibraryAndUSBLabelsReflectBindingAndMissingProfile() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        var payload = WorkbenchSlicesPayload()
        payload.inspector.editableInspector?.filteredActions = try JSONDecoder().decode([ActionRowModel].self, from: Data("""
            [{"action_id":"copy","name":"复制","is_currently_bound":true},{"action_id":"paste","name":"粘贴"}]
            """.utf8))
        payload.sidebar.boardLayers.usbStartupProfileId = "deleted-id"
        payload.sidebar.boardLayers.usbStartupDisplayName = "缺失的方案（原引用保留）"
        store.commitDomainSlices(from: payload)
        let library = ClassicActionLibrarySheet(store: store).sizedForTest(width: 600)
        let panel = BoardLayersPanel(store: store, board: store.sidebar.boardLayers).sizedForTest(width: 740)
        try captureLayout(library, name: "library")
        try captureLayout(panel, name: "usb")
        XCTAssertEqual(library.button(withID: AccessibilityID.modalActionLibraryBind("copy"))?.title, "已绑定")
        XCTAssertEqual(library.button(withID: AccessibilityID.modalActionLibraryBind("paste"))?.title, "绑定")
        let usb = try XCTUnwrap(panel.button(withID: AccessibilityID.deviceBoardUsbStartup))
        XCTAssertEqual(usb.accessibilityValue() as? String, "缺失的方案（原引用保留）")
        XCTAssertTrue(usb.title.contains("缺失的方案（原引用保留）"))
    }

    @MainActor
    func testCheatItemsExposeFullActionsForKeysEncoderAndJoystick() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        let ids = ["AG00", "AG13", "AG14", "ENC_CLK", "AG15", "AG16", "AG17", "AG18"]
        let sheet = CheatSheetModel(profileName: "Test", keyCells: ids.map {
            .init(
                bindingId: $0, controlName: "Control \($0)", label: "Full action \($0)",
                shortLabel: "Go", available: true)
        })
        let mini = PopoverMiniCheatSheetView(sheet: sheet).sizedForTest(width: 320)
        let overlay = CheatSheetOverlayView(store: store, sheet: sheet).sizedForTest(width: 820, height: 640)
        for view in [mini, overlay] as [NSView] {
            try captureLayout(view, name: view === mini ? "mini" : "overlay")
            view.layoutSubtreeIfNeeded()
            let items = view.visibleSubviews(ofType: NSView.self).filter { $0.isAccessibilityElement() }
            for id in ids {
                let matches = items.filter { $0.toolTip == "Full action \(id)" }
                XCTAssertEqual(matches.count, 1, id)
                guard let item = matches.first else { continue }
                XCTAssertEqual(item.accessibilityRole(), .staticText)
                XCTAssertTrue(item.accessibilityLabel()?.contains(id) == true)
                XCTAssertEqual(item.accessibilityValue() as? String, "Full action \(id)")
                XCTAssertFalse(item.bounds.isEmpty)
            }
        }
    }

    @MainActor
    func testWorkbenchFittingSizeRespondsToWidthAndHeaderContent() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let store = CoreStore(isolatedDirectory: directory.path)
        let root = WorkbenchRootView(store: store, navigation: .init(destination: .device))
        let narrow = root.sizedForTest(width: 820, height: 640).fittingSize
        let wide = root.sizedForTest(width: 1180, height: 740).fittingSize
        XCTAssertGreaterThan(wide.width, narrow.width)
        let view = try XCTUnwrap(root.visibleSubviews(ofType: ClassicWorkbenchView.self).first)
        XCTAssertEqual(wide, view.fittingSize)
        let header = try XCTUnwrap(view.visibleSubviews(ofType: WorkbenchHeaderBarView.self).first)
        let button = ActionButton("Extra header row") {}
        button.buttonHeight = 300
        header.addSubview(button)
        XCTAssertGreaterThan(view.fittingSize.height, wide.height)
        XCTAssertEqual(root.fittingSize, view.fittingSize)
    }
}
