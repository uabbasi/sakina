import SakinaCore
import SwiftUI

@MainActor
final class ModuleHelpThreads: ObservableObject {
    @Published private(set) var conversations: [String: [ModuleHelpGuide.Turn]] = [:]

    func append(_ turn: ModuleHelpGuide.Turn, to id: String) {
        conversations[id, default: []].append(turn)
    }

    func clear(_ id: String) { conversations.removeValue(forKey: id) }
}

struct ModuleHelpButton: View {
    let moduleID: String
    @EnvironmentObject private var model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Button {
            model.moduleHelpSelection = ModuleHelpGuide(moduleID: moduleID).module.id
            openWindow(id: "module-help")
        } label: { Label("Ask about this module", systemImage: "bubble.left.and.bubble.right") }
        .accessibilityIdentifier("moduleHelp.open." + moduleID)
    }
}

struct ModuleHelpView: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var google: GoogleConnection
    @EnvironmentObject private var tiller: TillerConnection
    @EnvironmentObject private var trello: TrelloConnection
    @EnvironmentObject private var news: NewsDesk
    @EnvironmentObject private var canvas: CanvasConnection
    @EnvironmentObject private var reminders: AppleReminders
    @EnvironmentObject private var apple: AppleAgenda
    private var selected: String { model.moduleHelpSelection }

    private func googleStatus(_ source: GoogleSource) -> String {
        if google.restoringCoachAccount { return "Opening the saved Google connection." }
        return ModuleHelpGuide.googleStatus(source, authorized: google.authorized.contains(source), readVerified: google.fetched[source] != nil,
                                            failure: google.failures[source])
    }

    private var setupStatus: String? {
        switch selected {
        case "trello":
            if trello.refreshFailed { return "The latest attempt to read the board failed." }
            if trello.busy { return "The board connection is busy." }
            if !trello.connected { return "No board is connected." }
            if trello.lastLoaded == nil { return "A board source is saved. It has not loaded in this session." }
            let source = trello.usesPublicBoard ? "Public board" : "Private calendar feed"
            return source + (trello.cards.isEmpty ? " loaded without dated cards." : " loaded with dated cards.")
        case "fitbit": return google.fitbitHelpStatus
        case "tiller": return tiller.helpStatus(google: google)
        case "news":
            if news.subscribed.isEmpty { return "No news sources are selected." }
            if news.isRefreshing { return "A refresh is in progress." }
            if news.failedSources > 0 { return "At least one selected feed could not refresh." }
            return news.lastUpdated == nil ? "Sources are selected. No saved refresh is available." : "Sources are selected. A refresh is cached on this Mac."
        case "courses":
            if !canvas.connected { return "No Canvas feed is connected." }
            return canvas.selectedCourse == nil ? "A feed is connected. A course has not been selected." : "A feed is connected and a course is selected."
        case "calendar":
            let appleStatus = apple.enabled ? (apple.refreshed == nil ? "enabled, read pending." : "read verified.") : "off."
            return "Apple Calendar · " + appleStatus + " " + googleStatus(.calendar)
        case "gmail": return googleStatus(.gmail)
        case "drive": return googleStatus(.drive)
        case "reminders": return reminders.selectedListID == nil ? "No Reminders list is selected." : "A Reminders list is selected."
        case "vault", "tasks", "wiki": return model.vaultName == nil ? "No vault folder is connected." : "A vault folder is connected."
        case "providers": return "Answer setting: " + model.ai.route.rawValue
        default: return nil
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Module help").font(.largeTitle.weight(.medium)).accessibilityAddTraits(.isHeader)
            Picker("Module", selection: $model.moduleHelpSelection) {
                ForEach(ModuleHelpGuide.topics) { Text($0.name).tag($0.id) }
            }.fixedSize().accessibilityIdentifier("moduleHelp.topic")
            Divider()
            ModuleConversation(guide: ModuleHelpGuide(moduleID: selected), status: setupStatus, currentStatus: { setupStatus },
                               model: model, chatGPT: model.chatGPT, threads: model.moduleHelpThreads)
                .id(selected)
        }
        .padding(20).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

@MainActor
private struct ModuleConversation: View {
    let guide: ModuleHelpGuide
    let status: String?
    let currentStatus: @MainActor () -> String?
    @ObservedObject var model: AppModel
    @ObservedObject var chatGPT: ChatGPTConnection
    @ObservedObject var threads: ModuleHelpThreads

    private struct Review: Identifiable {
        let id = UUID()
        let question: String
        let context: String
        let status: String?
        let account: ChatGPTConnection.Account?
        let accountRevision: Int
        let policyRevision: Int
    }

    @State private var draft = ""
    @State private var includeHistory = true
    @State private var includeStatus = true
    @State private var review: Review?
    @State private var running: Task<Void, Never>?
    @State private var issue: String?
    @State private var showSettings = false

    private var turns: [ModuleHelpGuide.Turn] { threads.conversations[guide.module.id] ?? [] }
    private var question: String { draft.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var destination: String {
        let local = model.downloadedModel(for: model.ai.engine)?.artifact.displayName ?? model.ai.engine.rawValue
        switch model.ai.route {
        case .mac: return local + " on this Mac. To use your ChatGPT plan, choose a cloud option in AI settings."
        case .localFirst: return local + " on this Mac, or review a message for your ChatGPT plan at OpenAI."
        case .subscription: return chatGPT.activeAccount.map { "ChatGPT plan at OpenAI · " + $0.label } ?? "Your ChatGPT plan at OpenAI."
        case .off: return "AI answers are paused. Choose an answer route in AI settings to chat."
        }
    }

    private var canAsk: Bool { !question.isEmpty && question.utf8.count <= 1200 && !privateDraft && running == nil }
    private var privateDraft: Bool { ModuleHelpGuide.containsPrivateLinkOrCredential(question) }
    private var context: String { guide.context(status: includeStatus ? status : nil, recent: includeHistory ? turns : []) }

    var body: some View {
        ScrollViewReader { scroll in
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if turns.isEmpty {
                        Text(guide.guide).textSelection(.enabled)
                        if let status { Label(status, systemImage: "info.circle").font(.callout) }
                    } else {
                        HStack {
                            Text(guide.module.name).font(.headline)
                            Spacer()
                            Button("New chat") { stop(); threads.clear(guide.module.id); draft = ""; issue = nil }
                        }
                        ForEach(turns) { turn in
                            VStack(alignment: .leading, spacing: 5) {
                                Text("You").font(.caption.bold())
                                Text(verbatim: turn.question)
                                Text(verbatim: turn.answer).padding(.top, 5)
                                Text(verbatim: turn.credit).font(.caption).foregroundStyle(.secondary)
                            }.textSelection(.enabled).accessibilityIdentifier("moduleHelp.turn")
                            Divider()
                        }
                    }
                    if let review {
                        reviewCard(review)
                    } else {
                        composer
                    }
                    if let issue { Text(verbatim: issue).font(.callout).accessibilityIdentifier("moduleHelp.issue") }
                    if running != nil {
                        HStack { ProgressView().controlSize(.small); Text("Preparing answer…"); Button("Stop") { stop() } }
                    }
                    Color.clear.frame(height: 1).id("end")
                }
                .frame(maxWidth: .infinity, alignment: .leading).padding(.trailing, 6)
            }
            .onChange(of: turns.count) { _, _ in scroll.scrollTo("end", anchor: .bottom) }
            .onChange(of: review?.id) { _, id in if id != nil { scroll.scrollTo("end", anchor: .bottom) } }
        }
        .onDisappear { stop() }
        .onChange(of: model.ai) { _, _ in stop() }
        .onChange(of: status) { _, _ in stop() }
        .onChange(of: chatGPT.activeAccount?.id) { _, _ in stop() }
        .task(id: model.ai.route) { if model.ai.route.allowsCloud { await chatGPT.load() } }
    }

    @ViewBuilder private var composer: some View {
        Text(verbatim: destination).font(.callout).foregroundStyle(.secondary).accessibilityIdentifier("moduleHelp.destination")
        VStack(alignment: .leading, spacing: 7) {
            ForEach(guide.starters, id: \.self) { starter in
                Button { draft = starter; issue = nil } label: {
                    HStack(alignment: .firstTextBaseline) {
                        Image(systemName: "text.bubble")
                        Text(starter).multilineTextAlignment(.leading)
                    }
                }.buttonStyle(.borderless)
            }
        }.disabled(running != nil)
        VStack(alignment: .leading, spacing: 6) {
            Text(turns.isEmpty ? "Your question" : "Follow-up").font(.headline)
            TextField("Describe what you expected and what happened", text: $draft, axis: .vertical)
                .textFieldStyle(.roundedBorder).lineLimit(2...5).disabled(running != nil)
                .accessibilityIdentifier("moduleHelp.draft")
            Text("Leave out names, account details, private links and personal records.").font(.caption).foregroundStyle(.secondary)
            if privateDraft { Text("Remove the link or credential and describe the step that failed.").font(.callout) }
            if question.utf8.count > 1200 { Text("Shorten your question to 1,200 bytes to continue.").font(.caption) }
            if status != nil { Toggle("Include setup status", isOn: $includeStatus).toggleStyle(.checkbox) }
            if !turns.isEmpty { Toggle("Include the last two exchanges", isOn: $includeHistory).toggleStyle(.checkbox) }
        }
        HStack {
            if model.ai.route != .off && model.ai.route != .subscription {
                Button("Ask on this Mac") { askLocally() }
                    .buttonStyle(.borderedProminent).disabled(!canAsk).accessibilityIdentifier("moduleHelp.askLocal")
            }
            if model.ai.route.allowsCloud {
                Button("Review for ChatGPT…") { prepareReview() }
                    .disabled(!canAsk).accessibilityIdentifier("moduleHelp.review")
            }
        }
        DisclosureGroup("AI settings", isExpanded: $showSettings) {
            AISetupView(model: model).padding(.top, 8)
        }.accessibilityIdentifier("moduleHelp.settings")

    }

    private func reviewCard(_ pending: Review) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Review what you’ll send to ChatGPT").font(.headline)
            if let account = pending.account {
                Text(verbatim: "To " + account.label + " at OpenAI · your ChatGPT plan")
                    .font(.callout).accessibilityIdentifier("moduleHelp.recipient")
            } else {
                Text("Sign in to choose the ChatGPT account at OpenAI that will receive this message.")
                    .font(.callout)
            }
            Text(verbatim: ChatGPTPlanInference.reviewedInput(question: pending.question, excerpt: pending.context, purpose: .moduleHelp))
                .font(.callout).textSelection(.enabled).padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 9))
                .accessibilityIdentifier("moduleHelp.exactMessage")
            if let account = pending.account, account.canUsePlan, account.id == chatGPT.activeAccount?.id, chatGPT.busy == nil,
               pending.accountRevision == chatGPT.revision {
                Button("Send to ChatGPT") { send(pending) }.buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("moduleHelp.send")
            } else if chatGPT.activeAccount?.canUsePlan == true, chatGPT.busy == nil {
                Button("Review for this account") { prepareReview() }
            } else {
                ChatGPTAccountSettings(connection: chatGPT)
            }
            Button("Back to question") { review = nil }.accessibilityIdentifier("moduleHelp.cancelReview")
        }
    }

    private func stop() {
        running?.cancel()
        running = nil
        review = nil
    }

    private func prepareReview() {
        guard canAsk, model.ai.route.allowsCloud else { return }
        issue = nil
        review = Review(question: question, context: context, status: status, account: chatGPT.activeAccount,
                        accountRevision: chatGPT.revision, policyRevision: model.inferenceRevision)
    }

    private func append(_ question: String, answer: String, credit: String) {
        threads.append(.init(question: question, answer: answer, credit: credit), to: guide.module.id)
        draft = ""
    }

    private func askLocally() {
        guard canAsk, model.ai.route == .mac || model.ai.route == .localFirst else { return }
        let question = self.question
        let input = ModuleHelpGuide.input(question: question, context: context)
        let revision = model.inferenceRevision
        issue = nil
        running = Task {
            defer { if !Task.isCancelled { running = nil } }
            let instructions = ModuleHelpGuide.instructions
            let result = await model.localReply(purpose: .moduleHelp, source: guide.module.name, instructions: instructions, prompt: input) {
                try $0.skillPrompt(instructions: instructions, input: input)
            }
            guard !Task.isCancelled, model.inferenceRevision == revision else { return }
            switch result {
            case .generated(let generation): append(question, answer: generation.text, credit: generation.credit)
            case .failed(let reason), .unavailable(let reason): issue = reason
            }
        }
    }

    private func send(_ pending: Review) {
        guard review?.id == pending.id, running == nil, model.ai.route.permits(.reviewed),
              model.moduleHelpSelection == guide.module.id, currentStatus() == pending.status,
              model.inferenceRevision == pending.policyRevision, chatGPT.revision == pending.accountRevision,
              let account = pending.account, account.canUsePlan, chatGPT.activeAccount?.id == account.id else { return }
        review = nil
        issue = nil
        running = Task {
            defer { if !Task.isCancelled { running = nil } }
            do {
                let permit = try CamelCloudPermit(question: pending.question, excerpt: pending.context, accountID: account.id,
                                                  revision: pending.policyRevision, purpose: .moduleHelp)
                let start = ContinuousClock.now
                let reply = try await chatGPT.answer(question: pending.question, excerpt: pending.context, accountID: account.id,
                                                    permit: permit, consent: .reviewed) { [model, chatGPT, currentStatus, guide] in
                    guard model.moduleHelpSelection == guide.module.id, currentStatus() == pending.status,
                          model.ai.route.permits(.reviewed), model.inferenceRevision == pending.policyRevision,
                          chatGPT.revision == pending.accountRevision else { throw CancellationError() }
                    return (model.inferenceRevision, true)
                }
                try Task.checkCancellation()
                let duration = start.duration(to: .now).formatted(.units(allowed: [.seconds, .milliseconds], width: .abbreviated, maximumUnitCount: 2))
                append(pending.question, answer: reply.text, credit: "OpenAI · " + reply.model + " · ChatGPT plan · " + duration)
            } catch { if !Task.isCancelled { issue = error.localizedDescription } }
        }
    }
}
