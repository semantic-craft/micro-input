import AppKit
import ApplicationServices
import Foundation
import SwiftUI
import XCTest
@testable import MicroInputUI

final class ModelPickerHUDTests: XCTestCase {
    private func makeIsolatedTempDir(_ name: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-hud-test-\(name)-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func encodeSortedJSON(_ command: CoreCommand) throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let data = try encoder.encode(command)
        return try XCTUnwrap(String(data: data, encoding: .utf8))
    }

    private func sampleProjection(
        selectedModelIndex: Int = 1,
        selectedEffortIndex: Int = 2,
        isAxFallback: Bool = false,
        modelCount: Int = 4
    ) -> ModelEffortHudProjection {
        let catalog = [
            ModelHudRow(id: "gpt-5.4", label: "GPT-5.4", isCurrent: true),
            ModelHudRow(id: "gpt-5.4-mini", label: "GPT-5.4 Mini", isCurrent: false),
            ModelHudRow(id: "o3", label: "o3", isCurrent: false),
            ModelHudRow(id: "claude-opus-4-6", label: "Claude Opus 4.6", isCurrent: false),
            ModelHudRow(id: "claude-sonnet-4-6", label: "Claude Sonnet 4.6", isCurrent: false),
            ModelHudRow(id: "gemini-2.5-pro", label: "Gemini 2.5 Pro", isCurrent: false),
            ModelHudRow(id: "deepseek-r1", label: "DeepSeek R1", isCurrent: false),
            ModelHudRow(id: "qwen3-coder", label: "Qwen3 Coder", isCurrent: false),
        ]
        return ModelEffortHudProjection(
            agentId: "codex",
            agentLabel: "Codex",
            models: Array(catalog.prefix(modelCount)),
            selectedModelIndex: selectedModelIndex,
            efforts: ["low", "medium", "high", "xhigh"],
            selectedEffortIndex: selectedEffortIndex,
            isAxFallback: isAxFallback,
            hintText: "旋转选模型 · 按住旋转切力度 · 短按确认"
        )
    }

    @MainActor
    func testPanelFlagsAreNonActivatingPassiveFloating() {
        let panel = NonActivatingModelPickerPanel(contentRect: NSRect(x: 100, y: 120, width: 340, height: 220))
        defer { panel.orderOut(nil) }

        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertFalse(panel.canBecomeMain)
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertTrue(panel.styleMask.contains(.borderless))
        XCTAssertFalse(panel.styleMask.contains(.titled))
        XCTAssertEqual(panel.level, .floating)
        XCTAssertTrue(panel.ignoresMouseEvents)
        XCTAssertFalse(panel.hidesOnDeactivate)
        XCTAssertTrue(panel.collectionBehavior.contains(.canJoinAllSpaces))
        XCTAssertTrue(panel.collectionBehavior.contains(.fullScreenAuxiliary))
        XCTAssertFalse(panel.isOpaque)
        XCTAssertEqual(panel.backgroundColor, .clear)
        XCTAssertTrue(panel.hasShadow)
        XCTAssertFalse(panel.isMovable)
        XCTAssertFalse(panel.isMovableByWindowBackground)
        XCTAssertFalse(panel.isReleasedWhenClosed)
        XCTAssertEqual(panel.accessibilityIdentifier(), AccessibilityID.hudModelPickerPanel)
    }

    func testCenteredLowerThirdFrameAndMaxSixVisibleWindow() {
        let standard = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let cardSize = NSSize(width: ModelPickerHUDLayout.cardWidth, height: 200)
        let frame = ModelPickerHUDLayout.centeredLowerThirdFrame(size: cardSize, in: standard)
        XCTAssertEqual(frame.width, 340, accuracy: 0.5)
        XCTAssertEqual(frame.height, 200, accuracy: 0.5)
        XCTAssertEqual(frame.midX, standard.midX, accuracy: 1.0)
        XCTAssertLessThan(frame.midY, standard.midY, "ModelPickerHUD must anchor in the lower third of the screen")
        XCTAssertGreaterThanOrEqual(frame.minY, standard.minY + ModelPickerHUDLayout.screenEdgeInset)

        let secondary = NSRect(x: 1440, y: -120, width: 1920, height: 1080)
        let secondaryFrame = ModelPickerHUDLayout.centeredLowerThirdFrame(size: cardSize, in: secondary)
        XCTAssertEqual(secondaryFrame.midX, secondary.midX, accuracy: 1.0)
        XCTAssertGreaterThanOrEqual(secondaryFrame.minY, secondary.minY + ModelPickerHUDLayout.screenEdgeInset)
        XCTAssertLessThanOrEqual(secondaryFrame.maxY, secondary.maxY - ModelPickerHUDLayout.screenEdgeInset)

        let tiny = NSRect(x: 10, y: 20, width: 220, height: 140)
        let clamped = ModelPickerHUDLayout.centeredLowerThirdFrame(size: cardSize, in: tiny)
        XCTAssertEqual(clamped.width, 220 - ModelPickerHUDLayout.screenEdgeInset * 2, accuracy: 0.5)
        XCTAssertEqual(clamped.height, 140 - ModelPickerHUDLayout.screenEdgeInset * 2, accuracy: 0.5)

        let tenModels = (0..<10).map { ModelHudRow(id: "m\($0)", label: "Model \($0)") }
        let atStart = ModelPickerHUDLayout.visibleModelWindow(models: tenModels, selectedIndex: 0)
        XCTAssertEqual(atStart.count, 6)
        XCTAssertEqual(atStart.map(\.offset), [0, 1, 2, 3, 4, 5])

        let atMiddle = ModelPickerHUDLayout.visibleModelWindow(models: tenModels, selectedIndex: 5)
        XCTAssertEqual(atMiddle.count, 6)
        XCTAssertTrue(atMiddle.contains(where: { $0.offset == 5 }))
        XCTAssertEqual(atMiddle.map(\.offset), [2, 3, 4, 5, 6, 7])

        let atEnd = ModelPickerHUDLayout.visibleModelWindow(models: tenModels, selectedIndex: 9)
        XCTAssertEqual(atEnd.count, 6)
        XCTAssertEqual(atEnd.map(\.offset), [4, 5, 6, 7, 8, 9])

        let outOfBounds = ModelPickerHUDLayout.visibleModelWindow(models: tenModels, selectedIndex: 99)
        XCTAssertEqual(outOfBounds.map(\.offset), [4, 5, 6, 7, 8, 9])

        XCTAssertTrue(ModelPickerHUDLayout.visibleModelWindow(models: [], selectedIndex: 0).isEmpty)
    }

    func testWireDecodingParityForFeature3AUnifiedInboxAndBackwardCompatibility() throws {
        let modernJSON = """
        {
          "slots": [
            {
              "slot_index": 0,
              "key_binding_id": "AG00",
              "mode": "Recent",
              "status": "NeedsInteraction",
              "kind": "NeedsAttention",
              "agent_monogram": "CX",
              "agent_badge": "CX",
              "title": "Fix race condition",
              "subtitle": "Codex",
              "place": {"kind": "codex", "thread_id": "t1", "host_id": "local", "workspace_path": "/work"},
              "is_unread_blue_dot": false,
              "is_working_animated": false,
              "is_bound_to_top_key": true,
              "led_color_hex": "#FFAA00"
            },
            {
              "slot_index": 1,
              "key_binding_id": "AG01",
              "mode": "Recent",
              "status": "Unread",
              "kind": "BlueDotCompleted",
              "agent_monogram": "AG",
              "agent_badge": "AG",
              "title": "Review PR",
              "subtitle": "Antigravity",
              "place": {"kind": "antigravity", "conversation_id": "c1", "workspace_path": "/work"},
              "is_unread_blue_dot": true,
              "is_working_animated": false,
              "is_bound_to_top_key": true,
              "led_color_hex": "#0088FF"
            },
            {
              "slot_index": 2,
              "key_binding_id": "AG02",
              "mode": "Recent",
              "status": "Running",
              "kind": "Working",
              "agent_monogram": "RX",
              "agent_badge": "RX",
              "title": "Build crate",
              "subtitle": "Rex",
              "place": {"kind": "session", "adapter": "rex", "session": "s1"},
              "is_unread_blue_dot": false,
              "is_working_animated": true,
              "is_bound_to_top_key": true,
              "led_color_hex": "#00FF66"
            },
            {
              "slot_index": 3,
              "key_binding_id": "AG03",
              "mode": "Recent",
              "status": "Idle",
              "kind": "Idle",
              "agent_monogram": "CU",
              "agent_badge": "CU",
              "title": "Refactor UI",
              "subtitle": "Cursor",
              "place": {"kind": "session", "adapter": "cursor", "session": "c2"},
              "is_unread_blue_dot": false,
              "is_working_animated": false,
              "is_bound_to_top_key": true,
              "led_color_hex": "#0088FF"
            }
          ],
          "attention_count": 1,
          "unread_completed_count": 1,
          "working_count": 1,
          "top_six_bound_as_session_keys": true,
          "can_mutate_layout": true,
          "lighting_popover": {},
          "unified_inbox_mode": true,
          "intent_bound_agent": "codex",
          "inbox_urgent_count": 2
        }
        """

        let decoded = try JSONDecoder().decode(SessionStripSliceModel.self, from: Data(modernJSON.utf8))
        XCTAssertTrue(decoded.unifiedInboxMode)
        XCTAssertEqual(decoded.intentBoundAgent, "codex")
        XCTAssertEqual(decoded.inboxUrgentCount, 2)
        XCTAssertEqual(decoded.sessionSlots.map(\.agentBadge), ["CX", "AG", "RX", "CU"])
        XCTAssertEqual(decoded.sessionSlots.map(\.effectiveAgentBadge), ["CX", "AG", "RX", "CU"])

        // Pre-B1 payload omitting new fields must decode cleanly with backward-compatible defaults.
        let legacyJSON = """
        {
          "slots": [
            {
              "slot_index": 0,
              "key_binding_id": "AG00",
              "mode": "Recent",
              "status": "Idle",
              "kind": "Idle",
              "agent_monogram": "AG",
              "title": "Legacy slot",
              "subtitle": "",
              "place": null,
              "is_unread_blue_dot": false,
              "is_working_animated": false,
              "is_bound_to_top_key": true,
              "led_color_hex": "#222222"
            }
          ],
          "attention_count": 0,
          "unread_completed_count": 0,
          "working_count": 0,
          "top_six_bound_as_session_keys": true,
          "can_mutate_layout": true,
          "lighting_popover": {}
        }
        """
        let legacy = try JSONDecoder().decode(SessionStripSliceModel.self, from: Data(legacyJSON.utf8))
        XCTAssertFalse(legacy.unifiedInboxMode)
        XCTAssertNil(legacy.intentBoundAgent)
        XCTAssertEqual(legacy.inboxUrgentCount, 0)
        XCTAssertEqual(legacy.sessionSlots.first?.agentBadge, "")
        XCTAssertEqual(legacy.sessionSlots.first?.effectiveAgentBadge, "AG")
    }

    func testWireDecodingParityForFeature3BModelEffortHudAndActiveHudContent() throws {
        let hidden = try JSONDecoder().decode(OverlaySliceModel.self, from: Data(#"{"content":"Hidden"}"#.utf8))
        XCTAssertEqual(hidden.content, .hidden)
        XCTAssertNil(hidden.modelEffortPicker)
        XCTAssertNil(hidden.cheatSheet)

        let suppressed = try JSONDecoder().decode(
            OverlaySliceModel.self,
            from: Data(#"{"content":"SuppressedByActiveWorkbench"}"#.utf8)
        )
        XCTAssertEqual(suppressed.content, .suppressedByActiveWorkbench)
        XCTAssertNil(suppressed.modelEffortPicker)

        let toast = try JSONDecoder().decode(
            OverlaySliceModel.self,
            from: Data(#"{"content":{"PassiveToast":{"profile_name":"Codex","mode_summary":"Locked"}}}"#.utf8)
        )
        XCTAssertEqual(toast.content, .passiveToast(profileName: "Codex", modeSummary: "Locked"))
        XCTAssertNil(toast.modelEffortPicker)

        let pickerJSON = """
        {
          "content": {
            "ModelEffortPicker": {
              "agent_id": "codex",
              "agent_label": "Codex",
              "models": [
                {"id": "gpt-5.4", "label": "GPT-5.4", "is_current": true},
                {"id": "o3", "label": "o3", "is_current": false}
              ],
              "selected_model_index": 1,
              "efforts": ["low", "medium", "high", "xhigh"],
              "selected_effort_index": 3,
              "is_ax_fallback": true,
              "hint_text": "旋转选模型 · 短按确认"
            }
          }
        }
        """
        let pickerSlice = try JSONDecoder().decode(OverlaySliceModel.self, from: Data(pickerJSON.utf8))
        let picker = try XCTUnwrap(pickerSlice.modelEffortPicker)
        XCTAssertEqual(picker.agentId, "codex")
        XCTAssertEqual(picker.agentLabel, "Codex")
        XCTAssertEqual(
            picker.models,
            [
                ModelHudRow(id: "gpt-5.4", label: "GPT-5.4", isCurrent: true),
                ModelHudRow(id: "o3", label: "o3", isCurrent: false),
            ]
        )
        XCTAssertEqual(picker.selectedModelIndex, 1)
        XCTAssertEqual(picker.efforts, ["low", "medium", "high", "xhigh"])
        XCTAssertEqual(picker.selectedEffortIndex, 3)
        XCTAssertTrue(picker.isAxFallback)
        XCTAssertEqual(picker.hintText, "旋转选模型 · 短按确认")
        XCTAssertNil(pickerSlice.cheatSheet)

        let cheatSheetJSON = """
        {
          "content": {
            "InteractiveCheatSheet": {
              "profile_name": "Antigravity",
              "routing_summary": "Auto",
              "joystick_mode": "mouse",
              "key_cells": []
            }
          }
        }
        """
        let cheatSlice = try JSONDecoder().decode(OverlaySliceModel.self, from: Data(cheatSheetJSON.utf8))
        XCTAssertEqual(cheatSlice.cheatSheet?.profileName, "Antigravity")
        XCTAssertNil(cheatSlice.modelEffortPicker)
    }

    func testCoreCommandWireEncodingMatchesRustSerdeSchema() throws {
        XCTAssertEqual(
            try encodeSortedJSON(.sessionStrip(.setUnifiedInboxMode(true))),
            #"{"action":{"SetUnifiedInboxMode":true},"domain":"session_strip"}"#
        )
        XCTAssertEqual(
            try encodeSortedJSON(.setUnifiedInboxMode(enabled: false)),
            #"{"action":{"SetUnifiedInboxMode":false},"domain":"session_strip"}"#
        )
        XCTAssertEqual(
            try encodeSortedJSON(.sessionStrip(.setIntentBoundAgent("codex"))),
            #"{"action":{"SetIntentBoundAgent":"codex"},"domain":"session_strip"}"#
        )
        XCTAssertEqual(
            try encodeSortedJSON(.setIntentBoundAgent(agent: nil)),
            #"{"action":{"SetIntentBoundAgent":null},"domain":"session_strip"}"#
        )
        XCTAssertEqual(
            try encodeSortedJSON(.overlay(.dismissModelEffortHud)),
            #"{"action":"DismissModelEffortHud","domain":"overlay"}"#
        )
        XCTAssertEqual(
            try encodeSortedJSON(.dismissModelEffortHud),
            #"{"action":"DismissModelEffortHud","domain":"overlay"}"#
        )
    }

    @MainActor
    func testControllerShowUpdateHideLifecycleAndHotSliceWithClosedMainWindow() throws {
        let screen = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let controller = ModelPickerHUDController(
            screenFrameProvider: { screen },
            presentPanelInWindowServer: false
        )
        defer { controller.hide() }

        XCTAssertEqual(controller.sync(content: .hidden), .unchanged)
        XCTAssertFalse(controller.isVisible)
        XCTAssertFalse(controller.hasActiveHostingView)

        let first = sampleProjection(selectedModelIndex: 0, selectedEffortIndex: 1, isAxFallback: false)
        XCTAssertEqual(controller.sync(content: .modelEffortPicker(first), locale: .zhHans), .shown)
        XCTAssertTrue(controller.isVisible)
        XCTAssertTrue(controller.hasActiveHostingView)
        XCTAssertEqual(controller.showCount, 1)
        XCTAssertEqual(controller.updateCount, 0)
        XCTAssertEqual(controller.hideCount, 0)

        let panel = try XCTUnwrap(controller.panel)
        let initialContentView = try XCTUnwrap(panel.contentView)
        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertTrue(panel.ignoresMouseEvents)
        XCTAssertEqual(panel.frame.width, ModelPickerHUDLayout.cardWidth, accuracy: 0.5)
        XCTAssertEqual(panel.frame.midX, screen.midX, accuracy: 1.0)
        XCTAssertLessThan(panel.frame.midY, screen.midY)

        // Identical projection must be a zero-churn no-op.
        XCTAssertEqual(controller.sync(content: .modelEffortPicker(first), locale: .zhHans), .unchanged)
        XCTAssertEqual(controller.updateCount, 0)

        // Subsequent detent updates mutate the existing NSHostingView in-place (zero panel churn).
        let second = sampleProjection(selectedModelIndex: 2, selectedEffortIndex: 3, isAxFallback: true)
        XCTAssertEqual(controller.sync(content: .modelEffortPicker(second), locale: .zhHans), .updated)
        XCTAssertEqual(controller.showCount, 1)
        XCTAssertEqual(controller.updateCount, 1)
        XCTAssertTrue(controller.panel === panel)
        XCTAssertTrue(panel.contentView === initialContentView)

        // Transitioning back to .hidden releases the hosting view cleanly.
        XCTAssertEqual(controller.sync(content: .hidden), .hidden)
        XCTAssertFalse(controller.isVisible)
        XCTAssertFalse(controller.hasActiveHostingView)
        XCTAssertNil(panel.contentView)
        XCTAssertEqual(controller.hideCount, 1)
        XCTAssertEqual(controller.sync(content: .hidden), .unchanged)

        // Verify HotSlice overlay delivery keeps working when main workbench window is closed!
        let dir = try makeIsolatedTempDir("closed-window-hotslice")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        store.setWorkbenchWindowVisible(false)
        XCTAssertFalse(store.isWorkbenchWindowVisible)

        let hotSliceJSON = """
        {
          "overlay": {
            "content": {
              "ModelEffortPicker": {
                "agent_id": "antigravity",
                "agent_label": "Antigravity",
                "models": [
                  {"id": "gemini-2.5-pro", "label": "Gemini 2.5 Pro", "is_current": true},
                  {"id": "claude-opus-4-6", "label": "Claude Opus 4.6", "is_current": false}
                ],
                "selected_model_index": 1,
                "efforts": ["low", "high"],
                "selected_effort_index": 1,
                "is_ax_fallback": false,
                "hint_text": "Enter 确认"
              }
            }
          },
          "session_strip": {
            "slots": [],
            "unified_inbox_mode": true,
            "intent_bound_agent": "antigravity",
            "inbox_urgent_count": 1
          }
        }
        """
        let payload = try JSONDecoder().decode(WorkbenchSlicesPayload.self, from: Data(hotSliceJSON.utf8))
        store.commitDomainSlices(from: payload)
        XCTAssertEqual(store.overlay.modelEffortPicker?.agentId, "antigravity")
        XCTAssertTrue(store.sessionStrip.unifiedInboxMode)
        XCTAssertEqual(store.sessionStrip.intentBoundAgent, "antigravity")
        XCTAssertEqual(store.sessionStrip.inboxUrgentCount, 1)
        XCTAssertEqual(controller.sync(content: store.overlay.content, locale: store.locale), .shown)
        XCTAssertTrue(controller.isVisible)

        let hiddenPayload = try JSONDecoder().decode(
            WorkbenchSlicesPayload.self,
            from: Data(#"{"overlay":{"content":"Hidden"}}"#.utf8)
        )
        store.commitDomainSlices(from: hiddenPayload)
        XCTAssertEqual(store.overlay.content, .hidden)
        XCTAssertEqual(controller.sync(content: store.overlay.content, locale: store.locale), .hidden)
        XCTAssertFalse(controller.isVisible)
        XCTAssertFalse(controller.hasActiveHostingView)
    }

    func testModelPickerHUDSourceContainsZeroSwiftTimers() throws {
        let hudURL = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("Sources/MicroInputUI/ModelPickerHUD.swift")
        let source = try String(contentsOf: hudURL, encoding: .utf8)
        XCTAssertFalse(source.contains("Timer("), "ModelPickerHUD.swift must contain zero Swift Timers")
        XCTAssertFalse(source.contains("scheduledTimer"), "ModelPickerHUD.swift must contain zero scheduledTimers")
        XCTAssertFalse(source.contains("asyncAfter"), "ModelPickerHUD.swift auto-dismiss must be driven by Rust HotSlice, not asyncAfter")
        XCTAssertFalse(source.contains("DispatchWorkItem"), "ModelPickerHUD.swift must not schedule local dismiss work items")
    }

    func testAllSevenTrack3AccessibilityIdentifiersRegistered() {
        let staticSet = Set(AccessibilityID.allStaticIDs)
        XCTAssertTrue(staticSet.contains(AccessibilityID.hudModelPickerPanel))
        XCTAssertTrue(staticSet.contains(AccessibilityID.hudModelPickerAgentBadge))
        XCTAssertTrue(staticSet.contains(AccessibilityID.hudModelPickerFallbackHint))
        XCTAssertTrue(staticSet.contains(AccessibilityID.sessionsUnifiedInboxToggle))
        XCTAssertTrue(staticSet.contains(AccessibilityID.sessionsIntentBoundBadge))

        XCTAssertEqual(AccessibilityID.hudModelPickerRow("gpt-5.4"), "mi.hud.model-picker.row.gpt-5-4")
        XCTAssertEqual(AccessibilityID.hudModelPickerEffortChip("xhigh"), "mi.hud.model-picker.effort.xhigh")
        XCTAssertEqual(AccessibilityID.hudModelPickerRow(""), "mi.hud.model-picker.row.item")
    }

    @MainActor
    func testHudCardAndUnifiedInboxViewsRenderInLightAndDarkModes() throws {
        let outputDir: URL? = ProcessInfo.processInfo.environment["MI_LAYOUT_OUTPUT"]
            .flatMap { $0.isEmpty ? nil : URL(fileURLWithPath: $0, isDirectory: true) }
        if let outputDir {
            try FileManager.default.createDirectory(at: outputDir, withIntermediateDirectories: true)
        }

        let cases: [(name: String, proj: ModelEffortHudProjection, locale: ResolvedLocale, dark: Bool)] = [
            ("hud-rpc-zh-light", sampleProjection(selectedModelIndex: 1, selectedEffortIndex: 2, isAxFallback: false, modelCount: 4), .zhHans, false),
            ("hud-ax-zh-dark", sampleProjection(selectedModelIndex: 5, selectedEffortIndex: 3, isAxFallback: true, modelCount: 8), .zhHans, true),
            ("hud-rpc-en-dark", sampleProjection(selectedModelIndex: 0, selectedEffortIndex: 0, isAxFallback: false, modelCount: 8), .en, true),
        ]

        for item in cases {
            let colorScheme: ColorScheme = item.dark ? .dark : .light
            let appearance = NSAppearance(named: item.dark ? .darkAqua : .aqua)
            let wrapped = ModelPickerHUDCardView(projection: item.proj, locale: item.locale)
                .environment(\.colorScheme, colorScheme)
            let host = NSHostingView(rootView: wrapped)
            host.appearance = appearance
            host.frame = NSRect(x: 0, y: 0, width: ModelPickerHUDLayout.cardWidth, height: 10)
            host.layoutSubtreeIfNeeded()
            let height = min(max(ModelPickerHUDLayout.minCardHeight, ceil(host.fittingSize.height)), ModelPickerHUDLayout.maxCardHeight)
            XCTAssertEqual(host.fittingSize.width, ModelPickerHUDLayout.cardWidth, accuracy: 0.5)
            XCTAssertGreaterThanOrEqual(height, ModelPickerHUDLayout.minCardHeight)
            XCTAssertLessThanOrEqual(height, ModelPickerHUDLayout.maxCardHeight)
            host.frame = NSRect(x: 0, y: 0, width: ModelPickerHUDLayout.cardWidth, height: height)

            let panel = NonActivatingModelPickerPanel(
                contentRect: NSRect(x: 0, y: 0, width: ModelPickerHUDLayout.cardWidth, height: height)
            )
            panel.appearance = appearance
            panel.contentView = host
            host.layoutSubtreeIfNeeded()
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))

            if let outputDir {
                let bitmap = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
                host.cacheDisplay(in: host.bounds, to: bitmap)
                let png = try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
                try png.write(to: outputDir.appendingPathComponent("\(item.name).png"))
            }
        }

        // Verify Unified Inbox badge strip & intent-bound pill render cleanly in StatusMenuPopoverView & WorkbenchHeaderBarView.
        let dir = try makeIsolatedTempDir("inbox-ui-render")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        let unifiedJSON = """
        {
          "header": {"ready_state": {"Ready": {"text": "已就绪"}}, "resolved_locale": "zh-Hans"},
          "sidebar": {"unified_profile_mode": true},
          "status_menu": {"active_profile_name": "Codex", "unified_profile_mode": true},
          "session_strip": {
            "slots": [
              {"slot_index": 0, "key_binding_id": "AG00", "kind": "NeedsAttention", "agent_badge": "AG", "title": "Approve deploy", "place": {"kind": "antigravity", "conversation_id": "1", "workspace_path": "/w"}},
              {"slot_index": 1, "key_binding_id": "AG01", "kind": "Error", "agent_badge": "CX", "title": "Test failed", "place": {"kind": "codex", "thread_id": "2", "host_id": "local", "workspace_path": "/w"}},
              {"slot_index": 2, "key_binding_id": "AG02", "kind": "Working", "agent_badge": "RX", "title": "Cargo check", "place": {"kind": "session", "adapter": "rex", "session": "3"}},
              {"slot_index": 3, "key_binding_id": "AG03", "kind": "BlueDotCompleted", "agent_badge": "CU", "title": "Refactored", "place": {"kind": "session", "adapter": "cursor", "session": "4"}},
              {"slot_index": 4, "key_binding_id": "AG04", "kind": "Idle", "agent_badge": "AG", "title": "Docs sync", "place": {"kind": "antigravity", "conversation_id": "5", "workspace_path": "/w"}},
              {"slot_index": 5, "key_binding_id": "AG05", "kind": "Idle", "agent_badge": "CX", "title": "Audit logs", "place": {"kind": "codex", "thread_id": "6", "host_id": "local", "workspace_path": "/w"}}
            ],
            "unified_inbox_mode": true,
            "intent_bound_agent": "codex",
            "inbox_urgent_count": 2
          }
        }
        """
        let unifiedPayload = try JSONDecoder().decode(WorkbenchSlicesPayload.self, from: Data(unifiedJSON.utf8))
        store.commitDomainSlices(from: unifiedPayload)

        let headerHost = NSHostingView(rootView: WorkbenchHeaderBarView(store: store))
        headerHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(
            headerHost.fittingSize.width,
            820,
            "WorkbenchHeaderBarView with IntentBoundAgentPill must still fit inside 820pt minimum width"
        )

        let wbHost = NSHostingView(rootView: ClassicWorkbenchView(store: store).frame(width: 820, height: 640))
        wbHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(
            wbHost.fittingSize.width,
            820.5,
            "ClassicWorkbenchView with 6 unified inbox slot badges must fit 820pt width"
        )

        let popoverHost = NSHostingView(rootView: StatusMenuPopoverView(store: store, onOpenMainWindow: {}))
        popoverHost.frame = NSRect(x: 0, y: 0, width: 348, height: 10)
        popoverHost.layoutSubtreeIfNeeded()
        let popHeight = ceil(popoverHost.fittingSize.height)
        XCTAssertLessThanOrEqual(popoverHost.fittingSize.width, 348.5, "6 compact inbox badges must not overflow 348pt popover width")
        XCTAssertLessThan(popHeight, 760, "StatusMenuPopoverView with Unified Inbox controls must remain compact")

        if let outputDir {
            popoverHost.frame = NSRect(x: 0, y: 0, width: 348, height: popHeight)
            let popWindow = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 348, height: popHeight),
                styleMask: [.borderless],
                backing: .buffered,
                defer: false
            )
            popWindow.appearance = NSAppearance(named: .aqua)
            popWindow.contentView = popoverHost
            popoverHost.layoutSubtreeIfNeeded()
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            let bitmap = try XCTUnwrap(popoverHost.bitmapImageRepForCachingDisplay(in: popoverHost.bounds))
            popoverHost.cacheDisplay(in: popoverHost.bounds, to: bitmap)
            let png = try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
            try png.write(to: outputDir.appendingPathComponent("popover-unified-inbox.png"))
            popWindow.orderOut(nil)
        }
    }

    private func axAttribute(_ element: AXUIElement, _ attribute: String) -> AnyObject? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, attribute as CFString, &value) == .success else {
            return nil
        }
        return value
    }

    private func allAXIdentifiers(in root: AXUIElement) -> Set<String> {
        var ids = Set<String>()
        var stack: [AXUIElement] = [root]
        while let current = stack.popLast() {
            if let id = axAttribute(current, kAXIdentifierAttribute) as? String, !id.isEmpty {
                ids.insert(id)
            }
            if let children = axAttribute(current, kAXChildrenAttribute) as? [AXUIElement] {
                stack.append(contentsOf: children)
            }
        }
        return ids
    }

    @MainActor
    func testAccessibilityTreeExposesHudAndUnifiedInboxGatingByUnifiedProfileMode() throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        app.finishLaunching()

        func hostedAXIdentifiers<V: View>(_ view: V, width: CGFloat, height: CGFloat) throws -> Set<String> {
            let title = "mi-hud-ax-\(UUID().uuidString)"
            let host = NSHostingView(rootView: view)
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
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
            defer { window.orderOut(nil) }

            let appEl = AXUIElementCreateApplication(ProcessInfo.processInfo.processIdentifier)
            let windows = try XCTUnwrap(axAttribute(appEl, kAXWindowsAttribute) as? [AXUIElement])
            let target = try XCTUnwrap(windows.first { (axAttribute($0, kAXTitleAttribute) as? String) == title })
            return allAXIdentifiers(in: target)
        }

        // 1. ModelPickerHUDCardView exposes all 5 HUD AX IDs.
        let hudIds = try hostedAXIdentifiers(
            ModelPickerHUDCardView(projection: sampleProjection(selectedModelIndex: 1, selectedEffortIndex: 2, isAxFallback: true, modelCount: 4)),
            width: ModelPickerHUDLayout.cardWidth,
            height: 280
        )
        for required in [
            AccessibilityID.hudModelPickerPanel,
            AccessibilityID.hudModelPickerAgentBadge,
            AccessibilityID.hudModelPickerRow("gpt-5.4"),
            AccessibilityID.hudModelPickerRow("gpt-5.4-mini"),
            AccessibilityID.hudModelPickerEffortChip("high"),
            AccessibilityID.hudModelPickerFallbackHint,
        ] {
            XCTAssertTrue(hudIds.contains(required), "ModelPickerHUDCardView missing AX ID: \(required)")
        }

        // 2. Unified Inbox toggle & intent-bound badge are gated by unifiedProfileMode == true.
        let dir = try makeIsolatedTempDir("inbox-ax-gating")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        let enabledJSON = """
        {
          "sidebar": {"unified_profile_mode": true},
          "status_menu": {"active_profile_name": "Codex", "unified_profile_mode": true},
          "session_strip": {
            "slots": [],
            "unified_inbox_mode": true,
            "intent_bound_agent": "codex",
            "inbox_urgent_count": 1
          }
        }
        """
        store.commitDomainSlices(from: try JSONDecoder().decode(WorkbenchSlicesPayload.self, from: Data(enabledJSON.utf8)))
        let unifiedPopoverIds = try hostedAXIdentifiers(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348,
            height: 680
        )
        XCTAssertTrue(unifiedPopoverIds.contains(AccessibilityID.sessionsUnifiedInboxToggle))
        XCTAssertTrue(unifiedPopoverIds.contains(AccessibilityID.sessionsIntentBoundBadge))

        let legacyJSON = """
        {
          "sidebar": {"unified_profile_mode": false},
          "status_menu": {"active_profile_name": "Codex", "unified_profile_mode": false},
          "session_strip": {
            "slots": [],
            "unified_inbox_mode": true,
            "intent_bound_agent": "codex",
            "inbox_urgent_count": 1
          }
        }
        """
        store.commitDomainSlices(from: try JSONDecoder().decode(WorkbenchSlicesPayload.self, from: Data(legacyJSON.utf8)))
        let legacyPopoverIds = try hostedAXIdentifiers(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348,
            height: 680
        )
        XCTAssertFalse(legacyPopoverIds.contains(AccessibilityID.sessionsUnifiedInboxToggle))
        XCTAssertFalse(legacyPopoverIds.contains(AccessibilityID.sessionsIntentBoundBadge))
    }
}
