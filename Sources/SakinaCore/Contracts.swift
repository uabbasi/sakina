import Foundation

public struct VaultTask: Codable, Identifiable, Equatable, Sendable {
    public let id: UUID
    public let title: String
    public let completed: Bool
}

public struct Evidence: Codable, Identifiable, Equatable, Sendable {
    public var id: String { label }
    public let label: String
    public let detail: String
}

public struct AgendaEntry: Codable, Identifiable, Equatable, Sendable {
    public var id: String { time + title }
    public let time: String
    public let title: String
}

public struct Trend: Codable, Identifiable, Equatable, Sendable {
    public var id: String { label }
    public let label: String
    public let value: String
    public let change: String
    public let weeks: [Double]
}

public struct DaySample: Codable, Equatable, Sendable {
    public let heading: String
    public let agenda: [AgendaEntry]
    public let suggestion: String
    public let evidence: [Evidence]
    public let deadline: String
    public let trends: [Trend]
    public let asOf: String
}

public struct TodaySnapshot: Codable, Sendable {
    public let version: Int
    public let student: Bool
    public let vaultReady: Bool
    public let tasks: [VaultTask]
    public let sample: DaySample?
    public var sharedSections: [PhoneSection]? = nil
}

/// Display-only text from a source explicitly selected for this phone session.
public struct PhoneSection: Codable, Equatable, Sendable {
    public let title: String
    public let source: String
    public let lines: [String]
    public let example: Bool
    public let allowsCloudReview: Bool?
    public let conversationID: String?

    public init(title: String, source: String, lines: [String], example: Bool, conversationID: String? = nil, allowsCloudReview: Bool = false) {
        self.allowsCloudReview = allowsCloudReview ? true : nil
        self.conversationID = conversationID
        self.title = title
        self.source = source
        self.lines = Array(lines.prefix(8)).map { String($0.prefix(850)) }
        self.example = example
    }
}

public struct PhoneAnswer: Codable, Sendable {
    public let version: Int
    public let text: String
    public let credit: String
    public let sources: [String]

    public init(text: String, credit: String, sources: [String]) {
        self.version = 1
        self.text = text
        self.credit = credit
        self.sources = sources
    }
}

public struct Passage: Identifiable, Equatable, Sendable {
    public var id: URL { url }
    public let url: URL
    public let title: String
    public let text: String

    public var answerEvidence: String {
        String(("Note title: " + String(title.prefix(240)) + "\nPassage: " + text).prefix(1600))
    }
}

// Transport receives only this interface. Local paths and note passages stay on the Mac.
public protocol TodayService: Sendable {
    func today() async throws -> TodaySnapshot
    func capture(id: UUID, title: String) async throws -> TodaySnapshot
    func complete(id: UUID, completed: Bool) async throws -> TodaySnapshot
}

public enum WorkspaceError: LocalizedError {
    case vaultRequired, invalidTitle, conflict, missing, unsafeFile
    public var errorDescription: String? {
        switch self {
        case .vaultRequired: return "Choose a vault folder in Setup to save personal tasks."
        case .invalidTitle: return "Enter a single line of text, up to 300 characters."
        case .conflict: return "The task note changed or contains conflicting identifiers. Review it in Obsidian and retry."
        case .missing: return "This task is no longer in the task note."
        case .unsafeFile: return "Sakina cannot safely read or write this file. Review the selected folder in Setup."
        }
    }
}
