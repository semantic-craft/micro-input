import AppKit
import Foundation
import MicroInputCoreFFI
import Observation
import XCTest
@testable import MicroInputUI

private final class SliceInvalidationCollector: @unchecked Sendable {
    private let lock = NSLock()
    private var slices: Set<String> = []

    func record(_ slice: String) {
        lock.lock()
        slices.insert(slice)
        lock.unlock()
    }

    func snapshot() -> Set<String> {
        lock.lock()
        defer { lock.unlock() }
        return slices
    }
}

@MainActor
func trackSliceInvalidations(on store: CoreStore, during action: () -> Void) -> Set<String> {
    let collector = SliceInvalidationCollector()
    func observe(_ name: String, _ read: () -> Void) {
        withObservationTracking {
            read()
        } onChange: {
            collector.record(name)
        }
    }
    observe("header") { _ = store.header }
    observe("sidebar") { _ = store.sidebar }
    observe("canvas") { _ = store.canvas }
    observe("sessionStrip") { _ = store.sessionStrip }
    observe("inspector") { _ = store.inspector }
    observe("statusMenu") { _ = store.statusMenu }
    observe("overlay") { _ = store.overlay }
    observe("footer") { _ = store.footer }
    observe("activeModal") { _ = store.activeModal }
    action()
    return collector.snapshot()
}

final class MicroInputTests: XCTestCase {
    @MainActor
    func testMalformedProjectionFieldsPreserveSiblings() {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }
        store.commitDomainSlices(from: decodeProjection([
            "header": ["busy": "invalid", "can_undo": true, "ready_state": ["ModeNotice": ["text": "ok"]]],
            "sidebar": ["rows": [["display_name": "Codex", "is_selected": 42]]],
            "canvas": ["selected_logical_slot": 3, "touch_led_states": [false],
                       "layer_tabs": [["layer_id": "custom", "is_selected": true]],
                       "keycap_cells": [["primary_slot": 3, "slot_role": "ActionKey", "row": "bad"]]],
            "inspector": ["body": ["Editable": ["bound_action_name": "Build", "macros": false]]],
            "session_strip": ["slots": [["place": [:], "status_detail": 1]]],
            "status_menu": ["favorites_2x2": [["title": "First"], ["title": "Second"]], "lighting_enabled": 1],
            "overlay": ["content": "Hidden"],
            "status_message": "still here",
        ]))
        XCTAssertFalse(store.header.busy)
        XCTAssertTrue(store.header.canUndo)
        XCTAssertEqual(store.header.readyText, "ok")
        XCTAssertEqual(store.sidebar.sidebarRows.first?.displayName, "Codex")
        XCTAssertEqual(store.sidebar.layerTabs.first?.layerId, "custom")
        XCTAssertEqual(store.canvas.touchLedStates, [true, true, true])
        XCTAssertEqual(store.inspector.selectedSlotRole, "ActionKey")
        XCTAssertEqual(store.inspector.editableInspector?.boundActionName, "Build")
        XCTAssertEqual(store.sessionStrip.sessionSlots.first?.hasAssignedPlace, true)
        XCTAssertEqual(store.statusMenu.favorites2x2.last?.slotIndex, 1)
        XCTAssertTrue(store.statusMenu.lightingEnabled)
        XCTAssertNil(store.overlay.cheatSheet)
        XCTAssertEqual(store.footer.statusMessage, "still here")
    }

    private func makeIsolatedTempDir(_ name: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-swift-test-\(name)-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    func testCoreCommandWireShapes() throws {
        // Rust returns the same null pointer for a parse failure and a legitimate no-op.
        // Check exact wire shapes independently of state transitions, including explicit nulls.
        let cases: [(CoreCommand, String)] = [
            (.competingInputAppRunningChanged(running: true),
             #"{"action":{"running":true},"domain":"competing_input_app_running_changed"}"#),
            (.setRadialSlotConfig(sector: 3, config: .init(kind: .navigateBack, label: "Back")),
             #"{"action":{"config":{"adapter":null,"bundle_id":null,"color_hex":null,"kind":"navigate_back","label":"Back","submit":false,"symbol":null,"text":null},"sector":3},"domain":"set_radial_slot_config"}"#),
            (.systemWillSleep, #"{"domain":"system_will_sleep"}"#),
            (.systemDidWake, #"{"domain":"system_did_wake"}"#),
            (.systemWillTerminate, #"{"domain":"system_will_terminate"}"#),
            (.foregroundAppChanged(bundleId: nil), #"{"action":{"bundle_id":null},"domain":"foreground_app_changed"}"#),
            (.mainWindowActiveChanged(active: false), #"{"action":{"active":false},"domain":"main_window_active_changed"}"#),
            (.setWorkbenchWindowVisible(visible: false), #"{"action":{"visible":false},"domain":"set_workbench_window_visible"}"#),
            (.setWorkbenchWindowVisible(visible: true), #"{"action":{"visible":true},"domain":"set_workbench_window_visible"}"#),
            (.header(.undo), #"{"action":"Undo","domain":"header"}"#),
            (.header(.setUiLanguage(language: .zhHans)), #"{"action":{"SetUiLanguage":{"language":"zh-Hans"}},"domain":"header"}"#),
            (.sidebar(.setBoardLayerProfile(layer: .five, profileId: nil)),
             #"{"action":{"SetBoardLayerProfile":{"layer":5,"profile_id":null}},"domain":"sidebar"}"#),
            (.sidebar(.setUsbStartupProfile(nil)), #"{"action":{"SetUsbStartupProfile":null},"domain":"sidebar"}"#),
            (.sidebar(.profile(.create(name: "A"))), #"{"action":{"Profile":{"Create":{"name":"A"}}},"domain":"sidebar"}"#),
            (.canvas(.selectLogicalSlot(3)), #"{"action":{"SelectLogicalSlot":3},"domain":"canvas"}"#),
            (.inspector(.captureShortcutChord(key: "k", modifiers: [.command, .shift])),
             #"{"action":{"CaptureShortcutChord":{"key":"k","modifiers":["Command","Shift"]}},"domain":"inspector"}"#),
            (.editor(.openMacroEditor(macroId: nil)), #"{"action":{"OpenMacroEditor":{"macro_id":null}},"domain":"editor"}"#),
            (.editor(.macroAppendEvent(.delay(ms: 25))), #"{"action":{"MacroAppendEvent":{"ms":25,"type":"delay"}},"domain":"editor"}"#),
            (.editor(.multiSetBranch(branch: .tap, target: .macro(actionId: "m"))),
             #"{"action":{"MultiSetBranch":{"branch":"Tap","target":{"Macro":{"action_id":"m"}}}},"domain":"editor"}"#),
            (.sessionStrip(.triggerTestLighting(nil)), #"{"action":{"TriggerTestLighting":null},"domain":"session_strip"}"#),
            (.statusMenu(.stagePresetImportBytes([0, 255])), #"{"action":{"StagePresetImportBytes":[0,255]},"domain":"status_menu"}"#),
            (.firmware(.check(channel: .prerelease)), #"{"action":{"Check":{"channel":"prerelease"}},"domain":"firmware"}"#),
            (.v070Hardware(.selectLayer(layer: 6)), #"{"action":{"SelectLayer":{"layer":6}},"domain":"v070_hardware"}"#),
            (.radial(.selectSector(2)), #"{"action":{"SelectSector":2},"domain":"radial"}"#),
        ]
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        for (command, expected) in cases {
            XCTAssertEqual(String(decoding: try encoder.encode(command), as: UTF8.self), expected)
        }
    }

    @MainActor
    func testCoreCommandLayerAndEditorRoundTrip() throws {
        let dir = try makeIsolatedTempDir("command-layer")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        let original = try XCTUnwrap(store.canvas.selectedLayerId)
        store.send(.inspector(.createCustomLayer(name: "Commands")))
        let created = try XCTUnwrap(store.canvas.selectedLayerId)
        XCTAssertNotEqual(created, original)
        XCTAssertEqual(store.inspector.inspectorLayerName, "Commands")
        store.send(.inspector(.renameSelectedLayer(name: "Renamed")))
        XCTAssertEqual(store.inspector.inspectorLayerName, "Renamed")
        store.send(.canvas(.selectLayer(original)))
        XCTAssertEqual(store.canvas.selectedLayerId, original)
        store.send(.canvas(.selectLayer(created)))
        XCTAssertEqual(store.canvas.selectedLayerId, created)
        store.send(.canvas(.selectLogicalSlot(3)))
        XCTAssertEqual(store.inspector.selectedLogicalSlot, 3)
        store.send(.inspector(.setActionSearchQuery("Build")))
        XCTAssertEqual(store.inspector.editableInspector?.actionSearchQuery, "Build")
        store.send(.inspector(.openEditor(.openMacroEditor(macroId: nil))))
        store.send(.editor(.macroAddTapKey(key: "a", delayMs: 25)))
        guard case .macroEditor(let draft) = store.activeModal else {
            return XCTFail("Expected the nested inspector command to open the macro editor")
        }
        XCTAssertEqual(draft.steps.count, 3)
        store.send(.editor(.closeModal))
        XCTAssertNil(store.activeModal)
        store.send(.inspector(.deleteSelectedLayer))
        XCTAssertFalse(store.sidebar.layerTabs.contains { $0.id == created })
        XCTAssertEqual(store.canvas.selectedLayerId, original)
    }

    @MainActor
    func testCoreCommandPreferencesAndHardwareRoundTrip() throws {
        let dir = try makeIsolatedTempDir("command-preferences")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        let silent = !store.header.silentAtLogin
        store.send(.header(.setSilentAtLogin(silent: silent)))
        XCTAssertEqual(store.header.silentAtLogin, silent)
        let radial = !store.statusMenu.radialMenuEnabled
        store.send(.statusMenu(.setRadialMenuEnabled(radial)))
        XCTAssertEqual(store.statusMenu.radialMenuEnabled, radial)
        let lighting = !store.sessionStrip.simpleLighting.lightingEnabled
        store.send(.sessionStrip(.setLightingEnabled(lighting)))
        XCTAssertEqual(store.sessionStrip.simpleLighting.lightingEnabled, lighting)
        store.send(.v070Hardware(.setAutoLayerSync(enabled: true)))
        XCTAssertTrue(store.v070Hardware.autoLayerSyncEnabled)
        store.send(.v070Hardware(.setSessionSaRgbSync(enabled: true)))
        XCTAssertTrue(store.v070Hardware.sessionSaRgbSyncEnabled)
        store.send(.sidebar(.previewBoardLayer(.five)))
        XCTAssertEqual(store.canvas.boardPreviewLayer, 5)
        store.send(.v070Hardware(.selectLayer(layer: 5)))
        XCTAssertNotNil(store.v070Hardware.lastError, "An isolated store must reject a decoded device write")
    }

    @MainActor
    func testCoreStoreInitialPresetsAndSidebarSwitch() throws {
        let dir = try makeIsolatedTempDir("presets")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        XCTAssertEqual(store.sidebar.sidebarRows.count, 6)
        XCTAssertEqual(store.sidebar.selectedDisplayName, "Antigravity")
        XCTAssertEqual(store.canvas.keycapCells.count, 13)
        XCTAssertNil(store.canvas.protectedLock)

        let localCodex = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.displayName == "Codex" }))
        XCTAssertFalse(localCodex.isProtectedOai)
        store.send(.sidebar(.selectProfile(localCodex.profileId)))
        XCTAssertEqual(store.sidebar.selectedDisplayName, "Codex")
        XCTAssertFalse(store.inspector.isProtectedLayer)

        store.send(.sidebar(.setShowOtherProfiles(true)))
        let codexRow = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.rawName == "Codex" }))
        XCTAssertTrue(codexRow.isProtectedOai)
        store.send(.sidebar(.selectProfile(codexRow.profileId)))
        XCTAssertEqual(store.sidebar.selectedDisplayName, codexRow.displayName)
        XCTAssertTrue(store.inspector.isProtectedLayer)
        XCTAssertEqual(store.canvas.protectedLock?.isLocked, true)

        store.send(.canvas(.unlockBySwitchingOrCreatingCustomLayer))
        XCTAssertFalse(store.inspector.isProtectedLayer)
        XCTAssertNil(store.canvas.protectedLock)
    }

    @MainActor
    func testCanvasSelectionWideKeyAndInspectorBinding() throws {
        let dir = try makeIsolatedTempDir("canvas")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        store.send(.canvas(.selectLogicalSlot(10)))
        XCTAssertEqual(store.canvas.selectedLogicalSlot, 10)
        XCTAssertEqual(store.canvas.bottomRowLayout, "split")
        XCTAssertEqual(store.canvas.keycapCells.count, 13)

        store.send(.canvas(.setBottomRowLayout(.merged)))
        XCTAssertEqual(store.canvas.bottomRowLayout, "merged")
        XCTAssertEqual(store.canvas.keycapCells.count, 12)

        store.send(.canvas(.setBottomRowLayout(.split)))
        store.send(.canvas(.selectLogicalSlot(11)))
        store.send(.inspector(.bindAppleFnKey))
        XCTAssertEqual(store.inspector.editableInspector?.isAppleFnBound, true)

        store.send(.inspector(.applyKeycapIcon(keycap: .mic, bindDefaultAction: false)))
        XCTAssertEqual(store.inspector.editableInspector?.selectedKeycap, "Mic")

        store.send(.inspector(.unassignSelectedSlot))
        XCTAssertEqual(store.inspector.editableInspector?.boundActionName, "未绑定")
    }

    @MainActor
    func testMacroAndLightingModalLifecycle() throws {
        let dir = try makeIsolatedTempDir("modals")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        store.send(.canvas(.selectLogicalSlot(6)))

        store.send(.editor(.openMacroEditor(macroId: nil)))
        guard case .macroEditor(let draftMacro) = store.activeModal else {
            return XCTFail("Expected macro editor modal to open")
        }
        XCTAssertEqual(draftMacro.steps.count, 0)

        store.send(.editor(.macroSetName("构建并测试")))
        store.send(.editor(.macroAddTapKey(key: "b", delayMs: 20)))
        guard case .macroEditor(let updatedMacro) = store.activeModal else {
            return XCTFail("Expected macro editor modal to remain open")
        }
        XCTAssertEqual(updatedMacro.name, "构建并测试")
        XCTAssertEqual(updatedMacro.steps.count, 3)

        store.send(.editor(.macroSave(bindToSelectedSlot: true)))
        XCTAssertNil(store.activeModal)
        XCTAssertEqual(store.inspector.editableInspector?.boundActionName, "构建并测试")
        XCTAssertEqual(store.inspector.editableInspector?.macros.count, 1)

        store.send(.editor(.openLightingEditor))
        guard case .lightingEditor = store.activeModal else {
            return XCTFail("Expected lighting editor modal to open")
        }
        store.send(.editor(.closeModal))
        XCTAssertNil(store.activeModal)

        store.send(.editor(.openMultiEditor(multiId: nil)))
        guard case .multiEditor(let multiDraft) = store.activeModal else {
            return XCTFail("Expected multi editor modal to open via Rust FFI")
        }
        XCTAssertEqual(multiDraft.branches.count, 4)
        if let firstAct = multiDraft.availableActions.first {
            store.send(.editor(.multiSetBranch(branch: .tap, target: .action(actionId: firstAct.id))))
        }
        if let firstMac = multiDraft.availableMacros.first {
            store.send(.editor(.multiSetBranch(branch: .hold, target: .macro(actionId: firstMac.id))))
        }
        guard case .multiEditor(let updatedMulti) = store.activeModal else {
            return XCTFail("Expected multi editor modal to remain open")
        }
        XCTAssertEqual(updatedMulti.branches.first(where: { $0.branch == "Tap" })?.targetKind, "Action")
        XCTAssertEqual(updatedMulti.branches.first(where: { $0.branch == "Hold" })?.targetKind, "Macro")
        store.send(.editor(.closeModal))
        XCTAssertNil(store.activeModal)

        store.send(.device(.openApplyPreparation))
        guard case .applyPreparation(let applyPrep) = store.activeModal else {
            return XCTFail("Expected apply preparation modal to open via Rust FFI")
        }
        XCTAssertFalse(applyPrep.documentId.isEmpty)
        store.send(.editor(.closeModal))
        XCTAssertNil(store.activeModal)
    }

    func testInstanceLockRejectsDuplicateUntilReleased() throws {
        let dir = try makeIsolatedTempDir("lock")
        defer { try? FileManager.default.removeItem(at: dir) }

        let first = dir.path.withCString { mi_core_acquire_instance_lock($0) }
        XCTAssertNotNil(first)
        defer {
            if let first {
                mi_core_release_instance_lock(first)
            }
        }

        let second = dir.path.withCString { mi_core_acquire_instance_lock($0) }
        XCTAssertNil(second)
    }

    @MainActor
    func testReconnectComparisonAndForegroundAppNullHandling() throws {
        let dir = try makeIsolatedTempDir("reconnect")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        store.send(.foregroundAppChanged(bundleId: nil))
        XCTAssertEqual(store.sidebar.sidebarRows.count, 6)

        store.send(.device(.openReconnectComparison))
        guard case .reconnectComparison = store.activeModal else {
            return XCTFail("Expected reconnect comparison modal to open")
        }
        store.send(.device(.resolveComparison(.keepLocal)))
        XCTAssertNil(store.activeModal)
    }

    @MainActor
    func testWorkbenchShowsAndRemovesCheatSheetWithoutReplacingStatusPreview() async throws {
        let dir = try makeIsolatedTempDir("cheat-sheet")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        let mainView = WorkbenchRootView(store: store)
        let statusView = StatusMenuPopoverView(store: store, onOpenMainWindow: {})
        let preview = try XCTUnwrap(statusView.visibleSubviews(ofType: PopoverMiniCheatSheetView.self).first)
        XCTAssertTrue(mainView.visibleSubviews(ofType: CheatSheetOverlayView.self).isEmpty)

        store.send(.overlay(.toggleCheatSheet))
        await drainProjection()
        mainView.layoutSubtreeIfNeeded()
        let overlay = try XCTUnwrap(mainView.visibleSubviews(ofType: CheatSheetOverlayView.self).first)
        XCTAssertEqual(overlay.frame, mainView.bounds)
        XCTAssertTrue(preview.isDescendant(of: statusView))

        store.send(.overlay(.closeCheatSheet))
        await drainProjection()
        XCTAssertNil(overlay.superview)
        XCTAssertTrue(mainView.visibleSubviews(ofType: CheatSheetOverlayView.self).isEmpty)
        XCTAssertTrue(preview.isDescendant(of: statusView))
    }

    @MainActor
    func testRenderInvalidationAndLatencyProfile() async throws {
        let dir = try makeIsolatedTempDir("perf")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        store.send(.canvas(.selectLogicalSlot(6)))
        let mainView = WorkbenchRootView(store: store)
        mainView.frame = NSRect(x: 0, y: 0, width: 1180, height: 740)
        let statusView = StatusMenuPopoverView(store: store, onOpenMainWindow: {})
        statusView.frame = NSRect(x: 0, y: 0, width: 340, height: 480)
        mainView.layoutSubtreeIfNeeded()
        statusView.layoutSubtreeIfNeeded()

        var searchInvalidations: [Set<String>] = []
        let searchStart = DispatchTime.now().uptimeNanoseconds
        for query in ["终", "终端", "终端命", "终端命令", ""] {
            let invalidated = trackSliceInvalidations(on: store) {
                store.send(.inspector(.setActionSearchQuery(query)))
            }
            searchInvalidations.append(invalidated)
            await drainProjection()
            let field = mainView.visibleSubviews(ofType: InputField.self).first {
                $0.accessibilityIdentifier() == AccessibilityID.inspectorActionSearch
            }
            XCTAssertEqual(field?.stringValue, query)
            mainView.layoutSubtreeIfNeeded()
            statusView.layoutSubtreeIfNeeded()
        }
        let searchElapsedMs = Double(DispatchTime.now().uptimeNanoseconds - searchStart) / 1_000_000.0
        print("PERF_METRIC inspector_search_5_steps ms=\(String(format: "%.2f", searchElapsedMs))")
        XCTAssertLessThan(searchElapsedMs, 5_000.0)
        for invalidated in searchInvalidations {
            XCTAssertEqual(
                invalidated,
                ["inspector"],
                "Inspector action search must invalidate only store.inspector, got \(invalidated)"
            )
        }

        var slotInvalidations: [Set<String>] = []
        let slotStart = DispatchTime.now().uptimeNanoseconds
        for slot in [1, 5, 8, 12] {
            let invalidated = trackSliceInvalidations(on: store) {
                store.send(.canvas(.selectLogicalSlot(UInt32(slot))))
            }
            slotInvalidations.append(invalidated)
            await drainProjection()
            let key = try XCTUnwrap(mainView.button(withID: AccessibilityID.boardKey(slot)))
            XCTAssertTrue(key.isAccessibilitySelected(), "Board did not render slot \(slot)")
            mainView.layoutSubtreeIfNeeded()
            statusView.layoutSubtreeIfNeeded()
        }
        let slotElapsedMs = Double(DispatchTime.now().uptimeNanoseconds - slotStart) / 1_000_000.0
        print("PERF_METRIC canvas_slot_select_4_steps ms=\(String(format: "%.2f", slotElapsedMs))")
        XCTAssertLessThan(slotElapsedMs, 5_000.0)
        for invalidated in slotInvalidations {
            XCTAssertEqual(
                invalidated,
                ["canvas", "inspector"],
                "Canvas slot selection must invalidate only store.canvas and store.inspector, got \(invalidated)"
            )
        }

        let noopStart = DispatchTime.now().uptimeNanoseconds
        let noopInvalidated = trackSliceInvalidations(on: store) {
            store.send(.canvas(.selectLogicalSlot(12)))
            store.send(.foregroundAppChanged(bundleId: nil))
            store.send(.mainWindowActiveChanged(active: true))
            store.pollHardware()
        }
        await drainProjection()
        mainView.layoutSubtreeIfNeeded()
        statusView.layoutSubtreeIfNeeded()
        let noopElapsedMs = Double(DispatchTime.now().uptimeNanoseconds - noopStart) / 1_000_000.0
        print("PERF_METRIC noop_events_4_steps ms=\(String(format: "%.2f", noopElapsedMs))")
        XCTAssertLessThan(noopElapsedMs, 5_000.0)
        XCTAssertTrue(
            noopInvalidated.isEmpty,
            "No-op dispatches and idle hardware polls must invalidate 0 domain slices, got \(noopInvalidated)"
        )

        mainView.layoutSubtreeIfNeeded()
        statusView.layoutSubtreeIfNeeded()
        XCTAssertNotNil(store.statusMenu.cheatSheetPreview)

        let liveAndOverlayInvalidated = trackSliceInvalidations(on: store) {
            store.send(.sessionStrip(.triggerTestLighting(.thinking)))
            store.send(.sessionStrip(.triggerTestLighting(.completed)))
            store.send(.sessionStrip(.triggerTestLighting(nil)))
            store.send(.inspector(.setActionSearchQuery("会话")))
            store.send(.inspector(.setActionSearchQuery("")))
            store.send(.canvas(.selectLogicalSlot(3)))
            store.send(.overlay(.toggleCheatSheet))
            XCTAssertTrue(store.overlay.cheatSheetVisible)
            mainView.layoutSubtreeIfNeeded()
            statusView.layoutSubtreeIfNeeded()
            store.send(.overlay(.closeCheatSheet))
            XCTAssertFalse(store.overlay.cheatSheetVisible)
            mainView.layoutSubtreeIfNeeded()
            statusView.layoutSubtreeIfNeeded()
        }
        XCTAssertTrue(liveAndOverlayInvalidated.contains("overlay"))
        XCTAssertTrue(liveAndOverlayInvalidated.contains("canvas"))
        XCTAssertTrue(liveAndOverlayInvalidated.contains("inspector"))
        XCTAssertFalse(
            liveAndOverlayInvalidated.contains("statusMenu"),
            "Status menu slice must not invalidate during live session strip, canvas selection, inspector search, or main overlay cheat-sheet toggles, got \(liveAndOverlayInvalidated)"
        )
    }

    @MainActor
    func testDomainSliceIsolationAndIdlePollZeroDecode() throws {
        let dir = try makeIsolatedTempDir("slice-isolation")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        let nav = WorkbenchNavigationModel()
        let updater = SoftwareUpdateController()
        let launchAtLogin = LaunchAtLoginController()
        let mainView = WorkbenchRootView(
            store: store,
            navigation: nav,
            updater: updater,
            launchAtLogin: launchAtLogin
        )
        mainView.frame = NSRect(x: 0, y: 0, width: 1180, height: 740)
        mainView.layoutSubtreeIfNeeded()

        store.send(.canvas(.selectLogicalSlot(0)))
        mainView.layoutSubtreeIfNeeded()

        let idleInvalidated = trackSliceInvalidations(on: store) {
            for _ in 0..<5 {
                store.pollHardware()
            }
        }
        mainView.layoutSubtreeIfNeeded()
        XCTAssertTrue(
            idleInvalidated.isEmpty,
            "Idle pollHardware() calls must invalidate 0 domain slices, got \(idleInvalidated)"
        )

        let initialFavorites = store.statusMenu.favorites2x2
        let initialLighting = store.statusMenu.lightingEnabled
        let statusMenuInvalidated = trackSliceInvalidations(on: store) {
            if let alternateProfileId = store.sidebar.sidebarRows.first(where: { $0.id != initialFavorites.first?.profileId })?.id {
                store.send(.statusMenu(.pinFavoriteSlot(slot: 0, profileId: alternateProfileId)))
                XCTAssertNotEqual(store.statusMenu.favorites2x2, initialFavorites)
            }
            store.send(.sessionStrip(.setLightingEnabled(!initialLighting)))
            XCTAssertEqual(store.statusMenu.lightingEnabled, !initialLighting)
            store.send(.statusMenu(.setRadialMenuEnabled(!store.statusMenu.radialMenuEnabled)))
        }
        mainView.layoutSubtreeIfNeeded()
        XCTAssertTrue(statusMenuInvalidated.contains("statusMenu"))
        XCTAssertFalse(
            statusMenuInvalidated.contains("inspector"),
            "Mutating statusMenu must not invalidate store.inspector, got \(statusMenuInvalidated)"
        )
        XCTAssertFalse(
            statusMenuInvalidated.contains("sidebar"),
            "Mutating statusMenu must not invalidate store.sidebar, got \(statusMenuInvalidated)"
        )
        XCTAssertFalse(
            statusMenuInvalidated.contains("overlay"),
            "Mutating statusMenu must not invalidate store.overlay, got \(statusMenuInvalidated)"
        )
        XCTAssertFalse(
            statusMenuInvalidated.contains("activeModal"),
            "Mutating statusMenu must not invalidate store.activeModal, got \(statusMenuInvalidated)"
        )

        let beforeSessionStrip = store.sessionStrip
        let sessionStripInvalidated = trackSliceInvalidations(on: store) {
            store.send(.sessionStrip(.setAutoOffTimeout(.fiveMinutes)))
            store.send(.sessionStrip(.setWorkingColor(.amberGold)))
            store.send(.sessionStrip(.triggerTestLighting(.thinking)))
            store.send(.sessionStrip(.triggerTestLighting(nil)))
        }
        XCTAssertNotEqual(store.sessionStrip, beforeSessionStrip)
        mainView.layoutSubtreeIfNeeded()
        XCTAssertTrue(sessionStripInvalidated.contains("sessionStrip"))
        XCTAssertFalse(
            sessionStripInvalidated.contains("inspector"),
            "Mutating sessionStrip must not invalidate store.inspector, got \(sessionStripInvalidated)"
        )
        XCTAssertFalse(
            sessionStripInvalidated.contains("sidebar"),
            "Mutating sessionStrip must not invalidate store.sidebar, got \(sessionStripInvalidated)"
        )
        XCTAssertFalse(
            sessionStripInvalidated.contains("overlay"),
            "Mutating sessionStrip must not invalidate store.overlay, got \(sessionStripInvalidated)"
        )

        let beforeShowOtherProfiles = store.sidebar.showOtherProfiles
        let sidebarInvalidated = trackSliceInvalidations(on: store) {
            store.send(.sidebar(.setShowOtherProfiles(!beforeShowOtherProfiles)))
        }
        XCTAssertEqual(store.sidebar.showOtherProfiles, !beforeShowOtherProfiles)
        mainView.layoutSubtreeIfNeeded()
        XCTAssertEqual(
            sidebarInvalidated,
            ["sidebar"],
            "Mutating sidebar.showOtherProfiles must invalidate only store.sidebar, got \(sidebarInvalidated)"
        )
    }

    @MainActor
    func testSixBoardLayersPreviewAndReassignWithoutActivation() throws {
        let dir = try makeIsolatedTempDir("board-layers")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        store.setUnifiedProfileMode(false)
        let active = store.sidebar.activeHostProfileId
        XCTAssertEqual(store.sidebar.boardLayers.layers.count, 6)
        XCTAssertEqual(store.sidebar.boardLayers.layers.map(\.displayName), ["Codex", "Antigravity", "DeepSeek Coder (DSH)", "Cursor", "未分配", "未分配"])
        XCTAssertEqual(store.sidebar.boardLayers.layers[0].owner, "Codex")
        XCTAssertEqual(store.sidebar.boardLayers.layers[3].owner, "MicroInput")
        let panel = BoardLayersPanel(store: store, board: store.sidebar.boardLayers)
        for slot in [4, 5, 6] {
            let picker = try XCTUnwrap(panel.button(withID: AccessibilityID.deviceBoardAssignment(slot)))
            let row = try XCTUnwrap(picker.superview?.superview)
            let labels = row.visibleSubviews(ofType: NSTextField.self).map(\.stringValue)
            XCTAssertEqual(labels.contains("切到此档位时由 Micro Input 接管"), slot == 4)
            if slot != 4 { XCTAssertTrue(labels.contains("未分配")) }
        }
        for (layer, leds) in [(4, [true,true,false]), (5, [false,true,true]), (6, [true,true,true])] {
            store.send(.sidebar(.previewBoardLayer(try XCTUnwrap(CoreCommand.BoardLayer(rawValue: layer)))))
            XCTAssertEqual(store.canvas.boardPreviewLayer, layer)
            XCTAssertEqual(store.canvas.touchLedStates, leds)
            XCTAssertEqual(store.sidebar.activeHostProfileId, active)
            XCTAssertNil(store.sidebar.boardLayers.observedLayer)
        }
        let native = try XCTUnwrap(store.sidebar.boardLayers.profileChoices.first(where: { $0.displayName == "Codex" }))
        store.send(.sidebar(.setBoardLayerProfile(layer: .five, profileId: native.profileId)))
        XCTAssertEqual(store.sidebar.boardLayers.layers[4].owner, "Codex")
        let assignmentIssue = try XCTUnwrap(store.sidebar.boardLayers.layers[4].assignmentIssue)
        XCTAssertTrue(assignmentIssue.contains("未接管时保留原厂按键"))
        XCTAssertTrue(assignmentIssue.contains("接管后按当前方案执行"))
        store.send(.sidebar(.setBoardLayerProfile(layer: .five, profileId: nil)))
        XCTAssertNil(store.sidebar.boardLayers.layers[4].profileId)
        store.send(.sidebar(.resetBoardLayerPlan))
        XCTAssertEqual(store.sidebar.boardLayers.layers[3].displayName, "Cursor")
        XCTAssertNil(store.sidebar.boardLayers.layers[5].profileId)
        XCTAssertEqual(store.sidebar.activeHostProfileId, active)
        store.send(.sidebar(.provisionBoardLayers))
        XCTAssertNil(store.sidebar.boardLayers.observedLayer)
        XCTAssertFalse(store.sidebar.boardLayers.applyBlockReason.isEmpty)
    }

    @MainActor
    func testAntigravityIdleBlueAndInProgressLightingConfig() throws {
        let dir = try makeIsolatedTempDir("lighting-ag")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        XCTAssertEqual(store.sidebar.selectedDisplayName, "Antigravity")
        XCTAssertTrue(store.sessionStrip.simpleLighting.lightingEnabled)
        XCTAssertTrue(store.sessionStrip.simpleLighting.autoSessionColor)
        XCTAssertTrue(store.sessionStrip.simpleLighting.onlyGlowOnAttentionOrCompleted)
        XCTAssertFalse(store.sessionStrip.simpleLighting.glowOnWorking)
        XCTAssertEqual(store.sessionStrip.attentionCount, 0)
        XCTAssertEqual(store.sessionStrip.simpleLighting.ambientColor, "OceanBlue")
        XCTAssertEqual(store.sessionStrip.simpleLighting.workingColor, "EmeraldGreen")
        XCTAssertEqual(L10n.tr("仅点亮待响应会话", .en), "Only light sessions needing response")
        XCTAssertEqual(L10n.tr("待审批呼吸并点亮底光，已完成常亮", .en), "Approval breathes with underglow; completed stays solid")
        XCTAssertEqual(L10n.tr("进行中的会话也亮呼吸灯", .en), "Also pulse running sessions")

        store.send(.sessionStrip(.triggerTestLighting(.completed)))
        XCTAssertEqual(store.sessionStrip.simpleLighting.manualPreviewPhase, "completed")
        XCTAssertEqual(store.canvas.underglowHex, "#0088FF")

        store.send(.sessionStrip(.triggerTestLighting(.thinking)))
        XCTAssertEqual(store.sessionStrip.simpleLighting.manualPreviewPhase, "thinking")
        XCTAssertEqual(store.canvas.underglowHex, "#00FF66")

        store.send(.sessionStrip(.setWorkingColor(.amberGold)))
        XCTAssertEqual(store.sessionStrip.simpleLighting.workingColor, "AmberGold")
        XCTAssertEqual(store.canvas.underglowHex, "#FFAA00")

        store.send(.sessionStrip(.triggerTestLighting(nil)))
        XCTAssertNil(store.sessionStrip.simpleLighting.manualPreviewPhase)
    }

    @MainActor
    func testSidebarProfileAndSurfaceSwitchDistinctnessAndSearchFocusIsolation() throws {
        let dir = try makeIsolatedTempDir("distinct-switch")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        var seenCanvasProfiles = Set<String>()
        var seenInspectorIdentities = Set<String>()

        for row in store.sidebar.sidebarRows {
            store.send(.sidebar(.selectProfile(row.profileId)))
            XCTAssertEqual(store.sidebar.selectedProfileId, row.profileId)
            XCTAssertEqual(store.canvas.selectedProfileId, row.profileId)
            XCTAssertEqual(store.canvas.selectedDisplayName, row.displayName)
            XCTAssertEqual(store.inspector.selectedProfileId, row.profileId)
            XCTAssertEqual(store.inspector.selectedDisplayName, row.displayName)
            seenCanvasProfiles.insert("\(store.canvas.selectedProfileId ?? ""):\(store.canvas.selectedDisplayName)")
            let lockOwner = store.inspector.protectedLock?.ownerClientName ?? "editable"
            seenInspectorIdentities.insert("\(store.inspector.selectedProfileId ?? ""):\(store.inspector.selectedDisplayName):\(lockOwner)")
        }
        XCTAssertEqual(seenCanvasProfiles.count, store.sidebar.sidebarRows.count)
        XCTAssertEqual(seenInspectorIdentities.count, store.sidebar.sidebarRows.count)

        let agRow = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.rawName == "Antigravity" }))
        store.send(.sidebar(.selectProfile(agRow.profileId)))

        for (surface, expectedSlot) in [("EncoderCcw", 13), ("EncoderCw", 14), ("EncoderPress", 15)] {
            store.send(.canvas(.selectSurface(try XCTUnwrap(CoreCommand.ControlSurfaceId(rawValue: surface)))))
            XCTAssertEqual(store.canvas.selectedSurface, surface)
            XCTAssertEqual(store.inspector.selectedSurface, surface)
            XCTAssertEqual(store.inspector.selectedLogicalSlot, expectedSlot)
        }

        for (dirName, expectedSlot) in [("North", 16), ("South", 18), ("West", 17), ("East", 19)] {
            store.send(.canvas(.selectJoystickDirection(try XCTUnwrap(CoreCommand.JoystickDirection8(rawValue: dirName)))))
            XCTAssertEqual(store.canvas.selectedSurface, "Joystick")
            XCTAssertEqual(store.canvas.selectedJoystickDirection, dirName)
            XCTAssertEqual(store.inspector.selectedJoystickDirection, dirName)
            XCTAssertEqual(store.inspector.selectedLogicalSlot, expectedSlot)
        }

        store.send(.canvas(.selectLogicalSlot(6)))
        store.send(.inspector(.setActionSearchQuery("保存文件")))
        XCTAssertEqual(store.inspector.selectedLogicalSlot, 6)
        XCTAssertEqual(store.inspector.editableInspector?.actionSearchQuery, "保存文件")
        let firstAction = try XCTUnwrap(store.inspector.editableInspector?.filteredActions.first)

        store.send(.device(.simulateKeyPress(bindingId: "AG00")))
        XCTAssertEqual(store.inspector.selectedLogicalSlot, 6)
        XCTAssertEqual(store.inspector.selectedSurface, "Key6")
        XCTAssertEqual(store.inspector.editableInspector?.actionSearchQuery, "保存文件")

        store.send(.inspector(.assignCatalogAction(firstAction.actionId)))
        XCTAssertEqual(store.inspector.editableInspector?.boundActionId, firstAction.actionId)

        store.send(.inspector(.setActionSearchQuery("")))
        store.send(.device(.simulateKeyPress(bindingId: "AG00")))
        XCTAssertEqual(store.inspector.selectedLogicalSlot, 0)
        XCTAssertEqual(store.inspector.selectedSurface, "Key0")
    }

    @MainActor
    func testUpdateLaunchPolicyAndSoftwareUpdateControllerLifecycle() throws {
        let validKey = "lwr8Uv2vLk5q4IOem6pjd3V5/EF9aHb2kx/4pzIfKJc="
        let validFeed = "https://github.com/semantic-craft/micro-input/releases/latest/download/appcast.xml"
        let prodIdentity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: "craft.semantic.micro-input.dev",
            feedURLString: validFeed,
            publicEDKey: validKey,
            automaticallyChecksDefault: true
        )
        XCTAssertEqual(prodIdentity.displayVersionLabel, "v0.5.0 (5)")

        XCTAssertEqual(
            UpdateLaunchPolicy.evaluate(
                identity: prodIdentity,
                bundlePath: "/Applications/Micro Input.app",
                environment: [:]
            ),
            .ready
        )

        if case .isolated = UpdateLaunchPolicy.evaluate(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_DISABLE_UPDATER": "1"]
        ) {} else {
            XCTFail("Expected MI_DISABLE_UPDATER=1 to isolate updater")
        }

        if case .isolated = UpdateLaunchPolicy.evaluate(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_SYNTHETIC_SCENARIO": "host-execution"]
        ) {} else {
            XCTFail("Expected MI_SYNTHETIC_SCENARIO to isolate updater")
        }

        if case .isolated = UpdateLaunchPolicy.evaluate(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_DOCUMENT_DIR": "/tmp/mi-isolated-docs"]
        ) {} else {
            XCTFail("Expected MI_DOCUMENT_DIR to isolate updater")
        }

        if case .isolated = UpdateLaunchPolicy.evaluate(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: [:],
            arguments: ["/Applications/Micro Input.app/Contents/MacOS/MicroInput", "--isolated"]
        ) {} else {
            XCTFail("Expected --isolated argument to isolate updater")
        }

        if case .isolated = UpdateLaunchPolicy.evaluate(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: [:],
            arguments: ["/Applications/Micro Input.app/Contents/MacOS/MicroInput", "--verify"]
        ) {} else {
            XCTFail("Expected --verify argument to isolate updater")
        }

        for buildBundlePath in [
            "/workspace/micro-input/target/MicroInput.app",
            "/workspace/micro-input/app/MicroInput/.build/release/MicroInput.app",
        ] {
            if case .isolated = UpdateLaunchPolicy.evaluate(
                identity: prodIdentity,
                bundlePath: buildBundlePath,
                environment: [:]
            ) {} else {
                XCTFail("Expected \(buildBundlePath) to isolate updater")
            }
        }

        if case .isolated = UpdateLaunchPolicy.evaluate(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: ["XCTestConfigurationFilePath": "/tmp/test.xctestconfiguration"]
        ) {} else {
            XCTFail("Expected XCTestConfigurationFilePath to isolate updater")
        }

        let qaIdentity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: "com.semanticcraft.microinput.qa.99",
            feedURLString: validFeed,
            publicEDKey: validKey
        )
        if case .isolated = UpdateLaunchPolicy.evaluate(
            identity: qaIdentity,
            bundlePath: "/Applications/Micro Input QA.app",
            environment: [:]
        ) {} else {
            XCTFail("Expected QA bundle id to isolate updater")
        }

        for badBundlePath in [
            "/private/var/folders/xx/AppTranslocation/123/d/Micro Input.app",
            "/Volumes/Micro Input/Micro Input.app",
            "/tmp/MicroInput",
        ] {
            if case .unavailable = UpdateLaunchPolicy.evaluate(
                identity: prodIdentity,
                bundlePath: badBundlePath,
                environment: [:]
            ) {} else {
                XCTFail("Expected \(badBundlePath) to mark updater unavailable")
            }
        }

        let insecureFeedIdentity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: "craft.semantic.micro-input.dev",
            feedURLString: "http://example.com/appcast.xml",
            publicEDKey: validKey
        )
        if case .unavailable = UpdateLaunchPolicy.evaluate(
            identity: insecureFeedIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: [:]
        ) {} else {
            XCTFail("Expected non-HTTPS feed URL to mark updater unavailable")
        }

        let badKeyIdentity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: "craft.semantic.micro-input.dev",
            feedURLString: validFeed,
            publicEDKey: "c2hvcnQ="
        )
        if case .unavailable = UpdateLaunchPolicy.evaluate(
            identity: badKeyIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: [:]
        ) {} else {
            XCTFail("Expected short Ed25519 key to mark updater unavailable")
        }

        var factoryCalls = 0
        let fakeDriver = FakeSoftwareUpdateDriver()
        let isolatedController = SoftwareUpdateController(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_DISABLE_UPDATER": "1"],
            driverFactory: {
                factoryCalls += 1
                return fakeDriver
            }
        )
        isolatedController.startIfPermitted()
        isolatedController.setAutomaticallyChecks(true)
        isolatedController.checkForUpdates()
        XCTAssertEqual(factoryCalls, 0)
        XCTAssertFalse(isolatedController.canCheckForUpdates)
        XCTAssertFalse(isolatedController.automaticallyChecksForUpdates)

        let readyController = SoftwareUpdateController(
            identity: prodIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: [:],
            arguments: [],
            driverFactory: {
                factoryCalls += 1
                return fakeDriver
            }
        )
        XCTAssertEqual(readyController.serviceStatus, .ready)
        XCTAssertEqual(factoryCalls, 0)

        readyController.startIfPermitted()
        readyController.startIfPermitted()
        XCTAssertEqual(factoryCalls, 1)
        XCTAssertEqual(fakeDriver.startCalls, 1)
        XCTAssertTrue(readyController.canCheckForUpdates)
        XCTAssertTrue(readyController.automaticallyChecksForUpdates)

        readyController.setAutomaticallyChecks(false)
        XCTAssertFalse(fakeDriver.automaticallyChecksForUpdates)
        XCTAssertFalse(readyController.automaticallyChecksForUpdates)

        let fixedDate = Date(timeIntervalSince1970: 1_762_000_000)
        fakeDriver.lastUpdateCheckDate = fixedDate
        readyController.checkForUpdates()
        XCTAssertEqual(fakeDriver.checkCalls, 1)
        XCTAssertEqual(readyController.lastUpdateCheckDate, fixedDate)
        XCTAssertTrue(readyController.lastCheckSummary.hasPrefix("上次检查："))

        let nav = WorkbenchNavigationModel()
        XCTAssertEqual(nav.destination, .keyboard)
        nav.openGeneral()
        XCTAssertEqual(nav.destination, .general)

        let dir = try makeIsolatedTempDir("engine-version")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        XCTAssertEqual(store.header.engineVersion, "0.15.4")
    }

    func testUpdateLaunchPolicyResolvesSymlinksRejectsEphemeralBundlesAndWrongBundleId() throws {
        let validFeed = "https://github.com/semantic-craft/micro-input/releases/latest/download/appcast.xml"
        let validKey = Data(repeating: 7, count: 32).base64EncodedString()
        let prodIdentity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: LaunchAtLoginPolicy.productionBundleIdentifier,
            feedURLString: validFeed,
            publicEDKey: validKey
        )

        let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            .appendingPathComponent(".mi-update-symlink-\(UUID().uuidString)")
        let ephemeralTarget = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-ephemeral-upd-\(UUID().uuidString)/Micro Input.app")
        defer {
            try? FileManager.default.removeItem(at: root)
            try? FileManager.default.removeItem(at: ephemeralTarget.deletingLastPathComponent())
        }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: ephemeralTarget, withIntermediateDirectories: true)
        let symlinkApp = root.appendingPathComponent("Micro Input.app")
        try FileManager.default.createSymbolicLink(at: symlinkApp, withDestinationURL: ephemeralTarget)

        if case .isolated(reason: .ephemeralBuildBundle) = UpdateLaunchPolicy.evaluate(
            identity: prodIdentity,
            bundlePath: symlinkApp.path,
            environment: [:],
            arguments: []
        ) {} else {
            XCTFail("Expected symlink to ephemeral /var/folders or /tmp .app bundle to isolate updater")
        }

        for ephemeralAppPath in [
            "/tmp/Micro Input.app",
            "/private/tmp/Micro Input.app",
            "/var/folders/xx/yy/T/Micro Input.app",
            "/Users/example/work/.scratch/qa-runs/1/Micro Input.app",
        ] {
            if case .isolated(reason: .ephemeralBuildBundle) = UpdateLaunchPolicy.evaluate(
                identity: prodIdentity,
                bundlePath: ephemeralAppPath,
                environment: [:],
                arguments: []
            ) {} else {
                XCTFail("Expected \(ephemeralAppPath) to isolate updater as ephemeralBuildBundle")
            }
        }

        let foreignIdentity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: "com.example.other",
            feedURLString: validFeed,
            publicEDKey: validKey
        )
        XCTAssertEqual(
            UpdateLaunchPolicy.evaluate(
                identity: foreignIdentity,
                bundlePath: "/Applications/Micro Input.app",
                environment: [:],
                arguments: []
            ),
            .unavailable(reason: .wrongBundleIdentifier(actual: "com.example.other"))
        )
    }

    @MainActor
    func testCoreStoreDeinitFromBackgroundAndMainThreadCleansUpSafely() throws {
        final class WeakStoreBox {
            weak var store: CoreStore?
            init(_ store: CoreStore?) { self.store = store }
        }
        final class SendableStoreTransfer: @unchecked Sendable {
            var store: CoreStore?
            init(_ store: CoreStore?) { self.store = store }
        }

        let dir = try makeIsolatedTempDir("corestore-deinit")
        defer { try? FileManager.default.removeItem(at: dir) }

        var mainStore: CoreStore? = CoreStore(isolatedDirectory: dir.path, pollInIsolation: true)
        let mainBox = WeakStoreBox(mainStore)
        XCTAssertNotNil(mainBox.store)
        mainStore = nil
        XCTAssertNil(mainBox.store)

        let bgTransfer = SendableStoreTransfer(CoreStore(isolatedDirectory: dir.path, pollInIsolation: true))
        let bgBox = WeakStoreBox(bgTransfer.store)
        XCTAssertNotNil(bgBox.store)

        let releasedOnBg = XCTestExpectation(description: "Released CoreStore off main thread")
        DispatchQueue.global(qos: .utility).async {
            bgTransfer.store = nil
            releasedOnBg.fulfill()
        }
        wait(for: [releasedOnBg], timeout: 5.0)

        let mainDrained = XCTestExpectation(description: "Main queue processed deferred teardown")
        DispatchQueue.main.async {
            mainDrained.fulfill()
        }
        wait(for: [mainDrained], timeout: 5.0)
        XCTAssertNil(bgBox.store)
    }

    @MainActor
    func testProfileLockAndAccessibilitySlicesRoundtrip() throws {
        let dir = try makeIsolatedTempDir("profile-lock-slices")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        store.setUnifiedProfileMode(false)

        XCTAssertFalse(store.sidebar.isProfileLocked)
        XCTAssertNil(store.sidebar.lockedProfileId)
        XCTAssertTrue(store.header.accessibilityTrusted)
        XCTAssertTrue(store.statusMenu.accessibilityTrusted)

        let rows = store.sidebar.sidebarRows
        XCTAssertGreaterThanOrEqual(rows.count, 2)
        let firstId = rows[0].profileId
        let secondId = rows[1].profileId

        store.send(.sidebar(.browseProfile(firstId)))
        store.send(.sidebar(.setProfileLocked(true)))
        XCTAssertTrue(store.sidebar.isProfileLocked)
        XCTAssertTrue(store.statusMenu.isProfileLocked)
        XCTAssertEqual(store.sidebar.lockedProfileId, firstId)
        XCTAssertEqual(store.statusMenu.lockedProfileId, firstId)
        XCTAssertEqual(store.statusMenu.routingModeSummary, "已锁定 · 忽略前台切换与外部干扰")

        store.send(.sidebar(.selectProfile(secondId)))
        XCTAssertTrue(store.sidebar.isProfileLocked)
        XCTAssertEqual(store.sidebar.lockedProfileId, secondId)
        XCTAssertEqual(store.statusMenu.lockedProfileId, secondId)

        store.send(.statusMenu(.setProfileLocked(false)))
        XCTAssertFalse(store.sidebar.isProfileLocked)
        XCTAssertFalse(store.statusMenu.isProfileLocked)
        XCTAssertNil(store.statusMenu.lockedProfileId)

        let activeHostBefore = store.sidebar.activeHostProfileId
        let activeNameBefore = store.statusMenu.activeProfileName
        for bundleId in ["com.openai.codex", "com.deepseek.dsh"] {
            store.send(.foregroundAppChanged(bundleId: bundleId))
            XCTAssertEqual(store.sidebar.activeHostProfileId, activeHostBefore)
            XCTAssertEqual(store.statusMenu.activeProfileName, activeNameBefore)
        }

        store.send(.statusMenu(.setProfileLocked(true)))
        XCTAssertTrue(store.statusMenu.isProfileLocked)
        store.send(.statusMenu(.setProfileLocked(false)))
        XCTAssertFalse(store.statusMenu.isProfileLocked)

        store.send(.statusMenu(.setHostExecutionEnabled(false)))
        XCTAssertFalse(store.statusMenu.hostExecutionEnabled)
        XCTAssertEqual(store.statusMenu.routingModeSummary, "已暂停软件按键映射")
        store.send(.statusMenu(.setHostExecutionEnabled(true)))
        XCTAssertTrue(store.statusMenu.hostExecutionEnabled)
        XCTAssertEqual(store.statusMenu.routingModeSummary, "手动选择方案 · 按键映射已启用")

        store.send(.statusMenu(.openAccessibilitySettings))
        XCTAssertEqual(store.footer.statusMessage, "已打开 macOS 辅助功能权限设置")
        store.send(.header(.openAccessibilitySettings))
        XCTAssertEqual(store.footer.statusMessage, "已打开 macOS 辅助功能权限设置")
    }

    func testAgentProfileKindMapsCodexVariantsToLiveSessionSlots() {
        for name in ["Codex", "Codex · Micro Input", "Codex · 原生"] {
            let kind = AgentProfileKind.from(profileName: name)
            XCTAssertEqual(kind, .codex)
            XCTAssertTrue(kind.supportsLiveSessionSlots)
        }

        let custom = AgentProfileKind.from(profileName: "Custom")
        XCTAssertEqual(custom, .custom)
        XCTAssertFalse(custom.supportsLiveSessionSlots)

        for name in ["Grok Bot", "GrokBot", "grokbot"] {
            let kind = AgentProfileKind.from(profileName: name)
            XCTAssertEqual(kind, .grokBot)
            XCTAssertFalse(kind.supportsLiveSessionSlots)
        }
        XCTAssertEqual(AgentProfileKind.from(profileName: "Rex"), .rex)
        XCTAssertEqual(DesktopAgent.named("Rex")?.bundleID, "com.superlogical.rex")
        XCTAssertNil(DesktopAgent.named("Grok Bot"))
    }

    @MainActor
    func testRexProfileProjectsNavigationAndReservedControls() throws {
        let dir = try makeIsolatedTempDir("rex-starter")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        let row = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.displayName == "Rex" }))
        XCTAssertEqual(row.badgeMonogram, "RX")
        store.send(.sidebar(.selectProfile(row.profileId)))

        let byBinding = Dictionary(uniqueKeysWithValues: store.canvas.keycapCells.map { ($0.bindingId, $0) })
        for binding in ["AG00", "AG01", "AG02", "AG03", "AG04", "AG05", "AG06", "AG09", "AG12"] {
            XCTAssertEqual(byBinding[binding]?.isAvailable, true)
        }
        for binding in ["AG07", "AG08", "AG11"] {
            XCTAssertEqual(byBinding[binding]?.isAvailable, false)
        }
    }

    @MainActor
    func testCodexDialPresetsAndGlyphInference() throws {
        let dir = try makeIsolatedTempDir("codex-dial")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        let codexRow = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.displayName == "Codex" }))
        store.send(.sidebar(.selectProfile(codexRow.profileId)))
        store.send(.canvas(.unlockBySwitchingOrCreatingCustomLayer))

        store.send(.canvas(.applyKnobJoystickPreset(.codexReasoningEffortAndSpeed)))
        XCTAssertEqual(store.canvas.encoderCcwLabel, "Codex · 降低推理档位")
        XCTAssertEqual(store.canvas.encoderCwLabel, "Codex · 提高推理档位")
        XCTAssertEqual(store.canvas.encoderPressLabel, "Fast")

        store.send(.canvas(.applyKnobJoystickPreset(.codexScrollChatAndBottom)))
        XCTAssertEqual(store.canvas.encoderCcwLabel, "Codex · 向上滚动对话")
        XCTAssertEqual(store.canvas.encoderCwLabel, "Codex · 向下滚动对话")
        XCTAssertEqual(store.canvas.encoderPressLabel, "跳到底部")

        XCTAssertEqual(CodexKeycapId(rustVariant: "MindPlus"), .mindPlus)
        XCTAssertEqual(CodexKeycapId(rustVariant: "MindMinus"), .mindMinus)
        XCTAssertEqual(CodexKeycapId(rustVariant: "Fast"), .fast)
        XCTAssertEqual(CodexKeycapId(rustVariant: "Download"), .download)

        store.send(.canvas(.applyKnobJoystickPreset(.mousePointerAndScroll)))
        XCTAssertEqual(store.canvas.encoderCcwLabel, "鼠标滚轮向上")
        XCTAssertEqual(store.canvas.encoderCwLabel, "鼠标滚轮向下")
        XCTAssertEqual(store.canvas.encoderPressLabel, "切换档位")
    }

    @MainActor
    func testInspectorJoystickDualModeSwitchAndViewLayout() throws {
        let dir = try makeIsolatedTempDir("joystick-dual-mode")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        let agRow = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.displayName == "Antigravity" }))
        store.send(.sidebar(.selectProfile(agRow.profileId)))
        store.send(.canvas(.selectSurface(.joystick)))

        XCTAssertEqual(store.inspector.editableInspector?.joystickMode, "logical_sectors")
        XCTAssertFalse(store.inspector.editableInspector?.joystickModeSummary.isEmpty ?? true)
        XCTAssertEqual(store.canvas.joystickModeLabel, "8向摇杆")

        let renderHost = {
            let view = CreatorMicroInlineInspectorView(
                store: store,
                agentKind: .antigravity,
                onOpenFullActionLibrary: {},
                onOpenMacroLibrary: {}
            )
            let host = view.sizedForTest(width: 340, height: 640)
            host.layoutSubtreeIfNeeded()
            XCTAssertGreaterThan(host.fittingSize.height, 200)
            XCTAssertLessThanOrEqual(host.fittingSize.width, 340.5)
        }
        renderHost()

        store.send(.inspector(.setJoystickMode(.mouse)))
        XCTAssertEqual(store.inspector.editableInspector?.joystickMode, "mouse")
        XCTAssertEqual(store.canvas.joystickModeLabel, "硬件指针")
        renderHost()

        store.send(.inspector(.setJoystickMode(.scroll)))
        XCTAssertEqual(store.inspector.editableInspector?.joystickMode, "scroll")
        XCTAssertEqual(store.canvas.joystickModeLabel, "硬件滚轮")

        store.send(.inspector(.setJoystickMode(.source)))
        XCTAssertEqual(store.inspector.editableInspector?.joystickMode, "source")
        XCTAssertEqual(store.canvas.joystickModeLabel, "8向摇杆")

        store.send(.inspector(.setJoystickMode(.logicalSectors)))
        XCTAssertEqual(store.inspector.editableInspector?.joystickMode, "logical_sectors")
        XCTAssertEqual(store.canvas.joystickModeLabel, "8向摇杆")
        renderHost()
    }

    @MainActor
    func testPowerStatusAndCandidateDeviceSliceIsolationAndDecoding() throws {
        let withSerial = CandidateDeviceModel(path: "/dev/hid1", product: "Creator Micro 2", serialNumber: "  SN-01 ", displayLabel: "CM2 · SN-01")
        XCTAssertEqual(withSerial.selectorKey, "SN-01")
        XCTAssertEqual(withSerial.id, "SN-01")

        let noSerial = CandidateDeviceModel(path: "IOService:/USB/1", product: "Creator Micro 2", serialNumber: "  ")
        XCTAssertEqual(noSerial.selectorKey, "IOService:/USB/1")

        let badgeJson: [String: Any] = [
            "battery_percent": 88,
            "is_charging": true,
            "line_powered": true,
            "usb_host_hold": true,
            "usb_mode": "usb.host 保持",
            "pm_mode": "idle",
            "host_sleep_status": "awake",
            "summary_label": "88% 充电中 · usb.host 保持 · 待机",
        ]
        let candidatesJson: [[String: Any]] = [
            [
                "path": "IOService:/USB/Alpha",
                "product": "Creator Micro 2",
                "serial_number": "SN-ALPHA",
                "display_label": "Creator Micro 2 (SN-ALPHA)",
                "is_connected": true,
                "is_preferred": true,
            ],
            [
                "path": "IOService:/USB/Beta",
                "product": "Creator Micro 2",
                "serial_number": "SN-BETA",
                "display_label": "Creator Micro 2 (SN-BETA)",
                "is_connected": false,
                "is_preferred": false,
            ],
        ]

        let rootJson: [String: Any] = [
            "header": [
                "engine_version": "0.2.0",
                "power_status": badgeJson,
                "candidate_devices": candidatesJson,
                "preferred_device_serial": "SN-ALPHA",
            ],
            "status_menu": [
                "active_profile_name": "Antigravity",
                "power_status": badgeJson,
                "candidate_devices": candidatesJson,
                "preferred_device_serial": "SN-ALPHA",
            ],
        ]
        let parsed = decodeProjection(rootJson)
        let headerSlice = parsed.header
        let statusSlice = parsed.statusMenu
        XCTAssertEqual(headerSlice.powerStatus?.summaryLabel, "88% 充电中 · usb.host 保持 · 待机")
        XCTAssertEqual(statusSlice.powerStatus, headerSlice.powerStatus)
        XCTAssertEqual(headerSlice.candidateDevices.count, 2)
        XCTAssertEqual(statusSlice.candidateDevices, headerSlice.candidateDevices)
        XCTAssertEqual(headerSlice.preferredDeviceSerial, "SN-ALPHA")
        XCTAssertEqual(statusSlice.preferredDeviceSerial, "SN-ALPHA")

        let baseSidebar = parsed.sidebar
        let baseCanvas = parsed.canvas
        let baseOverlay = parsed.overlay
        let baseFooter = parsed.footer

        var changed = rootJson
        changed["header"] = [
            "power_status": ["summary_label": "92% · 跟随宿主"],
            "preferred_device_serial": "SN-BETA",
            "candidate_devices": candidatesJson,
        ]
        let mutated = decodeProjection(changed)
        XCTAssertNotEqual(mutated.header, headerSlice)
        XCTAssertNotEqual(mutated.statusMenu, statusSlice)
        XCTAssertEqual(mutated.sidebar, baseSidebar)
        XCTAssertEqual(mutated.canvas, baseCanvas)
        XCTAssertEqual(mutated.overlay, baseOverlay)
        XCTAssertEqual(mutated.footer, baseFooter)

        let stripHost = StatusMenuHardwareStrip(
            powerStatus: parsed.header.powerStatus,
            candidates: parsed.header.candidateDevices,
            onSelect: { _ in }
        )
            .sizedForTest(width: 320)
        stripHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(stripHost.fittingSize.width, 320.5)
        XCTAssertGreaterThan(stripHost.fittingSize.height, 20)

        let narrowStripHost = StatusMenuHardwareStrip(
            powerStatus: parsed.header.powerStatus,
            candidates: parsed.header.candidateDevices,
            onSelect: { _ in }
        )
            .sizedForTest(width: 240)
        narrowStripHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(narrowStripHost.fittingSize.width, 240.5)
        XCTAssertGreaterThan(narrowStripHost.fittingSize.height, 44)
    }

    @MainActor
    func testHonestEquatableMultiTargetAndHeaderAuthority() throws {
        let dir = try makeIsolatedTempDir("honest-equatable")
        defer { try? FileManager.default.removeItem(at: dir) }

        let baseMulti = MultiEditorModel(
            multiId: "m-1",
            name: "TapHold",
            termMs: 200,
            branches: [
                MultiBranchModel(
                    branch: "Tap",
                    title: "短按",
                    targetKind: "Action",
                    targetId: "act-1",
                    targetDisplayName: "复制"
                )
            ],
            bindToSelectedSlot: true,
            targetSlot: 0,
            availableActions: [MultiTargetOptionModel(id: "act-1", label: "复制")],
            availableMacros: [MultiTargetOptionModel(id: "mac-1", label: "宏一")],
            referenceSummaries: ["AG00"],
            validationError: nil
        )
        XCTAssertNotEqual(
            baseMulti,
            MultiEditorModel(
                multiId: baseMulti.multiId,
                name: baseMulti.name,
                termMs: baseMulti.termMs,
                branches: baseMulti.branches,
                bindToSelectedSlot: baseMulti.bindToSelectedSlot,
                targetSlot: baseMulti.targetSlot,
                availableActions: [MultiTargetOptionModel(id: "act-2", label: "粘贴")],
                availableMacros: baseMulti.availableMacros,
                referenceSummaries: baseMulti.referenceSummaries,
                validationError: baseMulti.validationError
            )
        )
        XCTAssertNotEqual(
            baseMulti,
            MultiEditorModel(
                multiId: baseMulti.multiId,
                name: baseMulti.name,
                termMs: baseMulti.termMs,
                branches: baseMulti.branches,
                bindToSelectedSlot: baseMulti.bindToSelectedSlot,
                targetSlot: baseMulti.targetSlot,
                availableActions: baseMulti.availableActions,
                availableMacros: [MultiTargetOptionModel(id: "mac-2", label: "宏二")],
                referenceSummaries: baseMulti.referenceSummaries,
                validationError: baseMulti.validationError
            )
        )
        XCTAssertNotEqual(
            baseMulti,
            MultiEditorModel(
                multiId: baseMulti.multiId,
                name: baseMulti.name,
                termMs: baseMulti.termMs,
                branches: baseMulti.branches,
                bindToSelectedSlot: false,
                targetSlot: baseMulti.targetSlot,
                availableActions: baseMulti.availableActions,
                availableMacros: baseMulti.availableMacros,
                referenceSummaries: baseMulti.referenceSummaries,
                validationError: baseMulti.validationError
            )
        )
        XCTAssertNotEqual(
            baseMulti,
            MultiEditorModel(
                multiId: baseMulti.multiId,
                name: baseMulti.name,
                termMs: baseMulti.termMs,
                branches: baseMulti.branches,
                bindToSelectedSlot: baseMulti.bindToSelectedSlot,
                targetSlot: 2,
                availableActions: baseMulti.availableActions,
                availableMacros: baseMulti.availableMacros,
                referenceSummaries: baseMulti.referenceSummaries,
                validationError: baseMulti.validationError
            )
        )
        XCTAssertNotEqual(
            baseMulti,
            MultiEditorModel(
                multiId: baseMulti.multiId,
                name: baseMulti.name,
                termMs: baseMulti.termMs,
                branches: baseMulti.branches,
                bindToSelectedSlot: baseMulti.bindToSelectedSlot,
                targetSlot: baseMulti.targetSlot,
                availableActions: baseMulti.availableActions,
                availableMacros: baseMulti.availableMacros,
                referenceSummaries: ["AG00", "AG01"],
                validationError: baseMulti.validationError
            )
        )

        let baseSlot = SessionSlotModel(
            slotIndex: 0,
            keyBindingId: "AG00",
            mode: "pinned",
            status: "idle",
            kind: "codex",
            agentMonogram: "CX",
            title: "Session 0",
            subtitle: "Ready",
            isUnreadBlueDot: false,
            isWorkingAnimated: false,
            isBoundToTopKey: true,
            ledColorHex: "#14C76B",
            hasAssignedPlace: false
        )
        XCTAssertNotEqual(
            baseSlot,
            SessionSlotModel(
                slotIndex: baseSlot.slotIndex,
                keyBindingId: baseSlot.keyBindingId,
                mode: baseSlot.mode,
                status: baseSlot.status,
                kind: baseSlot.kind,
                agentMonogram: "AG",
                title: baseSlot.title,
                subtitle: baseSlot.subtitle,
                isUnreadBlueDot: baseSlot.isUnreadBlueDot,
                isWorkingAnimated: baseSlot.isWorkingAnimated,
                isBoundToTopKey: baseSlot.isBoundToTopKey,
                ledColorHex: baseSlot.ledColorHex,
                hasAssignedPlace: baseSlot.hasAssignedPlace
            )
        )
        XCTAssertNotEqual(
            baseSlot,
            SessionSlotModel(
                slotIndex: baseSlot.slotIndex,
                keyBindingId: baseSlot.keyBindingId,
                mode: baseSlot.mode,
                status: baseSlot.status,
                kind: baseSlot.kind,
                agentMonogram: baseSlot.agentMonogram,
                title: baseSlot.title,
                subtitle: baseSlot.subtitle,
                isUnreadBlueDot: baseSlot.isUnreadBlueDot,
                isWorkingAnimated: baseSlot.isWorkingAnimated,
                isBoundToTopKey: baseSlot.isBoundToTopKey,
                ledColorHex: baseSlot.ledColorHex,
                hasAssignedPlace: true
            )
        )

        let store = CoreStore(isolatedDirectory: dir.path)
        func makeMultiRoot(_ actions: [[String: String]]) -> [String: Any] {
            [
                "active_modal": [
                    "MultiEditor": [
                        "multi_id": "m-1",
                        "name": "TapHold",
                        "term_ms": 200,
                        "branches": [],
                        "bind_to_selected_slot": true,
                        "target_slot": 0,
                        "available_actions": actions,
                        "available_macros": [["id": "mac-1", "label": "宏一"]],
                        "reference_summaries": ["AG00"],
                    ]
                ]
            ]
        }

        store.commitDomainSlices(from: decodeProjection(makeMultiRoot([
            ["id": "act-1", "label": "复制"]
        ])))
        guard case let .multiEditor(firstModal)? = store.activeModal else {
            return XCTFail("Expected multiEditor activeModal after first commit")
        }
        XCTAssertEqual(firstModal.availableActions, [MultiTargetOptionModel(id: "act-1", label: "复制")])

        store.commitDomainSlices(from: decodeProjection(makeMultiRoot([
            ["id": "act-1", "label": "复制"],
            ["id": "act-2", "label": "粘贴"],
        ])))
        guard case let .multiEditor(updatedModal)? = store.activeModal else {
            return XCTFail("Expected multiEditor activeModal after available_actions change")
        }
        XCTAssertEqual(
            updatedModal.availableActions,
            [
                MultiTargetOptionModel(id: "act-1", label: "复制"),
                MultiTargetOptionModel(id: "act-2", label: "粘贴"),
            ]
        )

        let headerPower: [String: Any] = [
            "battery_percent": 91,
            "is_charging": false,
            "line_powered": false,
            "usb_host_hold": false,
            "usb_mode": "跟随宿主",
            "pm_mode": "awake",
            "host_sleep_status": "awake",
            "summary_label": "91% · header",
        ]
        let statusMenuPower: [String: Any] = [
            "battery_percent": 12,
            "is_charging": true,
            "line_powered": true,
            "usb_host_hold": true,
            "usb_mode": "usb.host 保持",
            "pm_mode": "sleep",
            "host_sleep_status": "sleep",
            "summary_label": "12% · status_menu",
        ]
        let parsed = decodeProjection([
            "header": [
                "engine_version": "0.2.0",
                "accessibility_trusted": true,
                "power_status": headerPower,
                "candidate_devices": [
                    [
                        "path": "/dev/hid-header",
                        "product": "Creator Micro 2",
                        "serial_number": "SN-1",
                        "selector_key": "override-key",
                        "display_label": "Header Device",
                        "is_connected": true,
                        "is_preferred": true,
                    ]
                ],
                "preferred_device_serial": "override-key",
            ],
            "sidebar": [
                "accessibility_trusted": false,
            ],
            "status_menu": [
                "accessibility_trusted": false,
                "power_status": statusMenuPower,
                "candidate_devices": [
                    [
                        "path": "/dev/hid-stale",
                        "product": "Creator Micro 2",
                        "serial_number": "SN-STALE",
                        "selector_key": "stale-key",
                        "display_label": "Stale Device",
                        "is_connected": false,
                        "is_preferred": false,
                    ]
                ],
                "preferred_device_serial": "stale-key",
            ],
            "inspector": [
                "body": [
                    "Editable": [:],
                ]
            ],
        ])

        XCTAssertEqual(parsed.inspector.editableInspector?.bottomRowLayout, "split")
        XCTAssertEqual(parsed.header.candidateDevices.first?.selectorKey, "override-key")
        XCTAssertEqual(parsed.header.accessibilityTrusted, true)
        XCTAssertEqual(parsed.header.powerStatus?.summaryLabel, "91% · header")
        XCTAssertEqual(parsed.header.preferredDeviceSerial, "override-key")

        let headerSlice = parsed.header
        let statusSlice = parsed.statusMenu
        XCTAssertEqual(headerSlice.accessibilityTrusted, true)
        XCTAssertEqual(headerSlice.powerStatus?.summaryLabel, "91% · header")
        XCTAssertEqual(headerSlice.preferredDeviceSerial, "override-key")
        XCTAssertEqual(headerSlice.candidateDevices.first?.selectorKey, "override-key")
        XCTAssertEqual(statusSlice.powerStatus?.summaryLabel, "91% · header")
        XCTAssertEqual(statusSlice.preferredDeviceSerial, "override-key")
        XCTAssertEqual(statusSlice.candidateDevices.first?.selectorKey, "override-key")
    }

    @MainActor
    func testEncoderHoldModelSelectionPresetAndJoystickMouseModeRoundtrip() throws {
        let dir = try makeIsolatedTempDir("encoder-hold-joystick-mouse")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)

        XCTAssertEqual(store.canvas.encoderHoldLabel, "搜索会话")
        XCTAssertEqual(store.canvas.encoderPressLabel, "搜索会话")

        store.send(.canvas(.selectSurface(.encoderHold)))
        XCTAssertEqual(store.canvas.selectedSurface, "EncoderHold")
        XCTAssertEqual(store.inspector.selectedSurface, "EncoderHold")
        XCTAssertEqual(store.inspector.editableInspector?.boundActionId, "agent-search")

        store.send(.inspector(.unassignSelectedSlot))
        XCTAssertEqual(store.canvas.encoderHoldLabel, "未绑定")
        XCTAssertEqual(store.canvas.encoderPressLabel, "搜索会话")

        store.send(.canvas(.applyKnobJoystickPreset(.modelSelectionAndMouse)))
        XCTAssertEqual(store.canvas.encoderHoldLabel, "搜索会话")
        XCTAssertEqual(store.canvas.encoderPressLabel, "搜索会话")

        store.send(.canvas(.selectSurface(.joystick)))
        store.send(.inspector(.setJoystickMode(.mouse)))
        XCTAssertEqual(store.canvas.joystickModeLabel, "硬件指针")
        XCTAssertEqual(store.inspector.editableInspector?.joystickMode, "mouse")
        XCTAssertEqual(store.canvas.encoderHoldLabel, "搜索会话")
    }

    @MainActor
    func testSecurityDefaultsFailClosedAndPresetImportStagesPreview() throws {
        let fallbackParsed = decodeProjection([
            "inspector": [
                "body": [
                    "Editable": [:],
                ]
            ],
            "status_menu": [
                "pending_import": [
                    "raw_text": "{}",
                    "name": "Scoped Profile",
                    "scope": "profile",
                    "contains_complete_archive": true,
                    "profile_count": 1,
                    "layer_count": 2,
                    "action_count": 5,
                ],
                "preset_error": "invalid preset",
            ],
        ])
        XCTAssertEqual(
            fallbackParsed.inspector.editableInspector?.commandExecutionEnabled,
            false,
            "missing command_execution_enabled must fail closed to false"
        )
        XCTAssertEqual(fallbackParsed.statusMenu.pendingImport?.name, "Scoped Profile")
        XCTAssertEqual(fallbackParsed.statusMenu.pendingImport?.scope, "profile")
        XCTAssertEqual(fallbackParsed.statusMenu.pendingImport?.containsCompleteArchive, true)
        XCTAssertEqual(fallbackParsed.statusMenu.pendingImport?.profileCount, 1)
        XCTAssertEqual(fallbackParsed.statusMenu.pendingImport?.layerCount, 2)
        XCTAssertEqual(fallbackParsed.statusMenu.pendingImport?.actionCount, 5)
        XCTAssertEqual(fallbackParsed.statusMenu.presetError, "invalid preset")

        let statusSlice = fallbackParsed.statusMenu
        XCTAssertEqual(statusSlice.pendingImport?.scope, "profile")
        XCTAssertEqual(statusSlice.presetError, "invalid preset")

        let tempDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("micro-input-swift-unit2-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tempDir) }

        let store = CoreStore(isolatedDirectory: tempDir.path)
        defer { store.stopEventLoops() }
        XCTAssertEqual(store.inspector.editableInspector?.commandExecutionEnabled, false)

        let selectedPid = store.sidebar.selectedProfileId
        store.send(.sidebar(.backup(.exportPreset(profileId: selectedPid, layerId: nil))))
        let exported = try XCTUnwrap(store.sidebar.lastExportedPreset)
        store.stagePresetImport(data: Data(exported.utf8))
        let staged = try XCTUnwrap(store.statusMenu.pendingImport)
        XCTAssertEqual(staged.scope, "profile")
        XCTAssertTrue(staged.containsCompleteArchive)
        XCTAssertGreaterThan(staged.profileCount, 0)

        store.send(.statusMenu(.cancelStagedPresetImport))
        XCTAssertNil(store.statusMenu.pendingImport)

        store.stagePresetImport(data: Data("not-json".utf8))
        XCTAssertNotNil(store.statusMenu.presetError)
        XCTAssertNil(store.statusMenu.pendingImport)

        store.stagePresetImport(data: Data(exported.utf8))
        XCTAssertNil(store.statusMenu.presetError)
        XCTAssertNotNil(store.statusMenu.pendingImport)
        store.send(.statusMenu(.confirmStagedPresetImport))
        XCTAssertNil(store.statusMenu.pendingImport)
    }

    @MainActor
    func testStatusItemIconCautionCachingAndHostCautionSliceIsolation() throws {
        let baseParsed = decodeProjection([
            "header": [
                "engine_version": "0.2.0",
                "can_retry_host_cleanup": false,
            ],
            "status_menu": [
                "active_profile_name": "Antigravity",
                "can_retry_host_cleanup": false,
            ],
        ])
        let baseHeader = baseParsed.header
        let baseSidebar = baseParsed.sidebar
        let baseCanvas = baseParsed.canvas
        let baseSession = baseParsed.sessionStrip
        let baseInspector = baseParsed.inspector
        let baseStatusMenu = baseParsed.statusMenu
        let baseOverlay = baseParsed.overlay
        let baseFooter = baseParsed.footer

        let transientParsed = decodeProjection([
            "header": [
                "engine_version": "0.2.0",
                "can_retry_host_cleanup": false,
            ],
            "status_menu": [
                "active_profile_name": "Antigravity",
                "host_caution_notice": "上次听写所在窗口或对话已切换，请先确认原录音已停止",
                "can_retry_host_cleanup": false,
            ],
        ])
        let transientStatusMenu = transientParsed.statusMenu
        XCTAssertEqual(transientStatusMenu.hostCautionNotice, "上次听写所在窗口或对话已切换，请先确认原录音已停止")
        XCTAssertFalse(transientStatusMenu.canRetryHostCleanup)
        XCTAssertNotEqual(transientStatusMenu, baseStatusMenu)
        XCTAssertEqual(transientParsed.header, baseHeader)
        XCTAssertEqual(transientParsed.sidebar, baseSidebar)
        XCTAssertEqual(transientParsed.canvas, baseCanvas)
        XCTAssertEqual(transientParsed.sessionStrip, baseSession)
        XCTAssertEqual(transientParsed.inspector, baseInspector)
        XCTAssertEqual(transientParsed.overlay, baseOverlay)
        XCTAssertEqual(transientParsed.footer, baseFooter)

        let stickyParsed = decodeProjection([
            "header": [
                "engine_version": "0.2.0",
                "can_retry_host_cleanup": true,
            ],
            "status_menu": [
                "active_profile_name": "Antigravity",
                "host_caution_notice": "Previous dictation window or chat changed; confirm recording stopped",
                "can_retry_host_cleanup": true,
            ],
        ])
        XCTAssertTrue(stickyParsed.header.canRetryHostCleanup)
        XCTAssertTrue(stickyParsed.statusMenu.canRetryHostCleanup)
        XCTAssertEqual(
            stickyParsed.statusMenu.hostCautionNotice,
            "Previous dictation window or chat changed; confirm recording stopped"
        )
        XCTAssertEqual(stickyParsed.sidebar, baseSidebar)
        XCTAssertEqual(stickyParsed.canvas, baseCanvas)
        XCTAssertEqual(stickyParsed.sessionStrip, baseSession)
        XCTAssertEqual(stickyParsed.inspector, baseInspector)
        XCTAssertEqual(stickyParsed.overlay, baseOverlay)
        XCTAssertEqual(stickyParsed.footer, baseFooter)

        let statusOnlyParsed = decodeProjection([
            "status_menu": [
                "host_caution_notice": "听写状态回读未确认，请检查原窗口是否仍在录音",
                "can_retry_host_cleanup": true,
            ],
        ])
        XCTAssertTrue(statusOnlyParsed.statusMenu.canRetryHostCleanup)
        XCTAssertEqual(
            statusOnlyParsed.statusMenu.hostCautionNotice,
            "听写状态回读未确认，请检查原窗口是否仍在录音"
        )

        let dir = try makeIsolatedTempDir("retry-cleanup-dispatch")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        store.commitDomainSlices(from: stickyParsed)
        XCTAssertTrue(store.statusMenu.canRetryHostCleanup)
        XCTAssertTrue(store.header.canRetryHostCleanup)

        let popoverHost = StatusMenuPopoverView(store: store, onOpenMainWindow: {}).sizedForTest(width: 348)
        popoverHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(popoverHost.fittingSize.width, 348.5)
        XCTAssertGreaterThan(popoverHost.fittingSize.height, 260)

        store.send(.statusMenu(.retryHostCleanup))
        XCTAssertFalse(store.statusMenu.canRetryHostCleanup)
        XCTAssertNil(store.statusMenu.hostCautionNotice)
        store.send(.header(.retryHostCleanup))
        XCTAssertFalse(store.header.canRetryHostCleanup)
        XCTAssertEqual(L10n.tr("重试清理", .en), "Retry Cleanup")
    }

    @MainActor
    func testLightingEditorPreviewRoundtripOfflineAndLocaleSwitch() throws {
        let dir = try makeIsolatedTempDir("lighting-preview-roundtrip")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        XCTAssertFalse(store.sidebar.isProtectedLayer)
        store.send(.editor(.openLightingEditor))
        guard case .lightingEditor(var lighting) = store.activeModal else {
            return XCTFail("Expected lighting editor modal to open")
        }

        if !lighting.hasLighting {
            store.send(.editor(.lightingAddDefault))
            guard case .lightingEditor(let initialized) = store.activeModal else {
                return XCTFail("Expected lighting editor modal after LightingAddDefault")
            }
            lighting = initialized
        }
        XCTAssertTrue(lighting.hasLighting)
        XCTAssertFalse(lighting.previewActive)
        XCTAssertEqual(lighting.previewRemainingSecs, 0)

        store.send(.editor(.lightingBeginPreview))
        guard case .lightingEditor(let afterBegin) = store.activeModal else {
            return XCTFail("Expected lighting editor modal to stay open after LightingBeginPreview")
        }
        XCTAssertFalse(afterBegin.previewActive)
        XCTAssertEqual(afterBegin.previewRemainingSecs, 0)
        let zhError = try XCTUnwrap(afterBegin.validationError)
        XCTAssertFalse(zhError.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)

        store.setUiLanguage(.en)
        XCTAssertEqual(store.locale, .en)
        XCTAssertEqual(store.tr("在键盘上预览"), "Preview on Pad")
        guard case .lightingEditor(let enModal) = store.activeModal else {
            return XCTFail("Expected lighting editor modal to remain open after switching to English")
        }
        XCTAssertFalse(enModal.previewActive)
        XCTAssertEqual(enModal.previewRemainingSecs, 0)
        let enError = try XCTUnwrap(enModal.validationError)
        XCTAssertFalse(enError.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        XCTAssertNotEqual(enError, zhError)
        XCTAssertTrue(enError.allSatisfy(\.isASCII), "Expected English localized preview error, got \(enError)")
        XCTAssertTrue(enError.localizedCaseInsensitiveContains("preview"))

        store.send(.editor(.lightingEndPreview))
        guard case .lightingEditor(let afterEnd) = store.activeModal else {
            return XCTFail("Expected lighting editor modal to remain open after LightingEndPreview")
        }
        XCTAssertNil(afterEnd.validationError)
        XCTAssertFalse(afterEnd.previewActive)
        XCTAssertEqual(afterEnd.previewRemainingSecs, 0)
    }

    func testSessionSlotStatusDetailDecodingAndEquatablePropagation() throws {
        let baseSlotJSON: [String: Any] = [
            "slot_index": 0,
            "key_binding_id": "AG00",
            "mode": "Recent",
            "status": "NeedsInteraction",
            "kind": "NeedsAttention",
            "agent_monogram": "AG",
            "title": "Build Retry Conv",
            "subtitle": "待处理审批/输入",
            "place": ["Antigravity": ["conversation_id": "c-1", "workspace_path": "/ws"]],
            "watermark": "wm-1",
            "is_unread_blue_dot": false,
            "is_working_animated": false,
            "is_bound_to_top_key": true,
            "led_color_hex": "#FFAA00",
            "status_detail": "模型自动重试（第 2 次）：unexpected EOF · 4s"
        ]
        let parsed1 = decodeProjection([
            "session_strip": [
                "slots": [baseSlotJSON],
                "attention_count": 1,
                "unread_completed_count": 0,
                "working_count": 0
            ]
        ])
        XCTAssertEqual(parsed1.sessionStrip.sessionSlots.count, 1)
        XCTAssertEqual(
            parsed1.sessionStrip.sessionSlots[0].statusDetail,
            "模型自动重试（第 2 次）：unexpected EOF · 4s"
        )

        var updatedSlotJSON = baseSlotJSON
        updatedSlotJSON["status_detail"] = "等待模型响应已 1m05s（超 60s 无进展）"
        let parsed2 = decodeProjection([
            "session_strip": [
                "slots": [updatedSlotJSON],
                "attention_count": 1,
                "unread_completed_count": 0,
                "working_count": 0
            ]
        ])
        XCTAssertEqual(
            parsed2.sessionStrip.sessionSlots[0].statusDetail,
            "等待模型响应已 1m05s（超 60s 无进展）"
        )
        XCTAssertNotEqual(parsed1.sessionStrip.sessionSlots[0], parsed2.sessionStrip.sessionSlots[0])

        var clearedSlotJSON = baseSlotJSON
        clearedSlotJSON.removeValue(forKey: "status_detail")
        let parsed3 = decodeProjection([
            "session_strip": [
                "slots": [clearedSlotJSON],
                "attention_count": 0,
                "unread_completed_count": 0,
                "working_count": 0
            ]
        ])
        XCTAssertNil(parsed3.sessionStrip.sessionSlots[0].statusDetail)
        XCTAssertNotEqual(parsed2.sessionStrip.sessionSlots[0], parsed3.sessionStrip.sessionSlots[0])
    }

    @MainActor
    func testCoreStoreUsesZeroIdlePollingAndSwitchesToOneShotOnActiveDeadline() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-adaptive-poll-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path, pollInIsolation: true)
        defer { store.stopEventLoops() }

        XCTAssertEqual(
            store.activePollIntervalMsForTest,
            0,
            "Idle CoreStore must eliminate periodic polling and rely on FfiWakeCallback"
        )
        XCTAssertFalse(
            store.hasActivePollTimerForTest,
            "Idle CoreStore must not hold an active RunLoop timer"
        )

        store.setWorkbenchWindowVisible(false)
        XCTAssertEqual(store.activePollIntervalMsForTest, 0)
        XCTAssertFalse(store.hasActivePollTimerForTest)

        store.send(.mainWindowActiveChanged(active: false))
        let agId = try XCTUnwrap(store.statusMenu.favorites2x2.first(where: { $0.title == "Antigravity" })?.profileId)
        store.send(.statusMenu(.selectProfile(agId)))
        XCTAssertEqual(
            store.activePollIntervalMsForTest,
            120,
            "Expiring passive notice must arm fast 120ms timer even while window is closed"
        )
        XCTAssertTrue(store.hasActivePollTimerForTest)
    }

    @MainActor
    func testWindowVisibilityGatingAndWorkbenchWindowHostTeardownRehydratesOnReopen() throws {
        let dir = try makeIsolatedTempDir("window-teardown")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path, pollInIsolation: true)
        defer { store.stopEventLoops() }

        XCTAssertTrue(store.isWorkbenchWindowVisible)
        XCTAssertEqual(store.canvas.keycapCells.count, 13)
        XCTAssertEqual(store.sidebar.sidebarRows.count, 6)
        XCTAssertEqual(store.inspector.editableInspector?.filteredKeycaps.count, 34)

        // Closing visibility releases heavy editor slices while keeping hot slices live.
        store.setWorkbenchWindowVisible(false)
        XCTAssertFalse(store.isWorkbenchWindowVisible)
        XCTAssertTrue(store.canvas.keycapCells.isEmpty)
        XCTAssertTrue(store.sidebar.sidebarRows.isEmpty)
        XCTAssertTrue(store.inspector.editableInspector?.filteredKeycaps.isEmpty ?? true)
        XCTAssertTrue(store.inspector.editableInspector?.filteredActions.isEmpty ?? true)
        XCTAssertNil(store.activeModal)
        XCTAssertEqual(store.statusMenu.activeProfileName, "Antigravity")
        XCTAssertNotNil(store.statusMenu.cheatSheetPreview)
        XCTAssertEqual(store.sessionStrip.sessionSlots.count, 6)
        XCTAssertFalse(store.hasActivePollTimerForTest)

        // Mutating hot slices while closed updates header/statusMenu without repopulating editor slices.
        store.send(.statusMenu(.setHostExecutionEnabled(false)))
        XCTAssertFalse(store.header.hostExecutionEnabled)
        XCTAssertFalse(store.statusMenu.hostExecutionEnabled)
        XCTAssertTrue(store.canvas.keycapCells.isEmpty)
        XCTAssertTrue(store.sidebar.sidebarRows.isEmpty)

        // WorkbenchWindowHost lazily constructs NSWindow + NSViewController, rehydrates frame 1,
        // and tears down contentViewController + NSWindow cleanly on close.
        let host = WorkbenchWindowHost(
            store: store,
            navigation: WorkbenchNavigationModel(),
            updater: SoftwareUpdateController(),
            launchAtLogin: LaunchAtLoginController()
        )
        weak var weakWindow: NSWindow?
        weak var weakController: NSViewController?
        autoreleasepool {
            let win = host.openWindow(activateApp: false)
            weakWindow = win
            weakController = win.contentViewController
            XCTAssertNotNil(weakController)
            XCTAssertTrue(weakController?.view is WorkbenchRootView)
            XCTAssertTrue(win.contentView === weakController?.view)
            XCTAssertTrue(store.isWorkbenchWindowVisible)
            XCTAssertEqual(store.canvas.keycapCells.count, 13)
            XCTAssertEqual(store.sidebar.sidebarRows.count, 6)
            XCTAssertEqual(store.inspector.editableInspector?.filteredKeycaps.count, 34)
            XCTAssertFalse(store.header.hostExecutionEnabled)

            host.closeAndReleaseWindow()
            XCTAssertNil(host.window)
            XCTAssertNil(win.contentViewController)
            XCTAssertNotNil(host.lastWindowFrame)
            XCTAssertFalse(store.isWorkbenchWindowVisible)
            XCTAssertTrue(store.canvas.keycapCells.isEmpty)
            XCTAssertTrue(store.sidebar.sidebarRows.isEmpty)
            XCTAssertTrue(store.inspector.editableInspector?.filteredKeycaps.isEmpty ?? true)
        }
        XCTAssertNil(weakController, "Closing main window must release NSViewController")
        XCTAssertNil(weakWindow, "Closing main window must release NSWindow")

        // Reopening restores full editor slices and remembers previous window frame.
        autoreleasepool {
            let reopened = host.openWindow(activateApp: false)
            XCTAssertEqual(reopened.frame, host.lastWindowFrame)
            XCTAssertTrue(store.isWorkbenchWindowVisible)
            XCTAssertEqual(store.canvas.keycapCells.count, 13)
            XCTAssertEqual(store.sidebar.sidebarRows.count, 6)
            XCTAssertEqual(store.inspector.editableInspector?.filteredKeycaps.count, 34)
            host.closeAndReleaseWindow()
        }
    }

    func testUnifiedProfileDecodingAndLegacyFallbackDefaults() {
        let legacyParsed = decodeProjection([
            "sidebar": [
                "selected_display_name": "Antigravity",
            ],
            "status_menu": [
                "active_profile_name": "Antigravity",
            ],
        ])
        let legacySidebar = legacyParsed.sidebar
        let legacyStatusMenu = legacyParsed.statusMenu
        XCTAssertTrue(legacySidebar.unifiedProfileMode)
        XCTAssertEqual(legacySidebar.sideButtonBehavior, "cycle_quick_profiles")
        XCTAssertEqual(legacySidebar.quickSwitchProfileIds, [])
        XCTAssertEqual(legacySidebar.activeProfileDisplayName, "")
        XCTAssertFalse(legacySidebar.scrollChannelAvailable)
        XCTAssertTrue(legacyStatusMenu.unifiedProfileMode)
        XCTAssertEqual(legacySidebar.effectiveActiveProfileDisplayName, "Antigravity")

        let explicitParsed = decodeProjection([
            "sidebar": [
                "unified_profile_mode": false,
                "side_button_behavior": "ignore",
                "quick_switch_profile_ids": ["p-ag", "p-codex"],
                "active_profile_display_name": "Codex",
                "scroll_channel_available": true,
            ],
            "status_menu": [
                "active_profile_name": "Codex",
                "unified_profile_mode": false,
            ],
        ])
        let explicitSidebar = explicitParsed.sidebar
        let explicitStatusMenu = explicitParsed.statusMenu
        XCTAssertFalse(explicitSidebar.unifiedProfileMode)
        XCTAssertEqual(explicitSidebar.sideButtonBehavior, "ignore")
        XCTAssertEqual(explicitSidebar.quickSwitchProfileIds, ["p-ag", "p-codex"])
        XCTAssertEqual(explicitSidebar.activeProfileDisplayName, "Codex")
        XCTAssertTrue(explicitSidebar.scrollChannelAvailable)
        XCTAssertFalse(explicitStatusMenu.unifiedProfileMode)
        XCTAssertEqual(explicitSidebar.effectiveActiveProfileDisplayName, "Codex")

        let statusOnlyFallback = decodeProjection([
            "status_menu": [
                "active_profile_name": "Antigravity",
            ],
        ])
        XCTAssertTrue(statusOnlyFallback.statusMenu.unifiedProfileMode)

        let statusOnlyFalse = decodeProjection([
            "status_menu": [
                "active_profile_name": "Antigravity",
                "unified_profile_mode": false,
            ],
        ])
        XCTAssertFalse(statusOnlyFalse.statusMenu.unifiedProfileMode)
        XCTAssertTrue(statusOnlyFalse.sidebar.unifiedProfileMode)
    }

    func testQuickSwitchStripOrderingPreservesOrderDeduplicatesAndAppendsActiveProfile() {
        let rows: [SidebarRowModel] = [
            SidebarRowModel(profileId: "p-ag", rawName: "Antigravity", displayName: "Antigravity", badgeMonogram: "AG"),
            SidebarRowModel(profileId: "p-cx", rawName: "Codex", displayName: "Codex", badgeMonogram: "CX"),
            SidebarRowModel(profileId: "p-cu", rawName: "Cursor", displayName: "Cursor", badgeMonogram: "CU"),
            SidebarRowModel(profileId: "p-rx", rawName: "Rex", displayName: "Rex", badgeMonogram: "RX"),
        ]

        let insideQuickList = SidebarSliceModel.orderedQuickSwitchItems(
            rows: rows,
            quickSwitchProfileIds: ["p-cx", "p-ag", "p-cx", "p-missing"],
            activeProfileId: "p-ag",
            selectedProfileId: "p-ag"
        )
        XCTAssertEqual(insideQuickList.map(\.profileId), ["p-cx", "p-ag"])
        XCTAssertEqual(insideQuickList.map(\.isQuickSwitchMember), [true, true])
        XCTAssertEqual(insideQuickList.map(\.isActive), [false, true])
        XCTAssertEqual(insideQuickList.map(\.isSelected), [false, true])

        let outsideActive = SidebarSliceModel.orderedQuickSwitchItems(
            rows: rows,
            quickSwitchProfileIds: ["p-ag", "p-cx"],
            activeProfileId: "p-cu",
            selectedProfileId: "p-cu"
        )
        XCTAssertEqual(outsideActive.map(\.profileId), ["p-ag", "p-cx", "p-cu"])
        XCTAssertEqual(outsideActive.map(\.isQuickSwitchMember), [true, true, false])
        XCTAssertEqual(outsideActive.map(\.isActive), [false, false, true])

        let distinctActiveAndSelected = SidebarSliceModel.orderedQuickSwitchItems(
            rows: rows,
            quickSwitchProfileIds: ["p-ag", "p-cx"],
            activeProfileId: "p-cu",
            selectedProfileId: "p-rx"
        )
        XCTAssertEqual(distinctActiveAndSelected.map(\.profileId), ["p-ag", "p-cx", "p-cu", "p-rx"])
        XCTAssertEqual(distinctActiveAndSelected.map(\.isActive), [false, false, true, false])
        XCTAssertEqual(distinctActiveAndSelected.map(\.isSelected), [false, false, false, true])

        let emptyQuickListFallback = SidebarSliceModel.orderedQuickSwitchItems(
            rows: rows,
            quickSwitchProfileIds: [],
            activeProfileId: "p-ag",
            selectedProfileId: "p-ag"
        )
        XCTAssertEqual(emptyQuickListFallback.map(\.profileId), ["p-ag"])
        XCTAssertEqual(emptyQuickListFallback.map(\.isQuickSwitchMember), [false])
    }

    func testUnifiedVsLegacyPresentationFlagsAndSubtitles() {
        var unifiedSidebar = SidebarSliceModel()
        unifiedSidebar.unifiedProfileMode = true
        unifiedSidebar.activeProfileDisplayName = "Antigravity"
        unifiedSidebar.boardLayers.observedStatus = "档位配置已核验 · 最近确认档位 1"
        XCTAssertFalse(unifiedSidebar.showsLegacyBoardLayerControls)
        XCTAssertFalse(unifiedSidebar.showsProfileLockControls)
        XCTAssertFalse(unifiedSidebar.showsInlineJoystickFlashSyncControls)
        XCTAssertEqual(
            unifiedSidebar.stageStatusSubtitle(deviceConnected: true, locale: .zhHans),
            "小键盘已连接 · Antigravity"
        )
        XCTAssertEqual(
            unifiedSidebar.stageStatusSubtitle(deviceConnected: true, locale: .en),
            "Keypad Connected · Antigravity"
        )
        XCTAssertEqual(
            unifiedSidebar.stageStatusSubtitle(deviceConnected: false, locale: .zhHans),
            "未连接小键盘 · 离线草稿模式"
        )

        var legacySidebar = unifiedSidebar
        legacySidebar.unifiedProfileMode = false
        XCTAssertTrue(legacySidebar.showsLegacyBoardLayerControls)
        XCTAssertTrue(legacySidebar.showsProfileLockControls)
        XCTAssertTrue(legacySidebar.showsInlineJoystickFlashSyncControls)
        XCTAssertEqual(
            legacySidebar.stageStatusSubtitle(deviceConnected: true, locale: .zhHans),
            "档位配置已核验 · 最近确认档位 1"
        )

        var unifiedMenu = StatusMenuSliceModel()
        unifiedMenu.unifiedProfileMode = true
        unifiedMenu.isProfileLocked = true
        unifiedMenu.hostExecutionEnabled = true
        unifiedMenu.routingModeSummary = "已锁定 · 按键映射已启用"
        XCTAssertFalse(unifiedMenu.showsLockControls)
        XCTAssertEqual(unifiedMenu.displaySubtitle(locale: .zhHans), "按键映射已启用")
        unifiedMenu.hostExecutionEnabled = false
        XCTAssertEqual(unifiedMenu.displaySubtitle(locale: .zhHans), "已暂停软件按键映射")

        var legacyMenu = unifiedMenu
        legacyMenu.unifiedProfileMode = false
        XCTAssertTrue(legacyMenu.showsLockControls)
        XCTAssertEqual(legacyMenu.displaySubtitle(locale: .zhHans), "已锁定 · 已暂停软件按键映射")
        legacyMenu.hostExecutionEnabled = true
        XCTAssertEqual(legacyMenu.displaySubtitle(locale: .zhHans), "已锁定 · 按键映射已启用")
    }

    func testMacOSPermProbeEvaluationAndAtomicOutput() throws {
        let parsedVer = try XCTUnwrap(MacOSPermProbe.parseProductVersion("27.3.1\0"))
        XCTAssertEqual(parsedVer.major, 27)
        XCTAssertEqual(parsedVer.minor, 3)
        XCTAssertEqual(parsedVer.patch, 1)
        XCTAssertNil(MacOSPermProbe.parseProductVersion("27"))
        XCTAssertNil(MacOSPermProbe.parseProductVersion("27.3.1.2"))
        XCTAssertGreaterThanOrEqual(MacOSPermProbe.currentProductVersion().major, 14)

        XCTAssertEqual(
            MacOSPermProbe.evaluateAccessibilityTrustState(
                osMajor: 26,
                osMinor: 4,
                processTrusted: true,
                allAppsTrusted: nil,
                postEventTrusted: false
            ),
            .granted
        )
        XCTAssertEqual(
            MacOSPermProbe.evaluateAccessibilityTrustState(
                osMajor: 27,
                osMinor: 2,
                processTrusted: true,
                allAppsTrusted: false,
                postEventTrusted: false
            ),
            .granted
        )
        XCTAssertEqual(
            MacOSPermProbe.evaluateAccessibilityTrustState(
                osMajor: 27,
                osMinor: 3,
                processTrusted: false,
                allAppsTrusted: true,
                postEventTrusted: true
            ),
            .denied
        )
        XCTAssertEqual(
            MacOSPermProbe.evaluateAccessibilityTrustState(
                osMajor: 27,
                osMinor: 3,
                processTrusted: true,
                allAppsTrusted: false,
                postEventTrusted: true
            ),
            .limited
        )
        XCTAssertEqual(
            MacOSPermProbe.evaluateAccessibilityTrustState(
                osMajor: 27,
                osMinor: 3,
                processTrusted: true,
                allAppsTrusted: true,
                postEventTrusted: false
            ),
            .needsRestart
        )
        XCTAssertEqual(
            MacOSPermProbe.evaluateAccessibilityTrustState(
                osMajor: 27,
                osMinor: 3,
                processTrusted: true,
                allAppsTrusted: true,
                postEventTrusted: true
            ),
            .granted
        )

        XCTAssertNil(try MacOSPermProbe.parseArguments(["--unrelated"]))
        XCTAssertEqual(
            try MacOSPermProbe.parseArguments(["--macos-perm-probe", "/var/tmp/probe.json", "--prompt"]),
            MacOSPermProbe.ParsedArgs(outputPath: "/var/tmp/probe.json", prompt: true)
        )

        let dir = try makeIsolatedTempDir("macos-perm-probe")
        defer { try? FileManager.default.removeItem(at: dir) }
        let outURL = dir.appendingPathComponent("probe.json")
        let report = MacOSPermProbeReport(
            bundleId: "craft.semantic.micro-input.dev",
            axState: .needsRestart,
            processTrusted: true,
            allAppsTrusted: true,
            postEventTrusted: false,
            screenRecording: false,
            inputMonitoring: true
        )
        try MacOSPermProbe.writeReportAtomically(report, toPath: outURL.path)
        let raw = try Data(contentsOf: outURL)
        let obj = try XCTUnwrap(JSONSerialization.jsonObject(with: raw) as? [String: Any])
        XCTAssertEqual(obj["schema"] as? String, "macos-perm-probe-v1")
        XCTAssertEqual(obj["bundle_id"] as? String, "craft.semantic.micro-input.dev")
        XCTAssertEqual(obj["ax_state"] as? String, "needs_restart")
        XCTAssertEqual(obj["process_trusted"] as? Bool, true)
        XCTAssertEqual(obj["all_apps_trusted"] as? Bool, true)
        XCTAssertEqual(obj["post_event_trusted"] as? Bool, false)
        XCTAssertEqual(obj["screen_recording"] as? Bool, false)
        XCTAssertEqual(obj["input_monitoring"] as? Bool, true)
    }
}

@MainActor
private final class FakeSoftwareUpdateDriver: SoftwareUpdateDriver {
    var canCheckForUpdates: Bool = true
    var automaticallyChecksForUpdates: Bool = true
    var lastUpdateCheckDate: Date? = nil
    private(set) var startCalls: Int = 0
    private(set) var checkCalls: Int = 0

    func startUpdater() {
        startCalls += 1
    }

    func checkForUpdates() {
        checkCalls += 1
    }
}

func decodeProjection(_ json: [String: Any], file: StaticString = #filePath, line: UInt = #line) -> WorkbenchSlicesPayload {
    do {
        let data = try JSONSerialization.data(withJSONObject: json)
        return try JSONDecoder().decode(WorkbenchSlicesPayload.self, from: data)
    } catch {
        XCTFail("Projection decode failed: \(error)", file: file, line: line)
        return WorkbenchSlicesPayload()
    }
}
