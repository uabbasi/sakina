import Foundation
import FoundationModels
import SakinaCore

struct LocalGeneration {
    let text: String
    let model: String
    let elapsed: Duration

    var durationText: String {
        let parts = elapsed.components
        let seconds = Double(parts.seconds) + Double(parts.attoseconds) / 1e18
        return seconds < 1
            ? "\(Int((seconds * 1000).rounded())) ms"
            : "\(seconds.formatted(.number.precision(.fractionLength(1)))) s"
    }

    var credit: String { "\(model) · Generated on this Mac in \(durationText)" }
}

@MainActor
extension AppModel {
    func downloadedModel(for engine: MacEngine) -> QwenModel? {
        switch engine {
        case .apple: nil
        case .qwen: qwen
        case .gemma: gemma
        }
    }

    func localReply(purpose: AILocalPurpose, source: String? = nil, question: String, passage: String,
                    appleInstructions: String, applePrompt: String) async -> LocalAnswer.Reply {
        await localReply(purpose: purpose, source: source, instructions: appleInstructions, prompt: applePrompt) {
            $0.prompt(question: question, passage: passage)
        }
    }

    func localReply(purpose: AILocalPurpose, source: String?, instructions: String, prompt: String,
                    downloadedPrompt: (LocalModelArtifact) throws -> String) async -> LocalAnswer.Reply {
        guard ai.route != .off, !Task.isCancelled else { return .unavailable("Local generation is paused.") }
        let download = downloadedModel(for: ai.engine)
        let wirePrompt: String
        let id: UUID
        do {
            wirePrompt = try download.map { try downloadedPrompt($0.artifact) } ?? prompt
            id = try activity.beginLocal(model: download?.artifact.displayName ?? MacEngine.apple.rawValue, purpose: purpose,
                                         source: source, instructions: download == nil ? instructions : nil, prompt: wirePrompt)
        } catch { return .failed(error.localizedDescription) }
        let reply: LocalAnswer.Reply
        if let download {
            reply = await download.reply(prompt: wirePrompt, purpose: purpose)
        } else {
            reply = await LocalAnswer.generate(instructions: instructions, prompt: wirePrompt)
        }
        switch reply {
        case .generated(let result): activity.finishLocal(id, model: result.model, response: result.text)
        case .failed(let reason), .unavailable(let reason): activity.finishLocal(id, model: nil, response: nil, detail: reason)
        }
        return reply
    }
}

enum LocalAnswer {
    enum Reply {
        case generated(LocalGeneration)
        case unavailable(String)
        case failed(String)
    }

    static var status: String {
        guard #available(macOS 26, *) else { return "Apps can use Apple’s built-in model on macOS 26 or later. You can search your notes now or choose a downloadable model on a supported Mac." }
        switch SystemLanguageModel.default.availability {
        case .available: return "Apple’s language model is ready on this Mac. Ask a question about your notes and Sakina will use a matching passage to write a short answer. The question and passage stay here. No account or API key is needed."
        case .unavailable(.appleIntelligenceNotEnabled): return "You can search your notes and read the matching passages. To have your Mac write an answer too, turn on Apple Intelligence in System Settings."
        case .unavailable(.modelNotReady): return "macOS is preparing Apple Intelligence. You can search your notes while it finishes. Sakina checks again when you return."
        case .unavailable(.deviceNotEligible): return "This Mac doesn’t support Apple Intelligence. You can still search your notes and read the passages Sakina finds."
        case .unavailable: return "You can search your notes and read the matching passages. Apple Intelligence is unavailable on this Mac."
        }
    }

    static var appleReady: Bool {
        if #available(macOS 26, *) { return SystemLanguageModel.default.availability == .available }
        return false
    }

    static func generate(instructions: String, prompt: String) async -> Reply {
        guard #available(macOS 26, *) else {
            return .unavailable("Sakina can use Apple Intelligence on macOS 26 or later.")
        }
        switch SystemLanguageModel.default.availability {
        case .unavailable(.appleIntelligenceNotEnabled):
            return .unavailable("Apple Intelligence is turned off on this Mac.")
        case .unavailable(.modelNotReady):
            return .unavailable("macOS is still preparing Apple Intelligence.")
        case .unavailable(.deviceNotEligible):
            return .unavailable("This Mac doesn’t support Apple Intelligence.")
        case .unavailable:
            return .unavailable("Apple Intelligence is unavailable right now.")
        case .available:
            do {
                try Task.checkCancellation()
                let start = ContinuousClock.now
                let session = LanguageModelSession(model: SystemLanguageModel.default, instructions: instructions)
                let response = try await session.respond(to: prompt)
                let answer = response.content
                guard !answer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return .failed("Apple Intelligence returned an empty answer.") }
                return .generated(LocalGeneration(text: answer, model: "Apple Intelligence", elapsed: start.duration(to: .now)))
            } catch LanguageModelSession.GenerationError.exceededContextWindowSize {
                return .failed("The full input exceeded Apple Intelligence’s context window on this Mac.")
            } catch {
                return .failed("Apple Intelligence couldn’t write an answer this time.")
            }
        }
    }
}
