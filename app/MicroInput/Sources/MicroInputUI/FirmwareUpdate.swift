import AppKit

public struct FirmwarePortModel: Equatable, Identifiable {
    public var id: String { path }
    public let path: String
    public let product: String
    public let label: String

    public init(path: String, product: String = "USB 设备", label: String? = nil) {
        self.path = path
        self.product = product
        self.label = label ?? "\(product) · \(path)"
    }
}

extension FirmwarePortModel: Decodable {
    private enum CodingKeys: String, CodingKey { case path, product, manufacturer }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.init(
            path: try c.decode(String.self, forKey: .path),
            product: c.lossyOpt(.product) ?? c.lossy(.manufacturer, "USB 设备")
        )
    }
}

public struct FirmwareSliceModel: Equatable, Decodable {
    public var channel = "stable"
    public var currentVersion: String?
    public var releaseTag: String?
    public var releaseNotes = ""
    public var versionStatus = ""
    public var prerelease = false
    public var phase = "idle"
    public var message = "检查 Creator Micro 2 官方稳定版固件"
    public var busy = false
    public var downloaded = false
    public var digestVerified = false
    public var deviceReserved = false
    public var ports: [FirmwarePortModel] = []
    public var selectedPort: String?
    public var progress: Double?
    public var backupPath: String?

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        channel = c.lossy(.channel, "stable"); currentVersion = c.lossyOpt(.currentVersion)
        versionStatus = c.lossy(.versionStatus, ""); phase = c.lossy(.phase, "idle")
        message = c.lossy(.message, message); busy = c.lossy(.busy, false)
        downloaded = c.lossy(.downloaded, false); digestVerified = c.lossy(.digestVerified, false)
        deviceReserved = c.lossy(.deviceReserved, false); selectedPort = c.lossyOpt(.selectedPort)
        backupPath = c.lossyOpt(.backupPath)
        progress = (c.lossyOpt(.progress) as Double?).flatMap { $0.isFinite ? $0 : nil }
        if let release = try? c.nestedContainer(keyedBy: ReleaseKeys.self, forKey: .release) {
            releaseTag = release.lossyOpt(.tag)
            releaseNotes = release.lossy(.notes, "")
            prerelease = release.lossy(.prerelease, false)
        }
        ports = c.lossyArray(.ports)
    }

    private enum ReleaseKeys: String, CodingKey { case tag, notes, prerelease }

    private enum CodingKeys: String, CodingKey {
        case channel, currentVersion = "current_version", versionStatus = "version_status", phase
        case message, selectedPort = "selected_port", backupPath = "backup_path", busy, downloaded
        case digestVerified = "digest_verified", deviceReserved = "device_reserved", release, ports
        case progress
    }

    public init(json: [String: Any]) {
        self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self()
    }

    public var canCheck: Bool { !busy && !deviceReserved }
    public var canDownload: Bool { canCheck && releaseTag != nil }
    public var canPrepare: Bool { !busy && !deviceReserved && downloaded && digestVerified }
    public var canInstall: Bool {
        !busy && deviceReserved && downloaded && digestVerified && selectedPort != nil
            && ports.contains { $0.path == selectedPort }
    }
    public var preventsTermination: Bool { busy && deviceReserved }
    public var currentVersionLabel: String { currentVersionLabel(.zhHans) }
    public func currentVersionLabel(_ locale: ResolvedLocale) -> String {
        currentVersion ?? L10n.tr("未知（尚未从设备读取）", locale)
    }
}

final class FirmwareUpdateSettingsSection: FormStack {
    private enum Confirmation: String, Identifiable {
        case prepare
        case install

        var id: String { rawValue }

        func title(_ locale: ResolvedLocale) -> String {
            L10n.tr(self == .prepare ? "准备更新设备固件？" : "确认安装到所选 Creator Micro 2？", locale)
        }

        func actionTitle(_ locale: ResolvedLocale) -> String {
            L10n.tr(self == .prepare ? "暂停控制并准备" : "确认设备并安装", locale)
        }
    }

    init(
        model: FirmwareSliceModel,
        locale: ResolvedLocale = .zhHans,
        onConnectKeyboard: (() -> Void)? = nil,
        send: @escaping (CoreCommand.Firmware) -> Void
    ) {

        super.init()
        identified(AccessibilityID.firmwareSection)
        func tr(_ text: String) -> String { L10n.tr(text, locale) }
        func checkFirmware(_ rawChannel: String) {
            guard let channel = CoreCommand.FirmwareChannel(rawValue: rawChannel) else { return }
            send(.check(channel: channel))
        }
        func confirm(_ kind: Confirmation) {
            let alert = NSAlert()
            alert.messageText = kind.title(locale)
            if kind == .prepare {
                alert.informativeText = tr("Micro Input 将暂停宿主按键映射并请求键盘进入引导模式，键盘会暂时停止工作。下载的固件不会在此步骤写入。")
            } else if locale == .en {
                let port = model.selectedPort ?? "none"
                let tag = model.releaseTag ?? "firmware"
                let tail =
                    model.prerelease
                    ? "Prerelease compatibility with the current config protocol has not been verified."
                    : "Verify the running firmware version and keymap after reboot."
                alert.informativeText =
                    "Confirm serial port \(port) belongs to your Creator Micro 2. A full Flash backup will be saved before installing \(tag). Interrupted writes may require recovery. \(tail)"
            } else {
                alert.informativeText =
                    "请确认串口 \(model.selectedPort ?? "未选择") 属于你的 Creator Micro 2。将先保存完整 Flash 备份，再安装 \(model.releaseTag ?? "固件")。写入中断可能需要恢复，备份不代表已验证恢复成功。\(model.prerelease ? "预发布固件与当前配置协议的兼容性尚未验证。" : "更新后仍需核对运行版本和原键位。")"
            }
            alert.addButton(withTitle: tr("取消"))
            alert.addButton(withTitle: kind.actionTitle(locale))
            guard alert.runModal() == .alertSecondButtonReturn else { return }
            if kind == .prepare, model.canPrepare { send(.prepareDevice) }
            if kind == .install, model.canInstall { send(.install) }
        }
        addSubview(sectionTitle(tr("设备固件")))
        addSubview(
            settingsCard {
                settingsRow(
                    "Creator Micro 2",
                    subtitle: (locale == .en ? "Current firmware: " : "当前固件：") + model.currentVersionLabel(locale),
                    showsDivider: true
                ) {
                    let controls = row([])
                    if !model.deviceReserved && model.currentVersion == nil, let onConnectKeyboard {
                        controls.addSubview(
                            ActionButton(tr("连接有线键盘"), AccessibilityID.firmwareConnect, action: onConnectKeyboard))
                    }
                    controls.addSubview(
                        ActionButton(tr("检查固件更新"), AccessibilityID.firmwareCheck, enabled: model.canCheck) {
                            checkFirmware(model.channel)
                        })
                    return controls
                }
                settingsRow(
                    tr("更新通道"), subtitle: tr(model.channel == "prerelease" ? "预发布固件与现有键位和配置协议的兼容性尚未验证。" : "只检查官方稳定版。"),
                    showsDivider: true
                ) {
                    let picker = SelectDropdown(
                        options: [
                            SelectOption(value: "stable", title: tr("稳定版")),
                            SelectOption(value: "prerelease", title: tr("预发布版")),
                        ], selection: model.channel, onSelect: checkFirmware)
                    picker.isEnabled = model.canCheck
                    return picker.identified(AccessibilityID.firmwareChannel)
                }
                if !model.versionStatus.isEmpty {
                    settingsRow(tr("版本比较"), subtitle: model.versionStatus, showsDivider: true)
                }
                if let tag = model.releaseTag {
                    settingsRow(
                        locale == .en ? "Available release: \(tag)" : "可下载版本：\(tag)",
                        subtitle: tr(
                            model.downloaded
                                ? (model.digestVerified ? "下载完成，官方 SHA-256 摘要核对通过。" : "官方未提供摘要；可下载查看，不能自动安装。")
                                : "从 Work Louder 官方 GitHub 发布下载。"), showsDivider: true
                    ) {
                        ActionButton(
                            tr(model.downloaded ? "重新下载" : "下载并校验"), AccessibilityID.firmwareDownload,
                            enabled: model.canDownload
                        ) { send(.download) }
                    }
                    if !model.releaseNotes.isEmpty {
                        DisclosureSection(tr("发行说明"), id: AccessibilityID.firmwareReleaseNotes) {
                            caption(model.releaseNotes).insetBy(12)
                        }
                    }
                }
                settingsRow(
                    tr("准备设备"),
                    subtitle: tr(model.deviceReserved ? "按键映射已暂停。选择这把键盘对应的引导模式串口。" : "会暂停按键映射并请求进入引导模式，键盘暂时不可用。"),
                    showsDivider: true
                ) {
                    ActionButton(tr("准备更新"), AccessibilityID.firmwarePrepare, enabled: model.canPrepare) {
                        confirm(.prepare)
                    }
                }
                if model.deviceReserved {
                    settingsRow(
                        tr("引导模式设备"), subtitle: tr("Espressif 名称不能确认键盘型号。请确认所选串口属于这把 Creator Micro 2。"),
                        showsDivider: true
                    ) {
                        let picker = SelectDropdown(
                            options: model.ports.map {
                                SelectOption(value: $0.path, title: "\(tr($0.product)) · \($0.path)")
                            }, selection: model.selectedPort ?? "", overrideLabel: model.selectedPort ?? tr("请选择设备串口")
                        ) { send(.selectPort(path: $0)) }
                        picker.isEnabled = !model.busy && !model.ports.isEmpty
                        return FormStack([
                            picker.identified(AccessibilityID.firmwarePort),
                            ActionButton(tr("查找串口"), AccessibilityID.firmwareScan, enabled: !model.busy) {
                                send(.scanPorts)
                            },
                        ])
                    }
                    settingsRow(tr("安装固件"), subtitle: tr("先保存完整 Flash 备份，再写入并校验。期间请勿断开 USB 或退出应用。"), showsDivider: true)
                    {
                        ActionButton(tr("安装固件…"), AccessibilityID.firmwareInstall, enabled: model.canInstall) {
                            confirm(.install)
                        }
                    }
                }
                settingsRow(tr(model.phase == "flash_verified" ? "写入校验通过" : "更新状态"), subtitle: tr(model.message)) {
                    guard model.busy else { return nil }
                    let progress = NSProgressIndicator()
                    progress.isIndeterminate = model.progress == nil
                    progress.maxValue = 1
                    progress.doubleValue = model.progress ?? 0
                    if progress.isIndeterminate { progress.startAnimation(nil) }
                    return progress
                }
                if model.backupPath != nil || model.deviceReserved {
                    settingsRow(tr("结束与备份"), subtitle: tr("完成后需重新连接并核对运行版本与原键位；写入校验不代表运行验收。")) {
                        let controls = row([])
                        if let path = model.backupPath {
                            controls.addSubview(
                                ActionButton(tr("显示备份"), AccessibilityID.firmwareRevealBackup) {
                                    NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
                                })
                        }
                        if model.deviceReserved {
                            controls.addSubview(
                                ActionButton(tr("结束更新"), AccessibilityID.firmwareFinish, enabled: !model.busy) {
                                    send(.finish)
                                })
                        }
                        return controls
                    }
                }
            })
    }
}

public struct V070MouseConfigModel: Equatable, Decodable {
    public var preset = "standard"
    public var delayMs = 70, intervalMs = 14, moveDelta = 14, maxSpeed = 22, timeToMax = 22
    public var wheelDelayMs = 70, wheelIntervalMs = 55, wheelDelta = 2, wheelMaxSpeed = 14, wheelTimeToMax = 28
    public var stickSpeed = 24, stickRegulator = 10, stickScroll = 25
    public var deadzone = 0.15

    private enum CodingKeys: String, CodingKey {
        case preset, delayMs = "delay_ms", intervalMs = "interval_ms", moveDelta = "move_delta"
        case maxSpeed = "max_speed", timeToMax = "time_to_max", wheelDelayMs = "wheel_delay_ms"
        case wheelIntervalMs = "wheel_interval_ms", wheelDelta = "wheel_delta"
        case wheelMaxSpeed = "wheel_max_speed", wheelTimeToMax = "wheel_time_to_max"
        case stickSpeed = "stick_speed", stickRegulator = "stick_regulator"
        case stickScroll = "stick_scroll", deadzone
    }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        preset = c.lossy(.preset, preset)
        delayMs = c.lossy(.delayMs, delayMs); intervalMs = c.lossy(.intervalMs, intervalMs)
        moveDelta = c.lossy(.moveDelta, moveDelta); maxSpeed = c.lossy(.maxSpeed, maxSpeed); timeToMax = c.lossy(.timeToMax, timeToMax)
        wheelDelayMs = c.lossy(.wheelDelayMs, wheelDelayMs); wheelIntervalMs = c.lossy(.wheelIntervalMs, wheelIntervalMs)
        wheelDelta = c.lossy(.wheelDelta, wheelDelta); wheelMaxSpeed = c.lossy(.wheelMaxSpeed, wheelMaxSpeed); wheelTimeToMax = c.lossy(.wheelTimeToMax, wheelTimeToMax)
        stickSpeed = c.lossy(.stickSpeed, stickSpeed); stickRegulator = c.lossy(.stickRegulator, stickRegulator); stickScroll = c.lossy(.stickScroll, stickScroll)
        if let dz: Double = c.lossyOpt(.deadzone), dz.isFinite { deadzone = dz }
    }
    public init(json: [String: Any]) { self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self() }
}

public struct V070PmConfigModel: Equatable, Decodable {
    public var autoSleep = true, hostSleep = true
    public var sleepAfterMin = 15

    private enum CodingKeys: String, CodingKey {
        case autoSleep = "auto_sleep", hostSleep = "host_sleep", sleepAfterMin = "sleep_after_min"
    }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        autoSleep = c.lossy(.autoSleep, autoSleep); hostSleep = c.lossy(.hostSleep, hostSleep)
        sleepAfterMin = c.lossy(.sleepAfterMin, sleepAfterMin)
    }
    public init(json: [String: Any]) { self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self() }
}

public struct V070PmHoldModel: Equatable, Identifiable, Decodable {
    public var id: String { "\(owner):\(floor):\(ageMs)" }
    public var owner = "", floor = ""
    public var ageMs = 0

    private enum CodingKeys: String, CodingKey {
        case owner, floor, ageMs = "age_ms"
    }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        owner = c.lossy(.owner, ""); floor = c.lossy(.floor, ""); ageMs = c.lossy(.ageMs, 0)
    }
    public init(json: [String: Any]) { self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self() }
}

public struct V070PmStateModel: Equatable, Decodable {
    public var state = "", floor = "", baseFloor = ""
    public var linePowered = false, autoSleep = false, usbHostHold = false
    public var sleepAfterS = 0, idleS = 0, standbyS = 0, creditS = 0
    public var holds: [V070PmHoldModel] = []

    private enum CodingKeys: String, CodingKey {
        case state, floor, baseFloor = "base_floor", linePowered = "line_powered"
        case autoSleep = "auto_sleep", usbHostHold = "usb_host_hold", sleepAfterS = "sleep_after_s"
        case idleS = "idle_s", standbyS = "standby_s", creditS = "credit_s", holds
    }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        state = c.lossy(.state, ""); floor = c.lossy(.floor, ""); baseFloor = c.lossy(.baseFloor, "")
        linePowered = c.lossy(.linePowered, false); autoSleep = c.lossy(.autoSleep, false); usbHostHold = c.lossy(.usbHostHold, false)
        sleepAfterS = c.lossy(.sleepAfterS, 0); idleS = c.lossy(.idleS, 0); standbyS = c.lossy(.standbyS, 0); creditS = c.lossy(.creditS, 0)
        holds = c.lossyArray(.holds)
    }
    public init(json: [String: Any]) { self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self() }
}

public struct V070DeviceNameModel: Equatable, Decodable {
    public var name = "", factoryName = ""
    public var maxLength = 15

    private enum CodingKeys: String, CodingKey {
        case name, factoryName = "factory_name", maxLength = "max_length"
    }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = c.lossy(.name, ""); factoryName = c.lossy(.factoryName, ""); maxLength = c.lossy(.maxLength, 15)
    }
    public init(json: [String: Any]) { self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self() }
}

public struct V070SaRgbModel: Equatable, Decodable {
    public var sa: Int?
    public var colorHex = "#FFFFFF"
    public var brightness = 1.0, speed = 0.5
    public var effect = 1

    private enum CodingKeys: String, CodingKey {
        case sa, colorHex = "color_hex", brightness, speed, effect
    }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        sa = c.lossyOpt(.sa); colorHex = c.lossy(.colorHex, "#FFFFFF")
        if let b: Double = c.lossyOpt(.brightness), b.isFinite { brightness = b }
        if let s: Double = c.lossyOpt(.speed), s.isFinite { speed = s }
        effect = c.lossy(.effect, 1)
    }
    public init(json: [String: Any]) { self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self() }
}

public struct V070HardwareSliceModel: Equatable, Decodable {
    public var supported = false, busy = false, synced = false
    public var activeProfile: Int?, activeLayer: Int?, activeJoystickMode: String?, batteryPercent: Int?, isCharging: Bool?
    public var hostSleepStatus = "awake"
    public var statusMessage = "需连接 0.7.0-rc.16+ 独占固件设备"
    public var lastError: String?
    public var autoLayerSyncEnabled = false
    public var sessionSaRgbSyncEnabled = false
    public var preferredDeviceSerial: String?
    var connectedSelector: String?
    public var mouse = V070MouseConfigModel()
    public var pmConfig = V070PmConfigModel()
    public var pmState = V070PmStateModel()
    public var deviceName = V070DeviceNameModel()
    public var saRgb = V070SaRgbModel()

    func sharesDrafts(with other: Self) -> Bool {
        preferredDeviceSerial == other.preferredDeviceSerial && connectedSelector == other.connectedSelector
            && supported == other.supported
    }

    private enum CodingKeys: String, CodingKey {
        case supported, busy, synced, activeProfile = "active_profile", activeLayer = "active_layer"
        case activeJoystickMode = "active_joystick_mode", batteryPercent = "battery_percent"
        case isCharging = "is_charging", hostSleepStatus = "host_sleep_status"
        case statusMessage = "status_message", lastError = "last_error"
        case autoLayerSyncEnabled = "auto_layer_sync_enabled"
        case sessionSaRgbSyncEnabled = "session_sa_rgb_sync_enabled"
        case preferredDeviceSerial = "preferred_device_serial", mouse, pmConfig = "pm_config"
        case pmState = "pm_state", deviceName = "device_name", saRgb = "sa_rgb"
    }
    public init() {}
    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        supported = c.lossy(.supported, false); busy = c.lossy(.busy, false); synced = c.lossy(.synced, false)
        activeProfile = c.lossyOpt(.activeProfile); activeLayer = c.lossyOpt(.activeLayer)
        activeJoystickMode = c.lossyOpt(.activeJoystickMode); batteryPercent = c.lossyOpt(.batteryPercent)
        isCharging = c.lossyOpt(.isCharging); hostSleepStatus = c.lossy(.hostSleepStatus, hostSleepStatus)
        statusMessage = c.lossy(.statusMessage, statusMessage); lastError = c.lossyOpt(.lastError)
        autoLayerSyncEnabled = c.lossy(.autoLayerSyncEnabled, false)
        sessionSaRgbSyncEnabled = c.lossy(.sessionSaRgbSyncEnabled, false)
        preferredDeviceSerial = c.lossyOpt(.preferredDeviceSerial)
        mouse = c.lossy(.mouse, V070MouseConfigModel())
        pmConfig = c.lossy(.pmConfig, V070PmConfigModel())
        pmState = c.lossy(.pmState, V070PmStateModel())
        deviceName = c.lossy(.deviceName, V070DeviceNameModel())
        saRgb = c.lossy(.saRgb, V070SaRgbModel())
    }
    public init(json: [String: Any]) { self = CoreStore.decodeJSONSlice(Self.self, from: json) ?? Self() }
}

struct V070MouseDraft: Equatable {
    var moveDelta: String, maxSpeed: String, wheelDelta: String, wheelMaxSpeed: String
    var stickSpeed: String, stickScroll: String

    init(from mouse: V070MouseConfigModel) {
        moveDelta = String(mouse.moveDelta)
        maxSpeed = String(mouse.maxSpeed)
        wheelDelta = String(mouse.wheelDelta)
        wheelMaxSpeed = String(mouse.wheelMaxSpeed)
        stickSpeed = String(mouse.stickSpeed)
        stickScroll = String(mouse.stickScroll)
    }

    static func isValidDeadzone(_ value: Double) -> Bool {
        value.isFinite && (0.0025...0.95).contains(value)
    }

    var validated: (Int, Int, Int, Int, Int, Int)? {
        guard let md = Self.parseInt(moveDelta, in: 1...127),
              let ms = Self.parseInt(maxSpeed, in: 1...100),
              let wd = Self.parseInt(wheelDelta, in: 1...127),
              let ws = Self.parseInt(wheelMaxSpeed, in: 1...100),
              let ss = Self.parseInt(stickSpeed, in: 1...255),
              let sc = Self.parseInt(stickScroll, in: 1...255)
        else { return nil }
        return (md, ms, wd, ws, ss, sc)
    }

    var validationHint: String? { validationHint(.zhHans) }

    func validationHint(_ locale: ResolvedLocale) -> String? {
        validated == nil ? L10n.tr("请确认步进在 1–127、加速上限在 1–100、摇杆参数在 1–255", locale) : nil
    }

    private static func parseInt(_ raw: String, in range: ClosedRange<Int>) -> Int? {
        guard let val = Int(raw.trimmingCharacters(in: .whitespacesAndNewlines)), range.contains(val) else { return nil }
        return val
    }
}


final class V070HardwareSettingsSection: FormStack {
    private let form: HardwareForm
    private var showMode: Bool
    private let overview = FormStack()
    private let mouse = FormStack()
    private let power = FormStack()

    init(
        model: V070HardwareSliceModel, locale: ResolvedLocale = .zhHans, showJoystickFirmwareModeRow: Bool = true,
        send: @escaping (CoreCommand.V070Hardware) -> Void
    ) {
        form = HardwareForm(model: model, locale: locale, send: send)
        showMode = showJoystickFirmwareModeRow
        super.init()
        identified(AccessibilityID.deviceV070Section)
        update(model, showMode: showMode)
    }

    func update(_ model: V070HardwareSliceModel, showMode: Bool) {
        let previous = form.model
        let resetDrafts = form.sync(model)
        let rebuild = subviews.isEmpty || resetDrafts
        let controlsChanged = rebuild || previous.busy != model.busy
        if rebuild || !model.supported {
            overview.subviews = [form.overview]
        } else {
            if controlsChanged || previous.deviceName != model.deviceName {
                form.refreshNameControls(in: overview)
            }
            if previous.statusMessage != model.statusMessage || previous.lastError != model.lastError
                || previous.synced != model.synced {
                form.refreshStatus()
            }
        }
        if model.supported {
            if controlsChanged || previous.mouse != model.mouse || self.showMode != showMode
                || (showMode && previous.activeJoystickMode != model.activeJoystickMode) {
                mouse.subviews = [form.mouse(showMode: showMode)]
            }
            if controlsChanged || previous.pmConfig != model.pmConfig {
                power.subviews = [form.power]
            }
        }
        self.showMode = showMode
        if rebuild { subviews = model.supported ? [overview, mouse, power] : [overview] }
    }
}

@MainActor
final class HardwareForm {
    private(set) var model: V070HardwareSliceModel
    private weak var statusRow: NSView?
    private weak var nameField: InputField?
    private weak var renameButton: ActionButton?
    private weak var refreshButton: ActionButton?
    private var advancedExpanded: Bool
    private var showSpeed: ((Int) -> Void)?
    private var showAdvancedSpeed: ((Int) -> Void)?
    let locale: ResolvedLocale

    let send: (CoreCommand.V070Hardware) -> Void

    private var deviceNameDraft: String
    private var deadzoneDraft: Double
    private var mouseCurveDraft: V070MouseDraft

    private var pmAutoSleepDraft: Bool
    private var pmHostSleepDraft: Bool
    private var pmSleepAfterMinDraft: Int

    private static let mousePresets: [(id: String, title: String)] = [
        ("slow", "慢速"), ("standard", "标准"), ("fast", "快速"), ("precise", "精准"),
    ]
    private static let baseSleepMinutes = [1, 5, 10, 15, 30, 60, 120, 240, 480, 1440]
    init(model: V070HardwareSliceModel, locale: ResolvedLocale, send: @escaping (CoreCommand.V070Hardware) -> Void) {
        advancedExpanded = model.mouse.preset == "custom"
        self.model = model
        self.locale = locale
        self.send = send
        deviceNameDraft = model.deviceName.name
        deadzoneDraft = model.mouse.deadzone
        mouseCurveDraft = V070MouseDraft(from: model.mouse)
        pmAutoSleepDraft = model.pmConfig.autoSleep
        pmHostSleepDraft = model.pmConfig.hostSleep
        pmSleepAfterMinDraft = model.pmConfig.sleepAfterMin
    }

    // Merge device changes against the previous projection, never against
    // unsaved edits. Each curve parameter can change independently.
    @discardableResult
    func sync(_ next: V070HardwareSliceModel) -> Bool {
        let previous = model
        model = next
        let reset = !next.sharesDrafts(with: previous)
        let editor = nameField?.currentEditor() as? NSTextView
        let editingDraft = editor != nil && deviceNameDraft != previous.deviceName.name
        if reset || (next.deviceName.name != previous.deviceName.name && !editingDraft) {
            deviceNameDraft = next.deviceName.name
            if !reset, let editor, !editor.hasMarkedText() {
                editor.string = deviceNameDraft
            }
        }
        if reset || next.mouse.deadzone != previous.mouse.deadzone { deadzoneDraft = next.mouse.deadzone }
        let old = V070MouseDraft(from: previous.mouse)
        let new = V070MouseDraft(from: next.mouse)
        for key in [\V070MouseDraft.moveDelta, \.maxSpeed, \.wheelDelta, \.wheelMaxSpeed, \.stickSpeed, \.stickScroll]
            where reset || old[keyPath: key] != new[keyPath: key] {
            mouseCurveDraft[keyPath: key] = new[keyPath: key]
        }
        if reset || next.pmConfig.autoSleep != previous.pmConfig.autoSleep { pmAutoSleepDraft = next.pmConfig.autoSleep }
        if reset || next.pmConfig.hostSleep != previous.pmConfig.hostSleep { pmHostSleepDraft = next.pmConfig.hostSleep }
        if reset || next.pmConfig.sleepAfterMin != previous.pmConfig.sleepAfterMin {
            pmSleepAfterMinDraft = next.pmConfig.sleepAfterMin
        }
        return reset
    }

    func refreshNameControls(in overview: FormStack) {
        guard let nameField, nameField.currentEditor() != nil else {
            overview.subviews = [self.overview]
            return
        }
        // Keep the field editor (including marked text), but gate commands immediately.
        renameButton?.isEnabled = canApplyDeviceName
        renameButton?.toolTip = deviceNameSubtitle
        refreshButton?.isEnabled = model.supported && !model.busy
        nameField.pendingRefresh = { [weak self, weak overview, weak nameField] in
            guard let self, let overview, let nameField, self.nameField === nameField else { return }
            self.refreshNameControls(in: overview)
            overview.invalidateForm()
        }
    }

    private func makeStatusRow() -> NSView {
        let status = settingsRow(tr("状态同步"), subtitle: tr(model.lastError ?? model.statusMessage)) {
            caption(tr(model.lastError != nil ? "异常" : model.synced ? "已同步" : "待同步"))
        }
        statusRow = status
        return status
    }

    func refreshStatus() {
        guard let statusRow else { return }
        statusRow.superview?.replaceSubview(statusRow, with: makeStatusRow())
    }

    private func tr(_ zh: String) -> String { L10n.tr(zh, locale) }
    var overview: NSView {
        let refresh = ActionButton(
            tr("刷新状态"), AccessibilityID.deviceV070Refresh, enabled: model.supported && !model.busy
        ) { [send] in send(.refresh) }
        refreshButton = refresh
        return column {
            row([sectionTitle(tr("设备识别与状态同步")), refresh], stretch: 0)
            settingsCard {
                if !model.supported {
                    settingsRow(unavailableTitle, subtitle: unavailableSubtitle) { caption(hostSleepBadgeText) }
                } else {
                    settingsRow(tr("设备名称"), subtitle: deviceNameSubtitle, showsDivider: true) {
                        let apply = ActionButton(
                            tr("应用名称"), AccessibilityID.deviceV070Rename, enabled: canApplyDeviceName
                        ) { [self] in
                            if canApplyDeviceName { send(.renameDevice(name: trimmedDeviceName)) }
                        }
                        let field = InputField(
                            tr("设备名称"), text: deviceNameDraft, id: AccessibilityID.deviceV070NameField
                        ) { [self] text in
                            deviceNameDraft = text
                            apply.isEnabled = canApplyDeviceName
                            apply.toolTip = deviceNameSubtitle
                        }
                        nameField = field
                        renameButton = apply
                        field.isEnabled = !model.busy
                        return row([field, apply])
                    }
                    makeStatusRow()
                }
                if let serial = model.preferredDeviceSerial, !serial.isEmpty {
                    settingsRow(tr("已记忆设备序列号"), subtitle: tr("多台 Creator Micro 2 同时接入时将优先匹配此设备")) { caption(serial) }
                }
            }
        }
    }

    var modeRow: NSView {
        let subtitle =
            locale == .en
            ? "Active firmware mode: \(joystickModeDisplayName(model.activeJoystickMode))"
            : "当前键盘固件：\(joystickModeDisplayName(model.activeJoystickMode))"
        return settingsRow(tr("摇杆固件模式"), subtitle: subtitle, showsDivider: true) {
            row(
                Self.joystickModes.map { item in
                    ActionButton(
                        tr(item.title), AccessibilityID.deviceV070JoystickMode(item.id),
                        enabled: model.supported && !model.busy, selected: model.activeJoystickMode == item.id
                    ) { [send] in send(.applyJoystickHardwareMode(mode: item.id)) }
                })
        }
    }

    func mouse(showMode: Bool) -> NSView {
        column {
            sectionTitle(tr("鼠标速度与摇杆死区"))
            caption(tr("速度参数仅对绑定了硬件鼠标或滚轮的按键层生效；摇杆死区同时影响轮盘菜单离中阈值。"))
            settingsCard {
                if showMode { modeRow }
                settingsRow(tr("速度预设"), subtitle: presetDisplayName(model.mouse.preset), showsDivider: true) {
                    row(
                        Self.mousePresets.map { item in
                            ActionButton(
                                tr(item.title), AccessibilityID.deviceV070MousePreset(item.id), enabled: !model.busy,
                                selected: model.mouse.preset == item.id
                            ) { [send] in send(.applyMousePreset(preset: item.id)) }
                        })
                }
                speedRow(inspector: false)
                deadzoneRow(inspector: false)
                DisclosureSection(
                    tr("高级曲线参数"), id: AccessibilityID.deviceV070AdvancedCurvesDisclosure,
                    expanded: advancedExpanded, changed: { [self] in advancedExpanded = $0 }
                ) { [self] in
                    column(spacing: 0) {
                        mouseSliderRow(
                            tr("指针初速"), subtitle: tr("按键鼠标单步位移（推荐 4–32，固件上限 127）"), text: \.moveDelta,
                            defaultRange: 1...32, unit: "px/tick", curve: .moveDelta)
                        mouseSliderRow(
                            tr("指针上限"), subtitle: tr("按键鼠标加速上限（推荐 4–40，固件上限 100）"), text: \.maxSpeed,
                            defaultRange: 1...40, unit: "px/tick", curve: .maxSpeed)
                        mouseSliderRow(
                            tr("滚轮步进"), subtitle: tr("旋钮或按键单步滚动（推荐 1–16，固件上限 127）"), text: \.wheelDelta,
                            defaultRange: 1...16, unit: "x/tick", curve: .wheelDelta)
                        mouseSliderRow(
                            tr("滚轮上限"), subtitle: tr("旋钮或按键滚轮上限（推荐 1–32，固件上限 100）"), text: \.wheelMaxSpeed,
                            defaultRange: 1...32, unit: "x/tick", curve: .wheelMaxSpeed)
                        mouseSliderRow(
                            tr("摇杆指针"), subtitle: tr("模拟摇杆满偏转步长（推荐 8–40，固件上限 255）"), text: \.stickSpeed,
                            defaultRange: 1...40, unit: "px/tick", curve: .stickSpeed)
                        mouseSliderRow(
                            tr("摇杆滚轮"), subtitle: tr("模拟摇杆滚轮分频间隔（10–120，越小越快；上限 255）"), text: \.stickScroll,
                            defaultRange: 10...120, unit: "ticks", curve: .stickScroll)
                        settingsRow(
                            tr("自定义参数"), subtitle: mouseCurveDraft.validationHint(locale) ?? tr("仅将上方 6 项自定义曲线参数写入设备")
                        ) {
                            ActionButton(
                                tr("应用鼠标参数"), AccessibilityID.deviceV070MouseApply,
                                enabled: !model.busy && mouseCurveDraft.validated != nil, action: applyMouseCurveDraft)
                        }
                    }
                }
            }
        }
    }

    private func mouseSliderRow(
        _ title: String, subtitle: String, text: WritableKeyPath<V070MouseDraft, String>,
        defaultRange: ClosedRange<Int>, unit: String, curve: AccessibilityID.V070CurveSlider
    ) -> NSView {
        let current = Int(mouseCurveDraft[keyPath: text]) ?? defaultRange.lowerBound
        let bounds = curve == .stickSpeed
            ? speedBounds
            : Double(min(defaultRange.lowerBound, current))...Double(max(defaultRange.upperBound, current))
        return settingsRow(title, subtitle: subtitle, showsDivider: true) {
            let value = caption("\(current) \(unit)")
            let slider = NeutralTrackSlider(value: Double(current), in: bounds, step: 1, showsPercentage: false) {
                [self] number in
                if curve == .stickSpeed {
                    setSpeed(Int(number))
                    return
                }
                mouseCurveDraft[keyPath: text] = String(Int(number))
                value.stringValue = "\(Int(number)) \(unit)"
                value.invalidateForm()
            }
            if curve == .stickSpeed {
                showAdvancedSpeed = { [weak slider, weak value] speed in
                    slider?.doubleValue = Double(speed)
                    value?.stringValue = "\(speed) \(unit)"
                    value?.invalidateForm()
                }
            }
            slider.isEnabled = !model.busy
            slider.setAccessibilityLabel(title)
            return row([slider.identified(AccessibilityID.deviceV070CurveSlider(curve)), value])
        }
    }

    // Both sliders must keep the same range even when the disclosure opens
    // after the user has moved a high firmware value into the standard range.
    private var speedBounds: ClosedRange<Double> {
        let current = Int(mouseCurveDraft.stickSpeed) ?? model.mouse.stickSpeed
        return Double(min(1, current, model.mouse.stickSpeed))...Double(max(40, current, model.mouse.stickSpeed))
    }

    private func setSpeed(_ speed: Int) {
        mouseCurveDraft.stickSpeed = String(speed)
        showSpeed?(speed)
        showAdvancedSpeed?(speed)
    }

    private var canSaveSpeed: Bool {
        !model.busy && Int(mouseCurveDraft.stickSpeed) != model.mouse.stickSpeed && mouseCurveDraft.validated != nil
    }

    func speedRow(inspector: Bool) -> NSView {
        let current = Int(mouseCurveDraft.stickSpeed) ?? model.mouse.stickSpeed
        let save = ActionButton(
            tr("保存速度"), inspector ? AccessibilityID.inspectorStickSpeedSave : AccessibilityID.deviceV070StickSpeedSave,
            enabled: canSaveSpeed, action: applyMouseCurveDraft)
        let value = caption(String(current))
        let slider = NeutralTrackSlider(
            value: Double(current), in: speedBounds, step: 1, trackWidth: 132, showsPercentage: false
        ) { [self] next in setSpeed(Int(next)) }
        showSpeed = { [weak self, weak slider, weak value, weak save] speed in
            slider?.doubleValue = Double(speed)
            value?.stringValue = String(speed)
            save?.isEnabled = self?.canSaveSpeed == true
            value?.invalidateForm()
        }
        slider.isEnabled = !model.busy
        slider.setAccessibilityLabel(tr("摇杆速度"))
        return settingsRow(tr("摇杆速度"), subtitle: tr("无级微调摇杆指针满偏速度（标准默认 24，越小越慢）"), showsDivider: true) {
            row([
                slider.identified(
                    inspector ? AccessibilityID.inspectorStickSpeedSlider : AccessibilityID.deviceV070StickSpeedSlider),
                value, save,
            ])
        }
    }

    func deadzoneRow(inspector: Bool) -> NSView {
        let save = ActionButton(
            tr("保存死区"), inspector ? AccessibilityID.inspectorDeadzoneSave : AccessibilityID.deviceV070DeadzoneSave,
            enabled: !model.busy && abs(deadzoneDraft - model.mouse.deadzone) > 0.001
                && V070MouseDraft.isValidDeadzone(deadzoneDraft)
        ) { [self] in
            if V070MouseDraft.isValidDeadzone(deadzoneDraft) { send(.applyJoystickDeadzone(deadzone: deadzoneDraft)) }
        }
        let value = caption(String(format: "%.2f", deadzoneDraft))
        let slider = NeutralTrackSlider(
            value: deadzoneDraft, in: 0.02...0.45, step: 0.01, trackWidth: 132, showsPercentage: false
        ) { [self] next in
            deadzoneDraft = (next * 100).rounded() / 100
            value.stringValue = String(format: "%.2f", deadzoneDraft)
            save.isEnabled =
                abs(deadzoneDraft - model.mouse.deadzone) > 0.001 && V070MouseDraft.isValidDeadzone(deadzoneDraft)
        }
        slider.isEnabled = !model.busy
        slider.setAccessibilityLabel(tr("摇杆死区"))
        return settingsRow(tr("摇杆死区"), subtitle: tr("防漂移盲区（出厂默认 0.15，UI 范围 0.02–0.45）"), showsDivider: true) {
            row([
                slider.identified(
                    inspector ? AccessibilityID.inspectorDeadzoneSlider : AccessibilityID.deviceV070DeadzoneSlider),
                value, save,
            ])
        }
    }

    var power: NSView {
        column {
            sectionTitle(tr("休眠跟随与电源策略"))
            settingsCard {
                settingsRow(tr("自动休眠"), subtitle: tr("空闲达到设定时长后自动进入低功耗待机"), showsDivider: true) {
                    CheckButton(on: pmAutoSleepDraft, enabled: !model.busy) { [self] in
                        pmAutoSleepDraft = $0
                        sendPmConfig(autoSleep: $0, hostSleep: pmHostSleepDraft, sleepAfterMin: pmSleepAfterMinDraft)
                    }.identified(AccessibilityID.deviceV070PowerToggle(.autoSleep))
                }
                settingsRow(tr("跟随宿主休眠"), subtitle: tr("随 Mac USB 挂起与唤醒动态调整设备电源地板"), showsDivider: true) {
                    CheckButton(on: pmHostSleepDraft, enabled: !model.busy) { [self] in
                        pmHostSleepDraft = $0
                        sendPmConfig(autoSleep: pmAutoSleepDraft, hostSleep: $0, sleepAfterMin: pmSleepAfterMinDraft)
                    }.identified(AccessibilityID.deviceV070PowerToggle(.hostSleep))
                }
                settingsRow(tr("休眠等待时长")) {
                    let picker = SelectDropdown(options: sleepDurationOptions, selection: pmSleepAfterMinDraft) {
                        [self] in
                        pmSleepAfterMinDraft = $0
                        sendPmConfig(autoSleep: pmAutoSleepDraft, hostSleep: pmHostSleepDraft, sleepAfterMin: $0)
                    }
                    picker.isEnabled = !model.busy
                    return picker.identified(AccessibilityID.deviceV070PmSleepAfter)
                }
            }
        }
    }
    private func applyMouseCurveDraft() {
        if let v = mouseCurveDraft.validated {
            send(
                .applyMouseConfig(
                    moveDelta: UInt16(v.0), maxSpeed: UInt16(v.1), wheelDelta: UInt16(v.2),
                    wheelMaxSpeed: UInt16(v.3), stickSpeed: UInt16(v.4), stickScroll: UInt16(v.5)
                ))
        }
    }

    private func sendPmConfig(autoSleep: Bool, hostSleep: Bool, sleepAfterMin: Int) {
        guard (1...1440).contains(sleepAfterMin) else { return }
        send(.applyPmConfig(autoSleep: autoSleep, hostSleep: hostSleep, sleepAfterMin: UInt16(sleepAfterMin)))
    }

    private var unavailableTitle: String {
        switch model.hostSleepStatus {
        case "sleeping": return tr("Mac 正在休眠，扩展硬件配置已暂停")
        case "waking": return tr("Mac 已唤醒，正在重连设备")
        default: return tr("扩展硬件配置暂不可用")
        }
    }

    private var unavailableSubtitle: String {
        var parts = [tr("需通过 USB 连接支持扩展控制的 Creator Micro 2 固件。")]
        if !model.statusMessage.isEmpty { parts.append(tr(model.statusMessage)) }
        if let err = model.lastError, !err.isEmpty, err != model.statusMessage { parts.append(tr(err)) }
        return parts.joined(separator: " ")
    }

    private var hostSleepBadgeText: String {
        tr(model.hostSleepStatus == "sleeping" ? "宿主休眠" : (model.hostSleepStatus == "waking" ? "唤醒同步中" : "宿主清醒"))
    }

    private var trimmedDeviceName: String { deviceNameDraft.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var maxDeviceNameBytes: Int {
        model.deviceName.maxLength > 0 ? min(model.deviceName.maxLength, 15) : 15
    }

    private var canApplyDeviceName: Bool {
        let bytes = trimmedDeviceName.utf8.count
        return !model.busy && bytes > 0 && bytes <= maxDeviceNameBytes
    }

    private var deviceNameSubtitle: String {
        let factory: String
        if model.deviceName.factoryName.isEmpty {
            factory = tr("出厂名称未知")
        } else {
            factory = locale == .en ? "Factory: \(model.deviceName.factoryName)" : "出厂：\(model.deviceName.factoryName)"
        }
        let bytes = trimmedDeviceName.utf8.count
        let hint: String
        if locale == .en {
            hint =
                bytes > maxDeviceNameBytes
                ? "Exceeds limit (\(bytes)/\(maxDeviceNameBytes) bytes)"
                : "\(bytes)/\(maxDeviceNameBytes) bytes"
        } else {
            hint =
                bytes > maxDeviceNameBytes
                ? "超出上限（\(bytes)/\(maxDeviceNameBytes) 字节）"
                : "\(bytes)/\(maxDeviceNameBytes) 字节"
        }
        return "\(factory) · \(hint)"
    }

    private var sleepDurationOptions: [SelectOption<Int>] {
        let values = Set(
            Self.baseSleepMinutes + ((1...1440).contains(pmSleepAfterMinDraft) ? [pmSleepAfterMinDraft] : []))
        return values.sorted().map { mins in
            let title: String
            if locale == .en {
                title = mins >= 60 && mins % 60 == 0 ? "\(mins / 60) hr (\(mins)m)" : "\(mins) min"
            } else {
                title = mins >= 60 && mins % 60 == 0 ? "\(mins / 60) 小时 (\(mins)m)" : "\(mins) 分钟"
            }
            return SelectOption(value: mins, title: title)
        }
    }

    private func presetDisplayName(_ raw: String) -> String {
        switch raw {
        case "slow": return tr("慢速")
        case "standard": return tr("标准")
        case "fast": return tr("快速")
        case "precise": return tr("精准")
        default: return tr("自定义")
        }
    }
    private static let joystickModes: [(id: String, title: String)] = [
        ("mouse", "硬件 MOUSE"),
        ("scroll", "硬件 SCROLL"),
        ("logical_sectors", "宿主扇区"),
    ]

    private func joystickModeDisplayName(_ raw: String?) -> String {
        switch raw {
        case "mouse": return tr("硬件指针 (MOUSE)")
        case "scroll": return tr("硬件滚轮 (SCROLL)")
        case "logical_sectors": return tr("宿主逻辑扇区")
        default: return tr("待同步")
        }
    }
}
