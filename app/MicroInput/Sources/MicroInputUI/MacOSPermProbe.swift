import ApplicationServices
import CoreFoundation
import CoreGraphics
import Darwin
import Foundation

public enum MacOSAccessibilityTrustState: String, Sendable, Equatable, Codable {
    case granted = "granted"
    case needsRestart = "needs_restart"
    case limited = "limited"
    case denied = "denied"
}

public struct MacOSPermProbeReport: Sendable, Equatable, Codable {
    public static let schemaV1 = "macos-perm-probe-v1"

    public let schema: String
    public let bundleId: String?
    public let axState: MacOSAccessibilityTrustState
    public let processTrusted: Bool
    public let allAppsTrusted: Bool
    public let postEventTrusted: Bool
    public let screenRecording: Bool
    public let inputMonitoring: Bool

    enum CodingKeys: String, CodingKey {
        case schema
        case bundleId = "bundle_id"
        case axState = "ax_state"
        case processTrusted = "process_trusted"
        case allAppsTrusted = "all_apps_trusted"
        case postEventTrusted = "post_event_trusted"
        case screenRecording = "screen_recording"
        case inputMonitoring = "input_monitoring"
    }

    public init(
        schema: String = MacOSPermProbeReport.schemaV1,
        bundleId: String?,
        axState: MacOSAccessibilityTrustState,
        processTrusted: Bool,
        allAppsTrusted: Bool,
        postEventTrusted: Bool,
        screenRecording: Bool,
        inputMonitoring: Bool
    ) {
        self.schema = schema
        self.bundleId = bundleId
        self.axState = axState
        self.processTrusted = processTrusted
        self.allAppsTrusted = allAppsTrusted
        self.postEventTrusted = postEventTrusted
        self.screenRecording = screenRecording
        self.inputMonitoring = inputMonitoring
    }

    public func encode(to encoder: Encoder) throws {
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(schema, forKey: .schema)
        try container.encode(bundleId, forKey: .bundleId)
        try container.encode(axState, forKey: .axState)
        try container.encode(processTrusted, forKey: .processTrusted)
        try container.encode(allAppsTrusted, forKey: .allAppsTrusted)
        try container.encode(postEventTrusted, forKey: .postEventTrusted)
        try container.encode(screenRecording, forKey: .screenRecording)
        try container.encode(inputMonitoring, forKey: .inputMonitoring)
    }
}

public enum MacOSPermProbe {
    public struct ParsedArgs: Sendable, Equatable {
        public let outputPath: String
        public let prompt: Bool

        public init(outputPath: String, prompt: Bool) {
            self.outputPath = outputPath
            self.prompt = prompt
        }
    }

    public static func isMacOS27_3OrNewer(major: Int, minor: Int) -> Bool {
        major > 27 || (major == 27 && minor >= 3)
    }

    public static func parseProductVersion(_ raw: String) -> (major: Int, minor: Int, patch: Int)? {
        let trimmed = raw.trimmingCharacters(
            in: .whitespacesAndNewlines.union(CharacterSet(charactersIn: "\0"))
        )
        guard !trimmed.isEmpty else {
            return nil
        }
        let parts = trimmed.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 2 || parts.count == 3,
              let major = Int(parts[0]), major >= 0,
              let minor = Int(parts[1]), minor >= 0
        else {
            return nil
        }
        let patch: Int
        if parts.count == 3 {
            guard let parsedPatch = Int(parts[2]), parsedPatch >= 0 else {
                return nil
            }
            patch = parsedPatch
        } else {
            patch = 0
        }
        return (major, minor, patch)
    }

    public static func currentProductVersion() -> (major: Int, minor: Int, patch: Int) {
        var buf = [CChar](repeating: 0, count: 64)
        var size = buf.count
        let rc = sysctlbyname("kern.osproductversion", &buf, &size, nil, 0)
        if rc == 0, size > 0 {
            let bytes = buf.prefix(size).prefix { $0 != 0 }.map { UInt8(bitPattern: $0) }
            if let str = String(bytes: bytes, encoding: .utf8),
               let parsed = parseProductVersion(str)
            {
                return parsed
            }
        }
        let ver = ProcessInfo.processInfo.operatingSystemVersion
        return (ver.majorVersion, ver.minorVersion, ver.patchVersion)
    }

    public static func evaluateAccessibilityTrustState(
        osMajor: Int,
        osMinor: Int,
        processTrusted: Bool,
        allAppsTrusted: Bool?,
        postEventTrusted: Bool
    ) -> MacOSAccessibilityTrustState {
        guard processTrusted else {
            return .denied
        }
        if isMacOS27_3OrNewer(major: osMajor, minor: osMinor) {
            guard allAppsTrusted == true else {
                return .limited
            }
            return postEventTrusted ? .granted : .needsRestart
        }
        return .granted
    }

    public static func parseArguments(_ arguments: [String]) throws -> ParsedArgs? {
        var outputPath: String?
        var prompt = false
        var idx = 0
        while idx < arguments.count {
            let arg = arguments[idx]
            if arg == "--macos-perm-probe" {
                idx += 1
                guard idx < arguments.count else {
                    throw NSError(
                        domain: "MacOSPermProbe",
                        code: 2,
                        userInfo: [NSLocalizedDescriptionKey: "missing value for --macos-perm-probe"]
                    )
                }
                let val = arguments[idx]
                guard !val.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                    throw NSError(
                        domain: "MacOSPermProbe",
                        code: 2,
                        userInfo: [NSLocalizedDescriptionKey: "value for --macos-perm-probe must not be empty"]
                    )
                }
                outputPath = val
            } else if arg.hasPrefix("--macos-perm-probe=") {
                let val = String(arg.dropFirst("--macos-perm-probe=".count))
                guard !val.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                    throw NSError(
                        domain: "MacOSPermProbe",
                        code: 2,
                        userInfo: [NSLocalizedDescriptionKey: "value for --macos-perm-probe must not be empty"]
                    )
                }
                outputPath = val
            } else if arg == "--prompt" {
                prompt = true
            }
            idx += 1
        }
        guard let outputPath else {
            return nil
        }
        return ParsedArgs(outputPath: outputPath, prompt: prompt)
    }

    private static func resolveCFStringSymbol(_ symbol: String, fallback: String) -> String {
        let rtldDefault = UnsafeMutableRawPointer(bitPattern: -2)
        var ptr = dlsym(rtldDefault, symbol)
        if ptr == nil {
            if let handle = dlopen(
                "/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices",
                RTLD_LAZY | RTLD_LOCAL
            ) {
                ptr = dlsym(handle, symbol)
            }
        }
        if let ptr {
            let cfPtr = ptr.assumingMemoryBound(to: Optional<Unmanaged<CFString>>.self)
            if let unmanaged = cfPtr.pointee {
                let cfStr = unmanaged.takeUnretainedValue()
                if CFGetTypeID(cfStr) == CFStringGetTypeID() {
                    return cfStr as String
                }
            }
        }
        return fallback
    }

    private static func checkInputMonitoringAccess() -> Bool {
        typealias IOHIDCheckAccessFn = @convention(c) (UInt32) -> UInt32
        let rtldDefault = UnsafeMutableRawPointer(bitPattern: -2)
        var ptr = dlsym(rtldDefault, "IOHIDCheckAccess")
        if ptr == nil {
            if let handle = dlopen(
                "/System/Library/Frameworks/IOKit.framework/IOKit",
                RTLD_LAZY | RTLD_LOCAL
            ) {
                ptr = dlsym(handle, "IOHIDCheckAccess")
            }
        }
        guard let ptr else {
            return false
        }
        let fn = unsafeBitCast(ptr, to: IOHIDCheckAccessFn.self)
        // kIOHIDRequestTypeListenEvent = 1, kIOHIDAccessTypeGranted = 0
        return fn(1) == 0
    }

    private static func buildAXOptions(prompt: Bool, includeAllAppsTarget: Bool) -> CFDictionary {
        let promptKey = resolveCFStringSymbol(
            "kAXTrustedCheckOptionPrompt",
            fallback: "AXTrustedCheckOptionPrompt"
        )
        if includeAllAppsTarget {
            let targetKey = resolveCFStringSymbol(
                "kAXTrustedCheckOptionTargetBundleIdentifier",
                fallback: "AXTrustedCheckOptionTargetBundleIdentifier"
            )
            let targetAll = resolveCFStringSymbol(
                "kAXTrustedCheckTargetAllApplications",
                fallback: "*"
            )
            return [
                promptKey: prompt,
                targetKey: targetAll,
            ] as CFDictionary
        }
        return [promptKey: prompt] as CFDictionary
    }

    @discardableResult
    public static func registerInRecentlyRequested() -> Bool {
        let ver = currentProductVersion()
        let includeTarget = isMacOS27_3OrNewer(major: ver.major, minor: ver.minor)
        return AXIsProcessTrustedWithOptions(
            buildAXOptions(prompt: true, includeAllAppsTarget: includeTarget)
        )
    }

    public static func collectReport(
        bundleId: String? = Bundle.main.bundleIdentifier,
        prompt: Bool = false
    ) -> MacOSPermProbeReport {
        if prompt {
            _ = registerInRecentlyRequested()
        }
        let ver = currentProductVersion()
        let is27_3Plus = isMacOS27_3OrNewer(major: ver.major, minor: ver.minor)
        let processTrusted = AXIsProcessTrusted()
        let allAppsTrustedOpt: Bool?
        if is27_3Plus {
            if processTrusted {
                allAppsTrustedOpt = AXIsProcessTrustedWithOptions(
                    buildAXOptions(prompt: false, includeAllAppsTarget: true)
                )
            } else {
                allAppsTrustedOpt = false
            }
        } else {
            allAppsTrustedOpt = nil
        }
        let postEventTrusted = CGPreflightPostEventAccess()
        let axState = evaluateAccessibilityTrustState(
            osMajor: ver.major,
            osMinor: ver.minor,
            processTrusted: processTrusted,
            allAppsTrusted: allAppsTrustedOpt,
            postEventTrusted: postEventTrusted
        )
        return MacOSPermProbeReport(
            bundleId: bundleId,
            axState: axState,
            processTrusted: processTrusted,
            allAppsTrusted: allAppsTrustedOpt ?? processTrusted,
            postEventTrusted: postEventTrusted,
            screenRecording: CGPreflightScreenCaptureAccess(),
            inputMonitoring: checkInputMonitoringAccess()
        )
    }

    public static func writeReportAtomically(_ report: MacOSPermProbeReport, toPath path: String) throws {
        let url = URL(fileURLWithPath: path)
        let parent = url.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: true)
        var data = try JSONEncoder().encode(report)
        data.append(0x0A)
        try data.write(to: url, options: .atomic)
    }

    public static func maybeHandleCommandLine(_ arguments: [String]) -> Int32? {
        let parsed: ParsedArgs?
        do {
            parsed = try parseArguments(Array(arguments.dropFirst()))
        } catch {
            FileHandle.standardError.write(
                Data("macos-perm-probe argument error: \(error.localizedDescription)\n".utf8)
            )
            return 2
        }
        guard let parsed else {
            return nil
        }
        let report = collectReport(bundleId: Bundle.main.bundleIdentifier, prompt: parsed.prompt)
        do {
            try writeReportAtomically(report, toPath: parsed.outputPath)
            return 0
        } catch {
            FileHandle.standardError.write(
                Data("macos-perm-probe failed to write \(parsed.outputPath): \(error.localizedDescription)\n".utf8)
            )
            return 1
        }
    }
}
