import AppKit
import Combine
import UniformTypeIdentifiers
import SakinaCore

@MainActor
final class AppModel: ObservableObject {
    @Published private(set) var snapshot: TodaySnapshot?
    @Published var error: String? { didSet { offerPlanUsage = false } }
    @Published private(set) var offerPlanUsage = false
    @Published var student: Bool { didSet { defaults.set(student, forKey: "courseExample"); updatePreferences() } }
    @Published var samples: Bool { didSet { defaults.set(samples, forKey: "samples"); updatePreferences() } }
    @Published var light: Bool { didSet { defaults.set(light, forKey: "light") } }
    @Published var showSetup: Bool { didSet { if !showSetup { defaults.set(true, forKey: "hasVisitedWelcome") } } }
    @Published private(set) var vaultName: String?
    @Published private(set) var vaultLocation: String?
    @Published private(set) var coachVaultScope = UUID()
    @Published private(set) var discoveredVaults: [URL] = []
    @Published private(set) var vaultRegistryState: VaultRegistryState = .missing
    @Published private(set) var recentVaultNotes: [RecentVaultNote]?
    @Published private(set) var passages: [Passage] = []
    struct NoteAnswer {
        let text: String
        let credit: String
        let source: Passage
        let evidence: String
        let generated: Bool
        let cloud: Bool
    }
    @Published private(set) var answer: NoteAnswer?
    @Published private(set) var progress = "Searching on this Mac…"
    @Published private(set) var answering = false
    @Published private(set) var lastCapture: String?
    @Published private(set) var lastBrowserRead: Date?
    @Published private(set) var phoneCode: String?
    @Published private(set) var phoneAddress: String?
    @Published private(set) var phoneStarting = false
    @Published private(set) var phoneActive = false
    @Published private(set) var modelStatus = ""
    let qwen = QwenModel()
    let gemma = QwenModel(artifact: .gemma)
    @Published var ai: AnswerPreferences {
        didSet {
            guard ai != oldValue else { return }
            defaults.set(ai.route.rawValue, forKey: "ai.answerRoute")
            defaults.set(ai.answerMode.rawValue, forKey: "answerMode")
            defaults.set(ai.engine.rawValue, forKey: "ai.macEngine")
            defaults.set(ai.automaticSummaries, forKey: "ai.automaticSummaries")
            inferenceRevision += 1
            cancelAsk()
            answer = nil
        }
    }
    private(set) var inferenceRevision = 0
    var answerMode: AnswerMode { ai.answerMode }
    var automaticMode: AnswerMode { ai.automaticMode }
    var welcomeMode: AnswerMode { ai.welcomeMode }
    @Published var moduleHelpSelection = "workspace"
    let moduleHelpThreads = ModuleHelpThreads()
    let activity = AIActivity.shared
    lazy var chatGPT = ChatGPTConnection(activity: activity)
    @Published private(set) var pendingQuestion: String?
    private(set) var reviewID = UUID()
    @Published private(set) var legacyAIKeys = ["hasOpenAIKey", "savedKey.claude", "savedKey.gemini"].contains { UserDefaults.standard.bool(forKey: $0) }

    func removeLegacyAIKeys() {
        do {
            for (flag, account) in [("hasOpenAIKey", "openai-api-key"), ("savedKey.claude", "claude-api-key"), ("savedKey.gemini", "gemini-api-key")] where defaults.bool(forKey: flag) {
                try LocalSecrets.remove(account)
                defaults.removeObject(forKey: flag)
            }
            legacyAIKeys = false
        } catch { self.error = "Couldn’t remove an old key from Keychain. You can try again." }
    }

    private let defaults = UserDefaults.standard
    private var workspace: Workspace
    private var root: URL?
    @Published private(set) var phoneDevices: [PhoneServer.PairedPhone] = []
    let phoneCloud = PhoneCloudQuestions()
    @Published var phoneShareCloud = false { didSet { phoneCloud.reset() } }
    private(set) var phoneSourceRevision = UUID()
    @Published var phoneShareMemory = false {
        didSet { phoneSourceRevision = UUID(); phoneHistory.removeAll() }
    }
    @Published var phoneSharedScopes = Set<String>() {
        didSet { phoneSourceRevision = UUID(); phoneHistory.removeAll(); phoneCloud.reset() }
    }
    var phoneHistory: [UUID: [String: [String]]] = [:]
    func revokePhone(_ id: UUID) { server?.revokePhone(id) }
    var phoneQuestion: ((UUID, String, String) async -> PhoneAnswer?)?
    var phoneSections: ((Set<String>) -> [PhoneSection])?
    private var server: PhoneServer?
    private var queryTask: Task<Void, Never>?
    private var passageQuery: String?
    private var changeObserver: AnyCancellable?
    private var registryReadID = 0
    private var registrations: [VaultSetupFiles.Registration] = []
    private var recentNotesReadID = 0
    private var authorizingRegistry = false
    private var refreshID = 0
    private var captureAttempt: (id: UUID, title: String)?
    @Published private(set) var saving = false

    init() {
        defaults.register(defaults: ["samples": false])
        // The previous preview recorded the absolute vault path in a daily quote pointer.
        defaults.removeObject(forKey: "vaultQuotePointer")
        ai = AnswerPreferences(storedMode: defaults.string(forKey: "answerMode"),
                               storedEngine: defaults.string(forKey: "ai.macEngine"),
                               automatic: defaults.object(forKey: "ai.automaticSummaries") as? Bool ?? true,
                               storedRoute: defaults.string(forKey: "ai.answerRoute"))
        student = defaults.bool(forKey: "courseExample")
        samples = defaults.bool(forKey: "samples")
        light = defaults.bool(forKey: "light")
        showSetup = !defaults.bool(forKey: "hasVisitedWelcome")
        workspace = Workspace(root: nil, student: defaults.bool(forKey: "courseExample"), samples: defaults.bool(forKey: "samples"))
        if let data = defaults.data(forKey: "vaultBookmark") {
            do {
                var stale = false
                let url = try URL(resolvingBookmarkData: data, options: [.withSecurityScope, .withoutUI],
                                  relativeTo: nil, bookmarkDataIsStale: &stale)
                try useFolder(url, renew: stale)
            } catch {
                QuoteModuleState.forgetVaultSelections()
                self.error = "Choose your vault folder again in Setup. The saved permission could not be restored."
                showSetup = true
            }
        }
        changeObserver = NotificationCenter.default.publisher(for: Workspace.tasksChanged)
            .receive(on: DispatchQueue.main).sink { [weak self] _ in self?.refresh() }
        refresh()
    }

    func refresh() {
        modelStatus = LocalAnswer.status
        let current = workspace
        refreshID += 1
        let id = refreshID
        Task {
            do {
                let value = try await current.today()
                guard current === workspace, id == refreshID else { return }
                snapshot = value
            } catch {
                guard current === workspace, id == refreshID else { return }
                snapshot = nil
                self.error = error.localizedDescription
            }
        }
    }

    private func updatePreferences() {
        let current = workspace, mode = student, visible = samples
        Task {
            do {
                _ = try await current.preferences(student: mode, samples: visible)
                if current === workspace { refresh() }
            } catch { if current === workspace { self.error = error.localizedDescription } }
        }
    }

    func refreshDiscoveredVaults() {
        guard !authorizingRegistry, let registry = VaultSetup.registry else { return }
        readVaultList(at: registry)
    }

    private func readVaultList(at registry: URL, selection: URL? = nil) {
        registryReadID += 1
        let id = registryReadID
        let bookmark = defaults.data(forKey: "vaultRegistryBookmark")
        let read = Task.detached(priority: .utility) {
            try VaultSetup.readRegistry(at: registry, savedBookmark: bookmark, selection: selection)
        }
        Task {
            let result = await read.result
            guard registryReadID == id else { return }
            if selection != nil { authorizingRegistry = false }
            switch result {
            case .success(let list):
                if let data = list.bookmark { defaults.set(data, forKey: "vaultRegistryBookmark") }
                registrations = list.vaults
                discoveredVaults = list.vaults.map(\.url)
                vaultRegistryState = .available
            case .failure(let failure):
                registrations = []
                discoveredVaults = []
                switch (failure as NSError).code {
                case CocoaError.fileReadNoSuchFile.rawValue, CocoaError.fileNoSuchFile.rawValue:
                    vaultRegistryState = .missing
                case CocoaError.fileReadNoPermission.rawValue:
                    vaultRegistryState = .needsPermission
                default:
                    vaultRegistryState = .unreadable
                }
                if selection != nil { error = failure.localizedDescription }
            }
        }
    }

    func requestVaultListAccess() {
        guard !authorizingRegistry, let registry = VaultSetup.registry else { return }
        authorizingRegistry = true
        registryReadID += 1
        guard let url = VaultSetup.registryPanel(for: registry) else {
            authorizingRegistry = false
            return
        }
        guard url.standardizedFileURL == registry.standardizedFileURL else {
            url.stopAccessingSecurityScopedResource()
            authorizingRegistry = false
            error = "Choose Obsidian’s obsidian.json file to read its vault list."
            return
        }
        readVaultList(at: registry, selection: url)
    }

    func connectVault(_ suggested: URL? = nil) {
        let prompt = "Use this folder"
        let message = suggested.map { "Confirm access to “\($0.lastPathComponent)” so Sakina can search notes and save tasks there." }
            ?? "Choose the folder where you keep your Markdown notes."
        guard let selection = VaultSetup.folderPanel(at: suggested, prompt: prompt, message: message) else { return }
        defer { selection.stopAccessingSecurityScopedResource() }
        if let suggested, selection.resolvingSymlinksInPath().standardizedFileURL.path != suggested.resolvingSymlinksInPath().standardizedFileURL.path {
            error = "That is a different folder. Choose the listed vault, or use the option to browse for another folder."
            return
        }
        do { try connectSelectedFolder(selection) }
        catch { self.error = error.localizedDescription }
    }

    func createVault(named input: String) {
        do {
            let name = try VaultSetupFiles.folderName(input)
            let documents = VaultSetup.accountHome?.appendingPathComponent("Documents", isDirectory: true)
            guard let parent = VaultSetup.folderPanel(at: documents, prompt: "Create vault here",
                message: "Sakina will create a new folder named “\(name)” in this location.") else { return }
            defer { parent.stopAccessingSecurityScopedResource() }
            let folder = try VaultSetupFiles.createVault(named: name, in: parent)
            do { try connectSelectedFolder(folder) }
            catch {
                self.error = "Created “\(folder.path)” but could not save access. Choose that folder to connect it."
            }
        } catch { self.error = error.localizedDescription }
    }

    private func connectSelectedFolder(_ url: URL) throws {
        let data = try url.bookmarkData(options: .withSecurityScope, includingResourceValuesForKeys: nil, relativeTo: nil)
        var stale = false
        let scoped = try URL(resolvingBookmarkData: data, options: [.withSecurityScope, .withoutUI],
                             relativeTo: nil, bookmarkDataIsStale: &stale)
        try useFolder(scoped, renew: stale)
        if !stale { defaults.set(data, forKey: "vaultBookmark") }
        refresh()
    }

    private func useFolder(_ url: URL, renew: Bool) throws {
        guard url.startAccessingSecurityScopedResource() else { throw WorkspaceError.unsafeFile }
        do {
            let attributes = try url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
            guard attributes.isDirectory == true, attributes.isSymbolicLink != true else { throw WorkspaceError.unsafeFile }
            if renew {
                let data = try url.bookmarkData(options: .withSecurityScope, includingResourceValuesForKeys: nil, relativeTo: nil)
                defaults.set(data, forKey: "vaultBookmark")
            }
        } catch {
            url.stopAccessingSecurityScopedResource()
            throw error
        }
        installWorkspace(url)
    }

    func disconnectVault() {
        defaults.removeObject(forKey: "vaultBookmark")
        installWorkspace(nil)
        refresh()
    }

    private func installWorkspace(_ url: URL?) {
        if url == nil || (root != nil && root != url) {
            QuoteModuleState.forgetVaultSelections()
        }
        stopPhone()
        workspace.revoke()
        cancelAsk()
        root = url
        snapshot = nil
        recentVaultNotes = nil
        passages = []
        answer = nil
        error = nil
        lastCapture = nil
        captureAttempt = nil
        saving = false
        vaultName = url?.lastPathComponent
        vaultLocation = url?.path
        workspace = Workspace(root: url, student: student, samples: samples, ownsSecurityScope: url != nil)
        coachVaultScope = UUID()
    }

    func coachMemory(_ coachID: String) async throws -> String {
        let current = workspace
        let text = try await current.coachMemory(coachID)
        guard current === workspace else { throw WorkspaceError.vaultRequired }
        try Task.checkCancellation()
        return text
    }

    func saveCoachMemory(_ text: String, coachID: String, expectedScope: UUID) async throws {
        guard expectedScope == coachVaultScope else { throw WorkspaceError.vaultRequired }
        let current = workspace
        try await current.saveCoachMemory(text, coachID: coachID)
        guard current === workspace else { throw WorkspaceError.vaultRequired }
    }

    func saveCoachTask(_ text: String, id: UUID, expectedScope: UUID) async throws {
        guard expectedScope == coachVaultScope else { throw WorkspaceError.vaultRequired }
        let current = workspace
        let saved = try await current.capture(id: id, title: text)
        guard current === workspace else { throw WorkspaceError.vaultRequired }
        guard saved.tasks.contains(where: { $0.id == id }) else { throw WorkspaceError.missing }
    }

    func openCoachMemory(_ coachID: String) {
        let current = workspace
        Task {
            do {
                let source = try await current.coachMemoryURL(coachID)
                guard current === workspace else { return }
                guard let source else {
                    error = "Save a reflection to create this conversation’s note in your vault."
                    return
                }
                openVaultSource(source)
            } catch {
                if current === workspace { self.error = error.localizedDescription }
            }
        }
    }

    func rhythmPrep(for title: String) async -> [Passage] {
        guard root != nil else { return [] }
        let current = workspace
        let matches = (try? await current.prepPassages(for: title)) ?? []
        return current === workspace && !Task.isCancelled ? matches : []
    }

    func vaultTasksStillCurrent() async -> Bool {
        let current = workspace
        guard let latest = try? await current.today(), current === workspace else { return false }
        return latest.vaultReady && latest.tasks == snapshot?.tasks
    }

    func openRhythmSource(_ passage: Passage) {
        openVaultSource(passage.url)
    }

    func refreshRecentVaultNotes() async {
        guard root != nil else { return }
        let current = workspace
        recentNotesReadID += 1
        let id = recentNotesReadID
        let notes = (try? await current.recentNotes()) ?? []
        guard current === workspace, id == recentNotesReadID, !Task.isCancelled else { return }
        recentVaultNotes = notes
    }

    func vaultQuoteCollection(selection: VaultQuotePointer?) async throws -> [VaultQuote] {
        try await workspace.quoteCollection(selection: selection)
    }

    private var obsidianRegistration: VaultSetupFiles.Registration? {
        guard let root else { return nil }
        return registrations.first { $0.url.standardizedFileURL.path == root.standardizedFileURL.path && !$0.id.isEmpty }
    }

    var canOpenVaultInObsidian: Bool {
        obsidianRegistration != nil && NSWorkspace.shared.urlForApplication(withBundleIdentifier: "md.obsidian") != nil
    }

    func openVaultInObsidian() {
        guard canOpenVaultInObsidian, let registration = obsidianRegistration,
              let url = obsidianURL(vaultID: registration.id) else { return }
        if !NSWorkspace.shared.open(url) { error = "Could not open the vault in Obsidian." }
    }

    func openRecentVaultNote(_ note: RecentVaultNote) {
        guard recentVaultNotes?.contains(note) == true else { return }
        openVaultSource(note.url)
    }

    func openVaultQuoteSource(_ reading: VaultQuote) {
        openVaultSource(reading.source)
    }

    func openVaultSource(_ url: URL) {
        let current = workspace
        Task {
            let canOpen = (try? await current.isOpenableNote(url)) == true
            guard current === workspace, let root else { return }
            guard canOpen else { error = "This note is no longer available in your vault."; return }
            if canOpenVaultInObsidian, let registration = obsidianRegistration {
                let relative = url.pathComponents.dropFirst(root.pathComponents.count).joined(separator: "/")
                if let link = obsidianURL(vaultID: registration.id, relativeNote: relative), NSWorkspace.shared.open(link) { return }
            }
            if !NSWorkspace.shared.open(url) { error = "Could not open the note." }
        }
    }

    private func obsidianURL(vaultID: String, relativeNote: String? = nil) -> URL? {
        let allowed = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")
        var components = URLComponents()
        components.scheme = "obsidian"
        components.host = "open"
        var items = [URLQueryItem(name: "vault", value: vaultID.addingPercentEncoding(withAllowedCharacters: allowed))]
        if let relativeNote {
            items.append(URLQueryItem(name: "file", value: relativeNote.addingPercentEncoding(withAllowedCharacters: allowed)))
        }
        components.percentEncodedQueryItems = items
        return components.url
    }

    func capture(_ title: String) async -> Bool {
        guard !saving else { return false }
        guard root != nil else {
            showSetup = true
            error = WorkspaceError.vaultRequired.localizedDescription
            return false
        }
        lastCapture = nil
        saving = true
        let current = workspace
        let id = captureAttempt.flatMap { $0.title == title ? $0.id : nil } ?? UUID()
        captureAttempt = (id, title)
        defer { if current === workspace { saving = false } }
        do {
            let result = try await current.capture(id: id, title: title)
            guard current === workspace, result.tasks.contains(where: { $0.id == id }) else { return false }
            captureAttempt = nil
            lastCapture = "Saved to Sakina Tasks.md"
            refresh()
            return true
        } catch {
            if current === workspace { self.error = error.localizedDescription }
            return false
        }
    }

    func complete(_ task: VaultTask) {
        let current = workspace
        Task {
            do { _ = try await current.complete(id: task.id, completed: !task.completed) }
            catch { if current === workspace { self.error = error.localizedDescription } }
        }
    }

    private enum QueryAction { case search, ask, review }

    func search(_ text: String) { find(text, action: .search) }
    func ask(_ text: String) {
        // A review may contain a shortened passage. Only its Send button can submit it.
        guard pendingQuestion == nil else { return }
        find(text, action: .ask)
    }
    func reviewForChatGPT(_ text: String) {
        guard ai.route.allowsCloud, pendingQuestion == nil else { return }
        if let passageQuery, passageQuery.utf8.elementsEqual(text.utf8), !passages.isEmpty, !answering {
            reviewID = UUID()
            pendingQuestion = String(text.prefix(500))
        } else {
            find(text, action: .review)
        }
    }

    private func find(_ text: String, action: QueryAction) {
        cancelAsk()
        answer = nil
        passages = []
        passageQuery = nil
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        let current = workspace
        let account = ai.route == .subscription && action == .ask ? chatGPT.activeAccount : nil
        let accountRevision = account == nil ? nil : chatGPT.revision
        progress = "Finding the passage on this Mac…"
        answering = true
        queryTask = Task {
            defer { if !Task.isCancelled { answering = false } }
            do {
                let matches = try await current.search(text)
                try Task.checkCancellation()
                passages = matches
                passageQuery = text
                guard action != .search, let first = matches.first else { return }
                let question = String(text.prefix(500))
                if action == .review || answerMode == .openAI {
                    guard ai.route.allowsCloud else { return }
                    reviewID = UUID()
                    pendingQuestion = question
                    if action == .ask, ai.route == .subscription, let account, account.canUsePlan,
                       accountRevision == chatGPT.revision, chatGPT.busy == nil {
                        sendQuestion(accountID: account.id, excerpt: first.answerEvidence, displayedID: reviewID,
                                     question: question, consent: .chatGPTPreference)
                    }
                    return
                }
                guard answerMode != .passages else { return }
                progress = "Answering on this Mac with " + ai.engine.rawValue + "…"
                let evidence = first.answerEvidence
                let reply = await localReply(purpose: .question, source: first.title, question: question, passage: evidence, appleInstructions: """
                    Answer briefly using only the quoted note title and passage as evidence.
                    Describe what the note says. Give a name only if the note supplies it.
                    If the note does not answer the question, say so.
                    """, applePrompt: "Question: " + question + "\n" + evidence)
                try Task.checkCancellation()
                switch reply {
                case .generated(let result):
                    answer = NoteAnswer(text: result.text, credit: result.credit, source: first,
                                        evidence: ai.engine == .apple ? evidence : LocalModelArtifact.quotedPassage(evidence),
                                        generated: true, cloud: false)
                case .unavailable(let reason), .failed(let reason):
                    answer = NoteAnswer(text: reason, credit: "Source passage on this Mac", source: first, evidence: evidence, generated: false, cloud: false)
                }
            } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
        }
    }

    func cancelAsk() {
        pendingQuestion = nil
        queryTask?.cancel()
        queryTask = nil
        answering = false
    }

    func forgetAIPreferences() {
        ai = AnswerPreferences(storedMode: nil, storedEngine: nil)
        for key in ["answerMode", "ai.answerRoute", "ai.macEngine", "ai.automaticSummaries"] { defaults.removeObject(forKey: key) }
    }

    func exportAIPreferences() {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.json]
        panel.nameFieldStringValue = "Sakina AI preferences.json"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            try encoder.encode(ai).write(to: url, options: .atomic)
        } catch { self.error = "Couldn’t export these preferences." }
    }

    func sendReviewedQuestion(usingPlan accountID: String, excerpt: String, reviewID displayedID: UUID, question: String) {
        sendQuestion(accountID: accountID, excerpt: excerpt, displayedID: displayedID, question: question, consent: .reviewed)
    }

    private func sendQuestion(accountID: String, excerpt: String, displayedID: UUID, question: String, consent: AIQuestionConsent) {
        guard ai.route.permits(consent), displayedID == reviewID, let current = pendingQuestion,
              current.utf8.elementsEqual(question.utf8), let first = passages.first,
              let account = chatGPT.activeAccount, account.id == accountID, account.canUsePlan else { return }
        guard ReviewedExcerpt.isValid(excerpt, within: first.answerEvidence) else {
            error = "Choose a passage from this note and review it again."; return
        }
        let approvalRevision = inferenceRevision
        let accountRevision = chatGPT.revision
        let permit: CamelCloudPermit
        do { permit = try CamelCloudPermit(question: question, excerpt: excerpt, accountID: accountID, revision: approvalRevision) }
        catch { self.error = "Sakina couldn’t verify approval for this excerpt."; return }
        cancelAsk()
        answering = true
        progress = "Contacting OpenAI with your ChatGPT plan…"
        queryTask = Task {
            defer { if !Task.isCancelled { answering = false } }
            do {
                let start = ContinuousClock.now
                let response = try await chatGPT.answer(question: question, excerpt: excerpt, accountID: accountID, permit: permit, consent: consent,
                    policy: { [self] in
                        guard ai.route.permits(consent), inferenceRevision == approvalRevision, chatGPT.revision == accountRevision else { throw CancellationError() }
                        return (inferenceRevision, true)
                    })
                try Task.checkCancellation()
                let latency = start.duration(to: .now).formatted(.units(allowed: [.seconds, .milliseconds], width: .abbreviated, maximumUnitCount: 2))
                answer = NoteAnswer(text: response.text, credit: "OpenAI · " + response.model + " · " + latency,
                                    source: first, evidence: excerpt, generated: true, cloud: true)
            } catch {
                guard !Task.isCancelled else { return }
                self.error = error.localizedDescription
                if answer == nil {
                    answer = NoteAnswer(text: "ChatGPT couldn’t complete this answer.", credit: "Source passage on this Mac",
                                        source: first, evidence: excerpt, generated: false, cloud: false)
                }
                offerPlanUsage = (error as? ChatGPTPlanInference.Problem)?.isUsageLimited == true
            }
        }
    }

    func open(_ passage: Passage) {
        guard passages.contains(passage), let root else { return }
        let path = passage.url.standardizedFileURL
        guard path.resolvingSymlinksInPath().pathComponents.starts(with: root.resolvingSymlinksInPath().pathComponents),
              path.pathExtension.lowercased() == "md" else { error = WorkspaceError.unsafeFile.localizedDescription; return }
        NSWorkspace.shared.open(path)
    }

    func phonePassage(_ question: String) async -> Passage? {
        let current = workspace
        let first = try? await current.search(question).first
        return current === workspace && !Task.isCancelled ? first : nil
    }

    func answerPairedVault(_ question: String, scope: String) async -> PhoneAnswer? {
        let current = workspace
        let revision = inferenceRevision
        let sourceRevision = phoneSourceRevision
        @MainActor func allowed() -> Bool {
            sourceRevision == phoneSourceRevision && phoneSharedScopes.contains(scope) && current === workspace && !samples &&
                scope == CoachDirectory.scopeID("paired-vault", identity: coachVaultScope.uuidString)
        }
        guard allowed(), let matches = try? await current.search(question), allowed(), !Task.isCancelled else { return nil }
        guard let first = matches.first else {
            return PhoneAnswer(text: "I couldn’t find a matching passage in this folder.", credit: "Your Mac", sources: [])
        }
        let evidence = first.answerEvidence
        let reply = await localReply(purpose: .question, source: first.title, question: question, passage: evidence,
                                    appleInstructions: "Answer briefly using the quoted note as evidence. If it does not answer the question, say so.",
                                    applePrompt: "Question: " + question + "\n" + evidence)
        guard allowed(), revision == inferenceRevision, !Task.isCancelled else { return nil }
        if case .generated(let result) = reply {
            return PhoneAnswer(text: result.text, credit: result.credit, sources: [first.title, first.text])
        }
        return PhoneAnswer(text: first.text, credit: "Matching passage on your Mac", sources: [first.title])
    }

    func sharePhone(origin: String, owner: String) {
        guard root != nil else { error = WorkspaceError.vaultRequired.localizedDescription; return }
        stopPhone()
        phoneStarting = true
        let newServer = PhoneServer(service: workspace)
        newServer.onPairingsChanged = { [weak self] devices in
            guard let self else { return }
            if devices.count > self.phoneDevices.count { self.phoneCode = nil }
            let ids = Set(devices.map(\.id))
            self.phoneDevices = devices
            self.phoneCloud.retainDevices(ids)
            self.phoneHistory = self.phoneHistory.filter { ids.contains($0.key) }
        }
        newServer.answerQuestion = { [weak self] device, scope, question in
            guard let self, self.phoneSharedScopes.contains(scope),
                  let reply = await self.phoneQuestion?(device, scope, question),
                  self.phoneSharedScopes.contains(scope) else { return nil }
            return reply
        }
        newServer.cloudReview = { [weak self] device, scope, question, excerpt in
            guard let self else { return nil }
            return await self.phoneCloud.review(model: self, device: device, scope: scope, question: question, excerpt: excerpt)
        }
        newServer.cloudSend = { [weak self] device, id in
            guard let self else { return nil }
            return try await self.phoneCloud.send(model: self, device: device, id: id)
        }
        newServer.sharedSections = { [weak self] in
            guard let self else { return [] }
            return self.phoneSections?(self.phoneSharedScopes) ?? []
        }
        newServer.onAuthenticatedRead = { [weak self, weak newServer] in
            guard let self, let newServer, self.server === newServer else { return }
            self.lastBrowserRead = .now
        }
        newServer.onUnexpectedStop = { [weak self, weak newServer] error in
            guard let self, let newServer, self.server === newServer else { return }
            self.stopPhone()
            self.error = "Phone sharing stopped. " + error.localizedDescription
        }
        server = newServer
        Task {
            do {
                let (_, code) = try await newServer.start(origin: origin, owner: owner)
                guard server === newServer else { newServer.stop(); return }
                phoneStarting = false
                phoneActive = true
                phoneCode = code
                phoneAddress = origin
            } catch {
                if server === newServer { stopPhone(); self.error = error.localizedDescription }
            }
        }
    }

    func renewPhoneCode() {
        phoneCode = server?.renewPairingCode()
        lastBrowserRead = nil
    }

    func stopPhone() {
        server?.stop()
        server = nil
        phoneShareCloud = false
        phoneShareMemory = false
        phoneSharedScopes.removeAll()
        phoneStarting = false
        phoneCode = nil
        phoneAddress = nil
        phoneActive = false
        lastBrowserRead = nil
    }
}
