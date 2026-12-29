import AppKit

public final class StatusMenuPopoverView: NSView {
    private let content: LiveSection
    public var onResize: (() -> Void)?
    public init(
        store: CoreStore,
        updater: SoftwareUpdateController? = nil,
        onOpenMainWindow: @escaping () -> Void,
        onOpenSettings: (() -> Void)? = nil,
        onCheckForUpdates: (() -> Void)? = nil,
        canCheckForUpdates: Bool = false
    ) {
        content = LiveSection {
            let sm = store.statusMenu
            let ss = store.sessionStrip
            let locale = store.locale
            let effectiveUnifiedInbox = sm.unifiedProfileMode && ss.unifiedInboxMode
            let intentBoundSlug = ss.intentBoundAgent?.trimmingCharacters(in: .whitespacesAndNewlines)
            let stack = FormStack([], spacing: 7, inset: 14)
            stack.fill = UITheme.surface
            stack.radius = 0
            let name = DesktopAgent.displayName(sm.activeProfileName, locale: locale)
            let title = UITheme.label(
                name + (sm.showsLockControls && sm.isProfileLocked ? "  🔒" : ""), font: UITheme.heading)
            let heading = row([title], stretch: 0)
            if effectiveUnifiedInbox, let slug = intentBoundSlug, !slug.isEmpty {
                heading.addSubview(intentBadge(slug))
            }
            heading.addSubview(
                CheckButton(store.tr("按键映射"), on: sm.hostExecutionEnabled, focusable: false) {
                    store.send(.statusMenu(.setHostExecutionEnabled($0)))
                }.identified(AccessibilityID.popoverExecutionToggle))
            stack.addSubview(heading)
            stack.addSubview(caption(sm.displaySubtitle(locale: locale)))
            if effectiveUnifiedInbox { stack.addSubview(inboxBadges(store, compact: true)) }
            if sm.powerStatus != nil || sm.candidateDevices.count > 1 {
                stack.addSubview(
                    StatusMenuHardwareStrip(
                        powerStatus: sm.powerStatus, candidates: sm.candidateDevices, locale: locale,
                        onSelect: store.selectStatusMenuCandidateDevice))
            }
            if !sm.accessibilityTrusted {
                stack.addSubview(
                    row(
                        [
                            caption(store.tr("缺少 macOS 辅助功能权限，按键动作已被系统拦截")),
                            ActionButton(store.tr("打开辅助功能设置"), AccessibilityID.popoverAccessibilityButton) {
                                store.send(.statusMenu(.openAccessibilitySettings))
                            },
                        ], stretch: 0))
            }
            if let notice = sm.hostCautionNotice {
                let warning = row([caption(notice)], stretch: 0)
                if sm.canRetryHostCleanup {
                    warning.addSubview(
                        ActionButton(store.tr("重试清理"), AccessibilityID.popoverRetryCleanup) {
                            store.send(.statusMenu(.retryHostCleanup))
                        })
                }
                stack.addSubview(warning)
            }
            if sm.showsLockControls {
                stack.addSubview(
                    CheckButton(store.tr("锁定当前方案"), on: sm.isProfileLocked) {
                        store.send(.statusMenu(.setProfileLocked($0)))
                    }.identified(AccessibilityID.popoverProfileLock))
            }
            if let notice = sm.competingHostNotice { stack.addSubview(caption(notice)) }
            stack.addSubview(UITheme.label(store.tr("常用软件"), font: UITheme.captionMedium))
            let favorites = sm.favorites2x2.map { fav in
                let button = ActionButton(
                    DesktopAgent.displayName(fav.title, locale: locale), AccessibilityID.popoverFavorite(fav.slotIndex),
                    selected: fav.isActive
                ) {
                    guard let slot = UInt8(exactly: fav.slotIndex) else { return }
                    store.send(.statusMenu(.activateFavoriteSlot(slot)))
                }
                button.valueText = fav.isActive ? "active" : "inactive"
                button.setAccessibilitySelected(fav.isActive)
                button.buttonHeight = 27
                return button
            }
            stack.addSubview(gridRows(favorites, columns: 2))
            if let sheet = sm.cheatSheetPreview {
                stack.addSubview(PopoverMiniCheatSheetView(sheet: sheet, locale: locale))
            } else {
                stack.addSubview(caption(store.tr("尚未选择应用方案")))
            }
            if sm.unifiedProfileMode {
                let count = ss.inboxUrgentCount > 0 ? " · \(ss.inboxUrgentCount)" : ""
                stack.addSubview(
                    CheckButton(store.tr("统一收件箱") + count, on: ss.unifiedInboxMode) {
                        store.send(.sessionStrip(.setUnifiedInboxMode($0)))
                    }.identified(AccessibilityID.sessionsUnifiedInboxToggle))
            }
            stack.addSubview(
                row(
                    [
                        CheckButton(
                            L10n.destinationTitle(WorkbenchDestination.radial.rawValue, locale),
                            on: sm.radialMenuEnabled
                        ) { store.send(.statusMenu(.setRadialMenuEnabled($0))) }.identified(
                            AccessibilityID.popoverRadialToggle),
                        CheckButton(store.tr("状态灯效"), on: sm.lightingEnabled) {
                            store.send(.sessionStrip(.setLightingEnabled($0)))
                        }.identified(AccessibilityID.popoverLightingToggle),
                    ], equal: true))
            let actions = FormStack([], spacing: 0)
            @MainActor func add(
                _ label: String, _ symbol: String, _ id: String, enabled: Bool = true, _ perform: @escaping () -> Void
            ) {
                let button = ActionButton(store.tr(label), id, symbol: symbol, enabled: enabled, action: perform)
                button.plain = true
                button.buttonHeight = 28
                button.alignment = .left
                actions.addSubview(button)
            }
            add("打开主配置台", "macwindow", AccessibilityID.popoverOpenWorkbench) {
                store.send(.statusMenu(.openMainWorkbenchWindow))
                onOpenMainWindow()
            }
            add("通用设置…", "gearshape", AccessibilityID.popoverOpenSettings) {
                if let onOpenSettings {
                    onOpenSettings()
                } else {
                    store.send(.statusMenu(.openMainWorkbenchWindow))
                    onOpenMainWindow()
                }
            }
            add(
                "检查更新…", "arrow.triangle.2.circlepath", AccessibilityID.popoverCheckUpdates,
                enabled: updater?.canCheckForUpdates ?? canCheckForUpdates
            ) {
                if let onCheckForUpdates { onCheckForUpdates() } else { updater?.checkForUpdates() }
            }
            add("退出 Micro Input", "power", AccessibilityID.popoverQuit) { NSApp.terminate(nil) }
            stack.addSubview(actions)
            return stack
        }
        super.init(frame: .zero)
        identified(AccessibilityID.popoverRoot)
        addSubview(content)
        content.onResize = { [weak self] in self?.onResize?() }
        frame.size = fittingSize
    }
    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }
    public override var fittingSize: NSSize { NSSize(width: 348, height: content.measure(348).height) }
    public override func layout() {
        super.layout()
        content.frame = bounds
    }
}

public enum UnifiedInboxAgentPresenter {
    public static func badge(for slug: String) -> String {
        switch slug.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "antigravity":
            return "AG"
        case "codex":
            return "CX"
        case "rex":
            return "RX"
        case "cursor":
            return "CU"
        case "dsh", "dsh-desktop", "deepseek_harness", "deepseek-harness":
            return "DSH"
        default:
            let cleaned = slug.trimmingCharacters(in: .whitespacesAndNewlines)
                .filter { $0.isLetter || $0.isNumber }
            let prefix = String(cleaned.prefix(2)).uppercased()
            return prefix.isEmpty ? "AI" : prefix
        }
    }

    public static func displayName(for slug: String, locale: ResolvedLocale) -> String {
        switch slug.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "antigravity":
            return "Antigravity"
        case "codex":
            return "Codex"
        case "rex":
            return "Rex"
        case "cursor":
            return "Cursor"
        case "dsh", "dsh-desktop", "deepseek_harness", "deepseek-harness":
            return DesktopAgent.displayName("DeepSeek Harness", locale: locale)
        default:
            return slug.trimmingCharacters(in: .whitespacesAndNewlines)
        }
    }
}

@MainActor func intentBadge(_ slug: String) -> NSView {
    let label = UITheme.label("[\(UnifiedInboxAgentPresenter.badge(for:slug))]", font: UITheme.monoBadge)
    label.setAccessibilityValue(slug)
    label.toolTip = slug
    return label.identified(AccessibilityID.sessionsIntentBoundBadge)
}

@MainActor func gridRows(_ views: [NSView], columns: Int) -> FormStack {
    let rows = stride(from: 0, to: views.count, by: columns).map { start in
        row(Array(views[start..<min(start + columns, views.count)]), spacing: 5, equal: true)
    }
    return FormStack(rows, spacing: 5)
}

@MainActor func inboxBadges(_ store: CoreStore, compact: Bool) -> NSView {
    let sessions = store.sessionStrip
    let slots = sessions.sessionSlots.prefix(6).filter { !$0.effectiveAgentBadge.isEmpty || $0.hasAssignedPlace }
    if slots.isEmpty { return caption(store.tr("等待跨代理会话接入")) }
    let buttons = slots.map { slot in
        let badge = slot.effectiveAgentBadge.isEmpty ? "AI" : slot.effectiveAgentBadge
        let title = "\(slot.slotIndex+1) \(badge)" + (compact ? "" : " " + slot.title)
        let button = ActionButton(title) {
            if let index = UInt(exactly: slot.slotIndex) { store.send(.sessionStrip(.activateSlot(index))) }
        }
        button.font = NSFont.systemFont(ofSize: compact ? 10 : 12, weight: .medium)
        button.buttonHeight = 24
        let color: NSColor
        switch slot.kind {
        case "Error": color = UITheme.statusErrorText
        case "NeedsAttention": color = UITheme.statusWarningText
        case "Working": color = UITheme.statusSuccess
        case "BlueDotCompleted": color = UITheme.textPrimary
        default: color = UITheme.textMuted
        }
        let dot = UITheme.label("●", font: .systemFont(ofSize: compact ? 7 : 8), color: color)
        dot.setAccessibilityElement(false)
        dot.frame = NSRect(x: 3, y: 6, width: 10, height: 12)
        button.titleLeadingInset = 6
        button.addSubview(dot)
        button.valueText = SessionKeycapContent.label(for: slot, locale: store.locale)
        button.toolTip = slot.title
        button.setAccessibilityLabel(compact ? title + " " + slot.title : title)
        return button
    }
    let badges = row(buttons, spacing: 4, equal: true)
    if compact { return badges }
    return row([caption(store.tr("统一收件箱") + " \(sessions.inboxUrgentCount)"), badges], stretch: 1)
}

@MainActor
final class EditorOptions {
    var bindOnSave = true
}

final class ActiveModalSheetView: FormStack {
    init(store: CoreStore, modal: ActiveModalModel, options: EditorOptions) {
        super.init()
        switch modal {
        case .macroEditor(let model): addSubview(MacroEditorSheet(store: store, model: model, options: options))
        case .multiEditor(let model): addSubview(MultiEditorSheet(store: store, model: model, options: options))
        case .lightingEditor(let model): addSubview(LightingEditorSheet(store: store, model: model))
        case .reconnectComparison(let model): addSubview(ReconnectComparisonSheet(store: store, model: model))
        case .applyPreparation(let model): addSubview(ApplyPreparationSheet(store: store, model: model))
        }
    }
}

class EditorSheet: FormStack {
    init(_ title: String, id: String, close: @escaping () -> Void) {
        super.init([], spacing: 14, inset: 20)
        identified(id)
        let button = ActionButton("×", AccessibilityID.modalClose, action: close)
        button.keyEquivalent = "\u{1b}"
        addSubview(row([UITheme.label(title, font: UITheme.heading), button], stretch: 0))
    }

    func saveBar(
        _ store: CoreStore, _ title: String, _ id: String, options: EditorOptions, save: @escaping (Bool) -> Void
    ) {
        addSubview(
            row(
                [
                    CheckButton(store.tr("保存后立即绑定到当前按键"), on: options.bindOnSave) { options.bindOnSave = $0 }
                        .identified(id),
                    ActionButton(store.tr("取消"), AccessibilityID.modalCancel) { store.send(.editor(.closeModal)) },
                    ActionButton(store.tr(title), AccessibilityID.modalConfirm, selected: true) {
                        save(options.bindOnSave)
                    },
                ], stretch: 0))
    }
}

final class MacroEditorSheet: EditorSheet {
    init(store: CoreStore, model: MacroEditorModel, options: EditorOptions? = nil) {
        super.init(store.tr(model.macroId == nil ? "新建键盘宏序列" : "编辑键盘宏序列"), id: AccessibilityID.modalMacro) {
            store.send(.editor(.closeModal))
        }
        addSubview(
            InputField(store.tr("宏名称"), text: model.name, id: AccessibilityID.modalMacroName) {
                store.send(.editor(.macroSetName($0)))
            })
        addSubview(
            row(
                [
                    InputField(store.tr("键名"), text: model.draftKeyInput, id: AccessibilityID.modalMacroKey) {
                        store.send(.editor(.macroSetDraftKeyInput($0)))
                    },
                    InputField("ms", text: String(model.draftDelayMs), id: AccessibilityID.modalMacroDelay) {
                        if let delay = UInt32($0) { store.send(.editor(.macroSetDraftDelayMs(max(1, delay)))) }
                    },
                    ActionButton(store.tr("+ 添加"), AccessibilityID.modalMacroAddStep) {
                        guard case .macroEditor(let model) = store.activeModal,
                            let delay = UInt32(exactly: model.draftDelayMs) else { return }
                        store.send(.editor(.macroAddTapKey(key: model.draftKeyInput, delayMs: delay)))
                    },
                    ActionButton(store.tr("清空"), AccessibilityID.modalMacroClearSteps) {
                        store.send(.editor(.macroClearSteps))
                    },
                ], stretch: 0))
        addSubview(
            settingsCard {
                if model.steps.isEmpty { settingsRow(store.tr("尚未添加步骤")) }
                for step in model.steps {
                    settingsRow("\(step.index+1) · " + step.summaryLabel, showsDivider: true) {
                        let controls = row([])
                        if let index = UInt(exactly: step.index) {
                            if index > 0 {
                                controls.addSubview(
                                    ActionButton("↑", AccessibilityID.modalMacroStepMoveUp(step.index)) {
                                        store.send(.editor(.macroMoveStep(from: index, to: index - 1)))
                                    })
                            }
                            if step.index + 1 < model.steps.count {
                                controls.addSubview(
                                    ActionButton("↓", AccessibilityID.modalMacroStepMoveDown(step.index)) {
                                        store.send(.editor(.macroMoveStep(from: index, to: index + 1)))
                                    })
                            }
                            controls.addSubview(
                                ActionButton(store.tr("删除"), AccessibilityID.modalMacroStepRemove(step.index)) {
                                    store.send(.editor(.macroRemoveStep(index)))
                                })
                        }
                        return controls
                    }
                }
            })
        if let err = model.validationError { addSubview(caption(err)) }
        saveBar(store, "保存宏序列", AccessibilityID.modalMacroBindOnSave, options: options ?? EditorOptions()) {
            store.send(.editor(.macroSave(bindToSelectedSlot: $0)))
        }
    }
}

final class MultiEditorSheet: EditorSheet {
    init(store: CoreStore, model: MultiEditorModel, options: EditorOptions) {
        super.init(store.tr(model.multiId == nil ? "新建四分支复用动作" : "编辑四分支复用动作"), id: AccessibilityID.modalMulti) {
            store.send(.editor(.closeModal))
        }
        var branchOptions: [SelectOption<String>] {
            var opts: [SelectOption<String>] = [
                .init(value: "__none__", title: store.tr("不设置"), subtitle: store.tr("清空此触发分支动作"))
            ]
            for option in model.availableActions.prefix(24) {
                opts.append(.init(value: "action:\(option.id)", title: option.label))
            }
            for option in model.availableMacros {
                let prefix = store.locale == .en ? "Macro: " : "宏："
                opts.append(.init(value: "macro:\(option.id)", title: "\(prefix)\(option.label)"))
            }
            return opts
        }

        func selectedValue(for branch: MultiBranchModel) -> String {
            guard let kind = branch.targetKind, let id = branch.targetId else { return "__none__" }
            if kind == "Action" { return "action:\(id)" }
            if kind == "Macro" { return "macro:\(id)" }
            return "__none__"
        }
        addSubview(
            InputField(store.tr("动作名称"), text: model.name, id: AccessibilityID.modalMultiName) {
                store.send(.editor(.multiSetName($0)))
            })
        let term = InputField("200", text: String(model.termMs), id: AccessibilityID.modalMultiTerm)
        term.commit = { text in
            guard case .multiEditor(let current) = store.activeModal else { return text }
            guard let ms = UInt32(text) else { return String(current.termMs) }
            let value = max(50, ms)
            if value != current.termMs { store.send(.editor(.multiSetTermMs(value))) }
            return String(value)
        }
        addSubview(
            settingsRow(store.tr("双击判定窗口 (ms)"), subtitle: store.tr("区分单击与连续双击的时间窗口")) { term })
        let choices = branchOptions
        addSubview(
            settingsCard {
                for br in model.branches {
                    settingsRow(br.title, subtitle: br.targetDisplayName, showsDivider: true) {
                        SelectDropdown(
                            options: choices, selection: selectedValue(for: br), overrideLabel: br.targetDisplayName,
                            minTriggerWidth: 164
                        ) { chosen in
                            guard let branch = CoreCommand.MultiBranchKind(rawValue: br.branch) else { return }
                            if chosen == "__none__" {
                                store.send(.editor(.multiSetBranch(branch: branch, target: nil)))
                            } else if chosen.hasPrefix("action:") {
                                let actId = String(chosen.dropFirst("action:".count))
                                store.send(.editor(.multiSetBranch(branch: branch, target: .action(actionId: actId))))
                            } else if chosen.hasPrefix("macro:") {
                                let macId = String(chosen.dropFirst("macro:".count))
                                store.send(.editor(.multiSetBranch(branch: branch, target: .macro(actionId: macId))))
                            }
                        }.identified(AccessibilityID.modalMultiBranch(br.branch))
                    }
                }
            })
        if let err = model.validationError { addSubview(caption(err)) }
        saveBar(store, "保存四分支动作", AccessibilityID.modalMultiBindOnSave, options: options) {
            if term.currentEditor() != nil { term.window?.makeFirstResponder(nil) }
            store.send(.editor(.multiSave(bindToSelectedSlot: $0)))
        }
    }
}

final class LightingEditorSheet: EditorSheet {
    private func effectOptions(_ locale: ResolvedLocale) -> [SelectOption<String>] {
        [
            .init(value: "off", title: L10n.tr("关闭 (Off)", locale), subtitle: L10n.tr("完全熄灭当前分区的硬件 LED", locale)),
            .init(value: "solid", title: L10n.tr("常亮 (Solid)", locale), subtitle: L10n.tr("保持均匀稳定的静态单色背光", locale)),
            .init(
                value: "gradient", title: L10n.tr("渐变 (Gradient)", locale), subtitle: L10n.tr("柔和过渡的环境双色渐变光效", locale)),
            .init(value: "snake", title: L10n.tr("追光 (Snake)", locale), subtitle: L10n.tr("沿键位轨迹依次流动的动态光效", locale)),
            .init(value: "rainbow", title: L10n.tr("光谱 (Rainbow)", locale), subtitle: L10n.tr("连续循环的全彩柔和色相过渡", locale)),
            .init(value: "breath", title: L10n.tr("呼吸 (Breath)", locale), subtitle: L10n.tr("随节奏明暗起伏的低干扰呼吸光", locale)),
        ]
    }

    private static let presetColors = ["#FFFFFF", "#3B82F6", "#14C76B", "#FFAA00", "#EF4444", "#A855F7"]
    init(store: CoreStore, model: LightingEditorModel) {
        let close = { store.send(.editor(.closeModal)) }
        super.init(store.tr("按键层双区 RGB 灯效") + " · " + model.layerName, id: AccessibilityID.modalLighting, close: close)
        addSubview(
            CheckButton(store.tr("同步应用到所有可编辑层"), on: model.applyToAllLayers) {
                store.send(.editor(.lightingSetApplyToAllLayers($0)))
            }.identified(AccessibilityID.modalLightingApplyAll))
        if !model.hasLighting {
            addSubview(
                ActionButton(
                    store.tr("初始化默认双区灯效"), AccessibilityID.modalLightingInitDefault, enabled: model.canAddLighting
                ) { store.send(.editor(.lightingAddDefault)) })
        }
        for zone in [model.backlight, model.underglow].compactMap({ $0 }) {
            guard let zoneID = CoreCommand.Zone(rawValue: zone.zone.capitalized) else { continue }
            let all = model.applyToAllLayers
            addSubview(
                settingsCard {
                    settingsRow(zone.zoneTitle, showsDivider: true) {
                        SelectDropdown(options: effectOptions(store.locale), selection: zone.effect) {
                            guard let effect = CoreCommand.Effect(rawValue: $0) else { return }
                            store.send(.editor(.lightingEditEffect(zone: zoneID, effect: effect, allLayers: all)))
                        }.identified(AccessibilityID.modalLightingZoneEffect(zone.zone))
                    }
                    settingsRow(store.tr("颜色"), subtitle: zone.colorHex, showsDivider: true) {
                        row(
                            Self.presetColors.map { hex in
                                let button = ColorButton(
                                    "", enabled: zone.canEditColor, selected: zone.colorHex.uppercased() == hex
                                ) {
                                    store.send(
                                        .editor(.lightingEditColorHex(zone: zoneID, colorHex: hex, allLayers: all)))
                                }
                                button.swatch = UITheme.color(hex: hex)
                                button.setAccessibilityLabel(hex)
                                button.valueText = hex
                                button.setAccessibilitySelected(button.selected)
                                return button.identified(AccessibilityID.modalLightingZoneColor(zone.zone, hex))
                            })
                    }
                    percentRow(
                        store.tr("亮度"), zone.brightnessPercent, zone.canEditBrightness,
                        AccessibilityID.modalLightingZoneBrightness(zone.zone)
                    ) {
                        store.send(
                            .editor(.lightingEditBrightness(zone: zoneID, brightnessPercent: $0, allLayers: all)))
                    }
                    percentRow(
                        store.tr("速度"), zone.speedPercent, zone.canEditSpeed,
                        AccessibilityID.modalLightingZoneSpeed(zone.zone)
                    ) {
                        store.send(.editor(.lightingEditSpeed(zone: zoneID, speedPercent: $0, allLayers: all)))
                    }
                    percentRow(
                        store.tr("渐变跨度"), zone.magicPercent, zone.canEditMagic,
                        AccessibilityID.modalLightingZoneMagic(zone.zone)
                    ) {
                        store.send(.editor(.lightingEditMagic(zone: zoneID, magicPercent: $0, allLayers: all)))
                    }
                })
        }
        if let err = model.validationError { addSubview(caption(err)) }
        let controls = row([
            ActionButton(store.tr("重置当前层灯效"), AccessibilityID.modalLightingReset) {
                store.send(.editor(.lightingResetLayer))
            }
        ])
        if model.hasLighting {
            let preview = ActionButton(
                model.previewActive
                    ? (store.locale == .en ? "Stop Preview" : "停止预览") + " (\(model.previewRemainingSecs)s)"
                    : store.tr("在键盘上预览"), AccessibilityID.modalLightingPreview
            ) {
                store.send(.editor(model.previewActive ? .lightingEndPreview : .lightingBeginPreview))
            }
            preview.valueText = model.previewActive ? "active" : "inactive"
            controls.addSubview(preview)
        }
        controls.addSubview(
            ActionButton(
                store.tr(model.hasLighting ? "完成" : "关闭"),
                model.hasLighting ? AccessibilityID.modalConfirm : AccessibilityID.modalCancel, selected: true,
                action: close))
        addSubview(controls)
    }
}

private final class ColorButton: ActionButton {
    var swatch = NSColor.clear
    override func draw(_ dirtyRect: NSRect) {
        let path = NSBezierPath(ovalIn: bounds.insetBy(dx: 4, dy: 6))
        swatch.withAlphaComponent(isEnabled ? 1 : 0.4).setFill()
        path.fill()
        UITheme.strongBorder.setStroke()
        path.stroke()
        if selected || isHighlighted {
            UITheme.textPrimary.setStroke()
            let ring = NSBezierPath(ovalIn: bounds.insetBy(dx: 1, dy: 3))
            ring.lineWidth = 2
            ring.stroke()
        }
    }
}

@MainActor
func percentRow(_ title: String, _ value: Int, _ enabled: Bool, _ id: String, change: @escaping (UInt8) -> Void)
    -> NSView
{
    settingsRow(title, showsDivider: true) {
        let label = caption("\(value)%")
        let slider = NeutralTrackSlider(value: Double(value)) { next in
            label.stringValue = "\(Int(next))%"
            if let percent = UInt8(exactly: next.rounded()) { change(percent) }
        }
        slider.setAccessibilityLabel(title)
        slider.isEnabled = enabled
        return row([slider.identified(id), label])
    }
}

final class ReconnectComparisonSheet: EditorSheet {
    init(store: CoreStore, model: ReconnectComparisonModel) {
        super.init(store.tr("设备重连三方比较"), id: AccessibilityID.modalReconnect) { store.send(.editor(.closeModal)) }
        if model.identityConfirmationRequired && !model.identityUserConfirmed {
            addSubview(
                settingsCard {
                    settingsRow(store.tr("检测到 USB 接口路径变化"),
                                subtitle: store.tr("请先确认当前连接设备与原基线为同一台 Creator Micro。")) {
                        ActionButton(store.tr("确认是同一台设备"), AccessibilityID.modalReconnectConfirmIdentity) {
                            store.send(.device(.confirmComparisonIdentity))
                        }
                    }
                })
        }
        if let error = model.errorMessage { addSubview(caption(error)) }
        addSubview(
            settingsCard {
                if model.rows.isEmpty {
                    settingsRow(store.tr("配置完全一致"), subtitle: store.tr("基线、本地草稿与设备端配置无差异"))
                }
                for (index, item) in model.rows.enumerated() {
                    let summary = store.locale == .en
                        ? "Base: \(item.baseSummary) → Local: \(item.localSummary) | Device: \(item.deviceSummary)"
                        : "基线：\(item.baseSummary) → 本地：\(item.localSummary) ｜ 设备：\(item.deviceSummary)"
                    settingsRow(item.label, subtitle: summary, showsDivider: index + 1 < model.rows.count) {
                        UITheme.label(store.tr(item.resultBadge), font: UITheme.micro,
                                      color: item.isConflict ? UITheme.statusErrorText : UITheme.statusSuccess)
                    }
                }
            })
        addSubview(
            row([
                ActionButton(store.tr("保留本地草稿"), AccessibilityID.modalReconnectKeepLocal) {
                    store.send(.device(.resolveComparison(.keepLocal)))
                },
                ActionButton(store.tr("采用设备配置"), AccessibilityID.modalReconnectUseDevice) {
                    store.send(.device(.resolveComparison(.useDevice)))
                },
                ActionButton(store.tr("自动合并"), AccessibilityID.modalConfirm, enabled: model.canMerge) {
                    store.send(.device(.resolveComparison(.merge)))
                },
            ]))
    }
}

final class ApplyPreparationSheet: EditorSheet {
    init(store: CoreStore, model: ApplyPreparationModel) {
        let close = { store.send(.device(.cancelApplyPreview)) }
        super.init(store.tr("配置应用预检与备份"), id: AccessibilityID.modalApply, close: close)
        addSubview(caption(model.beforeSummary + " → " + model.afterSummary))
        addSubview(
            settingsCard {
                if model.changes.isEmpty { settingsRow(store.tr("暂无待应用变更"), subtitle: store.tr("当前本地草稿与基线一致")) }
                for change in model.changes {
                    settingsRow(
                        change.locationLabel, subtitle: change.before + " → " + change.after, showsDivider: true)
                }
            })
        if let path = model.backupPath {
            addSubview(caption((store.locale == .en ? "Rollback backup created: " : "已生成本地回滚备份：") + path))
        }
        if let opId = model.candidateOperationId { addSubview(caption(opId + " · " + model.unavailableReason)) }
        if let error = model.errorMessage { addSubview(caption(error)) }
        addSubview(
            row([
                ActionButton(store.tr("1. 生成本地回滚备份"), AccessibilityID.modalApplyBackup, enabled: !model.backupPrepared)
                { store.send(.device(.prepareApplyBackup)) },
                ActionButton(
                    store.tr("2. 确认候选配置"), AccessibilityID.modalConfirm,
                    enabled: model.backupPrepared && !model.candidateTaken
                ) { store.send(.device(.takePreparedCandidate)) },
                ActionButton(store.tr("完成"), AccessibilityID.modalCancel, action: close),
            ]))
    }
}
