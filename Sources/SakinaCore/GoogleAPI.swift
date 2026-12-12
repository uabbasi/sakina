import CryptoKit
import Foundation

public enum GoogleSource: String, CaseIterable, Codable, Hashable, Sendable {
    case calendar, gmail, drive, fitbit, tiller

    public var name: String {
        switch self {
        case .calendar: return "Google Calendar"
        case .gmail: return "Gmail"
        case .drive: return "Google Drive"
        case .fitbit: return "Fitbit"
        case .tiller: return "Tiller"
        }
    }

    public var scope: String {
        let prefix = "https://www.googleapis.com/auth/"
        switch self {
        case .calendar: return prefix + "calendar.events.owned.readonly"
        case .gmail: return prefix + "gmail.metadata"
        case .drive: return prefix + "drive.metadata.readonly"
        case .fitbit: return prefix + "googlehealth.activity_and_fitness.readonly"
        case .tiller: return prefix + "spreadsheets.readonly"
        }
    }

    public var apiName: String {
        switch self {
        case .fitbit: return "Google Health API"
        case .tiller: return "Google Sheets API"
        default: return name + " API"
        }
    }

    private var serviceID: String {
        switch self {
        case .calendar: return "calendar-json.googleapis.com"
        case .gmail: return "gmail.googleapis.com"
        case .drive: return "drive.googleapis.com"
        case .fitbit: return "health.googleapis.com"
        case .tiller: return "sheets.googleapis.com"
        }
    }

    public static func personalSetupURL(for sources: Set<Self>) -> URL {
        var setup = URLComponents(string: "https://console.cloud.google.com/auth/overview/personal")!
        var items = [URLQueryItem(name: "clientType", value: "desktop")]
        if !sources.isEmpty {
            items.append(URLQueryItem(name: "apis", value: sources.map(\.serviceID).sorted().joined(separator: ",")))
        }
        setup.queryItems = items
        return setup.url!
    }

    public static func enableServicesURL(for sources: Set<Self>, projectID: String?) -> URL? {
        guard !sources.isEmpty else { return nil }
        var console = URLComponents(string: "https://console.cloud.google.com/apis/enableflow")!
        console.queryItems = [URLQueryItem(name: "apiid", value: sources.map(\.serviceID).sorted().joined(separator: ","))]
        if let projectID, projectID.range(of: #"\A(?:[a-z][a-z0-9-]{4,28}[a-z0-9]|[0-9]{1,20})\z"#, options: .regularExpression) != nil {
            console.queryItems?.append(URLQueryItem(name: "project", value: projectID))
        }
        return console.url
    }
}

public enum GoogleError: String, LocalizedError, Codable {
    case clientFile, signIn, denied, wrongPersonalAccount, timedOut, reconnect, enableAPI, busyService, response, fitbitUnlinked
    case missingPermission, restricted, fitbitPreviewRestricted, forbidden, offline

    public var errorDescription: String? {
        switch self {
        case .clientFile: return "Choose the JSON file downloaded for a Google Desktop app OAuth client."
        case .signIn: return "Google sign-in could not finish. Try connecting again."
        case .denied: return "Google didn’t grant the requested access. Sign in again to review the permissions."
        case .wrongPersonalAccount: return "Sign in with the Google account that created your setup file. Only that account can use this personal connection."
        case .timedOut: return "Google sign-in timed out. You can start it again."
        case .reconnect: return "Google access has expired or was revoked. Connect again to refresh these items."
        case .enableAPI: return "This service is turned off in the Google project."
        case .missingPermission: return "Sign in again and allow read access to this service."
        case .restricted: return "Google restricts this service for this account or project. Check with the account or project administrator."
        case .fitbitPreviewRestricted: return "Google says this account is ineligible for private preview access."
        case .forbidden: return "Google refused access to this item or service. Check that the account you chose can open it."
        case .offline: return "Couldn’t reach Google. Check your internet connection and try again."
        case .busyService: return "Google is temporarily unavailable. Try refreshing later."
        case .response: return "Sakina could not read the response from Google. Try again."
        case .fitbitUnlinked: return "Open the Google Health app and sign in with this Google account. You can move an existing Fitbit account there, then try connecting again."
        }
    }

    public static func reading(_ error: Error) -> Self {
        if error is GoogleDisabledService { return .enableAPI }
        if let google = error as? Self { return google }
        return error is URLError ? .offline : .response
    }
}

/// Only the validated consumer project number is needed to open the correct Cloud Console page.
public struct GoogleDisabledService: LocalizedError {
    public let projectNumber: String
    public var errorDescription: String? { GoogleError.enableAPI.errorDescription }
}

public enum FitbitReadStatus: Equatable {
    case disconnected, needsConsent, granted, verified, noSamples, stale, failed(GoogleError)

    public init(authorized: Bool, requested: Bool, failure: GoogleError?, fetched: Date?,
                hasSample: Bool, now: Date = .now, calendar: Calendar = .current) {
        guard authorized else {
            self = requested || failure == .denied ? .needsConsent : .disconnected
            return
        }
        if let failure { self = .failed(failure) }
        else if let fetched {
            self = calendar.isDate(fetched, inSameDayAs: now) ? (hasSample ? .verified : .noSamples) : .stale
        } else { self = .granted }
    }

    public var readVerified: Bool { self == .verified || self == .noSamples }

    public var title: String {
        switch self {
        case .disconnected: "Fitbit is not connected"
        case .needsConsent: "Fitbit activity permission needed"
        case .granted: "Permission granted · step read pending"
        case .verified: "Connected · today’s steps verified"
        case .noSamples: "Connected · no tracker reading today"
        case .stale: "Previous reading · refresh for today"
        case .failed(.fitbitUnlinked): "Permission granted · Google Health profile missing"
        case .failed(.enableAPI): "Permission granted · Google Health API disabled"
        case .failed(.restricted), .failed(.fitbitPreviewRestricted): "Permission granted · Google Health access restricted"
        case .failed(.missingPermission), .failed(.denied), .failed(.reconnect): "Fitbit permission needs attention"
        case .failed: "Couldn’t verify Fitbit activity"
        }
    }
}

public struct GoogleDesktopClient: Codable, Sendable {
    public let clientID: String
    public let clientSecret: String?
    public let projectID: String?

    public static func imported(_ data: Data) throws -> Self {
        struct Download: Decodable {
            struct Installed: Decodable { let client_id: String; let client_secret: String?; let project_id: String? }
            let installed: Installed
        }
        guard data.count <= 65_536, let config = try? JSONDecoder().decode(Download.self, from: data).installed,
              config.client_id.hasSuffix(".apps.googleusercontent.com"), config.client_id.utf8.count <= 512,
              config.client_id.utf8.allSatisfy({ $0 > 32 && $0 < 127 }),
              (config.client_secret?.utf8.count ?? 0) <= 512 else { throw GoogleError.clientFile }
        return Self(clientID: config.client_id, clientSecret: config.client_secret, projectID: config.project_id)
    }
}

public struct GoogleGrant: Codable, Sendable {
    public let access: String
    public let refresh: String
    public let expires: Date
    public fileprivate(set) var sources: Set<GoogleSource>
    public fileprivate(set) var fitbitSetupError: GoogleError?

    public var authorizedSources: Set<GoogleSource> {
        fitbitSetupError == nil ? sources : sources.union([.fitbit])
    }
}

public struct GoogleRow: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let detail: String
    public let openURL: URL?
    public let eventStart: Date?

    init(id: String, title: String, detail: String, openURL: URL? = nil, eventStart: Date? = nil) {
        self.id = id
        self.title = title
        self.detail = detail
        self.openURL = openURL
        self.eventStart = eventStart
    }
}

public struct GoogleAuthorization: Sendable {
    public let state = Self.randomValue()
    public let verifier = Self.randomValue()

    public init() {}

    static func randomValue() -> String {
        var random = SystemRandomNumberGenerator()
        return base64URL(Data((0..<32).map { _ in UInt8.random(in: .min ... .max, using: &random) }))
    }

    static func base64URL(_ data: Data) -> String {
        data.base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    public func url(client: GoogleDesktopClient, sources: Set<GoogleSource>, redirect: String) -> URL {
        var url = URLComponents(string: "https://accounts.google.com/o/oauth2/v2/auth")!
        url.queryItems = [
            .init(name: "client_id", value: client.clientID), .init(name: "redirect_uri", value: redirect),
            .init(name: "response_type", value: "code"), .init(name: "scope", value: sources.map(\.scope).sorted().joined(separator: " ")),
            .init(name: "state", value: state), .init(name: "code_challenge_method", value: "S256"),
            .init(name: "code_challenge", value: Self.base64URL(Data(SHA256.hash(data: Data(verifier.utf8))))),
            .init(name: "access_type", value: "offline"), .init(name: "prompt", value: "consent")
        ]
        return url.url!
    }

    // A stray browser request must leave the legitimate attempt waiting.
    func callback(path: String) -> Result<String, GoogleError>? {
        guard let parts = URLComponents(string: path), parts.path == "/", parts.host == nil,
              parts.scheme == nil, parts.fragment == nil, let values = parts.queryItems,
              values.filter({ $0.name == "state" }).map(\.value) == [state] else { return nil }
        if let error = values.first(where: { $0.name == "error" }) {
            switch error.value {
            case "client_user_mismatch": return .failure(.wrongPersonalAccount)
            case "admin_policy_enforced", "org_internal": return .failure(.restricted)
            case "access_denied": return .failure(.denied)
            default: return .failure(.signIn)
            }
        }
        let codes = values.filter { $0.name == "code" }
        guard codes.count == 1, let code = codes[0].value, !code.isEmpty else { return .failure(.signIn) }
        return .success(code)
    }
}

public struct GoogleAPI {
    private let session: URLSession

    private let activity: AIActivity?

    @MainActor public init(session: URLSession? = nil) { self.init(transport: session, activity: .shared) }

    init(transport session: URLSession?, activity: AIActivity?) {
        self.activity = activity
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 20
        config.timeoutIntervalForResource = 45
        config.httpCookieStorage = nil
        config.urlCache = nil
        self.session = session ?? URLSession(configuration: config, delegate: GoogleRedirectPolicy(), delegateQueue: nil)
    }

    public func exchange(code: String, verifier: String, redirect: String, client: GoogleDesktopClient,
                         sources: Set<GoogleSource>) async throws -> GoogleGrant {
        let grant = try await grant(client: client, fields: ["grant_type": "authorization_code", "code": code,
                            "code_verifier": verifier, "redirect_uri": redirect], sources: sources, previous: nil)
        guard grant.sources.contains(.fitbit) else { return grant }
        return try await verifyFitbit(grant)
    }

    public func verifyFitbit(_ original: GoogleGrant) async throws -> GoogleGrant {
        guard original.authorizedSources.contains(.fitbit) else { return original }
        var grant = original
        do {
            struct Identity: Decodable { let healthUserId: String }
            let identity: Identity = try await get(.fitbitIdentity, "https://health.googleapis.com/v4/users/me/identity", query: [], token: grant.access)
            guard !identity.healthUserId.isEmpty else { throw GoogleError.fitbitUnlinked }
            grant.sources.insert(.fitbit)
            grant.fitbitSetupError = nil
        } catch {
            try Task.checkCancellation()
            grant.sources.remove(.fitbit)
            grant.fitbitSetupError = .reading(error)
        }
        return grant
    }

    public func refresh(_ old: GoogleGrant, client: GoogleDesktopClient) async throws -> GoogleGrant {
        var renewed = try await grant(client: client, fields: ["grant_type": "refresh_token", "refresh_token": old.refresh],
                                      sources: old.authorizedSources, previous: old)
        if let error = old.fitbitSetupError, renewed.sources.remove(.fitbit) != nil {
            renewed.fitbitSetupError = error
        }
        return renewed
    }

    private func grant(client: GoogleDesktopClient, fields: [String: String], sources: Set<GoogleSource>,
                       previous: GoogleGrant?) async throws -> GoogleGrant {
        struct Response: Decodable {
            let access_token: String
            let refresh_token: String?
            let token_type: String
            let expires_in: Double
            let scope: String?
        }
        var fields = fields
        fields["client_id"] = client.clientID
        fields["client_secret"] = client.clientSecret
        let data = try await post(previous == nil ? .googleExchange : .googleRefresh, "https://oauth2.googleapis.com/token", fields: fields)
        let value = try JSONDecoder().decode(Response.self, from: data)
        guard let refresh = value.refresh_token ?? previous?.refresh, !refresh.isEmpty, !value.access_token.isEmpty,
              value.token_type.lowercased() == "bearer", value.expires_in > 0 else { throw GoogleError.signIn }
        let scopes = value.scope.map { Set($0.split(separator: " ").map(String.init)) }
        let granted = scopes.map { actual in sources.filter { actual.contains($0.scope) } } ?? previous?.authorizedSources ?? []
        guard !granted.isEmpty else { throw GoogleError.denied }
        return GoogleGrant(access: value.access_token, refresh: refresh,
                           expires: Date().addingTimeInterval(value.expires_in), sources: granted)
    }

    public func revoke(_ grant: GoogleGrant) async throws {
        _ = try await post(.googleRevoke, "https://oauth2.googleapis.com/revoke", fields: ["token": grant.refresh])
    }

    private func post(_ contact: CloudContact, _ endpoint: String, fields: [String: String]) async throws -> Data {
        func escape(_ value: String) -> String { value.addingPercentEncoding(withAllowedCharacters: .alphanumerics)! }
        var request = URLRequest(url: URL(string: endpoint)!)
        request.httpMethod = "POST"
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.httpBody = Data(fields.map { escape($0.key) + "=" + escape($0.value) }.joined(separator: "&").utf8)
        return try await perform(request, contact: contact)
    }

    func perform(_ request: URLRequest, contact: CloudContact) async throws -> Data {
        try await record(contact) { try await send(request) }
    }

    func record<T>(_ contact: CloudContact, _ work: () async throws -> T) async throws -> T {
        if let activity { return try await activity.contact(contact, work) }
        return try await work()
    }

    private func send(_ request: URLRequest) async throws -> Data {
        let (data, response) = try await session.data(for: request)
        try Task.checkCancellation()
        guard let http = response as? HTTPURLResponse else { throw GoogleError.response }
        switch http.statusCode {
        case 200..<300: return data
        case 400:
            if request.url?.host == "health.googleapis.com" {
                if serviceErrors(data).contains(where: { $0.reason == "ACCOUNT_NOT_LINKED" }) {
                    throw GoogleError.fitbitUnlinked
                }
                throw GoogleError.response
            }
            struct Failure: Decodable { let error: String }
            let code = try? JSONDecoder().decode(Failure.self, from: data).error
            if code == "invalid_grant" || code == "invalid_token" { throw GoogleError.reconnect }
            throw GoogleError.signIn
        case 401: throw GoogleError.reconnect
        case 403:
            let details = serviceErrors(data)
            let reasons = Set(details.compactMap(\.reason))
            if let consumer = details.first(where: { $0.reason == "SERVICE_DISABLED" })?.metadata?.consumer,
               consumer.range(of: #"\Aprojects/[0-9]{1,20}\z"#, options: .regularExpression) != nil {
                throw GoogleDisabledService(projectNumber: String(consumer.dropFirst("projects/".count)))
            }
            if !reasons.isDisjoint(with: ["SERVICE_DISABLED", "accessNotConfigured"]) { throw GoogleError.enableAPI }
            if !reasons.isDisjoint(with: ["ACCESS_TOKEN_SCOPE_INSUFFICIENT", "MISSING_OAUTH_SCOPE", "insufficientPermissions"]) {
                throw GoogleError.missingPermission
            }
            if reasons.contains("API_PRIVATE_PREVIEW_ACCESS_DENIED") { throw GoogleError.fitbitPreviewRestricted }
            if !reasons.isDisjoint(with: ["DISALLOWED_OAUTH_SCOPES", "domainPolicy", "ORG_RESTRICTION_VIOLATION"]) {
                throw GoogleError.restricted
            }
            if !reasons.isDisjoint(with: ["rateLimitExceeded", "userRateLimitExceeded", "quotaExceeded"]) { throw GoogleError.busyService }
            throw GoogleError.forbidden
        case 429, 500...599: throw GoogleError.busyService
        default: throw GoogleError.response
        }
    }

    private struct ErrorDetail: Decodable {
        let reason: String?
        struct Metadata: Decodable { let consumer: String? }
        let metadata: Metadata?
    }

    private func serviceErrors(_ data: Data) -> [ErrorDetail] {
        struct Failure: Decodable {
            struct Status: Decodable {
                let details: [ErrorDetail]?
                let errors: [ErrorDetail]?
            }
            let error: Status
        }
        guard let status = try? JSONDecoder().decode(Failure.self, from: data).error else { return [] }
        return (status.details ?? []) + (status.errors ?? [])
    }

    private func get<T: Decodable>(_ contact: CloudContact, _ endpoint: String, query: [URLQueryItem], token: String) async throws -> T {
        var components = URLComponents(string: endpoint)!
        if !query.isEmpty { components.queryItems = query }
        var request = URLRequest(url: components.url!)
        request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        return try await JSONDecoder().decode(T.self, from: perform(request, contact: contact))
    }

    public func rows(for source: GoogleSource, grant: GoogleGrant, now: Date = .now) async throws -> [GoogleRow] {
        guard grant.sources.contains(source) else { throw GoogleError.denied }
        switch source {
        case .calendar: return try await calendarRows(token: grant.access, now: now)
        case .gmail: return try await mailRows(token: grant.access)
        case .drive: return try await driveRows(token: grant.access)
        case .fitbit: return try await fitbitRows(token: grant.access, now: now)
        case .tiller: return []
        }
    }

    private func fitbitRows(token: String, now: Date) async throws -> [GoogleRow] {
        struct Rollup: Decodable {
            struct Point: Decodable {
                struct Steps: Decodable { let countSum: String }
                let steps: Steps?
            }
            let rollupDataPoints: [Point]?
        }
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .current
        let start = calendar.startOfDay(for: now)
        guard let end = calendar.date(byAdding: .day, value: 1, to: start) else { throw GoogleError.response }
        func midnight(_ instant: Date) -> [String: [String: Int]] {
            let day = calendar.dateComponents([.year, .month, .day], from: instant)
            return ["date": ["year": day.year!, "month": day.month!, "day": day.day!], "time": [:]]
        }
        let endpoint = URL(string: "https://health.googleapis.com/v4/users/me/dataTypes/steps/dataPoints:dailyRollUp")!
        var request = URLRequest(url: endpoint)
        request.httpMethod = "POST"
        request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.httpBody = try JSONSerialization.data(withJSONObject: [
            "range": ["start": midnight(start), "end": midnight(end)], "windowSizeDays": 1,
            "dataSourceFamily": "users/me/dataSourceFamilies/google-wearables"
        ])
        let rollup = try await JSONDecoder().decode(Rollup.self, from: perform(request, contact: .fitbitSteps))
        guard let count = rollup.rollupDataPoints?.first?.steps?.countSum else { return [] }
        guard let steps = Int64(count), steps >= 0 else { throw GoogleError.response }
        return [GoogleRow(id: "today-steps", title: steps.formatted(), detail: "Steps today")]
    }

    private func calendarRows(token: String, now: Date) async throws -> [GoogleRow] {
        struct Events: Decodable {
            struct Event: Decodable {
                struct Start: Decodable { let date: String?; let dateTime: String? }
                let id: String; let summary: String?; let start: Start
            }
            let items: [Event]?
        }
        let iso = ISO8601DateFormatter()
        let until = Calendar.current.date(byAdding: .day, value: 7, to: now)!
        let events: Events = try await get(.calendar, "https://www.googleapis.com/calendar/v3/calendars/primary/events", query: [
            .init(name: "timeMin", value: iso.string(from: now)), .init(name: "timeMax", value: iso.string(from: until)),
            .init(name: "singleEvents", value: "true"), .init(name: "orderBy", value: "startTime"),
            .init(name: "maxResults", value: "5"), .init(name: "fields", value: "items(id,summary,start)")
        ], token: token)
        let items: [Events.Event] = events.items ?? []
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return items.prefix(5).map { event in
            var detail = event.start.date.map { $0 + " · All day" } ?? ""
            var start: Date?
            if let raw = event.start.dateTime {
                start = iso.date(from: raw) ?? fractional.date(from: raw)
                detail = start?.formatted(date: .abbreviated, time: .shortened) ?? raw
            }
            return GoogleRow(id: event.id, title: Self.clean(event.summary, fallback: "Calendar event"), detail: detail, eventStart: start)
        }
    }

    public func calendarDayEvents(grant: GoogleGrant, day: DateInterval) async throws -> [RhythmEvent] {
        guard grant.sources.contains(.calendar) else { throw GoogleError.denied }
        struct Page: Decodable {
            struct Event: Decodable {
                struct Time: Decodable { let date: String?; let dateTime: String? }
                struct Attendee: Decodable {
                    let isSelf: Bool?
                    let responseStatus: String?
                    enum CodingKeys: String, CodingKey { case isSelf = "self", responseStatus }
                }
                let id: String
                let summary: String?
                let start: Time?
                let end: Time?
                let endTimeUnspecified: Bool?
                let status: String?
                let transparency: String?
                let attendees: [Attendee]?
            }
            let items: [Event]?
            let nextPageToken: String?
        }

        let iso = ISO8601DateFormatter()
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let civil = ISO8601DateFormatter()
        civil.formatOptions = [.withFullDate]
        civil.timeZone = .current
        func date(from time: Page.Event.Time?) -> Date? {
            if let timed = time?.dateTime { return iso.date(from: timed) ?? fractional.date(from: timed) }
            return time?.date.flatMap(civil.date(from:))
        }

        let range: [URLQueryItem] = [
            .init(name: "timeMin", value: iso.string(from: day.start)), .init(name: "timeMax", value: iso.string(from: day.end)),
            .init(name: "singleEvents", value: "true"), .init(name: "orderBy", value: "startTime"),
            .init(name: "maxAttendees", value: "1"),
            .init(name: "fields", value: "nextPageToken,items(id,summary,start,end,endTimeUnspecified,status,transparency,attendees(self,responseStatus))")
        ]
        var events: [RhythmEvent] = []
        var pageToken: String?
        var seenTokens = Set<String>()
        repeat {
            var query = range
            if let pageToken { query.append(.init(name: "pageToken", value: pageToken)) }
            let page: Page = try await get(.calendar, "https://www.googleapis.com/calendar/v3/calendars/primary/events", query: query, token: grant.access)
            try Task.checkCancellation()
            for event in page.items ?? [] {
                let declined = event.attendees?.contains { $0.isSelf == true && $0.responseStatus == "declined" } == true
                guard event.status != "cancelled", !declined else { continue }
                guard let start = date(from: event.start) else { throw GoogleError.response }
                let end = date(from: event.end).flatMap { $0 > start ? $0 : nil }
                // Google scoped the query to overlapping events. A missing end may still carry into this day.
                guard start < day.end, end.map({ $0 > day.start }) ?? true else { continue }
                events.append(RhythmEvent(id: event.id, title: Self.clean(event.summary, fallback: "Calendar event"),
                    start: start, end: event.endTimeUnspecified == true ? nil : end, source: "Google Calendar",
                    allDay: event.start?.date != nil, busy: event.transparency != "transparent"))
            }
            pageToken = page.nextPageToken
            if let pageToken, pageToken.isEmpty || !seenTokens.insert(pageToken).inserted { throw GoogleError.response }
        } while pageToken != nil
        return events
    }

    private func mailRows(token: String) async throws -> [GoogleRow] {
        struct Listing: Decodable {
            struct MessageID: Decodable { let id: String }
            let messages: [MessageID]?
        }
        struct Message: Decodable {
            struct Payload: Decodable {
                struct Header: Decodable { let name: String; let value: String }
                let headers: [Header]?
            }
            let payload: Payload?
        }
        let endpoint = "https://gmail.googleapis.com/gmail/v1/users/me/messages"
        let listing: Listing = try await get(.gmailList, endpoint, query: [.init(name: "labelIds", value: "INBOX"),
            .init(name: "maxResults", value: "3"), .init(name: "fields", value: "messages(id)")], token: token)
        var rows = [GoogleRow]()
        for item in (listing.messages ?? []).prefix(3) {
            guard Self.isIdentifier(item.id) else { continue }
            let message: Message = try await get(.gmailHeaders, endpoint + "/" + item.id, query: [
                .init(name: "format", value: "metadata"), .init(name: "metadataHeaders", value: "Subject"),
                .init(name: "metadataHeaders", value: "From"), .init(name: "fields", value: "payload(headers)")
            ], token: token)
            let headers = message.payload?.headers ?? []
            rows.append(GoogleRow(id: item.id,
                title: Self.clean(headers.first { $0.name.lowercased() == "subject" }?.value, fallback: "(No subject)"),
                detail: Self.clean(headers.first { $0.name.lowercased() == "from" }?.value, fallback: "Gmail inbox")))
        }
        return rows
    }

    private func driveRows(token: String) async throws -> [GoogleRow] {
        struct Listing: Decodable {
            struct File: Decodable {
                let id: String
                let name: String?
                let modifiedTime: String?
                let webViewLink: String?
            }
            let files: [File]?
            let nextPageToken: String?
        }

        let iso = ISO8601DateFormatter()
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let limit = 5
        var rows = [GoogleRow]()
        var pageToken: String?
        var seenTokens = Set<String>()
        while true {
            let remaining = limit - rows.count
            var query: [URLQueryItem] = [
                .init(name: "q", value: "trashed = false and mimeType != 'application/vnd.google-apps.folder'"),
                .init(name: "orderBy", value: "modifiedTime desc"), .init(name: "pageSize", value: String(remaining)),
                .init(name: "spaces", value: "drive"), .init(name: "supportsAllDrives", value: "true"),
                .init(name: "includeItemsFromAllDrives", value: "true"),
                .init(name: "fields", value: "nextPageToken,files(id,name,modifiedTime,webViewLink)")
            ]
            if let pageToken { query.append(.init(name: "pageToken", value: pageToken)) }
            let listing: Listing = try await get(.drive, "https://www.googleapis.com/drive/v3/files", query: query, token: token)
            for file in (listing.files ?? []).prefix(remaining) {
                let modified = file.modifiedTime.flatMap { fractional.date(from: $0) ?? iso.date(from: $0) }
                rows.append(GoogleRow(id: file.id, title: Self.clean(file.name, fallback: "Drive file"),
                    detail: modified?.formatted(date: .abbreviated, time: .shortened) ?? "",
                    openURL: Self.driveURL(id: file.id, webViewLink: file.webViewLink)))
            }
            guard rows.count < limit, let next = listing.nextPageToken, !next.isEmpty,
                  seenTokens.insert(next).inserted else { return rows }
            pageToken = next
        }
    }

    private static func driveURL(id: String, webViewLink: String?) -> URL? {
        guard isIdentifier(id) else { return nil }
        let viewerPath = "/file/d/\(id)/view"
        // Match a file route as well as the host so a Google redirect URL cannot be opened.
        if let webViewLink, let link = URLComponents(string: webViewLink), link.scheme == "https",
           link.user == nil, link.password == nil, link.port == nil, link.fragment == nil,
           (link.queryItems ?? []).allSatisfy({ item in
               ["usp", "resourcekey"].contains(item.name) && item.value.map(Self.isIdentifier) == true
           }) {
            let path = link.percentEncodedPath
            if link.host == "drive.google.com", path == viewerPath { return link.url }
            if link.host == "docs.google.com",
               ["document", "spreadsheets", "presentation", "drawings", "forms"].contains(where: {
                   path == "/\($0)/d/\(id)/edit"
               }) { return link.url }
        }
        return URL(string: "https://drive.google.com" + viewerPath)
    }

    private static func isIdentifier(_ value: String) -> Bool {
        !value.isEmpty && value.utf8.allSatisfy {
            (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) || $0 == 45 || $0 == 95
        }
    }

    private static func clean(_ value: String?, fallback: String) -> String {
        let text = value?.components(separatedBy: .controlCharacters).joined(separator: " ").trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return text.isEmpty ? fallback : String(text.prefix(300))
    }
}

private final class GoogleRedirectPolicy: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }
}
