import Foundation

public enum AnswerRoute: String, CaseIterable, Codable, Sendable {
    case mac = "Only on this Mac"
    case localFirst = "Start on my Mac"
    case subscription = "Use my ChatGPT"
    case off = "Paused"

    public var allowsCloud: Bool { permits(.reviewed) }
    public func permits(_ consent: AIQuestionConsent) -> Bool {
        self == .subscription || (self == .localFirst && consent == .reviewed)
    }
}

public enum MacEngine: String, CaseIterable, Codable, Sendable {
    case apple = "Apple Intelligence"
    case qwen = "Qwen"
    case gemma = "Gemma"
}

public enum AnswerMode: String, Sendable {
    case onDevice = "On this Mac", qwen = "Qwen", gemma = "Gemma", passages = "Passages only", openAI = "OpenAI"
}

public struct AnswerPreferences: Equatable, Codable, Sendable {
    public var route: AnswerRoute
    public var engine: MacEngine
    public var automaticSummaries: Bool

    public init(storedMode: String?, storedEngine: String?, automatic: Bool = true, storedRoute: String? = nil) {
        let previous = storedMode.flatMap(AnswerMode.init(rawValue:))
        // The old subscription setting required a review each time. It never granted automatic sending.
        if let storedRoute, let saved = AnswerRoute(rawValue: storedRoute) { route = saved }
        else if previous == .passages || storedMode == "No AI" || storedRoute == "No AI" { route = .off }
        else { route = previous == .openAI ? .localFirst : .mac }
        engine = MacEngine(rawValue: storedEngine ?? "") ?? (previous == .qwen ? .qwen : .apple)
        automaticSummaries = automatic
    }

    public var localMode: AnswerMode {
        switch engine {
        case .apple: .onDevice
        case .qwen: .qwen
        case .gemma: .gemma
        }
    }

    public var answerMode: AnswerMode {
        switch route {
        case .mac, .localFirst: localMode
        case .subscription: .openAI
        case .off: .passages
        }
    }
    public var welcomeMode: AnswerMode { route == .off ? .passages : localMode }
    public var automaticMode: AnswerMode { automaticSummaries ? welcomeMode : .passages }
}
