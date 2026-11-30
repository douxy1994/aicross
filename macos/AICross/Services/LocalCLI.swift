import Darwin
import Foundation

enum LocalCLI {
    /// The branded application is the current installation location. Keep the
    /// old bundle path as a read-only compatibility probe for existing links.
    static let installedEngine = URL(fileURLWithPath: "/Applications/AI Cross.app/Contents/Resources/aicross-engine")
    static let legacyInstalledEngine = URL(fileURLWithPath: "/Applications/aicross.app/Contents/Resources/aicross-engine")

    static func executable(_ url: URL) -> Bool {
        var directory: ObjCBool = false
        return FileManager.default.fileExists(atPath: url.path, isDirectory: &directory)
            && !directory.boolValue && FileManager.default.isExecutableFile(atPath: url.path)
    }

    static func preferredEngine(bundled: URL?) -> URL? {
        [installedEngine, bundled, legacyInstalledEngine].compactMap { $0 }.first(where: executable)
    }

    static func installedPath(home: URL, bundled: URL?) -> String? {
        let engines = [installedEngine, legacyInstalledEngine, bundled].compactMap { $0 }.filter(executable)
            .map { $0.resolvingSymlinksInPath().standardizedFileURL }
        for cli in [home.appendingPathComponent(".local/bin/aicross"),
                    URL(fileURLWithPath: "/opt/homebrew/bin/aicross"), URL(fileURLWithPath: "/usr/local/bin/aicross")]
        where executable(cli) {
            if engines.contains(cli.resolvingSymlinksInPath().standardizedFileURL) || respondsToVersion(cli) {
                return cli.path
            }
        }
        return nil
    }

    /// Repair only the link created by an older branded application. A link to
    /// an arbitrary executable, a directory, or a dangling path is left alone
    /// during startup; explicit installation still uses `install` below.
    static func repairLegacyLinkIfNeeded(home: URL, bundled: URL?, installed: URL = installedEngine) throws -> Bool {
        let link = home.appendingPathComponent(".local/bin/aicross")
        let fm = FileManager.default
        guard let rawDestination = try? fm.destinationOfSymbolicLink(atPath: link.path) else {
            return false
        }
        let destination = URL(fileURLWithPath: rawDestination, relativeTo: link.deletingLastPathComponent())
            .standardizedFileURL
            .resolvingSymlinksInPath()
        let legacy = legacyInstalledEngine.standardizedFileURL.resolvingSymlinksInPath()
        guard destination == legacy,
              let replacement = [installed, bundled].compactMap({ $0 }).first(where: executable) else {
            return false
        }
        try install(home: home, engine: replacement)
        return true
    }

    private static func respondsToVersion(_ url: URL) -> Bool {
        let proc = Process(), pipe = Pipe(), done = DispatchSemaphore(value: 0)
        proc.executableURL = url
        proc.arguments = ["--version"]
        proc.standardInput = FileHandle.nullDevice
        proc.standardOutput = pipe
        proc.standardError = FileHandle.nullDevice
        proc.terminationHandler = { _ in done.signal() }
        do { try proc.run() } catch { return false }
        guard done.wait(timeout: .now() + 2) == .success else {
            if proc.isRunning { kill(proc.processIdentifier, SIGKILL) }
            return false
        }
        guard proc.terminationStatus == 0 else { return false }
        let reader = pipe.fileHandleForReading
        _ = fcntl(reader.fileDescriptor, F_SETFL, O_NONBLOCK)
        guard let data = try? reader.read(upToCount: 256) else { return false }
        return String(decoding: data, as: UTF8.self).hasPrefix("aicross ")
    }

    static func install(home: URL, engine: URL) throws {
        guard executable(engine) else { throw EngineError.missingEngineBinary }
        let fm = FileManager.default
        let bin = home.appendingPathComponent(".local/bin", isDirectory: true)
        try fm.createDirectory(at: bin, withIntermediateDirectories: true)
        let link = bin.appendingPathComponent("aicross")
        let temp = bin.appendingPathComponent(".aicross-\(UUID().uuidString)")
        try fm.createSymbolicLink(at: temp, withDestinationURL: engine)
        defer { try? fm.removeItem(at: temp) }
        // 同目录原子替换，可修复失效链接，且不会递归删除同名目录。
        guard rename(temp.path, link.path) == 0 else { throw posixError() }
        try appendPathIfNeeded(to: home.appendingPathComponent(".zshrc"))
    }

    private static func posixError() -> NSError {
        NSError(domain: NSPOSIXErrorDomain, code: Int(errno))
    }

    private static func appendPathIfNeeded(to url: URL) throws {
        // 只追加，不替换已有文件或符号链接，不把用户的 shell 配置写进日志。
        let fd = open(url.path, O_RDWR | O_CREAT | O_APPEND | O_NONBLOCK, 0o600)
        guard fd >= 0 else { throw posixError() }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? file.close() }
        var info = stat()
        guard fstat(fd, &info) == 0, (info.st_mode & S_IFMT) == S_IFREG else {
            throw EngineError.commandFailed("终端配置不是普通文件。")
        }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else { throw posixError() }
        let contents = try file.readToEnd() ?? Data()
        if contents.range(of: Data(".local/bin".utf8)) == nil {
            try file.write(contentsOf: Data("\n# aicross CLI\nexport PATH=\"$HOME/.local/bin:$PATH\"\n".utf8))
        }
    }
}
