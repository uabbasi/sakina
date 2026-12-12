import SakinaCore
import SwiftUI

enum WelcomeDestination: String, CaseIterable {
    case calendar, notes, news

    var priority: String {
        switch self {
        case .calendar: "My schedule"
        case .notes: "My notes"
        case .news: "The news"
        }
    }

    func guide(connected: Bool) -> String {
        switch self {
        case .calendar where connected:
            "You already have a calendar connected. Review your calendar settings or open Today to see your schedule."
        case .calendar:
            "Start with Calendar to see today’s events. You can use the calendar on your Mac. You choose when to allow access."
        case .notes where connected:
            "Your notes folder is connected. Open Today to see recent notes, or use Ask Sakina to ask a question about them."
        case .notes:
            "Choose the folder where you keep your Markdown notes, or create a new one. Sakina can then find passages in your notes and save tasks there."
        case .news where connected:
            "You’ve already chosen news sources. Review your publications, or open Today to read their latest available headlines."
        case .news:
            "Choose a few publications you want to follow. When you’re online, Sakina can fetch their headlines for Today."
        }
    }

    func buttonTitle(connected: Bool) -> String {
        switch self {
        case .calendar: connected ? "Review calendar settings" : "Open calendar setup"
        case .notes: connected ? "Review notes folder" : "Open notes setup"
        case .news: connected ? "Review news sources" : "Choose news sources"
        }
    }
}

private enum WelcomeQuestion: Hashable {
    case sample
    case setup(WelcomeDestination, connected: Bool)

    static let question = "When and where is the picnic now?"
    static let note = "We had planned the neighborhood picnic for Saturday. The new plan is Sunday at noon in Cedar Park. Bring a blanket."

    @MainActor
    func answer(model: AppModel) async -> LocalAnswer.Reply {
        guard model.welcomeMode != .passages else { return .unavailable("Your AI preference is paused. You can still read the source.") }
        switch self {
        case .sample:
            return await model.localReply(purpose: .welcome, question: Self.question, passage: Self.note,
                appleInstructions: "Answer the question in one short sentence using only the fictional note. Use the latest plan.",
                applePrompt: "\(Self.question)\n\nFictional note:\n\(Self.note)")
        case .setup(let destination, let connected):
            let facts = destination.guide(connected: connected)
            let question = "My priority: \(destination.priority). What should I connect first?"
            return await model.localReply(purpose: .welcome, question: question, passage: facts,
                appleInstructions: """
                    Help a new Sakina user choose their next step. In one or two short sentences, tell them what to do and how it helps.
                    Use only the supplied setup facts. The user will take the action themselves. Do not invent menus, accounts or settings.
                    """, applePrompt: "\(question)\nSetup facts: \(facts)")
        }
    }
}

@MainActor
struct WelcomeAssistantView: View {
    @ObservedObject var model: AppModel
    let hasVault: Bool
    let hasCalendar: Bool
    let hasNews: Bool
    let open: (WelcomeDestination) -> Void

    private enum Screen { case closed, questions, priorities, advice(WelcomeDestination), sample }
    @State private var screen: Screen = .closed

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button {
                if case .closed = screen { screen = .questions } else { screen = .closed }
            } label: {
                HStack(spacing: 8) {
                    Label("Ask Sakina for a hand", systemImage: "sparkles")
                    if case .closed = screen { Image(systemName: "chevron.right") }
                    else { Image(systemName: "chevron.down") }
                }.font(.callout.weight(.medium))
            }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("welcome.assistant")

            switch screen {
            case .closed: EmptyView()
            case .questions:
                routeDescription
                Button("What should I connect first?") { screen = .priorities }
                    .accessibilityIdentifier("assistant.setup")
                Button("Show me what you can do") { screen = .sample }
                    .accessibilityIdentifier("assistant.sample")
            case .priorities:
                Text("What would you like help with?").font(.headline)
                routeDescription
                HStack {
                    ForEach(WelcomeDestination.allCases, id: \.self) { destination in
                        Button(destination.priority) { screen = .advice(destination) }
                            .accessibilityIdentifier("assistant.priority." + destination.rawValue)
                    }
                }
                back(to: .questions)
            case .advice(let destination):
                let connected = isConnected(destination)
                let question = WelcomeQuestion.setup(destination, connected: connected)
                Text(destination.priority).font(.headline)
                WelcomeReplyView(question: question, model: model).id(question).id(model.inferenceRevision)
                HStack {
                    Button(destination.buttonTitle(connected: connected)) {
                        screen = .closed
                        open(destination)
                    }.accessibilityIdentifier("assistant.open." + destination.rawValue)
                    back(to: .priorities)
                }
            case .sample:
                Text(WelcomeQuestion.question).font(.headline)
                WelcomeReplyView(question: .sample, model: model).id(model.inferenceRevision)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Fictional note · Neighborhood picnic").font(.caption.weight(.semibold))
                    Text("“\(WelcomeQuestion.note)”").font(.callout)
                }
                .padding(.leading, 12)
                .overlay(alignment: .leading) { Rectangle().fill(.tertiary).frame(width: 2) }
                back(to: .questions)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    private var routeDescription: some View {
        let text: String
        switch model.welcomeMode {
        case .onDevice: text = "Welcome answers use Apple Intelligence on this Mac."
        case .qwen, .gemma: text = "Welcome answers use " + model.ai.engine.rawValue + " on this Mac."
        case .passages: text = "AI is off. You can still read the sample note and setup guide."
        case .openAI: text = "Welcome answers require a model on this Mac."
        }
        return Text(text).font(.caption).foregroundStyle(.secondary)
    }

    private func back(to destination: Screen) -> some View {
        Button("Back") { screen = destination }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("assistant.back")
    }

    private func isConnected(_ destination: WelcomeDestination) -> Bool {
        switch destination {
        case .calendar: hasCalendar
        case .notes: hasVault
        case .news: hasNews
        }
    }
}

@MainActor
private struct WelcomeReplyView: View {
    let question: WelcomeQuestion
    @ObservedObject var model: AppModel
    @State private var reply: LocalAnswer.Reply?

    var body: some View {
        let mode = model.welcomeMode
        let revision = model.inferenceRevision
        VStack(alignment: .leading, spacing: 5) {
            if case .generated(let answer) = reply {
                LocalGenerationView(title: "Sakina’s answer", result: answer, identifier: "assistant")
            } else {
                if case .setup(let destination, let connected) = question {
                    Text("Sakina setup guide").font(.caption).foregroundStyle(.secondary)
                    Text(destination.guide(connected: connected))
                }
                switch reply {
                case .unavailable(let reason):
                    Text(reason).accessibilityIdentifier("assistant.unavailable")
                case .failed(let reason):
                    Text(reason)
                        .accessibilityIdentifier("assistant.failed")
                default:
                    if mode == .onDevice { Text("Asking Apple Intelligence on this Mac…") }
                    if mode == .qwen || mode == .gemma { Text("Asking " + model.ai.engine.rawValue + " on this Mac…") }
                }
            }
        }
        .font(.callout)
        .task {
            guard !Task.isCancelled, model.inferenceRevision == revision else { return }
            let response = await question.answer(model: model)
            guard !Task.isCancelled, model.inferenceRevision == revision else { return }
            reply = response
        }
    }
}
