import Foundation
import SakinaCore

/// Private pipes connect Sakina to its own Signal linked device. No TCP listener or personal Signal database.
@MainActor final class CoachSignal {
    private let process = Process()
    private let input = Pipe()
    private var callers: [String: CheckedContinuation<Any, Error>] = [:]
    private var deadlines: [String: Task<Void, Never>] = [:]
    private var closed = false
    private let receive: ([String: Any]) -> Void
    private let ended: () -> Void

    static var available: Bool {
        #if arch(arm64)
        return FileManager.default.isExecutableFile(atPath: program.path)
        #else
        return false
        #endif
    }

    private static var program: URL { Bundle.main.bundleURL.appending(path: "Contents/PlugIns/SakinaSignal.jre/Contents/Home/bin/java") }
    static func directory(_ id: UUID) -> URL { URL.applicationSupportDirectory.appending(path: "Sakina/Signal/" + id.uuidString) }

    init(id: UUID, receive: @escaping ([String: Any]) -> Void, ended: @escaping () -> Void) throws {
        guard Self.available else { throw MessengerError.unavailable }
        self.receive = receive
        self.ended = ended
        var directory = Self.directory(id)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var options = URLResourceValues()
        options.isExcludedFromBackup = true
        try directory.setResourceValues(options)
        let output = Pipe()
        process.executableURL = Self.program
        let native = Bundle.main.bundleURL.appending(path: "Contents/Frameworks/Signal").path
        let jars = Bundle.main.bundleURL.appending(path: "Contents/Resources/Signal/lib/*").path
        process.environment = ["LANG": "en_US.UTF-8", "HOME": directory.path, "TMPDIR": FileManager.default.temporaryDirectory.path]
        process.arguments = ["-Djava.library.path=" + native, "-Dorg.sqlite.lib.path=" + native,
                             "-XX:-UsePerfData", "-Xmx256m", "--enable-native-access=ALL-UNNAMED",
                             "-cp", jars, "org.asamk.signal.Main", "--data-dir", directory.path, "jsonRpc",
                             "--ignore-attachments", "--ignore-avatars", "--ignore-stickers", "--ignore-stories", "--receive-mode", "manual"]
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        _ = fcntl(input.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
        try process.run()
        Task.detached { [weak self] in
            let reader = output.fileHandleForReading
            var buffer = Data()
            var chunk = [UInt8](repeating: 0, count: 16_384)
            while true {
                let count = Darwin.read(reader.fileDescriptor, &chunk, chunk.count)
                if count == -1 && errno == EINTR { continue }
                guard count > 0 else { break }
                buffer.append(contentsOf: chunk.prefix(count))
                while let newline = buffer.firstIndex(of: 10) {
                    let data = buffer.prefix(upTo: newline)
                    buffer.removeSubrange(...newline)
                    if let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                        await self?.read(json)
                    }
                }
                if buffer.count > 2_097_152 { break }
            }
            await self?.stop()
        }
    }

    private func read(_ json: [String: Any]) {
        guard !closed else { return }
        if let id = json["id"] as? String, let callback = callers.removeValue(forKey: id) {
            deadlines.removeValue(forKey: id)?.cancel()
            if json["error"] == nil, let result = json["result"] { callback.resume(returning: result) }
            else { callback.resume(throwing: MessengerError.response) }
        } else if json["method"] as? String == "receive" { receive(json) }
    }

    func call(_ method: String, _ params: [String: Any] = [:], timeout: UInt64 = 40) async throws -> Any {
        guard !closed, process.isRunning else { throw MessengerError.response }
        let id = UUID().uuidString
        var data = try JSONSerialization.data(withJSONObject: ["jsonrpc": "2.0", "id": id, "method": method, "params": params])
        data.append(10)
        return try await withCheckedThrowingContinuation { continuation in
            callers[id] = continuation
            deadlines[id] = Task { [weak self] in
                try? await Task.sleep(nanoseconds: timeout * 1_000_000_000)
                guard !Task.isCancelled, let self else { return }
                deadlines.removeValue(forKey: id)
                callers.removeValue(forKey: id)?.resume(throwing: MessengerError.response)
            }
            do { try input.fileHandleForWriting.write(contentsOf: data) }
            catch { stop() }
        }
    }

    func stop() {
        guard !closed else { return }
        closed = true
        try? input.fileHandleForWriting.close()
        if process.isRunning { process.terminate() }
        for timer in deadlines.values { timer.cancel() }
        deadlines.removeAll()
        for waiter in callers.values { waiter.resume(throwing: MessengerError.response) }
        callers.removeAll()
        ended()
    }
}
