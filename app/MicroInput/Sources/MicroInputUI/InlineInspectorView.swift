import SwiftUI

struct CreatorMicroInlineInspectorView: View {
    let store: CoreStore
    let agentKind: AgentProfileKind
    var onOpenFullActionLibrary: () -> Void
    var onOpenMacroLibrary: () -> Void
    var onOpenAdvancedHardwareSettings: (() -> Void)? = nil

    var body: some View {
        let insp = store.inspector
        let locale = store.locale
        let slot = insp.selectedLogicalSlot
        let isTaskRole = (slot < 6) && (insp.selectedSlotRole == "TaskKey") && agentKind.supportsLiveSessionSlots
        let layerIdentity = "\(insp.selectedProfileId ?? "")-\(insp.inspectorLayerName)"
        let controlGroupIdentity: String = {
            if insp.selectedSurface.hasPrefix("Encoder") || (13...15).contains(slot) {
                return "\(layerIdentity)-encoder"
            }
            if insp.selectedSurface == "Joystick" || (16...19).contains(slot) {
                return "\(layerIdentity)-joystick"
            }
            if slot == 10 || slot == 11 {
                return "\(layerIdentity)-bottom-\(insp.bottomRowLayout)"
            }
            if slot < 6 {
                return "\(layerIdentity)-top6"
            }
            return "\(layerIdentity)-action"
        }()

        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    Text(titleForSlot(slot: slot, isSplit: insp.bottomRowLayout == "split", insp: insp, locale: locale))
                        .font(SwiftTheme.heading)
                        .foregroundStyle(SwiftTheme.textPrimary)
                    Spacer(minLength: 4)
                    Text("\(insp.selectedDisplayName) · \(insp.inspectorLayerName)")
                        .font(SwiftTheme.micro)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(SwiftTheme.subtleSurface))
                        .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                        .foregroundStyle(SwiftTheme.textPrimary)
                    Text(store.tr(insp.isProtectedLayer ? "原生直通" : (isTaskRole ? "会话键" : "动作键")))
                        .font(SwiftTheme.micro)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(SwiftTheme.subtleSurface))
                        .foregroundStyle(SwiftTheme.textSecondary)
                }
                Text(boundSummaryText(insp: insp, slot: slot, locale: locale))
                    .font(SwiftTheme.bodyMedium)
                    .foregroundStyle(SwiftTheme.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 14)
            .id("inspector-header-\(layerIdentity)")

            Rectangle().fill(SwiftTheme.hairlineBorder).frame(height: 1)

            if let lock = insp.protectedLock {
                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("\(lock.ownerClientName) · \(lock.lockBadgeText)")
                            .font(SwiftTheme.bodySemibold)
                            .foregroundStyle(SwiftTheme.textPrimary)
                        Text(lock.explanationText)
                            .font(SwiftTheme.caption)
                            .foregroundStyle(SwiftTheme.textSecondary)
                    }
                    Spacer(minLength: 8)
                    Button(lock.unlockButtonTitle) {
                        store.send(.canvas(.unlockBySwitchingOrCreatingCustomLayer))
                    }
                    .surfaceButton(.primary)
                    .accessibilityIdentifier(AccessibilityID.inspectorUnlockProtected)
                }
                .padding(14)
                .background(SwiftTheme.subtleSurface)
                Rectangle().fill(SwiftTheme.hairlineBorder).frame(height: 1)
            }

            let edit = insp.editableInspector ?? EditableInspectorModel()
            let hasEditable = (insp.editableInspector != nil)
            let isJoystickSurface = (16...19).contains(slot) || insp.selectedSurface == "Joystick"
            let showActionControls = hasEditable && !isTaskRole && (!isJoystickSurface || edit.joystickMode == "logical_sectors")
            let showGlyphGrid = showActionControls && slot < 13
            let showTaskControls = hasEditable && isTaskRole

            ScrollViewReader { scrollProxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        Color.clear
                            .frame(height: 0)
                            .id("inspector-scroll-top")

                        if hasEditable || (13...19).contains(slot) || insp.selectedSurface.hasPrefix("Encoder") || insp.selectedSurface == "Joystick" {
                            slotSpecificControls(slot: slot, isTaskRole: isTaskRole, insp: insp, locale: locale)
                                .id(controlGroupIdentity)
                        }

                        if showTaskControls {
                            SessionSlotExplanationSection(store: store, slot: slot, locale: locale)
                        }

                        VStack(alignment: .leading, spacing: 14) {
                            customShortcutInspectorCard(edit: edit, locale: locale)
                            KeycapGlyphGridSectionView(
                                store: store,
                                locale: locale,
                                isVisible: showGlyphGrid,
                                keycapSearchQuery: edit.keycapSearchQuery,
                                filteredKeycaps: edit.filteredKeycaps,
                                bindDefaultAction: edit.bindKeycapDefaultActionOnSelect
                            )
                            .equatable()
                            .frame(maxHeight: showGlyphGrid ? .infinity : 0)
                            .clipped()
                            .opacity(showGlyphGrid ? 1 : 0)

                            AgentActionCatalogSectionView(
                                store: store,
                                locale: locale,
                                isVisible: showActionControls,
                                boundActionId: edit.boundActionId,
                                actionSearchQuery: edit.actionSearchQuery,
                                filteredActions: Array(edit.filteredActions.prefix(16))
                            )
                            .equatable()
                        }
                        .frame(maxHeight: showActionControls ? .infinity : 0)
                        .clipped()
                        .opacity(showActionControls ? 1 : 0)
                        .allowsHitTesting(showActionControls)
                    }
                    .padding(16)
                }
                .onChange(of: layerIdentity) { _, _ in
                    scrollProxy.scrollTo("inspector-scroll-top", anchor: .top)
                }
            }
            .opacity(hasEditable || insp.isProtectedLayer ? 1 : 0)
            .allowsHitTesting(hasEditable || insp.isProtectedLayer)

            Rectangle().fill(SwiftTheme.hairlineBorder).frame(height: 1)

            HStack(spacing: 8) {
                Button(store.tr("更多动作…")) {
                    onOpenFullActionLibrary()
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.inspectorMoreActions)

                Button(store.tr("绑定宏…")) {
                    onOpenMacroLibrary()
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.inspectorBindMacro)

                Spacer()
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
            .background(SwiftTheme.surface)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.inspectorRoot)
    }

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

    @ViewBuilder
    private func slotSpecificControls(slot: Int, isTaskRole: Bool, insp: InspectorSliceModel, locale: ResolvedLocale) -> some View {
        if slot < 6 && agentKind.supportsLiveSessionSlots {
            VStack(alignment: .leading, spacing: 6) {
                Text(store.tr("按键用途"))
                    .font(SwiftTheme.captionMedium)
                    .foregroundStyle(SwiftTheme.textSecondary)
                Picker(
                    store.tr("按键用途"),
                    selection: Binding(
                        get: { isTaskRole ? "TaskKey" : "ActionKey" },
                        set: {
                            guard let value = CoreCommand.KeycapRole(rawValue: $0) else { return }
                            store.send(.inspector(.setSlotRole(value)))
                        }
                    )
                ) {
                    Text(store.tr("会话键（自动跟灯）")).tag("TaskKey")
                    Text(store.tr("普通动作键")).tag("ActionKey")
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .accessibilityIdentifier(AccessibilityID.inspectorSlotRolePicker)
            }
        } else if slot == 10 || slot == 11 {
            VStack(alignment: .leading, spacing: 10) {
                Toggle(
                    store.tr("拆分为两个按键（1U + 1U）"),
                    isOn: Binding(
                        get: { insp.bottomRowLayout == "split" },
                        set: { store.send(.canvas(.setBottomRowLayout($0 ? .split : .merged))) }
                    )
                )
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true))
                .accessibilityIdentifier(AccessibilityID.inspectorBottomRowSplitToggle)

                if insp.bottomRowLayout == "split" {
                    Picker(
                        store.tr("底行按键"),
                        selection: Binding(
                            get: { slot },
                            set: {
                                guard let index = UInt32(exactly: $0) else { return }
                                store.send(.canvas(.selectLogicalSlot(index)))
                            }
                        )
                    ) {
                        Text(store.tr("左键（开关 11）")).tag(10)
                        Text(store.tr("中键（开关 12）")).tag(11)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .accessibilityIdentifier(AccessibilityID.inspectorBottomRowKeyPicker)
                }
            }
        } else if (13...15).contains(slot) || insp.selectedSurface.hasPrefix("Encoder") {
            let encoderSurface: String = {
                if ["EncoderCcw", "EncoderCw", "EncoderPress", "EncoderHold"].contains(insp.selectedSurface) {
                    return insp.selectedSurface
                }
                return slot == 13 ? "EncoderCcw" : (slot == 14 ? "EncoderCw" : "EncoderPress")
            }()
            VStack(alignment: .leading, spacing: 8) {
                Text(store.tr("无极旋钮动作方向"))
                    .font(SwiftTheme.captionMedium)
                    .foregroundStyle(SwiftTheme.textSecondary)
                Picker(
                    store.tr("旋钮方向"),
                    selection: Binding(
                        get: { encoderSurface },
                        set: {
                            guard let value = CoreCommand.ControlSurfaceId(rawValue: $0) else { return }
                            store.send(.canvas(.selectSurface(value)))
                        }
                    )
                ) {
                    Text(store.tr("左旋")).tag("EncoderCcw")
                    Text(store.tr("右旋")).tag("EncoderCw")
                    Text(store.tr("短按")).tag("EncoderPress")
                    Text(store.tr("长按")).tag("EncoderHold")
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .accessibilityIdentifier(AccessibilityID.inspectorEncoderSurfacePicker)

                VStack(alignment: .leading, spacing: 6) {
                    Button(store.tr("模型选择（直旋模型 · 按下搜会话）")) {
                        store.send(.canvas(.applyKnobJoystickPreset(.modelSelectionAndMouse)))
                    }
                    .surfaceButton(.primary)
                    .accessibilityIdentifier(AccessibilityID.inspectorPresetModelSelection)

                    if agentKind == .codex {
                        HStack(spacing: 8) {
                            Button(store.tr("滚动对话预设")) {
                                store.send(.canvas(.applyKnobJoystickPreset(.codexScrollChatAndBottom)))
                            }
                            .surfaceButton(.secondary)
                            .accessibilityIdentifier(AccessibilityID.inspectorPresetCodexScrollChat)
                            Button(store.tr("调整推理档位")) {
                                store.send(.canvas(.applyKnobJoystickPreset(.codexReasoningEffortAndSpeed)))
                            }
                            .surfaceButton(.secondary)
                            .accessibilityIdentifier(AccessibilityID.inspectorPresetCodexReasoningEffort)
                        }
                    } else if agentKind == .antigravity {
                        HStack(spacing: 8) {
                            Button(store.tr("切活跃/蓝点会话")) {
                                store.send(.canvas(.applyKnobJoystickPreset(.cycleWorkingAndBlueDot)))
                            }
                            .surfaceButton(.secondary)
                            .accessibilityIdentifier(AccessibilityID.inspectorPresetCycleWorkingBlueDot)
                            Button(store.tr("双滚轮预设")) {
                                store.send(.canvas(.applyKnobJoystickPreset(.dualScrollProjectsAndChat)))
                            }
                            .surfaceButton(.secondary)
                            .accessibilityIdentifier(AccessibilityID.inspectorPresetDualScroll)
                        }
                    }
                    Button(store.tr("摇杆鼠标 + 旋钮滚轮")) {
                        store.send(.canvas(.applyKnobJoystickPreset(.mousePointerAndScroll)))
                    }
                    .surfaceButton(.secondary)
                    .accessibilityIdentifier(AccessibilityID.inspectorPresetMousePointerAndScroll)
                }
            }
        } else if (16...19).contains(slot) || insp.selectedSurface == "Joystick" {
            let isEditable = insp.editableInspector != nil
            let currentMode = insp.editableInspector?.joystickMode ?? "logical_sectors"
            let modeSummary = insp.editableInspector?.joystickModeSummary ?? ""
            let mouseSupported = insp.editableInspector?.v070HardwareMouseSupported ?? true
            let isUnsupportedHardwareMode = !mouseSupported && (currentMode == "mouse" || currentMode == "scroll")
            let hw = store.v070Hardware
            let unified = store.sidebar.unifiedProfileMode
            let showScrollUnavailableNotice = unified && currentMode == "scroll" && !store.sidebar.scrollChannelAvailable

            VStack(alignment: .leading, spacing: 8) {
                Text(store.tr("摇杆驱动模式"))
                    .font(SwiftTheme.captionMedium)
                    .foregroundStyle(SwiftTheme.textSecondary)
                Picker(
                    store.tr("摇杆驱动模式"),
                    selection: Binding(
                        get: { currentMode },
                        set: {
                            guard let value = CoreCommand.JoystickControlMode(rawValue: $0) else { return }
                            store.send(.inspector(.setJoystickMode(value)))
                        }
                    )
                ) {
                    if unified {
                        Text(store.tr("四向快捷动作")).tag("logical_sectors")
                        Text(store.tr("硬件鼠标指针")).tag("mouse")
                        Text(store.tr("硬件滚轮")).tag("scroll")
                        Text(store.tr("保留来源")).tag("source")
                    } else {
                        Text(store.tr("宿主逻辑扇区")).tag("logical_sectors")
                        Text(store.tr("硬件 MOUSE")).tag("mouse")
                        Text(store.tr("硬件 SCROLL")).tag("scroll")
                        Text(store.tr("保留来源")).tag("source")
                    }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .disabled(!isEditable)
                .accessibilityIdentifier(AccessibilityID.inspectorJoystickModePicker)

                if unified {
                    if isUnsupportedHardwareMode {
                        Text(store.tr("当前设备固件暂不支持硬件指针或滚轮，请先升级固件或改用四向快捷动作。"))
                            .font(SwiftTheme.micro)
                            .foregroundStyle(SwiftTheme.textPrimary)
                            .padding(8)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(SwiftTheme.cautionSoft))
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier(AccessibilityID.inspectorJoystickModeSummary)
                    } else if showScrollUnavailableNotice {
                        HStack(alignment: .center, spacing: 10) {
                            Image(systemName: "info.circle")
                                .font(.system(size: 13, weight: .medium))
                                .foregroundStyle(SwiftTheme.textSecondary)
                            Text(store.tr("硬件滚轮需先在「设备与连接 → 硬件与脱机层（高级）」中一次性更新板载摇杆配置，之后即可自动切换。"))
                                .font(SwiftTheme.micro)
                                .foregroundStyle(SwiftTheme.textPrimary)
                                .fixedSize(horizontal: false, vertical: true)
                            if let onOpenAdvancedHardwareSettings {
                                Spacer(minLength: 4)
                                Button(store.tr("前往高级设置")) {
                                    onOpenAdvancedHardwareSettings()
                                }
                                .surfaceButton(.secondary)
                                .accessibilityIdentifier(AccessibilityID.inspectorJoystickOpenAdvanced)
                            }
                        }
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.cautionSoft))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                        .accessibilityElement(children: .contain)
                        .accessibilityIdentifier(AccessibilityID.inspectorJoystickScrollNotice)
                    } else {
                        Text(store.tr("切换方案时自动同步，无需写入固件"))
                            .font(SwiftTheme.micro)
                            .foregroundStyle(SwiftTheme.textSecondary)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier(AccessibilityID.inspectorJoystickUnifiedCaption)
                    }
                } else if !modeSummary.isEmpty {
                    Text(modeSummary)
                        .font(SwiftTheme.micro)
                        .foregroundStyle(isUnsupportedHardwareMode ? SwiftTheme.textPrimary : SwiftTheme.textSecondary)
                        .padding(isUnsupportedHardwareMode ? 8 : 0)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .fill(isUnsupportedHardwareMode ? SwiftTheme.cautionSoft : Color.clear)
                        )
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier(AccessibilityID.inspectorJoystickModeSummary)
                }

                if currentMode == "mouse" || currentMode == "scroll" {
                    if unified {
                        VStack(alignment: .leading, spacing: 10) {
                            Text(store.tr(currentMode == "mouse" ? "硬件鼠标指针" : "硬件滚轮"))
                                .font(SwiftTheme.bodyMedium)
                                .foregroundStyle(SwiftTheme.textPrimary)

                            if hw.supported {
                                HStack(spacing: 6) {
                                    Text(store.tr("速度档位")).font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textSecondary)
                                    Spacer(minLength: 4)
                                    ForEach([("slow", "慢速"), ("standard", "标准"), ("fast", "快速"), ("precise", "精准")], id: \.0) { presetId, title in
                                        Button(store.tr(title)) {
                                            store.send(.v070Hardware(.applyMousePreset(preset: presetId)))
                                        }
                                        .surfaceButton(hw.mouse.preset == presetId ? .primary : .secondary)
                                        .disabled(hw.busy)
                                        .accessibilityIdentifier(AccessibilityID.inspectorMousePreset(presetId))
                                        .accessibilityAddTraits(hw.mouse.preset == presetId ? .isSelected : [])
                                    }
                                }
                                InspectorJoystickStickSpeedRow(store: store, hw: hw)
                                InspectorJoystickDeadzoneRow(store: store, hw: hw)
                            } else {
                                Text(store.tr("连接小键盘后可在此调整指针速度与摇杆死区。"))
                                    .font(SwiftTheme.micro)
                                    .foregroundStyle(SwiftTheme.textSecondary)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.subtleSurface))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                        .accessibilityElement(children: .contain)
                        .accessibilityIdentifier(AccessibilityID.inspectorV070Card)
                    } else {
                        let isSynced = hw.activeJoystickMode == currentMode
                        let modeTitle = store.tr(currentMode == "mouse" ? "0.7.0 硬件鼠标指针" : "0.7.0 硬件模拟滚轮")
                        VStack(alignment: .leading, spacing: 10) {
                            HStack(spacing: 8) {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(modeTitle).font(SwiftTheme.bodyMedium).foregroundStyle(SwiftTheme.textPrimary)
                                    Text(store.tr(hw.supported ? (isSynced ? "小键盘当前档位已同步此硬件模式" : "待写入小键盘当前档位固件") : "离线草稿已保存；接入 0.7.0+ 固件后可一键写入键盘"))
                                        .font(SwiftTheme.micro)
                                        .foregroundStyle(SwiftTheme.textSecondary)
                                }
                                Spacer(minLength: 6)
                                Button(store.tr(isSynced ? "重新写入固件" : "写入键盘固件")) {
                                    store.send(.v070Hardware(.applyJoystickHardwareMode(mode: currentMode)))
                                }
                                .surfaceButton(isSynced ? .secondary : .primary)
                                .disabled(!hw.supported || hw.busy)
                                .accessibilityIdentifier(AccessibilityID.inspectorSyncHardware)
                            }

                            if hw.supported {
                                HStack(spacing: 6) {
                                    Text(store.tr("速度档位")).font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textSecondary)
                                    Spacer(minLength: 4)
                                    ForEach([("slow", "慢速"), ("standard", "标准"), ("fast", "快速"), ("precise", "精准")], id: \.0) { presetId, title in
                                        Button(store.tr(title)) {
                                            store.send(.v070Hardware(.applyMousePreset(preset: presetId)))
                                        }
                                        .surfaceButton(hw.mouse.preset == presetId ? .primary : .secondary)
                                        .disabled(hw.busy)
                                        .accessibilityIdentifier(AccessibilityID.inspectorMousePreset(presetId))
                                        .accessibilityAddTraits(hw.mouse.preset == presetId ? .isSelected : [])
                                    }
                                }
                                InspectorJoystickStickSpeedRow(store: store, hw: hw)
                                InspectorJoystickDeadzoneRow(store: store, hw: hw)
                            }

                            Text(store.tr("摇杆全层固定为纯硬件高速鼠标指针，任何时候推动摇杆均直接高速移动光标，不拦截或抢占方向。"))
                                .font(SwiftTheme.micro)
                                .foregroundStyle(SwiftTheme.textSecondary)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        .padding(12)
                        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.subtleSurface))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                        .accessibilityElement(children: .contain)
                        .accessibilityIdentifier(AccessibilityID.inspectorV070Card)
                    }
                } else if currentMode == "logical_sectors" {
                    if !unified, hw.activeJoystickMode == "mouse" || hw.activeJoystickMode == "scroll" {
                        let hwTag = hw.activeJoystickMode == "mouse" ? "MOUSE" : "SCROLL"
                        HStack(spacing: 8) {
                            Text(locale == .en ? "Keypad firmware is still in hardware \(hwTag) mode" : "当前键盘固件仍处于硬件 \(hwTag) 模式")
                                .font(SwiftTheme.micro)
                                .foregroundStyle(SwiftTheme.textSecondary)
                            Spacer(minLength: 4)
                            Button(store.tr("恢复键盘扇区模式")) {
                                store.send(.v070Hardware(.applyJoystickHardwareMode(mode: "logical_sectors")))
                            }
                            .surfaceButton(.secondary)
                            .disabled(!hw.supported || hw.busy)
                            .accessibilityIdentifier(AccessibilityID.inspectorRestoreSectors)
                        }
                        .padding(10)
                        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.subtleSurface))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                    }

                    Text(store.tr("四向摇杆方向"))
                        .font(SwiftTheme.captionMedium)
                        .foregroundStyle(SwiftTheme.textSecondary)
                    Picker(
                        store.tr("摇杆方向"),
                        selection: Binding(
                            get: { insp.selectedJoystickDirection },
                            set: {
                                guard let value = CoreCommand.JoystickDirection8(rawValue: $0) else { return }
                                store.send(.canvas(.selectJoystickDirection(value)))
                            }
                        )
                    ) {
                        Text(store.tr("上")).tag("North")
                        Text(store.tr("左")).tag("West")
                        Text(store.tr("下")).tag("South")
                        Text(store.tr("右")).tag("East")
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .accessibilityIdentifier(AccessibilityID.inspectorJoystickDirectionPicker)

                    if hw.supported {
                        InspectorJoystickDeadzoneRow(store: store, hw: hw)
                            .padding(.top, 2)
                    }

                    HStack(spacing: 8) {
                        if agentKind == .antigravity {
                            Button(store.tr("滚对话 + 左右切会话")) {
                                store.send(.canvas(.applyKnobJoystickPreset(.dualScrollProjectsAndChat)))
                            }
                            .surfaceButton(.secondary)
                            .accessibilityIdentifier(AccessibilityID.inspectorJoystickPresetDualScroll)
                        }
                        Button(store.tr("摇杆鼠标 + 旋钮滚轮")) {
                            store.send(.canvas(.applyKnobJoystickPreset(.mousePointerAndScroll)))
                        }
                        .surfaceButton(.secondary)
                        .accessibilityIdentifier(AccessibilityID.inspectorJoystickPresetMousePointer)
                    }
                }
            }
        }
    }

    private func customShortcutInspectorCard(edit: EditableInspectorModel, locale: ResolvedLocale) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Text(store.tr("自定义快捷键映射"))
                    .font(SwiftTheme.captionMedium)
                    .foregroundStyle(SwiftTheme.textSecondary)
                Spacer()
                Button(store.tr("设为 Fn 听写键")) {
                    store.send(.inspector(.bindAppleFnKey))
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.inspectorBindFnKey)

                Button(store.tr("设为空键")) {
                    store.send(.inspector(.unassignSelectedSlot))
                }
                .surfaceButton(.ghost)
                .accessibilityIdentifier(AccessibilityID.inspectorClearSlot)
            }

            if edit.shortcutRecorder.isRecording {
                HStack(spacing: 8) {
                    Text(store.tr("录制："))
                        .font(SwiftTheme.captionMedium)
                        .foregroundStyle(SwiftTheme.textPrimary)
                    ForEach([("r", "⌘R"), ("k", "⌘K"), ("l", "⌘L")], id: \.0) { key, label in
                        Button(label) {
                            store.send(.inspector(.captureShortcutChord(key: key, modifiers: [.command])))
                            store.send(.inspector(.commitRecordedShortcut))
                        }
                        .surfaceButton(.secondary)
                        .accessibilityIdentifier(AccessibilityID.inspectorShortcutQuickChord(key))
                    }
                    Spacer()
                    Button(store.tr("取消")) {
                        store.send(.inspector(.cancelShortcutRecording))
                    }
                    .surfaceButton(.ghost)
                    .accessibilityIdentifier(AccessibilityID.inspectorShortcutRecorderCancel)
                }
                .padding(10)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(SwiftTheme.subtleSurface)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(SwiftTheme.hairlineBorder, lineWidth: 1)
                )
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier(AccessibilityID.inspectorShortcutRecorder)
                .accessibilityValue("recording")
            } else {
                Button {
                    store.send(.inspector(.startShortcutRecording))
                } label: {
                    HStack {
                        Image(systemName: "keyboard")
                            .foregroundStyle(SwiftTheme.textSecondary)
                        Text(
                            edit.shortcutRecorder.previewBadge.isEmpty
                                ? store.tr("点击录制键盘快捷键…")
                                : (locale == .en ? "Recorded: \(edit.shortcutRecorder.previewBadge)" : "已录制：\(edit.shortcutRecorder.previewBadge)")
                        )
                        .font(SwiftTheme.caption)
                        .foregroundStyle(SwiftTheme.textPrimary)
                        Spacer()
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(SwiftTheme.subtleSurface)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .stroke(SwiftTheme.hairlineBorder, lineWidth: 1)
                    )
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .accessibilityIdentifier(AccessibilityID.inspectorShortcutRecorder)
                .accessibilityValue(edit.shortcutRecorder.previewBadge)
            }
        }
    }

}

private struct SessionSlotExplanationSection: View {
    let store: CoreStore
    let slot: Int
    let locale: ResolvedLocale

    var body: some View {
        let ss = store.sessionStrip
        let sessionSlot = ss.sessionSlots.first(where: { $0.slotIndex == slot })
        let slotTitle = sessionSlot?.title.isEmpty == false ? sessionSlot!.title : store.tr("等待关联活跃会话")
        VStack(alignment: .leading, spacing: 10) {
            Text(store.tr("实时会话槽位（自动跟灯）"))
                .font(SwiftTheme.bodySemibold)
                .foregroundStyle(SwiftTheme.textPrimary)
            Text(locale == .en ? "Current slot: \(slotTitle)" : "当前槽位：\(slotTitle)")
                .font(SwiftTheme.caption)
                .foregroundStyle(SwiftTheme.textSecondary)
            if let detail = sessionSlot?.statusDetail, !detail.isEmpty {
                Text(detail)
                    .font(SwiftTheme.micro)
                    .foregroundStyle(SwiftTheme.sessionDetailColor(for: sessionSlot?.kind))
                    .fixedSize(horizontal: false, vertical: true)
                    .help(detail)
            }
            HStack(spacing: 8) {
                Button(store.tr("立即跳转到此会话")) {
                    guard let index = UInt(exactly: slot) else { return }
                    store.send(.sessionStrip(.activateSlot(index)))
                }
                .surfaceButton(.primary)
                .accessibilityIdentifier(AccessibilityID.inspectorSessionJump)

                if sessionSlot?.isUnreadBlueDot == true {
                    Button(store.tr("标为已读熄灯")) {
                        store.send(.sessionStrip(.acknowledgeAllCompleted))
                    }
                    .surfaceButton(.secondary)
                    .accessibilityIdentifier(AccessibilityID.inspectorSessionAcknowledge)
                }
            }
        }
        .padding(14)
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(SwiftTheme.subtleSurface)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .stroke(SwiftTheme.hairlineBorder, lineWidth: 1)
        )
    }
}

private struct KeycapGlyphGridSectionView: View, Equatable {
    let store: CoreStore
    let locale: ResolvedLocale
    let isVisible: Bool
    let keycapSearchQuery: String
    let filteredKeycaps: [KeycapCatalogItemModel]
    let bindDefaultAction: Bool

    nonisolated static func == (lhs: KeycapGlyphGridSectionView, rhs: KeycapGlyphGridSectionView) -> Bool {
        if !lhs.isVisible && !rhs.isVisible {
            return lhs.locale == rhs.locale
        }
        return lhs.locale == rhs.locale
            && lhs.isVisible == rhs.isVisible
            && lhs.keycapSearchQuery == rhs.keycapSearchQuery
            && lhs.filteredKeycaps == rhs.filteredKeycaps
            && lhs.bindDefaultAction == rhs.bindDefaultAction
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(L10n.tr("键帽丝印图标", locale))
                    .font(SwiftTheme.captionMedium)
                    .foregroundStyle(SwiftTheme.textSecondary)
                Spacer()
                TextField(
                    L10n.tr("搜索图标…", locale),
                    text: Binding(
                        get: { keycapSearchQuery },
                        set: { store.send(.inspector(.setKeycapSearchQuery($0))) }
                    )
                )
                .textFieldStyle(.roundedBorder)
                .controlSize(.small)
                .frame(width: 128)
                .accessibilityIdentifier(AccessibilityID.inspectorKeycapSearch)
                .onSubmit {
                    if let first = filteredKeycaps.first {
                        let cap = CodexKeycapId(rustVariant: first.keycapId)
                        guard cap.rustVariant == first.keycapId else { return }
                        store.send(.inspector(.applyKeycapIcon(keycap: cap, bindDefaultAction: bindDefaultAction)))
                    }
                }
            }

            LazyVGrid(
                columns: Array(repeating: GridItem(.flexible(), spacing: 6), count: 6),
                spacing: 6
            ) {
                ForEach(filteredKeycaps) { item in
                    KeycapGlyphCellButton(store: store, item: item, bindDefaultAction: bindDefaultAction)
                        .equatable()
                }
            }
        }
    }
}

private struct KeycapGlyphCellButton: View, Equatable {
    let store: CoreStore
    let item: KeycapCatalogItemModel
    let bindDefaultAction: Bool

    nonisolated static func == (lhs: KeycapGlyphCellButton, rhs: KeycapGlyphCellButton) -> Bool {
        lhs.item == rhs.item && lhs.bindDefaultAction == rhs.bindDefaultAction
    }

    var body: some View {
        let cap = CodexKeycapId(rustVariant: item.keycapId)
        Button {
            guard cap.rustVariant == item.keycapId else { return }
            store.send(.inspector(.applyKeycapIcon(keycap: cap, bindDefaultAction: bindDefaultAction)))
        } label: {
            VStack(spacing: 4) {
                InspectorGlyph(keycap: cap)
                    .frame(width: 17, height: 17)
                    .allowsHitTesting(false)
                Text(item.shortLabel)
                    .font(SwiftTheme.caption)
                    .foregroundStyle(item.isSelected ? SwiftTheme.textPrimary : SwiftTheme.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity)
            .frame(minHeight: 56)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(item.isSelected ? SwiftTheme.accentSoft : SwiftTheme.subtleSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .stroke(item.isSelected ? SwiftTheme.textPrimary : SwiftTheme.hairlineBorder, lineWidth: item.isSelected ? 1.5 : 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .help(item.chineseHint)
        .accessibilityIdentifier(AccessibilityID.inspectorKeycapGlyph(item.keycapId))
        .accessibilityAddTraits(item.isSelected ? .isSelected : [])
    }
}

private struct AgentActionCatalogSectionView: View, Equatable {
    let store: CoreStore
    let locale: ResolvedLocale
    let isVisible: Bool
    let boundActionId: String?
    let actionSearchQuery: String
    let filteredActions: [ActionRowModel]

    nonisolated static func == (lhs: AgentActionCatalogSectionView, rhs: AgentActionCatalogSectionView) -> Bool {
        if !lhs.isVisible && !rhs.isVisible {
            return lhs.locale == rhs.locale
        }
        return lhs.locale == rhs.locale
            && lhs.isVisible == rhs.isVisible
            && lhs.boundActionId == rhs.boundActionId
            && lhs.actionSearchQuery == rhs.actionSearchQuery
            && lhs.filteredActions == rhs.filteredActions
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(L10n.tr("常用功能动作", locale))
                .font(SwiftTheme.captionMedium)
                .foregroundStyle(SwiftTheme.textSecondary)

            TextField(
                L10n.tr("搜索动作名称或快捷键…", locale),
                text: Binding(
                    get: { actionSearchQuery },
                    set: { store.send(.inspector(.setActionSearchQuery($0))) }
                )
            )
            .textFieldStyle(.roundedBorder)
            .controlSize(.small)
            .accessibilityIdentifier(AccessibilityID.inspectorActionSearch)
            .onSubmit {
                if let first = filteredActions.first {
                    store.send(.inspector(.assignCatalogAction(first.actionId)))
                }
            }

            LazyVStack(spacing: 4) {
                ForEach(filteredActions) { act in
                    let isBound = act.isCurrentlyBound || (act.actionId == boundActionId)
                    ActionCatalogRowButton(store: store, locale: locale, act: act, isBound: isBound)
                        .equatable()
                }
            }
        }
    }
}

private struct ActionCatalogRowButton: View, Equatable {
    let store: CoreStore
    let locale: ResolvedLocale
    let act: ActionRowModel
    let isBound: Bool

    nonisolated static func == (lhs: ActionCatalogRowButton, rhs: ActionCatalogRowButton) -> Bool {
        lhs.locale == rhs.locale && lhs.act == rhs.act && lhs.isBound == rhs.isBound
    }

    var body: some View {
        Button {
            store.send(.inspector(.assignCatalogAction(act.actionId)))
        } label: {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(act.name)
                        .font(isBound ? SwiftTheme.bodySemibold : SwiftTheme.body)
                        .foregroundStyle(SwiftTheme.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(act.category)
                        .font(SwiftTheme.micro)
                        .foregroundStyle(SwiftTheme.textSecondary)
                }
                Spacer()
                if isBound {
                    Text(L10n.tr("已启用", locale))
                        .font(SwiftTheme.micro)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(SwiftTheme.surface))
                        .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                        .foregroundStyle(SwiftTheme.textPrimary)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(isBound ? SwiftTheme.accentSoft : SwiftTheme.subtleSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .stroke(isBound ? SwiftTheme.textPrimary : SwiftTheme.hairlineBorder, lineWidth: isBound ? 1.5 : 1)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .accessibilityIdentifier(AccessibilityID.inspectorCatalogAction(act.actionId))
        .accessibilityAddTraits(isBound ? .isSelected : [])
    }
}

struct ClassicActionLibrarySheet: View {
    let store: CoreStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let edit = store.inspector.editableInspector
        let selectedDisplayName = store.sidebar.selectedDisplayName
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("\(store.tr("全部可用动作库")) · \(selectedDisplayName)")
                    .font(SwiftTheme.heading)
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer()
                Button {
                    dismiss()
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            if let edit {
                let allCat = store.tr("全部")
                let categories = [allCat] + edit.availableCategories.filter { $0 != "全部" && $0 != "All" }
                HStack(spacing: 10) {
                    TextField(
                        store.tr("搜索动作名称…"),
                        text: Binding(
                            get: { edit.actionSearchQuery },
                            set: { store.send(.inspector(.setActionSearchQuery($0))) }
                        )
                    )
                    .textFieldStyle(.roundedBorder)
                    .accessibilityIdentifier(AccessibilityID.modalActionLibrarySearch)

                    SelectDropdown(
                        options: categories.map { SelectOption(value: $0, title: $0) },
                        selection: Binding(
                            get: { edit.actionCategoryFilter },
                            set: { store.send(.inspector(.setActionCategoryFilter($0))) }
                        ),
                        minTriggerWidth: 132
                    )
                    .accessibilityIdentifier(AccessibilityID.modalActionLibraryCategory)
                }

                ScrollView {
                    SettingsCard {
                        ForEach(Array(edit.filteredActions.enumerated()), id: \.element.id) { idx, act in
                            SettingsRow(
                                act.name,
                                subtitle: "\(act.category) · \(act.detail)",
                                showsDivider: idx + 1 < edit.filteredActions.count
                            ) {
                                Button(store.tr(act.isCurrentlyBound ? "已绑定" : "绑定")) {
                                    store.send(.inspector(.assignCatalogAction(act.actionId)))
                                    dismiss()
                                }
                                .surfaceButton(act.isCurrentlyBound ? .ghost : .secondary)
                                .accessibilityIdentifier(AccessibilityID.modalActionLibraryBind(act.actionId))
                            }
                        }
                    }
                }
                .frame(height: 360)
            }
        }
        .padding(20)
        .frame(width: 620)
        .background(SwiftTheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalActionLibrary)
    }
}

struct ClassicMacroAndMultiLibrarySheet: View {
    let store: CoreStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let edit = store.inspector.editableInspector
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 8) {
                Text(store.tr("键盘宏与四分支动作"))
                    .font(SwiftTheme.heading)
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer()
                Button(store.tr("+ 新建宏…")) {
                    dismiss()
                    store.send(.editor(.openMacroEditor(macroId: nil)))
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.modalMacroLibraryNewMacro)
                Button(store.tr("+ 新建四分支…")) {
                    dismiss()
                    store.send(.editor(.openMultiEditor(multiId: nil)))
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.modalMacroLibraryNewMulti)
                Button {
                    dismiss()
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            if let edit {
                ScrollView {
                    VStack(alignment: .leading, spacing: 20) {
                        VStack(alignment: .leading, spacing: 8) {
                            SettingsSectionHeader(store.tr("键盘宏序列"))
                            SettingsCard {
                                if edit.macros.isEmpty {
                                    SettingsRow(store.tr("暂无已保存的键盘宏"), subtitle: store.tr("点击右上角「新建宏」录制或编写按键序列"))
                                } else {
                                    ForEach(Array(edit.macros.enumerated()), id: \.element.id) { idx, mac in
                                        SettingsRow(
                                            mac.name,
                                            subtitle: "\(mac.stepOrBranchSummary) · \(mac.referenceSummary)",
                                            showsDivider: idx + 1 < edit.macros.count
                                        ) {
                                            HStack(spacing: 6) {
                                                Button(store.tr("编辑")) {
                                                    dismiss()
                                                    store.send(.editor(.openMacroEditor(macroId: mac.id)))
                                                }
                                                .surfaceButton(.ghost)
                                                .accessibilityIdentifier(AccessibilityID.modalMacroLibraryEditMacro(mac.id))
                                                Button(store.tr("绑定")) {
                                                    store.send(.editor(.macroBindExisting(macroId: mac.id)))
                                                    dismiss()
                                                }
                                                .surfaceButton(.secondary)
                                                .accessibilityIdentifier(AccessibilityID.modalMacroLibraryBindMacro(mac.id))
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        VStack(alignment: .leading, spacing: 8) {
                            SettingsSectionHeader(store.tr("四分支复用动作 (Multi)"))
                            SettingsCard {
                                if edit.multis.isEmpty {
                                    SettingsRow(store.tr("暂无四分支复用动作"), subtitle: store.tr("支持同一按键区分单击、双击、长按与单击后按住"))
                                } else {
                                    ForEach(Array(edit.multis.enumerated()), id: \.element.id) { idx, mul in
                                        SettingsRow(
                                            mul.name,
                                            subtitle: "\(mul.stepOrBranchSummary) · \(mul.referenceSummary)",
                                            showsDivider: idx + 1 < edit.multis.count
                                        ) {
                                            HStack(spacing: 6) {
                                                Button(store.tr("编辑")) {
                                                    dismiss()
                                                    store.send(.editor(.openMultiEditor(multiId: mul.id)))
                                                }
                                                .surfaceButton(.ghost)
                                                .accessibilityIdentifier(AccessibilityID.modalMacroLibraryEditMulti(mul.id))
                                                Button(store.tr("绑定")) {
                                                    store.send(.editor(.multiBindExisting(multiId: mul.id)))
                                                    dismiss()
                                                }
                                                .surfaceButton(.secondary)
                                                .accessibilityIdentifier(AccessibilityID.modalMacroLibraryBindMulti(mul.id))
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                .frame(height: 360)
            }
        }
        .padding(20)
        .frame(width: 620)
        .background(SwiftTheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalMacroLibrary)
    }
}
