import Combine
import Darwin
import Foundation

public enum AIAccountContact: String, Codable {
    case signIn, refresh, models, signOut
}

public enum AILocalPurpose: String, Codable {
    case question, summary, welcome, shorterPassage, hermesSkill, coach, hermesMeeting, moduleHelp
}

/// Only these fixed operation names and data descriptions enter connection history.
public enum CloudContact: String, Codable, Sendable {
    case googleSignIn, googleExchange, googleRefresh, googleRevoke
    case calendar, gmailList, gmailHeaders, drive, fitbitIdentity, fitbitSteps, tillerList, tillerRead
    case trello, trelloPublicBoard, canvas, headlines, downloadQwen, downloadGemma

    public var provider: String {
        switch self {
        case .googleSignIn, .googleExchange, .googleRefresh, .googleRevoke: "Google Accounts"
        case .calendar: "Google Calendar"
        case .gmailList, .gmailHeaders: "Gmail"
        case .drive, .tillerList: "Google Drive"
        case .fitbitIdentity, .fitbitSteps: "Google Health · Fitbit"
        case .tillerRead: "Google Sheets · Tiller"
        case .canvas: "Canvas"
        case .trello, .trelloPublicBoard: "Trello"
        case .headlines: "News publisher"
        case .downloadQwen, .downloadGemma: "Hugging Face"
        }
    }

    public var purpose: String {
        switch self {
        case .googleSignIn: "Request permission to connect to Google"
        case .googleExchange: "Complete Google sign-in"
        case .googleRefresh: "Renew Google access"
        case .googleRevoke: "Revoke Google access"
        case .calendar: "Read upcoming events"
        case .gmailList: "Find recent inbox messages"
        case .gmailHeaders: "Read an inbox message’s headers"
        case .drive: "List recent files"
        case .fitbitIdentity: "Check Fitbit access"
        case .fitbitSteps: "Read daily steps"
        case .tillerList: "Find a Tiller workbook"
        case .tillerRead: "Read the selected Tiller workbook"
        case .canvas: "Read your school calendar feed"
        case .trello: "Refresh the board calendar"
        case .trelloPublicBoard: "Check board visibility and refresh public cards"
        case .headlines: "Fetch subscribed headlines"
        case .downloadQwen: "Download Qwen for offline use"
        case .downloadGemma: "Download Gemma for offline use"
        }
    }

    public var dataSent: String {
        switch self {
        case .googleSignIn: "App identity, requested permissions and browser sign-in parameters"
        case .googleExchange: "App identity, authorization code and sign-in verification"
        case .googleRefresh: "App identity and refresh credential"
        case .googleRevoke: "Credential to revoke"
        case .calendar: "Access credential, date range and requested event fields"
        case .gmailList: "Access credential, inbox filter and requested fields"
        case .gmailHeaders: "Access credential, message identifier and requested header names"
        case .drive, .tillerList: "Access credential, file-type filters and requested fields"
        case .fitbitIdentity: "Access credential and request for the current user’s Fitbit identity"
        case .fitbitSteps: "Access credential, date range and wearable data source"
        case .tillerRead: "Access credential, workbook identifier and requested fields or cell ranges"
        case .canvas: "Private calendar feed link sent to your Canvas school"
        case .trello: "Private board calendar link"
        case .trelloPublicBoard: "Board identifier and requested card fields"
        case .headlines: "Public feed address and reader identification"
        case .downloadQwen, .downloadGemma: "Public model file and version requested"
        }
    }
}

public enum AIQuestionConsent: String, Codable {
    case reviewed, chatGPTPreference
}

public struct AIActivityEntry: Codable, Identifiable, Equatable {
    public struct PhoneReview: Codable, Equatable, Sendable {
        public let deviceID: UUID
        public let deviceLabel: String
        public let recipient: String

        public init(deviceID: UUID, deviceLabel: String, recipient: String) {
            self.deviceID = deviceID
            self.deviceLabel = deviceLabel
            self.recipient = recipient
        }
    }

    public enum Kind: Codable, Equatable {
        case cloudQuestion, localGeneration, hermesBriefExport, hermesTool, account(AIAccountContact), connection(CloudContact), messenger(Messenger)
    }
    public enum Outcome: String, Codable { case unconfirmed, completed, failed }

    public let id: UUID
    public let time: Date
    public let kind: Kind
    public let localPurpose: AILocalPurpose?
    public fileprivate(set) var model: String?
    public fileprivate(set) var outcome: Outcome
    public let source: String?
    public let consent: AIQuestionConsent?
    public let phoneReview: PhoneReview?
    public let instructions: String?
    public let prompt: String?
    /// The body actually passed to URLSession. HTTP credentials are never included.
    public let request: String?
    public fileprivate(set) var response: String?
    public fileprivate(set) var duration: TimeInterval?
    public fileprivate(set) var detail: String?

    public var provider: String {
        switch kind {
        case .messenger(let channel): channel.rawValue
        case .cloudQuestion, .account: "OpenAI"
        case .hermesTool: "Hermes Agent · This Mac"
        case .hermesBriefExport: "Hermes profile · This Mac"
        case .connection(let contact): contact == .headlines ? source ?? contact.provider : contact.provider
        case .localGeneration:
            #if os(iOS)
            if model == MacEngine.apple.rawValue { "Apple · This iPhone" }
            else { "This iPhone" }
            #else
            if model == MacEngine.apple.rawValue { "Apple · This Mac" }
            else if model != nil { "llama.cpp · This Mac" }
            else { "This Mac" }
            #endif
        }
    }
}

@MainActor
public final class AIActivity: ObservableObject {
    public static let shared = AIActivity()
    @Published public private(set) var entries: [AIActivityEntry] = []
    @Published public private(set) var issue: String?
    private let file: URL

    public init() {
        file = URL.applicationSupportDirectory.appending(path: "Sakina/AI Activity/history.json")
        reload()
    }

    init(file: URL) {
        self.file = file
        reload()
    }

    private func read(_ file: URL) throws -> [AIActivityEntry] {
        do {
            return try JSONDecoder().decode([AIActivityEntry].self, from: Data(contentsOf: file))
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile {
            return []
        }
    }

    public func reload() {
        do { entries = try read(file); issue = nil }
        catch { issue = "Sakina couldn’t read the activity history on this device." }
    }

    private func save(clearing: Bool = false, _ change: (inout [AIActivityEntry]) -> Void) throws {
        do {
            var directory = file.deletingLastPathComponent()
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
                                                    attributes: [.posixPermissions: 0o700])
            try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: directory.path)
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            try directory.setResourceValues(values)
            var saved: Result<[AIActivityEntry], Error>?
            var coordinationError: NSError?
            NSFileCoordinator().coordinate(writingItemAt: file, options: .forReplacing, error: &coordinationError) { url in
                saved = Result {
                    var rows = clearing ? [] : try read(url)
                    change(&rows)
                    try JSONEncoder().encode(rows).write(to: url, options: .atomic)
                    // Finish persisting both the contents and atomic rename before a request can leave.
                    try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
                    let handle = try FileHandle(forWritingTo: url)
                    defer { try? handle.close() }
                    try handle.synchronize()
                    let directoryFD = open(directory.path, O_RDONLY | O_DIRECTORY | O_CLOEXEC)
                    guard directoryFD >= 0 else { throw CocoaError(.fileWriteUnknown) }
                    defer { close(directoryFD) }
                    guard fsync(directoryFD) == 0 else { throw CocoaError(.fileWriteUnknown) }
                    return rows
                }
            }
            if let coordinationError { throw coordinationError }
            guard let saved else { throw CocoaError(.fileWriteUnknown) }
            entries = try saved.get()
            issue = nil
        } catch {
            let message = "Sakina couldn’t save the activity history on this device."
            issue = message
            throw NSError(domain: "Sakina.AIActivity", code: 1, userInfo: [NSLocalizedDescriptionKey: message])
        }
    }

    private func add(_ kind: AIActivityEntry.Kind, model: String? = nil, localPurpose: AILocalPurpose? = nil,
                     source: String? = nil, consent: AIQuestionConsent? = nil, phoneReview: AIActivityEntry.PhoneReview? = nil,
                     instructions: String? = nil, prompt: String? = nil, request: String? = nil) throws -> UUID {
        let entry = AIActivityEntry(id: UUID(), time: Date(), kind: kind, localPurpose: localPurpose,
                                    model: model, outcome: .unconfirmed, source: source, consent: consent,
                                    phoneReview: phoneReview, instructions: instructions, prompt: prompt, request: request)
        try save { $0.insert(entry, at: 0) }
        return entry.id
    }

    // Remote model identifiers are untrusted.
    private func cloudModel(_ model: String?) -> String? {
        guard let model, (1...128).contains(model.utf8.count),
              model.wholeMatch(of: #/[A-Za-z0-9][A-Za-z0-9._:-]*/#) != nil,
              !model.hasPrefix("sk-"), !model.hasPrefix("eyJ") else { return nil }
        return model
    }

    public func beginCloud(model: String, prompt: String, request: String, consent: AIQuestionConsent,
                           purpose: CamelCloudPermit.Purpose = .passage, phoneReview: AIActivityEntry.PhoneReview? = nil) throws -> UUID {
        try add(.cloudQuestion, model: cloudModel(model), source: purpose == .moduleHelp ? "Module help" : nil,
                consent: consent, phoneReview: phoneReview, prompt: prompt, request: request)
    }

    public func shareWithHermes(_ snapshot: HermesBriefSnapshot, in profile: URL) throws {
        let payload = String(decoding: try snapshot.encoded(), as: UTF8.self)
        let id = try add(.hermesBriefExport, request: payload)
        do {
            try HermesExchange.share(snapshot, in: profile)
            finishContact(id, succeeded: true)
        } catch {
            finishContact(id, succeeded: false)
            throw error
        }
    }

    @discardableResult
    public func accountContact(_ kind: AIAccountContact) throws -> UUID {
        try add(.account(kind))
    }

    public func contact<T>(_ operation: CloudContact, newsSource: NewsSource? = nil,
                           _ work: () async throws -> T) async throws -> T {
        try Task.checkCancellation()
        let id = try add(.connection(operation), source: operation == .headlines ? newsSource?.name : nil)
        do {
            try Task.checkCancellation()
            let result = try await work()
            finishContact(id, succeeded: true)
            return result
        } catch {
            // Provider errors may contain the request URL, account identifiers or a private feed token.
            finishContact(id, succeeded: false)
            throw error
        }
    }

    private func finish(_ id: UUID, model: String? = nil, succeeded: Bool,
                        response: String? = nil, detail: String? = nil) {
        try? save { rows in
            guard let index = rows.firstIndex(where: { $0.id == id }), rows[index].outcome == .unconfirmed else { return }
            rows[index].outcome = succeeded ? .completed : .failed
            rows[index].duration = max(0, Date().timeIntervalSince(rows[index].time))
            rows[index].response = response
            rows[index].detail = detail
            if let model { rows[index].model = model }
        }
    }

    public func finishCloud(_ id: UUID, model: String?, response: String?, detail: String? = nil) {
        finish(id, model: cloudModel(model), succeeded: response != nil, response: response, detail: detail)
    }

    public func finishContact(_ id: UUID, succeeded: Bool) {
        finish(id, succeeded: succeeded)
    }

    public func beginMessenger(_ channel: Messenger, recipient: String, text: String) throws -> UUID {
        try add(.messenger(channel), source: recipient, consent: .reviewed, request: text)
    }

    public func beginHermesTool(source: String, request: String) throws -> UUID {
        try add(.hermesTool, source: source, request: request)
    }

    public func beginLocal(model: String, purpose: AILocalPurpose, source: String?, instructions: String?, prompt: String) throws -> UUID {
        try add(.localGeneration, model: model, localPurpose: purpose, source: source, instructions: instructions, prompt: prompt)
    }

    public func finishLocal(_ id: UUID, model: String?, response: String?, detail: String? = nil) {
        finish(id, model: model, succeeded: response != nil, response: response, detail: detail)
    }

    public func clear() { try? save(clearing: true) { _ in } }
}
