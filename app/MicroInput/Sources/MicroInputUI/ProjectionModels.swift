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
        self.title = title
        self.subtitle = subtitle
        self.isUnreadBlueDot = isUnreadBlueDot
        self.isWorkingAnimated = isWorkingAnimated
        self.isBoundToTopKey = isBoundToTopKey
        self.ledColorHex = ledColorHex
        self.hasAssignedPlace = hasAssignedPlace
        self.statusDetail = statusDetail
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

public struct CheatSheetCellModel: Identifiable, Equatable {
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

public struct CheatSheetModel: Equatable {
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
    public var engineVersion: String = "0.2.0"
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

    public init(from m: ProjectionModel) {
        self.engineVersion = m.engineVersion
        self.readyKind = m.readyKind
        self.readyText = m.readyText
        self.bannerKind = m.bannerKind
        self.bannerText = m.bannerText
        self.showConnectButton = m.showConnectButton
        self.showReturnToHostButton = m.showReturnToHostButton
        self.hostExecutionEnabled = m.hostExecutionEnabled
        self.accessibilityTrusted = m.accessibilityTrusted
        self.canRetryHostCleanup = m.canRetryHostCleanup
        self.canEditDraft = m.canEditDraft
        self.canUndo = m.canUndo
        self.canRedo = m.canRedo
        self.busy = m.busy
        self.cheatSheetVisible = m.cheatSheetVisible
        self.deviceConnected = m.deviceConnected
        self.deviceSummary = m.deviceSummary
        self.powerStatus = m.powerStatus
        self.candidateDevices = m.candidateDevices
        self.preferredDeviceSerial = m.preferredDeviceSerial
        self.uiLanguage = m.uiLanguage
        self.resolvedLocale = m.resolvedLocale
        self.silentAtLogin = m.silentAtLogin
        self.documentRevision = m.documentRevision
        self.hostRevision = m.hostRevision
    }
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

    public init(from m: ProjectionModel) {
        self.sidebarRows = m.sidebarRows
        self.boardLayers = m.boardLayers
        self.selectedProfileId = m.selectedProfileId
        self.selectedDisplayName = m.selectedDisplayName
        self.activeHostProfileId = m.activeHostProfileId
        self.activeHostProfileName = m.activeProfileName
        self.unifiedProfileMode = m.unifiedProfileMode
        self.sideButtonBehavior = m.sideButtonBehavior
        self.quickSwitchProfileIds = m.quickSwitchProfileIds
        self.activeProfileDisplayName = m.activeProfileDisplayName
        self.scrollChannelAvailable = m.scrollChannelAvailable
        self.isProfileLocked = m.isProfileLocked
        self.lockedProfileId = m.lockedProfileId
        self.accessibilityTrusted = m.accessibilityTrusted
        self.showOtherProfiles = m.showOtherProfiles
        self.editingDevice = m.editingDevice
        self.canMoveUp = m.canMoveUp
        self.canMoveDown = m.canMoveDown
        self.canDelete = m.canDelete
        self.selectedLayerId = m.selectedLayerId
        self.layerTabs = m.layerTabs
        self.inspectorLayerName = m.inspectorLayerName
        self.isProtectedLayer = m.isProtectedLayer
        self.lastExportedPreset = m.lastExportedPreset
    }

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

    public init(from m: ProjectionModel) {
        self.selectedProfileId = m.selectedProfileId
        self.selectedDisplayName = m.selectedDisplayName
        self.selectedLayerId = m.selectedLayerId
        self.selectedSurface = m.selectedSurface
        self.selectedLogicalSlot = m.selectedLogicalSlot
        self.selectedJoystickDirection = m.selectedJoystickDirection
        self.bottomRowLayout = m.bottomRowLayout
        self.showKeycapIcons = m.showKeycapIcons
        self.showKeycapLabels = m.showKeycapLabels
        self.encoderCcwLabel = m.encoderCcwLabel
        self.encoderCwLabel = m.encoderCwLabel
        self.encoderPressLabel = m.encoderPressLabel
        self.encoderHoldLabel = m.encoderHoldLabel
        self.encoderSelectedSlot = m.encoderSelectedSlot
        self.encoderRingGlowHex = m.encoderRingGlowHex
        self.joystickMode = m.joystickMode
        self.joystickModeLabel = m.joystickModeLabel
        self.joystickActiveDirection = m.joystickActiveDirection
        self.joystickIsSelected = m.joystickIsSelected
        self.joystickSectors = m.joystickSectors
        self.keycapCells = m.keycapCells
        self.statusLedHex = m.statusLedHex
        self.underglowHex = m.underglowHex
        self.boardPreviewLayer = m.boardPreviewLayer
        self.touchLedStates = m.touchLedStates
        self.boardPreviewLabel = m.boardPreviewLabel
        self.protectedLock = m.protectedLock
        self.canEditBindings = m.canEditBindings
        self.canAddLighting = m.canAddLighting
        self.canExportOrCopyLayer = m.canExportOrCopyLayer
        self.deviceConnected = m.deviceConnected
        self.hostExecutionEnabled = m.hostExecutionEnabled
    }
}

public struct SessionStripSliceModel: Equatable {
    public var sessionSlots: [SessionSlotModel] = []
    public var attentionCount: Int = 0
    public var unreadCompletedCount: Int = 0
    public var workingCount: Int = 0
    public var topSixBoundAsSessionKeys: Bool = false
    public var canMutateSessionLayout: Bool = true
    public var simpleLighting: SimpleLightingModel = SimpleLightingModel()
    public init() {}

    public init(from m: ProjectionModel) {
        self.sessionSlots = m.sessionSlots
        self.attentionCount = m.attentionCount
        self.unreadCompletedCount = m.unreadCompletedCount
        self.workingCount = m.workingCount
        self.topSixBoundAsSessionKeys = m.topSixBoundAsSessionKeys
        self.canMutateSessionLayout = m.canMutateSessionLayout
        self.simpleLighting = m.simpleLighting
    }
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

    public init(from m: ProjectionModel) {
        self.selectedProfileId = m.selectedProfileId
        self.selectedDisplayName = m.selectedDisplayName
        self.selectedLogicalSlot = m.selectedLogicalSlot
        self.selectedSurface = m.selectedSurface
        self.selectedJoystickDirection = m.selectedJoystickDirection
        self.bottomRowLayout = m.bottomRowLayout
        let slotCell = m.keycapCells.first(where: {
            $0.primarySlot == m.selectedLogicalSlot || $0.effectiveSlot == m.selectedLogicalSlot
        })
        self.selectedSlotRole = slotCell?.slotRole ?? m.editableInspector?.slotRole ?? "ActionKey"
        self.inspectorLayerName = m.inspectorLayerName
        self.isProtectedLayer = m.isProtectedLayer
        self.protectedLock = m.protectedLock
        self.editableInspector = m.editableInspector
    }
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

    public init(from m: ProjectionModel) {
        self.activeProfileName = m.activeProfileName
        self.routingModeSummary = m.routingModeSummary
        self.unifiedProfileMode = m.statusMenuUnifiedProfileMode ?? m.unifiedProfileMode
        self.favorites2x2 = m.favorites2x2
        self.hostExecutionEnabled = m.hostExecutionEnabled
        self.isProfileLocked = m.isProfileLocked
        self.lockedProfileId = m.lockedProfileId
        self.accessibilityTrusted = m.accessibilityTrusted
        self.competingHostNotice = m.competingHostNotice
        self.hostCautionNotice = m.hostCautionNotice
        self.canRetryHostCleanup = m.canRetryHostCleanup
        self.radialMenuEnabled = m.radialMenuEnabled
        self.radialConfirmMode = m.radialConfirmMode
        self.radialReadiness = m.radialReadiness
        self.radialSlots = m.radialSlots
        self.lightingEnabled = m.lightingEnabled
        self.cheatSheetPreview = m.cheatSheetPreview
        self.powerStatus = m.powerStatus
        self.candidateDevices = m.candidateDevices
        self.preferredDeviceSerial = m.preferredDeviceSerial
        self.pendingImport = m.pendingImport
        self.presetError = m.presetError
    }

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

public struct OverlaySliceModel: Equatable {
    public var cheatSheetVisible: Bool = false
    public var cheatSheet: CheatSheetModel? = nil
    public init() {}

    public init(from m: ProjectionModel) {
        self.cheatSheetVisible = m.cheatSheetVisible
        self.cheatSheet = m.cheatSheet
    }
}

public struct FooterSliceModel: Equatable {
    public var statusMessage: String = "已就绪"
    public var lastExportedDiagnosticsPath: String? = nil
    public init() {}

    public init(from m: ProjectionModel) {
        self.statusMessage = m.statusMessage
        self.lastExportedDiagnosticsPath = m.lastExportedDiagnosticsPath
    }
}

public struct ProjectionModel: Equatable {
    public var firmware = FirmwareSliceModel()
    public var v070Hardware = V070HardwareSliceModel()
    public var engineVersion: String = "0.2.0"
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

    public var sidebarRows: [SidebarRowModel] = []
    public var boardLayers: BoardLayersModel = BoardLayersModel()
    public var selectedProfileId: String? = nil
    public var selectedDisplayName: String = "未选择方案"
    public var activeHostProfileId: String? = nil
    public var unifiedProfileMode: Bool = true
    public var sideButtonBehavior: String = "cycle_quick_profiles"
    public var quickSwitchProfileIds: [String] = []
    public var activeProfileDisplayName: String = ""
    public var scrollChannelAvailable: Bool = false
    public var statusMenuUnifiedProfileMode: Bool? = nil
    public var isProfileLocked: Bool = false
    public var lockedProfileId: String? = nil
    public var competingHostNotice: String? = nil
    public var hostCautionNotice: String? = nil
    public var showOtherProfiles: Bool = false
    public var editingDevice: Bool = false
    public var canMoveUp: Bool = false
    public var canMoveDown: Bool = false
    public var canDelete: Bool = false

    public var selectedLayerId: String? = nil
    public var layerTabs: [LayerTabModel] = []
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

    public var sessionSlots: [SessionSlotModel] = []
    public var attentionCount: Int = 0
    public var unreadCompletedCount: Int = 0
    public var workingCount: Int = 0
    public var topSixBoundAsSessionKeys: Bool = false
    public var canMutateSessionLayout: Bool = true
    public var simpleLighting: SimpleLightingModel = SimpleLightingModel()

    public var inspectorLayerName: String = "默认层"
    public var isProtectedLayer: Bool = false
    public var editableInspector: EditableInspectorModel? = EditableInspectorModel()

    public var activeProfileName: String = "Antigravity"
    public var routingModeSummary: String = "手动选择方案 · 按键映射已启用"
    public var favorites2x2: [FavoriteSlotModel] = []
    public var radialMenuEnabled: Bool = false
    public var radialConfirmMode: String = "encoder_press"
    public var radialReadiness: String = "Ready"
    public var radialSlots: [RadialSlotConfigModel] = []
    public var lightingEnabled: Bool = true
    public var cheatSheetPreview: CheatSheetModel? = nil
    public var cheatSheetVisible: Bool = false
    public var cheatSheet: CheatSheetModel? = nil
    public var pendingImport: PendingPresetImportModel? = nil
    public var presetError: String? = nil

    public var activeModal: ActiveModalModel? = nil
    public var statusMessage: String = "已就绪"
    public var lastExportedDiagnosticsPath: String? = nil
    public var lastExportedPreset: String? = nil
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
