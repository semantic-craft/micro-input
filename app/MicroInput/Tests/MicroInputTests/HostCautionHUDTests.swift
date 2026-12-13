import AppKit
import Foundation
import SwiftUI
import XCTest
@testable import MicroInputUI

final class HostCautionHUDTests: XCTestCase {
    func testPolicyShowsOnNewNoticeDeduplicatesAndReShowsAfterClear() {
        var policy = HostCautionHUDPolicy()

        let first = policy.update(
            notice: "  未找到唯一可编辑输入框  ",
            profileName: " Antigravity ",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(
            first,
            .show(HostCautionHUDPayload(profileName: "Antigravity", message: "未找到唯一可编辑输入框"))
        )
        XCTAssertTrue(policy.isVisible)
        XCTAssertEqual(policy.lastObservedNotice, "未找到唯一可编辑输入框")

        let duplicateWhileVisible = policy.update(
            notice: "未找到唯一可编辑输入框",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(duplicateWhileVisible, .none)
        XCTAssertTrue(policy.isVisible)

        XCTAssertEqual(policy.dismiss(), .hide)
        XCTAssertFalse(policy.isVisible)
        XCTAssertEqual(policy.dismiss(), .none)

        let duplicateAfterAutoHide = policy.update(
            notice: "未找到唯一可编辑输入框",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(duplicateAfterAutoHide, .none)
        XCTAssertFalse(policy.isVisible)

        let changed = policy.update(
            notice: "当前已在听写中",
            profileName: "Codex",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(
            changed,
            .show(HostCautionHUDPayload(profileName: "Codex", message: "当前已在听写中"))
        )
        XCTAssertTrue(policy.isVisible)

        let cleared = policy.update(
            notice: nil,
            profileName: "Codex",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(cleared, .hide)
        XCTAssertFalse(policy.isVisible)
        XCTAssertNil(policy.lastObservedNotice)

        let clearedAgain = policy.update(
            notice: "   \n ",
            profileName: "Codex",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(clearedAgain, .none)

        let recurredAfterClear = policy.update(
            notice: "当前已在听写中",
            profileName: "Codex",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(
            recurredAfterClear,
            .show(HostCautionHUDPayload(profileName: "Codex", message: "当前已在听写中"))
        )
        XCTAssertTrue(policy.isVisible)
    }

    func testPolicySuppressesWhenMainWindowActiveOrPopoverShown() {
        var policy = HostCautionHUDPolicy()

        let suppressedByMain = policy.update(
            notice: "目标窗口未获得焦点",
            profileName: "Antigravity",
            isMainWindowActive: true,
            isPopoverShown: false
        )
        XCTAssertEqual(suppressedByMain, .none)
        XCTAssertFalse(policy.isVisible)
        XCTAssertEqual(policy.lastObservedNotice, "目标窗口未获得焦点")

        let afterMainDeactivatesSameNotice = policy.update(
            notice: "目标窗口未获得焦点",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(afterMainDeactivatesSameNotice, .none)
        XCTAssertFalse(policy.isVisible)

        let shownAfterDeactivationNewNotice = policy.update(
            notice: "无法确定目标分屏，请点击目标会话区域",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(
            shownAfterDeactivationNewNotice,
            .show(HostCautionHUDPayload(profileName: "Antigravity", message: "无法确定目标分屏，请点击目标会话区域"))
        )
        XCTAssertTrue(policy.isVisible)

        let hiddenWhenPopoverOpens = policy.update(
            notice: "无法确定目标分屏，请点击目标会话区域",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: true
        )
        XCTAssertEqual(hiddenWhenPopoverOpens, .hide)
        XCTAssertFalse(policy.isVisible)

        let suppressedWhilePopoverOpen = policy.update(
            notice: "当前处于未分配的硬件档位",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: true
        )
        XCTAssertEqual(suppressedWhilePopoverOpen, .none)
        XCTAssertFalse(policy.isVisible)

        let shownAgainOnNewNotice = policy.update(
            notice: "未找到可用的听写按钮，请先切到对话输入界面",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(
            shownAgainOnNewNotice,
            .show(HostCautionHUDPayload(profileName: "Antigravity", message: "未找到可用的听写按钮，请先切到对话输入界面"))
        )

        let hiddenWhenMainActivates = policy.update(
            notice: "未找到可用的听写按钮，请先切到对话输入界面",
            profileName: "Antigravity",
            isMainWindowActive: true,
            isPopoverShown: false
        )
        XCTAssertEqual(hiddenWhenMainActivates, .hide)
        XCTAssertFalse(policy.isVisible)
    }

    func testPolicyInitialSeedPreventsBootFlashUntilNoticeChanges() {
        var policy = HostCautionHUDPolicy(initialNotice: "宿主动作清理未确认，输入已暂停")
        XCTAssertFalse(policy.isVisible)
        XCTAssertEqual(
            policy.update(
                notice: "宿主动作清理未确认，输入已暂停",
                profileName: "Antigravity",
                isMainWindowActive: false,
                isPopoverShown: false
            ),
            .none
        )
        XCTAssertEqual(
            policy.update(
                notice: "目标窗口或会话已变化，请回到原窗口后重试",
                profileName: "Antigravity",
                isMainWindowActive: false,
                isPopoverShown: false
            ),
            .show(HostCautionHUDPayload(profileName: "Antigravity", message: "目标窗口或会话已变化，请回到原窗口后重试"))
        )
    }

    func testTopRightFrameMatchesPassivePanelInsetAndClamping() {
        let standardScreen = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let standardFrame = HostCautionHUDLayout.topRightFrame(
            size: NSSize(width: 280, height: 76),
            in: standardScreen
        )
        XCTAssertEqual(standardFrame, NSRect(x: 1140, y: 804, width: 280, height: 76))

        let secondaryScreen = NSRect(x: 1440, y: -120, width: 1920, height: 1055)
        let secondaryFrame = HostCautionHUDLayout.topRightFrame(
            size: NSSize(width: 320, height: 84),
            in: secondaryScreen
        )
        XCTAssertEqual(secondaryFrame, NSRect(x: 3020, y: 831, width: 320, height: 84))

        let tinyScreen = NSRect(x: 10, y: 20, width: 180, height: 100)
        let clamped = HostCautionHUDLayout.topRightFrame(
            size: NSSize(width: 320, height: 120),
            in: tinyScreen
        )
        XCTAssertEqual(clamped, NSRect(x: 30, y: 40, width: 140, height: 60))
    }

    @MainActor
    func testPanelPropertiesFrameAndOneShotAutoHideLifecycle() throws {
        XCTAssertEqual(HostCautionHUDController.defaultAutoHideDelay, 2.5, accuracy: 0.001)

        var scheduled: [(delay: TimeInterval, workItem: DispatchWorkItem)] = []
        let screen = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let controller = HostCautionHUDController(
            screenFrameProvider: { screen },
            presentPanelInWindowServer: false,
            autoHideScheduler: { delay, workItem in
                scheduled.append((delay, workItem))
            }
        )
        defer { controller.dismiss() }

        let transition = controller.handleNoticeUpdate(
            notice: "No unique editable input field found in the target window",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(
            transition,
            .show(HostCautionHUDPayload(profileName: "Antigravity", message: "No unique editable input field found in the target window"))
        )
        XCTAssertEqual(controller.presentCount, 1)
        XCTAssertEqual(controller.hideCount, 0)
        XCTAssertTrue(controller.policy.isVisible)
        XCTAssertTrue(controller.hasPendingAutoHide)
        XCTAssertEqual(scheduled.count, 1)
        XCTAssertEqual(scheduled[0].delay, HostCautionHUDController.defaultAutoHideDelay, accuracy: 0.001)
        XCTAssertFalse(scheduled[0].workItem.isCancelled)

        let panel = try XCTUnwrap(controller.panel)
        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertFalse(panel.canBecomeMain)
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertFalse(panel.styleMask.contains(.titled))
        XCTAssertEqual(panel.level, .floating)
        XCTAssertTrue(panel.ignoresMouseEvents)
        XCTAssertFalse(panel.hidesOnDeactivate)
        XCTAssertTrue(panel.collectionBehavior.contains(.canJoinAllSpaces))
        XCTAssertTrue(panel.collectionBehavior.contains(.fullScreenAuxiliary))
        XCTAssertFalse(panel.isOpaque)
        XCTAssertEqual(panel.backgroundColor, .clear)
        XCTAssertTrue(panel.hasShadow)

        XCTAssertEqual(panel.frame.width, HostCautionHUDLayout.cardWidth, accuracy: 0.5)
        XCTAssertGreaterThanOrEqual(panel.frame.height, HostCautionHUDLayout.minCardHeight)
        XCTAssertLessThanOrEqual(panel.frame.height, HostCautionHUDLayout.maxCardHeight)
        XCTAssertEqual(panel.frame.maxX, screen.maxX - HostCautionHUDLayout.topRightInset, accuracy: 0.5)
        XCTAssertEqual(panel.frame.maxY, screen.maxY - HostCautionHUDLayout.topRightInset, accuracy: 0.5)

        scheduled[0].workItem.perform()
        XCTAssertFalse(controller.policy.isVisible)
        XCTAssertFalse(controller.hasPendingAutoHide)
        XCTAssertEqual(controller.hideCount, 1)
    }

    @MainActor
    func testReplacingNoticeOrClearingCancelsPendingAutoHide() {
        var scheduled: [(delay: TimeInterval, workItem: DispatchWorkItem)] = []
        let screen = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let controller = HostCautionHUDController(
            screenFrameProvider: { screen },
            presentPanelInWindowServer: false,
            autoHideScheduler: { delay, workItem in
                scheduled.append((delay, workItem))
            }
        )
        defer { controller.dismiss() }

        controller.handleNoticeUpdate(
            notice: "第一条提示",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(controller.presentCount, 1)
        XCTAssertTrue(controller.hasPendingAutoHide)
        XCTAssertEqual(scheduled.count, 1)
        let firstWorkItem = scheduled[0].workItem
        XCTAssertFalse(firstWorkItem.isCancelled)

        controller.handleNoticeUpdate(
            notice: "第二条提示，应取消上一条自动隐藏并重新计时",
            profileName: "Codex",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(controller.presentCount, 2)
        XCTAssertEqual(controller.hideCount, 0)
        XCTAssertTrue(controller.policy.isVisible)
        XCTAssertEqual(scheduled.count, 2)
        let secondWorkItem = scheduled[1].workItem
        XCTAssertTrue(firstWorkItem.isCancelled)
        XCTAssertFalse(secondWorkItem.isCancelled)

        firstWorkItem.perform()
        XCTAssertTrue(controller.policy.isVisible, "Cancelled previous auto-hide work item must not dismiss the replacement toast")
        XCTAssertEqual(controller.hideCount, 0)

        let cleared = controller.handleNoticeUpdate(
            notice: nil,
            profileName: "Codex",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertEqual(cleared, .hide)
        XCTAssertFalse(controller.policy.isVisible)
        XCTAssertFalse(controller.hasPendingAutoHide)
        XCTAssertEqual(controller.hideCount, 1)
        XCTAssertTrue(secondWorkItem.isCancelled)

        secondWorkItem.perform()
        XCTAssertEqual(controller.hideCount, 1, "Cancelled auto-hide work item must not fire after clear")

        controller.handleNoticeUpdate(
            notice: "第三条提示",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertTrue(controller.policy.isVisible)
        XCTAssertTrue(controller.hasPendingAutoHide)
        XCTAssertEqual(scheduled.count, 3)
        let thirdWorkItem = scheduled[2].workItem
        XCTAssertFalse(thirdWorkItem.isCancelled)

        XCTAssertEqual(controller.dismiss(), .hide)
        XCTAssertFalse(controller.policy.isVisible)
        XCTAssertFalse(controller.hasPendingAutoHide)
        XCTAssertEqual(controller.hideCount, 2)
        XCTAssertTrue(thirdWorkItem.isCancelled)

        thirdWorkItem.perform()
        XCTAssertEqual(controller.hideCount, 2, "Cancelled auto-hide work item must not fire after dismiss")
    }

    @MainActor
    func testDefaultSchedulerDispatchesRealOneShotAutoHideOnMainQueue() {
        let hiddenExpectation = expectation(description: "default scheduler dispatches one-shot auto-hide on main queue")
        let screen = NSRect(x: 0, y: 0, width: 1440, height: 900)
        let controller = HostCautionHUDController(
            autoHideDelay: 0.02,
            screenFrameProvider: { screen },
            presentPanelInWindowServer: false,
            autoHideScheduler: { delay, workItem in
                HostCautionHUDController.defaultAutoHideScheduler(delay, workItem)
                workItem.notify(queue: .main) {
                    hiddenExpectation.fulfill()
                }
            }
        )
        defer { controller.dismiss() }

        controller.handleNoticeUpdate(
            notice: "目标窗口未获得焦点",
            profileName: "Antigravity",
            isMainWindowActive: false,
            isPopoverShown: false
        )
        XCTAssertTrue(controller.policy.isVisible)
        XCTAssertTrue(controller.hasPendingAutoHide)

        wait(for: [hiddenExpectation], timeout: 2.0)
        XCTAssertFalse(controller.policy.isVisible)
        XCTAssertFalse(controller.hasPendingAutoHide)
        XCTAssertEqual(controller.hideCount, 1)
    }

    @MainActor
    func testCautionToastCardLayoutAndVisualRenderingInLightAndDarkModes() throws {
        let cases: [(name: String, payload: HostCautionHUDPayload, dark: Bool)] = [
            (
                "zh-light",
                HostCautionHUDPayload(
                    profileName: "Antigravity",
                    message: "当前处于未分配档位 5，请切回档位 1–4 后继续使用"
                ),
                false
            ),
            (
                "zh-dark",
                HostCautionHUDPayload(
                    profileName: "Antigravity",
                    message: "无法确定目标分屏，请点击目标会话区域"
                ),
                true
            ),
            (
                "en-light",
                HostCautionHUDPayload(
                    profileName: "Codex",
                    message: "Target window is not focused; bring it to the front and retry"
                ),
                false
            ),
            (
                "no-profile-dark",
                HostCautionHUDPayload(
                    profileName: "",
                    message: "No unique editable input field found"
                ),
                true
            ),
        ]

        let outputDir: URL? = ProcessInfo.processInfo.environment["MI_LAYOUT_OUTPUT"]
            .flatMap { $0.isEmpty ? nil : URL(fileURLWithPath: $0, isDirectory: true) }
        if let outputDir {
            try FileManager.default.createDirectory(at: outputDir, withIntermediateDirectories: true)
        }

        for item in cases {
            let colorScheme: ColorScheme = item.dark ? .dark : .light
            let appearance = NSAppearance(named: item.dark ? .darkAqua : .aqua)
            let wrapped = HostCautionToastCardView(payload: item.payload)
                .environment(\.colorScheme, colorScheme)
            let host = NSHostingView(rootView: wrapped)
            host.appearance = appearance
            host.frame = NSRect(x: 0, y: 0, width: HostCautionHUDLayout.cardWidth, height: 10)
            host.layoutSubtreeIfNeeded()
            let height = max(HostCautionHUDLayout.minCardHeight, ceil(host.fittingSize.height))
            XCTAssertEqual(host.fittingSize.width, HostCautionHUDLayout.cardWidth, accuracy: 0.5)
            XCTAssertLessThanOrEqual(height, HostCautionHUDLayout.maxCardHeight)
            host.frame = NSRect(x: 0, y: 0, width: HostCautionHUDLayout.cardWidth, height: height)

            let panel = NonActivatingCautionPanel(
                contentRect: NSRect(x: 0, y: 0, width: HostCautionHUDLayout.cardWidth, height: height)
            )
            panel.appearance = appearance
            panel.contentView = host
            host.layoutSubtreeIfNeeded()
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))

            if let outputDir {
                let bitmap = try XCTUnwrap(host.bitmapImageRepForCachingDisplay(in: host.bounds))
                host.cacheDisplay(in: host.bounds, to: bitmap)
                let png = try XCTUnwrap(bitmap.representation(using: .png, properties: [:]))
                try png.write(to: outputDir.appendingPathComponent("caution-hud-\(item.name).png"))
            }
        }
    }
}
