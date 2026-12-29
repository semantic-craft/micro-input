import AppKit
import SwiftUI

// Temporary adapters for the workbench and inspector until their AppKit migration.
enum SwiftTheme {
    static let accent = Color(nsColor: UITheme.accent)
    static let accentSoft = Color(nsColor: UITheme.accentSoft)
    static let body = Font(UITheme.body)
    static let bodyMedium = Font(UITheme.bodyMedium)
    static let bodySemibold = Font(UITheme.bodySemibold)
    static let caption = Font(UITheme.caption)
    static let captionMedium = Font(UITheme.captionMedium)
    static let cautionSoft = Color(nsColor: UITheme.cautionSoft)
    static let controlHoverFill = Color(nsColor: UITheme.controlHoverFill)
    static let controlPrimaryFill = Color(nsColor: UITheme.controlPrimaryFill)
    static let controlPrimaryText = Color(nsColor: UITheme.controlPrimaryText)
    static let hairlineBorder = Color(nsColor: UITheme.hairlineBorder)
    static let heading = Font(UITheme.heading)
    static let micro = Font(UITheme.micro)
    static let monoBadge = Font(UITheme.monoBadge)
    static let mutedSurface = Color(nsColor: UITheme.mutedSurface)
    static let pageBackground = Color(nsColor: UITheme.pageBackground)
    static let rowDivider = Color(nsColor: UITheme.rowDivider)
    static let sectionHeader = Font(UITheme.sectionHeader)
    static let statusErrorText = Color(nsColor: UITheme.statusErrorText)
    static let statusSuccess = Color(nsColor: UITheme.statusSuccess)
    static let statusWarningText = Color(nsColor: UITheme.statusWarningText)
    static let strongBorder = Color(nsColor: UITheme.strongBorder)
    static let subtleSurface = Color(nsColor: UITheme.subtleSurface)
    static let surface = Color(nsColor: UITheme.surface)
    static let switchOffFill = Color(nsColor: UITheme.switchOffFill)
    static let switchThumbOffFill = Color(nsColor: UITheme.switchThumbOffFill)
    static let switchThumbOnFill = Color(nsColor: UITheme.switchThumbOnFill)
    static let textMuted = Color(nsColor: UITheme.textMuted)
    static let textPrimary = Color(nsColor: UITheme.textPrimary)
    static let textSecondary = Color(nsColor: UITheme.textSecondary)
    static let title = Font(UITheme.title)

    static func sessionDetailColor(for kind: String?) -> Color {
        Color(nsColor: UITheme.sessionDetailColor(for: kind))
    }
}

public extension Color {
    init(hex: String) { self.init(nsColor: UITheme.color(hex: hex)) }
}

struct BoardHost: NSViewRepresentable {
    let store: CoreStore
    let agentKind: AgentProfileKind

    func makeNSView(context: Context) -> CreatorMicroBoardView {
        CreatorMicroBoardView(store: store, agentKind: agentKind)
    }

    func updateNSView(_ view: CreatorMicroBoardView, context: Context) {
        view.agentKind = agentKind
    }
}

struct InspectorGlyph: NSViewRepresentable {
    let keycap: CodexKeycapId

    func makeNSView(context: Context) -> CodexKeycapGlyphView {
        CodexKeycapGlyphView(keycap: keycap, size: 17, color: UITheme.textPrimary)
    }

    func updateNSView(_ view: CodexKeycapGlyphView, context: Context) {
        view.keycap = keycap
    }
}
