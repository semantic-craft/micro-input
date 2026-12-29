import AppKit
import Foundation
import MicroInputCoreFFI
import Observation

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
    private static let idleHousekeepingThresholdMs: UInt32 = 5_000

    public private(set) var isWorkbenchWindowVisible: Bool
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
        self.isWorkbenchWindowVisible = isolatedDirectory != nil
        refreshProjection()
        if isolatedDirectory == nil && !LaunchOriginDetector.isIsolatedOrVerifyEnvironment() {
            syncSystemLocale(Locale.preferredLanguages)
        }
        workspaceLifecycle = WorkspaceLifecycle(center: workspaceNotificationCenter) { [weak self] event in
            switch event {
            case .willSleep:
                self?.send(.systemWillSleep)
            case .didWake:
                self?.send(.systemDidWake)
            case .inputLaunched, .inputTerminated:
                self?.send(.competingInputAppRunningChanged(running: event == .inputLaunched))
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

    internal var hasActivePollTimerForTest: Bool {
        lifecycle.timer != nil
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
        let rawRequestedMs = mi_core_next_poll_interval_ms(h)
        // Park purely on CoreWakeRelay (FfiWakeCallback) whenever Rust reports
        // idle (0 or >= 5s housekeeping fallback) with no active deadline/trust-retry.
        guard rawRequestedMs > 0 && rawRequestedMs < Self.idleHousekeepingThresholdMs else {
            lifecycle.timer?.invalidate()
            lifecycle.timer = nil
            lifecycle.currentPollIntervalMs = 0
            return
        }
        let requestedMs = max(UInt32(40), rawRequestedMs)
        if lifecycle.timer != nil && lifecycle.currentPollIntervalMs == requestedMs {
            return
        }
        lifecycle.timer?.invalidate()
        let interval = Double(requestedMs) / 1000.0
        let timer = Timer(timeInterval: interval, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.lifecycle.timer != nil else { return }
                self.lifecycle.timer = nil
                self.lifecycle.currentPollIntervalMs = 0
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
        send(.foregroundAppChanged(bundleId: bundleId))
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

    public func stagePresetImport(data: Data) {
        let maxBytes = 4 * 1024 * 1024 + 1
        send(.statusMenu(.stagePresetImportBytes(Array(data.prefix(maxBytes)))))
    }

    public func selectHeaderCandidateDevice(_ selector: String) {
        send(.header(.selectCandidateDevice(selector: selector)))
    }

    public func selectStatusMenuCandidateDevice(_ selector: String) {
        send(.statusMenu(.selectCandidateDevice(selector: selector)))
    }

    public func setV070AutoLayerSync(_ enabled: Bool) {
        send(.v070Hardware(.setAutoLayerSync(enabled: enabled)))
    }

    public func setV070SessionSaRgbSync(_ enabled: Bool) {
        send(.v070Hardware(.setSessionSaRgbSync(enabled: enabled)))
    }

    public func setUnifiedProfileMode(_ enabled: Bool) {
        send(.sidebar(.setUnifiedProfileMode(enabled)))
    }

    public func setSideButtonBehavior(_ behavior: String) {
        send(.sidebar(.setSideButtonBehavior(behavior)))
    }

    public func toggleQuickSwitchProfile(_ profileId: String) {
        send(.sidebar(.toggleQuickSwitchProfile(profileId)))
    }

    public func tr(_ zh: String) -> String {
        L10n.tr(zh, locale)
    }

    public func setUiLanguage(_ language: UiLanguagePreference) {
        send(.header(.setUiLanguage(language: language)))
    }

    public func syncSystemLocale(_ preferredLanguages: [String]) {
        send(.header(.syncSystemLocale(preferredLanguages: preferredLanguages)))
    }

    public func setSilentAtLogin(_ silent: Bool) {
        send(.header(.setSilentAtLogin(silent: silent)))
    }

    public func setWorkbenchWindowVisible(_ visible: Bool) {
        send(.setWorkbenchWindowVisible(visible: visible))
    }

    public func releaseEditorSlices() {
        let emptySidebar = SidebarSliceModel()
        if sidebar != emptySidebar { sidebar = emptySidebar }
        let emptyCanvas = CanvasSliceModel()
        if canvas != emptyCanvas { canvas = emptyCanvas }
        let emptyInspector = InspectorSliceModel()
        if inspector != emptyInspector { inspector = emptyInspector }
        let emptyV070 = V070HardwareSliceModel()
        if v070Hardware != emptyV070 { v070Hardware = emptyV070 }
        if activeModal != nil { activeModal = nil }
    }

    public func prepareForTermination() {
        send(.systemWillTerminate)
    }

    public func send(_ command: CoreCommand) {
        switch command {
        case .setWorkbenchWindowVisible(let visible):
            isWorkbenchWindowVisible = visible
        case .statusMenu(.openMainWorkbenchWindow):
            isWorkbenchWindowVisible = true
        default:
            break
        }
        guard let h = lifecycle.handle else {
            if !isWorkbenchWindowVisible {
                releaseEditorSlices()
            }
            return
        }
        var terminated: Data
        do {
            terminated = try commandEncoder.encode(command)
        } catch {
            NSLog("CoreCommand encoding failed: \(error)")
            return
        }
        terminated.append(0)
        let updatedPtr = terminated.withUnsafeBytes { rawBuf -> UnsafeMutablePointer<CChar>? in
            guard let base = rawBuf.bindMemory(to: CChar.self).baseAddress else { return nil }
            return mi_core_dispatch_json(h, base)
        }
        if let cStr = updatedPtr {
            applyProjectionCStr(cStr)
        }
        if !isWorkbenchWindowVisible {
            releaseEditorSlices()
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
        if sessionStrip != next.sessionStrip { sessionStrip = next.sessionStrip }
        if statusMenu != next.statusMenu { statusMenu = next.statusMenu }
        if overlay != next.overlay { overlay = next.overlay }
        if footer != next.footer { footer = next.footer }
        if firmware != next.firmware { firmware = next.firmware }
        if locale != next.header.resolvedLocale { locale = next.header.resolvedLocale }
        if isWorkbenchWindowVisible {
            if sidebar != next.sidebar { sidebar = next.sidebar }
            if canvas != next.canvas { canvas = next.canvas }
            if inspector != next.inspector { inspector = next.inspector }
            var hardware = next.v070Hardware
            // The remembered serial can stay unchanged when a different device connects.
            hardware.connectedSelector = next.header.candidateDevices.first(where: \.isConnected)?.selectorKey
            if v070Hardware != hardware { v070Hardware = hardware }
            if activeModal != next.activeModal { activeModal = next.activeModal }
        } else {
            releaseEditorSlices()
        }
    }

    nonisolated static func decodeJSONSlice<T: Decodable>(_ type: T.Type, from json: [String: Any]) -> T? {
        guard JSONSerialization.isValidJSONObject(json),
              let data = try? JSONSerialization.data(withJSONObject: json)
        else { return nil }
        return try? JSONDecoder().decode(T.self, from: data)
    }
}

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
    enum Event: Equatable {
        case willSleep
        case didWake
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
