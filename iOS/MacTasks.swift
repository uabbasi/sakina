import Foundation
import SakinaCore
import SwiftUI

private struct MacPair: Codable, Equatable {
    let origin: String
    let cookie: String
}

private final class NoMacRedirect: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}

@MainActor
private final class MacTasks: ObservableObject {
    static let shared = MacTasks()
    private static let key = "mac-sharing-session"
    private let client: URLSession
    @Published private(set) var pair: MacPair?
    @Published private(set) var snapshot: TodaySnapshot? { didSet { reviewRevision = UUID() } }
    @Published private(set) var reviewRevision = UUID()
    @Published var problem: String?
    @Published var busy = false

    init() {
        let config = URLSessionConfiguration.ephemeral
        config.httpShouldSetCookies = false
        config.timeoutIntervalForRequest = 15
        client = URLSession(configuration: config, delegate: NoMacRedirect(), delegateQueue: nil)
        do {
            pair = try Self.storedPair()
        } catch { problem = error.localizedDescription }
    }

    func connect(address: String, code: String) async throws {
        guard let origin = PhoneServer.serveOrigin(address.trimmingCharacters(in: .whitespacesAndNewlines)) else {
            throw Failure("Enter the private HTTPS Tailscale address shown on your Mac.")
        }
        let (_, response) = try await request(origin, "/api/v1/pair", payload: ["code": code])
        guard response.statusCode == 204, let field = response.value(forHTTPHeaderField: "Set-Cookie"),
              let url = URL(string: origin),
              let cookie = HTTPCookie.cookies(withResponseHeaderFields: ["Set-Cookie": field], for: url)
                .first(where: { $0.name == "__Host-sakina" && $0.isSecure && $0.path == "/" }) else {
            throw Failure("Your Mac did not return a pairing session.")
        }
        let saved = MacPair(origin: origin, cookie: cookie.value)
        try LocalSecrets.save(JSONEncoder().encode(saved), account: Self.key)
        pair = saved
        try await update()
    }

    private static func storedPair() throws -> MacPair? {
        guard let data = try LocalSecrets.read(key) else { return nil }
        let saved = try JSONDecoder().decode(MacPair.self, from: data)
        return PhoneServer.serveOrigin(saved.origin) == saved.origin ? saved : nil
    }

    func disconnect() throws {
        reviewRevision = UUID()
        let current = try Self.storedPair()
        if pair == current {
            try LocalSecrets.remove(Self.key)
            pair = nil
        } else {
            pair = current
        }
        snapshot = nil
        problem = nil
    }

    func update(path: String = "/api/v1/today", payload: [String: Any]? = nil) async throws {
        reviewRevision = UUID()
        guard let saved = pair else { return }
        do {
            let (data, _) = try await request(saved.origin, path, payload: payload, cookie: saved.cookie)
            if pair == saved { snapshot = try JSONDecoder().decode(TodaySnapshot.self, from: data) }
        } catch {
            if pair == saved { snapshot = nil }
            throw error
        }
    }

    func ask(_ question: String, section: String) async throws -> PhoneAnswer {
        guard let saved = pair else { throw Failure("Pair your Mac to ask a question.") }
        let (data, _) = try await request(saved.origin, "/api/v1/ask",
                                          payload: ["conversationID": section, "question": question], cookie: saved.cookie)
        guard pair == saved else { throw Failure("Your pairing session changed.") }
        let answer = try JSONDecoder().decode(PhoneAnswer.self, from: data)
        guard answer.version == 1 else { throw Failure("Update Sakina to read this answer.") }
        return answer
    }

    func canReview(_ section: String) -> Bool {
        pair != nil && snapshot?.sharedSections?.contains {
            $0.conversationID == section && $0.allowsCloudReview == true
        } == true
    }

    func cloudReview(_ question: String, section: String, excerpt: String?, revision: UUID) async throws -> PhoneCloudReview {
        guard revision == reviewRevision, canReview(section), let saved = pair else { throw Failure("Refresh this Mac source and review it again.") }
        var input = ["conversationID": section, "question": question]
        if let excerpt { input["excerpt"] = excerpt }
        let (data, _) = try await request(saved.origin, "/api/v1/cloud/review", payload: input, cookie: saved.cookie)
        let review = try JSONDecoder().decode(PhoneCloudReview.self, from: data)
        guard pair == saved, revision == reviewRevision, canReview(section), review.version == 1,
              review.question == question else { throw Failure("The review changed. Open a new review.") }
        return review
    }

    func sendReviewed(_ review: PhoneCloudReview, section: String, revision: UUID) async throws -> PhoneAnswer {
        guard revision == reviewRevision, canReview(section), let saved = pair else { throw Failure("This source changed. Review the message again.") }
        let (data, _) = try await request(saved.origin, "/api/v1/cloud/send", payload: ["reviewID": review.id.uuidString], cookie: saved.cookie)
        let answer = try JSONDecoder().decode(PhoneAnswer.self, from: data)
        guard pair == saved, revision == reviewRevision, answer.version == 1 else { throw Failure("The Mac session changed. Check its AI activity.") }
        return answer
    }

    private func request(_ origin: String, _ path: String, payload: [String: Any]?, cookie: String? = nil) async throws -> (Data, HTTPURLResponse) {
        guard let url = URL(string: origin + path) else { throw Failure("Invalid Mac address.") }
        var req = URLRequest(url: url)
        if path == "/api/v1/ask" || path == "/api/v1/cloud/send" { req.timeoutInterval = 120 }
        if let payload {
            req.httpMethod = "POST"
            req.setValue(origin, forHTTPHeaderField: "Origin")
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = try JSONSerialization.data(withJSONObject: payload)
        }
        if let cookie { req.setValue("__Host-sakina=" + cookie, forHTTPHeaderField: "Cookie") }
        let (data, reply) = try await client.data(for: req)
        guard let response = reply as? HTTPURLResponse else { throw Failure("Couldn’t read the response from your Mac.") }
        if response.statusCode == 401, let cookie {
            guard pair == MacPair(origin: origin, cookie: cookie) else { throw Failure("The earlier Mac session expired.") }
            try disconnect()
            throw Failure(pair == nil ? "Your Mac ended this session. Get a new pairing code on your Mac." : "The earlier Mac session expired.")
        }
        guard (200..<300).contains(response.statusCode) else {
            if response.mimeType == "text/plain", let message = String(data: data.prefix(1000), encoding: .utf8), !message.isEmpty {
                throw Failure(message)
            }
            throw Failure("Your Mac returned HTTP \(response.statusCode). Check Phone Sharing on your Mac.")
        }
        return (data, response)
    }

    private struct Failure: LocalizedError {
        let text: String
        init(_ text: String) { self.text = text }
        var errorDescription: String? { text }
    }
}

struct MacTasksView: View {
    @ObservedObject private var model = MacTasks.shared
    @State private var address = ""
    @State private var code = ""
    @State private var adding = false

    var body: some View {
        Form {
            if let pair = model.pair {
                Section("Paired Mac") {
                    Text(URL(string: pair.origin)?.host ?? pair.origin)
                    Button("Refresh from Mac") { perform { try await model.update() } }
                    Button("Forget Mac", role: .destructive) {
                        do { try model.disconnect() } catch { model.problem = error.localizedDescription }
                    }
                }
                if let snapshot = model.snapshot {
                    if let sample = snapshot.sample {
                        Section(sample.heading + " · Fictional example") {
                            ForEach(sample.agenda) { event in LabeledContent(event.title, value: event.time) }
                            Text(sample.suggestion).font(.headline)
                            Text(sample.deadline)
                            ForEach(sample.evidence) { item in
                                VStack(alignment: .leading) { Text(item.label).bold(); Text(item.detail) }
                            }
                            ForEach(sample.trends) { trend in
                                LabeledContent(trend.label, value: trend.value + " · " + trend.change)
                            }
                        }
                    }
                    ForEach(Array((snapshot.sharedSections ?? []).enumerated()), id: \.offset) { _, section in
                        Section {
                            ForEach(Array(section.lines.enumerated()), id: \.offset) { _, line in Text(line) }
                            if let id = section.conversationID {
                                NavigationLink("Ask about " + section.title) { MacQuestion(model: model, section: section, id: id) }
                            }
                        } header: {
                            Text(section.title + (section.example ? " · Fictional example" : ""))
                        } footer: { Text(section.source) }
                    }
                    Section("Mac vault tasks") {
                        if snapshot.vaultReady {
                            Button("Add a Mac task") { adding = true }
                            ForEach(snapshot.tasks) { task in
                                Button {
                                    perform { try await model.update(path: "/api/v1/tasks/complete", payload: ["id": task.id.uuidString, "completed": !task.completed]) }
                                } label: {
                                    Label(task.title, systemImage: task.completed ? "checkmark.circle.fill" : "circle")
                                }
                            }
                        } else { Text("Choose a vault folder on your Mac to share tasks.") }
                    }
                }
            } else {
                Section {
                    TextField("https://your-mac.tailnet.ts.net:port", text: $address).keyboardType(.URL)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                    SecureField("One-time pairing code", text: $code).autocorrectionDisabled()
                    Button("Pair with Mac") {
                        perform { try await model.connect(address: address, code: code); code = "" }
                    }.disabled(address.isEmpty || code.isEmpty)
                } header: { Text("Pair with Mac") } footer: {
                    Text("Join the same Tailscale network. In Sakina on your Mac, open Phone Sharing and get a pairing code.")
                }
            }
            if model.busy { ProgressView("Contacting Mac…") }
            if let problem = model.problem { Text(problem) }
        }
        .disabled(model.busy)
        .navigationTitle("Mac workspace")
        .task { if model.pair != nil { perform { try await model.update() } } }
        .sheet(isPresented: $adding) {
            TaskComposer { title, id in try await model.update(path: "/api/v1/tasks", payload: ["id": id.uuidString, "title": title]) }
        }
    }

    private func perform(_ operation: @escaping () async throws -> Void) {
        guard !model.busy else { return }
        model.busy = true
        model.problem = nil
        Task {
            defer { model.busy = false }
            do { try await operation() }
            catch { model.problem = error.localizedDescription }
        }
    }
}

private struct MacQuestion: View {
    @ObservedObject var model: MacTasks
    let section: PhoneSection
    let id: String
    @State private var question = ""
    @State private var reviewContext: ReviewContext?
    @Environment(\.scenePhase) private var phase
    @State private var asked: String?
    @State private var answer: PhoneAnswer?
    @State private var error: String?
    @State private var busy = false

    var body: some View {
        Form {
            Section(section.example ? "Fictional example · " + section.title : section.title) {
                TextField("Question for your Mac", text: $question, axis: .vertical).lineLimit(2...6)
                Button("Ask on my Mac") {
                    let input = question.trimmingCharacters(in: .whitespacesAndNewlines)
                    asked = input
                    busy = true
                    error = nil
                    answer = nil
                    Task {
                        defer { busy = false }
                        do { answer = try await model.ask(input, section: id) }
                        catch { self.error = error.localizedDescription }
                    }
                }.disabled(busy || model.pair == nil || question.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || question.utf8.count > 800)
                if model.canReview(id) {
                    Button("Review a message for ChatGPT…") {
                        reviewContext = ReviewContext(revision: model.reviewRevision, question: question.trimmingCharacters(in: .whitespacesAndNewlines))
                    }.disabled(busy || question.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || question.utf8.count > 800)
                }
                if question.utf8.count > 800 { Text("Shorten the question to 800 bytes or fewer.").font(.footnote) }
            }
            if busy { ProgressView("Waiting for your Mac…") }
            if let error { Text(error) }
            if let answer {
                Section(asked ?? "Answer") {
                    Text(answer.text).textSelection(.enabled)
                    Text(answer.credit).font(.footnote).foregroundStyle(.secondary)
                }
                if !answer.sources.isEmpty {
                    Section("Sources") { ForEach(Array(answer.sources.enumerated()), id: \.offset) { _, source in Text(source) } }
                }
            }
        }.navigationTitle("Ask your Mac")
        .sheet(item: $reviewContext) { context in
            MacCloudReviewView(model: model, context: context, section: id) { reply in
                asked = context.question
                answer = reply
                error = nil
            }
        }
        .onChange(of: model.reviewRevision) { _, _ in reviewContext = nil }
        .onChange(of: question) { _, _ in reviewContext = nil }
        .onChange(of: phase) { _, next in if next != .active { reviewContext = nil } }
    }
}

private struct ReviewContext: Identifiable {
    let id = UUID()
    let revision: UUID
    let question: String
}

private struct MacCloudReviewView: View {
    @ObservedObject var model: MacTasks
    let context: ReviewContext
    let section: String
    let received: (PhoneAnswer) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var review: PhoneCloudReview?
    @State private var original: String?
    @State private var excerpt = ""
    @State private var editing = false
    @State private var busy = false
    @State private var sending = false
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Form {
                if let review {
                    Section("Recipient") { Text(verbatim: review.recipient) }
                    Section("Exact message") { Text(verbatim: review.message).textSelection(.enabled) }
                    Button("Share a shorter excerpt") {
                        self.review = nil
                        editing = true
                    }.disabled(busy)
                    Button("Send this message to ChatGPT") { send(review) }.disabled(busy)
                } else if editing, let original {
                    Section("Shorten the excerpt") {
                        TextField("Excerpt", text: $excerpt, axis: .vertical).lineLimit(3...12)
                        Text("Keep one continuous portion of the passage. Review the new message before sending.").font(.footnote)
                        Button("Review shorter message") { Task { await load(excerpt) } }
                            .disabled(busy || excerpt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || excerpt == original || !original.contains(excerpt))
                    }
                }
                if busy { ProgressView(sending ? "Waiting for the reviewed answer…" : "Preparing the review on your Mac…") }
                if let problem { Text(problem) }
            }.navigationTitle("Review message")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.disabled(sending) } }
            .interactiveDismissDisabled(sending)
            .task { await load(nil) }
        }
    }

    private func load(_ selection: String?) async {
        guard !busy else { return }
        busy = true
        problem = nil
        defer { busy = false }
        do {
            let next = try await model.cloudReview(context.question, section: section, excerpt: selection, revision: context.revision)
            try Task.checkCancellation()
            original = original ?? next.excerpt
            excerpt = next.excerpt
            review = next
            editing = false
        } catch { if !Task.isCancelled { problem = error.localizedDescription } }
    }

    private func send(_ approved: PhoneCloudReview) {
        guard !busy, review?.id == approved.id else { return }
        review = nil
        sending = true
        busy = true
        Task {
            defer { sending = false; busy = false }
            do {
                let answer = try await model.sendReviewed(approved, section: section, revision: context.revision)
                received(answer)
                dismiss()
            } catch {
                problem = error.localizedDescription + " Check AI activity on your Mac before starting another review."
            }
        }
    }
}
