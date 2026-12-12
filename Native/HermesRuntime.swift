import CryptoKit
import Foundation
import SakinaCore
import SwiftUI

/// The bundled Hermes tool registry runs only after the owner opts in.
enum HermesRuntime {
    static let preference = "hermes.useLocalTools"
    static let revision = "6005aa1fd9aac8b1024ace50fec8cd1c85a04bae"
    static let title = "Hermes Agent 0.21.3"
    private static var meetingBundle: URL {
        Bundle.main.bundleURL.appendingPathComponent("Contents/XPCServices/HermesMeetingWorker.xpc")
    }
    private static var executable: URL {
        meetingBundle.appendingPathComponent("Contents/Helpers/Hermes/bin/python3")
    }
    private static var script: URL {
        HermesExchange.connectorURL.deletingLastPathComponent().appendingPathComponent("HermesRuntime/run.py")
    }
    static let available: Bool = {
        #if arch(arm64)
        struct Manifest: Decodable { var revision: String; var sha256: [String: String] }
        let root = script.deletingLastPathComponent()
        guard FileManager.default.isExecutableFile(atPath: executable.path),
              FileManager.default.isReadableFile(atPath: script.path),
              let data = try? Data(contentsOf: root.appendingPathComponent("upstream.json")),
              let manifest = try? JSONDecoder().decode(Manifest.self, from: data),
              manifest.revision == revision, !manifest.sha256.isEmpty else { return false }
        return manifest.sha256.allSatisfy { path, expected in
            guard let contents = try? Data(contentsOf: root.appendingPathComponent("upstream").appendingPathComponent(path)) else { return false }
            return SHA256.hash(data: contents).map { String(format: "%02x", $0) }.joined() == expected
        }
        #else
        return false
        #endif
    }()
    static var meetingAvailable: Bool {
        available && FileManager.default.isReadableFile(atPath: meetingBundle.appendingPathComponent("Contents/Info.plist").path)
    }
    @MainActor private static var meetingJob: UUID?

    @MainActor static func claimMeeting(_ id: UUID) -> Bool {
        guard meetingJob == nil else { return false }
        meetingJob = id
        return true
    }

    @MainActor static func releaseMeeting(_ id: UUID) {
        if meetingJob == id { meetingJob = nil }
    }

    enum Issue: LocalizedError {
        case unavailable, failed, changed
        var errorDescription: String? {
            switch self {
            case .unavailable: "The optional Hermes tools are unavailable in this copy of Sakina. Canvas and Today still work."
            case .failed: "Hermes couldn’t finish the local check. You can try again or use Sakina directly."
            case .changed: "The skill returned different source data. Sakina discarded the result."
            }
        }
    }

    static func check() async throws {
        let reply = try await call(["op": "check"])
        guard reply["engine"] as? String == "Hermes Agent", reply["skill"] as? String == "canvas",
              reply["revision"] as? String == revision else { throw Issue.failed }
    }

    static func readBrief(_ facts: [String]) async throws -> [String] {
        let reply = try await call(["op": "brief", "facts": facts])
        guard let returned = reply["facts"] as? [String], returned == facts else { throw Issue.changed }
        return returned
    }

    struct MeetingItem: Identifiable {
        enum Kind: String {
            case decision, question, nextStep = "next_step", finding
            var title: String {
                switch self {
                case .decision: "Decision"
                case .question: "Open question"
                case .nextStep: "Next step"
                case .finding: "Source finding"
                }
            }
        }
        var id: String { kind.rawValue }
        let kind: Kind
        let quote: String
    }

    @MainActor static func prepareMeeting(title: String, excerpt: String) async throws -> (instructions: String, prompt: String) {
        let reply = try await call(["op": "prepare", "title": title, "excerpt": excerpt], meeting: true)
        guard reply["recipe"] as? String == "meeting-action-items", reply["revision"] as? String == revision,
              let instructions = reply["instructions"] as? String, instructions.utf8.count <= 4096,
              let prompt = reply["prompt"] as? String,
              let payload = try JSONSerialization.jsonObject(with: Data(prompt.utf8)) as? [String: String],
              payload.count == 2, payload["title"]?.utf8.elementsEqual(title.utf8) == true,
              payload["excerpt"]?.utf8.elementsEqual(excerpt.utf8) == true else { throw Issue.changed }
        return (instructions, prompt)
    }

    @MainActor static func finishMeeting(title: String, excerpt: String, response: String) async throws -> [MeetingItem] {
        let reply = try await call(["op": "finish", "title": title, "excerpt": excerpt, "reply": response], meeting: true)
        guard let items = reply["items"] as? [[String: String]], items.count <= 4,
              Set(items.compactMap { $0["kind"] }).count == items.count else { throw Issue.changed }
        return try items.map { item in
            guard item.count == 2, let label = item["kind"], let kind = MeetingItem.Kind(rawValue: label),
                  let quote = item["quote"], ReviewedExcerpt.isValid(quote, within: excerpt)
            else { throw Issue.changed }
            return MeetingItem(kind: kind, quote: quote)
        }
    }

    static func readCourse(_ course: CanvasCourse, assignments: [CanvasAssignment]) async throws -> [CanvasAssignment] {
        let formatter = ISO8601DateFormatter()
        let rows: [[String: Any]] = assignments.map { item in
            ["id": item.id, "name": item.name, "due_at": item.dueAt.map { formatter.string(from: $0) } as Any? ?? NSNull(),
             "html_url": item.url.absoluteString]
        }
        let reply = try await call(["op": "canvas", "course": ["id": course.id, "name": course.name], "assignments": rows])
        guard let returned = reply["assignments"] as? [[String: Any]],
              NSArray(array: returned).isEqual(to: rows) else { throw Issue.changed }
        return try zip(returned, assignments).map { row, source in
            guard let id = row["id"] as? Int, let name = row["name"] as? String,
                  let link = row["html_url"] as? String, let url = URL(string: link) else { throw Issue.changed }
            return CanvasAssignment(id: id, name: name, dueAt: (row["due_at"] as? String).flatMap(formatter.date(from:)),
                                    url: url, allDay: source.allDay)
        }
    }

    @MainActor private static func call(_ request: [String: Any], meeting: Bool = false) async throws -> [String: Any] {
        guard meeting ? meetingAvailable : available else { throw Issue.unavailable }
        let bytes = try JSONSerialization.data(withJSONObject: request)
        let limit = meeting ? HermesMeetingService.limit : 1_048_576
        guard bytes.count <= limit else { throw Issue.failed }
        let tool: String? = switch request["op"] as? String {
        case "brief": "Morning brief"
        case "canvas": "Canvas assignments"
        case "prepare" where meeting: "Meeting prep · Prepare"
        case "finish" where meeting: "Meeting prep · Check evidence"
        default: nil
        }
        let receipt = try tool.map { try AIActivity.shared.beginHermesTool(source: $0, request: String(decoding: bytes, as: UTF8.self)) }
        var response: String?
        defer {
            if let receipt { AIActivity.shared.finishLocal(receipt, model: nil, response: response) }
        }
        let data = try await (meeting ? callMeetingService(bytes) : launch(bytes, limit: limit))
        try Task.checkCancellation()
        guard let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else { throw Issue.failed }
        response = String(decoding: data, as: UTF8.self)
        return object
    }

    private static func launch(_ bytes: Data, limit: Int) async throws -> Data {
        let program = executable, entry = script
        let process = Process()
        try Task.checkCancellation()
        let worker = Task.detached(priority: .userInitiated) { () throws -> Data in
            try Task.checkCancellation()
            let input = Pipe(), output = Pipe()
            process.executableURL = program
            process.arguments = ["-I", "-B", "-S", entry.path]
            process.currentDirectoryURL = entry.deletingLastPathComponent()
            process.environment = ["LANG": "en_US.UTF-8", "HOME": "/dev/null", "HERMES_HOME": "/dev/null"]
            process.standardInput = input
            process.standardOutput = output
            process.standardError = FileHandle.nullDevice
            try process.run()
            let timeout = DispatchWorkItem { if process.isRunning { process.terminate() } }
            DispatchQueue.global().asyncAfter(deadline: .now() + 8, execute: timeout)
            defer {
                timeout.cancel()
                if process.isRunning { process.terminate() }
                process.waitUntilExit()
            }
            try Task.checkCancellation()
            let writer = input.fileHandleForWriting
            _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
            do { try writer.write(contentsOf: bytes); try writer.close() }
            catch { try? writer.close(); throw Issue.failed }
            var reply = Data()
            while let part = try output.fileHandleForReading.read(upToCount: 16_384), !part.isEmpty {
                guard reply.count + part.count <= limit else { throw Issue.failed }
                reply.append(part)
            }
            process.waitUntilExit()
            guard process.terminationStatus == 0 else { throw Issue.failed }
            return reply
        }
        return try await withTaskCancellationHandler { try await worker.value } onCancel: {
            worker.cancel()
            if process.isRunning { process.terminate() }
        }
    }

    private final class MeetingReply: @unchecked Sendable {
        private let lock = NSLock()
        private var continuation: CheckedContinuation<Data, Error>?

        init(_ continuation: CheckedContinuation<Data, Error>) { self.continuation = continuation }

        func receive(_ data: Data?) {
            let pending = lock.withLock {
                defer { continuation = nil }
                return continuation
            }
            if let data, !data.isEmpty, data.count <= HermesMeetingService.limit { pending?.resume(returning: data) }
            else { pending?.resume(throwing: Issue.failed) }
        }
    }

    private static func callMeetingService(_ bytes: Data) async throws -> Data {
        let connection = NSXPCConnection(serviceName: HermesMeetingService.identifier)
        connection.remoteObjectInterface = NSXPCInterface(with: HermesMeetingIPC.self)
        defer { connection.invalidate() }
        return try await withTaskCancellationHandler {
            try Task.checkCancellation()
            return try await withCheckedThrowingContinuation { continuation in
                let reply = MeetingReply(continuation)
                connection.invalidationHandler = { reply.receive(nil) }
                connection.interruptionHandler = { reply.receive(nil) }
                connection.resume()
                let proxy = connection.remoteObjectProxyWithErrorHandler { _ in reply.receive(nil) } as? HermesMeetingIPC
                guard let proxy else { reply.receive(nil); return }
                let timeout = DispatchWorkItem { reply.receive(nil) }
                DispatchQueue.global().asyncAfter(deadline: .now() + HermesMeetingService.timeout + 2, execute: timeout)
                proxy.perform(bytes) { data in
                    timeout.cancel()
                    reply.receive(data)
                }
            }
        } onCancel: {
            connection.invalidate()
        }
    }
}

struct HermesPreferences: View {
    @AppStorage(HermesRuntime.preference) private var enabled = false
    @State private var checking = false
    @State private var issue: String?
    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Label("Optional Hermes tools", systemImage: "puzzlepiece.extension")
                .font(.headline).accessibilityAddTraits(.isHeader)
            Text("Use Hermes on this Mac with Canvas, a morning brief or meeting prep. You choose when it runs.")
                .foregroundStyle(.secondary)
            if HermesRuntime.available {
                HStack {
                    Button(enabled ? "Turn off Hermes" : "Turn on Hermes") {
                        if enabled { enabled = false; issue = nil }
                        else {
                            checking = true
                            Task {
                                defer { checking = false }
                                do { try await HermesRuntime.check(); enabled = true; issue = nil }
                                catch { issue = error.localizedDescription }
                            }
                        }
                    }.disabled(checking).accessibilityIdentifier("hermes.toggle")
                    if checking { ProgressView().controlSize(.small) }
                    else { Text(enabled ? "On · " + HermesRuntime.title : "Off").foregroundStyle(.secondary) }
                }
            } else { Text(HermesRuntime.Issue.unavailable.localizedDescription).font(.callout) }
            if let issue { Text(issue).font(.callout) }
        }
    }
}
