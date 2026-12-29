import AppKit

final class CreatorMicroInlineInspectorView: FormStack {
    init(
        store: CoreStore, agentKind: AgentProfileKind, onOpenFullActionLibrary: @escaping () -> Void,
        onOpenMacroLibrary: @escaping () -> Void, onOpenAdvancedHardwareSettings: (() -> Void)? = nil
    ) {
        super.init([], spacing: 14, inset: 16)
        identified(AccessibilityID.inspectorRoot)
        fill = UITheme.surface
        let inspector = InspectorControls(store: store, agentKind: agentKind, openAdvanced: onOpenAdvancedHardwareSettings)
        addSubview(LiveSection { inspector.heading() })
        let scroll = FormScrollView(LiveSection { inspector.controls() })
        scroll.viewportHeight = 350
        addSubview(scroll)
        addSubview(
            row([
                ActionButton(store.tr("更多动作…"), AccessibilityID.inspectorMoreActions, action: onOpenFullActionLibrary),
                ActionButton(store.tr("绑定宏…"), AccessibilityID.inspectorBindMacro, action: onOpenMacroLibrary),
            ]))
    }
}

@MainActor
private final class InspectorHardware {
    private var hardwareForm: HardwareForm?

    func form(for store: CoreStore) -> HardwareForm {
        let model = store.v070Hardware
        if let hardwareForm, hardwareForm.model.sharesDrafts(with: model) {
            hardwareForm.sync(model)
            return hardwareForm
        }
        let form = HardwareForm(model: model, locale: store.locale) { command in
            // A save can arrive before the queued observation refresh replaces the old controls.
            guard model.sharesDrafts(with: store.v070Hardware) else { return }
            store.send(.v070Hardware(command))
        }
        hardwareForm = form
        return form
    }
}

@MainActor
private struct InspectorControls {
    let store: CoreStore
    let agentKind: AgentProfileKind
    let openAdvanced: (() -> Void)?
    private let inspectorHardware = InspectorHardware()

    private func titleForSlot(slot: Int, isSplit: Bool, insp: InspectorSliceModel, locale: ResolvedLocale) -> String {
        L10n.inspectorSlotTitle(
            slot: slot,
            isSplit: isSplit,
            selectedSurface: insp.selectedSurface,
            joystickMode: insp.editableInspector?.joystickMode,
            locale: locale
        )
    }

    private func boundSummaryText(insp: InspectorSliceModel, slot: Int, locale: ResolvedLocale) -> String {
        if let edit = insp.editableInspector {
            return edit.boundActionName
        }
        if insp.isProtectedLayer {
            let owner = insp.protectedLock?.ownerClientName ?? insp.selectedDisplayName
            let code: String = {
                switch slot {
                case 0..<13: return String(format: "KV_OAI_%02d / AG%02d", slot, slot)
                case 13: return "KV_OAI_ENC_CCW / AG13"
                case 14: return "KV_OAI_ENC_CW / AG14"
                case 15: return "KV_OAI_ENC_CLK / ENC_CLK"
                case 16: return "KV_OAI_JOY_N / AG15"
                case 17: return "KV_OAI_JOY_W / AG16"
                case 18: return "KV_OAI_JOY_S / AG17"
                case 19: return "KV_OAI_JOY_E / AG18"
                default: return "KV_OAI"
                }
            }()
            return L10n.protectedBoundSummary(
                owner: owner,
                selectedSurface: insp.selectedSurface,
                code: code,
                locale: locale
            )
        }
        return L10n.tr("未绑定", locale)
    }

    func heading() -> NSView {
        let insp = store.inspector
        let slot = insp.selectedLogicalSlot
        let title = titleForSlot(slot: slot, isSplit: insp.bottomRowLayout == "split", insp: insp, locale: store.locale)
        return column(spacing: 5) {
            row([sectionTitle(title), caption(insp.selectedDisplayName + " · " + insp.inspectorLayerName)], stretch: 0)
            caption(boundSummaryText(insp: insp, slot: slot, locale: store.locale))
            if let lock = insp.protectedLock {
                settingsRow(lock.ownerClientName + " · " + lock.lockBadgeText, subtitle: lock.explanationText) {
                    ActionButton(lock.unlockButtonTitle, AccessibilityID.inspectorUnlockProtected) {
                        store.send(.canvas(.unlockBySwitchingOrCreatingCustomLayer))
                    }
                }
            }
        }
    }

    func controls() -> NSView {
        let insp = store.inspector
        let slot = insp.selectedLogicalSlot
        let top = slot < 6 && agentKind.supportsLiveSessionSlots
        let task = top && insp.selectedSlotRole == "TaskKey"
        let joystick = (16...19).contains(slot) || insp.selectedSurface == "Joystick"
        return column(spacing: 14) {
            if top && insp.editableInspector != nil {
                settingsRow(store.tr("按键用途")) {
                    choice(
                        [("TaskKey", "会话键（自动跟灯）"), ("ActionKey", "普通动作键")], selected: task ? "TaskKey" : "ActionKey",
                        id: AccessibilityID.inspectorSlotRolePicker
                    ) {
                        if let role = CoreCommand.KeycapRole(rawValue: $0) {
                            store.send(.inspector(.setSlotRole(role)))
                        }
                    }
                }
            } else if (slot == 10 || slot == 11) && insp.editableInspector != nil {
                CheckButton(store.tr("拆分为两个按键（1U + 1U）"), on: insp.bottomRowLayout == "split") {
                    store.send(.canvas(.setBottomRowLayout($0 ? .split : .merged)))
                }.identified(AccessibilityID.inspectorBottomRowSplitToggle)
                if insp.bottomRowLayout == "split" {
                    choice(
                        [("10", "左键（开关 11）"), ("11", "中键（开关 12）")], selected: String(slot),
                        id: AccessibilityID.inspectorBottomRowKeyPicker
                    ) {
                        if let index = UInt32($0) { store.send(.canvas(.selectLogicalSlot(index))) }
                    }
                }
            } else if (13...15).contains(slot) || insp.selectedSurface.hasPrefix("Encoder") {
                encoder(insp)
            } else if joystick {
                // Search editing may defer the surrounding section, never the device controls.
                LiveSection { joystickControls(insp) }
            }
            if let edit = insp.editableInspector {
                if task {
                    session(slot)
                } else if !joystick || edit.joystickMode == "logical_sectors" {
                    shortcut(edit)
                    if slot < 13 { glyphs(edit) }
                    actions(edit)
                }
            }
        }
    }

    private func choice(_ options: [(String, String)], selected: String, id: String, change: @escaping (String) -> Void)
        -> SelectDropdown<String>
    {
        SelectDropdown(
            options: options.map { SelectOption(value: $0.0, title: store.tr($0.1)) }, selection: selected,
            onSelect: change
        ).identified(id)
    }

    private func preset(_ title: String, _ id: String, _ value: CoreCommand.KnobJoystickPreset) -> ActionButton {
        ActionButton(store.tr(title), id) { store.send(.canvas(.applyKnobJoystickPreset(value))) }
    }

    private func encoder(_ insp: InspectorSliceModel) -> NSView {
        let slot = insp.selectedLogicalSlot
        let selection =
            insp.selectedSurface.hasPrefix("Encoder")
            ? insp.selectedSurface : slot == 13 ? "EncoderCcw" : slot == 14 ? "EncoderCw" : "EncoderPress"
        return column {
            settingsRow(store.tr("无极旋钮动作方向")) {
                choice(
                    [("EncoderCcw", "左旋"), ("EncoderCw", "右旋"), ("EncoderPress", "短按"), ("EncoderHold", "长按")],
                    selected: selection, id: AccessibilityID.inspectorEncoderSurfacePicker
                ) {
                    if let surface = CoreCommand.ControlSurfaceId(rawValue: $0) {
                        store.send(.canvas(.selectSurface(surface)))
                    }
                }
            }
            preset("模型选择（直旋模型 · 按下搜会话）", AccessibilityID.inspectorPresetModelSelection, .modelSelectionAndMouse)
            if agentKind == .codex {
                row(
                    [
                        preset("滚动对话预设", AccessibilityID.inspectorPresetCodexScrollChat, .codexScrollChatAndBottom),
                        preset(
                            "调整推理档位", AccessibilityID.inspectorPresetCodexReasoningEffort, .codexReasoningEffortAndSpeed
                        ),
                    ], equal: true)
            } else if agentKind == .antigravity {
                row(
                    [
                        preset("切活跃/蓝点会话", AccessibilityID.inspectorPresetCycleWorkingBlueDot, .cycleWorkingAndBlueDot),
                        preset("双滚轮预设", AccessibilityID.inspectorPresetDualScroll, .dualScrollProjectsAndChat),
                    ], equal: true)
            }
            preset("摇杆鼠标 + 旋钮滚轮", AccessibilityID.inspectorPresetMousePointerAndScroll, .mousePointerAndScroll)
        }
    }

    private func joystickControls(_ insp: InspectorSliceModel) -> NSView {
        let currentMode = insp.editableInspector?.joystickMode ?? "logical_sectors"
        let modeSummary = insp.editableInspector?.joystickModeSummary ?? ""
        let mouseSupported = insp.editableInspector?.v070HardwareMouseSupported ?? true
        let isUnsupportedHardwareMode = !mouseSupported && (currentMode == "mouse" || currentMode == "scroll")
        let hardware = inspectorHardware.form(for: store)
        let hw = hardware.model
        let unified = store.sidebar.unifiedProfileMode
        let showScrollUnavailableNotice = unified && currentMode == "scroll" && !store.sidebar.scrollChannelAvailable
        let modes = choice(
            [
                ("logical_sectors", unified ? "四向快捷动作" : "宿主逻辑扇区"), ("mouse", unified ? "硬件鼠标指针" : "硬件 MOUSE"),
                ("scroll", unified ? "硬件滚轮" : "硬件 SCROLL"), ("source", "保留来源"),
            ], selected: currentMode, id: AccessibilityID.inspectorJoystickModePicker
        ) {
            if let mode = CoreCommand.JoystickControlMode(rawValue: $0) {
                store.send(.inspector(.setJoystickMode(mode)))
            }
        }
        modes.isEnabled = insp.editableInspector != nil
        return column {
            settingsRow(store.tr("摇杆驱动模式")) { modes }
            if unified && isUnsupportedHardwareMode {
                caption(store.tr("当前设备固件暂不支持硬件指针或滚轮，请先升级固件或改用四向快捷动作。")).identified(
                    AccessibilityID.inspectorJoystickModeSummary)
            } else if showScrollUnavailableNotice {
                settingsRow(store.tr("硬件滚轮需先在「设备与连接 → 硬件与脱机层（高级）」中一次性更新板载摇杆配置，之后即可自动切换。")) {
                    guard let openAdvanced else { return nil }
                    return ActionButton(
                        store.tr("前往高级设置"), AccessibilityID.inspectorJoystickOpenAdvanced, action: openAdvanced)
                }.identified(AccessibilityID.inspectorJoystickScrollNotice)
            } else if unified {
                caption(store.tr("切换方案时自动同步，无需写入固件")).identified(AccessibilityID.inspectorJoystickUnifiedCaption)
            } else {
                caption(modeSummary).identified(AccessibilityID.inspectorJoystickModeSummary)
            }
            if currentMode == "mouse" || currentMode == "scroll" {
                column {
                    if !unified {
                        ActionButton(
                            store.tr(hw.activeJoystickMode == currentMode ? "重新写入固件" : "写入键盘固件"),
                            AccessibilityID.inspectorSyncHardware, enabled: hw.supported && !hw.busy
                        ) {
                            store.send(.v070Hardware(.applyJoystickHardwareMode(mode: currentMode)))
                        }
                    }
                    if hw.supported {
                        row(
                            [("slow", "慢速"), ("standard", "标准"), ("fast", "快速"), ("precise", "精准")].map { code, title in
                                ActionButton(
                                    store.tr(title), AccessibilityID.inspectorMousePreset(code), enabled: !hw.busy,
                                    selected: hw.mouse.preset == code
                                ) { store.send(.v070Hardware(.applyMousePreset(preset: code))) }
                            }, equal: true)
                        hardware.speedRow(inspector: true)
                        hardware.deadzoneRow(inspector: true)
                    } else {
                        caption(store.tr("连接小键盘后可在此调整指针速度与摇杆死区。"))
                    }
                }.identified(AccessibilityID.inspectorV070Card)
            } else if currentMode == "logical_sectors" {
                if !unified && (hw.activeJoystickMode == "mouse" || hw.activeJoystickMode == "scroll") {
                    ActionButton(
                        store.tr("恢复键盘扇区模式"), AccessibilityID.inspectorRestoreSectors, enabled: hw.supported && !hw.busy
                    ) { store.send(.v070Hardware(.applyJoystickHardwareMode(mode: "logical_sectors"))) }
                }
                settingsRow(store.tr("四向摇杆方向")) {
                    choice(
                        [("North", "上"), ("West", "左"), ("South", "下"), ("East", "右")],
                        selected: insp.selectedJoystickDirection, id: AccessibilityID.inspectorJoystickDirectionPicker
                    ) {
                        if let direction = CoreCommand.JoystickDirection8(rawValue: $0) {
                            store.send(.canvas(.selectJoystickDirection(direction)))
                        }
                    }
                }
                if hw.supported { hardware.deadzoneRow(inspector: true) }
                if agentKind == .antigravity {
                    preset("双滚轮预设", AccessibilityID.inspectorJoystickPresetDualScroll, .dualScrollProjectsAndChat)
                }
                preset("摇杆鼠标 + 旋钮滚轮", AccessibilityID.inspectorJoystickPresetMousePointer, .mousePointerAndScroll)
            }
        }
    }

    private func session(_ slot: Int) -> NSView {
        let item = store.sessionStrip.sessionSlots.first { $0.slotIndex == slot }
        let title = item?.title.isEmpty == false ? item!.title : store.tr("等待关联活跃会话")
        return column {
            sectionTitle(store.tr("实时会话槽位（自动跟灯）"))
            UITheme.label(title, lines: 0)
            if let detail = item?.statusDetail, !detail.isEmpty { caption(detail) }
            ActionButton(store.tr("立即跳转到此会话"), AccessibilityID.inspectorSessionJump) {
                if let index = UInt(exactly: slot) { store.send(.sessionStrip(.activateSlot(index))) }
            }
            if item?.isUnreadBlueDot == true {
                ActionButton(store.tr("已读熄灯"), AccessibilityID.inspectorSessionAcknowledge) {
                    store.send(.sessionStrip(.acknowledgeAllCompleted))
                }
            }
        }
    }

    private func shortcut(_ edit: EditableInspectorModel) -> NSView {
        column {
            row(
                [
                    sectionTitle(store.tr("自定义快捷键映射")),
                    ActionButton(store.tr("设为 Fn 听写键"), AccessibilityID.inspectorBindFnKey) {
                        store.send(.inspector(.bindAppleFnKey))
                    },
                    ActionButton(store.tr("设为空键"), AccessibilityID.inspectorClearSlot) {
                        store.send(.inspector(.unassignSelectedSlot))
                    },
                ], stretch: 0)
            if edit.shortcutRecorder.isRecording {
                let buttons = ["r", "k", "l"].map { key in
                    ActionButton("⌘" + key.uppercased(), AccessibilityID.inspectorShortcutQuickChord(key)) {
                        store.send(.inspector(.captureShortcutChord(key: key, modifiers: [.command])))
                        store.send(.inspector(.commitRecordedShortcut))
                    }
                }
                row(
                    buttons + [
                        ActionButton(store.tr("取消"), AccessibilityID.inspectorShortcutRecorderCancel) {
                            store.send(.inspector(.cancelShortcutRecording))
                        }
                    ]
                ).identified(AccessibilityID.inspectorShortcutRecorder).withAccessibilityValue("recording")
            } else {
                ActionButton(
                    store.tr("点击录制键盘快捷键…") + "   " + edit.shortcutRecorder.previewBadge,
                    AccessibilityID.inspectorShortcutRecorder, symbol: "keyboard"
                ) { store.send(.inspector(.startShortcutRecording)) }
                .withAccessibilityValue(edit.shortcutRecorder.previewBadge)
            }
        }
    }

    private func glyphs(_ edit: EditableInspectorModel) -> NSView {
        let search = InputField(
            store.tr("搜索图标…"), text: edit.keycapSearchQuery, id: AccessibilityID.inspectorKeycapSearch
        ) { store.send(.inspector(.setKeycapSearchQuery($0))) }
        let results = LiveSection { [weak search] in
            guard let edit = store.inspector.editableInspector else { return NSView() }
            let buttons = edit.filteredKeycaps.map { item in
                let cap = CodexKeycapId(rustVariant: item.keycapId)
                let button = ActionButton(
                    item.shortLabel, AccessibilityID.inspectorKeycapGlyph(item.keycapId),
                    enabled: cap.rustVariant == item.keycapId, selected: item.isSelected
                ) {
                    store.send(
                        .inspector(.applyKeycapIcon(keycap: cap, bindDefaultAction: edit.bindKeycapDefaultActionOnSelect)))
                }
                button.keycap = cap
                button.buttonHeight = 52
                button.toolTip = item.shortLabel
                return button
            }
            search?.submit = buttons.first?.perform
            return gridRows(buttons, columns: 6)
        }
        return column {
            row([sectionTitle(store.tr("键帽丝印图标")), search], stretch: 1)
            results
        }
    }

    private func actions(_ edit: EditableInspectorModel) -> NSView {
        let search = InputField(
            store.tr("搜索动作名称…"), text: edit.actionSearchQuery, id: AccessibilityID.inspectorActionSearch
        ) { store.send(.inspector(.setActionSearchQuery($0))) }
        search.submit = {
            if let first = store.inspector.editableInspector?.filteredActions.first {
                store.send(.inspector(.assignCatalogAction(first.actionId)))
            }
        }
        return column {
            search
            LiveSection {
                guard let edit = store.inspector.editableInspector else { return NSView() }
                return column {
                    for action in edit.filteredActions.prefix(16) {
                        ActionButton(
                            action.name + " · " + action.category, AccessibilityID.inspectorCatalogAction(action.actionId),
                            selected: edit.boundActionId == action.actionId
                        ) { store.send(.inspector(.assignCatalogAction(action.actionId))) }
                    }
                }
            }
        }
    }
}

class LibrarySheet: FormStack {
    init(title: String, id: String) {
        super.init([], spacing: 14, inset: 20)
        identified(id)
        let close = ActionButton("×", AccessibilityID.modalClose) { [weak self] in self?.dismiss() }
        close.keyEquivalent = "\u{1b}"
        addSubview(row([sectionTitle(title), close], stretch: 0))
    }
    func dismiss() {
        if let window { window.sheetParent?.endSheet(window) }
    }
}

final class ClassicActionLibrarySheet: LibrarySheet {
    init(store: CoreStore) {
        super.init(
            title: store.tr("全部可用动作库") + " · " + store.sidebar.selectedDisplayName,
            id: AccessibilityID.modalActionLibrary)
        guard let edit = store.inspector.editableInspector else { return }
        addSubview(
            row(
                [
                    InputField(
                        store.tr("搜索动作名称…"), text: edit.actionSearchQuery, id: AccessibilityID.modalActionLibrarySearch
                    ) { store.send(.inspector(.setActionSearchQuery($0))) },
                    LiveSection {
                        guard let current = store.inspector.editableInspector else { return NSView() }
                        let categories = [store.tr("全部")] + current.availableCategories.filter { $0 != "全部" && $0 != "All" }
                        return SelectDropdown(
                            options: categories.map { SelectOption(value: $0, title: $0) },
                            selection: current.actionCategoryFilter, minTriggerWidth: 132
                        ) { store.send(.inspector(.setActionCategoryFilter($0))) }.identified(
                            AccessibilityID.modalActionLibraryCategory)
                    },
                ], stretch: 0))
        addSubview(
            LiveSection { [weak self] in
                settingsCard {
                    for action in store.inspector.editableInspector?.filteredActions ?? [] {
                        settingsRow(action.name, subtitle: action.category + " · " + action.detail, showsDivider: true)
                        {
                            let button = ActionButton(
                                store.tr(action.isCurrentlyBound ? "已绑定" : "绑定"),
                                AccessibilityID.modalActionLibraryBind(action.actionId)
                            ) { [weak self] in
                                store.send(.inspector(.assignCatalogAction(action.actionId)))
                                self?.dismiss()
                            }
                            button.plain = action.isCurrentlyBound
                            return button
                        }
                    }
                }
            })
    }
}

final class ClassicMacroAndMultiLibrarySheet: LibrarySheet {
    init(store: CoreStore) {
        super.init(title: store.tr("键盘宏与四分支动作"), id: AccessibilityID.modalMacroLibrary)
        addSubview(
            row([
                ActionButton(store.tr("+ 新建宏…"), AccessibilityID.modalMacroLibraryNewMacro) { [weak self] in
                    self?.dismiss()
                    store.send(.editor(.openMacroEditor(macroId: nil)))
                },
                ActionButton(store.tr("+ 新建四分支…"), AccessibilityID.modalMacroLibraryNewMulti) { [weak self] in
                    self?.dismiss()
                    store.send(.editor(.openMultiEditor(multiId: nil)))
                },
            ]))
        guard let edit = store.inspector.editableInspector else { return }
        for multi in [false, true] {
            addSubview(sectionTitle(store.tr(multi ? "四分支复用动作 (Multi)" : "键盘宏序列")))
            let items = multi ? edit.multis : edit.macros
            addSubview(
                settingsCard {
                    if items.isEmpty { settingsRow(store.tr(multi ? "暂无四分支复用动作" : "暂无已保存的键盘宏")) }
                    for item in items {
                        settingsRow(
                            item.name, subtitle: item.stepOrBranchSummary + " · " + item.referenceSummary,
                            showsDivider: true
                        ) {
                            let editID =
                                multi
                                ? AccessibilityID.modalMacroLibraryEditMulti(item.id)
                                : AccessibilityID.modalMacroLibraryEditMacro(item.id)
                            let bindID =
                                multi
                                ? AccessibilityID.modalMacroLibraryBindMulti(item.id)
                                : AccessibilityID.modalMacroLibraryBindMacro(item.id)
                            return row([
                                ActionButton(store.tr("编辑"), editID) { [weak self] in
                                    self?.dismiss()
                                    store.send(
                                        .editor(
                                            multi
                                                ? .openMultiEditor(multiId: item.id)
                                                : .openMacroEditor(macroId: item.id)))
                                },
                                ActionButton(store.tr("绑定"), bindID) { [weak self] in
                                    store.send(
                                        .editor(
                                            multi
                                                ? .multiBindExisting(multiId: item.id)
                                                : .macroBindExisting(macroId: item.id)))
                                    self?.dismiss()
                                },
                            ])
                        }
                    }
                })
        }
    }
}
