import Combine
import Foundation
import SakinaCore

private struct QwenError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

final class QwenDownload: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    private let expectedBytes: Int64
    private let destination: URL
    private let completion: CheckedContinuation<Void, Error>
    let update: @Sendable (Double) -> Void
    // URLSession invokes this delegate on its serial callback queue.
    private var reported: Int64 = 0
    private var staged = false
    private var failure: Error?

    init(to destination: URL, expectedBytes: Int64, completion: CheckedContinuation<Void, Error>, update: @escaping @Sendable (Double) -> Void) {
        self.expectedBytes = expectedBytes
        self.destination = destination
        self.completion = completion
        self.update = update
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask,
                    didWriteData bytesWritten: Int64, totalBytesWritten: Int64,
                    totalBytesExpectedToWrite: Int64) {
        if totalBytesWritten > expectedBytes {
            failure = LocalModelArtifact.Problem.integrity
            downloadTask.cancel()
            return
        }
        guard totalBytesWritten == expectedBytes || totalBytesWritten - reported >= expectedBytes / 200 else { return }
        reported = totalBytesWritten
        update(Double(totalBytesWritten) / Double(expectedBytes))
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        guard (downloadTask.response as? HTTPURLResponse)?.statusCode == 200 else {
            failure = QwenError(message: "The model host could not deliver the file. Try the download again.")
            return
        }
        do {
            try FileManager.default.moveItem(at: location, to: destination)
            staged = true
        } catch { failure = error }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        defer { session.finishTasksAndInvalidate() }
        if let error = failure ?? error { completion.resume(throwing: error) }
        else if staged { completion.resume() }
        else { completion.resume(throwing: LocalModelArtifact.Problem.integrity) }
    }
}

@MainActor
final class QwenModel: ObservableObject {
    enum State: Equatable {
        case missing, downloading(Double), verifying, ready, damaged
    }

    @Published private(set) var state: State
    @Published private(set) var issue: String?
    private(set) var unavailableReason: String?
    private let file: URL
    private let helper: URL
    private var download: Task<Void, Never>?
    private var networkTask: URLSessionDownloadTask?
    private var downloadID: UUID?
    private var verified = false
    private var generation: (id: UUID, task: Task<LocalGeneration, Error>)?

    let artifact: LocalModelArtifact

    init(artifact: LocalModelArtifact = .qwen) {
        self.artifact = artifact
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        file = support.appendingPathComponent("Sakina/Models").appendingPathComponent(artifact.filename)
        helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/llama-completion")
        if FileManager.default.fileExists(atPath: file.path) {
            let bytes = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize
            state = bytes == Int(artifact.byteCount) ? .ready : .damaged
        } else {
            state = .missing
        }
        #if arch(arm64)
        if ProcessInfo.processInfo.physicalMemory < 8 * 1_073_741_824 {
            unavailableReason = "This model needs an Apple silicon Mac with at least 8 GB of memory."
        } else if !FileManager.default.isExecutableFile(atPath: helper.path) {
            unavailableReason = "This copy of Sakina does not include the local model engine."
        }
        #else
        unavailableReason = "This local model runs on Apple silicon."
        #endif
    }

    func install() {
        guard state == .missing, download == nil, unavailableReason == nil else { return }
        issue = nil
        let id = UUID()
        downloadID = id
        state = .downloading(0)
        download = Task { [self] in
            defer { download = nil; downloadID = nil; networkTask = nil }
            do {
                let folder = file.deletingLastPathComponent()
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                let space = try folder.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
                let required = artifact.byteCount * 2 + 256_000_000
                if let bytes = space.volumeAvailableCapacityForImportantUsage, bytes < required {
                    let size = ByteCountFormatter.string(fromByteCount: required, countStyle: .file)
                    throw QwenError(message: "Free \(size) of disk space, then try the download again.")
                }
                let config = URLSessionConfiguration.ephemeral
                config.httpShouldSetCookies = false
                config.urlCredentialStorage = nil
                config.timeoutIntervalForRequest = 60
                config.timeoutIntervalForResource = 3600
                let staging = try FileManager.default.url(for: .itemReplacementDirectory, in: .userDomainMask,
                                                          appropriateFor: folder, create: true)
                defer { try? FileManager.default.removeItem(at: staging) }
                let temp = staging.appendingPathComponent(artifact.filename)
                try Task.checkCancellation()
                try await AIActivity.shared.contact(artifact == .gemma ? .downloadGemma : .downloadQwen) {
                    try await withCheckedThrowingContinuation { completion in
                        let delegate = QwenDownload(to: temp, expectedBytes: artifact.byteCount, completion: completion) { [weak self] fraction in
                            Task { @MainActor in
                                guard let self, self.downloadID == id, case let .downloading(previous) = self.state,
                                      fraction > previous else { return }
                                self.state = .downloading(fraction)
                            }
                        }
                        let session = URLSession(configuration: config, delegate: delegate, delegateQueue: nil)
                        let transfer = session.downloadTask(with: artifact.source)
                        networkTask = transfer
                        transfer.resume()
                    }
                }
                try Task.checkCancellation()
                state = .verifying
                try await artifact.verify(temp)
                try Task.checkCancellation()
                try FileManager.default.moveItem(at: temp, to: file)
                var modelFolder = folder
                var values = URLResourceValues()
                values.isExcludedFromBackup = true
                try? modelFolder.setResourceValues(values)
                verified = true
                state = .ready
            } catch {
                state = .missing
                issue = Task.isCancelled ? nil : error.localizedDescription
            }
        }
    }

    func cancelInstall() {
        download?.cancel()
        networkTask?.cancel()
    }

    func remove() {
        guard state == .ready || state == .damaged else { return }
        generation?.task.cancel()
        do {
            try FileManager.default.removeItem(at: file)
            verified = false
            state = .missing
            issue = nil
        } catch { issue = error.localizedDescription }
    }

    func reply(prompt: String, purpose: AILocalPurpose) async -> LocalAnswer.Reply {
        guard state == .ready, unavailableReason == nil else {
            return .unavailable(unavailableReason ?? "\(artifact.name) is unavailable. You can manage it in AI settings.")
        }
        do {
            while let prior = generation {
                if purpose != .summary { prior.task.cancel() }
                _ = await prior.task.result
                if generation?.id == prior.id { generation = nil }
                try Task.checkCancellation()
            }
            try Task.checkCancellation()
            guard state == .ready else { return .unavailable("\(artifact.name) is unavailable on this Mac.") }
            let id = UUID()
            let job = Task {
                if !verified {
                    try await artifact.verify(file)
                    try Task.checkCancellation()
                    verified = true
                }
                let start = ContinuousClock.now
                let text = try await Self.generate(prompt: prompt, weights: file, engine: helper, purpose: purpose)
                return LocalGeneration(text: text, model: artifact.displayName, elapsed: start.duration(to: .now))
            }
            generation = (id, job)
            defer { if generation?.id == id { generation = nil } }
            let answer = try await withTaskCancellationHandler(operation: { try await job.value }, onCancel: { job.cancel() })
            return .generated(answer)
        } catch {
            if case LocalModelArtifact.Problem.integrity = error {
                state = .damaged
                issue = error.localizedDescription
            }
            return .failed(error is CancellationError ? "\(artifact.name)’s answer was interrupted." : "\(artifact.name) could not write an answer.")
        }
    }

    static func generate(prompt: String, weights: URL, engine: URL, purpose: AILocalPurpose) async throws -> String {
        let extended = purpose == .hermesSkill || purpose == .coach || purpose == .hermesMeeting || purpose == .moduleHelp
        let contextSize = extended ? LocalModelArtifact.skillContextSize : 2048
        let replyTokens = extended ? LocalModelArtifact.skillReplyTokens : 96
        let process = Process(), input = Pipe(), output = Pipe()
        process.executableURL = engine
        process.arguments = ["--model", weights.path, "--file", "/dev/stdin", "--no-conversation",
                             "--no-display-prompt", "--no-escape", "--simple-io", "--no-warmup",
                             "--temp", "0", "--seed", "1", "--ctx-size", String(contextSize), "--predict", String(replyTokens), "--threads", "4"]
        process.environment = ["LANG": "en_US.UTF-8"]
        // llama.cpp --file strips one final newline. Preserve the model’s exact turn delimiter.
        try input.fileHandleForWriting.write(contentsOf: Data((prompt + "\n").utf8))
        try input.fileHandleForWriting.close()
        process.standardInput = input.fileHandleForReading
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        let status: Int32 = try await withTaskCancellationHandler {
            try Task.checkCancellation()
            return try await withCheckedThrowingContinuation { continuation in
                process.terminationHandler = { continuation.resume(returning: $0.terminationStatus) }
                do { try process.run() } catch { continuation.resume(throwing: error) }
            }
        } onCancel: {
            Task { @MainActor in if process.isRunning { process.terminate() } }
        }
        try Task.checkCancellation()
        guard status == 0 else { throw QwenError(message: "The local engine stopped.") }
        let data = try output.fileHandleForReading.readToEnd() ?? Data()
        var text = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        if text.hasSuffix("[end of text]") { text.removeLast("[end of text]".count) }
        text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { throw QwenError(message: "The local engine returned an empty answer.") }
        return text
    }
}
