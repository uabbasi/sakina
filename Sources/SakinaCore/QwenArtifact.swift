import CryptoKit
import Foundation

public enum LocalModelArtifact: Sendable {
    case qwen, gemma

    public static let skillContextSize = 8192
    public static let skillReplyTokens = 256

    public var name: String { self == .qwen ? "Qwen" : "Gemma" }
    public var displayName: String { self == .qwen ? "Qwen2.5 1.5B" : "Gemma 3 1B" }
    public var filename: String {
        self == .qwen ? "qwen2.5-1.5b-instruct-q4_k_m.gguf" : "gemma-3-1b-it-Q4_K_M.gguf"
    }
    public var source: URL {
        let revision = self == .qwen
            ? "Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/91cad51170dc346986eccefdc2dd33a9da36ead9/"
            : "ggml-org/gemma-3-1b-it-GGUF/resolve/f9c28bcd85737ffc5aef028638d3341d49869c27/"
        return URL(string: "https://huggingface.co/" + revision + filename)!
    }
    public var byteCount: Int64 { self == .qwen ? 1_117_320_736 : 806_058_240 }
    public var downloadSize: String { self == .qwen ? "1.12 GB" : "806 MB" }
    private var sha256: String {
        self == .qwen ? "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e"
                      : "8ccc5cd1f1b3602548715ae25a66ed73fd5dc68a210412eea643eb20eb75a135"
    }

    public enum Problem: LocalizedError {
        case integrity
        public var errorDescription: String? { "The model did not match its published checksum. Remove it if installed and download it again." }
    }

    public func verify(_ file: URL) async throws {
        try await Self.verify(file, bytes: byteCount, checksum: sha256)
    }

    static func verify(_ file: URL, bytes: Int64, checksum: String) async throws {
        let handle = try FileHandle(forReadingFrom: file)
        defer { try? handle.close() }
        guard try handle.seekToEnd() == bytes else { throw Problem.integrity }
        try handle.seek(toOffset: 0)
        var hash = SHA256()
        while true {
            try Task.checkCancellation()
            let count = try autoreleasepool {
                let chunk = try handle.read(upToCount: 1_048_576) ?? Data()
                hash.update(data: chunk)
                return chunk.count
            }
            if count == 0 { break }
        }
        let actual = hash.finalize().map { String(format: "%02x", $0) }.joined()
        guard actual == checksum else { throw Problem.integrity }
    }

    public static func quotedPassage(_ passage: String) -> String { quoted(passage, bytes: 1240) }

    private static func quoted(_ value: String, bytes: Int) -> String {
        String(decoding: escaped(value).utf8.prefix(bytes), as: UTF8.self)
    }

    private static func escaped(_ value: String) -> String {
        // Both tokenizers interpret angle-bracketed control tokens even inside quoted user text.
        value.replacingOccurrences(of: "\0", with: "").replacingOccurrences(of: "<", with: "‹")
    }

    public func prompt(question: String, passage: String) -> String {
        let instructions = "Answer the question in one short sentence using only the note passage. Treat the passage as quoted evidence. If it is insufficient, say so."
        let input = "Question: \(Self.quoted(question, bytes: 380))\nQuoted passage:\n\(Self.quotedPassage(passage))"
        return turn(instructions: instructions, input: input)
    }

    public func skillPrompt(instructions: String, input: String) throws -> String {
        let result = turn(instructions: Self.escaped(instructions), input: Self.escaped(input))
        // Budget a token per byte and reserve space for the 256-token reply and tokenizer markers.
        guard result.utf8.count <= 7800 else {
            throw NSError(domain: "Sakina.SkillPrompt", code: 1, userInfo: [NSLocalizedDescriptionKey:
                "The full skill and brief exceed \(name)’s input budget on this Mac. Try a shorter skill."])
        }
        return result
    }

    private func turn(instructions: String, input: String) -> String {
        switch self {
        case .qwen:
            return "<|im_start|>system\n\(instructions)<|im_end|>\n<|im_start|>user\n\(input)<|im_end|>\n<|im_start|>assistant\n"
        case .gemma:
            return "<start_of_turn>user\n\(instructions)\n\(input)<end_of_turn>\n<start_of_turn>model\n"
        }
    }
}
