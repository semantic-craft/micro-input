import Darwin
import Foundation

public enum IsolatedStartupProbe {
    @MainActor private static var startedUptimeNs: UInt64?
    @MainActor private static var didEmit = false

    nonisolated public static func isQABundleIdentifier(_ bundleIdentifier: String?) -> Bool {
        guard let bundleIdentifier else { return false }
        return bundleIdentifier == "com.semanticcraft.microinput.qa"
            || bundleIdentifier.hasPrefix("com.semanticcraft.microinput.qa.")
    }

    private static func trimTrailingSlashes(_ path: String) -> String {
        var result = path
        while result.count > 1 && result.hasSuffix("/") {
            result.removeLast()
        }
        return result
    }

    private static func pathIsWithin(_ candidate: String, base: String) -> Bool {
        let normCandidate = trimTrailingSlashes(candidate).lowercased()
        let normBase = trimTrailingSlashes(base).lowercased()
        guard !normBase.isEmpty else { return false }
        return normCandidate == normBase || normCandidate.hasPrefix(normBase + "/")
    }

    private static func isForbiddenPath(_ rawPath: String, homeDirectory: URL) -> Bool {
        guard rawPath.hasPrefix("/"), !rawPath.contains("\0") else {
            return true
        }
        let prodDir = homeDirectory
            .appendingPathComponent("Library/Application Support/MicroInput")
        let forbiddenBases: [String] = [
            "/tmp",
            "/private/tmp",
            prodDir.standardizedFileURL.path,
            prodDir.resolvingSymlinksInPath().path,
        ]
        let url = URL(fileURLWithPath: rawPath)
        let parent = url.deletingLastPathComponent()
        let candidates: [String] = [
            rawPath,
            url.standardizedFileURL.path,
            url.resolvingSymlinksInPath().path,
            parent.standardizedFileURL.path,
            parent.resolvingSymlinksInPath().path,
        ]
        for candidate in candidates {
            for base in forbiddenBases {
                if pathIsWithin(candidate, base: base) {
                    return true
                }
            }
        }
        return false
    }

    nonisolated public static func resolveEvidenceDirectory(
        bundleIdentifier: String?,
        environment: [String: String],
        homeDirectory: URL
    ) -> URL? {
        guard isQABundleIdentifier(bundleIdentifier) else {
            return nil
        }
        guard let auditLog = environment["MI_HOST_AUDIT_LOG"]?.trimmingCharacters(in: .whitespacesAndNewlines),
              !auditLog.isEmpty,
              let documentDir = environment["MI_DOCUMENT_DIR"]?.trimmingCharacters(in: .whitespacesAndNewlines),
              !documentDir.isEmpty
        else {
            return nil
        }
        guard !isForbiddenPath(auditLog, homeDirectory: homeDirectory),
              !isForbiddenPath(documentDir, homeDirectory: homeDirectory)
        else {
            return nil
        }
        let evidenceDir = URL(fileURLWithPath: auditLog).deletingLastPathComponent()
        guard !isForbiddenPath(evidenceDir.path, homeDirectory: homeDirectory) else {
            return nil
        }
        return evidenceDir
    }

    nonisolated public static func writeAtomically(
        _ data: Data,
        to evidenceDir: URL,
        fileName: String
    ) -> Bool {
        let pid = ProcessInfo.processInfo.processIdentifier
        let candidates = (0..<4).map { _ in
            ".app-ready.\(pid).\(UUID().uuidString).tmp"
        }
        return writeAtomically(data, to: evidenceDir, fileName: fileName, candidateTempNames: candidates)
    }

    nonisolated public static func writeAtomically(
        _ data: Data,
        to evidenceDir: URL,
        fileName: String,
        candidateTempNames: [String]
    ) -> Bool {
        var dirStat = stat()
        guard lstat(evidenceDir.path, &dirStat) == 0,
              (dirStat.st_mode & S_IFMT) == S_IFDIR
        else {
            return false
        }
        let targetURL = evidenceDir.appendingPathComponent(fileName)
        let flags = O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC
        for tempName in candidateTempNames {
            let tempURL = evidenceDir.appendingPathComponent(tempName)
            let tempPath = tempURL.path
            let fd = Darwin.open(tempPath, flags, mode_t(0o600))
            if fd < 0 {
                if errno == EEXIST || errno == ELOOP {
                    continue
                }
                return false
            }
            var fileStat = stat()
            if fstat(fd, &fileStat) != 0 || (fileStat.st_mode & S_IFMT) != S_IFREG {
                _ = Darwin.close(fd)
                _ = Darwin.unlink(tempPath)
                return false
            }
            let writeOK = data.withUnsafeBytes { rawBuf -> Bool in
                guard let base = rawBuf.baseAddress else { return data.isEmpty }
                var written = 0
                while written < data.count {
                    let count = Darwin.write(fd, base.advanced(by: written), data.count - written)
                    if count > 0 {
                        written += count
                    } else if count < 0 && errno == EINTR {
                        continue
                    } else {
                        return false
                    }
                }
                return true
            }
            let syncOK = writeOK && (Darwin.fsync(fd) == 0)
            let closeOK = (Darwin.close(fd) == 0)
            guard writeOK && syncOK && closeOK else {
                _ = Darwin.unlink(tempPath)
                return false
            }
            if Darwin.rename(tempPath, targetURL.path) != 0 {
                _ = Darwin.unlink(tempPath)
                return false
            }
            return true
        }
        return false
    }

    @MainActor
    public static func markLaunchStartIfIsolated() {
        guard startedUptimeNs == nil,
              resolveEvidenceDirectory(
                  bundleIdentifier: Bundle.main.bundleIdentifier,
                  environment: ProcessInfo.processInfo.environment,
                  homeDirectory: FileManager.default.homeDirectoryForCurrentUser
              ) != nil
        else {
            return
        }
        startedUptimeNs = DispatchTime.now().uptimeNanoseconds
    }

    @MainActor
    public static func emitWorkbenchReadyOnce() {
        guard !didEmit,
              let evidenceDir = resolveEvidenceDirectory(
                  bundleIdentifier: Bundle.main.bundleIdentifier,
                  environment: ProcessInfo.processInfo.environment,
                  homeDirectory: FileManager.default.homeDirectoryForCurrentUser
              )
        else {
            return
        }
        didEmit = true
        let nowNs = DispatchTime.now().uptimeNanoseconds
        let startNs = startedUptimeNs ?? nowNs
        let monotonicReadyMs = Double(nowNs >= startNs ? (nowNs - startNs) : 0) / 1_000_000.0
        let payload: [String: Any] = [
            "pid": Int(ProcessInfo.processInfo.processIdentifier),
            "ready_at_unix_ms": Int(Date().timeIntervalSince1970 * 1000),
            "monotonic_ready_ms": monotonicReadyMs,
            "trigger": "workbench_ready",
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys]) else {
            return
        }
        _ = writeAtomically(data, to: evidenceDir, fileName: "app-ready.json")
    }
}
