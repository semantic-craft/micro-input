import AppKit
import Foundation
import os

public enum UITheme {
    private static func adaptive(
        light: (CGFloat, CGFloat, CGFloat),
        dark: (CGFloat, CGFloat, CGFloat),
        lightAlpha: CGFloat = 1.0,
        darkAlpha: CGFloat = 1.0
    ) -> NSColor {
        NSColor(name: nil) { appearance in
            let isDark = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            let rgb = isDark ? dark : light
            let alpha = isDark ? darkAlpha : lightAlpha
            return NSColor(srgbRed: rgb.0 / 255.0, green: rgb.1 / 255.0, blue: rgb.2 / 255.0, alpha: alpha)
        }
    }

    public static let accent = adaptive(light: (24, 24, 27), dark: (244, 244, 245))
    public static let accentSoft = adaptive(light: (0, 0, 0), dark: (255, 255, 255), lightAlpha: 0.05, darkAlpha: 0.08)
    public static let accentBorder = adaptive(light: (0, 0, 0), dark: (255, 255, 255), lightAlpha: 0.15, darkAlpha: 0.18)

    public static let pageBackground = adaptive(light: (250, 250, 250), dark: (24, 24, 26))
    public static let surface = adaptive(light: (255, 255, 255), dark: (34, 34, 37))
    public static let subtleSurface = adaptive(light: (244, 244, 245), dark: (42, 42, 46))
    public static let mutedSurface = adaptive(light: (234, 234, 236), dark: (50, 50, 54))
    public static let controlHoverFill = adaptive(light: (241, 241, 243), dark: (50, 50, 54))
    public static let controlPrimaryFill = adaptive(light: (23, 23, 23), dark: (244, 244, 245))
    public static let controlPrimaryText = adaptive(light: (255, 255, 255), dark: (20, 20, 22))
    public static let switchOffFill = adaptive(light: (228, 228, 231), dark: (58, 58, 62))
    public static let switchThumbOnFill = adaptive(light: (255, 255, 255), dark: (24, 24, 26))
    public static let switchThumbOffFill = adaptive(light: (255, 255, 255), dark: (244, 244, 245))

    public static let hairlineBorder = adaptive(light: (0, 0, 0), dark: (255, 255, 255), lightAlpha: 0.08, darkAlpha: 0.10)
    public static let border = hairlineBorder
    public static let strongBorder = adaptive(light: (0, 0, 0), dark: (255, 255, 255), lightAlpha: 0.15, darkAlpha: 0.18)
    public static let rowDivider = adaptive(light: (0, 0, 0), dark: (255, 255, 255), lightAlpha: 0.05, darkAlpha: 0.07)

    public static let textPrimary = adaptive(light: (23, 23, 23), dark: (244, 244, 245))
    public static let textSecondary = adaptive(light: (113, 113, 122), dark: (161, 161, 170))
    public static let textMuted = adaptive(light: (142, 142, 147), dark: (142, 142, 152))

    public static let statusSuccess = adaptive(light: (22, 163, 74), dark: (74, 222, 128))
    public static let statusSuccessSoft = statusSuccess.withAlphaComponent(0.10)
    public static let statusWarningText = adaptive(light: (180, 83, 9), dark: (251, 191, 36))
    public static let statusErrorText = adaptive(light: (220, 38, 38), dark: (248, 113, 113))

    public static func sessionDetailColor(for kind: String?) -> NSColor {
        switch kind {
        case "Error": return statusErrorText
        case "NeedsAttention": return statusWarningText
        default: return textMuted
        }
    }

    public static let caution = textSecondary
    public static let cautionSoft = subtleSurface

    public static var title: NSFont { Typography.title }
    public static var heading: NSFont { Typography.heading }
    public static var sectionHeader: NSFont { Typography.sectionHeader }
    public static var body: NSFont { Typography.body }
    public static var bodyMedium: NSFont { Typography.bodyMedium }
    public static var bodySemibold: NSFont { Typography.bodySemibold }
    public static var caption: NSFont { Typography.caption }
    public static var captionMedium: NSFont { Typography.captionMedium }
    public static var micro: NSFont { Typography.micro }
    public static var monoBadge: NSFont { Typography.mono }
    public static let cardCornerRadius: CGFloat = Radius.panelOuter
    public static let controlCornerRadius: CGFloat = Radius.itemInner

    public enum Typography {
        public static var title: NSFont { NSFont.systemFont(ofSize: 26, weight: .semibold) }
        public static var heading: NSFont { NSFont.systemFont(ofSize: 16, weight: .semibold) }
        public static var sectionHeader: NSFont { NSFont.systemFont(ofSize: 15, weight: .semibold) }
        public static var body: NSFont { NSFont.systemFont(ofSize: 14, weight: .regular) }
        public static var bodyMedium: NSFont { NSFont.systemFont(ofSize: 14, weight: .medium) }
        public static var bodySemibold: NSFont { NSFont.systemFont(ofSize: 14, weight: .semibold) }
        public static var caption: NSFont { NSFont.systemFont(ofSize: 13, weight: .regular) }
        public static var captionMedium: NSFont { NSFont.systemFont(ofSize: 13, weight: .medium) }
        public static var micro: NSFont { NSFont.systemFont(ofSize: 12, weight: .medium) }
        public static var mono: NSFont { NSFont.monospacedSystemFont(ofSize: 12, weight: .regular) }
    }

    public enum Spacing {
        public static let tight: CGFloat = 4
        public static let related: CGFloat = 8
        public static let control: CGFloat = 12
        public static let content: CGFloat = 16
        public static let group: CGFloat = 24
        public static let section: CGFloat = 32
        public static let page: CGFloat = 48
    }

    public enum Layout {
        public static let sidebarWidth: CGFloat = 220
        public static let contentMaxWidth: CGFloat = 880
        public static let pagePadding: CGFloat = Spacing.section
        public static let sectionGap: CGFloat = Spacing.section
        public static let sidebarRowHeight: CGFloat = 36
        public static let sidebarInset: CGFloat = Spacing.control
    }

    public enum Radius {
        public static let chassisOuter: CGFloat = 20
        public static let chassisPadding: CGFloat = 12
        public static let keycapInner: CGFloat = 8
        public static let panelOuter: CGFloat = 16
        public static let panelPadding: CGFloat = 6
        public static let itemInner: CGFloat = 10
        public static let segmentedOuter: CGFloat = 9
        public static let segmentedPadding: CGFloat = 3
        public static let segmentedInner: CGFloat = 6
    }

    public static func color(hex: String) -> NSColor { HexColorCache.resolve(hex) }

    @MainActor
    public static func label(_ text: String, font: NSFont = body, color: NSColor = textPrimary,
                             lines: Int = 1) -> NSTextField {
        let field = lines == 1 ? NSTextField(labelWithString: text) : NSTextField(wrappingLabelWithString: text)
        field.font = font
        field.textColor = color
        field.maximumNumberOfLines = lines
        field.lineBreakMode = lines == 1 ? .byTruncatingTail : .byWordWrapping
        field.cell?.truncatesLastVisibleLine = true
        return field
    }

    @MainActor
    public static func card(radius: CGFloat = Radius.panelOuter, fill: NSColor = surface,
                            border: NSColor = hairlineBorder) -> NSView {
        let view = CardView()
        view.fill = fill
        view.border = border
        view.radius = radius
        return view
    }

    @MainActor
    static func drawCard(in rect: NSRect, radius: CGFloat, fill: NSColor, border: NSColor, width: CGFloat = 1) {
        let path = NSBezierPath(roundedRect: rect.insetBy(dx: width / 2, dy: width / 2),
                                xRadius: radius, yRadius: radius)
        fill.setFill()
        path.fill()
        border.setStroke()
        path.lineWidth = width
        path.stroke()
    }

    private final class CardView: NSView {
        var fill = surface
        var border = hairlineBorder
        var radius = Radius.panelOuter
        override var isFlipped: Bool { true }

        override func draw(_ dirtyRect: NSRect) {
            drawCard(in: bounds, radius: radius, fill: fill, border: border)
        }
    }
}

private enum HexColorCache {
    private static let fallback = NSColor(srgbRed: 0.23, green: 0.51, blue: 0.96, alpha: 1)
    private static let table = OSAllocatedUnfairLock<[String: NSColor]>(initialState: [:])

    static func resolve(_ hex: String) -> NSColor {
        if let cached = table.withLock({ $0[hex] }) { return cached }
        let parsed = parse(hex)
        table.withLock { state in
            if state.count >= 128 { state.removeAll(keepingCapacity: true) }
            state[hex] = parsed
        }
        return parsed
    }

    private static func isASCIIAlnum(_ b: UInt8) -> Bool { (48...57).contains(b) || (65...90).contains(b) || (97...122).contains(b) }

    private static func hexNibble(_ b: UInt8) -> UInt8? {
        if (48...57).contains(b) { return b - 48 }
        if (65...70).contains(b) { return b - 55 }
        return (97...102).contains(b) ? b - 87 : nil
    }

    private static func parse(_ hex: String) -> NSColor {
        let bytes = hex.utf8
        var start = bytes.startIndex, end = bytes.endIndex
        while start < end && !isASCIIAlnum(bytes[start]) { bytes.formIndex(after: &start) }
        while end > start && !isASCIIAlnum(bytes[bytes.index(before: end)]) { bytes.formIndex(before: &end) }
        var value: UInt32 = 0, count = 0
        for byte in bytes[start..<end] {
            guard count < 6, let nibble = hexNibble(byte) else { return fallback }
            value = (value << 4) | UInt32(nibble)
            count += 1
        }
        guard count == 6 else { return fallback }
        return NSColor(srgbRed: CGFloat((value >> 16) & 0xFF) / 255.0, green: CGFloat((value >> 8) & 0xFF) / 255.0, blue: CGFloat(value & 0xFF) / 255.0, alpha: 1)
    }
}

public struct SelectOption<Value: Hashable>: Identifiable, Equatable {
    public var id: Value { value }
    public let value: Value
    public let title: String
    public let subtitle: String?

    public init(value: Value, title: String, subtitle: String? = nil) {
        self.value = value
        self.title = title
        self.subtitle = subtitle
    }
}

public struct DesktopAgent: Identifiable, Sendable {
    public static let otherAppsWildcardBundleID = "*"
    @MainActor private static var appURLCache: [String: URL?] = [:]

    public let name: String
    public let bundleID: String
    public let symbol: String
    public var id: String { name }
    public var isGeneralFallback: Bool { bundleID == Self.otherAppsWildcardBundleID }

    @MainActor
    public var installed: Bool {
        isGeneralFallback || Self.cachedAppURL(for: bundleID) != nil
    }

    @MainActor
    public static func cachedAppURL(for bundleID: String) -> URL? {
        if bundleID == otherAppsWildcardBundleID { return nil }
        if let existing = appURLCache[bundleID] { return existing }
        let resolved = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID)
        appURLCache[bundleID] = resolved
        return resolved
    }

    public static let all: [DesktopAgent] = [
        .init(name: AgentProfileKind.codex.rawValue, bundleID: "com.openai.codex", symbol: "terminal"),
        .init(name: AgentProfileKind.antigravity.rawValue, bundleID: "com.google.antigravity", symbol: "sparkles"),
        .init(name: AgentProfileKind.dsh.rawValue, bundleID: "com.deepseek.dsh", symbol: "terminal"),
        .init(name: AgentProfileKind.rex.rawValue, bundleID: "com.superlogical.rex", symbol: "terminal"),
        .init(name: AgentProfileKind.cursor.rawValue, bundleID: "com.todesktop.230313mzl4w4u92", symbol: "cursorarrow"),
        .init(name: "其他软件", bundleID: otherAppsWildcardBundleID, symbol: "keyboard"),
    ]

    public static func displayName(_ name: String, locale: ResolvedLocale = .zhHans) -> String {
        switch name {
        case "其他软件", "Other Apps":
            return locale == .en ? "Other Apps" : "其他软件"
        case "自定义方案", "Custom Profile":
            return locale == .en ? "Custom Profile" : "自定义方案"
        case "新建方案", "New Profile":
            return locale == .en ? "New Profile" : "新建方案"
        case "未分配", "Unassigned":
            return locale == .en ? "Unassigned" : "未分配"
        default:
            return name
        }
    }

    public static func named(_ name: String) -> DesktopAgent? {
        if name == "Other Apps" || name == "其他软件" {
            return all.first { $0.isGeneralFallback }
        }
        return AgentProfileKind.from(profileName: name).desktopAgent
    }
}

public enum AgentProfileKind: String, Sendable {
    case codex = "Codex"
    case antigravity = "Antigravity"
    case dsh = "DeepSeek Coder (DSH)"
    case grokBot = "Grok Bot"
    case rex = "Rex"
    case cursor = "Cursor"
    case custom = "Custom"

    public static func from(row: SidebarRowModel?, fallback: String) -> AgentProfileKind {
        // The Rust enum is serialized by variant name. Legacy rows only have a raw name.
        guard let identity = row?.canonicalAgent else {
            return from(profileName: row?.rawName ?? fallback)
        }
        if identity == "DeepseekHarness" { return .dsh }
        return AgentProfileKind(rawValue: identity) ?? .custom
    }

    public static func from(profileName: String?) -> AgentProfileKind {
        guard let name = profileName?.trimmingCharacters(in: .whitespacesAndNewlines) else { return .custom }
        if name == "Codex · Micro Input" || name == "Codex · 原生" || name == "Codex · Native" { return .codex }
        if name == "Deepseek Harness" || name == "DeepSeek Harness" || name == "DSH" { return .dsh }
        if name == "GrokBot" || name == "grokbot" { return .grokBot }
        return AgentProfileKind(rawValue: name) ?? .custom
    }

    var desktopAgent: DesktopAgent? {
        DesktopAgent.all.first { $0.name == rawValue }
    }

    public var supportsLiveSessionSlots: Bool {
        switch self {
        case .codex, .antigravity, .dsh: return true
        case .grokBot, .rex, .cursor, .custom: return false
        }
    }

    public func bridgeDescription(_ locale: ResolvedLocale) -> String {
        switch (self, locale) {
        case (.codex, .zhHans): return "支持 Codex 会话切换、模型选择与语音听写"
        case (.codex, .en): return "Supports Codex session switching, model picker, and dictation"
        case (.antigravity, .zhHans): return "支持跨工作区会话切换、审批与实时语音"
        case (.antigravity, .en): return "Supports cross-workspace sessions, approvals, and live voice"
        case (.dsh, .zhHans): return "支持实时插话、停止生成与语音回复"
        case (.dsh, .en): return "Supports live steering, stop generation, and voice replies"
        case (.rex, .zhHans): return "支持 Rex 会话导航、待处理队列与终端滚动"
        case (.rex, .en): return "Supports Rex navigation, attention queue, and terminal scrolling"
        case (.grokBot, .zhHans): return "支持语音聊天、点击听写与听写后直接发送"
        case (.grokBot, .en): return "Supports voice chat, toggle dictation, and send during dictation"
        case (.cursor, .zhHans): return "支持 Agents Window 会话切换、模型选择与按住听写"
        case (.cursor, .en): return "Supports Agents Window navigation, model selection, and push-to-talk dictation"
        case (.custom, .zhHans): return "其他软件与通用快捷键映射（默认底排麦克风键触发苹果 Fn 语音输入）"
        case (.custom, .en): return "General shortcuts & media keys (bottom mic key triggers Apple Fn dictation)"
        }
    }

    public var bridgeDescription: String { bridgeDescription(.zhHans) }
}
