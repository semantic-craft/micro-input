/// The adjacent domain/action tag matches mi_core::store::WorkbenchCommand.
/// Nested actions use serde's external tags. Unit variants are bare strings,
/// newtypes contain the value directly, and struct variants contain named fields.
public enum CoreCommand: Encodable, Sendable {
    case firmware(Firmware)
    case v070Hardware(V070Hardware)
    case header(Header)
    case sidebar(Sidebar)
    case canvas(Canvas)
    case sessionStrip(SessionStrip)
    case inspector(Inspector)
    case editor(Editor)
    case radial(Radial)
    case overlay(Overlay)
    case statusMenu(StatusMenu)
    case device(Device)
    case systemWillSleep
    case systemDidWake
    case systemWillTerminate
    case setRadialSlotConfig(sector: UInt8, config: RadialSlotConfig)
    case competingInputAppRunningChanged(running: Bool)
    case foregroundAppChanged(bundleId: String?)
    case mainWindowActiveChanged(active: Bool)
    case setWorkbenchWindowVisible(visible: Bool)

    private enum CodingKeys: CodingKey { case domain, action }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        func encodeAction<T: Encodable>(_ domain: String, _ action: T) throws {
            try container.encode(domain, forKey: .domain)
            try container.encode(action, forKey: .action)
        }

        switch self {
        case .firmware(let action): try encodeAction("firmware", action)
        case .v070Hardware(let action): try encodeAction("v070_hardware", action)
        case .header(let action): try encodeAction("header", action)
        case .sidebar(let action): try encodeAction("sidebar", action)
        case .canvas(let action): try encodeAction("canvas", action)
        case .sessionStrip(let action): try encodeAction("session_strip", action)
        case .inspector(let action): try encodeAction("inspector", action)
        case .editor(let action): try encodeAction("editor", action)
        case .radial(let action): try encodeAction("radial", action)
        case .overlay(let action): try encodeAction("overlay", action)
        case .statusMenu(let action): try encodeAction("status_menu", action)
        case .device(let action): try encodeAction("device", action)
        case .systemWillSleep: try container.encode("system_will_sleep", forKey: .domain)
        case .systemDidWake: try container.encode("system_did_wake", forKey: .domain)
        case .systemWillTerminate: try container.encode("system_will_terminate", forKey: .domain)
        case let .setRadialSlotConfig(sector, config):
            try container.encode("set_radial_slot_config", forKey: .domain)
            var action = container.nestedContainer(keyedBy: Field.self, forKey: .action)
            try action.encode(sector, forKey: .sector)
            try action.encode(config, forKey: .config)
        case .competingInputAppRunningChanged(let running):
            try encodeAction("competing_input_app_running_changed", ["running": running])
        case .foregroundAppChanged(let bundleId):
            try encodeAction("foreground_app_changed", ["bundle_id": bundleId])
        case .mainWindowActiveChanged(let active):
            try encodeAction("main_window_active_changed", ["active": active])
        case .setWorkbenchWindowVisible(let visible):
            try encodeAction("set_workbench_window_visible", ["visible": visible])
        }
    }
}

extension CoreCommand {
    public enum Firmware: Encodable, Sendable {
        case check(channel: FirmwareChannel)
        case download
        case prepareDevice
        case scanPorts
        case selectPort(path: String)
        case install
        case finish

        public func encode(to encoder: Encoder) throws {
            switch self {
            case let .check(channel): try encoder.encodeValue(["Check": ["channel": channel]])
            case .download: try encoder.encodeValue("Download")
            case .prepareDevice: try encoder.encodeValue("PrepareDevice")
            case .scanPorts: try encoder.encodeValue("ScanPorts")
            case let .selectPort(path): try encoder.encodeValue(["SelectPort": ["path": path]])
            case .install: try encoder.encodeValue("Install")
            case .finish: try encoder.encodeValue("Finish")
            }
        }
    }
}

extension CoreCommand {
    public enum V070Hardware: Encodable, Sendable {
        case refresh
        case setAutoLayerSync(enabled: Bool)
        case setSessionSaRgbSync(enabled: Bool)
        case selectLayer(layer: UInt8)
        case applyJoystickHardwareMode(mode: String)
        case applyMousePreset(preset: String)
        case applyMouseConfig(
            moveDelta: UInt16, maxSpeed: UInt16, wheelDelta: UInt16,
            wheelMaxSpeed: UInt16, stickSpeed: UInt16, stickScroll: UInt16
        )
        case applyJoystickDeadzone(deadzone: Double)
        case applyPmConfig(autoSleep: Bool, hostSleep: Bool, sleepAfterMin: UInt16)
        case renameDevice(name: String)
        case applySaRgb(sa: UInt32, colorHex: String, brightness: Double, speed: Double, effect: UInt8)
        case resetSaRgb(sa: UInt32)

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .refresh: try encoder.encodeValue("Refresh")
            case let .setAutoLayerSync(enabled): try encoder.encodeValue(["SetAutoLayerSync": ["enabled": enabled]])
            case let .setSessionSaRgbSync(enabled):
                try encoder.encodeValue(["SetSessionSaRgbSync": ["enabled": enabled]])
            case let .selectLayer(layer): try encoder.encodeValue(["SelectLayer": ["layer": layer]])
            case let .applyJoystickHardwareMode(mode):
                try encoder.encodeValue(["ApplyJoystickHardwareMode": ["mode": mode]])
            case let .applyMousePreset(preset): try encoder.encodeValue(["ApplyMousePreset": ["preset": preset]])
            case let .applyMouseConfig(moveDelta, maxSpeed, wheelDelta, wheelMaxSpeed, stickSpeed, stickScroll):
                var fields = encoder.fields(for: "ApplyMouseConfig")
                try fields.encode(moveDelta, forKey: .move_delta)
                try fields.encode(maxSpeed, forKey: .max_speed)
                try fields.encode(wheelDelta, forKey: .wheel_delta)
                try fields.encode(wheelMaxSpeed, forKey: .wheel_max_speed)
                try fields.encode(stickSpeed, forKey: .stick_speed)
                try fields.encode(stickScroll, forKey: .stick_scroll)
            case let .applyJoystickDeadzone(deadzone):
                try encoder.encodeValue(["ApplyJoystickDeadzone": ["deadzone": deadzone]])
            case let .applyPmConfig(autoSleep, hostSleep, sleepAfterMin):
                var fields = encoder.fields(for: "ApplyPmConfig")
                try fields.encode(autoSleep, forKey: .auto_sleep)
                try fields.encode(hostSleep, forKey: .host_sleep)
                try fields.encode(sleepAfterMin, forKey: .sleep_after_min)
            case let .renameDevice(name): try encoder.encodeValue(["RenameDevice": ["name": name]])
            case let .applySaRgb(sa, colorHex, brightness, speed, effect):
                var fields = encoder.fields(for: "ApplySaRgb")
                try fields.encode(sa, forKey: .sa)
                try fields.encode(colorHex, forKey: .color_hex)
                try fields.encode(brightness, forKey: .brightness)
                try fields.encode(speed, forKey: .speed)
                try fields.encode(effect, forKey: .effect)
            case let .resetSaRgb(sa): try encoder.encodeValue(["ResetSaRgb": ["sa": sa]])
            }
        }
    }
}

extension CoreCommand {
    public enum Header: Encodable, Sendable {
        case connectKeyboard
        case returnToHostDocument
        case setExecutionEnabled(Bool)
        case openAccessibilitySettings
        case retryHostCleanup
        case undo
        case redo
        case openSettings
        case selectCandidateDevice(selector: String)
        case setUiLanguage(language: UiLanguagePreference)
        case syncSystemLocale(preferredLanguages: [String])
        case setSilentAtLogin(silent: Bool)

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .connectKeyboard: try encoder.encodeValue("ConnectKeyboard")
            case .returnToHostDocument: try encoder.encodeValue("ReturnToHostDocument")
            case .setExecutionEnabled(let value): try encoder.encodeValue(["SetExecutionEnabled": value])
            case .openAccessibilitySettings: try encoder.encodeValue("OpenAccessibilitySettings")
            case .retryHostCleanup: try encoder.encodeValue("RetryHostCleanup")
            case .undo: try encoder.encodeValue("Undo")
            case .redo: try encoder.encodeValue("Redo")
            case .openSettings: try encoder.encodeValue("OpenSettings")
            case let .selectCandidateDevice(selector):
                try encoder.encodeValue(["SelectCandidateDevice": ["selector": selector]])
            case let .setUiLanguage(language):
                try encoder.encodeValue(["SetUiLanguage": ["language": language.rawValue]])
            case let .syncSystemLocale(preferredLanguages):
                try encoder.encodeValue(["SyncSystemLocale": ["preferred_languages": preferredLanguages]])
            case let .setSilentAtLogin(silent): try encoder.encodeValue(["SetSilentAtLogin": ["silent": silent]])
            }
        }
    }
}

extension CoreCommand {
    public enum Sidebar: Encodable, Sendable {
        case selectProfile(String)
        case browseProfile(String)
        case previewBoardLayer(BoardLayer)
        case previewUsbStartup
        case provisionBoardLayers
        case restoreBoardLayers
        case setBoardLayerProfile(layer: BoardLayer, profileId: String?)
        case setUsbStartupProfile(String?)
        case resetBoardLayerPlan
        case setProfileLocked(Bool)
        case setShowOtherProfiles(Bool)
        case setUnifiedProfileMode(Bool)
        case setSideButtonBehavior(String)
        case toggleQuickSwitchProfile(String)
        case profile(Profile)
        case backup(Backup)

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .selectProfile(let value): try encoder.encodeValue(["SelectProfile": value])
            case .browseProfile(let value): try encoder.encodeValue(["BrowseProfile": value])
            case .previewBoardLayer(let value): try encoder.encodeValue(["PreviewBoardLayer": value])
            case .previewUsbStartup: try encoder.encodeValue("PreviewUsbStartup")
            case .provisionBoardLayers: try encoder.encodeValue("ProvisionBoardLayers")
            case .restoreBoardLayers: try encoder.encodeValue("RestoreBoardLayers")
            case let .setBoardLayerProfile(layer, profileId):
                var fields = encoder.fields(for: "SetBoardLayerProfile")
                try fields.encode(layer, forKey: .layer)
                try fields.encode(profileId, forKey: .profile_id)
            case .setUsbStartupProfile(let value): try encoder.encodeValue(["SetUsbStartupProfile": value])
            case .resetBoardLayerPlan: try encoder.encodeValue("ResetBoardLayerPlan")
            case .setProfileLocked(let value): try encoder.encodeValue(["SetProfileLocked": value])
            case .setShowOtherProfiles(let value): try encoder.encodeValue(["SetShowOtherProfiles": value])
            case .setUnifiedProfileMode(let value): try encoder.encodeValue(["SetUnifiedProfileMode": value])
            case .setSideButtonBehavior(let value): try encoder.encodeValue(["SetSideButtonBehavior": value])
            case .toggleQuickSwitchProfile(let value): try encoder.encodeValue(["ToggleQuickSwitchProfile": value])
            case .profile(let value): try encoder.encodeValue(["Profile": value])
            case .backup(let value): try encoder.encodeValue(["Backup": value])
            }
        }
    }
}

extension CoreCommand {
    public enum Canvas: Encodable, Sendable {
        case selectSurface(ControlSurfaceId)
        case selectLogicalSlot(UInt32)
        case selectJoystickDirection(JoystickDirection8)
        case clickCanvasPoint(xMilliPx: Int32, yMilliPx: Int32)
        case selectLayer(String)
        case setBottomRowLayout(BottomRowLayout)
        case mergeBottomRowAcrossLayers
        case setShowKeycapIcons(Bool)
        case setShowKeycapLabels(Bool)
        case applyKnobJoystickPreset(KnobJoystickPreset)
        case assignSlotAction(slot: UInt32, actionId: String)
        case unlockBySwitchingOrCreatingCustomLayer

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .selectSurface(let value): try encoder.encodeValue(["SelectSurface": value])
            case .selectLogicalSlot(let value): try encoder.encodeValue(["SelectLogicalSlot": value])
            case .selectJoystickDirection(let value): try encoder.encodeValue(["SelectJoystickDirection": value])
            case let .clickCanvasPoint(xMilliPx, yMilliPx):
                var fields = encoder.fields(for: "ClickCanvasPoint")
                try fields.encode(xMilliPx, forKey: .x_milli_px)
                try fields.encode(yMilliPx, forKey: .y_milli_px)
            case .selectLayer(let value): try encoder.encodeValue(["SelectLayer": value])
            case .setBottomRowLayout(let value): try encoder.encodeValue(["SetBottomRowLayout": value])
            case .mergeBottomRowAcrossLayers: try encoder.encodeValue("MergeBottomRowAcrossLayers")
            case .setShowKeycapIcons(let value): try encoder.encodeValue(["SetShowKeycapIcons": value])
            case .setShowKeycapLabels(let value): try encoder.encodeValue(["SetShowKeycapLabels": value])
            case .applyKnobJoystickPreset(let value): try encoder.encodeValue(["ApplyKnobJoystickPreset": value])
            case let .assignSlotAction(slot, actionId):
                var fields = encoder.fields(for: "AssignSlotAction")
                try fields.encode(slot, forKey: .slot)
                try fields.encode(actionId, forKey: .action_id)
            case .unlockBySwitchingOrCreatingCustomLayer:
                try encoder.encodeValue("UnlockBySwitchingOrCreatingCustomLayer")
            }
        }
    }
}

extension CoreCommand {
    public enum SessionStrip: Encodable, Sendable {
        case activateSlot(UInt)
        case togglePinSlot(UInt)
        case jumpToSession(NavigationPlace)
        case acknowledgeAllCompleted
        case bindTopSixAsSessionKeys
        case restoreDefaultLayout
        case toggleLightingPopover
        case setLightingEnabled(Bool)
        case setAutoSessionColor(Bool)
        case setOnlyGlowOnAttentionOrCompleted(Bool)
        case setGlowOnWorking(Bool)
        case setAmbientColor(AmbientColorPreset)
        case setWorkingColor(AmbientColorPreset)
        case setBrightnessPreset(LightingBrightnessPreset)
        case setAutoOffTimeout(LightingTimeoutPreset)
        case triggerTestLighting(FourAppAgentPhase?)
        case setUnifiedInboxMode(Bool)
        case setIntentBoundAgent(String?)

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .activateSlot(let value): try encoder.encodeValue(["ActivateSlot": value])
            case .togglePinSlot(let value): try encoder.encodeValue(["TogglePinSlot": value])
            case .jumpToSession(let value): try encoder.encodeValue(["JumpToSession": value])
            case .acknowledgeAllCompleted: try encoder.encodeValue("AcknowledgeAllCompleted")
            case .bindTopSixAsSessionKeys: try encoder.encodeValue("BindTopSixAsSessionKeys")
            case .restoreDefaultLayout: try encoder.encodeValue("RestoreDefaultLayout")
            case .toggleLightingPopover: try encoder.encodeValue("ToggleLightingPopover")
            case .setLightingEnabled(let value): try encoder.encodeValue(["SetLightingEnabled": value])
            case .setAutoSessionColor(let value): try encoder.encodeValue(["SetAutoSessionColor": value])
            case .setOnlyGlowOnAttentionOrCompleted(let value):
                try encoder.encodeValue(["SetOnlyGlowOnAttentionOrCompleted": value])
            case .setGlowOnWorking(let value): try encoder.encodeValue(["SetGlowOnWorking": value])
            case .setAmbientColor(let value): try encoder.encodeValue(["SetAmbientColor": value])
            case .setWorkingColor(let value): try encoder.encodeValue(["SetWorkingColor": value])
            case .setBrightnessPreset(let value): try encoder.encodeValue(["SetBrightnessPreset": value])
            case .setAutoOffTimeout(let value): try encoder.encodeValue(["SetAutoOffTimeout": value])
            case .triggerTestLighting(let value): try encoder.encodeValue(["TriggerTestLighting": value])
            case .setUnifiedInboxMode(let value): try encoder.encodeValue(["SetUnifiedInboxMode": value])
            case .setIntentBoundAgent(let value): try encoder.encodeValue(["SetIntentBoundAgent": value])
            }
        }
    }
}

extension CoreCommand {
    public enum Inspector: Encodable, Sendable {
        case unlockProtectedLayer
        case selectSlot(UInt32)
        case selectJoystickDirection(JoystickDirection8)
        case setJoystickMode(JoystickControlMode)
        case setSlotRole(KeycapRole)
        case applyKnobJoystickPreset(KnobJoystickPreset)
        case setBottomRowLayout(BottomRowLayout)
        case mergeBottomRowAcrossLayers
        case unassignSelectedSlot
        case setKeycapSearchQuery(String)
        case setBindKeycapDefaultAction(Bool)
        case applyKeycapIcon(keycap: CodexKeycapId, bindDefaultAction: Bool)
        case bindAppleFnKey
        case startShortcutRecording
        case cancelShortcutRecording
        case captureShortcutChord(key: String, modifiers: [ShortcutModifier])
        case setShortcutTarget(String)
        case commitRecordedShortcut
        case assignCatalogAction(String)
        case assignCustomText(name: String, text: String, submitOnPaste: Bool)
        case bindExistingAction(String)
        case toggleActionFavorite(actionId: String, favorite: Bool)
        case toggleDrawer(InspectorDrawer)
        case setActionSearchQuery(String)
        case setActionCategoryFilter(String)
        case setFavoritesOnly(Bool)
        case setCommandExecutionEnabled(Bool)
        case createCustomLayer(name: String)
        case renameSelectedLayer(name: String)
        case duplicateSelectedLayer(name: String)
        case deleteSelectedLayer
        case openEditor(Editor)

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .unlockProtectedLayer: try encoder.encodeValue("UnlockProtectedLayer")
            case .selectSlot(let value): try encoder.encodeValue(["SelectSlot": value])
            case .selectJoystickDirection(let value): try encoder.encodeValue(["SelectJoystickDirection": value])
            case .setJoystickMode(let value): try encoder.encodeValue(["SetJoystickMode": value])
            case .setSlotRole(let value): try encoder.encodeValue(["SetSlotRole": value])
            case .applyKnobJoystickPreset(let value): try encoder.encodeValue(["ApplyKnobJoystickPreset": value])
            case .setBottomRowLayout(let value): try encoder.encodeValue(["SetBottomRowLayout": value])
            case .mergeBottomRowAcrossLayers: try encoder.encodeValue("MergeBottomRowAcrossLayers")
            case .unassignSelectedSlot: try encoder.encodeValue("UnassignSelectedSlot")
            case .setKeycapSearchQuery(let value): try encoder.encodeValue(["SetKeycapSearchQuery": value])
            case .setBindKeycapDefaultAction(let value): try encoder.encodeValue(["SetBindKeycapDefaultAction": value])
            case let .applyKeycapIcon(keycap, bindDefaultAction):
                var fields = encoder.fields(for: "ApplyKeycapIcon")
                try fields.encode(keycap.rustVariant, forKey: .keycap)
                try fields.encode(bindDefaultAction, forKey: .bind_default_action)
            case .bindAppleFnKey: try encoder.encodeValue("BindAppleFnKey")
            case .startShortcutRecording: try encoder.encodeValue("StartShortcutRecording")
            case .cancelShortcutRecording: try encoder.encodeValue("CancelShortcutRecording")
            case let .captureShortcutChord(key, modifiers):
                var fields = encoder.fields(for: "CaptureShortcutChord")
                try fields.encode(key, forKey: .key)
                try fields.encode(modifiers, forKey: .modifiers)
            case .setShortcutTarget(let value): try encoder.encodeValue(["SetShortcutTarget": value])
            case .commitRecordedShortcut: try encoder.encodeValue("CommitRecordedShortcut")
            case .assignCatalogAction(let value): try encoder.encodeValue(["AssignCatalogAction": value])
            case let .assignCustomText(name, text, submitOnPaste):
                var fields = encoder.fields(for: "AssignCustomText")
                try fields.encode(name, forKey: .name)
                try fields.encode(text, forKey: .text)
                try fields.encode(submitOnPaste, forKey: .submit_on_paste)
            case .bindExistingAction(let value): try encoder.encodeValue(["BindExistingAction": value])
            case let .toggleActionFavorite(actionId, favorite):
                var fields = encoder.fields(for: "ToggleActionFavorite")
                try fields.encode(actionId, forKey: .action_id)
                try fields.encode(favorite, forKey: .favorite)
            case .toggleDrawer(let value): try encoder.encodeValue(["ToggleDrawer": value])
            case .setActionSearchQuery(let value): try encoder.encodeValue(["SetActionSearchQuery": value])
            case .setActionCategoryFilter(let value): try encoder.encodeValue(["SetActionCategoryFilter": value])
            case .setFavoritesOnly(let value): try encoder.encodeValue(["SetFavoritesOnly": value])
            case .setCommandExecutionEnabled(let value): try encoder.encodeValue(["SetCommandExecutionEnabled": value])
            case let .createCustomLayer(name): try encoder.encodeValue(["CreateCustomLayer": ["name": name]])
            case let .renameSelectedLayer(name): try encoder.encodeValue(["RenameSelectedLayer": ["name": name]])
            case let .duplicateSelectedLayer(name): try encoder.encodeValue(["DuplicateSelectedLayer": ["name": name]])
            case .deleteSelectedLayer: try encoder.encodeValue("DeleteSelectedLayer")
            case .openEditor(let value): try encoder.encodeValue(["OpenEditor": value])
            }
        }
    }
}

extension CoreCommand {
    /// Device comparison and apply snapshots stay in Rust. Swift requests those
    /// workflows through Device, which obtains the current snapshot in the core.
    public enum Editor: Encodable, Sendable {
        case closeModal
        case openMacroEditor(macroId: String?)
        case macroSetName(String)
        case macroSetDraftKeyInput(String)
        case macroSetDraftDelayMs(UInt32)
        case macroAppendEvent(MacroEvent)
        case macroAddTapKey(key: String, delayMs: UInt32)
        case macroRemoveStep(UInt)
        case macroMoveStep(from: UInt, to: UInt)
        case macroClearSteps
        case macroSave(bindToSelectedSlot: Bool)
        case macroBindExisting(macroId: String?)
        case macroDelete(macroId: String)
        case openLightingEditor
        case lightingSetApplyToAllLayers(Bool)
        case lightingAddDefault
        case lightingEditEffect(zone: Zone, effect: Effect, allLayers: Bool)
        case lightingEditBrightness(zone: Zone, brightnessPercent: UInt8, allLayers: Bool)
        case lightingEditSpeed(zone: Zone, speedPercent: UInt8, allLayers: Bool)
        case lightingEditMagic(zone: Zone, magicPercent: UInt8, allLayers: Bool)
        case lightingEditColorHex(zone: Zone, colorHex: String, allLayers: Bool)
        case lightingResetLayer
        case lightingBeginPreview
        case lightingEndPreview
        case openMultiEditor(multiId: String?)
        case multiSetName(String)
        case multiSetTermMs(UInt32)
        case multiSetBranch(branch: MultiBranchKind, target: MultiBranchTarget?)
        case multiSave(bindToSelectedSlot: Bool)
        case multiBindExisting(multiId: String?)
        case multiDelete(multiId: String)
        case applyCancelPreview

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .closeModal: try encoder.encodeValue("CloseModal")
            case let .openMacroEditor(macroId): try encoder.encodeValue(["OpenMacroEditor": ["macro_id": macroId]])
            case .macroSetName(let value): try encoder.encodeValue(["MacroSetName": value])
            case .macroSetDraftKeyInput(let value): try encoder.encodeValue(["MacroSetDraftKeyInput": value])
            case .macroSetDraftDelayMs(let value): try encoder.encodeValue(["MacroSetDraftDelayMs": value])
            case .macroAppendEvent(let value): try encoder.encodeValue(["MacroAppendEvent": value])
            case let .macroAddTapKey(key, delayMs):
                var fields = encoder.fields(for: "MacroAddTapKey")
                try fields.encode(key, forKey: .key)
                try fields.encode(delayMs, forKey: .delay_ms)
            case .macroRemoveStep(let value): try encoder.encodeValue(["MacroRemoveStep": value])
            case let .macroMoveStep(from, to):
                var fields = encoder.fields(for: "MacroMoveStep")
                try fields.encode(from, forKey: .from)
                try fields.encode(to, forKey: .to)
            case .macroClearSteps: try encoder.encodeValue("MacroClearSteps")
            case let .macroSave(bindToSelectedSlot):
                try encoder.encodeValue(["MacroSave": ["bind_to_selected_slot": bindToSelectedSlot]])
            case let .macroBindExisting(macroId): try encoder.encodeValue(["MacroBindExisting": ["macro_id": macroId]])
            case let .macroDelete(macroId): try encoder.encodeValue(["MacroDelete": ["macro_id": macroId]])
            case .openLightingEditor: try encoder.encodeValue("OpenLightingEditor")
            case .lightingSetApplyToAllLayers(let value):
                try encoder.encodeValue(["LightingSetApplyToAllLayers": value])
            case .lightingAddDefault: try encoder.encodeValue("LightingAddDefault")
            case let .lightingEditEffect(zone, effect, allLayers):
                var fields = encoder.fields(for: "LightingEditEffect")
                try fields.encode(zone, forKey: .zone)
                try fields.encode(effect, forKey: .effect)
                try fields.encode(allLayers, forKey: .all_layers)
            case let .lightingEditBrightness(zone, brightnessPercent, allLayers):
                var fields = encoder.fields(for: "LightingEditBrightness")
                try fields.encode(zone, forKey: .zone)
                try fields.encode(brightnessPercent, forKey: .brightness_percent)
                try fields.encode(allLayers, forKey: .all_layers)
            case let .lightingEditSpeed(zone, speedPercent, allLayers):
                var fields = encoder.fields(for: "LightingEditSpeed")
                try fields.encode(zone, forKey: .zone)
                try fields.encode(speedPercent, forKey: .speed_percent)
                try fields.encode(allLayers, forKey: .all_layers)
            case let .lightingEditMagic(zone, magicPercent, allLayers):
                var fields = encoder.fields(for: "LightingEditMagic")
                try fields.encode(zone, forKey: .zone)
                try fields.encode(magicPercent, forKey: .magic_percent)
                try fields.encode(allLayers, forKey: .all_layers)
            case let .lightingEditColorHex(zone, colorHex, allLayers):
                var fields = encoder.fields(for: "LightingEditColorHex")
                try fields.encode(zone, forKey: .zone)
                try fields.encode(colorHex, forKey: .color_hex)
                try fields.encode(allLayers, forKey: .all_layers)
            case .lightingResetLayer: try encoder.encodeValue("LightingResetLayer")
            case .lightingBeginPreview: try encoder.encodeValue("LightingBeginPreview")
            case .lightingEndPreview: try encoder.encodeValue("LightingEndPreview")
            case let .openMultiEditor(multiId): try encoder.encodeValue(["OpenMultiEditor": ["multi_id": multiId]])
            case .multiSetName(let value): try encoder.encodeValue(["MultiSetName": value])
            case .multiSetTermMs(let value): try encoder.encodeValue(["MultiSetTermMs": value])
            case let .multiSetBranch(branch, target):
                var fields = encoder.fields(for: "MultiSetBranch")
                try fields.encode(branch, forKey: .branch)
                try fields.encode(target, forKey: .target)
            case let .multiSave(bindToSelectedSlot):
                try encoder.encodeValue(["MultiSave": ["bind_to_selected_slot": bindToSelectedSlot]])
            case let .multiBindExisting(multiId): try encoder.encodeValue(["MultiBindExisting": ["multi_id": multiId]])
            case let .multiDelete(multiId): try encoder.encodeValue(["MultiDelete": ["multi_id": multiId]])
            case .applyCancelPreview: try encoder.encodeValue("ApplyCancelPreview")
            }
        }
    }
}

extension CoreCommand {
    public enum Radial: Encodable, Sendable {
        case cancelEscape
        case selectSector(UInt8)
        case confirmSelected

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .cancelEscape: try encoder.encodeValue("CancelEscape")
            case .selectSector(let value): try encoder.encodeValue(["SelectSector": value])
            case .confirmSelected: try encoder.encodeValue("ConfirmSelected")
            }
        }
    }
}

extension CoreCommand {
    public enum Overlay: Encodable, Sendable {
        case closeCheatSheet
        case toggleCheatSheet
        case dismissModelEffortHud

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .closeCheatSheet: try encoder.encodeValue("CloseCheatSheet")
            case .toggleCheatSheet: try encoder.encodeValue("ToggleCheatSheet")
            case .dismissModelEffortHud: try encoder.encodeValue("DismissModelEffortHud")
            }
        }
    }

    public static func setUnifiedInboxMode(enabled: Bool) -> CoreCommand {
        .sessionStrip(.setUnifiedInboxMode(enabled))
    }

    public static func setIntentBoundAgent(agent: String?) -> CoreCommand {
        .sessionStrip(.setIntentBoundAgent(agent))
    }

    public static var dismissModelEffortHud: CoreCommand {
        .overlay(.dismissModelEffortHud)
    }
}

extension CoreCommand {
    public enum StatusMenu: Encodable, Sendable {
        case activateFavoriteSlot(UInt8)
        case pinFavoriteSlot(slot: UInt8, profileId: String)
        case selectProfile(String)
        case selectCandidateDevice(selector: String)
        case setProfileLocked(Bool)
        case setHostExecutionEnabled(Bool)
        case openAccessibilitySettings
        case retryHostCleanup
        case setRadialMenuEnabled(Bool)
        case setRadialConfirmMode(RadialConfirmMode)
        case applyRadialPreset(RadialPresetKind)
        case toggleCheatSheet
        case stagePresetImportBytes([UInt8])
        case confirmStagedPresetImport
        case cancelStagedPresetImport
        case requestPresetExport(PresetExportScope)
        case confirmPresetExport
        case cancelPresetExport
        case openMainWorkbenchWindow

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .activateFavoriteSlot(let value): try encoder.encodeValue(["ActivateFavoriteSlot": value])
            case let .pinFavoriteSlot(slot, profileId):
                var fields = encoder.fields(for: "PinFavoriteSlot")
                try fields.encode(slot, forKey: .slot)
                try fields.encode(profileId, forKey: .profile_id)
            case .selectProfile(let value): try encoder.encodeValue(["SelectProfile": value])
            case let .selectCandidateDevice(selector):
                try encoder.encodeValue(["SelectCandidateDevice": ["selector": selector]])
            case .setProfileLocked(let value): try encoder.encodeValue(["SetProfileLocked": value])
            case .setHostExecutionEnabled(let value): try encoder.encodeValue(["SetHostExecutionEnabled": value])
            case .openAccessibilitySettings: try encoder.encodeValue("OpenAccessibilitySettings")
            case .retryHostCleanup: try encoder.encodeValue("RetryHostCleanup")
            case .setRadialMenuEnabled(let value): try encoder.encodeValue(["SetRadialMenuEnabled": value])
            case .setRadialConfirmMode(let value): try encoder.encodeValue(["SetRadialConfirmMode": value])
            case .applyRadialPreset(let value): try encoder.encodeValue(["ApplyRadialPreset": value])
            case .toggleCheatSheet: try encoder.encodeValue("ToggleCheatSheet")
            case .stagePresetImportBytes(let value): try encoder.encodeValue(["StagePresetImportBytes": value])
            case .confirmStagedPresetImport: try encoder.encodeValue("ConfirmStagedPresetImport")
            case .cancelStagedPresetImport: try encoder.encodeValue("CancelStagedPresetImport")
            case .requestPresetExport(let value): try encoder.encodeValue(["RequestPresetExport": value])
            case .confirmPresetExport: try encoder.encodeValue("ConfirmPresetExport")
            case .cancelPresetExport: try encoder.encodeValue("CancelPresetExport")
            case .openMainWorkbenchWindow: try encoder.encodeValue("OpenMainWorkbenchWindow")
            }
        }
    }
}

extension CoreCommand {
    public enum Device: Encodable, Sendable {
        case readIdentity
        case readSnapshot
        case exportDiagnostics
        case openReconnectComparison
        case confirmComparisonIdentity
        case resolveComparison(Choice)
        case openApplyPreparation
        case prepareApplyBackup
        case takePreparedCandidate
        case cancelApplyPreview
        case simulateKeyPress(bindingId: String)

        public func encode(to encoder: Encoder) throws {
            switch self {
            case .readIdentity: try encoder.encodeValue("ReadIdentity")
            case .readSnapshot: try encoder.encodeValue("ReadSnapshot")
            case .exportDiagnostics: try encoder.encodeValue("ExportDiagnostics")
            case .openReconnectComparison: try encoder.encodeValue("OpenReconnectComparison")
            case .confirmComparisonIdentity: try encoder.encodeValue("ConfirmComparisonIdentity")
            case .resolveComparison(let value): try encoder.encodeValue(["ResolveComparison": value])
            case .openApplyPreparation: try encoder.encodeValue("OpenApplyPreparation")
            case .prepareApplyBackup: try encoder.encodeValue("PrepareApplyBackup")
            case .takePreparedCandidate: try encoder.encodeValue("TakePreparedCandidate")
            case .cancelApplyPreview: try encoder.encodeValue("CancelApplyPreview")
            case let .simulateKeyPress(bindingId):
                try encoder.encodeValue(["SimulateKeyPress": ["binding_id": bindingId]])
            }
        }
    }
}

extension CoreCommand {
    public enum Profile: Encodable, Sendable {
        case create(name: String)
        case rename(profileId: String, name: String)
        case duplicate(profileId: String, name: String)
        case moveUp(profileId: String)
        case moveDown(profileId: String)
        case delete(profileId: String)
        case installCodingAgentPresets

        public func encode(to encoder: Encoder) throws {
            switch self {
            case let .create(name): try encoder.encodeValue(["Create": ["name": name]])
            case let .rename(profileId, name):
                var fields = encoder.fields(for: "Rename")
                try fields.encode(profileId, forKey: .profile_id)
                try fields.encode(name, forKey: .name)
            case let .duplicate(profileId, name):
                var fields = encoder.fields(for: "Duplicate")
                try fields.encode(profileId, forKey: .profile_id)
                try fields.encode(name, forKey: .name)
            case let .moveUp(profileId): try encoder.encodeValue(["MoveUp": ["profile_id": profileId]])
            case let .moveDown(profileId): try encoder.encodeValue(["MoveDown": ["profile_id": profileId]])
            case let .delete(profileId): try encoder.encodeValue(["Delete": ["profile_id": profileId]])
            case .installCodingAgentPresets: try encoder.encodeValue("InstallCodingAgentPresets")
            }
        }
    }
}

extension CoreCommand {
    public enum Backup: Encodable, Sendable {
        case exportPreset(profileId: String?, layerId: String?)
        case returnToHostDocument

        public func encode(to encoder: Encoder) throws {
            switch self {
            case let .exportPreset(profileId, layerId):
                var fields = encoder.fields(for: "ExportPreset")
                try fields.encode(profileId, forKey: .profile_id)
                try fields.encode(layerId, forKey: .layer_id)
            case .returnToHostDocument: try encoder.encodeValue("ReturnToHostDocument")
            }
        }
    }
}

extension CoreCommand {
    public enum MultiBranchTarget: Encodable, Sendable {
        case action(actionId: String)
        case macro(actionId: String)

        public func encode(to encoder: Encoder) throws {
            switch self {
            case let .action(actionId): try encoder.encodeValue(["Action": ["action_id": actionId]])
            case let .macro(actionId): try encoder.encodeValue(["Macro": ["action_id": actionId]])
            }
        }
    }
}

extension CoreCommand {
    public enum NavigationPlace: Encodable, Sendable {
        case app(bundleId: String)
        case session(adapter: String, session: String)
        case antigravity(conversationId: String, workspacePath: String)
        case dsh(sessionId: String, workspaceId: String, hostId: String)
        case codex(threadId: String, hostId: String, workspacePath: String)

        public func encode(to encoder: Encoder) throws {
            var fields = encoder.container(keyedBy: Field.self)
            switch self {
            case let .app(bundleId):
                try fields.encode("app", forKey: .kind)
                try fields.encode(bundleId, forKey: .bundle_id)
            case let .session(adapter, session):
                try fields.encode("session", forKey: .kind)
                try fields.encode(adapter, forKey: .adapter)
                try fields.encode(session, forKey: .session)
            case let .antigravity(conversationId, workspacePath):
                try fields.encode("antigravity", forKey: .kind)
                try fields.encode(conversationId, forKey: .conversation_id)
                try fields.encode(workspacePath, forKey: .workspace_path)
            case let .dsh(sessionId, workspaceId, hostId):
                try fields.encode("dsh", forKey: .kind)
                try fields.encode(sessionId, forKey: .session_id)
                try fields.encode(workspaceId, forKey: .workspace_id)
                try fields.encode(hostId, forKey: .host_id)
            case let .codex(threadId, hostId, workspacePath):
                try fields.encode("codex", forKey: .kind)
                try fields.encode(threadId, forKey: .thread_id)
                try fields.encode(hostId, forKey: .host_id)
                try fields.encode(workspacePath, forKey: .workspace_path)
            }
        }
    }
}

extension CoreCommand {
    public enum MacroEvent: Encodable, Sendable {
        case press(key: String)
        case release(key: String)
        case delay(ms: UInt32)

        public func encode(to encoder: Encoder) throws {
            var fields = encoder.container(keyedBy: Field.self)
            switch self {
            case let .press(key):
                try fields.encode("press", forKey: .type)
                try fields.encode(key, forKey: .key)
            case let .release(key):
                try fields.encode("release", forKey: .type)
                try fields.encode(key, forKey: .key)
            case let .delay(ms):
                try fields.encode("delay", forKey: .type)
                try fields.encode(ms, forKey: .ms)
            }
        }
    }
}

extension CoreCommand {
    public enum AmbientColorPreset: String, Encodable, Sendable {
        case pureWhite = "PureWhite"
        case emeraldGreen = "EmeraldGreen"
        case oceanBlue = "OceanBlue"
        case cyanTeal = "CyanTeal"
        case amberGold = "AmberGold"
    }

    public enum BoardLayer: Int, Encodable, Sendable {
        case one = 1, two, three, four, five, six
    }

    public enum BottomRowLayout: String, Encodable, Sendable {
        case split
        case merged
    }

    public enum Choice: String, Encodable, Sendable {
        case merge = "Merge"
        case keepLocal = "KeepLocal"
        case useDevice = "UseDevice"
        case cancel = "Cancel"
    }

    public enum ControlSurfaceId: String, Encodable, Sendable {
        case encoderCcw = "EncoderCcw"
        case encoderCw = "EncoderCw"
        case encoderPress = "EncoderPress"
        case joystick = "Joystick"
        case key0 = "Key0"
        case key1 = "Key1"
        case key2 = "Key2"
        case key3 = "Key3"
        case key4 = "Key4"
        case key5 = "Key5"
        case key6 = "Key6"
        case key7 = "Key7"
        case key8 = "Key8"
        case key9 = "Key9"
        case key10 = "Key10"
        case key11 = "Key11"
        case key12 = "Key12"
        case encoderHold = "EncoderHold"
    }

    public enum Effect: String, Encodable, Sendable {
        case off
        case solid
        case snake
        case rainbow
        case breath
        case gradient
    }

    public enum FirmwareChannel: String, Encodable, Sendable {
        case stable
        case prerelease
    }

    public enum FourAppAgentPhase: String, Encodable, Sendable {
        case idle
        case thinking
        case awaitingInput = "awaiting_input"
        case completed
        case error
        case backgroundActive = "background_active"
    }

    public enum InspectorDrawer: String, Encodable, Sendable {
        case keycapCatalog = "KeycapCatalog"
        case moreActions = "MoreActions"
        case macroLibrary = "MacroLibrary"
        case layerAndLighting = "LayerAndLighting"
    }

    public enum JoystickControlMode: String, Encodable, Sendable {
        case source
        case logicalSectors = "logical_sectors"
        case mouse
        case scroll
    }

    public enum JoystickDirection8: String, Encodable, Sendable {
        case north = "North"
        case northEast = "NorthEast"
        case east = "East"
        case southEast = "SouthEast"
        case south = "South"
        case southWest = "SouthWest"
        case west = "West"
        case northWest = "NorthWest"
    }

    public enum KeycapRole: String, Encodable, Sendable {
        case taskKey = "TaskKey"
        case actionKey = "ActionKey"
    }

    public enum KnobJoystickPreset: String, Encodable, Sendable {
        case modelSelectionAndMouse = "ModelSelectionAndMouse"
        case cycleWorkingAndBlueDot = "CycleWorkingAndBlueDot"
        case dualScrollProjectsAndChat = "DualScrollProjectsAndChat"
        case codexScrollChatAndBottom = "CodexScrollChatAndBottom"
        case codexReasoningEffortAndSpeed = "CodexReasoningEffortAndSpeed"
        case mousePointerAndScroll = "MousePointerAndScroll"
    }

    public enum LightingBrightnessPreset: String, Encodable, Sendable {
        case soft = "Soft"
        case standard = "Standard"
        case bright = "Bright"
    }

    public enum LightingTimeoutPreset: String, Encodable, Sendable {
        case oneMinute = "OneMinute"
        case threeMinutes = "ThreeMinutes"
        case fiveMinutes = "FiveMinutes"
        case never = "Never"
    }

    public enum MultiBranchKind: String, Encodable, Sendable {
        case tap = "Tap"
        case doubleTap = "DoubleTap"
        case hold = "Hold"
        case tapHold = "TapHold"
    }

    public enum PresetExportScope: String, Encodable, Sendable {
        case document = "Document"
        case profile = "Profile"
        case layer = "Layer"
    }

    public enum RadialConfirmMode: String, Encodable, Sendable {
        case encoderPress = "encoder_press"
        case springBack = "spring_back"
    }

    public enum RadialPresetKind: String, Encodable, Sendable {
        case defaultAppLauncher = "DefaultAppLauncher"
        case paseoEngineering = "PaseoEngineering"
        case fourAppEngineering = "FourAppEngineering"
    }

    public enum RadialSlotKind: String, Encodable, Sendable {
        case cheatSheet = "cheat_sheet"
        case openApp = "open_app"
        case prompt
        case submit
        case stop
        case navigateBack = "navigate_back"
        case navigateForward = "navigate_forward"
    }

    public enum ShortcutModifier: String, Encodable, Sendable {
        case command = "Command"
        case shift = "Shift"
        case option = "Option"
        case control = "Control"
    }

    public enum Zone: String, Encodable, Sendable {
        case backlight = "Backlight"
        case underglow = "Underglow"
    }

    public struct RadialSlotConfig: Encodable, Sendable {
        public var kind: RadialSlotKind
        public var label: String
        public var text: String?
        public var bundleId: String?
        public var adapter: String?
        public var submit: Bool
        public var symbol: String?
        public var colorHex: String?

        public init(kind: RadialSlotKind, label: String, submit: Bool = false) {
            self.kind = kind
            self.label = label
            self.submit = submit
        }

        public func encode(to encoder: Encoder) throws {
            var fields = encoder.container(keyedBy: CodingKeys.self)
            try fields.encode(kind, forKey: .kind)
            try fields.encode(label, forKey: .label)
            try fields.encode(text, forKey: .text)
            try fields.encode(bundleId, forKey: .bundleId)
            try fields.encode(adapter, forKey: .adapter)
            try fields.encode(submit, forKey: .submit)
            try fields.encode(symbol, forKey: .symbol)
            try fields.encode(colorHex, forKey: .colorHex)
        }

        private enum CodingKeys: String, CodingKey {
            case kind, label, text, adapter, submit, symbol
            case bundleId = "bundle_id"
            case colorHex = "color_hex"
        }
    }
}

private enum Field: CodingKey {
    case action_id
    case adapter
    case all_layers
    case auto_sleep
    case bind_default_action
    case branch
    case brightness
    case brightness_percent
    case bundle_id
    case color_hex
    case config
    case conversation_id
    case delay_ms
    case effect
    case favorite
    case from
    case host_id
    case host_sleep
    case key
    case keycap
    case kind
    case layer
    case layer_id
    case magic_percent
    case max_speed
    case modifiers
    case move_delta
    case ms
    case name
    case profile_id
    case sa
    case sector
    case session
    case session_id
    case sleep_after_min
    case slot
    case speed
    case speed_percent
    case stick_scroll
    case stick_speed
    case submit_on_paste
    case target
    case text
    case thread_id
    case to
    case type
    case wheel_delta
    case wheel_max_speed
    case workspace_id
    case workspace_path
    case x_milli_px
    case y_milli_px
    case zone
}

private struct Variant: CodingKey {
    let stringValue: String
    var intValue: Int? { nil }
    init(stringValue: String) { self.stringValue = stringValue }
    init?(intValue: Int) { nil }
}

private extension Encoder {
    func encodeValue<T: Encodable>(_ value: T) throws {
        var container = singleValueContainer()
        try container.encode(value)
    }

    func fields(for variant: String) -> KeyedEncodingContainer<Field> {
        var container = self.container(keyedBy: Variant.self)
        return container.nestedContainer(keyedBy: Field.self, forKey: Variant(stringValue: variant))
    }
}
