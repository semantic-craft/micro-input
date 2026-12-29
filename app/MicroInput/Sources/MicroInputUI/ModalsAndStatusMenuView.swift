import AppKit
import SwiftUI

public struct StatusMenuPopoverView: View {
    let store: CoreStore
    var updater: SoftwareUpdateController?
    var onOpenMainWindow: () -> Void
    var onOpenSettings: (() -> Void)?
    var onCheckForUpdates: (() -> Void)?
    var canCheckForUpdates: Bool

    @MainActor
    public init(
        store: CoreStore,
        updater: SoftwareUpdateController? = nil,
        onOpenMainWindow: @escaping () -> Void,
        onOpenSettings: (() -> Void)? = nil,
        onCheckForUpdates: (() -> Void)? = nil,
        canCheckForUpdates: Bool = false
    ) {
        self.store = store
        self.updater = updater
        self.onOpenMainWindow = onOpenMainWindow
        self.onOpenSettings = onOpenSettings
        self.onCheckForUpdates = onCheckForUpdates
        self.canCheckForUpdates = canCheckForUpdates
    }

    public var body: some View {
        let sm = store.statusMenu
        let ss = store.sessionStrip
        let locale = store.locale
        let effectiveUnifiedInbox = sm.unifiedProfileMode && ss.unifiedInboxMode
        let intentBoundSlug = ss.intentBoundAgent?.trimmingCharacters(in: .whitespacesAndNewlines)

        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center, spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(DesktopAgent.displayName(sm.activeProfileName, locale: locale))
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundStyle(SwiftTheme.textPrimary)
                        if sm.showsLockControls && sm.isProfileLocked {
                            Image(systemName: "lock.fill")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundStyle(SwiftTheme.textPrimary)
                        }
                        if effectiveUnifiedInbox, let boundSlug = intentBoundSlug, !boundSlug.isEmpty {
                            IntentBoundAgentPill(agentSlug: boundSlug, locale: locale, compact: true)
                        }
                    }
                    Text(sm.displaySubtitle(locale: locale))
                        .font(.system(size: 12.5, weight: .regular))
                        .foregroundStyle(SwiftTheme.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                Toggle(
                    store.tr("按键映射"),
                    isOn: Binding(
                        get: { sm.hostExecutionEnabled },
                        set: { store.send(.statusMenu(.setHostExecutionEnabled($0))) }
                    )
                )
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true, allowsKeyboardFocus: false))
                .fixedSize()
                .accessibilityIdentifier(AccessibilityID.popoverExecutionToggle)
            }

            if effectiveUnifiedInbox {
                UnifiedInboxSlotBadgesRow(
                    slots: ss.sessionSlots,
                    urgentCount: ss.inboxUrgentCount,
                    compact: true,
                    locale: locale
                ) { slotIndex in
                    guard let index = UInt(exactly: slotIndex) else { return }
                    store.send(.sessionStrip(.activateSlot(index)))
                }
            }

            StatusMenuHardwareStrip(
                powerStatus: sm.powerStatus,
                candidates: sm.candidateDevices,
                locale: locale
            ) {
                store.selectStatusMenuCandidateDevice($0)
            }

            if !sm.accessibilityTrusted {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(SwiftTheme.textSecondary)
                    Text(store.tr("缺少 macOS 辅助功能权限，按键动作已被系统拦截"))
                        .font(SwiftTheme.micro)
                        .foregroundStyle(SwiftTheme.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 4)
                    Button(store.tr("打开辅助功能设置")) { store.send(.statusMenu(.openAccessibilitySettings)) }
                        .surfaceButton(.primary)
                        .accessibilityIdentifier(AccessibilityID.popoverAccessibilityButton)
                }
                .padding(10)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.subtleSurface))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
            }

            if let notice = sm.hostCautionNotice {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.circle")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(SwiftTheme.textSecondary)
                    Text(notice)
                        .font(SwiftTheme.micro)
                        .foregroundStyle(SwiftTheme.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 4)
                    if sm.canRetryHostCleanup {
                        Button(store.tr("重试清理")) { store.send(.statusMenu(.retryHostCleanup)) }
                            .surfaceButton(.secondary)
                            .accessibilityIdentifier(AccessibilityID.popoverRetryCleanup)
                    }
                }
                .padding(10)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.subtleSurface))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
            }

            Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)

            if sm.showsLockControls {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 8) {
                        Text(store.tr("锁定当前方案"))
                            .font(SwiftTheme.captionMedium)
                            .foregroundStyle(SwiftTheme.textPrimary)
                        Spacer()
                        Toggle("", isOn: Binding(
                            get: { sm.isProfileLocked },
                            set: { store.send(.statusMenu(.setProfileLocked($0))) }
                        ))
                        .labelsHidden()
                        .toggleStyle(NeutralSwitchToggleStyle())
                        .accessibilityIdentifier(AccessibilityID.popoverProfileLock)
                    }
                    if let notice = sm.competingHostNotice {
                        Text(notice).font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textSecondary)
                    } else if sm.isProfileLocked {
                        Text(store.tr("固定响应当前方案，屏蔽外部切档与干扰")).font(SwiftTheme.micro).foregroundStyle(SwiftTheme.textSecondary)
                    }
                }
            } else if let notice = sm.competingHostNotice {
                HStack(spacing: 8) {
                    Image(systemName: "exclamationmark.triangle")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(SwiftTheme.statusWarningText)
                    Text(notice)
                        .font(SwiftTheme.micro)
                        .foregroundStyle(SwiftTheme.textPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.subtleSurface))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
            }

            VStack(alignment: .leading, spacing: 6) {
                Text(store.tr("常用软件"))
                    .font(SwiftTheme.micro)
                    .foregroundStyle(SwiftTheme.textSecondary)

                LazyVGrid(columns: [GridItem(.flexible(), spacing: 6), GridItem(.flexible(), spacing: 6)], spacing: 6) {
                    ForEach(sm.favorites2x2) { fav in
                        Button {
                            guard let slot = UInt8(exactly: fav.slotIndex) else { return }
                            store.send(.statusMenu(.activateFavoriteSlot(slot)))
                        } label: {
                            HStack(spacing: 8) {
                                AgentBadge(name: fav.title, size: 18)
                                Text(DesktopAgent.displayName(fav.title, locale: locale))
                                    .font(.system(size: 12.5, weight: fav.isActive ? .semibold : .medium))
                                    .foregroundStyle(SwiftTheme.textPrimary)
                                    .lineLimit(1)
                                Spacer(minLength: 2)
                                if fav.isActive {
                                    Circle()
                                        .fill(SwiftTheme.statusSuccess)
                                        .frame(width: 6, height: 6)
                                }
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 8)
                            .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.surface))
                            .overlay(
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .stroke(fav.isActive ? SwiftTheme.textPrimary : SwiftTheme.hairlineBorder, lineWidth: fav.isActive ? 1.5 : 1)
                            )
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .focusEffectDisabled()
                        .accessibilityIdentifier(AccessibilityID.popoverFavorite(fav.slotIndex))
                        .accessibilityAddTraits(fav.isActive ? .isSelected : [])
                        .accessibilityValue(fav.isActive ? "active" : "inactive")
                    }
                }
            }

            if let sheet = sm.cheatSheetPreview {
                PopoverMiniCheatSheetView(sheet: sheet, locale: locale)
            } else {
                PopoverCheatSheetEmptyCard(locale: locale)
            }

            Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)

            VStack(spacing: 6) {
                if sm.unifiedProfileMode {
                    HStack {
                        HStack(spacing: 6) {
                            Text(store.tr("统一收件箱"))
                                .font(SwiftTheme.captionMedium)
                                .foregroundStyle(SwiftTheme.textPrimary)
                            if ss.unifiedInboxMode && ss.inboxUrgentCount > 0 {
                                Text("\(ss.inboxUrgentCount)")
                                    .font(SwiftTheme.monoBadge)
                                    .foregroundStyle(SwiftTheme.textPrimary)
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 1)
                                    .background(Capsule().fill(SwiftTheme.subtleSurface))
                                    .overlay(Capsule().stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
                            }
                        }
                        Spacer()
                        Toggle(
                            "",
                            isOn: Binding(
                                get: { ss.unifiedInboxMode },
                                set: { store.send(.sessionStrip(.setUnifiedInboxMode($0))) }
                            )
                        )
                        .labelsHidden()
                        .toggleStyle(NeutralSwitchToggleStyle(allowsKeyboardFocus: false))
                        .accessibilityIdentifier(AccessibilityID.sessionsUnifiedInboxToggle)
                    }
                }

                HStack {
                    Text(L10n.destinationTitle(WorkbenchDestination.radial.rawValue, locale))
                        .font(SwiftTheme.captionMedium)
                        .foregroundStyle(SwiftTheme.textPrimary)
                    Spacer()
                    Toggle(
                        "",
                        isOn: Binding(
                            get: { sm.radialMenuEnabled },
                            set: { store.send(.statusMenu(.setRadialMenuEnabled($0))) }
                        )
                    )
                    .labelsHidden()
                    .toggleStyle(NeutralSwitchToggleStyle())
                    .accessibilityIdentifier(AccessibilityID.popoverRadialToggle)
                }

                HStack {
                    Text(store.tr("状态灯效"))
                        .font(SwiftTheme.captionMedium)
                        .foregroundStyle(SwiftTheme.textPrimary)
                    Spacer()
                    Toggle(
                        "",
                        isOn: Binding(
                            get: { sm.lightingEnabled },
                            set: { store.send(.sessionStrip(.setLightingEnabled($0))) }
                        )
                    )
                    .labelsHidden()
                    .toggleStyle(NeutralSwitchToggleStyle())
                    .accessibilityIdentifier(AccessibilityID.popoverLightingToggle)
                }
            }

            Rectangle().fill(SwiftTheme.rowDivider).frame(height: 1)

            VStack(spacing: 2) {
                PopoverActionRow(
                    icon: "macwindow",
                    title: store.tr("打开主配置台")
                ) {
                    store.send(.statusMenu(.openMainWorkbenchWindow))
                    onOpenMainWindow()
                }
                .accessibilityIdentifier(AccessibilityID.popoverOpenWorkbench)

                PopoverActionRow(
                    icon: "gearshape",
                    title: store.tr("通用设置…"),
                    shortcut: "⌘,"
                ) {
                    if let onOpenSettings {
                        onOpenSettings()
                    } else {
                        store.send(.statusMenu(.openMainWorkbenchWindow))
                        onOpenMainWindow()
                    }
                }
                .accessibilityIdentifier(AccessibilityID.popoverOpenSettings)

                let effectiveCanCheck = updater?.canCheckForUpdates ?? canCheckForUpdates
                PopoverActionRow(
                    icon: "arrow.triangle.2.circlepath",
                    title: store.tr("检查更新…")
                ) {
                    if let onCheckForUpdates {
                        onCheckForUpdates()
                    } else {
                        updater?.checkForUpdates()
                    }
                }
                .disabled(!effectiveCanCheck)
                .opacity(effectiveCanCheck ? 1.0 : 0.45)
                .accessibilityIdentifier(AccessibilityID.popoverCheckUpdates)

                PopoverActionRow(
                    icon: "power",
                    title: store.tr("退出 Micro Input"),
                    shortcut: "⌘Q"
                ) {
                    NSApplication.shared.terminate(nil)
                }
                .accessibilityIdentifier(AccessibilityID.popoverQuit)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 11)
        .frame(width: 348)
        .fixedSize(horizontal: false, vertical: true)
        .background(SwiftTheme.pageBackground)
        .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.popoverRoot)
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

public struct IntentBoundAgentPill: View {
    public let agentSlug: String
    public var locale: ResolvedLocale
    public var compact: Bool

    public init(agentSlug: String, locale: ResolvedLocale = .zhHans, compact: Bool = false) {
        self.agentSlug = agentSlug
        self.locale = locale
        self.compact = compact
    }

    public var body: some View {
        let badge = UnifiedInboxAgentPresenter.badge(for: agentSlug)
        let name = UnifiedInboxAgentPresenter.displayName(for: agentSlug, locale: locale)
        HStack(spacing: 4) {
            Image(systemName: "scope")
                .font(.system(size: compact ? 9.5 : 10, weight: .semibold))
                .foregroundStyle(SwiftTheme.textSecondary)
            Text("[\(badge)]")
                .font(.system(size: compact ? 10 : 10.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(SwiftTheme.textPrimary)
            if !compact && !name.isEmpty {
                Text(name)
                    .font(.system(size: 11.5, weight: .medium))
                    .foregroundStyle(SwiftTheme.textSecondary)
                    .lineLimit(1)
            }
        }
        .padding(.horizontal, compact ? 6 : 8)
        .padding(.vertical, compact ? 2 : 4)
        .background(Capsule().fill(SwiftTheme.subtleSurface))
        .overlay(Capsule().strokeBorder(SwiftTheme.hairlineBorder, lineWidth: 1))
        .clipShape(Capsule())
        .fixedSize()
        .help(L10n.tr("当前按键意图锁定目标代理", locale))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier(AccessibilityID.sessionsIntentBoundBadge)
        .accessibilityValue(agentSlug)
    }
}

public struct UnifiedInboxSlotBadgesRow: View {
    public let slots: [SessionSlotModel]
    public let urgentCount: Int
    public var compact: Bool
    public var locale: ResolvedLocale
    public var onActivateSlot: (Int) -> Void

    public init(
        slots: [SessionSlotModel],
        urgentCount: Int = 0,
        compact: Bool = false,
        locale: ResolvedLocale = .zhHans,
        onActivateSlot: @escaping (Int) -> Void
    ) {
        self.slots = slots
        self.urgentCount = urgentCount
        self.compact = compact
        self.locale = locale
        self.onActivateSlot = onActivateSlot
    }

    private func indicatorColor(for slot: SessionSlotModel) -> Color {
        switch slot.kind {
        case "Error":
            return SwiftTheme.statusErrorText
        case "NeedsAttention":
            return SwiftTheme.statusWarningText
        case "Working":
            return SwiftTheme.statusSuccess
        case "BlueDotCompleted":
            return SwiftTheme.textPrimary
        default:
            return SwiftTheme.textMuted
        }
    }

    public var body: some View {
        let populated = slots.prefix(6).filter { !$0.effectiveAgentBadge.isEmpty || $0.hasAssignedPlace }
        HStack(spacing: compact ? 4 : 6) {
            if !compact {
                HStack(spacing: 5) {
                    Text(L10n.tr("统一收件箱", locale))
                        .font(SwiftTheme.micro)
                        .foregroundStyle(SwiftTheme.textSecondary)
                    if urgentCount > 0 {
                        Text("\(urgentCount)")
                            .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                            .foregroundStyle(SwiftTheme.textPrimary)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 1)
                            .background(Capsule().fill(SwiftTheme.surface))
                            .overlay(Capsule().stroke(SwiftTheme.strongBorder, lineWidth: 1))
                    }
                }
                .fixedSize()
            }

            if populated.isEmpty {
                Text(L10n.tr("等待跨代理会话接入", locale))
                    .font(SwiftTheme.micro)
                    .foregroundStyle(SwiftTheme.textMuted)
                    .lineLimit(1)
            } else {
                ForEach(populated) { slot in
                    let badge = slot.effectiveAgentBadge.isEmpty ? "AI" : slot.effectiveAgentBadge
                    Button {
                        onActivateSlot(slot.slotIndex)
                    } label: {
                        HStack(spacing: compact ? 2.5 : 4) {
                            Circle()
                                .fill(indicatorColor(for: slot))
                                .frame(width: compact ? 4.5 : 5, height: compact ? 4.5 : 5)
                            Text("\(slot.slotIndex + 1)")
                                .font(.system(size: compact ? 9 : 10, weight: .medium, design: .monospaced))
                                .foregroundStyle(SwiftTheme.textMuted)
                                .fixedSize()
                            Text("[\(badge)]")
                                .font(.system(size: compact ? 9.5 : 10.5, weight: .semibold, design: .monospaced))
                                .foregroundStyle(SwiftTheme.textPrimary)
                                .lineLimit(1)
                                .minimumScaleFactor(0.82)
                                .fixedSize()
                            if !compact && !slot.title.isEmpty {
                                Text(slot.title)
                                    .font(.system(size: 11.5, weight: .regular))
                                    .foregroundStyle(SwiftTheme.textSecondary)
                                    .lineLimit(1)
                                    .truncationMode(.tail)
                                    .frame(minWidth: 0, maxWidth: 84, alignment: .leading)
                                    .layoutPriority(-1)
                            }
                        }
                        .padding(.horizontal, compact ? 4 : 7)
                        .padding(.vertical, compact ? 3 : 4)
                        .background(
                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                .fill(SwiftTheme.surface)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                .strokeBorder(
                                    (slot.kind == "NeedsAttention" || slot.kind == "Error")
                                        ? SwiftTheme.strongBorder
                                        : SwiftTheme.hairlineBorder,
                                    lineWidth: 1
                                )
                        )
                        .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .help(slot.title.isEmpty ? "[\(badge)]" : "[\(badge)] \(slot.title)")
                }
            }

            Spacer(minLength: 0)
        }
    }
}

private struct PopoverCheatSheetEmptyCard: View {
    var locale: ResolvedLocale = .zhHans

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(L10n.tr("按键速查", locale))
                .font(SwiftTheme.micro)
                .foregroundStyle(SwiftTheme.textSecondary)
            Text(L10n.tr("当前未选择可展示的应用方案", locale))
                .font(SwiftTheme.caption)
                .foregroundStyle(SwiftTheme.textMuted)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 12)
                .padding(.vertical, 14)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(SwiftTheme.surface))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(SwiftTheme.hairlineBorder, lineWidth: 1))
        }
    }
}

public struct ActiveModalSheetView: View {
    let store: CoreStore
    let modal: ActiveModalModel

    public init(store: CoreStore, modal: ActiveModalModel) {
        self.store = store
        self.modal = modal
    }

    public var body: some View {
        switch modal {
        case .macroEditor(let mac):
            MacroEditorSheet(store: store, model: mac)
        case .multiEditor(let mul):
            MultiEditorSheet(store: store, model: mul)
        case .lightingEditor(let lit):
            LightingEditorSheet(store: store, model: lit)
        case .reconnectComparison(let cmp):
            ReconnectComparisonSheet(store: store, model: cmp)
        case .applyPreparation(let app):
            ApplyPreparationSheet(store: store, model: app)
        }
    }
}

struct MacroEditorSheet: View {
    let store: CoreStore
    let model: MacroEditorModel
    @State private var bindOnSave: Bool = true

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(store.tr(model.macroId == nil ? "新建键盘宏序列" : "编辑键盘宏序列"))
                    .font(SwiftTheme.heading)
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer()
                Button {
                    store.send(.editor(.closeModal))
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            SettingsCard {
                SettingsRow(store.tr("宏名称"), showsDivider: true) {
                    TextField(
                        store.tr("输入宏名称…"),
                        text: Binding(
                            get: { model.name },
                            set: { store.send(.editor(.macroSetName($0))) }
                        )
                    )
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 240)
                    .accessibilityIdentifier(AccessibilityID.modalMacroName)
                }
                SettingsRow(store.tr("添加单击步骤"), subtitle: store.tr("输入键名（如 a, return, space）与间隔毫秒数")) {
                    HStack(spacing: 8) {
                        TextField(
                            store.tr("键名"),
                            text: Binding(
                                get: { model.draftKeyInput },
                                set: { store.send(.editor(.macroSetDraftKeyInput($0))) }
                            )
                        )
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 96)
                        .accessibilityIdentifier(AccessibilityID.modalMacroKey)

                        TextField(
                            "30",
                            value: Binding(
                                get: { model.draftDelayMs },
                                set: {
                                    guard let milliseconds = UInt32(exactly: max(1, $0)) else { return }
                                    store.send(.editor(.macroSetDraftDelayMs(milliseconds)))
                                }
                            ),
                            format: .number
                        )
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 60)
                        .accessibilityIdentifier(AccessibilityID.modalMacroDelay)

                        Button(store.tr("+ 添加")) {
                            guard let delay = UInt32(exactly: model.draftDelayMs) else { return }
                            store.send(.editor(.macroAddTapKey(key: model.draftKeyInput, delayMs: delay)))
                        }
                        .surfaceButton(.secondary)
                        .accessibilityIdentifier(AccessibilityID.modalMacroAddStep)

                        Button(store.tr("清空")) {
                            store.send(.editor(.macroClearSteps))
                        }
                        .surfaceButton(.ghost)
                        .accessibilityIdentifier(AccessibilityID.modalMacroClearSteps)
                    }
                }
            }

            ScrollView {
                SettingsCard {
                    if model.steps.isEmpty {
                        SettingsRow(store.tr("尚未添加步骤"), subtitle: store.tr("在上方输入键名后点击「添加」生成敲击与等待序列"))
                    } else {
                        ForEach(Array(model.steps.enumerated()), id: \.element.id) { idx, step in
                            SettingsRow(
                                step.summaryLabel,
                                subtitle: store.locale == .en ? "Step #\(step.index + 1)" : "步骤 #\(step.index + 1)",
                                showsDivider: idx + 1 < model.steps.count
                            ) {
                                HStack(spacing: 6) {
                                    if step.index > 0 {
                                        Button {
                                            guard let index = UInt(exactly: step.index) else { return }
                                            store.send(.editor(.macroMoveStep(from: index, to: index - 1)))
                                        } label: {
                                            Image(systemName: "arrow.up")
                                        }
                                        .surfaceButton(.icon)
                                        .accessibilityLabel(store.tr("上移步骤"))
                                        .accessibilityIdentifier(AccessibilityID.modalMacroStepMoveUp(step.index))
                                    }
                                    if step.index + 1 < model.steps.count {
                                        Button {
                                            guard let index = UInt(exactly: step.index) else { return }
                                            store.send(.editor(.macroMoveStep(from: index, to: index + 1)))
                                        } label: {
                                            Image(systemName: "arrow.down")
                                        }
                                        .surfaceButton(.icon)
                                        .accessibilityLabel(store.tr("下移步骤"))
                                        .accessibilityIdentifier(AccessibilityID.modalMacroStepMoveDown(step.index))
                                    }
                                    Button(store.tr("删除")) {
                                        guard let index = UInt(exactly: step.index) else { return }
                                        store.send(.editor(.macroRemoveStep(index)))
                                    }
                                    .surfaceButton(.ghost)
                                    .accessibilityIdentifier(AccessibilityID.modalMacroStepRemove(step.index))
                                }
                            }
                        }
                    }
                }
            }
            .frame(height: 210)

            if let err = model.validationError {
                Text(err)
                    .font(SwiftTheme.caption)
                    .foregroundStyle(.red)
            }

            HStack {
                Toggle(store.tr("保存后立即绑定到当前选中按键"), isOn: $bindOnSave)
                    .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true))
                    .accessibilityIdentifier(AccessibilityID.modalMacroBindOnSave)
                Spacer()
                Button(store.tr("取消")) {
                    store.send(.editor(.closeModal))
                }
                .surfaceButton(.ghost)
                .accessibilityIdentifier(AccessibilityID.modalCancel)
                Button(store.tr("保存宏序列")) {
                    store.send(.editor(.macroSave(bindToSelectedSlot: bindOnSave)))
                }
                .surfaceButton(.primary)
                .accessibilityIdentifier(AccessibilityID.modalConfirm)
            }
        }
        .padding(20)
        .frame(width: 600)
        .background(SwiftTheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalMacro)
    }
}

struct MultiEditorSheet: View {
    let store: CoreStore
    let model: MultiEditorModel
    @State private var bindOnSave: Bool = true

    private var branchOptions: [SelectOption<String>] {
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

    private func selectedValue(for branch: MultiBranchModel) -> String {
        guard let kind = branch.targetKind, let id = branch.targetId else { return "__none__" }
        if kind == "Action" { return "action:\(id)" }
        if kind == "Macro" { return "macro:\(id)" }
        return "__none__"
    }

    var body: some View {
        let options = branchOptions
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(store.tr(model.multiId == nil ? "新建四分支复用动作" : "编辑四分支复用动作"))
                    .font(SwiftTheme.heading)
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer()
                Button {
                    store.send(.editor(.closeModal))
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            SettingsCard {
                SettingsRow(store.tr("动作名称"), showsDivider: true) {
                    TextField(
                        store.tr("四分支动作名称…"),
                        text: Binding(
                            get: { model.name },
                            set: { store.send(.editor(.multiSetName($0))) }
                        )
                    )
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 220)
                    .accessibilityIdentifier(AccessibilityID.modalMultiName)
                }
                SettingsRow(store.tr("双击判定窗口 (ms)"), subtitle: store.tr("区分单击与连续双击的时间窗口")) {
                    TextField(
                        "200",
                        value: Binding(
                            get: { model.termMs },
                            set: {
                                guard let milliseconds = UInt32(exactly: max(50, $0)) else { return }
                                store.send(.editor(.multiSetTermMs(milliseconds)))
                            }
                        ),
                        format: .number
                    )
                    .textFieldStyle(.roundedBorder)
                    .frame(width: 84)
                    .accessibilityIdentifier(AccessibilityID.modalMultiTerm)
                }
            }

            SettingsCard {
                ForEach(Array(model.branches.enumerated()), id: \.element.id) { idx, br in
                    SettingsRow(br.title, subtitle: br.targetDisplayName, showsDivider: idx + 1 < model.branches.count) {
                        SelectDropdown(
                            options: options,
                            selection: selectedValue(for: br),
                            overrideLabel: br.targetDisplayName,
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
                        }
                        .accessibilityIdentifier(AccessibilityID.modalMultiBranch(br.branch))
                    }
                }
            }

            if let err = model.validationError {
                Text(err)
                    .font(SwiftTheme.caption)
                    .foregroundStyle(.red)
            }

            HStack {
                Toggle(store.tr("保存后立即绑定到当前按键"), isOn: $bindOnSave)
                    .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true))
                    .accessibilityIdentifier(AccessibilityID.modalMultiBindOnSave)
                Spacer()
                Button(store.tr("取消")) {
                    store.send(.editor(.closeModal))
                }
                .surfaceButton(.ghost)
                .accessibilityIdentifier(AccessibilityID.modalCancel)
                Button(store.tr("保存四分支动作")) {
                    store.send(.editor(.multiSave(bindToSelectedSlot: bindOnSave)))
                }
                .surfaceButton(.primary)
                .accessibilityIdentifier(AccessibilityID.modalConfirm)
            }
        }
        .padding(20)
        .frame(width: 600)
        .background(SwiftTheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalMulti)
    }
}

struct LightingEditorSheet: View {
    let store: CoreStore
    let model: LightingEditorModel

    private func effectOptions(_ locale: ResolvedLocale) -> [SelectOption<String>] {
        [
            .init(value: "off", title: L10n.tr("关闭 (Off)", locale), subtitle: L10n.tr("完全熄灭当前分区的硬件 LED", locale)),
            .init(value: "solid", title: L10n.tr("常亮 (Solid)", locale), subtitle: L10n.tr("保持均匀稳定的静态单色背光", locale)),
            .init(value: "gradient", title: L10n.tr("渐变 (Gradient)", locale), subtitle: L10n.tr("柔和过渡的环境双色渐变光效", locale)),
            .init(value: "snake", title: L10n.tr("追光 (Snake)", locale), subtitle: L10n.tr("沿键位轨迹依次流动的动态光效", locale)),
            .init(value: "rainbow", title: L10n.tr("光谱 (Rainbow)", locale), subtitle: L10n.tr("连续循环的全彩柔和色相过渡", locale)),
            .init(value: "breath", title: L10n.tr("呼吸 (Breath)", locale), subtitle: L10n.tr("随节奏明暗起伏的低干扰呼吸光", locale)),
        ]
    }

    private static let presetColors = ["#FFFFFF", "#3B82F6", "#14C76B", "#FFAA00", "#EF4444", "#A855F7"]

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                Text("\(store.tr("按键层双区 RGB 灯效")) · \(model.layerName)")
                    .font(SwiftTheme.heading)
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer()
                Toggle(
                    store.tr("同步应用到所有可编辑层"),
                    isOn: Binding(
                        get: { model.applyToAllLayers },
                        set: { store.send(.editor(.lightingSetApplyToAllLayers($0))) }
                    )
                )
                .toggleStyle(NeutralSwitchToggleStyle(showsLabel: true))
                .accessibilityIdentifier(AccessibilityID.modalLightingApplyAll)
                Button {
                    store.send(.editor(.closeModal))
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            if !model.hasLighting {
                SettingsCard {
                    SettingsRow(
                        store.tr("尚未启用自定义硬件 RGB 配置"),
                        subtitle: store.tr("初始化后可独立配置当前层的键帽背光与底盘环绕光效。")
                    ) {
                        Button(store.tr("初始化默认双区灯效")) {
                            store.send(.editor(.lightingAddDefault))
                        }
                        .surfaceButton(.primary)
                        .accessibilityIdentifier(AccessibilityID.modalLightingInitDefault)
                    }
                }
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 20) {
                        if let bl = model.backlight {
                            zoneCard(zone: bl)
                        }
                        if let ug = model.underglow {
                            zoneCard(zone: ug)
                        }
                    }
                    .padding(.vertical, 2)
                }
                .frame(maxHeight: 480)
            }

            if let err = model.validationError {
                Text(err)
                    .font(SwiftTheme.caption)
                    .foregroundStyle(.red)
            }

            HStack(spacing: 8) {
                Button(store.tr("重置当前层灯效")) {
                    store.send(.editor(.lightingResetLayer))
                }
                .surfaceButton(.ghost)
                .accessibilityIdentifier(AccessibilityID.modalLightingReset)
                Spacer()
                if model.hasLighting {
                    Button(
                        model.previewActive
                            ? (store.locale == .en
                                ? "Stop Preview (\(model.previewRemainingSecs)s)"
                                : "停止预览 (\(model.previewRemainingSecs)s)")
                            : store.tr("在键盘上预览")
                    ) {
                        store.send(.editor(model.previewActive ? .lightingEndPreview : .lightingBeginPreview))
                    }
                    .surfaceButton(.secondary)
                    .accessibilityIdentifier(AccessibilityID.modalLightingPreview)
                    .accessibilityValue(model.previewActive ? "active" : "inactive")
                    Button(store.tr("完成")) {
                        store.send(.editor(.closeModal))
                    }
                    .surfaceButton(.primary)
                    .accessibilityIdentifier(AccessibilityID.modalConfirm)
                } else {
                    Button(store.tr("关闭")) {
                        store.send(.editor(.closeModal))
                    }
                    .surfaceButton(.secondary)
                    .accessibilityIdentifier(AccessibilityID.modalCancel)
                }
            }
        }
        .padding(20)
        .frame(width: 640)
        .background(SwiftTheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalLighting)
    }

    @ViewBuilder
    private func zoneCard(zone: LightingZoneModel) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            SettingsSectionHeader(zone.zoneTitle)
            SettingsCard {
                SettingsRow(store.tr("灯效模式"), subtitle: store.tr("选择此分区的发光方式"), showsDivider: true) {
                    SelectDropdown(
                        options: effectOptions(store.locale),
                        selection: Binding(
                            get: { zone.effect },
                            set: { newEff in
                                guard let zoneId = CoreCommand.Zone(rawValue: zone.zone),
                                      let effect = CoreCommand.Effect(rawValue: newEff) else { return }
                                store.send(.editor(.lightingEditEffect(zone: zoneId, effect: effect, allLayers: model.applyToAllLayers)))
                            }
                        ),
                        minTriggerWidth: 148
                    )
                    .accessibilityIdentifier(AccessibilityID.modalLightingZoneEffect(zone.zone))
                }

                SettingsRow(store.tr("颜色"), subtitle: store.tr("选择静态背光或动态呼吸主色"), showsDivider: true) {
                    HStack(spacing: 8) {
                        ForEach(Self.presetColors, id: \.self) { hex in
                            let isSelected = zone.colorHex.uppercased() == hex
                            Button {
                                guard let zoneId = CoreCommand.Zone(rawValue: zone.zone) else { return }
                                store.send(.editor(.lightingEditColorHex(zone: zoneId, colorHex: hex, allLayers: model.applyToAllLayers)))
                            } label: {
                                Circle()
                                    .fill(Color(hex: hex))
                                    .frame(width: 20, height: 20)
                                    .overlay(
                                        Circle()
                                            .strokeBorder(
                                                isSelected ? SwiftTheme.textPrimary : SwiftTheme.hairlineBorder,
                                                lineWidth: isSelected ? 2 : 1
                                            )
                                    )
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .focusEffectDisabled()
                            .disabled(!zone.canEditColor)
                            .opacity(zone.canEditColor ? 1.0 : 0.38)
                            .accessibilityIdentifier(AccessibilityID.modalLightingZoneColor(zone.zone, hex))
                            .accessibilityAddTraits(isSelected ? .isSelected : [])
                            .accessibilityValue(hex)
                        }
                    }
                }

                SettingsRow(store.tr("亮度"), subtitle: store.tr("调节此分区的整体发光亮度"), showsDivider: true) {
                    NeutralTrackSlider(value: Binding(
                        get: { Double(zone.brightnessPercent) },
                        set: { val in
                            guard let zoneId = CoreCommand.Zone(rawValue: zone.zone),
                                  let percent = UInt8(exactly: val.rounded()) else { return }
                            store.send(.editor(.lightingEditBrightness(
                                zone: zoneId, brightnessPercent: percent, allLayers: model.applyToAllLayers
                            )))
                        }
                    ), in: 0...100)
                    .disabled(!zone.canEditBrightness)
                    .accessibilityIdentifier(AccessibilityID.modalLightingZoneBrightness(zone.zone))
                }

                SettingsRow(store.tr("速度"), subtitle: store.tr("调节呼吸或追光灯效的循环速率"), showsDivider: true) {
                    NeutralTrackSlider(value: Binding(
                        get: { Double(zone.speedPercent) },
                        set: { val in
                            guard let zoneId = CoreCommand.Zone(rawValue: zone.zone),
                                  let percent = UInt8(exactly: val.rounded()) else { return }
                            store.send(.editor(.lightingEditSpeed(
                                zone: zoneId, speedPercent: percent, allLayers: model.applyToAllLayers
                            )))
                        }
                    ), in: 0...100)
                    .disabled(!zone.canEditSpeed)
                    .accessibilityIdentifier(AccessibilityID.modalLightingZoneSpeed(zone.zone))
                }

                SettingsRow(store.tr("渐变跨度"), subtitle: store.tr("调节渐变跨度与动态光效细节")) {
                    NeutralTrackSlider(value: Binding(
                        get: { Double(zone.magicPercent) },
                        set: { val in
                            guard let zoneId = CoreCommand.Zone(rawValue: zone.zone),
                                  let percent = UInt8(exactly: val.rounded()) else { return }
                            store.send(.editor(.lightingEditMagic(
                                zone: zoneId, magicPercent: percent, allLayers: model.applyToAllLayers
                            )))
                        }
                    ), in: 0...100)
                    .disabled(!zone.canEditMagic)
                    .accessibilityIdentifier(AccessibilityID.modalLightingZoneMagic(zone.zone))
                }
            }
        }
    }
}

struct ReconnectComparisonSheet: View {
    let store: CoreStore
    let model: ReconnectComparisonModel

    var body: some View {
        let needsIdentityConfirm = model.identityConfirmationRequired && !model.identityUserConfirmed
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(store.tr("设备重连三方比较"))
                    .font(SwiftTheme.heading)
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer()
                Button {
                    store.send(.editor(.closeModal))
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            if needsIdentityConfirm {
                SettingsCard {
                    SettingsRow(store.tr("检测到 USB 接口路径变化"), subtitle: store.tr("请先确认当前连接设备与原基线为同一台 Creator Micro。")) {
                        Button(store.tr("确认是同一台设备")) {
                            store.send(.device(.confirmComparisonIdentity))
                        }
                        .surfaceButton(.primary)
                        .accessibilityIdentifier(AccessibilityID.modalReconnectConfirmIdentity)
                    }
                }
            }

            ScrollView {
                SettingsCard {
                    if model.rows.isEmpty {
                        SettingsRow(store.tr("配置完全一致"), subtitle: store.tr("基线、本地草稿与设备端配置无差异"))
                    } else {
                        ForEach(Array(model.rows.enumerated()), id: \.element.id) { idx, row in
                            SettingsRow(
                                row.label,
                                subtitle: store.locale == .en
                                    ? "Base: \(row.baseSummary) → Local: \(row.localSummary) | Device: \(row.deviceSummary)"
                                    : "基线：\(row.baseSummary) → 本地：\(row.localSummary) ｜ 设备：\(row.deviceSummary)",
                                showsDivider: idx + 1 < model.rows.count
                            ) {
                                Text(store.tr(row.resultBadge))
                                    .font(SwiftTheme.micro)
                                    .foregroundStyle(row.isConflict ? Color.red : SwiftTheme.statusSuccess)
                            }
                        }
                    }
                }
            }
            .frame(height: 230)

            HStack(spacing: 8) {
                Button(store.tr("保留本地草稿")) {
                    store.send(.device(.resolveComparison(.keepLocal)))
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.modalReconnectKeepLocal)
                Button(store.tr("采用设备配置")) {
                    store.send(.device(.resolveComparison(.useDevice)))
                }
                .surfaceButton(.secondary)
                .accessibilityIdentifier(AccessibilityID.modalReconnectUseDevice)
                Spacer()
                Button(store.tr("自动合并")) {
                    store.send(.device(.resolveComparison(.merge)))
                }
                .surfaceButton(needsIdentityConfirm ? .secondary : .primary)
                .disabled(!model.canMerge)
                .accessibilityIdentifier(AccessibilityID.modalConfirm)
            }
        }
        .padding(20)
        .frame(width: 620)
        .background(SwiftTheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalReconnect)
    }
}

struct ApplyPreparationSheet: View {
    let store: CoreStore
    let model: ApplyPreparationModel

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(store.tr("配置应用预检与备份"))
                    .font(SwiftTheme.heading)
                    .foregroundStyle(SwiftTheme.textPrimary)
                Spacer()
                Button {
                    store.send(.device(.cancelApplyPreview))
                } label: {
                    Image(systemName: "xmark")
                }
                .surfaceButton(.icon)
                .accessibilityIdentifier(AccessibilityID.modalClose)
            }

            Text(
                store.locale == .en
                    ? "Before: \(model.beforeSummary) → After: \(model.afterSummary)"
                    : "变更前：\(model.beforeSummary) → 变更后：\(model.afterSummary)"
            )
            .font(SwiftTheme.caption)
            .foregroundStyle(SwiftTheme.textSecondary)

            ScrollView {
                SettingsCard {
                    if model.changes.isEmpty {
                        SettingsRow(store.tr("暂无待应用变更"), subtitle: store.tr("当前本地草稿与基线一致"))
                    } else {
                        ForEach(Array(model.changes.enumerated()), id: \.element.id) { idx, ch in
                            SettingsRow(ch.locationLabel, showsDivider: idx + 1 < model.changes.count) {
                                Text("\(ch.before) → \(ch.after)")
                                    .font(SwiftTheme.monoBadge)
                                    .foregroundStyle(SwiftTheme.textSecondary)
                            }
                        }
                    }
                }
            }
            .frame(height: 200)

            if let path = model.backupPath {
                Text(store.locale == .en ? "Rollback backup created: \(path)" : "已生成本地回滚备份：\(path)")
                    .font(SwiftTheme.micro)
                    .foregroundStyle(SwiftTheme.statusSuccess)
            }
            if let opId = model.candidateOperationId {
                Text(
                    store.locale == .en
                        ? "Candidate operation confirmed: \(opId) (\(model.unavailableReason))"
                        : "已确认写入候选记录：\(opId)（\(model.unavailableReason)）"
                )
                .font(SwiftTheme.micro)
                .foregroundStyle(SwiftTheme.textSecondary)
            }

            HStack(spacing: 8) {
                Button(store.tr("1. 生成本地回滚备份")) {
                    store.send(.device(.prepareApplyBackup))
                }
                .surfaceButton(.secondary)
                .disabled(model.backupPrepared)
                .accessibilityIdentifier(AccessibilityID.modalApplyBackup)

                Button(store.tr("2. 确认候选配置")) {
                    store.send(.device(.takePreparedCandidate))
                }
                .surfaceButton(.primary)
                .disabled(!model.backupPrepared || model.candidateTaken)
                .accessibilityIdentifier(AccessibilityID.modalConfirm)

                Spacer()

                Button(store.tr("完成")) {
                    store.send(.device(.cancelApplyPreview))
                }
                .surfaceButton(.ghost)
                .accessibilityIdentifier(AccessibilityID.modalCancel)
            }
        }
        .padding(20)
        .frame(width: 620)
        .background(SwiftTheme.pageBackground)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(AccessibilityID.modalApply)
    }
}
