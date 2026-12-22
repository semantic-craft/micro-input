import Foundation

public enum AccessibilityID {
    public static let navVersionBadge = "mi.nav.version-badge"
    public static func navItem(symbol: String) -> String {
        "mi.nav.\(symbol)"
    }

    public static let headerConnect = "mi.header.connect"
    public static let headerExecutionToggle = "mi.header.execution-toggle"
    public static let headerUndo = "mi.header.undo"
    public static let headerRedo = "mi.header.redo"
    public static let headerCheatsheet = "mi.header.cheatsheet"
    public static let headerHardwarePowerCapsule = "mi.header.hardware-power-capsule"
    public static let headerCandidateDevicePicker = "mi.header.candidate-device-picker"

    public static let boardChassis = "mi.board.chassis"
    public static func boardKey(_ slot: Int) -> String {
        "mi.board.key.\(slot)"
    }
    public static let boardEncoder = "mi.board.encoder"
    public static let boardJoystick = "mi.board.joystick"
    public static let boardStatusIndicatorCluster = "mi.board.status-indicator-cluster"
    public static let boardQuickSwitchStrip = "mi.board.quick-switch-strip"
    public static func boardQuickSwitch(_ profileId: String) -> String {
        "mi.board.quick-switch.\(profileId)"
    }
    public static let boardLayerMenu = "mi.board.layer-menu"
    public static let boardActivateProfile = "mi.board.activate-profile"
    public static let boardLockProfile = "mi.board.lock-profile"
    public static let boardOpenApp = "mi.board.open-app"
    public static let boardShowLabels = "mi.board.show-labels"
    public static let boardLayoutOptions = "mi.board.layout-options"
    public static func boardLayerOverview(_ layer: Int) -> String {
        "mi.board.layer-overview.\(layer)"
    }
    public static let boardBannerAccessibility = "mi.board.banner-accessibility"
    public static let boardBannerRetryCleanup = "mi.board.banner-retry-cleanup"
    public static let boardBannerConnect = "mi.board.banner-connect"
    public static let boardBannerEnableExecution = "mi.board.banner-enable-execution"

    public static func sessionsRow(_ slotIndex: Int) -> String {
        "mi.sessions.row.\(slotIndex)"
    }
    public static let sessionsAcknowledgeAll = "mi.sessions.acknowledge-all"
    public static let sessionsLightingFilter = "mi.sessions.lighting-filter"
    public static let sessionsUnifiedInboxToggle = "mi.sessions.unified-inbox-toggle"
    public static let sessionsIntentBoundBadge = "mi.sessions.intent-bound-badge"

    public static let hudModelPickerPanel = "mi.hud.model-picker.panel"
    public static let hudModelPickerAgentBadge = "mi.hud.model-picker.agent-badge"
    public static func hudModelPickerRow(_ id: String) -> String {
        let slug = sanitizeSegment(id)
        return "mi.hud.model-picker.row.\(slug.isEmpty ? "item" : slug)"
    }
    public static func hudModelPickerEffortChip(_ id: String) -> String {
        let slug = sanitizeSegment(id)
        return "mi.hud.model-picker.effort.\(slug.isEmpty ? "item" : slug)"
    }
    public static let hudModelPickerFallbackHint = "mi.hud.model-picker.fallback-hint"

    public static let inspectorRoot = "mi.inspector.root"
    public static let inspectorUnlockProtected = "mi.inspector.unlock-protected"
    public static let inspectorSlotRolePicker = "mi.inspector.slot-role-picker"
    public static let inspectorBottomRowSplitToggle = "mi.inspector.bottom-row-split-toggle"
    public static let inspectorBottomRowKeyPicker = "mi.inspector.bottom-row-key-picker"
    public static let inspectorEncoderSurfacePicker = "mi.inspector.encoder-surface-picker"
    public static let inspectorPresetModelSelection = "mi.inspector.preset-model-selection"
    public static let inspectorPresetCodexScrollChat = "mi.inspector.preset-codex-scroll-chat"
    public static let inspectorPresetCodexReasoningEffort = "mi.inspector.preset-codex-reasoning-effort"
    public static let inspectorPresetCycleWorkingBlueDot = "mi.inspector.preset-cycle-working-blue-dot"
    public static let inspectorPresetDualScroll = "mi.inspector.preset-dual-scroll"
    public static let inspectorPresetMousePointerAndScroll = "mi.inspector.preset-mouse-pointer-and-scroll"
    public static let inspectorJoystickModePicker = "mi.inspector.joystick-mode-picker"
    public static let inspectorJoystickModeSummary = "mi.inspector.joystick-mode-summary"
    public static let inspectorJoystickOpenAdvanced = "mi.inspector.joystick-open-advanced"
    public static let inspectorJoystickScrollNotice = "mi.inspector.joystick-scroll-notice"
    public static let inspectorJoystickUnifiedCaption = "mi.inspector.joystick-unified-caption"
    public static let inspectorJoystickDirectionPicker = "mi.inspector.joystick-direction-picker"
    public static let inspectorJoystickPresetDualScroll = "mi.inspector.joystick-preset-dual-scroll"
    public static let inspectorJoystickPresetMousePointer = "mi.inspector.joystick-preset-mouse-pointer"
    public static func inspectorMousePreset(_ id: String) -> String {
        "mi.inspector.mouse-preset.\(id)"
    }
    public static let inspectorV070Card = "mi.inspector.v070-card"
    public static let inspectorSyncHardware = "mi.inspector.sync-hardware"
    public static let inspectorRestoreSectors = "mi.inspector.restore-sectors"
    public static let inspectorDeadzoneSlider = "mi.inspector.deadzone-slider"
    public static let inspectorDeadzoneSave = "mi.inspector.deadzone-save"
    public static let inspectorStickSpeedSlider = "mi.inspector.stick-speed-slider"
    public static let inspectorStickSpeedSave = "mi.inspector.stick-speed-save"
    public static let inspectorShortcutRecorder = "mi.inspector.shortcut-recorder"
    public static func inspectorShortcutQuickChord(_ key: String) -> String {
        "mi.inspector.shortcut-quick-chord.\(sanitizeSegment(key))"
    }
    public static let inspectorShortcutRecorderCancel = "mi.inspector.shortcut-recorder-cancel"
    public static let inspectorBindFnKey = "mi.inspector.bind-fn-key"
    public static let inspectorKeycapSearch = "mi.inspector.keycap-search"
    public static func inspectorKeycapGlyph(_ id: String) -> String {
        "mi.inspector.keycap-glyph.\(id)"
    }
    public static let inspectorActionSearch = "mi.inspector.action-search"
    public static func inspectorCatalogAction(_ id: String) -> String {
        "mi.inspector.catalog-action.\(id)"
    }
    public static let inspectorMoreActions = "mi.inspector.more-actions"
    public static let inspectorBindMacro = "mi.inspector.bind-macro"
    public static let inspectorClearSlot = "mi.inspector.clear-slot"
    public static let inspectorSessionJump = "mi.inspector.session-jump"
    public static let inspectorSessionAcknowledge = "mi.inspector.session-acknowledge"

    public static let lightingCard = "mi.lighting.card"
    public static let lightingEnabledToggle = "mi.lighting.enabled-toggle"
    public static let lightingAutoSessionColorToggle = "mi.lighting.auto-session-color-toggle"
    public static let lightingOnlyAttentionToggle = "mi.lighting.only-attention-toggle"
    public static let lightingGlowOnWorkingToggle = "mi.lighting.glow-on-working-toggle"
    public static let lightingV070SaRgbSync = "mi.lighting.v070-sa-rgb-sync"
    public static let lightingAmbientColor = "mi.lighting.ambient-color"
    public static let lightingWorkingColor = "mi.lighting.working-color"
    public static let lightingBrightness = "mi.lighting.brightness"
    public static let lightingTimeout = "mi.lighting.timeout"
    public enum LightingToggle: Sendable {
        case enabled
        case autoSessionColor
        case onlyAttention
        case glowOnWorking
    }

    public static func lightingToggle(_ toggle: LightingToggle) -> String {
        switch toggle {
        case .enabled:
            return lightingEnabledToggle
        case .autoSessionColor:
            return lightingAutoSessionColorToggle
        case .onlyAttention:
            return lightingOnlyAttentionToggle
        case .glowOnWorking:
            return lightingGlowOnWorkingToggle
        }
    }

    public static let lightingTestPreviewAuto = "mi.lighting.test-preview.auto"
    public static let lightingTestPreviewCompleted = "mi.lighting.test-preview.completed"
    public static let lightingTestPreviewThinking = "mi.lighting.test-preview.thinking"
    public static let lightingTestPreviewAwaitingInput = "mi.lighting.test-preview.awaiting-input"
    public static func lightingTestPreview(_ kind: String) -> String {
        "mi.lighting.test-preview.\(kind)"
    }
    public static let lightingAcknowledgeAll = "mi.lighting.acknowledge-all"
    public static let lightingEditLayer = "mi.lighting.edit-layer"

    public static let profilesList = "mi.profiles.list"
    public static func profilesRow(_ profileId: String) -> String {
        "mi.profiles.row.\(profileId)"
    }
    public static func profilesQuickSwitchStar(_ profileId: String) -> String {
        "mi.profiles.quick-switch-star.\(profileId)"
    }
    public static func profilesQuickSwitchMember(_ profileId: String) -> String {
        "mi.profiles.quick-switch-member.\(profileId)"
    }
    public static let profilesSideButtonCard = "mi.profiles.side-button-card"
    public static let profilesSideButtonBehavior = "mi.profiles.side-button-behavior"
    public static let profilesShowOtherToggle = "mi.profiles.show-other-toggle"
    public static let profilesV070AutoLayerSync = "mi.profiles.v070-auto-layer-sync"
    public static let profilesManageMenu = "mi.profiles.manage-menu"
    public static let profilesImportExportMenu = "mi.profiles.import-export-menu"

    public static let deviceBottomRowLayout = "mi.device.bottom-row-layout"
    public static let deviceConnect = "mi.device.connect"
    public static let deviceExportDiagnostics = "mi.device.export-diagnostics"
    public static let deviceAdvancedLayersDisclosure = "mi.device.advanced-layers-disclosure"
    public static let deviceLegacyBoardLayersToggle = "mi.device.legacy-board-layers-toggle"
    public static let deviceBoardReset = "mi.device.board-reset"
    public static func deviceBoardPreview(_ layer: Int) -> String {
        "mi.device.board-preview.\(layer)"
    }
    public static func deviceBoardAssignment(_ layer: Int) -> String {
        "mi.device.board-assignment.\(layer)"
    }
    public static let deviceBoardUsbPreview = "mi.device.board-usb-preview"
    public static let deviceBoardUsbStartup = "mi.device.board-usb-startup"
    public static let deviceBoardRestore = "mi.device.board-restore"
    public static let deviceBoardApply = "mi.device.board-apply"

    public static let deviceV070Section = "mi.device.v070.section"
    public static let deviceV070Refresh = "mi.device.v070.refresh"
    public static let deviceV070NameField = "mi.device.v070.name-field"
    public static let deviceV070Rename = "mi.device.v070.rename"
    public static func deviceV070MousePreset(_ id: String) -> String {
        "mi.device.v070.mouse-preset.\(id)"
    }
    public static let deviceV070StickSpeedSlider = "mi.device.v070.stick-speed-slider"
    public static let deviceV070StickSpeedSave = "mi.device.v070.stick-speed-save"
    public static let deviceV070DeadzoneSlider = "mi.device.v070.deadzone-slider"
    public static let deviceV070DeadzoneSave = "mi.device.v070.deadzone-save"
    public static let deviceV070AdvancedCurvesDisclosure = "mi.device.v070.advanced-curves-disclosure"
    public static let deviceV070MouseApply = "mi.device.v070.mouse-apply"

    public enum V070CurveSlider: String, Sendable {
        case moveDelta = "move-delta"
        case maxSpeed = "max-speed"
        case wheelDelta = "wheel-delta"
        case wheelMaxSpeed = "wheel-max-speed"
        case stickSpeed = "stick-speed"
        case stickScroll = "stick-scroll"
    }

    public static func deviceV070CurveSlider(_ key: V070CurveSlider) -> String {
        deviceV070CurveSlider(key.rawValue)
    }

    public static func deviceV070CurveSlider(_ key: String) -> String {
        "mi.device.v070.curve-slider.\(key)"
    }

    public enum V070PowerToggle: Sendable {
        case autoSleep
        case hostSleep
    }

    public static func deviceV070PowerToggle(_ toggle: V070PowerToggle) -> String {
        switch toggle {
        case .autoSleep:
            return deviceV070PmAutoSleep
        case .hostSleep:
            return deviceV070PmHostSleep
        }
    }

    public static let deviceV070PmAutoSleep = "mi.device.v070.pm-auto-sleep"
    public static let deviceV070PmHostSleep = "mi.device.v070.pm-host-sleep"
    public static let deviceV070PmSleepAfter = "mi.device.v070.pm-sleep-after"
    public static func deviceV070JoystickMode(_ id: String) -> String {
        "mi.device.v070.joystick-mode.\(id)"
    }

    public static let firmwareSection = "mi.firmware.section"
    public static let firmwareConnect = "mi.firmware.connect"
    public static let firmwareCheck = "mi.firmware.check"
    public static let firmwareChannel = "mi.firmware.channel"
    public static let firmwareDownload = "mi.firmware.download"
    public static let firmwareReleaseNotes = "mi.firmware.release-notes"
    public static let firmwarePrepare = "mi.firmware.prepare"
    public static let firmwarePort = "mi.firmware.port"
    public static let firmwareScan = "mi.firmware.scan"
    public static let firmwareInstall = "mi.firmware.install"
    public static let firmwareRevealBackup = "mi.firmware.reveal-backup"
    public static let firmwareFinish = "mi.firmware.finish"

    public static let radialEnabledToggle = "mi.radial.enabled-toggle"

    public static let settingsUiLanguage = "mi.settings.ui-language"
    public static let settingsOpenLoginItems = "mi.settings.open-login-items"
    public static let settingsLaunchAtLogin = "mi.settings.launch-at-login"
    public static let settingsSilentAtLogin = "mi.settings.silent-at-login"
    public static let settingsCheckForUpdates = "mi.settings.check-for-updates"
    public static let settingsAutoCheckUpdates = "mi.settings.auto-check-updates"
    public static let settingsOpenRepository = "mi.settings.open-repository"
    public static let settingsOpenReleases = "mi.settings.open-releases"
    public static let settingsOpenMouseSpeed = "mi.settings.open-mouse-speed"
    public static let settingsOpenAccessibility = "mi.settings.open-accessibility"

    public static let statusBarButton = "mi.statusbar.button"
    public static let popoverRoot = "mi.popover.root"
    public static let popoverExecutionToggle = "mi.popover.execution-toggle"
    public static let popoverHardwareStrip = "mi.popover.hardware-strip"
    public static let popoverAccessibilityButton = "mi.popover.accessibility-button"
    public static let popoverRetryCleanup = "mi.popover.retry-cleanup"
    public static let popoverProfileLock = "mi.popover.profile-lock"
    public static func popoverFavorite(_ index: Int) -> String {
        "mi.popover.favorite.\(index)"
    }
    public static let popoverRadialToggle = "mi.popover.radial-toggle"
    public static let popoverLightingToggle = "mi.popover.lighting-toggle"
    public static let popoverOpenWorkbench = "mi.popover.open-workbench"
    public static let popoverOpenSettings = "mi.popover.open-settings"
    public static let popoverCheckUpdates = "mi.popover.check-updates"
    public static let popoverQuit = "mi.popover.quit"

    public static let modalMacro = "mi.modal.macro"
    public static let modalMulti = "mi.modal.multi"
    public static let modalLighting = "mi.modal.lighting"
    public static let modalReconnect = "mi.modal.reconnect"
    public static let modalApply = "mi.modal.apply"
    public static let modalStagedImport = "mi.modal.staged-import"
    public static let modalActionLibrary = "mi.modal.action-library"
    public static let modalMacroLibrary = "mi.modal.macro-library"
    public static let modalConfirm = "mi.modal.confirm"
    public static let modalCancel = "mi.modal.cancel"
    public static let modalClose = "mi.modal.close"

    public static let modalMacroName = "mi.modal.macro.name"
    public static let modalMacroKey = "mi.modal.macro.key"
    public static let modalMacroDelay = "mi.modal.macro.delay"
    public static let modalMacroAddStep = "mi.modal.macro.add-step"
    public static let modalMacroClearSteps = "mi.modal.macro.clear-steps"
    public enum Disclosure: Sendable {
        case deviceAdvancedLayers
        case firmwareReleaseNotes
        case deviceV070AdvancedCurves
    }

    public static func disclosure(_ section: Disclosure) -> String {
        switch section {
        case .deviceAdvancedLayers:
            return deviceAdvancedLayersDisclosure
        case .firmwareReleaseNotes:
            return firmwareReleaseNotes
        case .deviceV070AdvancedCurves:
            return deviceV070AdvancedCurvesDisclosure
        }
    }

    public static let modalMacroBindOnSave = "mi.modal.macro.bind-on-save"
    public static func modalMacroStepMoveUp(_ index: Int) -> String {
        "mi.modal.macro.step.\(index).move-up"
    }
    public static func modalMacroStepMoveDown(_ index: Int) -> String {
        "mi.modal.macro.step.\(index).move-down"
    }
    public static func modalMacroStepRemove(_ index: Int) -> String {
        "mi.modal.macro.step.\(index).remove"
    }

    public static let modalMultiName = "mi.modal.multi.name"
    public static let modalMultiTerm = "mi.modal.multi.term"
    public static func modalMultiBranch(_ branch: String) -> String {
        "mi.modal.multi.branch.\(sanitizeSegment(branch))"
    }
    public static let modalMultiBindOnSave = "mi.modal.multi.bind-on-save"

    public static let modalLightingApplyAll = "mi.modal.lighting.apply-all"
    public static let modalLightingInitDefault = "mi.modal.lighting.init-default"
    public static let modalLightingReset = "mi.modal.lighting.reset"
    public static let modalLightingPreview = "mi.modal.lighting.preview"
    public static func modalLightingZoneEffect(_ zone: String) -> String {
        "mi.modal.lighting.\(sanitizeSegment(zone)).effect"
    }
    public static func modalLightingZoneColor(_ zone: String, _ hex: String) -> String {
        "mi.modal.lighting.\(sanitizeSegment(zone)).color.\(sanitizeSegment(hex))"
    }
    public static func modalLightingZoneBrightness(_ zone: String) -> String {
        "mi.modal.lighting.\(sanitizeSegment(zone)).brightness"
    }
    public static func modalLightingZoneSpeed(_ zone: String) -> String {
        "mi.modal.lighting.\(sanitizeSegment(zone)).speed"
    }
    public static func modalLightingZoneMagic(_ zone: String) -> String {
        "mi.modal.lighting.\(sanitizeSegment(zone)).magic"
    }

    public static let modalReconnectConfirmIdentity = "mi.modal.reconnect.confirm-identity"
    public static let modalReconnectKeepLocal = "mi.modal.reconnect.keep-local"
    public static let modalReconnectUseDevice = "mi.modal.reconnect.use-device"

    public static let modalApplyBackup = "mi.modal.apply.backup"

    public static let modalActionLibrarySearch = "mi.modal.action-library.search"
    public static let modalActionLibraryCategory = "mi.modal.action-library.category"
    public static func modalActionLibraryBind(_ id: String) -> String {
        "mi.modal.action-library.bind.\(id)"
    }

    public static let modalMacroLibraryNewMacro = "mi.modal.macro-library.new-macro"
    public static let modalMacroLibraryNewMulti = "mi.modal.macro-library.new-multi"
    public static func modalMacroLibraryEditMacro(_ id: String) -> String {
        "mi.modal.macro-library.macro.\(id).edit"
    }
    public static func modalMacroLibraryBindMacro(_ id: String) -> String {
        "mi.modal.macro-library.macro.\(id).bind"
    }
    public static func modalMacroLibraryEditMulti(_ id: String) -> String {
        "mi.modal.macro-library.multi.\(id).edit"
    }
    public static func modalMacroLibraryBindMulti(_ id: String) -> String {
        "mi.modal.macro-library.multi.\(id).bind"
    }

    public static let overlayCheatsheet = "mi.overlay.cheatsheet"
    public static let overlayCheatsheetClose = "mi.overlay.cheatsheet-close"

    public static let dropdownMenu = "mi.dropdown.menu"
    public static func dropdownOption(value: String, index: Int) -> String {
        let slug = sanitizeSegment(value)
        if slug.isEmpty {
            return "mi.dropdown.option.item-\(index)"
        }
        return "mi.dropdown.option.\(index).\(slug)"
    }

    private static func sanitizeSegment(_ raw: String) -> String {
        var out = ""
        var lastWasDash = false
        for scalar in raw.lowercased().unicodeScalars {
            let v = scalar.value
            let isAsciiLower = (97...122).contains(v)
            let isDigit = (48...57).contains(v)
            if isAsciiLower || isDigit {
                out.unicodeScalars.append(scalar)
                lastWasDash = false
            } else if !out.isEmpty && !lastWasDash {
                out.append("-")
                lastWasDash = true
            }
        }
        while out.hasSuffix("-") {
            out.removeLast()
        }
        return out
    }

    public static let allStaticIDs: [String] = [
        navVersionBadge,
        headerConnect,
        headerExecutionToggle,
        headerUndo,
        headerRedo,
        headerCheatsheet,
        headerHardwarePowerCapsule,
        headerCandidateDevicePicker,
        boardChassis,
        boardEncoder,
        boardJoystick,
        boardStatusIndicatorCluster,
        boardQuickSwitchStrip,
        boardLayerMenu,
        boardActivateProfile,
        boardLockProfile,
        boardOpenApp,
        boardShowLabels,
        boardLayoutOptions,
        boardBannerAccessibility,
        boardBannerRetryCleanup,
        boardBannerConnect,
        boardBannerEnableExecution,
        sessionsAcknowledgeAll,
        sessionsLightingFilter,
        sessionsUnifiedInboxToggle,
        sessionsIntentBoundBadge,
        hudModelPickerPanel,
        hudModelPickerAgentBadge,
        hudModelPickerFallbackHint,
        inspectorRoot,
        inspectorUnlockProtected,
        inspectorSlotRolePicker,
        inspectorBottomRowSplitToggle,
        inspectorBottomRowKeyPicker,
        inspectorEncoderSurfacePicker,
        inspectorPresetModelSelection,
        inspectorPresetCodexScrollChat,
        inspectorPresetCodexReasoningEffort,
        inspectorPresetCycleWorkingBlueDot,
        inspectorPresetDualScroll,
        inspectorPresetMousePointerAndScroll,
        inspectorJoystickModePicker,
        inspectorJoystickModeSummary,
        inspectorJoystickOpenAdvanced,
        inspectorJoystickScrollNotice,
        inspectorJoystickUnifiedCaption,
        inspectorJoystickDirectionPicker,
        inspectorJoystickPresetDualScroll,
        inspectorJoystickPresetMousePointer,
        inspectorV070Card,
        inspectorSyncHardware,
        inspectorRestoreSectors,
        inspectorDeadzoneSlider,
        inspectorDeadzoneSave,
        inspectorStickSpeedSlider,
        inspectorStickSpeedSave,
        inspectorShortcutRecorder,
        inspectorShortcutRecorderCancel,
        inspectorBindFnKey,
        inspectorKeycapSearch,
        inspectorActionSearch,
        inspectorMoreActions,
        inspectorBindMacro,
        inspectorClearSlot,
        inspectorSessionJump,
        inspectorSessionAcknowledge,
        lightingCard,
        lightingEnabledToggle,
        lightingAutoSessionColorToggle,
        lightingOnlyAttentionToggle,
        lightingGlowOnWorkingToggle,
        lightingV070SaRgbSync,
        lightingAmbientColor,
        lightingWorkingColor,
        lightingBrightness,
        lightingTimeout,
        lightingTestPreviewAuto,
        lightingTestPreviewCompleted,
        lightingTestPreviewThinking,
        lightingTestPreviewAwaitingInput,
        lightingAcknowledgeAll,
        lightingEditLayer,
        profilesList,
        profilesSideButtonCard,
        profilesSideButtonBehavior,
        profilesShowOtherToggle,
        profilesV070AutoLayerSync,
        profilesManageMenu,
        profilesImportExportMenu,
        deviceBottomRowLayout,
        deviceConnect,
        deviceExportDiagnostics,
        deviceAdvancedLayersDisclosure,
        deviceLegacyBoardLayersToggle,
        deviceBoardReset,
        deviceBoardUsbPreview,
        deviceBoardUsbStartup,
        deviceBoardRestore,
        deviceBoardApply,
        deviceV070Section,
        deviceV070Refresh,
        deviceV070NameField,
        deviceV070Rename,
        deviceV070StickSpeedSlider,
        deviceV070StickSpeedSave,
        deviceV070DeadzoneSlider,
        deviceV070DeadzoneSave,
        deviceV070AdvancedCurvesDisclosure,
        deviceV070MouseApply,
        deviceV070PmAutoSleep,
        deviceV070PmHostSleep,
        deviceV070PmSleepAfter,
        firmwareSection,
        firmwareConnect,
        firmwareCheck,
        firmwareChannel,
        firmwareDownload,
        firmwareReleaseNotes,
        firmwarePrepare,
        firmwarePort,
        firmwareScan,
        firmwareInstall,
        firmwareRevealBackup,
        firmwareFinish,
        radialEnabledToggle,
        settingsUiLanguage,
        settingsOpenLoginItems,
        settingsLaunchAtLogin,
        settingsSilentAtLogin,
        settingsCheckForUpdates,
        settingsAutoCheckUpdates,
        settingsOpenRepository,
        settingsOpenReleases,
        settingsOpenMouseSpeed,
        settingsOpenAccessibility,
        statusBarButton,
        popoverRoot,
        popoverExecutionToggle,
        popoverHardwareStrip,
        popoverAccessibilityButton,
        popoverRetryCleanup,
        popoverProfileLock,
        popoverRadialToggle,
        popoverLightingToggle,
        popoverOpenWorkbench,
        popoverOpenSettings,
        popoverCheckUpdates,
        popoverQuit,
        modalMacro,
        modalMulti,
        modalLighting,
        modalReconnect,
        modalApply,
        modalStagedImport,
        modalActionLibrary,
        modalMacroLibrary,
        modalConfirm,
        modalCancel,
        modalClose,
        modalMacroName,
        modalMacroKey,
        modalMacroDelay,
        modalMacroAddStep,
        modalMacroClearSteps,
        modalMacroBindOnSave,
        modalMultiName,
        modalMultiTerm,
        modalMultiBindOnSave,
        modalLightingApplyAll,
        modalLightingInitDefault,
        modalLightingReset,
        modalLightingPreview,
        modalReconnectConfirmIdentity,
        modalReconnectKeepLocal,
        modalReconnectUseDevice,
        modalApplyBackup,
        modalActionLibrarySearch,
        modalActionLibraryCategory,
        modalMacroLibraryNewMacro,
        modalMacroLibraryNewMulti,
        overlayCheatsheet,
        overlayCheatsheetClose,
        dropdownMenu,
    ]
}
