import AppKit
import Observation

extension NSView {
    @discardableResult
    func identified(_ id: String) -> Self {
        if !(self is NSControl) {
            setAccessibilityElement(true)
            setAccessibilityRole(.group)
        }
        setAccessibilityIdentifier(id)
        return self
    }

    func withAccessibilityValue(_ value: String) -> Self {
        setAccessibilityValue(value)
        return self
    }

    func insetBy(_ amount: CGFloat) -> FormStack {
        FormStack([self], inset: amount)
    }

    func invalidateForm() {
        var ancestor: NSView? = self
        while let view = ancestor {
            view.needsLayout = true
            ancestor = view.superview
        }
    }
}

@resultBuilder
enum FormContents {
    static func buildExpression(_ view: NSView) -> [NSView] { [view] }
    static func buildBlock(_ parts: [NSView]...) -> [NSView] { parts.flatMap { $0 } }
    static func buildOptional(_ views: [NSView]?) -> [NSView] { views ?? [] }
    static func buildEither(first: [NSView]) -> [NSView] { first }
    static func buildEither(second: [NSView]) -> [NSView] { second }
    static func buildArray(_ parts: [[NSView]]) -> [NSView] { parts.flatMap { $0 } }
}

// Use the same width proposal for fitting and placement, including multiline
// labels in scroll documents and rows whose trailing controls must stay compact.
@MainActor
func measure(_ view: NSView, width: CGFloat) -> NSSize {
    if let stack = view as? FormStack { return stack.measure(width) }
    if let label = view as? NSTextField, label.maximumNumberOfLines != 1, !label.isEditable,
        let cell = label.cell
    {
        let size = cell.cellSize(forBounds: NSRect(x: 0, y: 0, width: max(1, width), height: 100000))
        return NSSize(width: min(width, ceil(size.width) + 5), height: ceil(size.height))
    }
    var size = view.intrinsicContentSize
    if view is NSTextField { size.width += 5 }
    if size.width < 0 || size.height < 0 { size = view.fittingSize }
    return NSSize(width: min(width, max(0, size.width)), height: max(0, size.height))
}

class FormStack: NSView {
    var horizontal = false
    var stretch: Int?
    var spacing: CGFloat
    var inset: CGFloat
    var preferredWidth: CGFloat?
    var fill: NSColor?
    var radius: CGFloat = 12
    var divider = false
    var equalWidths = false

    init(_ views: [NSView] = [], spacing: CGFloat = 8, inset: CGFloat = 0) {
        self.spacing = spacing
        self.inset = inset
        super.init(frame: .zero)
        views.forEach { addSubview($0) }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }
    override var fittingSize: NSSize {
        measure(preferredWidth ?? (bounds.width > 0 ? bounds.width : 680))
    }

    func measure(_ width: CGFloat) -> NSSize {
        arrange(width: width, place: false)
    }

    override func didAddSubview(_ subview: NSView) {
        super.didAddSubview(subview)
        // A replacement can have the same measured size as the old content.
        // In that case the parent won't resize this stack to trigger layout.
        needsLayout = true
    }

    override func layout() {
        super.layout()
        _ = arrange(width: bounds.width, place: true)
    }

    private func arrange(width available: CGFloat, place: Bool) -> NSSize {
        let width = max(1, min(preferredWidth ?? available, available))
        let inner = max(1, width - inset * 2)
        let children = subviews.filter { !$0.isHidden }
        let gap = CGFloat(max(0, children.count - 1)) * spacing
        var sizes = children.map { MicroInputUI.measure($0, width: inner) }
        var stacked = !horizontal
        if horizontal, !children.isEmpty {
            if equalWidths {
                let cellWidth = max(1, (inner - gap) / CGFloat(children.count))
                for i in children.indices {
                    sizes[i] = MicroInputUI.measure(children[i], width: cellWidth)
                    sizes[i].width = cellWidth
                }
            } else if let i = stretch, sizes.indices.contains(i) {
                let room = inner - gap - sizes.indices.filter { $0 != i }.reduce(0) { $0 + sizes[$1].width }
                if room >= min(86, sizes[i].width) {
                    sizes[i] = MicroInputUI.measure(children[i], width: room)
                    sizes[i].width = room
                } else {
                    stacked = true
                }
            } else if sizes.reduce(gap, { $0 + $1.width }) > inner {
                stacked = true
            }
        }
        let height = 2 * inset + (stacked ? sizes.reduce(gap) { $0 + $1.height } : sizes.map(\.height).max() ?? 0)
        if place {
            let origin = floor((available - width) / 2)
            var offset = inset
            for (child, size) in zip(children, sizes) {
                let rect =
                    stacked
                    ? NSRect(x: origin + inset, y: offset, width: inner, height: size.height)
                    : NSRect(x: origin + offset, y: floor((height - size.height) / 2), width: size.width, height: size.height)
                if child.frame != rect { child.frame = rect }
                offset += (stacked ? size.height : size.width) + spacing
            }
        }
        let natural = stacked ? (sizes.map(\.width).max() ?? 0) : sizes.reduce(gap) { $0 + $1.width }
        return NSSize(
            width: preferredWidth != nil || stretch != nil || equalWidths ? width : min(width, natural + 2 * inset),
            height: height)
    }

    override func draw(_ dirtyRect: NSRect) {
        if let fill {
            UITheme.drawCard(
                in: bounds, radius: radius, fill: fill, border: radius == 0 ? .clear : UITheme.hairlineBorder)
        }
        if divider {
            UITheme.rowDivider.setFill()
            NSRect(x: 12, y: bounds.height - 1, width: max(0, bounds.width - 24), height: 1).fill()
        }
    }
}

@MainActor func column(spacing: CGFloat = 10, @FormContents _ content: () -> [NSView]) -> FormStack {
    FormStack(content(), spacing: spacing)
}

@MainActor func row(_ views: [NSView], stretch: Int? = nil, spacing: CGFloat = 8, equal: Bool = false) -> FormStack {
    let stack = FormStack(views, spacing: spacing)
    stack.horizontal = true
    stack.stretch = stretch
    stack.equalWidths = equal
    return stack
}

@MainActor func settingsCard(@FormContents _ content: () -> [NSView]) -> FormStack {
    let stack = FormStack(content(), spacing: 0, inset: 4)
    stack.fill = UITheme.surface
    return stack
}

@MainActor func sectionTitle(_ title: String) -> NSTextField {
    UITheme.label(title, font: UITheme.sectionHeader)
}

@MainActor func caption(_ text: String) -> NSTextField {
    UITheme.label(text, font: UITheme.caption, color: UITheme.textSecondary, lines: 0)
}

@MainActor func settingsRow(
    _ title: String, subtitle: String? = nil, showsDivider: Bool = false,
    trailing: () -> NSView? = { nil }
) -> FormStack {
    let labels = column(spacing: 4) {
        UITheme.label(title, font: UITheme.bodyMedium, lines: 0)
        if let subtitle, !subtitle.isEmpty { caption(subtitle) }
    }
    let control = trailing()
    if let control = control as? NSControl, control.accessibilityLabel()?.isEmpty != false {
        control.setAccessibilityLabel(title)
    }
    let stack = row([labels, control].compactMap { $0 }, stretch: 0, spacing: 14)
    stack.inset = 12
    stack.divider = showsDivider
    return stack
}

final class FormScrollView: NSScrollView {
    var viewportHeight: CGFloat = 400
    init(_ content: NSView) {
        super.init(frame: .zero)
        drawsBackground = false
        hasVerticalScroller = true
        autohidesScrollers = true
        documentView = content
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override var intrinsicContentSize: NSSize { NSSize(width: 600, height: viewportHeight) }
    override func layout() {
        super.layout()
        guard let documentView, contentSize.width > 0 else { return }
        let width = contentSize.width
        let height = measure(documentView, width: width).height
        let rect = NSRect(x: 0, y: 0, width: width, height: height)
        if documentView.frame != rect { documentView.frame = rect }
    }
}

// Observation invalidates before the write. Coalesce related slice changes on
// the main queue and keep the enclosing scroll view and its position intact.
final class LiveSection: FormStack {
    private let build: () -> NSView
    private let defersWhileEditing: Bool
    var onResize: (() -> Void)?
    init(defersWhileEditing: Bool = true, _ build: @escaping () -> NSView) {
        self.defersWhileEditing = defersWhileEditing
        self.build = build
        super.init()
        refresh()
    }
    private func refresh() {
        // Observation is one-shot. While AppKit owns the field editor, wait
        // for the edit to finish, then read the latest projection once.
        if defersWhileEditing, let editor = window?.firstResponder as? NSTextView,
            let owner = editor.delegate as? NSView, let field = owner as? InputField,
            field.currentEditor() === editor, field.isDescendant(of: self) {
            field.pendingRefresh = { [weak self] in self?.refresh() }
            return
        }
        let content = withObservationTracking {
            build()
        } onChange: { [weak self] in
            DispatchQueue.main.async { [weak self] in self?.refresh() }
        }
        if subviews.first !== content { subviews = [content] }
        invalidateForm()
        onResize?()
    }
}

class ActionButton: NSButton {
    var perform: () -> Void
    var keycap: CodexKeycapId?
    var valueText: String?
    var titleLeadingInset: CGFloat = 0
    var minimumWidth: CGFloat = 28
    var buttonHeight: CGFloat = 32
    var selected = false { didSet { needsDisplay = true } }
    var plain = false
    private var hovered = false
    private var tracking: NSTrackingArea?

    init(
        _ title: String, _ id: String? = nil, symbol: String? = nil, enabled: Bool = true,
        selected: Bool = false, action: @escaping () -> Void
    ) {
        perform = action
        super.init(frame: .zero)
        self.title = title
        self.selected = selected
        isBordered = false
        isEnabled = enabled
        font = UITheme.captionMedium
        lineBreakMode = .byTruncatingTail
        target = self
        self.action = #selector(invoke)
        if let id { setAccessibilityIdentifier(id) }
        if let symbol {
            image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
            imagePosition = title.isEmpty ? .imageOnly : .imageLeading
        }
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    @objc private func invoke() { perform() }
    override func hitTest(_ point: NSPoint) -> NSView? {
        super.hitTest(point) == nil ? nil : self
    }
    override func accessibilityValue() -> Any? { valueText ?? super.accessibilityValue() }
    override var intrinsicContentSize: NSSize {
        NSSize(
            width: max(
                minimumWidth,
                ceil(title.size(withAttributes: [.font: font ?? UITheme.caption]).width) + 22 + titleLeadingInset
                    + (image == nil ? 0 : 20)),
            height: buttonHeight)
    }
    override var fittingSize: NSSize { intrinsicContentSize }
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(
            rect: .zero, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self,
            userInfo: nil)
        addTrackingArea(area)
        tracking = area
    }
    override func mouseEntered(with event: NSEvent) {
        hovered = true
        needsDisplay = true
    }
    override func mouseExited(with event: NSEvent) {
        hovered = false
        needsDisplay = true
    }
    override func draw(_ dirtyRect: NSRect) {
        let active = selected && isEnabled
        let fill =
            active
            ? UITheme.controlPrimaryFill
            : (isHighlighted || hovered && isEnabled
                ? UITheme.controlHoverFill : plain ? .clear : UITheme.subtleSurface)
        UITheme.drawCard(in: bounds, radius: 8, fill: fill, border: plain ? .clear : UITheme.hairlineBorder)
        let color = isEnabled ? (active ? UITheme.controlPrimaryText : UITheme.textPrimary) : UITheme.textMuted
        let style = NSMutableParagraphStyle()
        style.alignment = alignment == .left ? .left : .center
        style.lineBreakMode = .byTruncatingTail
        let text = NSAttributedString(
            string: title,
            attributes: [.font: font ?? UITheme.captionMedium, .foregroundColor: color, .paragraphStyle: style])
        var rect = bounds.insetBy(dx: 8, dy: 0)
        rect.origin.x += titleLeadingInset
        rect.size.width -= titleLeadingInset
        if let image {
            let x = title.isEmpty ? bounds.midX - 8 : rect.minX
            let symbol = image.withSymbolConfiguration(.init(paletteColors: [color])) ?? image
            symbol.draw(
                in: NSRect(x: x, y: bounds.midY - 8, width: 16, height: 16), from: .zero, operation: .sourceOver,
                fraction: 1, respectFlipped: true, hints: nil)
            rect.origin.x += 20
            rect.size.width -= 20
        }
        rect.origin.y = floor((bounds.height - text.size().height) / 2)
        if let keycap {
            CodexKeycapGlyphView.draw(keycap, in: NSRect(x: bounds.midX - 9, y: 6, width: 18, height: 18), color: color)
            rect.origin.y += 11
        }
        if rect.width > 0 { text.draw(in: rect) }
    }
}

final class CheckButton: NSButton {
    let change: (Bool) -> Void
    let focusable: Bool
    init(_ title: String = "", on: Bool, focusable: Bool = true, enabled: Bool = true, change: @escaping (Bool) -> Void)
    {
        self.change = change
        self.focusable = focusable
        super.init(frame: .zero)
        self.title = title
        setButtonType(.switch)
        state = on ? .on : .off
        isEnabled = enabled
        target = self
        action = #selector(toggle)
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override var acceptsFirstResponder: Bool { focusable && super.acceptsFirstResponder }
    override var canBecomeKeyView: Bool { focusable && super.canBecomeKeyView }
    @objc private func toggle() { change(state == .on) }
}

// Finish the AX press before installing new accessible children. Constructing
// nested native controls synchronously can reenter the current AX request.
private final class DisclosureButton: ActionButton {
    override func accessibilityPerformPress() -> Bool {
        guard isEnabled else { return false }
        DispatchQueue.main.async { [weak self] in self?.perform() }
        return true
    }
}

final class DisclosureSection: FormStack {
    init(
        _ title: String, id: String, expanded: Bool = false, changed: @escaping (Bool) -> Void = { _ in },
        content: @escaping () -> NSView
    ) {
        super.init()
        let button = DisclosureButton(title, id) {}
        button.alignment = .left
        button.plain = true
        var open = expanded
        func update(_ button: ActionButton) {
            button.title = (open ? "▾  " : "▸  ") + title
            button.valueText = open ? "expanded" : "collapsed"
        }
        update(button)
        addSubview(button)
        if open { addSubview(content()) }
        button.perform = { [weak self, weak button] in
            guard let self, let button else { return }
            open.toggle()
            update(button)
            self.subviews = open ? [button, content()] : [button]
            self.invalidateForm()
            changed(open)
        }
    }
}

final class InputField: NSTextField, NSTextFieldDelegate {
    var submit: (() -> Void)?
    var commit: ((String) -> String)?
    var pendingRefresh: (() -> Void)?
    func control(_ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        guard commandSelector == #selector(NSResponder.insertNewline(_:)), let submit else { return false }
        submit()
        return true
    }
    private let change: (String) -> Void
    init(_ placeholder: String, text: String, id: String, change: @escaping (String) -> Void = { _ in }) {
        self.change = change
        super.init(frame: .zero)
        placeholderString = placeholder
        stringValue = text
        bezelStyle = .roundedBezel
        delegate = self
        identifier = NSUserInterfaceItemIdentifier(id)
        setAccessibilityIdentifier(id)
        setAccessibilityLabel(placeholder)
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override var intrinsicContentSize: NSSize { NSSize(width: 180, height: 26) }
    func controlTextDidChange(_ obj: Notification) {
        if (currentEditor() as? NSTextView)?.hasMarkedText() == true { return }
        change(stringValue)
    }

    func controlTextDidEndEditing(_ obj: Notification) {
        if let commit { stringValue = commit(stringValue) }
        if let refresh = pendingRefresh {
            pendingRefresh = nil
            DispatchQueue.main.async { refresh() }
        }
    }
}

final class DropdownMenuCardView<Value: Hashable>: FormStack {
    let onSelect: (Value) -> Void
    init(
        options: [SelectOption<Value>], selectedValue: Value, minWidth: CGFloat = 176, hostedInPanel: Bool = false,
        onSelect: @escaping (Value) -> Void
    ) {
        self.onSelect = onSelect
        super.init()
        let hasSubtitles = options.contains { $0.subtitle?.isEmpty == false }
        let width = hasSubtitles ? 280 : min(max(minWidth, 176), 260)
        let list = FormStack([], spacing: 2, inset: 6)
        list.fill = UITheme.surface
        list.identified(AccessibilityID.dropdownMenu)
        for (index, option) in options.enumerated() {
            let button = ActionButton(
                option.title, AccessibilityID.dropdownOption(value: String(describing: option.value), index: index),
                selected: option.value == selectedValue
            ) { onSelect(option.value) }
            button.setAccessibilitySelected(button.selected)
            button.plain = true
            button.alignment = .left
            if let subtitle = option.subtitle, !subtitle.isEmpty {
                let detail = caption(subtitle)
                let height = MicroInputUI.measure(detail, width: width - 36).height
                button.buttonHeight = 38 + height
                button.title = ""
                let lines = column(spacing: 2) {
                    UITheme.label(option.title, font: UITheme.bodyMedium)
                    detail
                }
                if button.selected {
                    for case let field as NSTextField in lines.subviews { field.textColor = UITheme.controlPrimaryText }
                }
                lines.frame = NSRect(x: 10, y: 8, width: width - 36, height: height + 22)
                button.addSubview(lines)
                button.setAccessibilityLabel(option.title)
                button.setAccessibilityHelp(subtitle)
            }
            list.addSubview(button)
        }
        let height = list.measure(width).height
        if height > 340 {
            let scroll = FormScrollView(list)
            scroll.viewportHeight = 340
            addSubview(scroll)
        } else {
            addSubview(list)
        }
        inset = hostedInPanel ? DropdownPanelController.horizontalInset : 0
        preferredWidth = width + 2 * inset
    }
}

final class SelectDropdown<Value: Hashable>: ActionButton {
    private let panel = DropdownPanelController()
    init(
        options: [SelectOption<Value>], selection: Value, overrideLabel: String? = nil, minTriggerWidth: CGFloat = 0,
        onSelect: @escaping (Value) -> Void
    ) {
        var selectedValue = selection
        let label = overrideLabel ?? options.first { $0.value == selection }?.title ?? String(describing: selection)
        super.init(label + "  ▾", enabled: !options.isEmpty) {}
        valueText = label
        minimumWidth = minTriggerWidth
        setAccessibilityRole(.popUpButton)
        perform = { [weak self] in
            guard let self else { return }
            let card = DropdownMenuCardView(
                options: options, selectedValue: selectedValue, minWidth: self.bounds.width, hostedInPanel: true
            ) { [weak self] value in
                self?.panel.close()
                if let option = options.first(where: { $0.value == value }) {
                    selectedValue = value
                    self?.title = option.title + "  ▾"
                    self?.valueText = option.title
                    self?.invalidateForm()
                }
                onSelect(value)
            }
            self.panel.present(from: self, content: card)
        }
    }
    override var intrinsicContentSize: NSSize { NSSize(width: min(230, super.intrinsicContentSize.width), height: 32) }
    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil { panel.close() }
        super.viewWillMove(toWindow: newWindow)
    }
}

final class NeutralTrackSlider: NSSlider {
    private let range: ClosedRange<Double>
    private let step: Double
    private let trackWidth: CGFloat
    private let showsPercentage: Bool
    private let editing: ((Bool) -> Void)?
    private let change: (Double) -> Void
    private var dragging = false
    init(
        value: Double, in range: ClosedRange<Double> = 0...100, step: Double? = nil, trackWidth: CGFloat = 156,
        showsPercentage: Bool = true, onEditingChanged: ((Bool) -> Void)? = nil, onChange: @escaping (Double) -> Void
    ) {
        self.range = range
        self.step = Self.resolvedStep(for: range, explicitStep: step)
        self.trackWidth = trackWidth
        self.showsPercentage = showsPercentage
        editing = onEditingChanged
        change = onChange
        super.init(frame: .zero)
        minValue = range.lowerBound
        maxValue = range.upperBound
        doubleValue = value
        isContinuous = true
        target = self
        action = #selector(commit)
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    override var intrinsicContentSize: NSSize { NSSize(width: trackWidth, height: 24) }
    override func mouseDown(with event: NSEvent) {
        guard isEnabled else { return }
        dragging = true
        editing?(true)
        super.mouseDown(with: event)
        dragging = false
        editing?(false)
    }
    @objc private func commit() {
        if !dragging { editing?(true) }
        doubleValue = min(maxValue, minValue + ((doubleValue - minValue) / step).rounded() * step)
        change(doubleValue)
        if !dragging { editing?(false) }
    }
    private func advance(_ delta: Double) -> Bool {
        guard isEnabled else { return false }
        doubleValue = Self.steppedValue(from: doubleValue, delta: delta, in: range)
        commit()
        return true
    }
    override func accessibilityPerformIncrement() -> Bool { advance(step) }
    override func accessibilityPerformDecrement() -> Bool { advance(-step) }
    override func accessibilityValueDescription() -> String? {
        Self.formattedAccessibilityValue(doubleValue, in: range, step: step, showsPercentage: showsPercentage)
    }
    nonisolated public static func resolvedStep(for range: ClosedRange<Double>, explicitStep: Double?) -> Double {
        if let explicitStep, explicitStep.isFinite, explicitStep > 0 {
            return explicitStep
        }
        let span = range.upperBound - range.lowerBound
        return span <= 2.0 ? 0.01 : 1.0
    }

    nonisolated public static func steppedValue(from current: Double, delta: Double, in range: ClosedRange<Double>)
        -> Double
    {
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
}
