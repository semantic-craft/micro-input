import AppKit

public enum CodexKeycapId: String, CaseIterable, Identifiable, Sendable {
    case blank = "blank"
    case fast = "fast"
    case approve = "approve"
    case decline = "decline"
    case split = "split"
    case mic = "mic"
    case codex = "codex"
    case bug = "bug"
    case openai = "openai"
    case term = "term"
    case download = "download"
    case delete = "delete"
    case new = "new"
    case nav = "nav"
    case magic = "magic"
    case diff = "diff"
    case play = "play"
    case git = "git"
    case branchAlt = "branch-alt"
    case branch = "branch"
    case merge = "merge"
    case pr = "pr"
    case paint = "paint"
    case lab = "lab"
    case party = "party"
    case time = "time"
    case mindPlus = "mind-plus"
    case mindMinus = "mind-minus"
    case setup = "setup"
    case folder = "folder"
    case upload = "upload"
    case apps = "apps"
    case yolo = "yolo"
    case yeet = "yeet"

    public var id: String { rawValue }

    public init(rustVariant: String) {
        switch rustVariant {
        case "Blank": self = .blank
        case "Fast": self = .fast
        case "Approve": self = .approve
        case "Decline": self = .decline
        case "Split": self = .split
        case "Mic": self = .mic
        case "Codex": self = .codex
        case "Bug": self = .bug
        case "OpenAi": self = .openai
        case "Term": self = .term
        case "Download": self = .download
        case "Delete": self = .delete
        case "New": self = .new
        case "Nav": self = .nav
        case "Magic": self = .magic
        case "Diff": self = .diff
        case "Play": self = .play
        case "Git": self = .git
        case "BranchAlt": self = .branchAlt
        case "Branch": self = .branch
        case "Merge": self = .merge
        case "Pr": self = .pr
        case "Paint": self = .paint
        case "Lab": self = .lab
        case "Party": self = .party
        case "Time": self = .time
        case "MindPlus": self = .mindPlus
        case "MindMinus": self = .mindMinus
        case "Setup": self = .setup
        case "Folder": self = .folder
        case "Upload": self = .upload
        case "Apps": self = .apps
        case "Yolo": self = .yolo
        case "Yeet": self = .yeet
        default: self = .blank
        }
    }

    public var rustVariant: String {
        switch self {
        case .blank: return "Blank"
        case .fast: return "Fast"
        case .approve: return "Approve"
        case .decline: return "Decline"
        case .split: return "Split"
        case .mic: return "Mic"
        case .codex: return "Codex"
        case .bug: return "Bug"
        case .openai: return "OpenAi"
        case .term: return "Term"
        case .download: return "Download"
        case .delete: return "Delete"
        case .new: return "New"
        case .nav: return "Nav"
        case .magic: return "Magic"
        case .diff: return "Diff"
        case .play: return "Play"
        case .git: return "Git"
        case .branchAlt: return "BranchAlt"
        case .branch: return "Branch"
        case .merge: return "Merge"
        case .pr: return "Pr"
        case .paint: return "Paint"
        case .lab: return "Lab"
        case .party: return "Party"
        case .time: return "Time"
        case .mindPlus: return "MindPlus"
        case .mindMinus: return "MindMinus"
        case .setup: return "Setup"
        case .folder: return "Folder"
        case .upload: return "Upload"
        case .apps: return "Apps"
        case .yolo: return "Yolo"
        case .yeet: return "Yeet"
        }
    }
}

public final class CodexKeycapGlyphView: NSView {
    public var keycap: CodexKeycapId {
        didSet { if oldValue != keycap { needsDisplay = true } }
    }
    public let size: CGFloat
    public let color: NSColor

    public init(keycap: CodexKeycapId, size: CGFloat = 22, color: NSColor = .white) {
        self.keycap = keycap
        self.size = size
        self.color = color
        super.init(frame: NSRect(x: 0, y: 0, width: size, height: size))
        setAccessibilityElement(false)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    public override var isFlipped: Bool { true }
    public override var intrinsicContentSize: NSSize { NSSize(width: size, height: size) }
    public override func hitTest(_ point: NSPoint) -> NSView? { nil }

    public override func draw(_ dirtyRect: NSRect) {
        Self.draw(keycap, in: bounds, color: color)
    }

    // All paths share a 20 x 20, top-left-origin coordinate system.
    static func draw(_ keycap: CodexKeycapId, in bounds: CGRect, color: NSColor) {
        guard let context = NSGraphicsContext.current?.cgContext, !bounds.isEmpty else { return }
        context.saveGState()
        defer { context.restoreGState() }
        let side = min(bounds.width, bounds.height)
        context.translateBy(x: bounds.midX - side / 2, y: bounds.midY - side / 2)
        context.scaleBy(x: side / 20, y: side / 20)
        context.setStrokeColor(color.cgColor)
        context.setFillColor(color.cgColor)
        context.setLineCap(.round)
        context.setLineJoin(.round)

        func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x, y: y) }
        func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> CGRect {
            CGRect(x: x, y: y, width: w, height: h)
        }
        func stroke(_ path: CGPath, width: CGFloat = 1.65) {
            context.setLineWidth(width)
            context.addPath(path)
            context.strokePath()
        }

        switch keycap {
        case .blank:
            let r = CGPath(roundedRect: rect(5.5, 5.5, 9, 9), cornerWidth: 2.5, cornerHeight: 2.5, transform: nil)
            context.setAlpha(0.35)
            stroke(r, width: 1.4)

        case .fast:
            let p = CGMutablePath()
            p.move(to: pt(11.2, 2.8))
            p.addLine(to: pt(5.6, 10.4))
            p.addLine(to: pt(9.6, 10.4))
            p.addLine(to: pt(8.8, 17.2))
            p.addLine(to: pt(14.4, 9.6))
            p.addLine(to: pt(10.4, 9.6))
            p.closeSubpath()
            stroke(p)

        case .approve:
            let c = CGPath(ellipseIn: rect(3.6, 3.6, 12.8, 12.8), transform: nil)
            stroke(c)
            let p = CGMutablePath()
            p.move(to: pt(7.3, 10.1))
            p.addLine(to: pt(9.2, 12.0))
            p.addLine(to: pt(12.9, 8.1))
            stroke(p)

        case .decline:
            let c = CGPath(ellipseIn: rect(3.6, 3.6, 12.8, 12.8), transform: nil)
            stroke(c)
            let p = CGMutablePath()
            p.move(to: pt(7.8, 7.8))
            p.addLine(to: pt(12.2, 12.2))
            p.move(to: pt(12.2, 7.8))
            p.addLine(to: pt(7.8, 12.2))
            stroke(p)

        case .split:
            let p = CGMutablePath()
            p.move(to: pt(4.2, 10))
            p.addLine(to: pt(8.4, 10))
            p.addLine(to: pt(11.2, 6.2))
            p.addLine(to: pt(15.4, 6.2))
            p.move(to: pt(13.2, 4.2))
            p.addLine(to: pt(15.6, 6.2))
            p.addLine(to: pt(13.2, 8.2))
            p.move(to: pt(8.4, 10))
            p.addLine(to: pt(11.2, 13.8))
            p.addLine(to: pt(15.4, 13.8))
            p.move(to: pt(13.2, 11.8))
            p.addLine(to: pt(15.6, 13.8))
            p.addLine(to: pt(13.2, 15.8))
            stroke(p)

        case .mic:
            let cap = CGPath(roundedRect: rect(7.4, 3.6, 5.2, 7.8), cornerWidth: 2.6, cornerHeight: 2.6, transform: nil)
            stroke(cap)
            let p = CGMutablePath()
            p.addArc(center: pt(10, 9.6), radius: 4.5, startAngle: 0, endAngle: .pi, clockwise: false)
            p.move(to: pt(10, 14.1))
            p.addLine(to: pt(10, 16.6))
            p.move(to: pt(7.5, 16.6))
            p.addLine(to: pt(12.5, 16.6))
            stroke(p)

        case .codex:
            let c = CGPath(roundedRect: rect(3.6, 3.8, 12.8, 12.4), cornerWidth: 4.6, cornerHeight: 4.6, transform: nil)
            stroke(c, width: 1.4)
            let p = CGMutablePath()
            p.move(to: pt(7.2, 8.4))
            p.addLine(to: pt(9.2, 10.0))
            p.addLine(to: pt(7.2, 11.6))
            p.move(to: pt(10.4, 11.6))
            p.addLine(to: pt(12.8, 11.6))
            stroke(p, width: 1.4)

        case .bug:
            let bodyRect = CGPath(roundedRect: rect(6.6, 6.8, 6.8, 8.2), cornerWidth: 3.4, cornerHeight: 3.4, transform: nil)
            stroke(bodyRect)
            let p = CGMutablePath()
            p.move(to: pt(4.2, 9.2))
            p.addLine(to: pt(6.5, 9.2))
            p.move(to: pt(13.5, 9.2))
            p.addLine(to: pt(15.8, 9.2))
            p.move(to: pt(4.6, 13.0))
            p.addLine(to: pt(6.6, 12.2))
            p.move(to: pt(15.4, 13.0))
            p.addLine(to: pt(13.4, 12.2))
            stroke(p, width: 1.4)

        case .openai:
            let outer = CGPath(ellipseIn: rect(3.8, 3.8, 12.4, 12.4), transform: nil)
            let inner = CGPath(ellipseIn: rect(7.6, 7.6, 4.8, 4.8), transform: nil)
            stroke(outer, width: 1.4)
            stroke(inner, width: 1.4)

        case .term:
            let box = CGPath(roundedRect: rect(3.4, 4.4, 13.2, 11.2), cornerWidth: 2.4, cornerHeight: 2.4, transform: nil)
            stroke(box)
            let p = CGMutablePath()
            p.move(to: pt(6.6, 8.2))
            p.addLine(to: pt(8.8, 10.0))
            p.addLine(to: pt(6.6, 11.8))
            p.move(to: pt(10.2, 11.8))
            p.addLine(to: pt(13.4, 11.8))
            stroke(p)

        case .download:
            let p = CGMutablePath()
            p.move(to: pt(10, 4.0))
            p.addLine(to: pt(10, 12.4))
            p.move(to: pt(7.0, 9.6))
            p.addLine(to: pt(10, 12.6))
            p.addLine(to: pt(13.0, 9.6))
            p.move(to: pt(4.8, 15.8))
            p.addLine(to: pt(15.2, 15.8))
            stroke(p)

        case .delete:
            let p = CGMutablePath()
            p.move(to: pt(5.2, 6.2))
            p.addLine(to: pt(14.8, 6.2))
            p.move(to: pt(8.0, 6.2))
            p.addLine(to: pt(8.0, 4.6))
            p.addLine(to: pt(12.0, 4.6))
            p.addLine(to: pt(12.0, 6.2))
            p.move(to: pt(6.6, 6.2))
            p.addLine(to: pt(7.2, 15.4))
            p.addLine(to: pt(12.8, 15.4))
            p.addLine(to: pt(13.4, 6.2))
            stroke(p, width: 1.4)

        case .new:
            let p = CGMutablePath()
            p.move(to: pt(11.6, 4.4))
            p.addLine(to: pt(5.4, 4.4))
            p.addLine(to: pt(5.4, 15.4))
            p.addLine(to: pt(15.4, 15.4))
            p.addLine(to: pt(15.4, 9.2))
            p.move(to: pt(9.4, 10.6))
            p.addLine(to: pt(15.6, 4.4))
            stroke(p)

        case .nav:
            let p = CGMutablePath()
            p.move(to: pt(4.2, 9.4))
            p.addLine(to: pt(15.6, 4.6))
            p.addLine(to: pt(10.8, 16.0))
            p.addLine(to: pt(8.9, 11.3))
            p.closeSubpath()
            stroke(p)

        case .magic:
            let p = CGMutablePath()
            p.move(to: pt(10, 3.6))
            p.addLine(to: pt(11.9, 7.6))
            p.addLine(to: pt(16.2, 8.2))
            p.addLine(to: pt(13.1, 11.2))
            p.addLine(to: pt(13.8, 15.5))
            p.addLine(to: pt(10, 13.5))
            p.addLine(to: pt(6.2, 15.5))
            p.addLine(to: pt(6.9, 11.2))
            p.addLine(to: pt(3.8, 8.2))
            p.addLine(to: pt(8.1, 7.6))
            p.closeSubpath()
            stroke(p, width: 1.4)

        case .diff:
            let box = CGPath(roundedRect: rect(4.2, 4.2, 11.6, 11.6), cornerWidth: 2.4, cornerHeight: 2.4, transform: nil)
            stroke(box)
            let p = CGMutablePath()
            p.move(to: pt(10, 6.8))
            p.addLine(to: pt(10, 10.4))
            p.move(to: pt(8.2, 8.6))
            p.addLine(to: pt(11.8, 8.6))
            p.move(to: pt(8.2, 13.0))
            p.addLine(to: pt(11.8, 13.0))
            stroke(p)

        case .git:
            let n1 = CGPath(ellipseIn: rect(4.8, 4.2, 3.2, 3.2), transform: nil)
            let n2 = CGPath(ellipseIn: rect(4.8, 12.6, 3.2, 3.2), transform: nil)
            let n3 = CGPath(ellipseIn: rect(12.0, 8.4, 3.2, 3.2), transform: nil)
            stroke(n1, width: 1.4)
            stroke(n2, width: 1.4)
            stroke(n3, width: 1.4)
            let p = CGMutablePath()
            p.move(to: pt(6.4, 7.4))
            p.addLine(to: pt(6.4, 12.6))
            p.move(to: pt(8.0, 5.8))
            p.addLine(to: pt(12.0, 9.2))
            stroke(p, width: 1.4)

        case .branchAlt:
            let p = CGMutablePath()
            p.move(to: pt(6.0, 15.6))
            p.addLine(to: pt(6.0, 4.8))
            p.move(to: pt(6.0, 10.6))
            p.addLine(to: pt(13.8, 6.2))
            p.move(to: pt(11.2, 5.6))
            p.addLine(to: pt(14.0, 6.0))
            p.addLine(to: pt(13.2, 8.8))
            stroke(p)

        case .branch:
            let topNode = CGPath(ellipseIn: rect(12.0, 4.4, 3.2, 3.2), transform: nil)
            let botNode = CGPath(ellipseIn: rect(4.8, 12.4, 3.2, 3.2), transform: nil)
            stroke(topNode, width: 1.4)
            stroke(botNode, width: 1.4)
            let p = CGMutablePath()
            p.move(to: pt(6.4, 4.6))
            p.addLine(to: pt(6.4, 12.4))
            p.move(to: pt(6.4, 10.0))
            p.addLine(to: pt(13.6, 10.0))
            p.addLine(to: pt(13.6, 7.6))
            stroke(p)

        case .merge:
            let p = CGMutablePath()
            p.move(to: pt(5.4, 4.8))
            p.addLine(to: pt(10.0, 10.2))
            p.move(to: pt(14.6, 4.8))
            p.addLine(to: pt(10.0, 10.2))
            p.addLine(to: pt(10.0, 15.6))
            p.move(to: pt(7.6, 13.2))
            p.addLine(to: pt(10.0, 15.6))
            p.addLine(to: pt(12.4, 13.2))
            stroke(p)

        case .pr:
            let leftDot = CGPath(ellipseIn: rect(4.6, 4.4, 3.0, 3.0), transform: nil)
            let rightDot = CGPath(ellipseIn: rect(12.4, 12.6, 3.0, 3.0), transform: nil)
            stroke(leftDot, width: 1.4)
            stroke(rightDot, width: 1.4)
            let p = CGMutablePath()
            p.move(to: pt(6.1, 7.4))
            p.addLine(to: pt(6.1, 15.4))
            p.move(to: pt(10.4, 5.8))
            p.addLine(to: pt(13.9, 5.8))
            p.addLine(to: pt(13.9, 12.6))
            stroke(p)

        case .paint:
            let palette = CGPath(ellipseIn: rect(3.8, 3.8, 12.4, 12.4), transform: nil)
            stroke(palette)
            for (x, y) in [(7.2, 6.8), (11.2, 6.8), (6.8, 10.8)] {
                let dot = CGPath(ellipseIn: rect(x, y, 1.8, 1.8), transform: nil)
                context.addPath(dot)
                context.fillPath()
            }

        case .lab:
            let p = CGMutablePath()
            p.move(to: pt(8.0, 4.4))
            p.addLine(to: pt(12.0, 4.4))
            p.move(to: pt(8.8, 4.4))
            p.addLine(to: pt(8.8, 8.2))
            p.addLine(to: pt(5.0, 15.2))
            p.addLine(to: pt(15.0, 15.2))
            p.addLine(to: pt(11.2, 8.2))
            p.addLine(to: pt(11.2, 4.4))
            stroke(p)

        case .party:
            let p = CGMutablePath()
            for (x, y1, y2) in [(4.8, 8.2, 11.8), (7.4, 5.8, 14.2), (10.0, 4.0, 16.0), (12.6, 6.4, 13.6), (15.2, 8.4, 11.6)] {
                p.move(to: pt(x, y1))
                p.addLine(to: pt(x, y2))
            }
            stroke(p)

        case .time:
            let c = CGPath(ellipseIn: rect(3.8, 3.8, 12.4, 12.4), transform: nil)
            stroke(c)
            let p = CGMutablePath()
            p.move(to: pt(10.0, 6.4))
            p.addLine(to: pt(10.0, 10.2))
            p.addLine(to: pt(12.8, 11.8))
            stroke(p)

        case .yolo:
            let p = CGMutablePath()
            p.move(to: pt(5.0, 5.6))
            p.addLine(to: pt(9.8, 10.0))
            p.addLine(to: pt(5.0, 14.4))
            p.move(to: pt(10.4, 5.6))
            p.addLine(to: pt(15.2, 10.0))
            p.addLine(to: pt(10.4, 14.4))
            stroke(p)

        case .yeet:
            let p = CGMutablePath()
            p.move(to: pt(4.6, 15.4))
            p.addLine(to: pt(15.2, 4.8))
            p.move(to: pt(9.6, 4.8))
            p.addLine(to: pt(15.2, 4.8))
            p.addLine(to: pt(15.2, 10.4))
            stroke(p)

        case .play:
            let p = CGMutablePath()
            p.move(to: pt(7.0, 5.2))
            p.addLine(to: pt(7.0, 14.8))
            p.addLine(to: pt(14.8, 10.0))
            p.closeSubpath()
            stroke(p)

        case .mindPlus, .mindMinus:
            let lobe = CGPath(roundedRect: rect(3.4, 5.0, 6.8, 10.0), cornerWidth: 3.2, cornerHeight: 3.2, transform: nil)
            stroke(lobe, width: 1.4)
            let p = CGMutablePath()
            p.move(to: pt(12.2, 10.0))
            p.addLine(to: pt(16.8, 10.0))
            if keycap == .mindPlus {
                p.move(to: pt(14.5, 7.7))
                p.addLine(to: pt(14.5, 12.3))
            }
            stroke(p)

        case .folder:
            let p = CGMutablePath()
            p.move(to: pt(3.6, 6.2))
            p.addLine(to: pt(8.0, 6.2))
            p.addLine(to: pt(9.6, 7.8))
            p.addLine(to: pt(16.4, 7.8))
            p.addLine(to: pt(16.4, 15.0))
            p.addLine(to: pt(3.6, 15.0))
            p.closeSubpath()
            stroke(p)

        case .upload:
            let p = CGMutablePath()
            p.move(to: pt(10, 13.6))
            p.addLine(to: pt(10, 5.2))
            p.move(to: pt(7.0, 8.0))
            p.addLine(to: pt(10, 5.0))
            p.addLine(to: pt(13.0, 8.0))
            p.move(to: pt(4.8, 15.8))
            p.addLine(to: pt(15.2, 15.8))
            stroke(p)

        case .apps:
            for (x, y) in [(4.2, 4.2), (11.0, 4.2), (4.2, 11.0), (11.0, 11.0)] {
                let r = CGPath(roundedRect: rect(x, y, 4.8, 4.8), cornerWidth: 1.4, cornerHeight: 1.4, transform: nil)
                stroke(r, width: 1.4)
            }

        case .setup:
            let c = CGPath(ellipseIn: rect(6.6, 6.6, 6.8, 6.8), transform: nil)
            stroke(c)
            let p = CGMutablePath()
            p.move(to: pt(10, 3.6)); p.addLine(to: pt(10, 5.4))
            p.move(to: pt(10, 14.6)); p.addLine(to: pt(10, 16.4))
            p.move(to: pt(3.6, 10)); p.addLine(to: pt(5.4, 10))
            p.move(to: pt(14.6, 10)); p.addLine(to: pt(16.4, 10))
            stroke(p)
        }
    }
}

@MainActor
public enum StatusItemIcon {
    public enum Presentation: Equatable, Sendable {
        case active
        case paused
        case caution
    }

    private static let zhActive = build(locale: .zhHans, presentation: .active)
    private static let enActive = build(locale: .en, presentation: .active)
    private static let zhPaused = build(locale: .zhHans, presentation: .paused)
    private static let enPaused = build(locale: .en, presentation: .paused)
    private static let zhCaution = build(locale: .zhHans, presentation: .caution)
    private static let enCaution = build(locale: .en, presentation: .caution)

    public static func presentation(hostExecutionEnabled: Bool, hasCaution: Bool) -> Presentation {
        if hasCaution {
            return .caution
        }
        return hostExecutionEnabled ? .active : .paused
    }

    public static func toolTip(
        locale: ResolvedLocale,
        hostExecutionEnabled: Bool,
        hostCautionNotice: String?
    ) -> String {
        if let hostCautionNotice {
            return hostCautionNotice
        }
        if !hostExecutionEnabled {
            return L10n.tr("已暂停软件按键映射，点击菜单栏重新启用", locale)
        }
        return L10n.tr("Micro Input 按键与会话控制", locale)
    }

    public static func make(locale: ResolvedLocale = .zhHans, presentation: Presentation = .active) -> NSImage {
        switch (locale, presentation) {
        case (.zhHans, .active): return zhActive
        case (.en, .active): return enActive
        case (.zhHans, .paused): return zhPaused
        case (.en, .paused): return enPaused
        case (.zhHans, .caution): return zhCaution
        case (.en, .caution): return enCaution
        }
    }

    private static func build(locale: ResolvedLocale, presentation: Presentation) -> NSImage {
        let image = NSImage(size: NSSize(width: 20, height: 18), flipped: false) { _ in
            let baseColor = presentation == .paused ? NSColor.black.withAlphaComponent(0.42) : NSColor.black
            baseColor.set()
            let strokePath: (NSBezierPath, CGFloat) -> Void = { $0.lineWidth = $1; $0.stroke() }
            let fillRect: (CGFloat, CGFloat, CGFloat, CGFloat, CGFloat) -> Void = { x, y, w, h, r in
                NSBezierPath(roundedRect: NSRect(x: x, y: y, width: w, height: h), xRadius: r, yRadius: r).fill()
            }
            strokePath(NSBezierPath(roundedRect: NSRect(x: 1, y: 2.5, width: 18, height: 13), xRadius: 2, yRadius: 2), 1.25)
            for y in [7.0, 10.5] { for x in [3.5, 7.0, 10.5] { fillRect(x, y, 2, 2, 0.35) } }
            fillRect(5, 4.5, 7.5, 1.25, 0.4)
            strokePath(NSBezierPath(ovalIn: NSRect(x: 14, y: 10, width: 3, height: 3)), 1)
            fillRect(14.5, 5, 2, 3, 0.4)

            switch presentation {
            case .active:
                break
            case .paused:
                NSGraphicsContext.current?.cgContext.setBlendMode(.clear)
                NSBezierPath(roundedRect: NSRect(x: 13.5, y: 11.0, width: 6.5, height: 7.0), xRadius: 1.5, yRadius: 1.5).fill()
                NSGraphicsContext.current?.cgContext.setBlendMode(.normal)
                NSColor.black.set()
                fillRect(14.5, 12.0, 1.5, 5.0, 0.5)
                fillRect(17.5, 12.0, 1.5, 5.0, 0.5)
            case .caution:
                NSGraphicsContext.current?.cgContext.setBlendMode(.clear)
                NSBezierPath(ovalIn: NSRect(x: 14.25, y: 11.75, width: 5.75, height: 5.75)).fill()
                NSGraphicsContext.current?.cgContext.setBlendMode(.normal)
                NSColor.black.set()
                NSBezierPath(ovalIn: NSRect(x: 15.25, y: 12.75, width: 3.75, height: 3.75)).fill()
            }
            return true
        }
        image.isTemplate = true
        switch (locale, presentation) {
        case (.zhHans, .active):
            image.accessibilityDescription = "Micro Input 键盘"
        case (.en, .active):
            image.accessibilityDescription = "Micro Input Keypad"
        case (.zhHans, .paused):
            image.accessibilityDescription = "Micro Input 键盘（已暂停按键映射）"
        case (.en, .paused):
            image.accessibilityDescription = "Micro Input Keypad (Key Mapping Paused)"
        case (.zhHans, .caution):
            image.accessibilityDescription = "Micro Input 键盘（需关注）"
        case (.en, .caution):
            image.accessibilityDescription = "Micro Input Keypad (Attention Needed)"
        }
        return image
    }
}
