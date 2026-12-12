import AppKit
import Combine
import CryptoKit
import SakinaCore
import UniformTypeIdentifiers

@MainActor
final class GoogleConnection: ObservableObject {
    private struct Saved: Codable {
        let client: GoogleDesktopClient
        let grant: GoogleGrant?
        var requestedSources: Set<GoogleSource>? = nil
        var coachGrantID: String? = nil
    }

    #if SAKINA_UI_TESTING
    // A rebuilt ad-hoc test app must never request access to an older run’s Keychain item.
    private static let account = "google-test-" + (ProcessInfo.processInfo.environment["SAKINA_GOOGLE_TEST_ID"] ?? "empty")
    private static let savedFlag = account + "-saved"
    #else
    private static let account = "google-desktop-connection"
    private static let savedFlag = "googleConnectionInKeychain"
    #endif
    private let api = GoogleAPI()
    private let bundled: GoogleDesktopClient?
    @Published private var saved: Saved?
    @Published var selection: Set<GoogleSource> = [.calendar]
    @Published private(set) var rows: [GoogleSource: [GoogleRow]] = [:]
    @Published private(set) var fetched: [GoogleSource: Date] = [:]
    @Published private(set) var failures: [GoogleSource: GoogleError] = [:]
    @Published private(set) var message: String?
    @Published private(set) var busy: String?
    @Published private(set) var accountRevision = 0
    @Published private var calendarDay: (day: DateInterval, events: [RhythmEvent])?
    private var lastCalendarAttempt: Date?
    private var work: Task<Void, Never>?
    private var operation = 0

    var configured: Bool { client != nil }
    var hasBundledClient: Bool { bundled != nil }
    var usesReleaseClient: Bool { bundled != nil && client?.clientID == bundled?.clientID }
    var connected: Set<GoogleSource> { saved?.grant?.sources ?? [] }
    var restoringCoachAccount: Bool { saved == nil && UserDefaults.standard.bool(forKey: Self.savedFlag) }
    var coachAccountIdentity: String? {
        guard let saved, let grant = saved.grant else { return nil }
        if let id = saved.coachGrantID { return id }
        // Keep old Keychain records readable. The next normal refresh carries this ID forward.
        let identity = Data((saved.client.clientID + "\u{0}" + grant.refresh).utf8)
        return SHA256.hash(data: identity).map { String(format: "%02x", $0) }.joined()
    }
    var rhythmCalendarCovered: Bool {
        guard connected.contains(.calendar), failures[.calendar] == nil, let calendarDay else { return false }
        return calendarDay.day == Calendar.current.dateInterval(of: .day, for: .now)
    }
    var rhythmEvents: [RhythmEvent] { rhythmCalendarCovered ? calendarDay?.events ?? [] : [] }
    var authorized: Set<GoogleSource> { saved?.grant?.authorizedSources ?? [] }
    var fitbitStatus: FitbitReadStatus {
        FitbitReadStatus(authorized: authorized.contains(.fitbit), requested: lastRequested.contains(.fitbit),
                         failure: failures[.fitbit], fetched: fetched[.fitbit], hasSample: rows[.fitbit]?.first != nil)
    }
    var fitbitHelpStatus: String {
        // A successful API check can be shared without disclosing whether the tracker returned activity.
        let status = fitbitStatus
        if case .failed(let error) = status { return status.title + ". " + error.localizedDescription }
        return status.readVerified ? "Fitbit authorized. Daily activity endpoint verified." : status.title
    }
    var lastRequested: Set<GoogleSource> {
        guard saved?.grant != nil else { return [] }
        return saved?.requestedSources ?? authorized
    }
    var hasSavedClient: Bool { saved != nil || UserDefaults.standard.bool(forKey: Self.savedFlag) }
    private var client: GoogleDesktopClient? { saved?.client }

    init() {
        bundled = Bundle.main.url(forResource: "SakinaGoogleClient", withExtension: "json")
            .flatMap { try? Self.readClient(at: $0) }
        guard UserDefaults.standard.bool(forKey: Self.savedFlag) else { return }
        run("Opening Google connection…") { [self] in
            // A Keychain prompt must leave Today and task capture responsive.
            let account = Self.account
            let data = try await Task.detached { try LocalSecrets.read(account) }.value
            try Task.checkCancellation()
            guard let data else { UserDefaults.standard.removeObject(forKey: Self.savedFlag); return }
            saved = try JSONDecoder().decode(Saved.self, from: data)
            if let grant = saved?.grant {
                selection = saved?.requestedSources ?? grant.authorizedSources
                failures[.fitbit] = grant.fitbitSetupError
                try await fetch()
            } else if let draft = saved?.requestedSources {
                selection = draft
            }
        }
    }

    private static func readClient(at url: URL) throws -> GoogleDesktopClient {
        guard try url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile == true else {
            throw GoogleError.clientFile
        }
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        return try GoogleDesktopClient.imported(file.read(upToCount: 65_537) ?? Data())
    }

    func chooseClient(sources: Set<GoogleSource>) -> Bool {
        guard busy == nil, connected.isEmpty else { return false }
        let panel = NSOpenPanel()
        panel.directoryURL = VaultSetup.accountHome?.appendingPathComponent("Downloads", isDirectory: true)
        #if SAKINA_UI_TESTING
        if let directory = ProcessInfo.processInfo.environment["SAKINA_IMPORT_DIRECTORY"] {
            panel.directoryURL = URL(fileURLWithPath: directory, isDirectory: true)
        }
        #endif
        panel.allowedContentTypes = [.json]
        panel.prompt = "Use setup file"
        panel.message = "Choose the setup file Google downloaded for you."
        guard panel.runModal() == .OK, let url = panel.url else { return false }
        return importSetupFile(at: url, sources: sources)
    }

    func importSetupFile(at url: URL, sources: Set<GoogleSource>) -> Bool {
        guard busy == nil, connected.isEmpty, saved != nil || !hasSavedClient else { return false }
        guard url.isFileURL, url.pathExtension.lowercased() == "json" else {
            message = GoogleError.clientFile.localizedDescription
            return false
        }
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        do {
            let client = try Self.readClient(at: url)
            try store(Saved(client: client, grant: nil, requestedSources: sources))
            selection = sources
            message = nil
            return true
        } catch {
            message = Self.describe(error)
            return false
        }
    }

    func useBundledClient(sources: Set<GoogleSource>) throws {
        guard busy == nil, !hasSavedClient, let bundled else { throw GoogleError.clientFile }
        try store(Saved(client: bundled, grant: nil, requestedSources: sources))
        selection = sources
        message = "Sakina’s sign-in is ready. Google will ask you to approve access."
    }

    func personalServicesURL(for sources: Set<GoogleSource>, reportedProject: String? = nil) -> URL? {
        guard !usesReleaseClient, let client else { return nil }
        return GoogleSource.enableServicesURL(for: sources, projectID: reportedProject ?? client.projectID)
    }

    func connect() { connect(sources: selection) }

    func connectAdditional(_ source: GoogleSource) { connect(sources: authorized.union([source])) }

    func connectTillerWithDrive() { connect(sources: authorized.union([.tiller, .drive])) }

    func removeAdditional(_ source: GoogleSource) {
        guard authorized.contains(source) else { return }
        let remaining = authorized.subtracting([source])
        if remaining.isEmpty { disconnect(revoke: true) }
        else { connect(sources: remaining) }
    }

    private func connect(sources requested: Set<GoogleSource>) {
        guard let client, !requested.isEmpty else { return }
        run("Continue in your browser…") { [self] in
            let grant: GoogleGrant
            do {
                grant = try await GoogleLoopback().authorize(client: client, sources: requested, api: api) {
                    NSWorkspace.shared.open($0)
                }
            } catch GoogleError.denied {
                if requested.contains(.fitbit), !authorized.contains(.fitbit) { failures[.fitbit] = .denied }
                throw GoogleError.denied
            }
            try Task.checkCancellation()
            try store(Saved(client: client, grant: grant, requestedSources: requested, coachGrantID: UUID().uuidString))
            clearRows()
            accountRevision += 1
            selection = requested
            failures[.fitbit] = grant.fitbitSetupError
            busy = "Reading from Google…"
            try await fetch(retryFitbit: false)
        }
    }

    func refresh() { run("Refreshing Google items…") { [self] in try await fetch() } }

    func refreshFitbit() { run("Checking Fitbit activity…") { [self] in try await fetch(only: .fitbit) } }

    func refreshCalendarForToday(force: Bool = false) {
        guard connected.contains(.calendar) else { return }
        if !force, let lastCalendarAttempt, Calendar.current.isDateInToday(lastCalendarAttempt),
           Date.now.timeIntervalSince(lastCalendarAttempt) < 5 * 60 { return }
        run("Refreshing Google Calendar…") { [self] in try await fetch(retryFitbit: false, only: .calendar) }
    }

    func accessToken(for source: GoogleSource, forceRefresh: Bool = false) async throws -> String {
        guard let connection = saved, var grant = connection.grant, grant.sources.contains(source) else {
            throw GoogleError.denied
        }
        if forceRefresh || grant.expires <= Date().addingTimeInterval(60) {
            grant = try await renew(grant, client: connection.client)
        }
        guard grant.sources.contains(source) else { throw GoogleError.denied }
        return grant.access
    }

    private func fetch(retryFitbit: Bool = true, only: GoogleSource? = nil) async throws {
        guard let connection = saved, var grant = connection.grant else { return }
        if grant.sources.contains(.calendar), only == nil || only == .calendar { lastCalendarAttempt = .now }
        if grant.expires <= Date().addingTimeInterval(60) {
            do { grant = try await renew(grant, client: connection.client) }
            catch {
                try Task.checkCancellation()
                for source in grant.authorizedSources { failures[source] = .reading(error) }
                throw error
            }
        }
        if retryFitbit, grant.fitbitSetupError != nil {
            let verified = try await api.verifyFitbit(grant)
            try Task.checkCancellation()
            guard let current = saved?.grant, current.access == grant.access else { return }
            try store(Saved(client: connection.client, grant: verified, requestedSources: saved?.requestedSources,
                            coachGrantID: coachAccountIdentity))
            grant = verified
            failures[.fitbit] = verified.fitbitSetupError
        }
        for source in GoogleSource.allCases where source != .tiller && grant.sources.contains(source) && (only == nil || source == only) {
            do {
                let result: [GoogleRow]
                let requestedAt = Date()
                do { result = try await api.rows(for: source, grant: grant, now: requestedAt) }
                catch GoogleError.reconnect {
                    grant = try await renew(grant, client: connection.client)
                    result = try await api.rows(for: source, grant: grant, now: requestedAt)
                }
                try Task.checkCancellation()
                rows[source] = result
                fetched[source] = source == .fitbit ? requestedAt : .now
                failures.removeValue(forKey: source)
                if source == .calendar, let day = Calendar.current.dateInterval(of: .day, for: requestedAt) {
                    let events = try? await api.calendarDayEvents(grant: grant, day: day)
                    try Task.checkCancellation()
                    calendarDay = events.map { (day, $0) }
                }
            } catch {
                try Task.checkCancellation()
                if source == .fitbit {
                    rows.removeValue(forKey: source)
                }
                failures[source] = .reading(error)
            }
        }
    }

    private func renew(_ old: GoogleGrant, client: GoogleDesktopClient) async throws -> GoogleGrant {
        let revision = accountRevision
        let refreshed = try await api.refresh(old, client: client)
        try Task.checkCancellation()
        guard accountRevision == revision, let current = saved?.grant else { throw GoogleError.reconnect }
        if current.access != old.access { return current }
        try store(Saved(client: client, grant: refreshed, requestedSources: saved?.requestedSources,
                        coachGrantID: coachAccountIdentity))
        for source in old.authorizedSources.subtracting(refreshed.authorizedSources) {
            if source == .calendar { calendarDay = nil; lastCalendarAttempt = nil }
            rows.removeValue(forKey: source)
            fetched.removeValue(forKey: source)
            failures.removeValue(forKey: source)
        }
        return refreshed
    }

    func disconnect(revoke: Bool) {
        run(revoke ? "Revoking Google access…" : "Removing Google connection…") { [self] in
            calendarDay = nil
            if revoke, let grant = saved?.grant {
                do { try await api.revoke(grant) }
                catch {
                    try Task.checkCancellation()
                    message = "Couldn’t confirm revocation at Google. Retry or remove the connection from this Mac and review your Google Account permissions."
                    return
                }
            }
            try Task.checkCancellation()
            try LocalSecrets.remove(Self.account)
            saved = nil
            UserDefaults.standard.removeObject(forKey: Self.savedFlag)
            clearRows()
            accountRevision += 1
            selection = [.calendar]
            message = revoke ? "Disconnected from Google." : "Removed from this Mac. Review access in your Google Account."
        }
    }

    private func store(_ value: Saved) throws {
        try LocalSecrets.save(JSONEncoder().encode(value), account: Self.account)
        saved = value
        UserDefaults.standard.set(true, forKey: Self.savedFlag)
    }

    private func clearRows() {
        calendarDay = nil
        lastCalendarAttempt = nil
        rows.removeAll()
        fetched.removeAll()
        failures.removeAll()
    }

    private func run(_ status: String, _ action: @escaping () async throws -> Void) {
        guard work == nil else { return }
        operation += 1
        let id = operation
        busy = status
        message = nil
        work = Task {
            defer { if id == operation { busy = nil; work = nil } }
            do { try await action() }
            catch { if !Task.isCancelled { message = Self.describe(error) } }
        }
    }

    func cancel() {
        operation += 1
        work?.cancel()
        work = nil
        busy = nil
        message = "Canceled."
    }

    private static func describe(_ error: Error) -> String {
        if let google = error as? GoogleError { return google.localizedDescription }
        if error is URLError { return "Couldn’t reach Google. Check your internet connection and try again." }
        if error is DecodingError { return "Sakina could not read the saved connection or Google’s response. Reconnect to try again." }
        return "Sakina could not complete this step. Check the selected file or Keychain access and try again."
    }
}
