import AppKit
import SwiftUI

public struct DropdownMenuCardView<Value: Hashable>: View {
    public let options: [SelectOption<Value>]
    public let selectedValue: Value
    public let minWidth: CGFloat
    public let hostedInPanel: Bool
    public let onSelect: (Value) -> Void
    @State private var hoveredValue: Value?

    public init(
        options: [SelectOption<Value>],
        selectedValue: Value,
        minWidth: CGFloat = 176,
        hostedInPanel: Bool = false,
        onSelect: @escaping (Value) -> Void
    ) {
        self.options = options
        self.selectedValue = selectedValue
        self.minWidth = minWidth
        self.hostedInPanel = hostedInPanel
        self.onSelect = onSelect
    }

    private var hasSubtitles: Bool { options.contains { $0.subtitle?.isEmpty == false } }
    private var resolvedWidth: CGFloat { hasSubtitles ? 280 : min(max(minWidth, 176), 260) }

    @ViewBuilder
    private var optionList: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(options.enumerated()), id: \.element.id) { index, option in
                let isSelected = (option.value == selectedValue)
                let isHovered = (hoveredValue == option.value)
                Button {
                    onSelect(option.value)
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(option.title)
                            .font(.system(
                                size: hasSubtitles ? 14 : 13.5,
                                weight: hasSubtitles ? .medium : (isSelected ? .medium : .regular)
                            ))
                            .foregroundStyle(SwiftTheme.textPrimary)
                            .fixedSize(horizontal: false, vertical: true)
                        if let subtitle = option.subtitle, !subtitle.isEmpty {
                            Text(subtitle)
                                .font(.system(size: 13, weight: .regular))
                                .foregroundStyle(SwiftTheme.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 12)
                    .padding(.vertical, hasSubtitles ? 8.5 : 8)
                    .background(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(isHovered ? SwiftTheme.controlHoverFill : (isSelected ? SwiftTheme.accentSoft : Color.clear))
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .accessibilityIdentifier(
                    AccessibilityID.dropdownOption(value: String(describing: option.value), index: index)
                )
                .accessibilityAddTraits(isSelected ? .isSelected : [])
                .onHover { inside in
                    hoveredValue = inside ? option.value : (hoveredValue == option.value ? nil : hoveredValue)
                }
            }
        }
    }

    public var body: some View {
        Group {
            if options.count > 8 {
                ScrollView(.vertical, showsIndicators: true) {
                    optionList
                }
                .frame(maxHeight: 320)
            } else {
                optionList
            }
        }
        .padding(6)
        .frame(width: resolvedWidth)
        .background(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(SwiftTheme.surface)
                .shadow(color: Color.black.opacity(0.10), radius: 18, x: 0, y: 8)
        )
        .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
        .padding(.horizontal, hostedInPanel ? 22 : 0)
        .padding(.top, hostedInPanel ? 12 : 0)
        .padding(.bottom, hostedInPanel ? 28 : 0)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.dropdownMenu)
    }
}

private struct TriggerAnchorProbe: NSViewRepresentable {
    @Binding var anchorView: NSView?

    func makeNSView(context: Context) -> NSView {
        let view = NSView(frame: .zero)
        DispatchQueue.main.async { anchorView = view }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        if anchorView !== nsView {
            DispatchQueue.main.async { anchorView = nsView }
        }
    }
}

public struct SelectDropdown<Value: Hashable>: View {
    public let options: [SelectOption<Value>]
    public let selection: Value
    public let overrideLabel: String?
    public let minTriggerWidth: CGFloat
    public let onSelect: (Value) -> Void

    @Environment(\.isEnabled) private var isEnabled
    @State private var anchorView: NSView?
    @State private var isHovered = false
    @State private var isOpen = false
    @State private var controller = DropdownPanelController()

    public init(
        options: [SelectOption<Value>],
        selection: Value,
        overrideLabel: String? = nil,
        minTriggerWidth: CGFloat = 0,
        onSelect: @escaping (Value) -> Void
    ) {
        self.options = options
        self.selection = selection
        self.overrideLabel = overrideLabel
        self.minTriggerWidth = minTriggerWidth
        self.onSelect = onSelect
    }

    public init(
        options: [SelectOption<Value>],
        selection: Binding<Value>,
        overrideLabel: String? = nil,
        minTriggerWidth: CGFloat = 0
    ) {
        self.init(options: options, selection: selection.wrappedValue, overrideLabel: overrideLabel, minTriggerWidth: minTriggerWidth) {
            selection.wrappedValue = $0
        }
    }

    private var currentTitle: String {
        if let overrideLabel, !overrideLabel.isEmpty { return overrideLabel }
        return options.first(where: { $0.value == selection })?.title ?? ""
    }

    public var body: some View {
        let minTextWidth = max(0, minTriggerWidth - 46)
        Button(action: toggleMenu) {
            HStack(spacing: 8) {
                Text(currentTitle)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(SwiftTheme.textPrimary)
                    .lineLimit(1)
                    .frame(minWidth: minTextWidth > 0 ? minTextWidth : nil, alignment: .leading)
                Image(systemName: "chevron.down")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(SwiftTheme.textSecondary)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
            .background(Capsule().fill((isHovered || isOpen) ? SwiftTheme.controlHoverFill : SwiftTheme.surface))
            .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
            .background(TriggerAnchorProbe(anchorView: $anchorView))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .opacity(isEnabled ? 1.0 : 0.42)
        .accessibilityValue(currentTitle)
        .onHover { isHovered = $0 }
        .onDisappear { controller.close() }
    }

    private func toggleMenu() {
        if controller.isOpen {
            controller.close()
            isOpen = false
            return
        }
        guard let anchorView else { return }
        let triggerWidth = max(anchorView.bounds.width, minTriggerWidth)
        controller.onClose = { isOpen = false }
        isOpen = true
        let menuCard = DropdownMenuCardView(options: options, selectedValue: selection, minWidth: triggerWidth, hostedInPanel: true) { chosen in
            onSelect(chosen)
            controller.close()
        }
        controller.present(from: anchorView, content: NSHostingView(rootView: menuCard))
    }
}

public enum SurfaceButtonVariant {
    case primary, secondary, ghost, icon
}

public struct SurfaceButtonStyle: ButtonStyle {
    public let variant: SurfaceButtonVariant
    public init(_ variant: SurfaceButtonVariant = .secondary) { self.variant = variant }
    public func makeBody(configuration: Configuration) -> some View {
        SurfaceButtonBody(variant: variant, configuration: configuration)
    }
}

private struct SurfaceButtonBody: View {
    let variant: SurfaceButtonVariant
    let configuration: ButtonStyle.Configuration
    @Environment(\.isEnabled) private var isEnabled
    @State private var isHovered = false

    var body: some View {
        Group {
            switch variant {
            case .primary:
                configuration.label
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(SwiftTheme.controlPrimaryText)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 7)
                    .background(Capsule().fill(SwiftTheme.controlPrimaryFill.opacity(configuration.isPressed ? 0.82 : (isHovered ? 0.90 : 1.0))))
            case .secondary:
                configuration.label
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(SwiftTheme.textPrimary)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 6.5)
                    .background(Capsule().fill((configuration.isPressed || isHovered) ? SwiftTheme.controlHoverFill : SwiftTheme.surface))
                    .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
            case .ghost:
                configuration.label
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(isHovered ? SwiftTheme.textPrimary : SwiftTheme.textSecondary)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(Capsule().fill((configuration.isPressed || isHovered) ? SwiftTheme.controlHoverFill : Color.clear))
            case .icon:
                configuration.label
                    .font(.system(size: 12.5, weight: .medium))
                    .foregroundStyle(SwiftTheme.textPrimary)
                    .frame(width: 28, height: 28)
                    .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill((configuration.isPressed || isHovered) ? SwiftTheme.controlHoverFill : SwiftTheme.surface))
                    .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
            }
        }
        .contentShape(Rectangle())
        .opacity(isEnabled ? 1.0 : 0.42)
        .onHover { isHovered = $0 }
    }
}

public extension View {
    func surfaceButton(_ variant: SurfaceButtonVariant = .secondary) -> some View {
        buttonStyle(SurfaceButtonStyle(variant)).focusEffectDisabled()
    }
}

public struct CapsuleMenuLabel: View {
    public let title: String
    public let icon: String?

    public init(_ title: String, icon: String? = nil) {
        self.title = title
        self.icon = icon
    }

    public var body: some View {
        HStack(spacing: 6) {
            if let icon {
                Image(systemName: icon)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(SwiftTheme.textSecondary)
            }
            Text(title)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(SwiftTheme.textPrimary)
                .lineLimit(1)
            Image(systemName: "chevron.down")
                .font(.system(size: 10, weight: .semibold))
                .foregroundStyle(SwiftTheme.textSecondary)
        }
        .padding(.horizontal, 13)
        .padding(.vertical, 6.5)
        .background(Capsule().fill(SwiftTheme.surface))
        .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
        .contentShape(Rectangle())
    }
}

public struct NeutralSwitchToggleStyle: ToggleStyle {
    public let showsLabel: Bool
    public let allowsKeyboardFocus: Bool
    public init(showsLabel: Bool = false, allowsKeyboardFocus: Bool = true) {
        self.showsLabel = showsLabel
        self.allowsKeyboardFocus = allowsKeyboardFocus
    }
    public func makeBody(configuration: Configuration) -> some View {
        NeutralSwitchBody(showsLabel: showsLabel, allowsKeyboardFocus: allowsKeyboardFocus, configuration: configuration)
    }
}

private struct NeutralSwitchBody: View {
    let showsLabel: Bool
    let allowsKeyboardFocus: Bool
    let configuration: ToggleStyle.Configuration
    @Environment(\.isEnabled) private var isEnabled

    private var switchContent: some View {
        HStack(spacing: 8) {
            if showsLabel {
                configuration.label
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(SwiftTheme.textPrimary)
            }
            ZStack(alignment: configuration.isOn ? .trailing : .leading) {
                Capsule()
                    .fill(configuration.isOn ? SwiftTheme.controlPrimaryFill : SwiftTheme.switchOffFill)
                    .frame(width: 40, height: 24)
                Circle()
                    .fill(configuration.isOn ? SwiftTheme.switchThumbOnFill : SwiftTheme.switchThumbOffFill)
                    .frame(width: 20, height: 20)
                    .shadow(color: Color.black.opacity(0.14), radius: 1.5, x: 0, y: 0.5)
                    .padding(2)
            }
            .animation(.easeInOut(duration: 0.15), value: configuration.isOn)
        }
        .contentShape(Rectangle())
    }

    var body: some View {
        let stateValue = configuration.isOn ? "on" : "off"
        Group {
            if allowsKeyboardFocus {
                Button { configuration.isOn.toggle() } label: { switchContent }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .contentShape(Rectangle())
                    .accessibilityValue(stateValue)
                    .accessibilityAddTraits(.isToggle)
            } else {
                switchContent
                    .contentShape(Rectangle())
                    .onTapGesture { if isEnabled { configuration.isOn.toggle() } }
                    .accessibilityElement(children: .combine)
                    .accessibilityAddTraits([.isButton, .isToggle])
                    .accessibilityValue(stateValue)
                    .accessibilityAction { if isEnabled { configuration.isOn.toggle() } }
            }
        }
        .opacity(isEnabled ? 1.0 : 0.42)
    }
}

public struct NeutralDisclosureSection<Content: View>: View {
    private let title: String
    @Binding private var isExpanded: Bool
    private let disclosure: AccessibilityID.Disclosure
    private let content: Content

    public init(
        _ title: String,
        isExpanded: Binding<Bool>,
        disclosure: AccessibilityID.Disclosure,
        @ViewBuilder content: () -> Content
    ) {
        self.title = title
        self._isExpanded = isExpanded
        self.disclosure = disclosure
        self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button {
                isExpanded.toggle()
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(SwiftTheme.textSecondary)
                        .rotationEffect(.degrees(isExpanded ? 90 : 0))
                        .frame(width: 12, height: 12)
                    Text(title)
                        .font(.system(size: 14, weight: .medium))
                        .foregroundStyle(SwiftTheme.textPrimary)
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier(AccessibilityID.disclosure(disclosure))
            .accessibilityValue(isExpanded ? "expanded" : "collapsed")

            if isExpanded {
                content
            }
        }
    }
}

public struct NeutralTrackSlider: View {
    @Binding public var value: Double
    public let range: ClosedRange<Double>
    public let step: Double
    public let trackWidth: CGFloat
    public let showsPercentage: Bool
    public let onEditingChanged: ((Bool) -> Void)?
    @Environment(\.isEnabled) private var isEnabled
    @State private var isDragging = false

    public init(
        value: Binding<Double>,
        in range: ClosedRange<Double> = 0...100,
        step: Double? = nil,
        trackWidth: CGFloat = 156,
        showsPercentage: Bool = true,
        onEditingChanged: ((Bool) -> Void)? = nil
    ) {
        self._value = value
        self.range = range
        self.step = Self.resolvedStep(for: range, explicitStep: step)
        self.trackWidth = trackWidth
        self.showsPercentage = showsPercentage
        self.onEditingChanged = onEditingChanged
    }

    nonisolated public static func resolvedStep(for range: ClosedRange<Double>, explicitStep: Double?) -> Double {
        if let explicitStep, explicitStep.isFinite, explicitStep > 0 {
            return explicitStep
        }
        let span = range.upperBound - range.lowerBound
        return span <= 2.0 ? 0.01 : 1.0
    }

    nonisolated public static func steppedValue(from current: Double, delta: Double, in range: ClosedRange<Double>) -> Double {
        let clampedCurrent = min(max(current, range.lowerBound), range.upperBound)
        let candidate = clampedCurrent + delta
        if candidate >= range.upperBound {
            return range.upperBound
        }
        if candidate <= range.lowerBound {
            return range.lowerBound
        }
        let stepMag = abs(delta)
        guard stepMag.isFinite, stepMag > 0 else { return candidate }
        let steps = ((candidate - range.lowerBound) / stepMag).rounded()
        let snapped = min(max(range.lowerBound + steps * stepMag, range.lowerBound), range.upperBound)
        let precision = 1_000_000_000.0
        let cleaned = (snapped * precision).rounded() / precision
        return min(max(cleaned, range.lowerBound), range.upperBound)
    }

    nonisolated public static func formattedAccessibilityValue(
        _ value: Double,
        in range: ClosedRange<Double>,
        step: Double,
        showsPercentage: Bool
    ) -> String {
        let clamped = min(max(value, range.lowerBound), range.upperBound)
        if showsPercentage {
            return "\(Int(clamped.rounded()))%"
        }
        if step >= 1.0 && step.rounded() == step {
            return "\(Int(clamped.rounded()))"
        }
        return String(format: "%.2f", clamped)
    }

    private var normalized: CGFloat {
        let span = max(0.0001, range.upperBound - range.lowerBound)
        let clamped = min(max(value, range.lowerBound), range.upperBound)
        return CGFloat((clamped - range.lowerBound) / span)
    }

    private var formattedValue: String {
        Self.formattedAccessibilityValue(value, in: range, step: step, showsPercentage: showsPercentage)
    }

    public var body: some View {
        HStack(spacing: 12) {
            GeometryReader { geo in
                let width = max(1, geo.size.width)
                let thumbSize: CGFloat = 18
                let usable = max(0, width - thumbSize)
                let thumbX = usable * normalized

                ZStack(alignment: .leading) {
                    Capsule().fill(SwiftTheme.mutedSurface).frame(height: 3)
                    Capsule().fill(SwiftTheme.controlPrimaryFill).frame(width: thumbX + thumbSize * 0.5, height: 3)
                    Circle().fill(SwiftTheme.controlPrimaryFill).frame(width: thumbSize, height: thumbSize).offset(x: thumbX)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                .contentShape(Rectangle())
                .gesture(
                    DragGesture(minimumDistance: 0)
                        .onChanged { drag in
                            guard isEnabled else { return }
                            if !isDragging {
                                isDragging = true
                                onEditingChanged?(true)
                            }
                            let fraction = min(max((drag.location.x - thumbSize * 0.5) / max(1, usable), 0), 1)
                            value = range.lowerBound + Double(fraction) * (range.upperBound - range.lowerBound)
                        }
                        .onEnded { _ in
                            if isDragging {
                                isDragging = false
                                onEditingChanged?(false)
                            }
                        }
                )
            }
            .frame(width: trackWidth, height: 22)

            if showsPercentage {
                Text("\(Int(value.rounded()))%")
                    .font(.system(size: 13, weight: .regular).monospacedDigit())
                    .foregroundStyle(SwiftTheme.textSecondary)
                    .frame(width: 40, alignment: .trailing)
            }
        }
        .opacity(isEnabled ? 1.0 : 0.40)
        .accessibilityElement(children: .ignore)
        .accessibilityRepresentation {
            let safeUpper = max(range.upperBound, range.lowerBound + max(step, 0.01))
            Slider(
                value: Binding(
                    get: { min(max(value, range.lowerBound), safeUpper) },
                    set: { newValue in
                        guard isEnabled else { return }
                        value = min(max(newValue, range.lowerBound), range.upperBound)
                    }
                ),
                in: range.lowerBound...safeUpper,
                step: step,
                onEditingChanged: { editing in
                    onEditingChanged?(editing)
                }
            )
            .accessibilityValue(formattedValue)
            .accessibilityAdjustableAction { direction in
                guard isEnabled else { return }
                onEditingChanged?(true)
                switch direction {
                case .increment:
                    value = Self.steppedValue(from: value, delta: step, in: range)
                case .decrement:
                    value = Self.steppedValue(from: value, delta: -step, in: range)
                @unknown default:
                    break
                }
                onEditingChanged?(false)
            }
        }
    }
}

public struct SettingsSectionHeader<Trailing: View>: View {
    public let title: String
    @ViewBuilder public let trailing: () -> Trailing

    public init(_ title: String, @ViewBuilder trailing: @escaping () -> Trailing) {
        self.title = title
        self.trailing = trailing
    }

    public var body: some View {
        HStack(alignment: .center, spacing: 12) {
            Text(title).font(SwiftTheme.sectionHeader).foregroundStyle(SwiftTheme.textPrimary)
            Spacer(minLength: 8)
            trailing()
        }
    }
}

public extension SettingsSectionHeader where Trailing == EmptyView {
    init(_ title: String) { self.init(title) { EmptyView() } }
}

public struct SettingsCard<Content: View>: View {
    @ViewBuilder public let content: () -> Content
    public init(@ViewBuilder content: @escaping () -> Content) { self.content = content }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) { content() }
            .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(SwiftTheme.surface))
            .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
    }
}

public struct SettingsRow<Trailing: View>: View {
    public let title: String
    public let subtitle: String?
    public let showsDivider: Bool
    @ViewBuilder public let trailing: () -> Trailing

    public init(_ title: String, subtitle: String? = nil, showsDivider: Bool = false, @ViewBuilder trailing: @escaping () -> Trailing) {
        self.title = title
        self.subtitle = subtitle
        self.showsDivider = showsDivider
        self.trailing = trailing
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .center, spacing: 16) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(.system(size: 14, weight: .medium))
                        .foregroundStyle(SwiftTheme.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    if let subtitle, !subtitle.isEmpty {
                        Text(subtitle)
                            .font(.system(size: 13, weight: .regular))
                            .foregroundStyle(SwiftTheme.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 16)
                trailing()
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 14)

            if showsDivider {
                Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1).padding(.horizontal, 20)
            }
        }
    }
}

public extension SettingsRow where Trailing == EmptyView {
    init(_ title: String, subtitle: String? = nil, showsDivider: Bool = false) {
        self.init(title, subtitle: subtitle, showsDivider: showsDivider) { EmptyView() }
    }
}

public struct PopoverActionRow: View {
    public let icon: String
    public let title: String
    public let shortcut: String?
    public let action: () -> Void
    @State private var isHovered = false

    public init(icon: String, title: String, shortcut: String? = nil, action: @escaping () -> Void) {
        self.icon = icon
        self.title = title
        self.shortcut = shortcut
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.system(size: 13.5, weight: .regular))
                    .foregroundStyle(SwiftTheme.textSecondary)
                    .frame(width: 18, alignment: .center)
                Text(title)
                    .font(.system(size: 13, weight: .regular))
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer(minLength: 8)
                if let shortcut, !shortcut.isEmpty {
                    Text(shortcut)
                        .font(.system(size: 12, weight: .regular, design: .monospaced))
                        .foregroundStyle(SwiftTheme.textMuted)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(isHovered ? SwiftTheme.controlHoverFill : Color.clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .onHover { isHovered = $0 }
    }
}

public struct AgentBadge: View {
    @MainActor private static var iconCache: [String: NSImage?] = [:]
    public let name: String
    public var size: CGFloat = 28

    public init(name: String, size: CGFloat = 28) {
        self.name = name
        self.size = size
    }

    @MainActor
    private static func cachedIcon(for bundleID: String) -> NSImage? {
        if bundleID == DesktopAgent.otherAppsWildcardBundleID { return nil }
        if let existing = iconCache[bundleID] { return existing }
        let resolved: NSImage? = DesktopAgent.cachedAppURL(for: bundleID).map { NSWorkspace.shared.icon(forFile: $0.path) }
        iconCache[bundleID] = resolved
        return resolved
    }

    public var body: some View {
        Group {
            if let agent = DesktopAgent.named(name), let icon = Self.cachedIcon(for: agent.bundleID) {
                Image(nsImage: icon).resizable().interpolation(.high)
            } else {
                Image(systemName: DesktopAgent.named(name)?.symbol ?? "square.stack")
                    .resizable()
                    .scaledToFit()
                    .padding(5)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}
