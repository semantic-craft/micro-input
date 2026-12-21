import AppKit
import Foundation
import MicroInputCoreFFI
import Observation
import SwiftUI

private final class CoreWakeRelay: @unchecked Sendable {
    private let lock = NSLock()
    private var active = true
    private var scheduled = false
    weak var store: CoreStore?

    init(store: CoreStore) {
        self.store = store
    }

    func invalidate() {
        lock.lock()
        active = false
        scheduled = false
        lock.unlock()
    }

    func signalFromBackground() {
        lock.lock()
        guard active, !scheduled else {
            lock.unlock()
            return
        }
        scheduled = true
        lock.unlock()
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                self.drainOnMain()
            }
        }
    }

    @MainActor
    private func drainOnMain() {
        lock.lock()
        let shouldPoll = active
        scheduled = false
        lock.unlock()
        guard shouldPoll, let store else { return }
        store.pollHardware()
    }
}

private func miCoreWakeCallback(_ rawCtx: UnsafeMutableRawPointer?) {
    guard let rawCtx else { return }
    Unmanaged<CoreWakeRelay>.fromOpaque(rawCtx).takeUnretainedValue().signalFromBackground()
}

private func miCoreWakeRelease(_ rawCtx: UnsafeMutableRawPointer?) {
    guard let rawCtx else { return }
    Unmanaged<CoreWakeRelay>.fromOpaque(rawCtx).release()
}

private final class CoreTeardownBox: @unchecked Sendable {
    var timer: Timer?
    var currentPollIntervalMs: UInt32 = 0
    var wakeRelay: CoreWakeRelay?
    var observer: NSObjectProtocol?
    let center: NotificationCenter
    var handle: OpaquePointer?

    init(center: NotificationCenter) {
        self.center = center
    }

    func stopLoops() {
        wakeRelay?.invalidate()
        wakeRelay = nil
        if let handle {
            mi_core_set_wake_callback(handle, nil, nil, nil)
        }
        timer?.invalidate()
        timer = nil
        currentPollIntervalMs = 0
        if let observer {
            center.removeObserver(observer)
            self.observer = nil
        }
    }

    func releaseAll() {
        stopLoops()
        if let handle {
            mi_core_free(handle)
            self.handle = nil
        }
    }
}

@MainActor
@Observable
public final class CoreStore {
    @ObservationIgnored private let lifecycle: CoreTeardownBox
    @ObservationIgnored private var workspaceLifecycle: WorkspaceLifecycle?
    @ObservationIgnored private var lastObservedBundleId: String?

    @ObservationIgnored private let projectionDecoder = JSONDecoder()
    @ObservationIgnored private let commandEncoder = JSONEncoder()

    public private(set) var header: HeaderSliceModel = HeaderSliceModel()
    public private(set) var sidebar: SidebarSliceModel = SidebarSliceModel()
    public private(set) var canvas: CanvasSliceModel = CanvasSliceModel()
    public private(set) var sessionStrip: SessionStripSliceModel = SessionStripSliceModel()
    public private(set) var inspector: InspectorSliceModel = InspectorSliceModel()
    public private(set) var statusMenu: StatusMenuSliceModel = StatusMenuSliceModel()
    public private(set) var overlay: OverlaySliceModel = OverlaySliceModel()
    public private(set) var footer: FooterSliceModel = FooterSliceModel()
    public private(set) var firmware: FirmwareSliceModel = FirmwareSliceModel()
    public private(set) var v070Hardware: V070HardwareSliceModel = V070HardwareSliceModel()
    public private(set) var activeModal: ActiveModalModel? = nil
    public private(set) var locale: ResolvedLocale = .zhHans

    public init(
        isolatedDirectory: String? = nil,
        pollInIsolation: Bool = false,
        workspaceNotificationCenter: NotificationCenter = NSWorkspace.shared.notificationCenter
    ) {
        let box = CoreTeardownBox(center: workspaceNotificationCenter)
        if let dir = isolatedDirectory {
            box.handle = dir.withCString { ptr in
                mi_core_new(ptr)
            }
        } else {
            box.handle = mi_core_new(nil)
        }
        self.lifecycle = box
        refreshProjection()
        if isolatedDirectory == nil && !LaunchOriginDetector.isIsolatedOrVerifyEnvironment() {
            syncSystemLocale(Locale.preferredLanguages)
        }
        workspaceLifecycle = WorkspaceLifecycle(center: workspaceNotificationCenter) { [weak self] event in
            switch event {
            case .willSleep, .didWake:
                self?.dispatchCommandDomain(event.rawValue)
            case .inputLaunched, .inputTerminated:
                self?.dispatchCommand(
                    "competing_input_app_running_changed",
                    SetCompetingInputAppRunning(running: event == .inputLaunched)
                )
            }
        }
        if isolatedDirectory == nil || pollInIsolation {
            startEventLoops(observeWorkspace: isolatedDirectory == nil)
        }
    }

    deinit {
        let box = lifecycle
        if Thread.isMainThread {
            box.releaseAll()
        } else {
            DispatchQueue.main.async {
                box.releaseAll()
            }
        }
    }

    public func stopEventLoops() {
        workspaceLifecycle?.stop()
        workspaceLifecycle = nil
        lifecycle.stopLoops()
    }

    internal var activePollIntervalMsForTest: UInt32 {
        lifecycle.currentPollIntervalMs
    }

    private func startEventLoops(observeWorkspace: Bool) {
        if let h = lifecycle.handle {
            let relay = CoreWakeRelay(store: self)
            lifecycle.wakeRelay = relay
            let raw = Unmanaged.passRetained(relay).toOpaque()
            mi_core_set_wake_callback(h, miCoreWakeCallback, raw, miCoreWakeRelease)
        }
        reschedulePollTimerIfNeeded()

        guard observeWorkspace else { return }

        lifecycle.observer = lifecycle.center.addObserver(
            forName: NSWorkspace.didActivateApplicationNotification,
            object: nil,
            queue: .main
        ) { [weak self] note in
            let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
            MainActor.assumeIsolated {
                guard let self, self.lifecycle.observer != nil else { return }
                self.observeForeground(app?.bundleIdentifier)
            }
        }
        observeForeground(NSWorkspace.shared.frontmostApplication?.bundleIdentifier)
    }

    private func reschedulePollTimerIfNeeded() {
        guard lifecycle.wakeRelay != nil, let h = lifecycle.handle else { return }
        let requestedMs = max(UInt32(40), mi_core_next_poll_interval_ms(h))
        if lifecycle.timer != nil && lifecycle.currentPollIntervalMs == requestedMs {
            return
        }
        lifecycle.timer?.invalidate()
        let interval = Double(requestedMs) / 1000.0
        let timer = Timer(timeInterval: interval, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.lifecycle.timer != nil else { return }
                self.pollHardware()
            }
        }
        timer.tolerance = requestedMs >= 1000 ? min(1.0, interval * 0.2) : 0.03
        RunLoop.main.add(timer, forMode: .common)
        lifecycle.timer = timer
        lifecycle.currentPollIntervalMs = requestedMs
    }

    private func observeForeground(_ bundleId: String?) {
        guard bundleId != Bundle.main.bundleIdentifier else { return }
        guard bundleId != lastObservedBundleId else { return }
        lastObservedBundleId = bundleId
        dispatchCommand("foreground_app_changed", ForegroundBundleAction(bundle_id: bundleId))
    }

    public func refreshProjection() {
        guard let h = lifecycle.handle, let cStr = mi_core_project_json(h) else { return }
        applyProjectionCStr(cStr)
    }

    public func pollHardware() {
        guard let h = lifecycle.handle else { return }
        if let cStr = mi_core_poll_json(h) {
            applyProjectionCStr(cStr)
        }
        reschedulePollTimerIfNeeded()
    }

    public func dispatch(_ domain: String, _ action: Any) {
        dispatchRaw(["domain": domain, "action": action])
    }

    public func stagePresetImport(data: Data) {
        let maxBytes = 4 * 1024 * 1024 + 1
        dispatchCommand("status_menu", ["StagePresetImportBytes": [UInt8](data.prefix(maxBytes))])
    }

    public func selectHeaderCandidateDevice(_ selector: String) {
        dispatchCommand("header", SelectCandidateDeviceCommand(SelectCandidateDevice: SelectorPayload(selector: selector)))
    }

    public func selectStatusMenuCandidateDevice(_ selector: String) {
        dispatchCommand("status_menu", SelectCandidateDeviceCommand(SelectCandidateDevice: SelectorPayload(selector: selector)))
    }

    public func dispatchV070Hardware(_ action: Any) {
        dispatch("v070_hardware", action)
    }

    public func setV070AutoLayerSync(_ enabled: Bool) {
        dispatchCommand("v070_hardware", SetAutoLayerSyncCommand(SetAutoLayerSync: EnabledPayload(enabled: enabled)))
    }

    public func setV070SessionSaRgbSync(_ enabled: Bool) {
        dispatchCommand("v070_hardware", SetSessionSaRgbSyncCommand(SetSessionSaRgbSync: EnabledPayload(enabled: enabled)))
    }

    public func setUnifiedProfileMode(_ enabled: Bool) {
        dispatch("sidebar", ["SetUnifiedProfileMode": enabled])
    }

    public func setSideButtonBehavior(_ behavior: String) {
        dispatch("sidebar", ["SetSideButtonBehavior": behavior])
    }

    public func toggleQuickSwitchProfile(_ profileId: String) {
        dispatch("sidebar", ["ToggleQuickSwitchProfile": profileId])
    }

    public func tr(_ zh: String) -> String {
        L10n.tr(zh, locale)
    }

    public func setUiLanguage(_ language: UiLanguagePreference) {
        dispatchCommand("header", SetUiLanguageCommand(SetUiLanguage: LanguagePayload(language: language.rawValue)))
    }

    public func syncSystemLocale(_ preferredLanguages: [String]) {
        dispatchCommand("header", SyncSystemLocaleCommand(SyncSystemLocale: PreferredLanguagesPayload(preferred_languages: preferredLanguages)))
    }

    public func setSilentAtLogin(_ silent: Bool) {
        dispatchCommand("header", SetSilentAtLoginCommand(SetSilentAtLogin: SilentPayload(silent: silent)))
    }

    public func prepareForTermination() {
        dispatchCommandDomain("system_will_terminate")
    }

    public func dispatchCommand<Action: Encodable>(_ domain: String, _ action: Action) {
        guard let data = try? commandEncoder.encode(DomainCommandEnvelope(domain: domain, action: action)) else { return }
        dispatchCommandData(data)
    }

    private func dispatchCommandDomain(_ domain: String) {
        guard let data = try? commandEncoder.encode(DomainOnlyEnvelope(domain: domain)) else { return }
        dispatchCommandData(data)
    }

    public func dispatchRaw(_ payload: [String: Any]) {
        guard JSONSerialization.isValidJSONObject(payload),
              let data = try? JSONSerialization.data(withJSONObject: payload)
        else { return }
        dispatchCommandData(data)
    }

    private func dispatchCommandData(_ data: Data) {
        guard let h = lifecycle.handle else { return }
        var terminated = data
        terminated.append(0)
        let updatedPtr = terminated.withUnsafeBytes { rawBuf -> UnsafeMutablePointer<CChar>? in
            guard let base = rawBuf.bindMemory(to: CChar.self).baseAddress else { return nil }
            return mi_core_dispatch_json(h, base)
        }
        if let cStr = updatedPtr {
            applyProjectionCStr(cStr)
        }
        reschedulePollTimerIfNeeded()
    }

    private func applyProjectionCStr(_ rawPtr: UnsafeMutablePointer<CChar>) {
        defer { mi_core_string_free(rawPtr) }
        let data = Data(bytesNoCopy: UnsafeMutableRawPointer(rawPtr), count: Int(strlen(rawPtr)), deallocator: .none)
        do {
            let payload = try projectionDecoder.decode(WorkbenchSlicesPayload.self, from: data)
            commitDomainSlices(from: payload)
        } catch {
            NSLog("Workbench projection decode error: \(error)")
        }
    }

    func commitDomainSlices(from next: WorkbenchSlicesPayload) {
        if header != next.header { header = next.header }
        if sidebar != next.sidebar { sidebar = next.sidebar }
        if canvas != next.canvas { canvas = next.canvas }
        if sessionStrip != next.sessionStrip { sessionStrip = next.sessionStrip }
        if inspector != next.inspector { inspector = next.inspector }
        if statusMenu != next.statusMenu { statusMenu = next.statusMenu }
        if overlay != next.overlay { overlay = next.overlay }
        if footer != next.footer { footer = next.footer }
        if firmware != next.firmware { firmware = next.firmware }
        if v070Hardware != next.v070Hardware { v070Hardware = next.v070Hardware }
        if activeModal != next.activeModal { activeModal = next.activeModal }
        if locale != next.header.resolvedLocale { locale = next.header.resolvedLocale }
    }

    nonisolated static func decodeJSONSlice<T: Decodable>(_ type: T.Type, from json: [String: Any]) -> T? {
        guard JSONSerialization.isValidJSONObject(json),
              let data = try? JSONSerialization.data(withJSONObject: json)
        else { return nil }
        return try? JSONDecoder().decode(T.self, from: data)
    }
}

private struct DomainOnlyEnvelope: Encodable { let domain: String }
private struct DomainCommandEnvelope<Action: Encodable>: Encodable { let domain: String; let action: Action }
private struct ForegroundBundleAction: Encodable {
    let bundle_id: String?
    private enum CodingKeys: String, CodingKey { case bundle_id }
    func encode(to encoder: Encoder) throws { var c = encoder.container(keyedBy: CodingKeys.self); try c.encode(bundle_id, forKey: .bundle_id) }
}
private struct SelectorPayload: Encodable { let selector: String }
private struct SelectCandidateDeviceCommand: Encodable { let SelectCandidateDevice: SelectorPayload }
private struct EnabledPayload: Encodable { let enabled: Bool }
private struct SetAutoLayerSyncCommand: Encodable { let SetAutoLayerSync: EnabledPayload }
private struct SetSessionSaRgbSyncCommand: Encodable { let SetSessionSaRgbSync: EnabledPayload }
private struct LanguagePayload: Encodable { let language: String }
private struct SetUiLanguageCommand: Encodable { let SetUiLanguage: LanguagePayload }
private struct PreferredLanguagesPayload: Encodable { let preferred_languages: [String] }
private struct SyncSystemLocaleCommand: Encodable { let SyncSystemLocale: PreferredLanguagesPayload }
private struct SilentPayload: Encodable { let silent: Bool }
private struct SetSilentAtLoginCommand: Encodable { let SetSilentAtLogin: SilentPayload }

private struct SetCompetingInputAppRunning: Encodable { let running: Bool }

private final class WorkspaceObserverBag: @unchecked Sendable {
    let center: NotificationCenter
    var observers: [NSObjectProtocol] = []

    init(center: NotificationCenter) {
        self.center = center
    }

    func removeAll() {
        if !Thread.isMainThread {
            DispatchQueue.main.async { self.removeAll() }
            return
        }
        observers.forEach(center.removeObserver)
        observers.removeAll()
    }
}

@MainActor
final class WorkspaceLifecycle {
    enum Event: String {
        case willSleep = "system_will_sleep"
        case didWake = "system_did_wake"
        case inputLaunched, inputTerminated
    }

    private let bag: WorkspaceObserverBag
    private let receive: (Event) -> Void
    private var active = true

    init(center: NotificationCenter, receive: @escaping (Event) -> Void) {
        self.bag = WorkspaceObserverBag(center: center)
        self.receive = receive
        for (name, event) in [
            (NSWorkspace.willSleepNotification, Event.willSleep),
            (NSWorkspace.didWakeNotification, Event.didWake),
            (NSWorkspace.didLaunchApplicationNotification, Event.inputLaunched),
            (NSWorkspace.didTerminateApplicationNotification, Event.inputTerminated),
        ] {
            bag.observers.append(center.addObserver(forName: name, object: nil, queue: .main) { [weak self] note in
                if event == .inputLaunched || event == .inputTerminated {
                    let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
                    guard app?.bundleIdentifier == "com.worklouder.input" else { return }
                }
                MainActor.assumeIsolated {
                    guard let self, self.active else { return }
                    self.receive(event)
                }
            })
        }
    }

    func stop() {
        active = false
        bag.removeAll()
    }

    deinit {
        bag.removeAll()
    }
}
