import AppKit
import Foundation
import SwiftUI
import XCTest
@testable import MicroInputUI

final class DesignSystemVerificationTests: XCTestCase {
    private func makeIsolatedTempDir(_ name: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("mi-design-test-\(name)-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    @MainActor
    private func makeHostedWindow<V: View>(
        _ rootView: V,
        width: CGFloat,
        fixedHeight: CGFloat? = nil
    ) -> (NSWindow, NSHostingView<some View>) {
        let wrapped = rootView
            .environment(\.colorScheme, .light)
        let host = NSHostingView(rootView: wrapped)
        host.appearance = NSAppearance(named: .aqua)
        host.frame = NSRect(x: 0, y: 0, width: width, height: fixedHeight ?? 10)
        host.layoutSubtreeIfNeeded()
        let height = fixedHeight ?? max(1, ceil(host.fittingSize.height))
        host.frame = NSRect(x: 0, y: 0, width: width, height: height)

        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: width, height: height),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        window.appearance = NSAppearance(named: .aqua)
        window.backgroundColor = .clear
        window.isOpaque = false
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.02))
        host.layoutSubtreeIfNeeded()
        return (window, host)
    }

    @MainActor
    private func collectTriggerRects(in root: NSView) -> [NSRect] {
        var results: [NSRect] = []
        func visit(_ view: NSView) {
            let typeName = String(describing: type(of: view))
            if typeName == "NSView", view.subviews.isEmpty, view.bounds.width > 50, view.bounds.height >= 24, view.bounds.height <= 44 {
                let rectInRoot = view.convert(view.bounds, to: root)
                results.append(rectInRoot)
            }
            for child in view.subviews {
                visit(child)
            }
        }
        visit(root)
        return results.sorted { $0.minY < $1.minY }
    }

    @MainActor
    func testSelectDropdownTriggerStaysCompactAndRightAligned() {
        let singleOptions: [SelectOption<String>] = [
            .init(value: "65", title: "适中 65%"),
            .init(value: "100", title: "明亮 100%"),
            .init(value: "30", title: "柔和 30%"),
        ]

        let standaloneHost = NSHostingView(
            rootView: SelectDropdown(options: singleOptions, selection: "65", minTriggerWidth: 108) { _ in }
        )
        standaloneHost.layoutSubtreeIfNeeded()
        let standaloneSize = standaloneHost.fittingSize
        XCTAssertGreaterThanOrEqual(standaloneSize.width, 100, "SelectDropdown must honor minTriggerWidth")
        XCTAssertLessThan(standaloneSize.width, 200, "SelectDropdown trigger must remain a compact capsule rather than stretching across the row")
        XCTAssertGreaterThanOrEqual(standaloneSize.height, 28)
        XCTAssertLessThanOrEqual(standaloneSize.height, 40)

        for windowWidth in [CGFloat(820), CGFloat(1180)] {
            let cardWidth = min(windowWidth - UITheme.Layout.sidebarWidth - 56, 680)
            let card = VStack(spacing: 0) {
                SettingsCard {
                    SettingsRow("整体亮度", showsDivider: true) {
                        SelectDropdown(options: singleOptions, selection: "65", minTriggerWidth: 108) { _ in }
                    }
                    SettingsRow("完成与空闲时的颜色", subtitle: "有未读完成的任务时显示的主色", showsDivider: true) {
                        SelectDropdown(options: singleOptions, selection: "100", minTriggerWidth: 108) { _ in }
                    }
                    SettingsRow("仅在有活跃会话时亮起背光指示", showsDivider: false) {
                        SelectDropdown(options: singleOptions, selection: "30", minTriggerWidth: 108) { _ in }
                    }
                }
            }
            .padding(20)
            .frame(width: cardWidth)
            .background(UITheme.pageBackground)

            let (window, host) = makeHostedWindow(card, width: cardWidth)
            defer { window.orderOut(nil) }

            XCTAssertGreaterThan(host.fittingSize.height, 140)
            let rects = collectTriggerRects(in: host)
            XCTAssertEqual(rects.count, 3, "Expected one anchor probe NSView per SelectDropdown row at width \(windowWidth)")
            if let firstMaxX = rects.first?.maxX {
                for rect in rects {
                    XCTAssertLessThan(rect.width, 200, "Dropdown inside SettingsRow must stay compact")
                    XCTAssertEqual(rect.maxX, firstMaxX, accuracy: 1.0, "All SettingsRow dropdown triggers must right-align to the same trailing edge")
                }
            }
        }
    }

    @MainActor
    func testDropdownMenuCardSingleLineAndTwoLineLayoutAndSelection() {
        let singleLineOptions: [SelectOption<String>] = [
            .init(value: "1m", title: "1 分钟"),
            .init(value: "5m", title: "5 分钟"),
            .init(value: "15m", title: "15 分钟"),
            .init(value: "never", title: "从不"),
        ]
        let longSubtitle = "当后台编码代理会话正在流式执行工具与测试验证时，使用柔和低干扰的呼吸绿光持续提示运行进展。"
        let twoLineOptions: [SelectOption<String>] = [
            .init(value: "#3B82F6", title: "海洋蓝", subtitle: "默认完成与空闲蓝光"),
            .init(value: "#14C76B", title: "翡翠绿", subtitle: longSubtitle),
            .init(value: "#FFAA00", title: "琥珀金", subtitle: "温暖待确认提示暖光"),
            .init(value: "#FFFFFF", title: "纯白", subtitle: "纯净中性单色背光"),
        ]

        var pickedValue = "#3B82F6"
        let singleHost = NSHostingView(
            rootView: DropdownMenuCardView(options: singleLineOptions, selectedValue: "5m", minWidth: 176) { _ in }
        )
        singleHost.layoutSubtreeIfNeeded()

        let twoLineCard = DropdownMenuCardView(options: twoLineOptions, selectedValue: pickedValue, minWidth: 176) { chosen in
            pickedValue = chosen
        }
        let (window, twoLineHost) = makeHostedWindow(twoLineCard, width: 280)
        defer { window.orderOut(nil) }

        XCTAssertEqual(singleHost.fittingSize.width, 176, accuracy: 1.0)
        XCTAssertEqual(twoLineHost.fittingSize.width, 280, accuracy: 1.0)
        XCTAssertGreaterThan(
            twoLineHost.fittingSize.height,
            singleHost.fittingSize.height + 60,
            "Two-line DropdownMenuCardView must expand vertically to fit subtitles without clipping"
        )

        let measuredLongSubtitleHeight = (longSubtitle as NSString).boundingRect(
            with: NSSize(width: CGFloat(244), height: .greatestFiniteMagnitude),
            options: [.usesLineFragmentOrigin, .usesFontLeading],
            attributes: [.font: NSFont.systemFont(ofSize: 13)]
        ).height
        XCTAssertGreaterThan(measuredLongSubtitleHeight, 24, "Fixture subtitle must wrap onto multiple lines")
        XCTAssertGreaterThan(twoLineHost.fittingSize.height, measuredLongSubtitleHeight + 160)

        twoLineCard.onSelect("#14C76B")
        XCTAssertEqual(pickedValue, "#14C76B")
    }

    @MainActor
    func testHeaderFitsMinimumWindowWidthAndLightingPageDeduplicatesButtons() throws {
        let dir = try makeIsolatedTempDir("header-min-width")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        let headerHost = NSHostingView(rootView: WorkbenchHeaderBarView(store: store))
        headerHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(
            headerHost.fittingSize.width,
            820,
            "WorkbenchHeaderBarView minimum intrinsic width must fit inside the 820pt minimum window width without clipping 按键速查"
        )

        let workbenchHost = NSHostingView(rootView: ClassicWorkbenchView(store: store).frame(width: 820, height: 640))
        workbenchHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(
            workbenchHost.fittingSize.width,
            820,
            "ClassicWorkbenchView must fit inside 820x640 minimum window size without horizontal overflow"
        )

        let (window, rootHost) = makeHostedWindow(WorkbenchRootView(store: store), width: 820, fixedHeight: 640)
        defer { window.orderOut(nil) }
        XCTAssertEqual(rootHost.bounds.width, 820, accuracy: 0.5)
    }

    @MainActor
    func testCheatSheetSpatialLayoutMapsAllFourPhysicalRowsInSplitAndMergedModes() throws {
        let dir = try makeIsolatedTempDir("cheatsheet-spatial")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        store.dispatch("canvas", ["SetBottomRowLayout": "split"])
        store.dispatch("overlay", "ToggleCheatSheet")
        let splitSheet = try XCTUnwrap(store.overlay.cheatSheet)
        let splitLayout = CheatSheetSpatialLayout(sheet: splitSheet)

        XCTAssertTrue(splitLayout.isSplitBottomRow)
        XCTAssertEqual(splitLayout.rows.count, 4)
        XCTAssertEqual(splitLayout.rows[0].map(\.bindingIds), [["AG13", "AG14", "ENC_CLK"], ["AG00"], ["AG01"], ["AG15", "AG16", "AG17", "AG18"]])
        XCTAssertEqual(splitLayout.rows[1].map(\.bindingIds), [["AG02"], ["AG03"], ["AG04"], ["AG05"]])
        XCTAssertEqual(splitLayout.rows[2].map(\.bindingIds), [["AG06"], ["AG07"], ["AG08"], ["AG09"]])
        XCTAssertEqual(splitLayout.rows[3].map(\.bindingIds), [[], ["AG10"], ["AG11"], ["AG12"]])
        XCTAssertEqual(splitLayout.rows[3].map(\.spanCols), [1, 1, 1, 1])

        store.dispatch("overlay", "CloseCheatSheet")
        store.dispatch("canvas", ["SetBottomRowLayout": "merged"])
        store.dispatch("overlay", "ToggleCheatSheet")
        let mergedSheet = try XCTUnwrap(store.overlay.cheatSheet)
        let mergedLayout = CheatSheetSpatialLayout(sheet: mergedSheet)

        XCTAssertFalse(mergedLayout.isSplitBottomRow)
        XCTAssertEqual(mergedLayout.rows.count, 4)
        XCTAssertEqual(mergedLayout.rows[3].map(\.bindingIds), [[], ["AG10"], ["AG12"]])
        XCTAssertEqual(mergedLayout.rows[3].map(\.spanCols), [1, 2, 1])
    }

    @MainActor
    func testDropdownPanelCapsLongOptionListsClampsScreenBoundsAndCleansUpOnWindowCloseAndDeinit() throws {
        let thirtyOptions: [SelectOption<String>] = (0..<30).map { idx in
            SelectOption(
                value: "opt-\(idx)",
                title: "分支动作 \(idx)",
                subtitle: "宏步骤与系统快捷键详情 \(idx)"
            )
        }
        let card = DropdownMenuCardView(
            options: thirtyOptions,
            selectedValue: "opt-0",
            hostedInPanel: true
        ) { _ in }
        let cardHost = NSHostingView(rootView: card)
        cardHost.layoutSubtreeIfNeeded()
        XCTAssertLessThan(cardHost.fittingSize.height, 400)

        let visible = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let anchor = NSView(frame: NSRect(x: 20, y: 12, width: 120, height: 28))
        let parentWindow = NSWindow(
            contentRect: NSRect(x: visible.minX + 40, y: visible.minY + 12, width: 320, height: 80),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        let container = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 80))
        container.addSubview(anchor)
        parentWindow.contentView = container

        let upperTriggerWindow = NSWindow(
            contentRect: NSRect(x: visible.minX + 40, y: visible.minY + 12, width: 320, height: visible.height - 24),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        let upperAnchor = NSView(frame: NSRect(x: 20, y: visible.height - 80, width: 120, height: 28))
        let upperContainer = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: visible.height - 24))
        upperContainer.addSubview(upperAnchor)
        upperTriggerWindow.contentView = upperContainer
        defer {
            parentWindow.orderOut(nil)
            upperTriggerWindow.orderOut(nil)
        }

        let controller = DropdownPanelController()
        controller.present(from: anchor, content: card)
        let popup = try XCTUnwrap(controller.panel)
        let actualVisible = parentWindow.screen?.visibleFrame ?? visible
        XCTAssertGreaterThanOrEqual(popup.frame.minY + DropdownPanelController.bottomInset, actualVisible.minY + 7.5)
        XCTAssertLessThanOrEqual(popup.frame.maxY - DropdownPanelController.topInset, actualVisible.maxY - 7.5)

        NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: parentWindow)
        XCTAssertFalse(controller.isOpen)
        XCTAssertNil(controller.panel)

        var transientController: DropdownPanelController? = DropdownPanelController()
        transientController?.present(from: upperAnchor, content: card)
        let transientPopup = try XCTUnwrap(transientController?.panel)
        XCTAssertTrue(transientPopup.isVisible)
        transientController = nil
        XCTAssertFalse(transientPopup.isVisible)
    }

    @MainActor
    private func hasScrollView(in root: NSView) -> Bool {
        if root is NSScrollView {
            return true
        }
        return root.subviews.contains { hasScrollView(in: $0) }
    }

    @MainActor
    func testStatusMenuAlwaysShowsCheatSheetGeometryWithoutClipping() throws {
        let dir = try makeIsolatedTempDir("status-menu-cheat-sheet")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        XCTAssertNotNil(store.statusMenu.cheatSheetPreview)
        store.dispatch("canvas", ["SetBottomRowLayout": "split"])
        let splitPreview = try XCTUnwrap(store.statusMenu.cheatSheetPreview)
        XCTAssertEqual(splitPreview.keyCells.count, 20)
        XCTAssertEqual(Set(splitPreview.keyCells.map(\.bindingId)).count, 20)

        let miniHost = NSHostingView(rootView: PopoverMiniCheatSheetView(sheet: splitPreview).frame(width: 320))
        miniHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(miniHost.fittingSize.width, 320.5)
        XCTAssertLessThan(miniHost.fittingSize.height, 300)

        let (splitWin, splitHost) = makeHostedWindow(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348
        )
        defer { splitWin.orderOut(nil) }
        XCTAssertEqual(splitHost.fittingSize.width, 348, accuracy: 1.0)
        XCTAssertLessThan(splitHost.fittingSize.height, 760)
        XCTAssertFalse(hasScrollView(in: splitHost), "StatusMenuPopoverView must never embed NSScrollView")

        let splitBitmap = try XCTUnwrap(splitHost.bitmapImageRepForCachingDisplay(in: splitHost.bounds))
        splitHost.cacheDisplay(in: splitHost.bounds, to: splitBitmap)
        XCTAssertNotNil(splitBitmap.representation(using: .png, properties: [:]))

        let splitLayout = CheatSheetSpatialLayout(sheet: splitPreview)
        XCTAssertTrue(splitLayout.isSplitBottomRow)
        XCTAssertEqual(splitLayout.rows.count, 4)
        for cell in splitPreview.keyCells {
            XCTAssertFalse(cell.shortLabel.isEmpty)
            XCTAssertFalse(cell.shortLabel.contains("…"), "Canonical split cheat-sheet shortLabel must not truncate with ellipsis: \(cell.shortLabel)")
            if ["AG13", "AG14", "ENC_CLK"].contains(cell.bindingId) {
                let w = (cell.shortLabel as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: 9 * 0.75, weight: .medium)]).width
                XCTAssertLessThanOrEqual(w, 52, "Rotary shortLabel \(cell.shortLabel) must fit 1U rotary row")
            } else if ["AG15", "AG16", "AG17", "AG18"].contains(cell.bindingId) {
                let h = (cell.shortLabel as NSString).boundingRect(
                    with: NSSize(width: CGFloat(22), height: .greatestFiniteMagnitude),
                    options: [.usesLineFragmentOrigin, .usesFontLeading],
                    attributes: [.font: NSFont.systemFont(ofSize: 8 * 0.75, weight: .medium)]
                ).height
                XCTAssertLessThanOrEqual(h, 24, "Joystick shortLabel \(cell.shortLabel) must fit 2x2 quadrant height")
            } else {
                let h = (cell.shortLabel as NSString).boundingRect(
                    with: NSSize(width: CGFloat(60), height: .greatestFiniteMagnitude),
                    options: [.usesLineFragmentOrigin, .usesFontLeading],
                    attributes: [.font: NSFont.systemFont(ofSize: 10.5 * 0.82, weight: .medium)]
                ).height
                XCTAssertLessThanOrEqual(h, 34, "1U key shortLabel \(cell.shortLabel) must fit 2-line budget")
            }
        }

        store.dispatch("canvas", ["SetBottomRowLayout": "merged"])
        let mergedPreview = try XCTUnwrap(store.statusMenu.cheatSheetPreview)
        XCTAssertEqual(mergedPreview.keyCells.count, 19)
        XCTAssertFalse(mergedPreview.keyCells.map(\.bindingId).contains("AG11"), "Merged 2U layout must omit AG11")
        let mergedAg10 = try XCTUnwrap(mergedPreview.keyCells.first(where: { $0.bindingId == "AG10" }))
        XCTAssertEqual(mergedAg10.shortLabel, "按住说话")
        for cell in mergedPreview.keyCells {
            XCTAssertFalse(cell.shortLabel.contains("…"), "Canonical merged cheat-sheet shortLabel must not contain ellipsis: \(cell.shortLabel)")
        }

        let (mergedWin, mergedHost) = makeHostedWindow(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348
        )
        defer { mergedWin.orderOut(nil) }
        XCTAssertEqual(mergedHost.fittingSize.width, 348, accuracy: 1.0)
        XCTAssertLessThan(mergedHost.fittingSize.height, 760)

        store.dispatch("overlay", "ToggleCheatSheet")
        XCTAssertTrue(store.overlay.cheatSheetVisible)
        store.dispatch("overlay", "CloseCheatSheet")
        XCTAssertFalse(store.overlay.cheatSheetVisible)

        let anchorTopY = (NSScreen.main?.frame.maxY ?? 900) - 28
        let anchorWindow = NSWindow(
            contentRect: NSRect(x: 100, y: anchorTopY, width: 80, height: 28),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        anchorWindow.isReleasedWhenClosed = false
        let anchorButton = NSButton(frame: NSRect(x: 0, y: 0, width: 40, height: 24))
        anchorWindow.contentView = anchorButton
        anchorWindow.orderFrontRegardless()
        defer {
            anchorWindow.orderOut(nil)
            anchorWindow.close()
        }

        let persistentPopover = NSPopover()
        persistentPopover.animates = false
        let hc = NSHostingController(
            rootView: StatusMenuPopoverView(store: store, onOpenMainWindow: {})
        )
        hc.sizingOptions = [.preferredContentSize]
        persistentPopover.contentViewController = hc
        defer {
            if persistentPopover.isShown {
                persistentPopover.performClose(nil)
            }
        }

        hc.view.layoutSubtreeIfNeeded()
        let size1 = hc.sizeThatFits(in: NSSize(width: CGFloat(348), height: .greatestFiniteMagnitude))
        persistentPopover.contentSize = size1
        persistentPopover.show(relativeTo: anchorButton.bounds, of: anchorButton, preferredEdge: .minY)
        let h1 = persistentPopover.contentSize.height
        let renderedH1 = hc.view.frame.height
        XCTAssertEqual(size1.width, 348, accuracy: 1.0)
        XCTAssertLessThan(h1, 760)
        persistentPopover.performClose(nil)

        store.dispatch("canvas", ["SetBottomRowLayout": "split"])
        hc.view.layoutSubtreeIfNeeded()
        let size2 = hc.sizeThatFits(in: NSSize(width: CGFloat(348), height: .greatestFiniteMagnitude))
        persistentPopover.contentSize = size2
        persistentPopover.show(relativeTo: anchorButton.bounds, of: anchorButton, preferredEdge: .minY)
        let h2 = persistentPopover.contentSize.height
        XCTAssertEqual(size2.width, 348, accuracy: 1.0)
        XCTAssertEqual(h2, h1, accuracy: 2.0)
        XCTAssertEqual(hc.view.frame.height, renderedH1, accuracy: 2.0)
        if let screen = NSScreen.main, screen.visibleFrame.height >= size2.height + 60 {
            XCTAssertEqual(hc.view.frame.height, size2.height, accuracy: 2.0)
        }
        persistentPopover.performClose(nil)
    }

    @MainActor
    func testCheatSheetSpatialLayoutDeduplicatesRepeatedBindingIdsKeepingFirstEntry() {
        let sheet = CheatSheetModel(
            profileName: "Antigravity",
            routingSummary: "手动选择方案",
            keyCells: [
                CheatSheetCellModel(bindingId: "AG00", controlName: "左上键", label: "首选动作", available: true),
                CheatSheetCellModel(bindingId: "AG00", controlName: "左上键", label: "重复动作", available: false),
                CheatSheetCellModel(bindingId: "AG11", controlName: "底中键", label: "拆分布局", available: true),
            ]
        )
        let layout = CheatSheetSpatialLayout(sheet: sheet)
        XCTAssertTrue(layout.isSplitBottomRow)
        if case let .key(cell, bindingId, _, _) = layout.rows[0][1] {
            XCTAssertEqual(bindingId, "AG00")
            XCTAssertEqual(cell?.label, "首选动作")
        } else {
            XCTFail("Expected key cell at row 0 col 1")
        }
    }

    @MainActor
    func testWheelMenuCopyUnificationAndToggleContract() throws {
        XCTAssertEqual(WorkbenchDestination.radial.rawValue, "轮盘菜单")
        XCTAssertFalse(WorkbenchDestination.allCases.map(\.rawValue).contains("动作库"))

        let dir = try makeIsolatedTempDir("wheel-menu")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        XCTAssertFalse(store.statusMenu.radialMenuEnabled)
        XCTAssertEqual(store.statusMenu.radialSlots.count, 8)

        store.dispatch("status_menu", ["SetRadialMenuEnabled": true])
        XCTAssertTrue(store.statusMenu.radialMenuEnabled)
        store.dispatch("status_menu", ["SetRadialMenuEnabled": false])
        XCTAssertFalse(store.statusMenu.radialMenuEnabled)

        store.dispatch("canvas", ["SelectSurface": "EncoderHold"])
        let (encWin, encHost) = makeHostedWindow(
            ClassicWorkbenchView(store: store),
            width: 960,
            fixedHeight: 680
        )
        defer { encWin.orderOut(nil) }
        XCTAssertEqual(encHost.bounds.width, 960, accuracy: 0.5)

        store.dispatch("canvas", ["SelectSurface": "Joystick"])
        store.dispatch("inspector", ["SetJoystickMode": "mouse"])
        let hwSheet = try XCTUnwrap(store.statusMenu.cheatSheetPreview)
        let hwLayout = CheatSheetSpatialLayout(sheet: hwSheet)
        XCTAssertEqual(hwLayout.rows.count, 4)
        let ag15 = try XCTUnwrap(hwSheet.keyCells.first(where: { $0.bindingId == "AG15" }))
        XCTAssertEqual(ag15.shortLabel, "鼠标指针")
        let ag18 = try XCTUnwrap(hwSheet.keyCells.first(where: { $0.bindingId == "AG18" }))
        XCTAssertEqual(ag18.shortLabel, "—")

        let (workbenchWindow, workbenchHost) = makeHostedWindow(
            ClassicWorkbenchView(store: store),
            width: 960,
            fixedHeight: 680
        )
        defer { workbenchWindow.orderOut(nil) }
        XCTAssertGreaterThan(workbenchHost.bounds.height, 0)

        let (popoverWindow, popoverHost) = makeHostedWindow(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348
        )
        defer { popoverWindow.orderOut(nil) }
        XCTAssertGreaterThan(popoverHost.bounds.height, 0)
    }

    @MainActor
    func testGeneralSettingsAboutAndSoftwareUpdateLayoutFitsSupportedWidths() throws {
        let dir = try makeIsolatedTempDir("general-about-layout")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)

        let identity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: "craft.semantic.micro-input.dev",
            feedURLString: "https://github.com/semantic-craft/micro-input/releases/latest/download/appcast.xml",
            publicEDKey: "lwr8Uv2vLk5q4IOem6pjd3V5/EF9aHb2kx/4pzIfKJc="
        )
        let updater = SoftwareUpdateController(
            identity: identity,
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_DISABLE_UPDATER": "1"]
        )

        var openedURLs: [URL] = []
        let section = AboutAndUpdatesSettingsSection(
            updater: updater,
            engineVersion: store.header.engineVersion,
            openURLHandler: { openedURLs.append($0) }
        )
        .padding(28)
        .frame(width: 720)
        let (sectionWin, sectionHost) = makeHostedWindow(section, width: 720)
        defer { sectionWin.orderOut(nil) }
        XCTAssertGreaterThan(sectionHost.bounds.height, 180)
        XCTAssertLessThanOrEqual(sectionHost.fittingSize.width, 720.5)
        XCTAssertTrue(openedURLs.isEmpty)

        for (width, height) in [(CGFloat(820), CGFloat(640)), (CGFloat(1180), CGFloat(740))] {
            let nav = WorkbenchNavigationModel(destination: .general)
            let (win, host) = makeHostedWindow(
                ClassicWorkbenchView(store: store, navigation: nav, updater: updater),
                width: width,
                fixedHeight: height
            )
            defer { win.orderOut(nil) }
            XCTAssertEqual(host.bounds.width, width, accuracy: 0.5)
            XCTAssertEqual(host.bounds.height, height, accuracy: 0.5)
        }

        var settingsOpened = false
        let (popWin, popHost) = makeHostedWindow(
            StatusMenuPopoverView(
                store: store,
                updater: updater,
                onOpenMainWindow: {},
                onOpenSettings: { settingsOpened = true },
                onCheckForUpdates: {}
            ),
            width: 348
        )
        defer { popWin.orderOut(nil) }
        XCTAssertGreaterThan(popHost.bounds.height, 260)
        XCTAssertLessThanOrEqual(popHost.bounds.height, 760)
        XCTAssertFalse(settingsOpened)
    }

    @MainActor
    func testReorganizedWorkbenchDestinationsAndStatusPopoverLayouts() throws {
        let dir = try makeIsolatedTempDir("reorganized-layouts")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        let updater = SoftwareUpdateController(
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_DISABLE_UPDATER": "1"]
        )

        for destination in [WorkbenchDestination.device, .profiles, .lighting, .radial, .general] {
            for (width, height) in [(CGFloat(820), CGFloat(640)), (CGFloat(1180), CGFloat(740))] {
                let nav = WorkbenchNavigationModel(destination: destination)
                let (win, host) = makeHostedWindow(
                    ClassicWorkbenchView(store: store, navigation: nav, updater: updater)
                        .frame(width: width, height: height),
                    width: width,
                    fixedHeight: height
                )
                defer { win.orderOut(nil) }
                XCTAssertEqual(host.bounds.width, width, accuracy: 0.5)
                XCTAssertEqual(host.bounds.height, height, accuracy: 0.5)
                XCTAssertLessThanOrEqual(host.fittingSize.width, width + 0.5)
            }
        }

        for enabled in [false, true] {
            store.dispatch("status_menu", ["SetHostExecutionEnabled": enabled])
            let (popWin, popHost) = makeHostedWindow(
                StatusMenuPopoverView(store: store, updater: updater, onOpenMainWindow: {}),
                width: 348
            )
            defer { popWin.orderOut(nil) }
            XCTAssertGreaterThan(popHost.bounds.height, 240)
            XCTAssertLessThanOrEqual(popHost.fittingSize.width, 348.5)
        }
    }

    @MainActor
    func testExportVisualDesignSystemSnapshots() throws {
        guard let outputPath = ProcessInfo.processInfo.environment["MI_LAYOUT_OUTPUT"], !outputPath.isEmpty else {
            return
        }
        let outputDir = URL(fileURLWithPath: outputPath, isDirectory: true)
        try FileManager.default.createDirectory(at: outputDir, withIntermediateDirectories: true)

        let dir = try makeIsolatedTempDir("visual-snapshots")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)

        let lightingPage = VStack(alignment: .leading, spacing: 20) {
            VStack(alignment: .leading, spacing: 4) {
                Text("灯效设置")
                    .font(UITheme.title)
                    .foregroundStyle(UITheme.textPrimary)
                Text("配置会话状态背光反馈、自动熄灯与当前按键层硬件灯效。")
                    .font(UITheme.caption)
                    .foregroundStyle(UITheme.textSecondary)
            }
            SimpleLightingControlCard(store: store)
            VStack(alignment: .leading, spacing: 10) {
                SettingsSectionHeader("按键层灯光")
                SettingsCard {
                    SettingsRow("双区 RGB 灯效", subtitle: "配置当前按键层的静态背光、底灯颜色与亮度。") {
                        Button("编辑层灯光") {}
                            .surfaceButton(.secondary)
                    }
                }
            }
        }
        .padding(28)
        .frame(width: 720)
        .background(UITheme.pageBackground)
        try saveSnapshot(lightingPage, width: 720, to: outputDir.appendingPathComponent("lighting-settings-card.png"))

        let twoLineMenu = VStack {
            DropdownMenuCardView(
                options: [
                    .init(value: "#3B82F6", title: "海洋蓝", subtitle: "默认完成与空闲蓝光"),
                    .init(value: "#14C76B", title: "翡翠绿", subtitle: "柔和醒目的运行态绿光"),
                    .init(value: "#FFAA00", title: "琥珀金", subtitle: "温暖待确认提示暖光"),
                    .init(value: "#00B8A9", title: "青碧", subtitle: "冷静低干扰青绿光"),
                    .init(value: "#FFFFFF", title: "纯白", subtitle: "纯净中性单色背光"),
                ],
                selectedValue: "#3B82F6",
                hostedInPanel: true
            ) { _ in }
        }
        .padding(8)
        .background(UITheme.pageBackground)
        try saveSnapshot(twoLineMenu, width: 340, to: outputDir.appendingPathComponent("dropdown-open-twoline.png"))

        let singleLineMenu = VStack {
            DropdownMenuCardView(
                options: [
                    .init(value: "1m", title: "1 分钟"),
                    .init(value: "5m", title: "5 分钟"),
                    .init(value: "15m", title: "15 分钟"),
                    .init(value: "30m", title: "30 分钟"),
                    .init(value: "never", title: "从不"),
                ],
                selectedValue: "5m",
                minWidth: 196,
                hostedInPanel: true
            ) { _ in }
        }
        .padding(8)
        .background(UITheme.pageBackground)
        try saveSnapshot(singleLineMenu, width: 260, to: outputDir.appendingPathComponent("dropdown-open-singleline.png"))

        let editorModel = LightingEditorModel(
            profileId: "antigravity",
            layerId: "layer-0",
            layerName: "默认层",
            applyToAllLayers: false,
            canAddLighting: true,
            hasLighting: true,
            backlight: LightingZoneModel(
                zone: "backlight",
                zoneTitle: "键帽背光 (Backlight)",
                effect: "solid",
                brightnessPercent: 68,
                speedPercent: 45,
                magicPercent: 25,
                colorHex: "#3B82F6",
                canEditColor: true,
                canEditBrightness: true,
                canEditSpeed: true,
                canEditMagic: false
            ),
            underglow: LightingZoneModel(
                zone: "underglow",
                zoneTitle: "底盘环绕光 (Underglow)",
                effect: "breath",
                brightnessPercent: 52,
                speedPercent: 35,
                magicPercent: 40,
                colorHex: "#FFFFFF",
                canEditColor: true,
                canEditBrightness: true,
                canEditSpeed: true,
                canEditMagic: true
            ),
            previewActive: false,
            previewRemainingSecs: 0,
            validationError: nil
        )
        try saveSnapshot(
            LightingEditorSheet(store: store, model: editorModel),
            width: 640,
            to: outputDir.appendingPathComponent("lighting-editor-slider.png")
        )

        let makePopoverCard = {
            VStack {
                StatusMenuPopoverView(store: store, onOpenMainWindow: {})
                    .background(
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .fill(UITheme.surface)
                            .shadow(color: Color.black.opacity(0.10), radius: 14, x: 0, y: 6)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .stroke(UITheme.hairlineBorder, lineWidth: 1)
                    )
            }
            .padding(20)
            .background(UITheme.pageBackground)
        }
        try saveSnapshot(makePopoverCard(), width: 388, to: outputDir.appendingPathComponent("status-menu-popover.png"))

        store.dispatch("canvas", ["SetBottomRowLayout": "split"])
        try saveSnapshot(makePopoverCard(), width: 388, to: outputDir.appendingPathComponent("status-menu-popover-cheatsheet.png"))

        store.dispatch("canvas", ["SetBottomRowLayout": "merged"])
        try saveSnapshot(makePopoverCard(), width: 388, to: outputDir.appendingPathComponent("status-menu-popover-cheatsheet-merged.png"))

        store.dispatch("canvas", ["SetBottomRowLayout": "split"])
        store.dispatch("overlay", "ToggleCheatSheet")
        let liveSheet = try XCTUnwrap(store.overlay.cheatSheet)
        let cheatSheetContainer = ZStack {
            UITheme.pageBackground
            CheatSheetOverlayView(store: store, sheet: liveSheet)
        }
        .frame(width: 860, height: 640)
        try saveSnapshot(
            cheatSheetContainer,
            width: 860,
            fixedHeight: 640,
            to: outputDir.appendingPathComponent("cheat-sheet-4x4-spatial.png")
        )

        let snapIdentity = AppReleaseIdentity(
            marketingVersion: "0.5.0",
            buildVersion: "5",
            bundleIdentifier: "craft.semantic.micro-input.dev",
            feedURLString: "https://github.com/semantic-craft/micro-input/releases/latest/download/appcast.xml",
            publicEDKey: "lwr8Uv2vLk5q4IOem6pjd3V5/EF9aHb2kx/4pzIfKJc="
        )
        let snapDriver = SnapshotReadyUpdateDriver()
        let snapUpdater = SoftwareUpdateController(
            identity: snapIdentity,
            bundlePath: "/Applications/Micro Input.app",
            environment: [:],
            arguments: [],
            driverFactory: { snapDriver }
        )
        snapUpdater.startIfPermitted()
        let generalWorkbench = ClassicWorkbenchView(
            store: store,
            navigation: WorkbenchNavigationModel(destination: .general),
            updater: snapUpdater
        )
        try saveSnapshot(
            generalWorkbench,
            width: 1180,
            fixedHeight: 740,
            to: outputDir.appendingPathComponent("general-settings-version-autoupdate.png")
        )
    }

    @MainActor
    func testEnglishWorkbenchAndStatusMenuCheatSheetGeometryFitWithoutTruncation() throws {
        let dir = try makeIsolatedTempDir("english-geometry")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        store.setUiLanguage(.en)
        XCTAssertEqual(store.locale, .en)

        let headerHost = NSHostingView(rootView: WorkbenchHeaderBarView(store: store))
        headerHost.layoutSubtreeIfNeeded()
        XCTAssertLessThanOrEqual(
            headerHost.fittingSize.width,
            820,
            "English WorkbenchHeaderBarView minimum intrinsic width must fit inside 820pt minimum window width"
        )

        let loginController = LaunchAtLoginController(
            bundleIdentifier: LaunchAtLoginPolicy.productionBundleIdentifier,
            bundlePath: "/Applications/Micro Input.app",
            environment: [:],
            arguments: [],
            driver: IsolatedLaunchAtLoginDriver()
        )
        let updater = SoftwareUpdateController(
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_DISABLE_UPDATER": "1"]
        )

        for destination in WorkbenchDestination.allCases {
            for (width, height) in [(CGFloat(820), CGFloat(640)), (CGFloat(1180), CGFloat(740))] {
                let (win, host) = makeHostedWindow(
                    ClassicWorkbenchView(
                        store: store,
                        navigation: WorkbenchNavigationModel(destination: destination),
                        updater: updater,
                        launchAtLogin: loginController
                    )
                    .frame(width: width, height: height),
                    width: width,
                    fixedHeight: height
                )
                defer { win.orderOut(nil) }
                XCTAssertLessThanOrEqual(
                    host.fittingSize.width,
                    width + 0.5,
                    "English workbench destination \(destination) overflowed width \(width)"
                )
            }
        }

        store.dispatch("canvas", ["SetBottomRowLayout": "split"])
        let splitPreview = try XCTUnwrap(store.statusMenu.cheatSheetPreview)
        XCTAssertEqual(splitPreview.keyCells.count, 20)

        let (splitWin, splitHost) = makeHostedWindow(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}),
            width: 348
        )
        defer { splitWin.orderOut(nil) }
        XCTAssertEqual(splitHost.fittingSize.width, 348, accuracy: 1.0)
        XCTAssertLessThan(splitHost.fittingSize.height, 760)
        XCTAssertFalse(hasScrollView(in: splitHost))

        for cell in splitPreview.keyCells {
            XCTAssertFalse(cell.shortLabel.isEmpty)
            XCTAssertFalse(cell.shortLabel.contains("…"), "English split shortLabel must not contain ellipsis: \(cell.shortLabel)")
            if ["AG13", "AG14", "ENC_CLK"].contains(cell.bindingId) {
                let w = (cell.shortLabel as NSString).size(
                    withAttributes: [.font: NSFont.systemFont(ofSize: 9 * 0.75, weight: .medium)]
                ).width
                XCTAssertLessThanOrEqual(w, 52, "English rotary shortLabel '\(cell.shortLabel)' must fit 1U rotary row")
            } else if ["AG15", "AG16", "AG17", "AG18"].contains(cell.bindingId) {
                let h = (cell.shortLabel as NSString).boundingRect(
                    with: NSSize(width: CGFloat(22), height: .greatestFiniteMagnitude),
                    options: [.usesLineFragmentOrigin, .usesFontLeading],
                    attributes: [.font: NSFont.systemFont(ofSize: 8 * 0.75, weight: .medium)]
                ).height
                XCTAssertLessThanOrEqual(h, 24, "English joystick shortLabel '\(cell.shortLabel)' must fit 2x2 quadrant height")
            } else {
                let h = (cell.shortLabel as NSString).boundingRect(
                    with: NSSize(width: CGFloat(60), height: .greatestFiniteMagnitude),
                    options: [.usesLineFragmentOrigin, .usesFontLeading],
                    attributes: [.font: NSFont.systemFont(ofSize: 10.5 * 0.82, weight: .medium)]
                ).height
                XCTAssertLessThanOrEqual(h, 34, "English 1U key shortLabel '\(cell.shortLabel)' must fit 2-line budget")
            }
        }

        store.dispatch("canvas", ["SetBottomRowLayout": "merged"])
        let mergedPreview = try XCTUnwrap(store.statusMenu.cheatSheetPreview)
        XCTAssertEqual(mergedPreview.keyCells.count, 19)
        let mergedAg10 = try XCTUnwrap(mergedPreview.keyCells.first(where: { $0.bindingId == "AG10" }))
        XCTAssertEqual(mergedAg10.shortLabel, "Hold Talk")
        for cell in mergedPreview.keyCells {
            XCTAssertFalse(cell.shortLabel.contains("…"), "English merged shortLabel must not contain ellipsis: \(cell.shortLabel)")
        }
    }

    @MainActor
    func testStatusItemIconCachingAndLocaleMetadata() {
        XCTAssertEqual(StatusItemIcon.presentation(hostExecutionEnabled: true, hasCaution: false), .active)
        XCTAssertEqual(StatusItemIcon.presentation(hostExecutionEnabled: false, hasCaution: false), .paused)
        XCTAssertEqual(StatusItemIcon.presentation(hostExecutionEnabled: true, hasCaution: true), .caution)
        XCTAssertEqual(StatusItemIcon.presentation(hostExecutionEnabled: false, hasCaution: true), .caution)

        XCTAssertEqual(
            StatusItemIcon.toolTip(locale: .zhHans, hostExecutionEnabled: true, hostCautionNotice: nil),
            "Micro Input 按键与会话控制"
        )
        XCTAssertEqual(
            StatusItemIcon.toolTip(locale: .en, hostExecutionEnabled: true, hostCautionNotice: nil),
            "Micro Input Keypad & Session Control"
        )
        XCTAssertEqual(
            StatusItemIcon.toolTip(locale: .zhHans, hostExecutionEnabled: false, hostCautionNotice: nil),
            "已暂停软件按键映射，点击菜单栏重新启用"
        )
        XCTAssertEqual(
            StatusItemIcon.toolTip(locale: .en, hostExecutionEnabled: false, hostCautionNotice: nil),
            "Key mapping paused. Click the menu bar icon to re-enable."
        )
        XCTAssertEqual(
            StatusItemIcon.toolTip(locale: .zhHans, hostExecutionEnabled: false, hostCautionNotice: "需要重试清理"),
            "需要重试清理"
        )
        XCTAssertEqual(
            StatusItemIcon.toolTip(locale: .en, hostExecutionEnabled: true, hostCautionNotice: "Caution notice"),
            "Caution notice"
        )

        let zhActive = StatusItemIcon.make(locale: .zhHans, presentation: .active)
        let zhDefault = StatusItemIcon.make()
        let zhPaused = StatusItemIcon.make(locale: .zhHans, presentation: .paused)
        let zhCaution = StatusItemIcon.make(locale: .zhHans, presentation: .caution)
        let enActive = StatusItemIcon.make(locale: .en, presentation: .active)
        let enPaused = StatusItemIcon.make(locale: .en, presentation: .paused)
        let enCaution = StatusItemIcon.make(locale: .en, presentation: .caution)

        XCTAssertTrue(zhActive === StatusItemIcon.make(locale: .zhHans, presentation: .active))
        XCTAssertTrue(zhActive === zhDefault)
        XCTAssertTrue(zhPaused === StatusItemIcon.make(locale: .zhHans, presentation: .paused))
        XCTAssertTrue(zhCaution === StatusItemIcon.make(locale: .zhHans, presentation: .caution))
        XCTAssertTrue(enActive === StatusItemIcon.make(locale: .en))
        XCTAssertTrue(enPaused === StatusItemIcon.make(locale: .en, presentation: .paused))
        XCTAssertTrue(enCaution === StatusItemIcon.make(locale: .en, presentation: .caution))

        let allSix = [zhActive, zhPaused, zhCaution, enActive, enPaused, enCaution]
        for i in 0..<allSix.count {
            for j in (i + 1)..<allSix.count {
                XCTAssertTrue(allSix[i] !== allSix[j])
            }
        }

        for icon in allSix {
            XCTAssertTrue(icon.isTemplate)
            XCTAssertEqual(icon.size, NSSize(width: 20, height: 18))
        }
        XCTAssertEqual(zhActive.accessibilityDescription, "Micro Input 键盘")
        XCTAssertEqual(enActive.accessibilityDescription, "Micro Input Keypad")
        XCTAssertEqual(zhPaused.accessibilityDescription, "Micro Input 键盘（已暂停按键映射）")
        XCTAssertEqual(enPaused.accessibilityDescription, "Micro Input Keypad (Key Mapping Paused)")
        XCTAssertEqual(zhCaution.accessibilityDescription, "Micro Input 键盘（需关注）")
        XCTAssertEqual(enCaution.accessibilityDescription, "Micro Input Keypad (Attention Needed)")

        XCTAssertNotEqual(zhActive.tiffRepresentation, zhPaused.tiffRepresentation)
        XCTAssertNotEqual(zhActive.tiffRepresentation, zhCaution.tiffRepresentation)
        XCTAssertNotEqual(zhPaused.tiffRepresentation, zhCaution.tiffRepresentation)
        XCTAssertNotEqual(enActive.tiffRepresentation, enPaused.tiffRepresentation)
        XCTAssertNotEqual(enActive.tiffRepresentation, enCaution.tiffRepresentation)
        XCTAssertNotEqual(enPaused.tiffRepresentation, enCaution.tiffRepresentation)
    }

    @MainActor
    private static var didFinishAppKitLaunch = false

    @MainActor
    func testGlobalKeyMappingKillSwitchesIgnoreSpacebarWhenWindowBecomesKey() throws {
        let app = NSApplication.shared
        let previousFrontmostApp = NSWorkspace.shared.frontmostApplication
        if !Self.didFinishAppKitLaunch {
            app.setActivationPolicy(.accessory)
            app.finishLaunching()
            Self.didFinishAppKitLaunch = true
        }
        defer {
            if let previousFrontmostApp, previousFrontmostApp.processIdentifier != ProcessInfo.processInfo.processIdentifier {
                previousFrontmostApp.activate()
            }
        }

        func pumpEvents(_ seconds: TimeInterval) {
            let deadline = Date().addingTimeInterval(seconds)
            while Date() < deadline {
                if let event = app.nextEvent(matching: .any, until: deadline, inMode: .default, dequeue: true) {
                    app.sendEvent(event)
                    app.updateWindows()
                }
            }
        }

        func sendSpacebar(to window: NSWindow) throws {
            let keyDown = try XCTUnwrap(
                NSEvent.keyEvent(
                    with: .keyDown,
                    location: .zero,
                    modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: window.windowNumber,
                    context: nil,
                    characters: " ",
                    charactersIgnoringModifiers: " ",
                    isARepeat: false,
                    keyCode: 49
                )
            )
            let keyUp = try XCTUnwrap(
                NSEvent.keyEvent(
                    with: .keyUp,
                    location: .zero,
                    modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: window.windowNumber,
                    context: nil,
                    characters: " ",
                    charactersIgnoringModifiers: " ",
                    isARepeat: false,
                    keyCode: 49
                )
            )
            window.sendEvent(keyDown)
            window.sendEvent(keyUp)
            pumpEvents(0.05)
        }

        func makeKeyWindow<V: View>(_ rootView: V, width: CGFloat, height: CGFloat) -> NSWindow {
            let window = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: width, height: height),
                styleMask: [.titled, .closable],
                backing: .buffered,
                defer: false
            )
            window.alphaValue = 0
            let host = NSHostingView(rootView: rootView)
            host.frame = NSRect(x: 0, y: 0, width: width, height: height)
            window.contentView = host
            host.layoutSubtreeIfNeeded()
            window.recalculateKeyViewLoop()
            let activationDeadline = Date().addingTimeInterval(0.6)
            repeat {
                app.activate(ignoringOtherApps: true)
                window.makeKeyAndOrderFront(nil)
                pumpEvents(0.04)
            } while !window.isKeyWindow && Date() < activationDeadline
            host.layoutSubtreeIfNeeded()
            window.recalculateKeyViewLoop()
            pumpEvents(0.04)
            return window
        }

        var focusableSwitchValue = true
        let focusableSwitchWindow = makeKeyWindow(
            Toggle("按键映射", isOn: Binding(get: { focusableSwitchValue }, set: { focusableSwitchValue = $0 }))
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: true)),
            width: 240,
            height: 80
        )
        defer { focusableSwitchWindow.orderOut(nil) }
        if focusableSwitchWindow.isKeyWindow && app.isFullKeyboardAccessEnabled {
            if focusableSwitchWindow.firstResponder === focusableSwitchWindow {
                focusableSwitchWindow.selectNextKeyView(nil)
                pumpEvents(0.04)
            }
            try sendSpacebar(to: focusableSwitchWindow)
            XCTAssertFalse(
                focusableSwitchValue,
                "allowsKeyboardFocus: true control probe must toggle on Spacebar to prove real AppKit key dispatch"
            )
        }

        var nonFocusableSwitchValue = true
        let nonFocusableSwitchWindow = makeKeyWindow(
            Toggle("按键映射", isOn: Binding(get: { nonFocusableSwitchValue }, set: { nonFocusableSwitchValue = $0 }))
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: false)),
            width: 240,
            height: 80
        )
        defer { nonFocusableSwitchWindow.orderOut(nil) }
        if app.isActive {
            XCTAssertTrue(nonFocusableSwitchWindow.isKeyWindow)
        }
        XCTAssertTrue(nonFocusableSwitchWindow.firstResponder === nonFocusableSwitchWindow)
        nonFocusableSwitchWindow.selectNextKeyView(nil)
        pumpEvents(0.04)
        try sendSpacebar(to: nonFocusableSwitchWindow)
        XCTAssertTrue(nonFocusableSwitchValue)

        let dir = try makeIsolatedTempDir("spacebar-kill-switch")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        store.dispatch("header", ["SetExecutionEnabled": true])
        var connectedModel = WorkbenchSlicesPayload(store: store)
        connectedModel.header.showConnectButton = false
        connectedModel.header.deviceConnected = true
        connectedModel.canvas.deviceConnected = true
        store.commitDomainSlices(from: connectedModel)
        XCTAssertFalse(store.header.showConnectButton)
        XCTAssertTrue(store.header.hostExecutionEnabled)
        XCTAssertTrue(store.statusMenu.hostExecutionEnabled)

        let workbenchWindow = makeKeyWindow(
            ClassicWorkbenchView(store: store).frame(width: 1180, height: 740),
            width: 1180,
            height: 740
        )
        defer { workbenchWindow.orderOut(nil) }
        if app.isActive {
            XCTAssertTrue(workbenchWindow.isKeyWindow)
        }
        try sendSpacebar(to: workbenchWindow)
        XCTAssertTrue(store.header.hostExecutionEnabled)
        XCTAssertTrue(store.statusMenu.hostExecutionEnabled)
        workbenchWindow.selectNextKeyView(nil)
        pumpEvents(0.04)
        try sendSpacebar(to: workbenchWindow)
        XCTAssertTrue(store.header.hostExecutionEnabled)
        XCTAssertTrue(store.statusMenu.hostExecutionEnabled)

        let popoverWindow = makeKeyWindow(
            StatusMenuPopoverView(store: store, onOpenMainWindow: {}).frame(width: 348, height: 520),
            width: 348,
            height: 520
        )
        defer { popoverWindow.orderOut(nil) }
        if app.isActive {
            XCTAssertTrue(popoverWindow.isKeyWindow)
        }
        try sendSpacebar(to: popoverWindow)
        XCTAssertTrue(store.header.hostExecutionEnabled)
        XCTAssertTrue(store.statusMenu.hostExecutionEnabled)
        popoverWindow.selectNextKeyView(nil)
        pumpEvents(0.04)
        try sendSpacebar(to: popoverWindow)
        XCTAssertTrue(store.header.hostExecutionEnabled)
        XCTAssertTrue(store.statusMenu.hostExecutionEnabled)
    }

    func testHexColorCacheParsingFallbackAndBoundedEviction() throws {
        func srgb(_ color: Color, file: StaticString = #filePath, line: UInt = #line) throws -> (CGFloat, CGFloat, CGFloat) {
            let converted = try XCTUnwrap(NSColor(color).usingColorSpace(.sRGB), file: file, line: line)
            return (converted.redComponent, converted.greenComponent, converted.blueComponent)
        }

        let c1 = try srgb(Color(hex: "#36526D"))
        XCTAssertEqual(c1.0, 54.0 / 255.0, accuracy: 1e-3)
        XCTAssertEqual(c1.1, 82.0 / 255.0, accuracy: 1e-3)
        XCTAssertEqual(c1.2, 109.0 / 255.0, accuracy: 1e-3)

        let c2 = try srgb(Color(hex: "3b82f6"))
        XCTAssertEqual(c2.0, 59.0 / 255.0, accuracy: 1e-3)
        XCTAssertEqual(c2.1, 130.0 / 255.0, accuracy: 1e-3)
        XCTAssertEqual(c2.2, 246.0 / 255.0, accuracy: 1e-3)

        let c3 = try srgb(Color(hex: "  #00FF66 \n"))
        XCTAssertEqual(c3.0, 0.0, accuracy: 1e-3)
        XCTAssertEqual(c3.1, 1.0, accuracy: 1e-3)
        XCTAssertEqual(c3.2, 102.0 / 255.0, accuracy: 1e-3)

        XCTAssertEqual(Color(hex: "#36526D"), Color(hex: "#36526D"))

        for invalid in ["#FFF", "#GGGGGG", "", "#12345678", "#12 345"] {
            let fb = try srgb(Color(hex: invalid))
            XCTAssertEqual(fb.0, 0.23, accuracy: 1e-3, "Fallback red mismatch for \(invalid)")
            XCTAssertEqual(fb.1, 0.51, accuracy: 1e-3, "Fallback green mismatch for \(invalid)")
            XCTAssertEqual(fb.2, 0.96, accuracy: 1e-3, "Fallback blue mismatch for \(invalid)")
        }

        for i in 0..<180 {
            let r = (i * 3) & 0xFF
            let g = (i * 7) & 0xFF
            let b = (i * 11) & 0xFF
            let hex = String(format: "#%02X%02X%02X", r, g, b)
            let rgb = try srgb(Color(hex: hex))
            XCTAssertEqual(rgb.0, CGFloat(r) / 255.0, accuracy: 1e-3)
            XCTAssertEqual(rgb.1, CGFloat(g) / 255.0, accuracy: 1e-3)
            XCTAssertEqual(rgb.2, CGFloat(b) / 255.0, accuracy: 1e-3)
        }

        let afterEviction = try srgb(Color(hex: "#36526D"))
        XCTAssertEqual(afterEviction.0, 54.0 / 255.0, accuracy: 1e-3)
        XCTAssertEqual(afterEviction.1, 82.0 / 255.0, accuracy: 1e-3)
        XCTAssertEqual(afterEviction.2, 109.0 / 255.0, accuracy: 1e-3)
    }

    @MainActor
    func testLightingEditorSheetPreviewButtonLayoutAndMonochromeContract() throws {
        let dir = try makeIsolatedTempDir("lighting-sheet-preview-ui")
        defer { try? FileManager.default.removeItem(at: dir) }

        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        let zoneBacklight = LightingZoneModel(
            zone: "backlight",
            zoneTitle: "按键背光 (Backlight)",
            effect: "solid",
            brightnessPercent: 70,
            speedPercent: 50,
            magicPercent: 30,
            colorHex: "#3B82F6",
            canEditColor: true,
            canEditBrightness: true,
            canEditSpeed: true,
            canEditMagic: false
        )
        let zoneUnderglow = LightingZoneModel(
            zone: "underglow",
            zoneTitle: "底灯环绕 (Underglow)",
            effect: "breath",
            brightnessPercent: 55,
            speedPercent: 40,
            magicPercent: 45,
            colorHex: "#FFFFFF",
            canEditColor: true,
            canEditBrightness: true,
            canEditSpeed: true,
            canEditMagic: true
        )

        let states: [LightingEditorModel] = [
            LightingEditorModel(
                profileId: "p1",
                layerId: "l1",
                layerName: "默认层",
                applyToAllLayers: false,
                canAddLighting: true,
                hasLighting: true,
                backlight: zoneBacklight,
                underglow: zoneUnderglow,
                previewActive: false,
                previewRemainingSecs: 0,
                validationError: nil
            ),
            LightingEditorModel(
                profileId: "p1",
                layerId: "l1",
                layerName: "默认层",
                applyToAllLayers: false,
                canAddLighting: true,
                hasLighting: true,
                backlight: zoneBacklight,
                underglow: zoneUnderglow,
                previewActive: true,
                previewRemainingSecs: 24,
                validationError: nil
            ),
            LightingEditorModel(
                profileId: "p1",
                layerId: "l1",
                layerName: "默认层",
                applyToAllLayers: false,
                canAddLighting: true,
                hasLighting: false,
                backlight: nil,
                underglow: nil,
                previewActive: false,
                previewRemainingSecs: 0,
                validationError: nil
            ),
        ]

        for locale in [UiLanguagePreference.zhHans, UiLanguagePreference.en] {
            store.setUiLanguage(locale)
            for state in states {
                let (win, host) = makeHostedWindow(
                    LightingEditorSheet(store: store, model: state),
                    width: 640
                )
                defer { win.orderOut(nil) }
                XCTAssertEqual(host.bounds.width, 640, accuracy: 0.5)
                XCTAssertLessThanOrEqual(host.fittingSize.width, 640.5)
                XCTAssertGreaterThan(host.fittingSize.height, 140)
            }
        }
    }

    @MainActor
    func testKeypadSlotCopyUnificationContract() throws {
        XCTAssertEqual(L10n.layerNumber(1, .zhHans), "档位 1")
        XCTAssertEqual(L10n.layerNumber(1, .en), "Slot 1")
        XCTAssertEqual(L10n.layerNumber(6, .zhHans), "档位 6")
        XCTAssertEqual(L10n.layerNumber(6, .en), "Slot 6")

        let expectedCopy: [(String, String)] = [
            ("小键盘档位", "Keypad Slots"),
            ("切到此档位时由 Micro Input 接管", "Managed by Micro Input on this slot"),
            ("USB 默认方案", "USB Default Profile"),
            ("写入小键盘", "Write to Keypad"),
            ("需保持 Karabiner 运行，托管档位才会生效。", "Keep Karabiner running so managed slots stay active."),
            ("方案与档位选项", "Profile & Slot Options"),
            ("在上方列表中一并显示原厂备份与自建方案", "Show factory backups and custom profiles in the list above"),
            ("同步切换小键盘档位", "Sync Keypad Slot on Switch"),
            ("在电脑切换或激活方案时，同步切换已连接小键盘的档位", "Switch the connected keypad's slot when changing or activating profiles"),
            ("当前档位状态", "Active Slot Status"),
            (
                "档位 1 未接管时保留原厂按键，接管后按当前方案执行；档位 2 / 3 / 4 默认为 Antigravity / DeepSeek Harness / Cursor，档位 5 / 6 留空",
                "Slot 1 keeps factory keys until Micro Input takes over; Slots 2/3/4 default to Antigravity / DeepSeek Harness / Cursor; Slots 5–6 stay unassigned"
            ),
            ("此档位尚未分配应用", "No Profile Assigned to This Slot"),
            ("本机方案，未对应键盘档位", "Local profile; no keypad slot selected"),
            ("小键盘当前档位已同步此硬件模式", "Synced to active keypad slot"),
            ("待写入小键盘当前档位固件", "Pending write to active keypad slot"),
            ("固定响应当前方案，屏蔽外部切档与干扰", "Stay on the current profile and ignore external slot switches"),
        ]
        for (zh, expectedEn) in expectedCopy {
            XCTAssertEqual(L10n.tr(zh, .en), expectedEn)
        }

        XCTAssertEqual(L10n.tr("按键层", .en), "Layers")
        XCTAssertEqual(L10n.tr("新建层", .en), "New Layer")
        XCTAssertEqual(L10n.tr("按键层灯光", .en), "Layer Lighting")
        XCTAssertEqual(L10n.tr("自定义层", .en), "Custom Layer")

        let dir = try makeIsolatedTempDir("keypad-slot-copy")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        let minContentWidth: CGFloat = 535
        for language in [UiLanguagePreference.zhHans, UiLanguagePreference.en] {
            store.setUiLanguage(language)
            let (panelWin, panelHost) = makeHostedWindow(
                BoardLayersPanel(store: store, board: store.sidebar.boardLayers)
                    .frame(width: minContentWidth),
                width: minContentWidth
            )
            defer { panelWin.orderOut(nil) }
            XCTAssertEqual(panelHost.bounds.width, minContentWidth, accuracy: 0.5)
            XCTAssertLessThanOrEqual(panelHost.fittingSize.width, minContentWidth + 0.5)
            XCTAssertGreaterThan(panelHost.fittingSize.height, 120)

            let (overviewWin, overviewHost) = makeHostedWindow(
                BoardLayerOverview(store: store, board: store.sidebar.boardLayers)
                    .frame(width: minContentWidth),
                width: minContentWidth
            )
            defer { overviewWin.orderOut(nil) }
            XCTAssertEqual(overviewHost.bounds.width, minContentWidth, accuracy: 0.5)
            XCTAssertLessThanOrEqual(overviewHost.fittingSize.width, minContentWidth + 0.5)
            XCTAssertGreaterThan(overviewHost.fittingSize.height, 80)
        }
    }

    @MainActor
    func testUnifiedAndLegacyWorkbenchViewsFitWithoutOverflowInBothLocales() throws {
        let dir = try makeIsolatedTempDir("unified-ui-layout")
        defer { try? FileManager.default.removeItem(at: dir) }
        let store = CoreStore(isolatedDirectory: dir.path)
        defer { store.stopEventLoops() }

        let updater = SoftwareUpdateController(
            bundlePath: "/Applications/Micro Input.app",
            environment: ["MI_DISABLE_UPDATER": "1"]
        )
        let agId = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.rawName == "Antigravity" })?.profileId)
        let codexId = try XCTUnwrap(store.sidebar.sidebarRows.first(where: { $0.displayName == "Codex" })?.profileId)

        let outputDir: URL? = ProcessInfo.processInfo.environment["MI_LAYOUT_OUTPUT"]
            .flatMap { $0.isEmpty ? nil : URL(fileURLWithPath: $0, isDirectory: true) }
        if let outputDir {
            try FileManager.default.createDirectory(at: outputDir, withIntermediateDirectories: true)
        }

        for unifiedMode in [true, false] {
            var projection = WorkbenchSlicesPayload(store: store)
            projection.sidebar.unifiedProfileMode = unifiedMode
            projection.statusMenu.unifiedProfileMode = unifiedMode
            projection.sidebar.quickSwitchProfileIds = [agId, codexId]
            projection.sidebar.activeProfileDisplayName = "Antigravity"
            projection.sidebar.sideButtonBehavior = "cycle_quick_profiles"
            projection.sidebar.scrollChannelAvailable = false
            projection.header.deviceConnected = true
            projection.canvas.deviceConnected = true
            projection.header.hostExecutionEnabled = true
            projection.canvas.hostExecutionEnabled = true
            projection.statusMenu.hostExecutionEnabled = true
            projection.v070Hardware.supported = true
            projection.v070Hardware.synced = true
            store.commitDomainSlices(from: projection)

            for locale in [UiLanguagePreference.zhHans, UiLanguagePreference.en] {
                store.setUiLanguage(locale)
                var updated = WorkbenchSlicesPayload(store: store)
                updated.sidebar.unifiedProfileMode = unifiedMode
                updated.statusMenu.unifiedProfileMode = unifiedMode
                updated.sidebar.quickSwitchProfileIds = [agId, codexId]
                updated.sidebar.activeProfileDisplayName = "Antigravity"
                updated.sidebar.scrollChannelAvailable = false
                updated.header.deviceConnected = true
                updated.canvas.deviceConnected = true
                updated.header.hostExecutionEnabled = true
                updated.canvas.hostExecutionEnabled = true
                updated.statusMenu.hostExecutionEnabled = true
                updated.v070Hardware.supported = true
                updated.v070Hardware.synced = true
                store.commitDomainSlices(from: updated)

                for destination in [WorkbenchDestination.keyboard, .profiles, .device] {
                    let nav = WorkbenchNavigationModel(destination: destination)
                    if destination == .device && unifiedMode {
                        nav.expandAdvancedHardwareLayersOnDevice = true
                    }
                    for (width, height) in [(CGFloat(820), CGFloat(640)), (CGFloat(1180), CGFloat(740))] {
                        let (win, host) = makeHostedWindow(
                            ClassicWorkbenchView(store: store, navigation: nav, updater: updater)
                                .frame(width: width, height: height),
                            width: width,
                            fixedHeight: height
                        )
                        defer { win.orderOut(nil) }
                        XCTAssertLessThanOrEqual(
                            host.fittingSize.width,
                            width + 0.5,
                            "unified=\(unifiedMode) locale=\(locale) dest=\(destination) overflowed width \(width)"
                        )
                    }
                }

                let (popWin, popHost) = makeHostedWindow(
                    StatusMenuPopoverView(store: store, updater: updater, onOpenMainWindow: {}),
                    width: 348
                )
                defer { popWin.orderOut(nil) }
                XCTAssertEqual(popHost.fittingSize.width, 348, accuracy: 1.0)
                XCTAssertLessThan(popHost.fittingSize.height, 760)
                XCTAssertFalse(hasScrollView(in: popHost))

                if unifiedMode, locale == .zhHans, let outputDir {
                    try saveSnapshot(
                        ClassicWorkbenchView(
                            store: store,
                            navigation: WorkbenchNavigationModel(destination: .keyboard),
                            updater: updater
                        ),
                        width: 1180,
                        fixedHeight: 740,
                        to: outputDir.appendingPathComponent("unified-keyboard.png")
                    )
                    try saveSnapshot(
                        ClassicWorkbenchView(
                            store: store,
                            navigation: WorkbenchNavigationModel(destination: .profiles),
                            updater: updater
                        ),
                        width: 1180,
                        fixedHeight: 740,
                        to: outputDir.appendingPathComponent("unified-profiles.png")
                    )
                    let deviceNav = WorkbenchNavigationModel(destination: .device)
                    try saveSnapshot(
                        ClassicWorkbenchView(
                            store: store,
                            navigation: deviceNav,
                            updater: updater
                        ),
                        width: 1180,
                        fixedHeight: 740,
                        to: outputDir.appendingPathComponent("unified-device-collapsed.png")
                    )
                    try saveSnapshot(
                        StatusMenuPopoverView(store: store, updater: updater, onOpenMainWindow: {}),
                        width: 348,
                        to: outputDir.appendingPathComponent("unified-popover.png")
                    )

                    store.dispatch("canvas", ["SelectSurface": "Joystick"])
                    store.dispatch("inspector", ["SetJoystickMode": "mouse"])
                    var mouseProj = WorkbenchSlicesPayload(store: store)
                    mouseProj.sidebar.unifiedProfileMode = true
                    mouseProj.v070Hardware.supported = true
                    mouseProj.v070Hardware.synced = true
                    store.commitDomainSlices(from: mouseProj)
                    try saveSnapshot(
                        CreatorMicroInlineInspectorView(
                            store: store,
                            agentKind: .antigravity,
                            onOpenFullActionLibrary: {},
                            onOpenMacroLibrary: {},
                            onOpenAdvancedHardwareSettings: {}
                        )
                        .frame(width: 680, height: 420)
                        .background(UITheme.surface),
                        width: 680,
                        fixedHeight: 420,
                        to: outputDir.appendingPathComponent("unified-inspector-joystick-mouse.png")
                    )

                    store.dispatch("inspector", ["SetJoystickMode": "scroll"])
                    var scrollProj = WorkbenchSlicesPayload(store: store)
                    scrollProj.sidebar.unifiedProfileMode = true
                    scrollProj.sidebar.scrollChannelAvailable = false
                    scrollProj.v070Hardware.supported = true
                    scrollProj.v070Hardware.synced = true
                    store.commitDomainSlices(from: scrollProj)
                    try saveSnapshot(
                        CreatorMicroInlineInspectorView(
                            store: store,
                            agentKind: .antigravity,
                            onOpenFullActionLibrary: {},
                            onOpenMacroLibrary: {},
                            onOpenAdvancedHardwareSettings: {}
                        )
                        .frame(width: 680, height: 440)
                        .background(UITheme.surface),
                        width: 680,
                        fixedHeight: 440,
                        to: outputDir.appendingPathComponent("unified-inspector-joystick-scroll.png")
                    )
                    store.dispatch("inspector", ["SetJoystickMode": "logical_sectors"])
                }
            }
        }
    }

    @MainActor
    private func saveSnapshot<V: View>(
        _ view: V,
        width: CGFloat,
        fixedHeight: CGFloat? = nil,
        to url: URL
    ) throws {
        let (window, host) = makeHostedWindow(view, width: width, fixedHeight: fixedHeight)
        defer { window.orderOut(nil) }
        let bitmap = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: bitmap)
        let data = try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
        try data.write(to: url)
    }
}

@MainActor
private final class SnapshotReadyUpdateDriver: SoftwareUpdateDriver {
    var canCheckForUpdates: Bool = true
    var automaticallyChecksForUpdates: Bool = true
    var lastUpdateCheckDate: Date? = Date(timeIntervalSince1970: 1_762_900_800)
    func startUpdater() {}
    func checkForUpdates() {}
}

private extension WorkbenchSlicesPayload {
    @MainActor
    init(store: CoreStore) {
        self.init()
        header = store.header
        sidebar = store.sidebar
        canvas = store.canvas
        sessionStrip = store.sessionStrip
        inspector = store.inspector
        statusMenu = store.statusMenu
        overlay = store.overlay
        footer = store.footer
        firmware = store.firmware
        v070Hardware = store.v070Hardware
        activeModal = store.activeModal
    }
}
