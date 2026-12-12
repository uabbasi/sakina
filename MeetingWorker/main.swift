import Foundation
import OSLog
import Security

private let log = Logger(subsystem: HermesMeetingService.identifier, category: "worker")

private final class Worker: NSObject, HermesMeetingIPC {
    private let queue = DispatchQueue(label: HermesMeetingService.identifier)
    private let lock = NSLock()
    private var active = true
    private var child: Process?

    func perform(_ request: Data, withReply reply: @escaping (Data?) -> Void) {
        guard !request.isEmpty, request.count <= HermesMeetingService.limit else { reply(nil); return }
        queue.async {
            do { reply(try self.run(request)) }
            catch {
                let failure = error as NSError
                log.error("Worker failed with \(failure.domain, privacy: .public) \(failure.code).")
                reply(nil)
            }
        }
    }

    func invalidate() {
        lock.withLock {
            active = false
            if let child, child.isRunning { child.terminate() }
        }
    }

    private func run(_ request: Data) throws -> Data {
        guard let resources = Bundle.main.resourceURL else { throw CocoaError(.fileNoSuchFile) }
        let helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/Hermes/bin/python3")
        let script = resources.appendingPathComponent("HermesRuntime/run.py")
        let input = Pipe(), output = Pipe(), process = Process()
        process.executableURL = helper
        process.arguments = ["-I", "-B", "-S", script.path, "--meeting"]
        process.currentDirectoryURL = script.deletingLastPathComponent()
        process.environment = ["LANG": "en_US.UTF-8", "HOME": "/dev/null", "HERMES_HOME": "/dev/null"]
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        try lock.withLock {
            guard active, child == nil else { throw CocoaError(.userCancelled) }
            try process.run()
            child = process
        }
        let timeout = DispatchWorkItem { if process.isRunning { process.terminate() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + HermesMeetingService.timeout, execute: timeout)
        defer {
            timeout.cancel()
            if process.isRunning { process.terminate() }
            process.waitUntilExit()
        }
        let writer = input.fileHandleForWriting
        defer { try? writer.close() }
        _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
        try writer.write(contentsOf: request)
        try writer.close()
        var result = Data()
        while let piece = try output.fileHandleForReading.read(upToCount: 4096), !piece.isEmpty {
            guard result.count + piece.count <= HermesMeetingService.limit else { throw CocoaError(.fileReadCorruptFile) }
            result.append(piece)
        }
        process.waitUntilExit()
        guard process.terminationStatus == 0 else { throw CocoaError(.fileReadCorruptFile) }
        return result
    }
}

private final class Listener: NSObject, NSXPCListenerDelegate {
    private let isolated: Bool = {
        guard let task = SecTaskCreateFromSelf(nil),
              SecTaskCopyValueForEntitlement(task, "com.apple.security.app-sandbox" as CFString, nil) as? Bool == true
        else { return false }
        let extraAccess = [
            "inherit", "network.client", "network.server", "application-groups",
            "files.user-selected.read-only", "files.user-selected.read-write",
            "files.bookmarks.app-scope", "files.bookmarks.document-scope",
            "temporary-exception.files.absolute-path.read-only", "temporary-exception.files.absolute-path.read-write",
            "temporary-exception.files.home-relative-path.read-only", "temporary-exception.files.home-relative-path.read-write",
        ]
        return extraAccess.allSatisfy {
            SecTaskCopyValueForEntitlement(task, ("com.apple.security." + $0) as CFString, nil) == nil
        }
    }()

    func listener(_ listener: NSXPCListener, shouldAcceptNewConnection connection: NSXPCConnection) -> Bool {
        guard isolated else {
            log.error("Worker signing grants unexpected sandbox access.")
            return false
        }
        let worker = Worker()
        connection.exportedInterface = NSXPCInterface(with: HermesMeetingIPC.self)
        connection.exportedObject = worker
        connection.invalidationHandler = { worker.invalidate() }
        connection.resume()
        return true
    }
}

private let delegate = Listener()
let listener = NSXPCListener.service()
listener.delegate = delegate
listener.resume()
