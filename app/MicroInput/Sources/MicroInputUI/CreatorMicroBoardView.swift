import AppKit
import Observation

final class CreatorMicroBoardView: NSView {
    private let store: CoreStore
    var agentKind: AgentProfileKind {
        didSet { if oldValue != agentKind { render() } }
    }

    private let chassis = UITheme.card(radius: UITheme.Radius.chassisOuter, border: UITheme.strongBorder)
    private let encoder = BoardButton()
    private let joystick = BoardButton()
    private let keys = (0...12).map { _ in BoardButton() }
    private let status = BoardStatusView()
    private let labels = BoardButton()
    private let options = BoardButton()
    private static let jumpPreference = "mi.jumpDirectlyOnGlowingSlotTap"
    private var jumpOnTap: Bool {
        get { UserDefaults.standard.object(forKey: Self.jumpPreference) as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: Self.jumpPreference) }
    }

    init(store: CoreStore, agentKind: AgentProfileKind) {
        self.store = store
        self.agentKind = agentKind
        super.init(frame: .zero)
        addSubview(chassis)
        addSubview(labels)
        addSubview(options)
        chassis.setAccessibilityElement(true)
        chassis.setAccessibilityRole(.group)
        chassis.setAccessibilityIdentifier(AccessibilityID.boardChassis)
        encoder.setAccessibilityIdentifier(AccessibilityID.boardEncoder)
        joystick.setAccessibilityIdentifier(AccessibilityID.boardJoystick)
        status.setAccessibilityElement(true)
        status.setAccessibilityRole(.staticText)
        status.setAccessibilityIdentifier(AccessibilityID.boardStatusIndicatorCluster)
        labels.setAccessibilityIdentifier(AccessibilityID.boardShowLabels)
        labels.setAccessibilityRole(.checkBox)
        options.setAccessibilityIdentifier(AccessibilityID.boardLayoutOptions)
        options.setAccessibilityRole(.menuButton)
        for (index, key) in keys.enumerated() {
            key.tag = index
            key.setAccessibilityIdentifier(AccessibilityID.boardKey(index))
            key.action = #selector(selectKey(_:))
        }
        for control in keys + [encoder, joystick, labels, options] {
            control.target = self
        }
        encoder.action = #selector(selectEncoder)
        joystick.action = #selector(selectJoystick)
        labels.action = #selector(toggleLabels)
        options.action = #selector(openOptions)
        let rows: [[NSView]] = [
            [encoder, keys[0], keys[1], joystick],
            Array(keys[2...5]), Array(keys[6...9]),
            [status, keys[10], keys[11], keys[12]]
        ]
        for (row, cells) in rows.enumerated() {
            for (column, cell) in cells.enumerated() {
                chassis.addSubview(cell)
                cell.frame = NSRect(x: 12 + column * 76, y: 12 + row * 76, width: 68, height: 68)
            }
        }
        observeProjection()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: 360, height: 420) }

    override func draw(_ dirtyRect: NSRect) {
        UITheme.drawCard(in: bounds, radius: UITheme.Radius.panelOuter,
                         fill: UITheme.subtleSurface, border: UITheme.hairlineBorder)
    }

    override func layout() {
        super.layout()
        let top = floor((bounds.height - 320 - 14 - 32) / 2)
        chassis.frame = NSRect(x: floor(bounds.midX - 160), y: top, width: 320, height: 320)
        let barY = chassis.frame.maxY + 14
        let menuWidth = options.title.size(withAttributes: [.font: UITheme.captionMedium]).width.rounded(.up) + 60
        options.frame = NSRect(x: bounds.maxX - 20 - menuWidth, y: barY, width: menuWidth, height: 32)
        let labelWidth = labels.title.size(withAttributes: [.font: UITheme.captionMedium]).width.rounded(.up) + 52
        labels.frame = NSRect(x: 20, y: barY, width: min(labelWidth, max(0, options.frame.minX - 28)), height: 32)
    }

    // Observation fires on willSet. Read the finished projection once on the next
    // main-queue turn, including any other slices committed by the same command.
    private func observeProjection() {
        withObservationTracking {
            render()
        } onChange: { [weak self] in
            DispatchQueue.main.async { [weak self] in self?.observeProjection() }
        }
    }

    private func render() {
        let canvas = store.canvas
        let sessions = store.sessionStrip
        let locale = store.locale
        let split = canvas.bottomRowLayout == "split"
        keys[11].isHidden = !split
        keys[10].frame.size.width = split ? 68 : 144
        for (index, key) in keys.enumerated() where !key.isHidden {
            let wide = !split && index == 10
            let slot = wide && canvas.selectedLogicalSlot == 11 ? 11 : index
            let cell = canvas.keycapCells.first { $0.primarySlot == index }
            let selected = cell?.isSelected == true || (canvas.selectedLogicalSlot == slot &&
                (wide || canvas.selectedSurface.hasPrefix("Key")))
            let caption = canvas.protectedLock == nil ? cell?.conciseCaption ?? store.tr("空白") : store.tr("原生直通")
            key.setAccessibilityIdentifier(AccessibilityID.boardKey(slot))
            let task = index < 6 && cell?.slotRole == "TaskKey" && agentKind.supportsLiveSessionSlots
            if task {
                let session = sessions.sessionSlots.first { $0.slotIndex == slot }
                let content = SessionKeycapContent(slotIndex: slot, sessionSlot: session,
                                                   showLabels: canvas.showKeycapLabels, locale: locale)
                let title = session.flatMap { $0.title.isEmpty ? nil : $0.title } ?? store.tr("尚未分配会话")
                let detail = session?.statusDetail ?? ""
                let label = locale == .en ? "Session \(slot + 1), \(title), \(content.status)"
                                          : "会话 \(slot + 1)，\(title)，\(content.status)"
                key.configure(.session(content), selected: selected, label: label, value: content.status,
                              help: detail.isEmpty ? title : "\(title)\n\(detail)")
                key.setAccessibilityHelp(detail)
            } else {
                let name = caption.isEmpty ? store.tr("未绑定") : caption
                let label = locale == .en ? "Key \(slot + 1), \(name)" : "按键 \(slot + 1)，\(name)"
                let glyph = CodexKeycapId(rustVariant: cell?.keycapId ?? "Apps")
                key.configure(.key(glyph, canvas.showKeycapLabels ? caption : nil),
                              selected: selected, label: label, value: caption, help: caption)
            }
        }
        updateEncoder(canvas, locale)
        updateJoystick(canvas, locale)
        status.update(canvas, sidebar: store.sidebar, locale: locale)
        labels.title = store.tr("显示键帽文字")
        labels.configure(.toggle(canvas.showKeycapLabels), label: labels.title, value: canvas.showKeycapLabels)
        options.title = store.tr("布局选项")
        options.configure(.menu, label: options.title, value: nil)
        needsLayout = true
    }

    private func updateEncoder(_ c: CanvasSliceModel, _ locale: ResolvedLocale) {
        let selected = c.selectedSurface.hasPrefix("Encoder") || (13...15).contains(c.selectedLogicalSlot)
        let hold = c.encoderHoldLabel
        let tip = ["", "未绑定", "Unbound"].contains(hold) ? "" : (locale == .en ? " · Hold: \(hold)" : " · 长按：\(hold)")
        let help = locale == .en ? "Rotary knob (click to switch CCW / CW / Press / Hold\(tip))"
                                 : "无极金属旋钮（点击切换左旋 / 右旋 / 短按 / 长按配置\(tip)）"
        let badge: String
        let angle: CGFloat
        switch CoreCommand.ControlSurfaceId(rawValue: c.selectedSurface) {
        case .encoderCcw: badge = store.tr("左旋"); angle = -32
        case .encoderCw: badge = store.tr("右旋"); angle = 32
        case .encoderHold: badge = store.tr("长按"); angle = 0
        default: badge = store.tr("短按"); angle = 0
        }
        encoder.configure(.encoder(badge, angle), selected: selected, label: help,
                          value: selected ? c.selectedSurface : "idle", help: help)
    }

    private func updateJoystick(_ c: CanvasSliceModel, _ locale: ResolvedLocale) {
        let selected = c.selectedSurface == "Joystick" || c.joystickIsSelected
        let hardware = c.joystickMode == "mouse" || c.joystickMode == "scroll"
        let label: String
        var offset = CGPoint.zero
        let help: String
        if hardware {
            label = c.joystickMode == "mouse" ? store.tr("鼠标") : store.tr("滚轮")
            help = locale == .en
                ? "Analog stick · \(c.joystickModeLabel) (click to configure; nudge right during Model Picker to adjust reasoning)"
                : "模拟摇杆 · \(c.joystickModeLabel)（点击配置；短按旋钮选模型时按右调力度）"
        } else {
            switch c.selectedJoystickDirection {
            case "West": label = "←"; offset.x = -4
            case "South": label = "↓"; offset.y = 4
            case "East": label = "→"; offset.x = 4
            default: label = "↑"; offset.y = -4
            }
            help = locale == .en ? "8-way stick (click to cycle Up / Left / Down / Right)"
                                 : "8 向摇杆（点击切换上 / 左 / 下 / 右方向配置）"
        }
        joystick.configure(.joystick(selected || hardware ? label : "", selected ? offset : .zero),
                           selected: selected, label: help, value: hardware ? c.joystickMode : c.selectedJoystickDirection,
                           help: help)
    }

    @objc private func selectEncoder() {
        let next: CoreCommand.ControlSurfaceId
        switch CoreCommand.ControlSurfaceId(rawValue: store.canvas.selectedSurface) {
        case .encoderCcw: next = .encoderCw
        case .encoderCw: next = .encoderPress
        case .encoderPress: next = .encoderHold
        default: next = .encoderCcw
        }
        store.send(.canvas(.selectSurface(next)))
    }

    @objc private func selectJoystick() {
        let c = store.canvas
        if c.joystickMode == "mouse" || c.joystickMode == "scroll" {
            store.send(.canvas(.selectSurface(.joystick)))
            return
        }
        var direction = CoreCommand.JoystickDirection8(rawValue: c.selectedJoystickDirection) ?? .north
        if c.joystickIsSelected || c.selectedSurface == "Joystick" {
            switch direction {
            case .north: direction = .west
            case .west: direction = .south
            case .south: direction = .east
            default: direction = .north
            }
        }
        store.send(.canvas(.selectJoystickDirection(direction)))
    }

    @objc private func selectKey(_ sender: NSButton) {
        let index = sender.tag
        let cell = store.canvas.keycapCells.first { $0.primarySlot == index }
        let activate = index < 6 && cell?.slotRole == "TaskKey" && agentKind.supportsLiveSessionSlots &&
            jumpOnTap && store.sessionStrip.sessionSlots.contains { $0.slotIndex == index && $0.status != "Empty" }
        if let cell {
            guard let surface = CoreCommand.ControlSurfaceId(rawValue: cell.surface) else { return }
            store.send(.canvas(.selectSurface(surface)))
        } else {
            let slot = index == 10 && keys[11].isHidden && store.canvas.selectedLogicalSlot == 11 ? 11 : index
            store.send(.canvas(.selectLogicalSlot(UInt32(slot))))
        }
        if activate { store.send(.sessionStrip(.activateSlot(UInt(index)))) }
    }

    @objc private func toggleLabels() {
        store.send(.canvas(.setShowKeycapLabels(!store.canvas.showKeycapLabels)))
    }

    @objc private func openOptions() {
        let menu = layoutMenu()
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: options.bounds.maxY), in: options)
    }

    func layoutMenu() -> NSMenu {
        let menu = NSMenu()
        func add(_ title: String, _ command: CoreCommand) {
            let item = menu.addItem(withTitle: title, action: #selector(runCommand(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = command
        }
        if agentKind.supportsLiveSessionSlots {
            let item = menu.addItem(withTitle: store.tr("点击发光键打开会话"), action: #selector(toggleJump), keyEquivalent: "")
            item.target = self
            item.state = jumpOnTap ? .on : .off
            add(store.tr("上方六键设为会话键"), .sessionStrip(.bindTopSixAsSessionKeys))
        }
        add(store.tr("恢复默认布局"), .sessionStrip(.restoreDefaultLayout))
        menu.addItem(.separator())
        add(store.tr("模型选择（直旋模型 · 按下搜会话）"), .canvas(.applyKnobJoystickPreset(.modelSelectionAndMouse)))
        if agentKind == .antigravity {
            menu.addItem(.separator())
            add(store.tr("旋钮切换会话，摇杆滚动对话"), .canvas(.applyKnobJoystickPreset(.cycleWorkingAndBlueDot)))
            add(store.tr("旋钮滚动项目，摇杆滚动对话"), .canvas(.applyKnobJoystickPreset(.dualScrollProjectsAndChat)))
        } else if agentKind == .codex {
            menu.addItem(.separator())
            add(store.tr("旋钮滚动对话"), .canvas(.applyKnobJoystickPreset(.codexScrollChatAndBottom)))
            add(store.tr("旋钮调整推理档位"), .canvas(.applyKnobJoystickPreset(.codexReasoningEffortAndSpeed)))
        }
        menu.addItem(.separator())
        add(store.tr("摇杆鼠标 + 旋钮滚轮"), .canvas(.applyKnobJoystickPreset(.mousePointerAndScroll)))
        let slots = store.sessionStrip.sessionSlots
        if !slots.isEmpty {
            menu.addItem(.separator())
            for slot in slots {
                guard let index = UInt(exactly: slot.slotIndex) else { continue }
                let fallback = store.locale == .en ? "Session \(index + 1)" : "会话 \(index + 1)"
                add(slot.title.isEmpty ? fallback : slot.title, .sessionStrip(.activateSlot(index)))
            }
            add(store.tr("全部标为已读"), .sessionStrip(.acknowledgeAllCompleted))
        }
        return menu
    }

    @objc private func runCommand(_ item: NSMenuItem) {
        if let command = item.representedObject as? CoreCommand { store.send(command) }
    }

    @objc private func toggleJump() { jumpOnTap.toggle() }
}

struct SessionKeycapContent: Equatable {
    let slotIndex: Int
    let sessionSlot: SessionSlotModel?
    let showLabels: Bool
    var locale: ResolvedLocale = .zhHans

    var status: String { Self.label(for: sessionSlot, locale: locale) }

    nonisolated static func label(for slot: SessionSlotModel?, locale: ResolvedLocale = .zhHans) -> String {
        guard let slot else { return L10n.tr("未分配", locale) }
        if slot.title.isEmpty && !slot.hasAssignedPlace { return L10n.tr("未分配", locale) }
        switch slot.kind {
        case "Working": return L10n.tr("进行中", locale)
        case "BlueDotCompleted": return L10n.tr("已完成", locale)
        case "NeedsAttention": return L10n.tr("待回应", locale)
        case "Error": return L10n.tr("执行异常", locale)
        case "Idle": return L10n.tr("就绪", locale)
        default: return L10n.tr("状态未知", locale)
        }
    }

    private var statusFont: NSFont {
        let width = status.size(withAttributes: [.font: UITheme.caption]).width
        guard width > 61 else { return UITheme.caption }
        return .systemFont(ofSize: max(10, floor(UITheme.caption.pointSize * 61 / width)))
    }

    var fittingSize: NSSize {
        let number = "\(slotIndex + 1)".size(withAttributes: [.font: UITheme.heading])
        guard showLabels else { return number }
        let label = status.size(withAttributes: [.font: statusFont])
        return NSSize(width: max(number.width, label.width), height: number.height + 6 + label.height)
    }

    @MainActor
    func draw(in bounds: NSRect, selected: Bool) {
        let unread = sessionSlot?.isUnreadBlueDot == true
        let highlighted = unread || sessionSlot?.kind == "NeedsAttention" || sessionSlot?.kind == "Error"
        let active = highlighted || (sessionSlot?.isWorkingAnimated == true && sessionSlot?.ledColorHex != "#000000")
        let led = UITheme.color(hex: sessionSlot?.ledColorHex ?? "#36526D")
        UITheme.drawCard(in: bounds, radius: 12, fill: highlighted ? UITheme.accentSoft : UITheme.subtleSurface,
                         border: selected ? UITheme.accent : (active ? led.withAlphaComponent(0.85) : UITheme.strongBorder),
                         width: selected ? 2.5 : (active ? 2 : 1))
        let top = bounds.midY - fittingSize.height / 2
        drawLabel("\(slotIndex + 1)", in: NSRect(x: 4, y: top, width: bounds.width - 8, height: 20),
                  font: UITheme.heading)
        if showLabels {
            drawLabel(status, in: NSRect(x: 3, y: top + 25, width: bounds.width - 6, height: 17),
                      font: statusFont, color: unread ? UITheme.textPrimary : UITheme.textSecondary)
        }
    }
}

private final class BoardButton: NSButton {
    enum Face: Equatable {
        case encoder(String, CGFloat)
        case joystick(String, CGPoint)
        case key(CodexKeycapId, String?)
        case session(SessionKeycapContent)
        case toggle(Bool)
        case menu
    }

    private var face: Face?
    private var selected = false
    override var isFlipped: Bool { true }

    init() {
        super.init(frame: .zero)
        isBordered = false
        title = ""
        setButtonType(.momentaryChange)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func configure(_ face: Face, selected: Bool = false, label: String, value: Any?, help: String? = nil) {
        let repaint = face != self.face || selected != self.selected
        self.face = face
        self.selected = selected
        toolTip = help
        setAccessibilityLabel(label)
        setAccessibilityValue(value)
        setAccessibilitySelected(selected)
        setAccessibilityHelp(help)
        if repaint { needsDisplay = true }
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let face else { return }
        let border = selected ? UITheme.accent : UITheme.strongBorder
        let lineWidth: CGFloat = selected ? 2.5 : 1
        let mid = bounds.midX
        switch face {
        case let .encoder(badge, angle):
            drawKnob(in: bounds, selected: selected)
            let radians = angle * .pi / 180
            let path = NSBezierPath()
            path.move(to: CGPoint(x: mid + sin(radians) * 26, y: mid - cos(radians) * 26))
            path.line(to: CGPoint(x: mid + sin(radians) * 16, y: mid - cos(radians) * 16))
            path.lineWidth = 2.2
            path.lineCapStyle = .round
            NSColor.white.setStroke()
            path.stroke()
            if selected {
                drawLabel(badge, in: NSRect(x: 4, y: 31, width: 60, height: 20), font: UITheme.micro, color: .white)
            }
        case let .joystick(label, offset):
            UITheme.drawCard(in: bounds, radius: 12, fill: UITheme.mutedSurface, border: border, width: lineWidth)
            let cap = bounds.insetBy(dx: 13, dy: 13).offsetBy(dx: offset.x, dy: offset.y)
            drawKnob(in: cap, selected: false)
            drawLabel(label, in: cap.insetBy(dx: 1, dy: 0), font: UITheme.micro, color: .white)
        case let .key(glyph, caption):
            UITheme.drawCard(in: bounds, radius: 12, fill: UITheme.surface, border: border, width: lineWidth)
            let side: CGFloat = caption == nil ? 23 : 20
            let y = caption == nil ? bounds.midY - side / 2 : 10
            CodexKeycapGlyphView.draw(glyph, in: NSRect(x: mid - side / 2, y: y, width: side, height: side),
                                      color: UITheme.textPrimary)
            if let caption {
                drawLabel(caption, in: NSRect(x: 4, y: 32, width: bounds.width - 8, height: 32),
                          font: UITheme.captionMedium, color: UITheme.textSecondary, wraps: true)
            }
        case let .session(content):
            content.draw(in: bounds, selected: selected)
        case let .toggle(on):
            drawLabel(title, in: NSRect(x: 0, y: 0, width: max(0, bounds.width - 48), height: bounds.height),
                      font: UITheme.captionMedium)
            (on ? UITheme.controlPrimaryFill : UITheme.switchOffFill).setFill()
            NSBezierPath(roundedRect: NSRect(x: bounds.maxX - 40, y: 4, width: 40, height: 24),
                         xRadius: 12, yRadius: 12).fill()
            (on ? UITheme.switchThumbOnFill : UITheme.switchThumbOffFill).setFill()
            NSBezierPath(ovalIn: NSRect(x: bounds.maxX - (on ? 22 : 38), y: 6, width: 20, height: 20)).fill()
        case .menu:
            UITheme.drawCard(in: bounds, radius: 16, fill: UITheme.surface, border: UITheme.hairlineBorder)
            drawLabel(title, in: bounds.insetBy(dx: 24, dy: 0), font: UITheme.captionMedium)
            for (symbol, x) in [("slider.horizontal.3", CGFloat(11)), ("chevron.down", bounds.width - 23)] {
                let image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)?
                    .withSymbolConfiguration(.init(hierarchicalColor: UITheme.textSecondary))
                image?.draw(in: NSRect(x: x, y: 10, width: 12, height: 12))
            }
        }
        if isHighlighted {
            UITheme.accentSoft.setFill()
            NSBezierPath(roundedRect: bounds, xRadius: 12, yRadius: 12).fill()
        }
    }

    private func drawKnob(in rect: NSRect, selected: Bool) {
        let outer = NSBezierPath(ovalIn: rect)
        (selected ? UITheme.accent : NSColor.black.withAlphaComponent(0.35)).setFill()
        outer.fill()
        let inset: CGFloat = selected ? 4 : 1
        if selected {
            UITheme.surface.setFill()
            NSBezierPath(ovalIn: rect.insetBy(dx: 2.5, dy: 2.5)).fill()
        }
        let path = NSBezierPath(ovalIn: rect.insetBy(dx: inset, dy: inset))
        NSGradient(starting: NSColor(white: 0.27, alpha: 1),
                   ending: NSColor(white: 0.13, alpha: 1))?.draw(in: path, angle: 45)
    }
}

private final class BoardStatusView: NSView {
    private var leds: [Bool] = []
    private var title = ""
    private var detail = ""
    private var unified = false
    override var isFlipped: Bool { true }

    func update(_ c: CanvasSliceModel, sidebar: SidebarSliceModel, locale: ResolvedLocale) {
        unified = sidebar.unifiedProfileMode
        let summary: String
        if unified {
            title = DesktopAgent.displayName(sidebar.effectiveActiveProfileDisplayName, locale: locale)
            detail = L10n.tr(c.deviceConnected ? "已连接" : "未连接", locale)
            leds = Array(repeating: c.deviceConnected, count: 3)
            summary = "\(title) · \(detail)"
        } else {
            let board = sidebar.boardLayers
            let layer = board.layers.contains { $0.layer == c.boardPreviewLayer && $0.profileId == c.selectedProfileId }
            let usb = c.boardPreviewLayer == nil && board.usbStartupProfileId == c.selectedProfileId
            let preview = c.selectedProfileId != nil && (layer || usb)
            title = preview ? (c.boardPreviewLayer.map { L10n.layerNumber($0, locale) } ?? "USB") : L10n.tr("本机", locale)
            detail = L10n.tr(preview ? "预览" : "方案", locale)
            leds = preview && c.touchLedStates.count == 3 ? c.touchLedStates : [false, false, false]
            summary = preview ? c.boardPreviewLabel : L10n.tr("本机方案，未对应键盘档位", locale)
        }
        setAccessibilityLabel(summary)
        setAccessibilityValue(summary)
        toolTip = summary
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        UITheme.drawCard(in: bounds, radius: 12, fill: UITheme.subtleSurface, border: UITheme.hairlineBorder)
        for (index, on) in leds.enumerated() {
            (on ? (unified ? UITheme.statusSuccess : UITheme.textPrimary) : UITheme.strongBorder).setFill()
            NSBezierPath(ovalIn: NSRect(x: 21 + 10 * index, y: 12, width: 6, height: 6)).fill()
        }
        drawLabel(title, in: NSRect(x: 3, y: 22, width: 62, height: 18),
                  font: unified ? .systemFont(ofSize: 11, weight: .semibold) : UITheme.monoBadge)
        drawLabel(detail, in: NSRect(x: 2, y: 41, width: 64, height: 16), font: UITheme.micro, color: UITheme.textSecondary)
    }
}

@MainActor
private func drawLabel(_ text: String, in rect: NSRect, font: NSFont,
                       color: NSColor = UITheme.textPrimary, wraps: Bool = false) {
    guard !text.isEmpty, rect.width > 0 else { return }
    let paragraph = NSMutableParagraphStyle()
    paragraph.alignment = .center
    paragraph.lineBreakMode = wraps ? .byWordWrapping : .byTruncatingTail
    let attributes: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color, .paragraphStyle: paragraph]
    let options: NSString.DrawingOptions = [.usesLineFragmentOrigin, .truncatesLastVisibleLine]
    let size = text.boundingRect(with: rect.size, options: options, attributes: attributes)
    let y = max(rect.minY, floor(rect.midY - size.height / 2))
    text.draw(with: NSRect(x: rect.minX, y: y, width: rect.width, height: rect.maxY - y),
              options: options, attributes: attributes)
}
