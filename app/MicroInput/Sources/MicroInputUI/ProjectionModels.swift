import Foundation

public struct SidebarRowModel: Identifiable, Equatable, Sendable {
    public var id: String { profileId }
    public let profileId: String
    public let rawName: String
    public let displayName: String
    public let badgeMonogram: String
    public let canonicalAgent: String?
    public let isSelected: Bool
    public let isActiveHost: Bool
    public let isProtectedOai: Bool
    public let appInstalled: Bool
    public let isManualFallback: Bool

    public init(
        profileId: String,
        rawName: String,
        displayName: String,
        badgeMonogram: String,
        canonicalAgent: String? = nil,
        isSelected: Bool = false,
        isActiveHost: Bool = false,
        isProtectedOai: Bool = false,
        appInstalled: Bool = true,
        isManualFallback: Bool = false
    ) {
        self.profileId = profileId
        self.rawName = rawName
        self.displayName = displayName
        self.badgeMonogram = badgeMonogram
        self.canonicalAgent = canonicalAgent
        self.isSelected = isSelected
        self.isActiveHost = isActiveHost
        self.isProtectedOai = isProtectedOai
        self.appInstalled = appInstalled
        self.isManualFallback = isManualFallback
    }
}

public struct QuickSwitchStripItem: Identifiable, Equatable, Sendable {
    public var id: String { profileId }
    public let profileId: String
    public let rawName: String
    public let displayName: String
    public let isActive: Bool
    public let isSelected: Bool
    public let isQuickSwitchMember: Bool

    public init(
        profileId: String,
        rawName: String,
        displayName: String,
        isActive: Bool,
        isSelected: Bool,
        isQuickSwitchMember: Bool
    ) {
        self.profileId = profileId
        self.rawName = rawName
        self.displayName = displayName
        self.isActive = isActive
        self.isSelected = isSelected
        self.isQuickSwitchMember = isQuickSwitchMember
    }
}

public struct BoardProfileChoiceModel: Identifiable, Equatable {
    public var id: String { profileId }
    public let profileId: String
    public let displayName: String
}

public struct BoardLayerModel: Identifiable, Equatable {
    public var id: Int { layer }
    public let layer: Int
    public let leds: [Bool]
    public let profileId: String?
    public let displayName: String
    public let owner: String
    public let isPreviewSelected: Bool
    public let assignmentIssue: String?
}

public struct BoardLayersModel: Equatable {
    public var layers: [BoardLayerModel] = []
    public var profileChoices: [BoardProfileChoiceModel] = []
    public var usbStartupProfileId: String? = nil
    public var usbStartupDisplayName: String = "未分配"
    public var usbPreviewSelected: Bool = true
    public var observedLayer: Int? = nil
    public var observedProfileKind: String? = nil
    public var observedStatus: String = "当前档位未确认"
    public var applyBlockReason: String = "档位写入协议尚未验证，当前仅保存本地配置"
    public var canApply: Bool = false
    public var configurationObserved: Bool = false
    public var keyboardGrabbed: Bool = false
    public var firstEventVerified: Bool = false
    public var runtimeReady: Bool = false
    public var restoreAvailable: Bool = false
}

public struct LayerTabModel: Identifiable, Equatable {
    public var id: String { layerId }
    public let layerId: String
    public let name: String
    public let isSelected: Bool
    public let isProtectedOai: Bool
}

public struct ProtectedLockModel: Equatable {
    public let isLocked: Bool
    public let layerId: String
    public let layerName: String
    public let ownerClientName: String
    public let lockBadgeText: String
    public let explanationText: String
    public let unlockButtonTitle: String
}

public struct KeycapCellModel: Identifiable, Equatable {
    public var id: String { bindingId }
    public let surface: String
    public let primarySlot: Int
    public let effectiveSlot: Int
    public let bindingId: String
    public let row: Int
    public let col: Int
    public let spanCols: Int
    public let silkscreenIcon: String
    public let keycapId: String
    public let slotRole: String
    public let conciseCaption: String
    public let fullActionTitle: String
    public let isSessionSlot: Int?
    public let isSelected: Bool
    public let isAvailable: Bool
    public let perKeyLedHex: String
}

public struct JoystickSectorModel: Identifiable, Equatable {
    public var id: String { direction }
    public let direction: String
    public let logicalSlot: Int
    public let conciseLabel: String
    public let isSelected: Bool
}

public struct SessionSlotModel: Identifiable, Equatable, Sendable {
    public var id: Int { slotIndex }
    public let slotIndex: Int
    public let keyBindingId: String
    public let mode: String
    public let status: String
    public let kind: String
    public let agentMonogram: String
    public let agentBadge: String
    public let title: String
    public let subtitle: String
    public let isUnreadBlueDot: Bool
    public let isWorkingAnimated: Bool
    public let isBoundToTopKey: Bool
    public let ledColorHex: String
    public let hasAssignedPlace: Bool
    public let statusDetail: String?

    public init(
        slotIndex: Int,
        keyBindingId: String,
        mode: String,
        status: String,
        kind: String,
        agentMonogram: String,
        agentBadge: String = "",
        title: String,
        subtitle: String,
        isUnreadBlueDot: Bool,
        isWorkingAnimated: Bool,
        isBoundToTopKey: Bool,
        ledColorHex: String,
        hasAssignedPlace: Bool = false,
        statusDetail: String? = nil
    ) {
        self.slotIndex = slotIndex
        self.keyBindingId = keyBindingId
        self.mode = mode
        self.status = status
        self.kind = kind
        self.agentMonogram = agentMonogram
        self.agentBadge = agentBadge
        self.title = title
        self.subtitle = subtitle
        self.isUnreadBlueDot = isUnreadBlueDot
        self.isWorkingAnimated = isWorkingAnimated
        self.isBoundToTopKey = isBoundToTopKey
        self.ledColorHex = ledColorHex
        self.hasAssignedPlace = hasAssignedPlace
        self.statusDetail = statusDetail
    }

    public var effectiveAgentBadge: String {
        let trimmed = agentBadge.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty {
            return trimmed.uppercased()
        }
        return agentMonogram.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
    }
}

public struct SimpleLightingModel: Equatable {
    public var isOpen: Bool = false
    public var lightingEnabled: Bool = true
    public var autoSessionColor: Bool = true
    public var onlyGlowOnAttentionOrCompleted: Bool = true
    public var glowOnWorking: Bool = false
    public var ambientColor: String = "OceanBlue"
    public var workingColor: String = "EmeraldGreen"
    public var brightness: String = "Standard"
    public var autoOffTimeout: String = "ThreeMinutes"
    public var manualPreviewPhase: String? = nil
    public var suspendedByProtectedLayer: Bool = false
}

public struct KeycapCatalogItemModel: Identifiable, Equatable, Sendable {
    public var id: String { keycapId }
    public let keycapId: String
    public let silkCode: String
    public let shortLabel: String
    public let chineseHint: String
    public let glyphSymbol: String
    public let defaultActionId: String?
    public let isSelected: Bool
}

public struct ActionRowModel: Identifiable, Equatable, Sendable {
    public var id: String { actionId }
    public let actionId: String
    public let name: String
    public let category: String
    public let detail: String
    public let targetSummary: String
    public let executionAvailable: Bool
    public let unavailableReason: String
    public let isFavorite: Bool
    public let isCurrentlyBound: Bool
}

public struct MacroRowModel: Identifiable, Equatable {
    public let id: String
    public let name: String
    public let isMulti: Bool
    public let stepOrBranchSummary: String
    public let referenceCount: Int
    public let referenceSummary: String
    public let isCurrentlyBound: Bool
}

public struct ShortcutRecorderModel: Equatable {
    public var isRecording: Bool = false
    public var key: String = ""
    public var modifiers: [String] = []
    public var target: String = "frontmost"
    public var previewBadge: String = "未录制"
    public var validationError: String? = nil
}

public struct EditableInspectorModel: Equatable {
    public var selectedSurface: String = "Key0"
    public var selectedLogicalSlot: Int = 0
    public var selectedBindingId: String = "AG00"
    public var surfaceDisplayName: String = "按键 AG00"
    public var joystickDirection: String? = nil
    public var joystickMode: String = "logical_sectors"
    public var joystickModeSummary: String = ""
    public var v070HardwareMouseSupported: Bool = true
    public var bottomRowLayout: String = "split"
    public var supportsTaskRole: Bool = true
    public var slotRole: String = "TaskKey"
    public var boundActionId: String? = nil
    public var boundActionName: String = "未绑定"
    public var boundActionCategory: String = ""
    public var boundActionDetail: String = ""
    public var capabilityTarget: String = ""
    public var capabilityPrerequisites: String = ""
    public var capabilitySource: String = ""
    public var capabilityAvailable: Bool = true
    public var capabilityUnavailableReason: String = ""
    public var isAppleFnBound: Bool = false
    public var selectedKeycap: String = "Blank"
    public var keycapSearchQuery: String = ""
    public var filteredKeycaps: [KeycapCatalogItemModel] = []
    public var bindKeycapDefaultActionOnSelect: Bool = true
    public var shortcutRecorder: ShortcutRecorderModel = ShortcutRecorderModel()
    public var actionSearchQuery: String = ""
    public var actionCategoryFilter: String = "全部"
    public var availableCategories: [String] = []
    public var favoritesOnly: Bool = false
    public var filteredActions: [ActionRowModel] = []
    public var macros: [MacroRowModel] = []
    public var multis: [MacroRowModel] = []
    public var canAddLighting: Bool = false
    public var hasLayerLighting: Bool = false
    public var commandExecutionEnabled: Bool = false
}

public struct PendingPresetImportModel: Equatable, Identifiable {
    public var id: String { "\(name)|\(scope)|\(profileCount)|\(layerCount)|\(actionCount)" }
    public let name: String
    public let scope: String
    public let containsCompleteArchive: Bool
    public let profileCount: Int
    public let layerCount: Int
    public let actionCount: Int
}

public struct FavoriteSlotModel: Identifiable, Equatable {
    public var id: Int { slotIndex }
    public let slotIndex: Int
    public let profileId: String?
    public let title: String
    public let isActive: Bool
}

public struct RadialSlotConfigModel: Identifiable, Equatable {
    public let id: Int
    public let kind: String
    public let label: String
    public let text: String?
    public let bundleId: String?
    public let adapter: String?
    public let submit: Bool
    public let symbol: String
    public let colorHex: String
}

public struct MacroStepModel: Identifiable, Equatable {
    public var id: Int { index }
    public let index: Int
    public let summaryLabel: String
    public let macosKeySupported: Bool
}

public struct MacroEditorModel: Equatable {
    public let macroId: String?
    public let name: String
    public let steps: [MacroStepModel]
    public let draftKeyInput: String
    public let draftDelayMs: Int
    public let bindToSelectedSlot: Bool
    public let targetSlot: Int?
    public let referenceSummaries: [String]
    public let validationError: String?
    public let hostExecutionSupported: Bool
}

public struct MultiBranchModel: Identifiable, Equatable {
    public var id: String { branch }
    public let branch: String
    public let title: String
    public let targetKind: String?
    public let targetId: String?
    public let targetDisplayName: String
}

public struct MultiTargetOptionModel: Equatable, Identifiable {
    public let id: String
    public let label: String

    public init(id: String, label: String) {
        self.id = id
        self.label = label
    }
}

public struct MultiEditorModel: Equatable {
    public let multiId: String?
    public let name: String
    public let termMs: Int
    public let branches: [MultiBranchModel]
    public let bindToSelectedSlot: Bool
    public let targetSlot: Int?
    public let availableActions: [MultiTargetOptionModel]
    public let availableMacros: [MultiTargetOptionModel]
    public let referenceSummaries: [String]
    public let validationError: String?
}

public struct LightingZoneModel: Equatable {
    public let zone: String
    public let zoneTitle: String
    public let effect: String
    public let brightnessPercent: Int
    public let speedPercent: Int
    public let magicPercent: Int
    public let colorHex: String
    public let canEditColor: Bool
    public let canEditBrightness: Bool
    public let canEditSpeed: Bool
    public let canEditMagic: Bool
}

public struct LightingEditorModel: Equatable {
    public let profileId: String
    public let layerId: String
    public let layerName: String
    public let applyToAllLayers: Bool
    public let canAddLighting: Bool
    public let hasLighting: Bool
    public let backlight: LightingZoneModel?
    public let underglow: LightingZoneModel?
    public let previewActive: Bool
    public let previewRemainingSecs: Int
    public let validationError: String?
}

public struct ComparisonRowModel: Identifiable, Equatable {
    public var id: String { path }
    public let path: String
    public let label: String
    public let baseSummary: String
    public let localSummary: String
    public let deviceSummary: String
    public let resultBadge: String
    public let isConflict: Bool
}

public struct ReconnectComparisonModel: Equatable {
    public let token: String
    public let revision: Int
    public let identityMatches: Bool
    public let identityConflict: Bool
    public let identityConfirmationRequired: Bool
    public let identityUserConfirmed: Bool
    public let canMerge: Bool
    public let conflicts: [String]
    public let rows: [ComparisonRowModel]
    public let errorMessage: String?
}

public struct ApplyChangeRowModel: Identifiable, Equatable {
    public let id: String
    public let kind: String
    public let locationLabel: String
    public let before: String
    public let after: String
}

public struct ApplyPreparationModel: Equatable {
    public let token: String
    public let kind: String
    public let documentId: String
    public let revision: Int
    public let documentSha256: String
    public let plannedKeymapSha256: String
    public let beforeSummary: String
    public let afterSummary: String
    public let changes: [ApplyChangeRowModel]
    public let backupPrepared: Bool
    public let backupPath: String?
    public let manifestSha256: String?
    public let candidateTaken: Bool
    public let candidateOperationId: String?
    public let unavailableReason: String
    public let errorMessage: String?
}

public enum ActiveModalModel: Identifiable, Equatable {
    case macroEditor(MacroEditorModel)
    case multiEditor(MultiEditorModel)
    case lightingEditor(LightingEditorModel)
    case reconnectComparison(ReconnectComparisonModel)
    case applyPreparation(ApplyPreparationModel)

    public var id: String {
        switch self {
        case .macroEditor(let m): return "macro-\(m.macroId ?? "new")"
        case .multiEditor(let m): return "multi-\(m.multiId ?? "new")"
        case .lightingEditor(let m): return "lighting-\(m.layerId)"
        case .reconnectComparison(let m): return "reconnect-\(m.token)"
        case .applyPreparation(let m): return "apply-\(m.token)"
        }
    }
}

public struct CheatSheetCellModel: Identifiable, Equatable, Sendable {
    public var id: String { bindingId }
    public let bindingId: String
    public let controlName: String
    public let label: String
    public let shortLabel: String
    public let available: Bool

    public init(
        bindingId: String,
        controlName: String,
        label: String,
        shortLabel: String? = nil,
        available: Bool
    ) {
        self.bindingId = bindingId
        self.controlName = controlName
        self.label = label
        self.shortLabel = shortLabel ?? label
        self.available = available
    }
}

public struct CheatSheetModel: Equatable, Sendable {
    public var profileName: String = ""
    public var routingSummary: String = ""
    public var joystickMode: String = "logical_sectors"
    public var agentName: String? = nil
    public var agentPhaseLabel: String? = nil
    public var agentVoiceSummary: String? = nil
    public var keyCells: [CheatSheetCellModel] = []

    public init(
        profileName: String = "",
        routingSummary: String = "",
        joystickMode: String = "logical_sectors",
        agentName: String? = nil,
        agentPhaseLabel: String? = nil,
        agentVoiceSummary: String? = nil,
        keyCells: [CheatSheetCellModel] = []
    ) {
        self.profileName = profileName
        self.routingSummary = routingSummary
        self.joystickMode = joystickMode
        self.agentName = agentName
        self.agentPhaseLabel = agentPhaseLabel
        self.agentVoiceSummary = agentVoiceSummary
        self.keyCells = keyCells
    }
}

public struct PowerStatusBadgeModel: Equatable, Sendable {
    public var batteryPercent: Int?
    public var isCharging: Bool?
    public var linePowered: Bool
    public var usbHostHold: Bool
    public var usbMode: String
    public var pmMode: String
    public var hostSleepStatus: String
    public var summaryLabel: String

    public init(
        batteryPercent: Int? = nil,
        isCharging: Bool? = nil,
        linePowered: Bool = false,
        usbHostHold: Bool = false,
        usbMode: String = "",
        pmMode: String = "",
        hostSleepStatus: String = "awake",
        summaryLabel: String = ""
    ) {
        self.batteryPercent = batteryPercent
        self.isCharging = isCharging
        self.linePowered = linePowered
        self.usbHostHold = usbHostHold
        self.usbMode = usbMode
        self.pmMode = pmMode
        self.hostSleepStatus = hostSleepStatus
        self.summaryLabel = summaryLabel
    }
}

public struct CandidateDeviceModel: Equatable, Sendable, Identifiable {
    public var id: String { selectorKey }
    public let path: String
    public let product: String
    public let serialNumber: String?
    public let selectorKey: String
    public let displayLabel: String
    public let isConnected: Bool
    public let isPreferred: Bool

    public init(
        path: String,
        product: String,
        serialNumber: String? = nil,
        selectorKey: String? = nil,
        displayLabel: String = "",
        isConnected: Bool = false,
        isPreferred: Bool = false
    ) {
        self.path = path
        self.product = product
        self.serialNumber = serialNumber
        if let explicit = selectorKey?.trimmingCharacters(in: .whitespacesAndNewlines), !explicit.isEmpty {
            self.selectorKey = explicit
        } else if let serial = serialNumber?.trimmingCharacters(in: .whitespacesAndNewlines), !serial.isEmpty {
            self.selectorKey = serial
        } else {
            self.selectorKey = path
        }
        self.displayLabel = displayLabel
        self.isConnected = isConnected
        self.isPreferred = isPreferred
    }
}

public struct HeaderSliceModel: Equatable {
    public var engineVersion: String = "0.15.3"
    public var readyKind: String = "Ready"
    public var readyText: String = "已就绪"
    public var bannerKind: String = "Ready"
    public var bannerText: String = "就绪"
    public var showConnectButton: Bool = true
    public var showReturnToHostButton: Bool = false
    public var hostExecutionEnabled: Bool = false
    public var accessibilityTrusted: Bool = true
    public var canRetryHostCleanup: Bool = false
    public var canEditDraft: Bool = true
    public var canUndo: Bool = false
    public var canRedo: Bool = false
    public var busy: Bool = false
    public var cheatSheetVisible: Bool = false
    public var deviceConnected: Bool = false
    public var deviceSummary: String = "Creator Micro 2 (303A:8298) · 离线草稿模式"
    public var powerStatus: PowerStatusBadgeModel? = nil
    public var candidateDevices: [CandidateDeviceModel] = []
    public var preferredDeviceSerial: String? = nil
    public var uiLanguage: UiLanguagePreference = .system
    public var resolvedLocale: ResolvedLocale = .zhHans
    public var silentAtLogin: Bool = true
    public var documentRevision: Int = 0
    public var hostRevision: Int = 0
    public init() {}
}

public struct SidebarSliceModel: Equatable {
    public var sidebarRows: [SidebarRowModel] = []
    public var boardLayers: BoardLayersModel = BoardLayersModel()
    public var selectedProfileId: String? = nil
    public var selectedDisplayName: String = "未选择方案"
    public var activeHostProfileId: String? = nil
    public var activeHostProfileName: String = "Antigravity"
    public var unifiedProfileMode: Bool = true
    public var sideButtonBehavior: String = "cycle_quick_profiles"
    public var quickSwitchProfileIds: [String] = []
    public var activeProfileDisplayName: String = ""
    public var scrollChannelAvailable: Bool = false
    public var isProfileLocked: Bool = false
    public var lockedProfileId: String? = nil
    public var accessibilityTrusted: Bool = true
    public var showOtherProfiles: Bool = false
    public var editingDevice: Bool = false
    public var canMoveUp: Bool = false
    public var canMoveDown: Bool = false
    public var canDelete: Bool = false
    public var selectedLayerId: String? = nil
    public var layerTabs: [LayerTabModel] = []
    public var inspectorLayerName: String = "默认层"
    public var isProtectedLayer: Bool = false
    public var lastExportedPreset: String? = nil
    public init() {}

    public var selectedRawName: String {
        sidebarRows.first(where: { $0.isSelected })?.rawName ?? selectedDisplayName
    }

    public var effectiveActiveProfileDisplayName: String {
        activeProfileDisplayName.isEmpty ? activeHostProfileName : activeProfileDisplayName
    }

    public var showsLegacyBoardLayerControls: Bool {
        !unifiedProfileMode
    }

    public var showsProfileLockControls: Bool {
        !unifiedProfileMode
    }

    public var showsInlineJoystickFlashSyncControls: Bool {
        !unifiedProfileMode
    }

    public func stageStatusSubtitle(deviceConnected: Bool, locale: ResolvedLocale) -> String {
        guard unifiedProfileMode else {
            return boardLayers.observedStatus
        }
        if deviceConnected {
            let activeName = DesktopAgent.displayName(effectiveActiveProfileDisplayName, locale: locale)
            return "\(L10n.tr("小键盘已连接", locale)) · \(activeName)"
        }
        return "\(L10n.tr("未连接小键盘", locale)) · \(L10n.tr("离线草稿模式", locale))"
    }

    public func quickSwitchStripItems() -> [QuickSwitchStripItem] {
        Self.orderedQuickSwitchItems(
            rows: sidebarRows,
            quickSwitchProfileIds: quickSwitchProfileIds,
            activeProfileId: activeHostProfileId,
            selectedProfileId: selectedProfileId
        )
    }

    public static func orderedQuickSwitchItems(
        rows: [SidebarRowModel],
        quickSwitchProfileIds: [String],
        activeProfileId: String?,
        selectedProfileId: String? = nil
    ) -> [QuickSwitchStripItem] {
        let rowsById = Dictionary(rows.map { ($0.profileId, $0) }, uniquingKeysWith: { first, _ in first })
        var seen = Set<String>()
        var items: [QuickSwitchStripItem] = []

        func makeItem(_ row: SidebarRowModel, isMember: Bool) -> QuickSwitchStripItem {
            let isActive = activeProfileId != nil
                ? (row.profileId == activeProfileId)
                : row.isActiveHost
            let isSelected = selectedProfileId != nil
                ? (row.profileId == selectedProfileId)
                : row.isSelected
            return QuickSwitchStripItem(
                profileId: row.profileId,
                rawName: row.rawName,
                displayName: row.displayName,
                isActive: isActive,
                isSelected: isSelected,
                isQuickSwitchMember: isMember
            )
        }

        for id in quickSwitchProfileIds {
            guard seen.insert(id).inserted, let row = rowsById[id] else { continue }
            items.append(makeItem(row, isMember: true))
        }

        for extraId in [activeProfileId, selectedProfileId].compactMap({ $0 }) {
            guard seen.insert(extraId).inserted, let row = rowsById[extraId] else { continue }
            items.append(makeItem(row, isMember: false))
        }

        return items
    }
}

public struct CanvasSliceModel: Equatable {
    public var selectedProfileId: String? = nil
    public var selectedDisplayName: String = "未选择方案"
    public var selectedLayerId: String? = nil
    public var selectedSurface: String = "Key0"
    public var selectedLogicalSlot: Int = 0
    public var selectedJoystickDirection: String = "North"
    public var bottomRowLayout: String = "split"
    public var showKeycapIcons: Bool = true
    public var showKeycapLabels: Bool = true
    public var encoderCcwLabel: String = "上滚"
    public var encoderCwLabel: String = "下滚"
    public var encoderPressLabel: String = "按压"
    public var encoderHoldLabel: String = ""
    public var encoderSelectedSlot: Int? = nil
    public var encoderRingGlowHex: String = "#14C76B"
    public var joystickMode: String = "logical_sectors"
    public var joystickModeLabel: String = "八向摇杆"
    public var joystickActiveDirection: String = "North"
    public var joystickIsSelected: Bool = false
    public var joystickSectors: [JoystickSectorModel] = []
    public var keycapCells: [KeycapCellModel] = []
    public var statusLedHex: String = "#14C76B"
    public var underglowHex: String = "#3B82F6"
    public var boardPreviewLayer: Int? = nil
    public var touchLedStates: [Bool] = [true, true, true]
    public var boardPreviewLabel: String = "USB 默认方案预览"
    public var protectedLock: ProtectedLockModel? = nil
    public var canEditBindings: Bool = true
    public var canAddLighting: Bool = true
    public var canExportOrCopyLayer: Bool = true
    public var deviceConnected: Bool = false
    public var hostExecutionEnabled: Bool = false
    public init() {}
}

public struct SessionStripSliceModel: Equatable {
    public var sessionSlots: [SessionSlotModel] = []
    public var attentionCount: Int = 0
    public var unreadCompletedCount: Int = 0
    public var workingCount: Int = 0
    public var topSixBoundAsSessionKeys: Bool = false
    public var canMutateSessionLayout: Bool = true
    public var simpleLighting: SimpleLightingModel = SimpleLightingModel()
    public var unifiedInboxMode: Bool = false
    public var intentBoundAgent: String? = nil
    public var inboxUrgentCount: Int = 0
    public init() {}
}

public struct InspectorSliceModel: Equatable {
    public var selectedProfileId: String? = nil
    public var selectedDisplayName: String = "未选择方案"
    public var selectedLogicalSlot: Int = 0
    public var selectedSurface: String = "Key0"
    public var selectedJoystickDirection: String = "North"
    public var bottomRowLayout: String = "split"
    public var selectedSlotRole: String = "TaskKey"
    public var inspectorLayerName: String = "默认层"
    public var isProtectedLayer: Bool = false
    public var protectedLock: ProtectedLockModel? = nil
    public var editableInspector: EditableInspectorModel? = EditableInspectorModel()
    public init() {}
}

public struct StatusMenuSliceModel: Equatable {
    public var activeProfileName: String = "Antigravity"
    public var routingModeSummary: String = "手动选择方案 · 按键映射已启用"
    public var unifiedProfileMode: Bool = true
    public var favorites2x2: [FavoriteSlotModel] = []
    public var hostExecutionEnabled: Bool = false
    public var isProfileLocked: Bool = false
    public var lockedProfileId: String? = nil
    public var accessibilityTrusted: Bool = true
    public var competingHostNotice: String? = nil
    public var hostCautionNotice: String? = nil
    public var canRetryHostCleanup: Bool = false
    public var radialMenuEnabled: Bool = false
    public var radialConfirmMode: String = "encoder_press"
    public var radialReadiness: String = "Ready"
    public var radialSlots: [RadialSlotConfigModel] = []
    public var lightingEnabled: Bool = true
    public var cheatSheetPreview: CheatSheetModel? = nil
    public var powerStatus: PowerStatusBadgeModel? = nil
    public var candidateDevices: [CandidateDeviceModel] = []
    public var preferredDeviceSerial: String? = nil
    public var pendingImport: PendingPresetImportModel? = nil
    public var presetError: String? = nil
    public init() {}

    public var showsLockControls: Bool {
        !unifiedProfileMode
    }

    public func displaySubtitle(locale: ResolvedLocale) -> String {
        if !hostExecutionEnabled {
            return L10n.tr((!unifiedProfileMode && isProfileLocked) ? "已锁定 · 已暂停软件按键映射" : "已暂停软件按键映射", locale)
        }
        if unifiedProfileMode {
            let cleaned = routingModeSummary
                .replacingOccurrences(of: "已锁定 · ", with: "")
                .replacingOccurrences(of: "Locked · ", with: "")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            return cleaned.isEmpty ? L10n.tr("按键映射已启用", locale) : cleaned
        }
        return routingModeSummary
    }
}

public struct ModelHudRow: Identifiable, Equatable, Sendable {
    public let id: String
    public let label: String
    public let isCurrent: Bool

    public init(id: String, label: String, isCurrent: Bool = false) {
        self.id = id
        self.label = label
        self.isCurrent = isCurrent
    }
}

public struct ModelEffortHudProjection: Equatable, Sendable {
    public let agentId: String
    public let agentLabel: String
    public let models: [ModelHudRow]
    public let selectedModelIndex: Int
    public let efforts: [String]
    public let selectedEffortIndex: Int
    public let isAxFallback: Bool
    public let hintText: String

    public init(
        agentId: String,
        agentLabel: String,
        models: [ModelHudRow],
        selectedModelIndex: Int = 0,
        efforts: [String] = [],
        selectedEffortIndex: Int = 0,
        isAxFallback: Bool = false,
        hintText: String = ""
    ) {
        self.agentId = agentId
        self.agentLabel = agentLabel
        self.models = models
        self.selectedModelIndex = selectedModelIndex
        self.efforts = efforts
        self.selectedEffortIndex = selectedEffortIndex
        self.isAxFallback = isAxFallback
        self.hintText = hintText
    }
}

public enum ActiveHudContent: Equatable, Sendable {
    case hidden
    case suppressedByActiveWorkbench
    case passiveToast(profileName: String, modeSummary: String)
    case interactiveCheatSheet(CheatSheetModel)
    case modelEffortPicker(ModelEffortHudProjection)
}

public struct OverlaySliceModel: Equatable, Sendable {
    public var cheatSheetVisible: Bool = false
    public var cheatSheet: CheatSheetModel? = nil
    public var content: ActiveHudContent = .hidden

    public var modelEffortPicker: ModelEffortHudProjection? {
        if case .modelEffortPicker(let projection) = content {
            return projection
        }
        return nil
    }

    public init(
        cheatSheetVisible: Bool = false,
        cheatSheet: CheatSheetModel? = nil,
        content: ActiveHudContent = .hidden
    ) {
        self.cheatSheetVisible = cheatSheetVisible
        self.cheatSheet = cheatSheet
        self.content = content
    }
}

public struct FooterSliceModel: Equatable {
    public var statusMessage: String = "已就绪"
    public var lastExportedDiagnosticsPath: String? = nil
    public init() {}
}

extension KeyedDecodingContainer {
    func lossy<T: Decodable>(_ key: Key, _ fallback: T) -> T {
        lossyOpt(key) ?? fallback
    }

    func lossyOpt<T: Decodable>(_ key: Key) -> T? {
        try? decodeIfPresent(T.self, forKey: key)
    }

    // A malformed row must not discard the other rows or change their wire indices.
    func lossyArray<Element: Decodable>(_ key: Key) -> [Element] {
        guard var rows = try? nestedUnkeyedContainer(forKey: key) else { return [] }
        var result: [Element] = []
        while !rows.isAtEnd {
            guard let row = try? rows.superDecoder() else { break }
            if let value = try? Element(from: row) { result.append(value) }
        }
        return result
    }
}

extension SidebarRowModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case profileId = "profile_id", rawName = "raw_name", displayName = "display_name"
        case badgeMonogram = "badge_monogram", canonicalAgent = "canonical_agent"
        case isSelected = "is_selected", isActiveHost = "is_active_host"
        case isProtectedOai = "is_protected_oai", appInstalled = "app_installed"
        case isManualFallback = "is_manual_fallback"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        profileId = c.lossy(.profileId, "")
        rawName = c.lossy(.rawName, "")
        displayName = c.lossy(.displayName, "")
        badgeMonogram = c.lossy(.badgeMonogram, "")
        canonicalAgent = c.lossyOpt(.canonicalAgent)
        isSelected = c.lossy(.isSelected, false)
        isActiveHost = c.lossy(.isActiveHost, false)
        isProtectedOai = c.lossy(.isProtectedOai, false)
        appInstalled = c.lossy(.appInstalled, true)
        isManualFallback = c.lossy(.isManualFallback, false)
    }
}

extension BoardProfileChoiceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case profileId = "profile_id", displayName = "display_name"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        profileId = try c.decode(String.self, forKey: .profileId)
        displayName = try c.decode(String.self, forKey: .displayName)
    }
}

extension BoardLayerModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case layer, leds, profileId = "profile_id", displayName = "display_name", owner
        case isPreviewSelected = "is_preview_selected", assignmentIssue = "assignment_issue"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        layer = try c.decode(Int.self, forKey: .layer)
        leds = try c.decode([Bool].self, forKey: .leds)
        profileId = c.lossyOpt(.profileId)
        displayName = c.lossy(.displayName, "未分配")
        owner = c.lossy(.owner, "Unassigned")
        isPreviewSelected = c.lossy(.isPreviewSelected, false)
        assignmentIssue = c.lossyOpt(.assignmentIssue)
        guard leds.count == 3 else {
            throw DecodingError.dataCorruptedError(forKey: .leds, in: c, debugDescription: "Expected three LEDs")
        }
    }
}

extension BoardLayersModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case layers, profileChoices = "profile_choices"
        case usbStartupProfileId = "usb_startup_profile_id"
        case usbStartupDisplayName = "usb_startup_display_name"
        case usbPreviewSelected = "usb_preview_selected", observedLayer = "observed_layer"
        case observedProfileKind = "observed_profile_kind", observedStatus = "observed_status"
        case applyBlockReason = "apply_block_reason", canApply = "can_apply"
        case configurationObserved = "configuration_observed", keyboardGrabbed = "keyboard_grabbed"
        case firstEventVerified = "first_event_verified", runtimeReady = "runtime_ready"
        case restoreAvailable = "restore_available"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        layers = c.lossyArray(.layers)
        profileChoices = c.lossyArray(.profileChoices)
        usbStartupProfileId = c.lossyOpt(.usbStartupProfileId)
        usbStartupDisplayName = c.lossy(.usbStartupDisplayName, usbStartupDisplayName)
        usbPreviewSelected = c.lossy(.usbPreviewSelected, false)
        observedLayer = c.lossyOpt(.observedLayer)
        observedProfileKind = c.lossyOpt(.observedProfileKind)
        observedStatus = c.lossy(.observedStatus, observedStatus)
        applyBlockReason = c.lossy(.applyBlockReason, "写入小键盘尚未可用")
        canApply = c.lossy(.canApply, canApply)
        configurationObserved = c.lossy(.configurationObserved, configurationObserved)
        keyboardGrabbed = c.lossy(.keyboardGrabbed, keyboardGrabbed)
        firstEventVerified = c.lossy(.firstEventVerified, firstEventVerified)
        runtimeReady = c.lossy(.runtimeReady, runtimeReady)
        restoreAvailable = c.lossy(.restoreAvailable, restoreAvailable)
    }
}

extension LayerTabModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case layerId = "layer_id", name, isSelected = "is_selected"
        case isProtectedOai = "is_protected_oai"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        layerId = c.lossy(.layerId, "")
        name = c.lossy(.name, "")
        isSelected = c.lossy(.isSelected, false)
        isProtectedOai = c.lossy(.isProtectedOai, false)
    }
}

extension ProtectedLockModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case isLocked = "is_locked", layerId = "layer_id", layerName = "layer_name"
        case ownerClientName = "owner_client_name", lockBadgeText = "lock_badge_text"
        case explanationText = "explanation_text", unlockButtonTitle = "unlock_button_title"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        isLocked = c.lossy(.isLocked, true)
        layerId = c.lossy(.layerId, "")
        layerName = c.lossy(.layerName, "")
        ownerClientName = c.lossy(.ownerClientName, "原生客户端")
        lockBadgeText = c.lossy(.lockBadgeText, "原生保护层 · 只读")
        explanationText = c.lossy(.explanationText, "")
        unlockButtonTitle = c.lossy(.unlockButtonTitle, "切到自定义层解锁编辑")
    }
}

extension KeycapCellModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case surface, primarySlot = "primary_slot", effectiveSlot = "effective_slot"
        case bindingId = "binding_id", row, col, spanCols = "span_cols"
        case silkscreenIcon = "silkscreen_icon", keycapId = "keycap_id", slotRole = "slot_role"
        case conciseCaption = "concise_caption", fullActionTitle = "full_action_title"
        case isSessionSlot = "is_session_slot", isSelected = "is_selected"
        case isAvailable = "is_available", perKeyLedHex = "per_key_led_hex"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        surface = c.lossy(.surface, "Key0")
        primarySlot = c.lossy(.primarySlot, 0)
        effectiveSlot = c.lossy(.effectiveSlot, 0)
        bindingId = c.lossy(.bindingId, "AG00")
        row = c.lossy(.row, 0)
        col = c.lossy(.col, 0)
        spanCols = c.lossy(.spanCols, 1)
        silkscreenIcon = c.lossy(.silkscreenIcon, "⌘")
        keycapId = c.lossy(.keycapId, "Blank")
        slotRole = c.lossy(.slotRole, "ActionKey")
        conciseCaption = c.lossy(.conciseCaption, "未绑定")
        fullActionTitle = c.lossy(.fullActionTitle, "未绑定")
        isSessionSlot = c.lossyOpt(.isSessionSlot)
        isSelected = c.lossy(.isSelected, false)
        isAvailable = c.lossy(.isAvailable, true)
        perKeyLedHex = c.lossy(.perKeyLedHex, "#222222")
    }
}

extension JoystickSectorModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case direction, logicalSlot = "logical_slot", conciseLabel = "concise_label"
        case isSelected = "is_selected"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        direction = c.lossy(.direction, "North")
        logicalSlot = c.lossy(.logicalSlot, 16)
        conciseLabel = c.lossy(.conciseLabel, "")
        isSelected = c.lossy(.isSelected, false)
    }
}

extension SessionSlotModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case slotIndex = "slot_index", keyBindingId = "key_binding_id", mode, status, kind
        case agentMonogram = "agent_monogram", agentBadge = "agent_badge", title, subtitle
        case isUnreadBlueDot = "is_unread_blue_dot", isWorkingAnimated = "is_working_animated"
        case isBoundToTopKey = "is_bound_to_top_key", ledColorHex = "led_color_hex"
        case hasAssignedPlace = "place", statusDetail = "status_detail"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        slotIndex = c.lossy(.slotIndex, 0)
        keyBindingId = c.lossy(.keyBindingId, "AG00")
        mode = c.lossy(.mode, "Recent")
        status = c.lossy(.status, "Idle")
        kind = c.lossy(.kind, "Idle")
        agentMonogram = c.lossy(.agentMonogram, "")
        agentBadge = c.lossy(.agentBadge, "")
        title = c.lossy(.title, "")
        subtitle = c.lossy(.subtitle, "")
        isUnreadBlueDot = c.lossy(.isUnreadBlueDot, false)
        isWorkingAnimated = c.lossy(.isWorkingAnimated, false)
        isBoundToTopKey = c.lossy(.isBoundToTopKey, false)
        ledColorHex = c.lossy(.ledColorHex, "#222222")
        hasAssignedPlace = (try? c.decodeNil(forKey: .hasAssignedPlace)) == false
        statusDetail = c.lossyOpt(.statusDetail)
    }
}

extension SimpleLightingModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case isOpen = "is_open", lightingEnabled = "lighting_enabled"
        case autoSessionColor = "auto_session_color"
        case onlyGlowOnAttentionOrCompleted = "only_glow_on_attention_or_completed"
        case glowOnWorking = "glow_on_working", ambientColor = "ambient_color"
        case workingColor = "working_color", brightness, autoOffTimeout = "auto_off_timeout"
        case manualPreviewPhase = "manual_preview_phase"
        case suspendedByProtectedLayer = "suspended_by_protected_layer"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        isOpen = c.lossy(.isOpen, isOpen)
        lightingEnabled = c.lossy(.lightingEnabled, lightingEnabled)
        autoSessionColor = c.lossy(.autoSessionColor, autoSessionColor)
        onlyGlowOnAttentionOrCompleted = c.lossy(.onlyGlowOnAttentionOrCompleted, onlyGlowOnAttentionOrCompleted)
        glowOnWorking = c.lossy(.glowOnWorking, glowOnWorking)
        ambientColor = c.lossy(.ambientColor, ambientColor)
        workingColor = c.lossy(.workingColor, workingColor)
        brightness = c.lossy(.brightness, brightness)
        autoOffTimeout = c.lossy(.autoOffTimeout, autoOffTimeout)
        manualPreviewPhase = c.lossyOpt(.manualPreviewPhase)
        suspendedByProtectedLayer = c.lossy(.suspendedByProtectedLayer, suspendedByProtectedLayer)
    }
}

extension KeycapCatalogItemModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case keycapId = "id", silkCode = "silk_code", shortLabel = "short_label"
        case chineseHint = "chinese_hint", glyphSymbol = "glyph_symbol"
        case defaultActionId = "default_action_id", isSelected = "is_selected"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        keycapId = c.lossy(.keycapId, "Blank")
        silkCode = c.lossy(.silkCode, "BLANK")
        shortLabel = c.lossy(.shortLabel, "")
        chineseHint = c.lossy(.chineseHint, "")
        glyphSymbol = c.lossy(.glyphSymbol, "□")
        defaultActionId = c.lossyOpt(.defaultActionId)
        isSelected = c.lossy(.isSelected, false)
    }
}

extension ActionRowModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case actionId = "action_id", name, category, detail, targetSummary = "target_summary"
        case executionAvailable = "execution_available", unavailableReason = "unavailable_reason"
        case isFavorite = "is_favorite", isCurrentlyBound = "is_currently_bound"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        actionId = c.lossy(.actionId, "")
        name = c.lossy(.name, "")
        category = c.lossy(.category, "")
        detail = c.lossy(.detail, "")
        targetSummary = c.lossy(.targetSummary, "")
        executionAvailable = c.lossy(.executionAvailable, true)
        unavailableReason = c.lossy(.unavailableReason, "")
        isFavorite = c.lossy(.isFavorite, false)
        isCurrentlyBound = c.lossy(.isCurrentlyBound, false)
    }
}

extension MacroRowModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case id, name, isMulti = "is_multi", stepOrBranchSummary = "step_or_branch_summary"
        case referenceCount = "reference_count", referenceSummary = "reference_summary"
        case isCurrentlyBound = "is_currently_bound"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.lossy(.id, "")
        name = c.lossy(.name, "")
        isMulti = c.lossy(.isMulti, false)
        stepOrBranchSummary = c.lossy(.stepOrBranchSummary, "")
        referenceCount = c.lossy(.referenceCount, 0)
        referenceSummary = c.lossy(.referenceSummary, "")
        isCurrentlyBound = c.lossy(.isCurrentlyBound, false)
    }
}

extension ShortcutRecorderModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case isRecording = "is_recording", key, modifiers, target, previewBadge = "preview_badge"
        case validationError = "validation_error"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        isRecording = c.lossy(.isRecording, isRecording)
        key = c.lossy(.key, key)
        modifiers = c.lossy(.modifiers, modifiers)
        target = c.lossy(.target, target)
        previewBadge = c.lossy(.previewBadge, previewBadge)
        validationError = c.lossyOpt(.validationError)
    }
}

extension EditableInspectorModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case selectedSurface = "selected_surface", selectedLogicalSlot = "selected_logical_slot"
        case selectedBindingId = "selected_binding_id", surfaceDisplayName = "surface_display_name"
        case joystickDirection = "joystick_direction", joystickMode = "joystick_mode"
        case joystickModeSummary = "joystick_mode_summary"
        case v070HardwareMouseSupported = "v070_hardware_mouse_supported"
        case bottomRowLayout = "bottom_row_layout", supportsTaskRole = "supports_task_role"
        case slotRole = "slot_role", boundActionId = "bound_action_id"
        case boundActionName = "bound_action_name", boundActionCategory = "bound_action_category"
        case boundActionDetail = "bound_action_detail", isAppleFnBound = "is_apple_fn_bound"
        case selectedKeycap = "selected_keycap", keycapSearchQuery = "keycap_search_query"
        case filteredKeycaps = "filtered_keycaps"
        case bindKeycapDefaultActionOnSelect = "bind_keycap_default_action_on_select"
        case shortcutRecorder = "shortcut_recorder", actionSearchQuery = "action_search_query"
        case actionCategoryFilter = "action_category_filter"
        case availableCategories = "available_categories", favoritesOnly = "favorites_only"
        case filteredActions = "filtered_actions", macros, multis
        case canAddLighting = "can_add_lighting", hasLayerLighting = "has_layer_lighting"
        case commandExecutionEnabled = "command_execution_enabled"
        case boundCapability = "bound_capability"
    }
    private enum CapabilityKeys: String, CodingKey {
        case target, prerequisites, source, executionAvailable = "execution_available"
        case unavailableReason = "unavailable_reason"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        selectedSurface = c.lossy(.selectedSurface, selectedSurface)
        selectedLogicalSlot = c.lossy(.selectedLogicalSlot, selectedLogicalSlot)
        selectedBindingId = c.lossy(.selectedBindingId, selectedBindingId)
        surfaceDisplayName = c.lossy(.surfaceDisplayName, surfaceDisplayName)
        joystickDirection = c.lossyOpt(.joystickDirection)
        joystickMode = c.lossy(.joystickMode, joystickMode)
        joystickModeSummary = c.lossy(.joystickModeSummary, joystickModeSummary)
        v070HardwareMouseSupported = c.lossy(.v070HardwareMouseSupported, v070HardwareMouseSupported)
        bottomRowLayout = c.lossy(.bottomRowLayout, bottomRowLayout)
        supportsTaskRole = c.lossy(.supportsTaskRole, supportsTaskRole)
        slotRole = c.lossy(.slotRole, slotRole)
        boundActionId = c.lossyOpt(.boundActionId)
        boundActionName = c.lossy(.boundActionName, boundActionName)
        boundActionCategory = c.lossy(.boundActionCategory, boundActionCategory)
        boundActionDetail = c.lossy(.boundActionDetail, boundActionDetail)
        isAppleFnBound = c.lossy(.isAppleFnBound, isAppleFnBound)
        selectedKeycap = c.lossy(.selectedKeycap, selectedKeycap)
        keycapSearchQuery = c.lossy(.keycapSearchQuery, keycapSearchQuery)
        filteredKeycaps = c.lossyArray(.filteredKeycaps)
        bindKeycapDefaultActionOnSelect = c.lossy(.bindKeycapDefaultActionOnSelect, bindKeycapDefaultActionOnSelect)
        shortcutRecorder = c.lossy(.shortcutRecorder, shortcutRecorder)
        actionSearchQuery = c.lossy(.actionSearchQuery, actionSearchQuery)
        actionCategoryFilter = c.lossy(.actionCategoryFilter, actionCategoryFilter)
        availableCategories = c.lossy(.availableCategories, availableCategories)
        favoritesOnly = c.lossy(.favoritesOnly, favoritesOnly)
        filteredActions = c.lossyArray(.filteredActions)
        macros = c.lossyArray(.macros)
        multis = c.lossyArray(.multis)
        canAddLighting = c.lossy(.canAddLighting, canAddLighting)
        hasLayerLighting = c.lossy(.hasLayerLighting, hasLayerLighting)
        commandExecutionEnabled = c.lossy(.commandExecutionEnabled, commandExecutionEnabled)
        if let cap = try? c.nestedContainer(keyedBy: CapabilityKeys.self, forKey: .boundCapability) {
            capabilityTarget = cap.lossy(.target, "")
            capabilityPrerequisites = cap.lossy(.prerequisites, [String]()).joined(separator: " · ")
            capabilitySource = cap.lossy(.source, "")
            capabilityAvailable = cap.lossy(.executionAvailable, true)
            capabilityUnavailableReason = cap.lossy(.unavailableReason, "")
        }
    }
}

extension PendingPresetImportModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case name, scope, containsCompleteArchive = "contains_complete_archive"
        case profileCount = "profile_count", layerCount = "layer_count"
        case actionCount = "action_count"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = c.lossy(.name, "预设方案")
        scope = c.lossy(.scope, "document")
        containsCompleteArchive = c.lossy(.containsCompleteArchive, false)
        profileCount = c.lossy(.profileCount, 0)
        layerCount = c.lossy(.layerCount, 0)
        actionCount = c.lossy(.actionCount, 0)
    }
}

extension FavoriteSlotModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case slotIndex = "slot", profileId = "profile_id", title, isActive = "is_active"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        slotIndex = c.lossy(.slotIndex, decoder.codingPath.last?.intValue ?? 0)
        profileId = c.lossyOpt(.profileId)
        title = c.lossy(.title, "未绑定")
        isActive = c.lossy(.isActive, false)
    }
}

extension RadialSlotConfigModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case kind, label, text, bundleId = "bundle_id", adapter, submit, symbol
        case colorHex = "color_hex"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = decoder.codingPath.last?.intValue ?? 0
        kind = c.lossy(.kind, "open_app")
        label = c.lossy(.label, "")
        text = c.lossyOpt(.text)
        bundleId = c.lossyOpt(.bundleId)
        adapter = c.lossyOpt(.adapter)
        submit = c.lossy(.submit, false)
        symbol = c.lossy(.symbol, "◎")
        colorHex = c.lossy(.colorHex, "#3B82F6")
    }
}

extension MacroStepModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case index, summaryLabel = "summary_label", macosKeySupported = "macos_key_supported"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        index = c.lossy(.index, 0)
        summaryLabel = c.lossy(.summaryLabel, "")
        macosKeySupported = c.lossy(.macosKeySupported, true)
    }
}

extension MacroEditorModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case macroId = "macro_id", name, steps, draftKeyInput = "draft_key_input"
        case draftDelayMs = "draft_delay_ms", bindToSelectedSlot = "bind_to_selected_slot"
        case targetSlot = "target_slot", referenceSummaries = "reference_summaries"
        case validationError = "validation_error"
        case hostExecutionSupported = "host_execution_supported"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        macroId = c.lossyOpt(.macroId)
        name = c.lossy(.name, "")
        steps = c.lossyArray(.steps)
        draftKeyInput = c.lossy(.draftKeyInput, "a")
        draftDelayMs = c.lossy(.draftDelayMs, 30)
        bindToSelectedSlot = c.lossy(.bindToSelectedSlot, true)
        targetSlot = c.lossyOpt(.targetSlot)
        referenceSummaries = c.lossy(.referenceSummaries, [])
        validationError = c.lossyOpt(.validationError)
        hostExecutionSupported = c.lossy(.hostExecutionSupported, true)
    }
}

extension MultiBranchModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case branch, title, targetDisplayName = "target_display_name", target
    }
    private enum TargetKeys: String, CodingKey {
        case Action, Macro
    }
    private enum ReferenceKeys: String, CodingKey {
        case actionId = "action_id"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        branch = c.lossy(.branch, "Tap")
        title = c.lossy(.title, "")
        targetDisplayName = c.lossy(.targetDisplayName, "未设置")
        let target = try? c.nestedContainer(keyedBy: TargetKeys.self, forKey: .target)
        let action = try? target?.nestedContainer(keyedBy: ReferenceKeys.self, forKey: .Action)
        let macro = try? target?.nestedContainer(keyedBy: ReferenceKeys.self, forKey: .Macro)
        targetKind = action != nil ? "Action" : (macro != nil ? "Macro" : nil)
        targetId = action?.lossyOpt(.actionId) ?? macro?.lossyOpt(.actionId)
    }
}

extension MultiTargetOptionModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case id, label
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        label = try c.decode(String.self, forKey: .label)
    }
}

extension MultiEditorModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case multiId = "multi_id", name, termMs = "term_ms", branches
        case bindToSelectedSlot = "bind_to_selected_slot", targetSlot = "target_slot"
        case availableActions = "available_actions", availableMacros = "available_macros"
        case referenceSummaries = "reference_summaries", validationError = "validation_error"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        multiId = c.lossyOpt(.multiId)
        name = c.lossy(.name, "")
        termMs = c.lossy(.termMs, 200)
        branches = c.lossyArray(.branches)
        bindToSelectedSlot = c.lossy(.bindToSelectedSlot, true)
        targetSlot = c.lossyOpt(.targetSlot)
        availableActions = c.lossyArray(.availableActions)
        availableMacros = c.lossyArray(.availableMacros)
        referenceSummaries = c.lossy(.referenceSummaries, [])
        validationError = c.lossyOpt(.validationError)
    }
}

extension LightingZoneModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case zone, zoneTitle = "zone_title", effect, brightnessPercent = "brightness_percent"
        case speedPercent = "speed_percent", magicPercent = "magic_percent", colorHex = "color_hex"
        case canEditColor = "can_edit_color", canEditBrightness = "can_edit_brightness"
        case canEditSpeed = "can_edit_speed", canEditMagic = "can_edit_magic"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        zone = c.lossy(.zone, "Backlight")
        zoneTitle = c.lossy(.zoneTitle, "")
        effect = c.lossy(.effect, "solid")
        brightnessPercent = c.lossy(.brightnessPercent, 100)
        speedPercent = c.lossy(.speedPercent, 50)
        magicPercent = c.lossy(.magicPercent, 50)
        colorHex = c.lossy(.colorHex, "#FFFFFF")
        canEditColor = c.lossy(.canEditColor, true)
        canEditBrightness = c.lossy(.canEditBrightness, true)
        canEditSpeed = c.lossy(.canEditSpeed, false)
        canEditMagic = c.lossy(.canEditMagic, false)
    }
}

extension LightingEditorModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case profileId = "profile_id", layerId = "layer_id", layerName = "layer_name"
        case applyToAllLayers = "apply_to_all_layers", canAddLighting = "can_add_lighting"
        case hasLighting = "has_lighting", backlight, underglow, previewActive = "preview_active"
        case previewRemainingSecs = "preview_remaining_secs", validationError = "validation_error"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        profileId = c.lossy(.profileId, "")
        layerId = c.lossy(.layerId, "")
        layerName = c.lossy(.layerName, "")
        applyToAllLayers = c.lossy(.applyToAllLayers, false)
        canAddLighting = c.lossy(.canAddLighting, false)
        hasLighting = c.lossy(.hasLighting, false)
        backlight = c.lossyOpt(.backlight)
        underglow = c.lossyOpt(.underglow)
        previewActive = c.lossy(.previewActive, false)
        previewRemainingSecs = c.lossy(.previewRemainingSecs, 0)
        validationError = c.lossyOpt(.validationError)
    }
}

extension ComparisonRowModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case path, label, baseSummary = "base_summary", localSummary = "local_summary"
        case deviceSummary = "device_summary", resultBadge = "result_badge"
        case isConflict = "is_conflict"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = c.lossy(.path, "")
        label = c.lossy(.label, "")
        baseSummary = c.lossy(.baseSummary, "")
        localSummary = c.lossy(.localSummary, "")
        deviceSummary = c.lossy(.deviceSummary, "")
        resultBadge = c.lossy(.resultBadge, "")
        isConflict = c.lossy(.isConflict, false)
    }
}

extension ReconnectComparisonModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case token, revision, identityMatches = "identity_matches"
        case identityConflict = "identity_conflict"
        case identityConfirmationRequired = "identity_confirmation_required"
        case identityUserConfirmed = "identity_user_confirmed", canMerge = "can_merge", conflicts
        case rows, errorMessage = "error_message"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        token = c.lossy(.token, "")
        revision = c.lossy(.revision, 0)
        identityMatches = c.lossy(.identityMatches, true)
        identityConflict = c.lossy(.identityConflict, false)
        identityConfirmationRequired = c.lossy(.identityConfirmationRequired, false)
        identityUserConfirmed = c.lossy(.identityUserConfirmed, false)
        canMerge = c.lossy(.canMerge, false)
        conflicts = c.lossy(.conflicts, [])
        rows = c.lossyArray(.rows)
        errorMessage = c.lossyOpt(.errorMessage)
    }
}

extension ApplyChangeRowModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case kind, locationLabel = "location_label", before, after
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = c.lossy(.kind, "")
        locationLabel = c.lossy(.locationLabel, "")
        before = c.lossy(.before, "")
        after = c.lossy(.after, "")
        id = "\(decoder.codingPath.last?.intValue ?? 0)-\(locationLabel)"
    }
}

extension ApplyPreparationModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case token, kind, documentId = "document_id", revision, documentSha256 = "document_sha256"
        case plannedKeymapSha256 = "planned_keymap_sha256", beforeSummary = "before_summary"
        case afterSummary = "after_summary", changes, backupPrepared = "backup_prepared"
        case backupPath = "backup_path", manifestSha256 = "manifest_sha256"
        case candidateTaken = "candidate_taken", candidateOperationId = "candidate_operation_id"
        case unavailableReason = "unavailable_reason", errorMessage = "error_message"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        token = c.lossy(.token, "")
        kind = c.lossy(.kind, "")
        documentId = c.lossy(.documentId, "")
        revision = c.lossy(.revision, 0)
        documentSha256 = c.lossy(.documentSha256, "")
        plannedKeymapSha256 = c.lossy(.plannedKeymapSha256, "")
        beforeSummary = c.lossy(.beforeSummary, "")
        afterSummary = c.lossy(.afterSummary, "")
        changes = c.lossyArray(.changes)
        backupPrepared = c.lossy(.backupPrepared, false)
        backupPath = c.lossyOpt(.backupPath)
        manifestSha256 = c.lossyOpt(.manifestSha256)
        candidateTaken = c.lossy(.candidateTaken, false)
        candidateOperationId = c.lossyOpt(.candidateOperationId)
        unavailableReason = c.lossy(.unavailableReason, "")
        errorMessage = c.lossyOpt(.errorMessage)
    }
}

extension CheatSheetCellModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case bindingId = "binding_id", controlName = "control_name", label
        case shortLabel = "short_label", available
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        bindingId = c.lossy(.bindingId, "")
        controlName = c.lossy(.controlName, "")
        label = c.lossy(.label, "")
        shortLabel = c.lossy(.shortLabel, label)
        available = c.lossy(.available, true)
    }
}

extension CheatSheetModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case profileName = "profile_name", routingSummary = "routing_summary"
        case joystickMode = "joystick_mode", keyCells = "key_cells"
        case targetAgentCard = "target_agent_card"
    }
    private enum CardKeys: String, CodingKey {
        case agentName = "agent_name", phaseLabel = "phase_label", voiceSummary = "voice_summary"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        profileName = c.lossy(.profileName, profileName)
        routingSummary = c.lossy(.routingSummary, routingSummary)
        joystickMode = c.lossy(.joystickMode, joystickMode)
        keyCells = c.lossyArray(.keyCells)
        if let card = try? c.nestedContainer(keyedBy: CardKeys.self, forKey: .targetAgentCard) {
            agentName = card.lossyOpt(.agentName)
            agentPhaseLabel = card.lossyOpt(.phaseLabel)
            agentVoiceSummary = card.lossyOpt(.voiceSummary)
        }
    }
}

extension PowerStatusBadgeModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case batteryPercent = "battery_percent", isCharging = "is_charging"
        case linePowered = "line_powered", usbHostHold = "usb_host_hold", usbMode = "usb_mode"
        case pmMode = "pm_mode", hostSleepStatus = "host_sleep_status"
        case summaryLabel = "summary_label"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        batteryPercent = c.lossyOpt(.batteryPercent)
        isCharging = c.lossyOpt(.isCharging)
        linePowered = c.lossy(.linePowered, false)
        usbHostHold = c.lossy(.usbHostHold, false)
        usbMode = c.lossy(.usbMode, "")
        pmMode = c.lossy(.pmMode, "")
        hostSleepStatus = c.lossy(.hostSleepStatus, "awake")
        summaryLabel = c.lossy(.summaryLabel, "")
    }
}

extension HeaderSliceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case engineVersion = "engine_version", showConnectButton = "show_connect_button"
        case showReturnToHostButton = "show_return_to_host_button"
        case hostExecutionEnabled = "host_execution_enabled"
        case accessibilityTrusted = "accessibility_trusted"
        case canRetryHostCleanup = "can_retry_host_cleanup", canEditDraft = "can_edit_draft"
        case canUndo = "can_undo", canRedo = "can_redo", busy, powerStatus = "power_status"
        case candidateDevices = "candidate_devices"
        case preferredDeviceSerial = "preferred_device_serial", uiLanguage = "ui_language"
        case resolvedLocale = "resolved_locale", silentAtLogin = "silent_at_login"
        case readyState = "ready_state", banner
    }
    private enum ReadyKeys: String, CodingKey {
        case Ready, ModeNotice, Caution
    }
    private enum BannerKeys: String, CodingKey {
        case Ready, NativeHeld, Caution
    }
    private enum TextKeys: String, CodingKey {
        case text, summary, reason
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        engineVersion = c.lossy(.engineVersion, engineVersion)
        showConnectButton = c.lossy(.showConnectButton, showConnectButton)
        showReturnToHostButton = c.lossy(.showReturnToHostButton, showReturnToHostButton)
        hostExecutionEnabled = c.lossy(.hostExecutionEnabled, hostExecutionEnabled)
        accessibilityTrusted = c.lossy(.accessibilityTrusted, accessibilityTrusted)
        canRetryHostCleanup = c.lossy(.canRetryHostCleanup, canRetryHostCleanup)
        canEditDraft = c.lossy(.canEditDraft, canEditDraft)
        canUndo = c.lossy(.canUndo, canUndo)
        canRedo = c.lossy(.canRedo, canRedo)
        busy = c.lossy(.busy, busy)
        powerStatus = c.lossyOpt(.powerStatus)
        candidateDevices = c.lossyArray(.candidateDevices)
        preferredDeviceSerial = c.lossyOpt(.preferredDeviceSerial)
        uiLanguage = UiLanguagePreference(rawValue: c.lossy(.uiLanguage, "")) ?? .system
        resolvedLocale = ResolvedLocale(rawValue: c.lossy(.resolvedLocale, "")) ?? .zhHans
        silentAtLogin = c.lossy(.silentAtLogin, silentAtLogin)
        if let state = try? c.nestedContainer(keyedBy: ReadyKeys.self, forKey: .readyState) {
            for kind in [ReadyKeys.Ready, .ModeNotice, .Caution] {
                guard let value = try? state.nestedContainer(keyedBy: TextKeys.self, forKey: kind) else { continue }
                readyKind = kind.rawValue
                readyText = value.lossy(.text, kind == .Ready ? "已就绪" : "")
                break
            }
        }
        if let banner = try? c.nestedContainer(keyedBy: BannerKeys.self, forKey: .banner) {
            for kind in [BannerKeys.Ready, .NativeHeld, .Caution] {
                guard let value = try? banner.nestedContainer(keyedBy: TextKeys.self, forKey: kind) else { continue }
                bannerKind = kind.rawValue
                switch kind {
                case .Ready: bannerText = value.lossy(.summary, "就绪")
                case .NativeHeld: bannerText = value.lossy(.summary, "原生接管")
                case .Caution: bannerText = value.lossy(.reason, "需注意")
                }
                break
            }
        }
    }
}

extension SidebarSliceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case sidebarRows = "rows", boardLayers = "board_layers"
        case selectedProfileId = "selected_profile_id"
        case selectedDisplayName = "selected_display_name"
        case activeHostProfileId = "active_host_profile_id"
        case unifiedProfileMode = "unified_profile_mode"
        case sideButtonBehavior = "side_button_behavior"
        case quickSwitchProfileIds = "quick_switch_profile_ids"
        case activeProfileDisplayName = "active_profile_display_name"
        case scrollChannelAvailable = "scroll_channel_available"
        case isProfileLocked = "is_profile_locked", lockedProfileId = "locked_profile_id"
        case accessibilityTrusted = "accessibility_trusted"
        case showOtherProfiles = "show_other_profiles", editingDevice = "editing_device"
        case canMoveUp = "can_move_up", canMoveDown = "can_move_down", canDelete = "can_delete"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        sidebarRows = c.lossyArray(.sidebarRows)
        boardLayers = c.lossy(.boardLayers, boardLayers)
        selectedProfileId = c.lossyOpt(.selectedProfileId)
        selectedDisplayName = c.lossy(.selectedDisplayName, selectedDisplayName)
        activeHostProfileId = c.lossyOpt(.activeHostProfileId)
        unifiedProfileMode = c.lossy(.unifiedProfileMode, unifiedProfileMode)
        sideButtonBehavior = c.lossy(.sideButtonBehavior, sideButtonBehavior)
        quickSwitchProfileIds = c.lossy(.quickSwitchProfileIds, quickSwitchProfileIds)
        activeProfileDisplayName = c.lossy(.activeProfileDisplayName, activeProfileDisplayName)
        scrollChannelAvailable = c.lossy(.scrollChannelAvailable, scrollChannelAvailable)
        isProfileLocked = c.lossy(.isProfileLocked, isProfileLocked)
        lockedProfileId = c.lossyOpt(.lockedProfileId)
        accessibilityTrusted = c.lossy(.accessibilityTrusted, accessibilityTrusted)
        showOtherProfiles = c.lossy(.showOtherProfiles, showOtherProfiles)
        editingDevice = c.lossy(.editingDevice, editingDevice)
        canMoveUp = c.lossy(.canMoveUp, canMoveUp)
        canMoveDown = c.lossy(.canMoveDown, canMoveDown)
        canDelete = c.lossy(.canDelete, canDelete)
    }
}

extension CanvasSliceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case selectedLayerId = "selected_layer_id", selectedSurface = "selected_surface"
        case selectedLogicalSlot = "selected_logical_slot"
        case selectedJoystickDirection = "selected_joystick_direction"
        case bottomRowLayout = "bottom_row_layout", showKeycapIcons = "show_keycap_icons"
        case showKeycapLabels = "show_keycap_labels", keycapCells = "keycap_cells"
        case statusLedHex = "status_led_hex", underglowHex = "underglow_hex"
        case boardPreviewLayer = "board_preview_layer", touchLedStates = "touch_led_states"
        case boardPreviewLabel = "board_preview_label", protectedLock = "protected_lock"
        case canEditBindings = "can_edit_bindings", canAddLighting = "can_add_lighting"
        case canExportOrCopyLayer = "can_export_or_copy_layer", encoder, joystick
    }
    private enum EncoderKeys: String, CodingKey {
        case ccwLabel = "ccw_label", cwLabel = "cw_label", pressLabel = "press_label"
        case holdLabel = "hold_label", selectedSlot = "selected_slot", ringGlowHex = "ring_glow_hex"
    }
    private enum JoystickKeys: String, CodingKey {
        case mode, modeLabel = "mode_label", activeDirection = "active_direction"
        case isSelected = "is_selected", sectors
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let leds = c.lossy(.touchLedStates, touchLedStates)
        selectedLayerId = c.lossyOpt(.selectedLayerId)
        selectedSurface = c.lossy(.selectedSurface, selectedSurface)
        selectedLogicalSlot = c.lossy(.selectedLogicalSlot, selectedLogicalSlot)
        selectedJoystickDirection = c.lossy(.selectedJoystickDirection, selectedJoystickDirection)
        bottomRowLayout = c.lossy(.bottomRowLayout, bottomRowLayout)
        showKeycapIcons = c.lossy(.showKeycapIcons, showKeycapIcons)
        showKeycapLabels = c.lossy(.showKeycapLabels, showKeycapLabels)
        keycapCells = c.lossyArray(.keycapCells)
        statusLedHex = c.lossy(.statusLedHex, statusLedHex)
        underglowHex = c.lossy(.underglowHex, underglowHex)
        boardPreviewLayer = c.lossyOpt(.boardPreviewLayer)
        touchLedStates = leds.count == 3 ? leds : touchLedStates
        boardPreviewLabel = c.lossy(.boardPreviewLabel, boardPreviewLabel)
        protectedLock = c.lossyOpt(.protectedLock)
        canEditBindings = c.lossy(.canEditBindings, canEditBindings)
        canAddLighting = c.lossy(.canAddLighting, canAddLighting)
        canExportOrCopyLayer = c.lossy(.canExportOrCopyLayer, canExportOrCopyLayer)
        if let encoder = try? c.nestedContainer(keyedBy: EncoderKeys.self, forKey: .encoder) {
            encoderCcwLabel = encoder.lossy(.ccwLabel, encoderCcwLabel)
            encoderCwLabel = encoder.lossy(.cwLabel, encoderCwLabel)
            encoderPressLabel = encoder.lossy(.pressLabel, encoderPressLabel)
            encoderHoldLabel = encoder.lossy(.holdLabel, encoderHoldLabel)
            encoderSelectedSlot = encoder.lossyOpt(.selectedSlot)
            encoderRingGlowHex = encoder.lossy(.ringGlowHex, encoderRingGlowHex)
        }
        if let joystick = try? c.nestedContainer(keyedBy: JoystickKeys.self, forKey: .joystick) {
            joystickMode = joystick.lossy(.mode, joystickMode)
            joystickModeLabel = joystick.lossy(.modeLabel, joystickModeLabel)
            joystickActiveDirection = joystick.lossy(.activeDirection, joystickActiveDirection)
            joystickIsSelected = joystick.lossy(.isSelected, joystickIsSelected)
            joystickSectors = joystick.lossyArray(.sectors)
        }
    }
}

extension SessionStripSliceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case sessionSlots = "slots", attentionCount = "attention_count"
        case unreadCompletedCount = "unread_completed_count", workingCount = "working_count"
        case topSixBoundAsSessionKeys = "top_six_bound_as_session_keys"
        case canMutateSessionLayout = "can_mutate_layout", simpleLighting = "lighting_popover"
        case unifiedInboxMode = "unified_inbox_mode", intentBoundAgent = "intent_bound_agent"
        case inboxUrgentCount = "inbox_urgent_count"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        sessionSlots = c.lossyArray(.sessionSlots)
        attentionCount = c.lossy(.attentionCount, attentionCount)
        unreadCompletedCount = c.lossy(.unreadCompletedCount, unreadCompletedCount)
        workingCount = c.lossy(.workingCount, workingCount)
        topSixBoundAsSessionKeys = c.lossy(.topSixBoundAsSessionKeys, topSixBoundAsSessionKeys)
        canMutateSessionLayout = c.lossy(.canMutateSessionLayout, canMutateSessionLayout)
        simpleLighting = c.lossy(.simpleLighting, simpleLighting)
        unifiedInboxMode = c.lossy(.unifiedInboxMode, unifiedInboxMode)
        intentBoundAgent = c.lossyOpt(.intentBoundAgent)
        inboxUrgentCount = c.lossy(.inboxUrgentCount, inboxUrgentCount)
    }
}

extension InspectorSliceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case inspectorLayerName = "layer_name", isProtectedLayer = "is_protected_layer", body
    }
    private enum BodyKeys: String, CodingKey {
        case ProtectedLocked, Editable
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        inspectorLayerName = c.lossy(.inspectorLayerName, inspectorLayerName)
        isProtectedLayer = c.lossy(.isProtectedLayer, isProtectedLayer)
        if let body = try? c.nestedContainer(keyedBy: BodyKeys.self, forKey: .body) {
            protectedLock = body.lossyOpt(.ProtectedLocked)
            if protectedLock != nil {
                editableInspector = nil
            } else if let editable: EditableInspectorModel = body.lossyOpt(.Editable) {
                editableInspector = editable
            }
        }
    }
}

extension StatusMenuSliceModel: Decodable {
    fileprivate enum CodingKeys: String, CodingKey {
        case cheatSheetVisible = "cheat_sheet_visible"
        case activeProfileName = "active_profile_name", routingModeSummary = "routing_mode_summary"
        case unifiedProfileMode = "unified_profile_mode", favorites2x2 = "favorites_2x2"
        case isProfileLocked = "is_profile_locked", lockedProfileId = "locked_profile_id"
        case accessibilityTrusted = "accessibility_trusted"
        case competingHostNotice = "competing_host_notice"
        case hostCautionNotice = "host_caution_notice"
        case canRetryHostCleanup = "can_retry_host_cleanup"
        case radialMenuEnabled = "radial_menu_enabled", radialConfirmMode = "radial_confirm_mode"
        case lightingEnabled = "lighting_enabled", cheatSheetPreview = "cheat_sheet_preview"
        case powerStatus = "power_status", candidateDevices = "candidate_devices"
        case preferredDeviceSerial = "preferred_device_serial", pendingImport = "pending_import"
        case presetError = "preset_error"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        activeProfileName = c.lossy(.activeProfileName, "未选择方案")
        routingModeSummary = c.lossy(.routingModeSummary, routingModeSummary)
        unifiedProfileMode = c.lossy(.unifiedProfileMode, unifiedProfileMode)
        favorites2x2 = c.lossyArray(.favorites2x2)
        isProfileLocked = c.lossy(.isProfileLocked, isProfileLocked)
        lockedProfileId = c.lossyOpt(.lockedProfileId)
        accessibilityTrusted = c.lossy(.accessibilityTrusted, accessibilityTrusted)
        competingHostNotice = c.lossyOpt(.competingHostNotice)
        hostCautionNotice = c.lossyOpt(.hostCautionNotice)
        canRetryHostCleanup = c.lossy(.canRetryHostCleanup, canRetryHostCleanup)
        radialMenuEnabled = c.lossy(.radialMenuEnabled, radialMenuEnabled)
        radialConfirmMode = c.lossy(.radialConfirmMode, radialConfirmMode)
        lightingEnabled = c.lossy(.lightingEnabled, lightingEnabled)
        cheatSheetPreview = c.lossyOpt(.cheatSheetPreview)
        powerStatus = c.lossyOpt(.powerStatus)
        candidateDevices = c.lossyArray(.candidateDevices)
        preferredDeviceSerial = c.lossyOpt(.preferredDeviceSerial)
        pendingImport = c.lossyOpt(.pendingImport)
        presetError = c.lossyOpt(.presetError)
    }
}

extension ModelHudRow: Decodable {
    private enum CodingKeys: String, CodingKey {
        case id, label, isCurrent = "is_current"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.lossy(.id, "")
        label = c.lossy(.label, "")
        isCurrent = c.lossy(.isCurrent, false)
    }
}

extension ModelEffortHudProjection: Decodable {
    private enum CodingKeys: String, CodingKey {
        case agentId = "agent_id", agentLabel = "agent_label", models
        case selectedModelIndex = "selected_model_index", efforts
        case selectedEffortIndex = "selected_effort_index", isAxFallback = "is_ax_fallback"
        case hintText = "hint_text"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        agentId = c.lossy(.agentId, "")
        agentLabel = c.lossy(.agentLabel, "")
        models = c.lossyArray(.models)
        selectedModelIndex = c.lossy(.selectedModelIndex, 0)
        efforts = c.lossy(.efforts, [])
        selectedEffortIndex = c.lossy(.selectedEffortIndex, 0)
        isAxFallback = c.lossy(.isAxFallback, false)
        hintText = c.lossy(.hintText, "")
    }
}

extension ActiveHudContent: Decodable {
    private enum VariantKeys: String, CodingKey {
        case PassiveToast, InteractiveCheatSheet, ModelEffortPicker
    }
    private enum PassiveToastKeys: String, CodingKey {
        case profileName = "profile_name", modeSummary = "mode_summary"
    }

    public init(from decoder: Decoder) throws {
        if let single = try? decoder.singleValueContainer(),
           let raw = try? single.decode(String.self)
        {
            switch raw {
            case "SuppressedByActiveWorkbench":
                self = .suppressedByActiveWorkbench
            default:
                self = .hidden
            }
            return
        }
        if let keyed = try? decoder.container(keyedBy: VariantKeys.self) {
            if let picker: ModelEffortHudProjection = keyed.lossyOpt(.ModelEffortPicker) {
                self = .modelEffortPicker(picker)
                return
            }
            if let sheet: CheatSheetModel = keyed.lossyOpt(.InteractiveCheatSheet) {
                self = .interactiveCheatSheet(sheet)
                return
            }
            if let toast = try? keyed.nestedContainer(keyedBy: PassiveToastKeys.self, forKey: .PassiveToast) {
                self = .passiveToast(
                    profileName: toast.lossy(.profileName, ""),
                    modeSummary: toast.lossy(.modeSummary, "")
                )
                return
            }
        }
        self = .hidden
    }
}

extension OverlaySliceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case content
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let decodedContent: ActiveHudContent = c.lossy(.content, .hidden)
        content = decodedContent
        if case .interactiveCheatSheet(let sheet) = decodedContent {
            cheatSheet = sheet
        } else {
            cheatSheet = nil
        }
    }
}

extension FooterSliceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case statusMessage = "status_message"
        case lastExportedDiagnosticsPath = "last_exported_diagnostics_path"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        statusMessage = c.lossy(.statusMessage, statusMessage)
        lastExportedDiagnosticsPath = c.lossyOpt(.lastExportedDiagnosticsPath)
    }
}

extension CandidateDeviceModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case path, product, serialNumber = "serial_number", selectorKey = "selector_key"
        case displayLabel = "display_label", isConnected = "is_connected", isPreferred = "is_preferred"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.init(
            path: try c.decode(String.self, forKey: .path),
            product: c.lossy(.product, "Creator Micro 2"),
            serialNumber: c.lossyOpt(.serialNumber),
            selectorKey: c.lossyOpt(.selectorKey),
            displayLabel: c.lossy(.displayLabel, ""),
            isConnected: c.lossy(.isConnected, false),
            isPreferred: c.lossy(.isPreferred, false)
        )
    }
}

extension ActiveModalModel: Decodable {
    private enum CodingKeys: String, CodingKey {
        case MacroEditor, MultiEditor, LightingEditor, ReconnectComparison, ApplyPreparation
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let value: MacroEditorModel = c.lossyOpt(.MacroEditor) { self = .macroEditor(value) }
        else if let value: MultiEditorModel = c.lossyOpt(.MultiEditor) { self = .multiEditor(value) }
        else if let value: LightingEditorModel = c.lossyOpt(.LightingEditor) { self = .lightingEditor(value) }
        else if let value: ReconnectComparisonModel = c.lossyOpt(.ReconnectComparison) { self = .reconnectComparison(value) }
        else if let value: ApplyPreparationModel = c.lossyOpt(.ApplyPreparation) { self = .applyPreparation(value) }
        else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "Unknown modal"))
        }
    }
}

// Rust nests the domain projections but keeps footer and device metadata at the root.
// Resolve shared values once before the store compares its observable slices.
struct WorkbenchSlicesPayload: Decodable {
    var header = HeaderSliceModel()
    var sidebar = SidebarSliceModel()
    var canvas = CanvasSliceModel()
    var sessionStrip = SessionStripSliceModel()
    var inspector = InspectorSliceModel()
    var statusMenu = StatusMenuSliceModel()
    var overlay = OverlaySliceModel()
    var footer = FooterSliceModel()
    var firmware = FirmwareSliceModel()
    var v070Hardware = V070HardwareSliceModel()
    var activeModal: ActiveModalModel?

    private enum CodingKeys: String, CodingKey {
        case header, sidebar, canvas, sessionStrip = "session_strip", inspector, statusMenu = "status_menu"
        case overlay, firmware, v070Hardware = "v070_hardware", activeModal = "active_modal"
        case radial, radialSlotConfigs = "radial_slot_configs", lastExportedPreset = "last_exported_preset"
        case deviceConnected = "device_connected", deviceSummary = "device_summary"
        case documentRevision = "document_revision", hostRevision = "host_revision"
    }
    private enum CanvasKeys: String, CodingKey { case layerTabs = "layer_tabs" }
    private enum RadialKeys: String, CodingKey { case readiness }

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let decodedHeader: HeaderSliceModel? = c.lossyOpt(.header)
        header = decodedHeader ?? header
        sidebar = c.lossy(.sidebar, sidebar)
        canvas = c.lossy(.canvas, canvas)
        sessionStrip = c.lossy(.sessionStrip, sessionStrip)
        inspector = c.lossy(.inspector, inspector)
        statusMenu = c.lossy(.statusMenu, statusMenu)
        overlay = c.lossy(.overlay, overlay)
        footer = try FooterSliceModel(from: decoder)
        firmware = c.lossy(.firmware, firmware)
        v070Hardware = c.lossy(.v070Hardware, v070Hardware)
        activeModal = c.lossyOpt(.activeModal)

        header.deviceConnected = c.lossy(.deviceConnected, false)
        header.deviceSummary = c.lossy(.deviceSummary, header.deviceSummary)
        header.documentRevision = c.lossy(.documentRevision, 0)
        header.hostRevision = c.lossy(.hostRevision, 0)
        sidebar.lastExportedPreset = c.lossyOpt(.lastExportedPreset)
        let radial = try? c.nestedContainer(keyedBy: RadialKeys.self, forKey: .radial)
        statusMenu.radialReadiness = radial?.lossyOpt(.readiness) ?? "Ready"
        statusMenu.radialSlots = c.lossyArray(.radialSlotConfigs)

        // Older payloads omit header or individual menu flags. Explicit false must win.
        let menu = try? c.nestedContainer(keyedBy: StatusMenuSliceModel.CodingKeys.self, forKey: .statusMenu)
        if decodedHeader == nil {
            header.accessibilityTrusted = menu?.lossyOpt(.accessibilityTrusted) ?? sidebar.accessibilityTrusted
            header.canRetryHostCleanup = statusMenu.canRetryHostCleanup
            header.powerStatus = statusMenu.powerStatus
            header.candidateDevices = statusMenu.candidateDevices
            header.preferredDeviceSerial = statusMenu.preferredDeviceSerial
        } else {
            statusMenu.powerStatus = header.powerStatus
            statusMenu.candidateDevices = header.candidateDevices
            statusMenu.preferredDeviceSerial = header.preferredDeviceSerial
        }
        statusMenu.accessibilityTrusted = header.accessibilityTrusted
        statusMenu.canRetryHostCleanup = header.canRetryHostCleanup
        statusMenu.hostExecutionEnabled = header.hostExecutionEnabled
        statusMenu.unifiedProfileMode = menu?.lossyOpt(.unifiedProfileMode) ?? sidebar.unifiedProfileMode
        statusMenu.isProfileLocked = menu?.lossyOpt(.isProfileLocked) ?? sidebar.isProfileLocked
        statusMenu.lockedProfileId = statusMenu.lockedProfileId ?? sidebar.lockedProfileId
        header.cheatSheetVisible = menu?.lossyOpt(.cheatSheetVisible) ?? false
        overlay.cheatSheetVisible = header.cheatSheetVisible

        sidebar.accessibilityTrusted = header.accessibilityTrusted
        sidebar.isProfileLocked = statusMenu.isProfileLocked
        sidebar.lockedProfileId = statusMenu.lockedProfileId
        sidebar.activeHostProfileName = statusMenu.activeProfileName
        sidebar.selectedLayerId = canvas.selectedLayerId
        let canvasFields = try? c.nestedContainer(keyedBy: CanvasKeys.self, forKey: .canvas)
        sidebar.layerTabs = canvasFields?.lossyArray(.layerTabs) ?? []
        sidebar.inspectorLayerName = inspector.inspectorLayerName
        sidebar.isProtectedLayer = inspector.isProtectedLayer

        canvas.selectedProfileId = sidebar.selectedProfileId
        canvas.selectedDisplayName = sidebar.selectedDisplayName
        canvas.deviceConnected = header.deviceConnected
        canvas.hostExecutionEnabled = header.hostExecutionEnabled
        canvas.protectedLock = inspector.protectedLock ?? canvas.protectedLock
        inspector.protectedLock = canvas.protectedLock
        inspector.selectedProfileId = sidebar.selectedProfileId
        inspector.selectedDisplayName = sidebar.selectedDisplayName
        inspector.selectedLogicalSlot = canvas.selectedLogicalSlot
        inspector.selectedSurface = canvas.selectedSurface
        inspector.selectedJoystickDirection = canvas.selectedJoystickDirection
        inspector.bottomRowLayout = canvas.bottomRowLayout
        let slot = canvas.selectedLogicalSlot
        let cell = canvas.keycapCells.first { $0.primarySlot == slot || $0.effectiveSlot == slot }
        inspector.selectedSlotRole = cell?.slotRole ?? inspector.editableInspector?.slotRole ?? "ActionKey"
    }
}
