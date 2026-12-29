import AppKit
import ApplicationServices
import Foundation
import XCTest
@testable import MicroInputUI

final class UnifiedInboxUITests: XCTestCase {
    private func makeIsolatedTempDir(_ name: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-inbox-test-\(name)-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    private func encodeSortedJSON(_ command: CoreCommand) throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys]
        let data = try encoder.encode(command)
        return try XCTUnwrap(String(data: data, encoding: .utf8))
    }

    func testWireDecodingParityForUnifiedInboxAndBackwardCompatibility() throws {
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

    func testWireDecodingParityForActiveHudContent() throws {
        let hidden = try JSONDecoder().decode(OverlaySliceModel.self, from: Data(#"{"content":"Hidden"}"#.utf8))
        XCTAssertEqual(hidden.content, .hidden)
        XCTAssertNil(hidden.cheatSheet)

        let suppressed = try JSONDecoder().decode(
            OverlaySliceModel.self,
            from: Data(#"{"content":"SuppressedByActiveWorkbench"}"#.utf8)
        )
        XCTAssertEqual(suppressed.content, .suppressedByActiveWorkbench)

        let toast = try JSONDecoder().decode(
            OverlaySliceModel.self,
            from: Data(#"{"content":{"PassiveToast":{"profile_name":"Codex","mode_summary":"Locked"}}}"#.utf8)
        )
        XCTAssertEqual(toast.content, .passiveToast(profileName: "Codex", modeSummary: "Locked"))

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
    }

    func testUnifiedInboxAccessibilityIdentifiersRegistered() {
        let staticSet = Set(AccessibilityID.allStaticIDs)
        XCTAssertTrue(staticSet.contains(AccessibilityID.sessionsUnifiedInboxToggle))
        XCTAssertTrue(staticSet.contains(AccessibilityID.sessionsIntentBoundBadge))
    }

    @MainActor
    func testUnifiedInboxViewsRenderCompactly() throws {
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

        for compact in [true, false] {
            let badges = inboxBadges(store, compact: compact)
            try captureLayout(badges.sizedForTest(width: compact ? 312 : 620), name: compact ? "compact" : "full")
            let buttons = badges.visibleSubviews(ofType: ActionButton.self)
            XCTAssertEqual(buttons.compactMap { $0.accessibilityValue() as? String },
                           ["待回应", "执行异常", "进行中", "已完成", "就绪", "就绪"])
            let dots = buttons.compactMap { $0.visibleSubviews(ofType: NSTextField.self).first }
            XCTAssertEqual(dots.map(\.stringValue), Array(repeating: "●", count: 6))
            XCTAssertEqual(dots.compactMap(\.textColor), [
                UITheme.statusWarningText, UITheme.statusErrorText, UITheme.statusSuccess,
                UITheme.textPrimary, UITheme.textMuted, UITheme.textMuted,
            ])
        }

        let headerHost = WorkbenchHeaderBarView(store: store)
        headerHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(
            headerHost.fittingSize.width,
            820,
            "WorkbenchHeaderBarView with IntentBoundAgentPill must still fit inside 820pt minimum width"
        )

        let wbHost = ClassicWorkbenchView(store: store).sizedForTest(width: 820, height: 640)
        wbHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(
            wbHost.fittingSize.width,
            820.5,
            "ClassicWorkbenchView with 6 unified inbox slot badges must fit 820pt width"
        )

        let popoverHost = StatusMenuPopoverView(store: store, onOpenMainWindow: {})
        popoverHost.frame = NSRect(x: 0, y: 0, width: 348, height: 10)
        popoverHost.layoutSubtreeIfNeeded()
        let popHeight = ceil(popoverHost.fittingSize.height)
        XCTAssertLessThanOrEqual(popoverHost.fittingSize.width, 348.5, "6 compact inbox badges must not overflow 348pt popover width")
        XCTAssertLessThan(popHeight, 760, "StatusMenuPopoverView with Unified Inbox controls must remain compact")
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
    func testAccessibilityTreeExposesUnifiedInboxGatingByUnifiedProfileMode() throws {
        func windowAXIdentifiers(_ view: NSView, width: CGFloat, height: CGFloat) throws -> Set<String> {
            let (window, _, title) = makeAccessibilityWindow(view, width: width, height: height)
            defer { window.orderOut(nil) }

            let appEl = AXUIElementCreateApplication(ProcessInfo.processInfo.processIdentifier)
            let windows = try XCTUnwrap(axAttribute(appEl, kAXWindowsAttribute) as? [AXUIElement])
            let target = try XCTUnwrap(windows.first { (axAttribute($0, kAXTitleAttribute) as? String) == title })
            return allAXIdentifiers(in: target)
        }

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
        let unifiedPopoverIds = try windowAXIdentifiers(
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
        let legacyPopoverIds = try windowAXIdentifiers(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348,
            height: 680
        )
        XCTAssertFalse(legacyPopoverIds.contains(AccessibilityID.sessionsUnifiedInboxToggle))
        XCTAssertFalse(legacyPopoverIds.contains(AccessibilityID.sessionsIntentBoundBadge))
    }
}
