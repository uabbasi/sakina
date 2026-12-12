import AppKit
import SakinaCore
import SwiftUI

@MainActor
final class ChatGPTConnection: ObservableObject {
    struct Account: Identifiable {
        let id: String
        let label: String
        let canUsePlan: Bool
        let isSignedIn: Bool
    }
    private struct Saved: Codable {
        var accounts: [ChatGPTRegistration] = []
        var selected: String?
        var pendingClientID: String?
        var confirmedPlans: Set<String>?
    }

    static let usageURL = URL(string: "https://chatgpt.com/settings/usage")!
    private let activity: AIActivity
    init(activity: AIActivity) { self.activity = activity }

    private let storageKey = "chatgpt-plan-accounts"
    @Published private var saved = Saved()
    @Published private(set) var loaded = false
    @Published private(set) var busy: String?
    @Published private(set) var status: String?
    private var signingIn: Task<Void, Never>?
    private var refreshes: [String: Task<ChatGPTRegistration, Error>] = [:]
    private(set) var revision = 0

    var accounts: [Account] {
        saved.accounts.map { record in
            let name = record.email ?? "ChatGPT account"
            let suffix = record.clientID.suffix(6)
            return Account(id: record.clientID, label: name + " · " + suffix,
                           canUsePlan: record.isSignedIn && record.canUsePlan, isSignedIn: record.isSignedIn)
        }
    }
    var activeAccount: Account? { accounts.first { $0.id == saved.selected } }
    var canCancelSignIn: Bool { signingIn != nil }

    func load() async {
        guard !loaded, busy == nil else { return }
        #if SAKINA_UI_TESTING
        if UserDefaults.standard.bool(forKey: "ai.skipSavedPlan") {
            loaded = true
            return
        }
        #endif
        busy = "Opening accounts…"
        defer { busy = nil }
        do {
            let key = storageKey
            if let data = try await Task.detached(operation: { try LocalSecrets.read(key) }).value {
                saved = try JSONDecoder().decode(Saved.self, from: data)
            }
            loaded = true
        } catch { status = "Couldn’t open the saved accounts. Check Keychain access and try again." }
    }

    private func save(_ state: Saved) throws {
        try LocalSecrets.save(JSONEncoder().encode(state), account: storageKey)
        saved = state
    }

    private func replace(_ registration: ChatGPTRegistration, selecting: Bool = false) throws {
        var state = saved
        if let i = state.accounts.firstIndex(where: { $0.clientID == registration.clientID }) {
            guard state.accounts[i].subject == registration.subject else { throw ChatGPTAuthorization.Problem.reconnect }
            state.accounts[i] = registration
        } else { state.accounts.append(registration) }
        if selecting {
            state.selected = registration.clientID
            if state.pendingClientID == registration.clientID { state.pendingClientID = nil }
            if registration.canUsePlan {
                state.confirmedPlans = (state.confirmedPlans ?? []).union([registration.clientID])
            }
        }
        try save(state)
    }

    func select(_ id: String) {
        guard busy == nil, saved.accounts.contains(where: { $0.clientID == id }) else { return }
        var state = saved
        state.selected = id
        do { try save(state); revision += 1; status = nil }
        catch { status = "Couldn’t save the account selection in Keychain." }
    }

    func signIn(new: Bool) {
        guard loaded, busy == nil else { return }
        let hostID = UserDefaults.standard.string(forKey: "chatGPTPlanHostID") ?? ("urn:uuid:" + UUID().uuidString.lowercased())
        UserDefaults.standard.set(hostID, forKey: "chatGPTPlanHostID")
        let previous = new ? nil : saved.accounts.first { $0.clientID == saved.selected }
        busy = "Waiting for you to finish signing in with OpenAI…"
        status = nil
        revision += 1
        signingIn = Task {
            defer { signingIn = nil; busy = nil }
            do {
                if let id = previous?.clientID, let pending = refreshes[id] { _ = try? await pending.value }
                try Task.checkCancellation()
                let existing = saved.accounts.first { $0.clientID == previous?.clientID }
                let contact = try activity.accountContact(.signIn)
                var signedIn = false
                defer { activity.finishContact(contact, succeeded: signedIn) }
                let result = try await ChatGPTAuthorization.signIn(hostID: hostID, previous: existing,
                    pendingClientID: new ? saved.pendingClientID : nil, issued: { [self] id in
                        guard new, saved.pendingClientID != id else { return }
                        var state = saved
                        state.pendingClientID = id
                        try save(state)
                    }) { NSWorkspace.shared.open($0) }
                try Task.checkCancellation()
                signedIn = true
                let firstPlanUse = !(saved.confirmedPlans ?? []).contains(result.clientID)
                try replace(result, selecting: true)
                if result.canUsePlan {
                    status = firstPlanUse ? "Connected. Questions you choose to send will use your ChatGPT plan allowance." : nil
                } else { status = "You signed in. To use your plan here, approve plan usage with OpenAI." }
            } catch {
                status = Task.isCancelled ? "Sign-in canceled." : error.localizedDescription
            }
        }
    }

    func cancelSignIn() { signingIn?.cancel() }

    func signOut() {
        guard busy == nil, let id = saved.selected else { return }
        busy = "Signing out…"
        revision += 1
        Task {
            defer { busy = nil }
            if let pending = refreshes[id] { _ = try? await pending.value }
            guard let account = saved.accounts.first(where: { $0.clientID == id }) else { return }
            var revoked = true
            do {
                let contact = try activity.accountContact(.signOut)
                defer { activity.finishContact(contact, succeeded: revoked) }
                do { try await ChatGPTAuthorization.revoke(account) } catch { revoked = false }
            }
            catch { revoked = false }
            do {
                try replace(account.signedOut)
                status = revoked ? "Signed out on this Mac." : "Signed out on this Mac. Open ChatGPT Settings to check the connection at OpenAI."
            } catch { status = "Couldn’t clear the saved credentials in Keychain. Try signing out again." }
        }
    }

    private func refreshed(_ account: ChatGPTRegistration) async throws -> ChatGPTRegistration {
        let id = account.clientID
        if let existing = refreshes[id] { return try await existing.value }
        guard let latest = saved.accounts.first(where: { $0.clientID == id }), latest.isSignedIn else {
            throw ChatGPTAuthorization.Problem.reconnect
        }
        if latest.accessToken != account.accessToken { return latest }
        let task = Task { @MainActor () throws -> ChatGPTRegistration in
            defer { refreshes[id] = nil }
            let next: ChatGPTRegistration
            do {
                let contact = try activity.accountContact(.refresh)
                var refreshed = false
                defer { activity.finishContact(contact, succeeded: refreshed) }
                next = try await ChatGPTAuthorization.refresh(account)
                refreshed = true
            }
            catch ChatGPTAuthorization.Problem.reconnect {
                if saved.accounts.first(where: { $0.clientID == id })?.accessToken == account.accessToken {
                    try replace(account.signedOut)
                }
                throw ChatGPTAuthorization.Problem.reconnect
            }
            guard saved.accounts.first(where: { $0.clientID == id })?.accessToken == account.accessToken else {
                throw ChatGPTAuthorization.Problem.reconnect
            }
            try replace(next)
            return next
        }
        refreshes[id] = task
        return try await task.value
    }

    func answer(question: String, excerpt: String, accountID: String, permit: CamelCloudPermit,
                consent: AIQuestionConsent, phoneReview: AIActivityEntry.PhoneReview? = nil,
                policy: @escaping @MainActor @Sendable () throws -> (revision: Int, cloudEnabled: Bool)) async throws -> (text: String, model: String) {
        guard permit.purpose != .moduleHelp || consent == .reviewed else { throw CancellationError() }
        guard loaded, busy == nil, saved.selected == accountID,
              var account = saved.accounts.first(where: { $0.clientID == accountID }), account.canUsePlan, account.isSignedIn else {
            throw ChatGPTAuthorization.Problem.reconnect
        }
        let startRevision = revision
        let checkPolicy: @MainActor @Sendable () throws -> (revision: Int, cloudEnabled: Bool) = { [self] in
            try Task.checkCancellation()
            guard revision == startRevision, activeAccount?.id == accountID, activeAccount?.canUsePlan == true else {
                throw ChatGPTAuthorization.Problem.reconnect
            }
            return try policy()
        }
        func request(_ registration: ChatGPTRegistration) async throws -> (text: String, model: String) {
            _ = try checkPolicy()
            let contact = try activity.accountContact(.models)
            var attempt: UUID?
            var catalogFinished = false
            do {
                let response = try await ChatGPTPlanInference.answer(question: question, excerpt: excerpt, accessToken: registration.accessToken,
                    permit: permit, accountID: accountID, policy: checkPolicy) { [self] outgoing in
                        activity.finishContact(contact, succeeded: true)
                        catalogFinished = true
                        attempt = try activity.beginCloud(model: outgoing.model, prompt: outgoing.prompt, request: outgoing.body,
                                                          consent: consent, purpose: permit.purpose, phoneReview: phoneReview)
                    }
                if let attempt { activity.finishCloud(attempt, model: response.model, response: response.text) }
                return response
            } catch {
                if !catalogFinished { activity.finishContact(contact, succeeded: false) }
                if let attempt {
                    activity.finishCloud(attempt, model: nil, response: nil, detail: (error as? ChatGPTPlanInference.Problem)?.localizedDescription)
                }
                throw error
            }
        }
        _ = try checkPolicy()
        if account.expires.timeIntervalSinceNow < 60 { account = try await refreshed(account) }
        let result: (text: String, model: String)
        do { result = try await request(account) }
        catch ChatGPTPlanInference.Problem.unauthorized {
            _ = try checkPolicy()
            account = try await refreshed(account)
            result = try await request(account)
        }
        _ = try checkPolicy()
        return result
    }

}

struct ChatGPTAccountSettings: View {
    @ObservedObject var connection: ChatGPTConnection

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Use your ChatGPT plan in Sakina").font(.headline)
            Text("OpenAI handles sign-in. Questions you send use your eligible ChatGPT plan, and answers appear here in Sakina.")
                .font(.callout)
            if connection.accounts.count > 1 {
                Picker("ChatGPT account", selection: Binding(get: { connection.activeAccount?.id ?? "" }, set: connection.select)) {
                    ForEach(connection.accounts) { account in Text(account.label).tag(account.id) }
                }.pickerStyle(.radioGroup).disabled(connection.busy != nil)
            } else if let active = connection.activeAccount { Text(active.label).font(.callout) }
            if let busy = connection.busy {
                HStack {
                    ProgressView().controlSize(.small)
                    Text(busy)
                    if connection.canCancelSignIn { Button("Cancel", action: connection.cancelSignIn) }
                }
            } else if connection.loaded {
                if connection.activeAccount?.canUsePlan != true {
                    Text("Your browser opens for sign-in with OpenAI.").font(.caption).foregroundStyle(.secondary)
                    Button("Continue with ChatGPT") { connection.signIn(new: connection.activeAccount == nil) }
                        .buttonStyle(.borderedProminent).accessibilityIdentifier("ai.chatGPT.signIn")
                }
                if connection.activeAccount != nil {
                    HStack {
                        if connection.activeAccount?.canUsePlan == true {
                            Button("Reconnect") { connection.signIn(new: false) }
                        }
                        Button("Add another account") { connection.signIn(new: true) }
                        if connection.activeAccount?.isSignedIn == true {
                            Button("Sign out", action: connection.signOut)
                        }
                    }
                }
            } else {
                Button("Open saved accounts") { Task { await connection.load() } }
            }
            if let status = connection.status { Text(status).font(.callout) }
            if connection.activeAccount != nil {
                HStack {
                    Link("Manage plan usage", destination: ChatGPTConnection.usageURL)
                    Link("OpenAI privacy controls", destination: URL(string: "https://openai.com/consumer-privacy/")!)
                }
            }
        }.task { await connection.load() }
    }
}
