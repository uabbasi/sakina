import CryptoKit
import XCTest
@testable import SakinaCore

final class GoogleTests: XCTestCase {
    private var client: GoogleDesktopClient {
        get throws {
            try GoogleDesktopClient.imported(Data(#"{"installed":{"client_id":"example.apps.googleusercontent.com","client_secret":"synthetic","token_uri":"https://example.invalid/ignore"}}"#.utf8))
        }
    }

    private var api: GoogleAPI {
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [GoogleStub.self]
        return GoogleAPI(transport: URLSession(configuration: config), activity: nil)
    }

    func testPersonalSetupRequestsOnlySelectedServices() throws {
        let url = GoogleSource.personalSetupURL(for: [.calendar, .tiller, .fitbit])
        let setup = try XCTUnwrap(URLComponents(url: url, resolvingAgainstBaseURL: false))
        XCTAssertEqual(setup.scheme, "https")
        XCTAssertEqual(setup.host, "console.cloud.google.com")
        XCTAssertEqual(setup.path, "/auth/overview/personal")
        XCTAssertEqual(setup.queryItems?.first { $0.name == "clientType" }?.value, "desktop")
        XCTAssertEqual(setup.queryItems?.first { $0.name == "apis" }?.value,
                       "calendar-json.googleapis.com,health.googleapis.com,sheets.googleapis.com")
        let empty = URLComponents(url: GoogleSource.personalSetupURL(for: []), resolvingAgainstBaseURL: false)
        XCTAssertNil(empty?.queryItems?.first { $0.name == "apis" })
    }

    func testAPILinksUseImportedProjectAndSupportExistingClients() throws {
        let data = Data(#"{"installed":{"client_id":"example.apps.googleusercontent.com","project_id":"sakina-personal"}}"#.utf8)
        let imported = try GoogleDesktopClient.imported(data)
        XCTAssertEqual(imported.projectID, "sakina-personal")
        let services: Set<GoogleSource> = [.drive, .gmail]
        let selected = try XCTUnwrap(GoogleSource.enableServicesURL(for: services, projectID: imported.projectID))
        XCTAssertEqual(selected.absoluteString,
                       "https://console.cloud.google.com/apis/enableflow?apiid=drive.googleapis.com,gmail.googleapis.com&project=sakina-personal")
        XCTAssertEqual(GoogleSource.enableServicesURL(for: services, projectID: "sakina&project=other"),
                       GoogleSource.enableServicesURL(for: services, projectID: nil))
        XCTAssertNil(GoogleSource.enableServicesURL(for: [], projectID: imported.projectID))
        let legacy = Data(#"{"clientID":"example.apps.googleusercontent.com","clientSecret":"synthetic"}"#.utf8)
        XCTAssertNil(try JSONDecoder().decode(GoogleDesktopClient.self, from: legacy).projectID)
        XCTAssertNil(try client.projectID)
    }

    func testDesktopConfigAndPKCE() throws {
        let auth = GoogleAuthorization()
        let url = auth.url(client: try client, sources: [.gmail], redirect: "http://127.0.0.1:1234/")
        let query = try XCTUnwrap(URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems)
        XCTAssertEqual(url.host, "accounts.google.com")
        XCTAssertEqual(query.first { $0.name == "scope" }?.value, GoogleSource.gmail.scope)
        XCTAssertEqual(query.first { $0.name == "code_challenge_method" }?.value, "S256")
        XCTAssertEqual(query.first { $0.name == "code_challenge" }?.value, GoogleAuthorization.base64URL(Data(SHA256.hash(data: Data(auth.verifier.utf8)))))
        XCTAssertGreaterThanOrEqual(auth.verifier.count, 43)
        XCTAssertNotEqual(auth.verifier, GoogleAuthorization().verifier)
        XCTAssertNil(auth.callback(path: "/?state=other&code=fictional"))
        XCTAssertNil(auth.callback(path: "/?state=\(auth.state)&state=\(auth.state)&code=abc"))
        XCTAssertEqual(try auth.callback(path: "/?state=\(auth.state)&code=valid")?.get(), "valid")
        XCTAssertThrowsError(try auth.callback(path: "/?state=\(auth.state)&error=access_denied")?.get())
        XCTAssertThrowsError(try auth.callback(path: "/?state=\(auth.state)&error=client_user_mismatch")?.get()) {
            XCTAssertEqual($0 as? GoogleError, .wrongPersonalAccount)
        }
        XCTAssertThrowsError(try GoogleDesktopClient.imported(Data(#"{"web":{"client_id":"example.apps.googleusercontent.com"}}"#.utf8)))
    }

    @MainActor func testGranularGrantMailMetadataAndRefresh() async throws {
        let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: folder) }
        let file = folder.appending(path: "history.json")
        let activity = AIActivity(file: file)
        let config = URLSessionConfiguration.ephemeral
        config.protocolClasses = [GoogleStub.self]
        let session = URLSession(configuration: config)
        defer { session.invalidateAndCancel() }
        let api = GoogleAPI(transport: session, activity: activity)
        let access = try await api.exchange(code: "allowed", verifier: "synthetic", redirect: "http://127.0.0.1:54321/",
                                            client: client, sources: [.gmail, .calendar, .drive])
        XCTAssertEqual(access.sources, [.gmail])
        let renewed = try await api.refresh(access, client: client)
        XCTAssertEqual(renewed.refresh, access.refresh)
        XCTAssertEqual(renewed.sources, [.gmail])
        do {
            _ = try await api.rows(for: .calendar, grant: renewed)
            XCTFail("Calendar should require its own grant")
        } catch GoogleError.denied {}
        do {
            _ = try await api.rows(for: .drive, grant: renewed)
            XCTFail("Drive should require its own grant")
        } catch GoogleError.denied {}
        let rows = try await api.rows(for: .gmail, grant: renewed)
        XCTAssertEqual(rows, [GoogleRow(id: "a1", title: "A synthetic message", detail: "Example Sender")])
        try await api.revoke(renewed)
        let contacts: [CloudContact] = [.googleExchange, .googleRefresh, .gmailList, .gmailHeaders, .googleRevoke]
        XCTAssertEqual(activity.entries.reversed().map(\.kind), contacts.map(AIActivityEntry.Kind.connection))
        XCTAssertTrue(activity.entries.allSatisfy { $0.outcome == .completed && $0.duration != nil })
        let history = try String(contentsOf: file, encoding: .utf8)
        for privateValue in ["synthetic", "example.apps.googleusercontent.com", "Example Sender", "fixture", "127.0.0.1"] {
            XCTAssertFalse(history.localizedCaseInsensitiveContains(privateValue))
        }
    }

    func testServiceErrorsOfferEnablementOnlyForADisabledAPI() async throws {
        let cases: [(String, GoogleError)] = [
            ("permission", .missingPermission), ("disabled", .enableAPI), ("policy", .restricted),
            ("unknown", .forbidden), ("quota", .busyService)
        ]
        for (token, expected) in cases {
            let grant = GoogleGrant(access: token, refresh: "fixture", expires: .now, sources: [.gmail])
            do {
                _ = try await api.rows(for: .gmail, grant: grant)
                XCTFail("Expected error for " + token)
            } catch { XCTAssertEqual(error as? GoogleError, expected) }
        }
    }

    func testCalendarOnlyAndRevokedToken() async throws {
        let api = api
        let grant = GoogleGrant(access: "fixture", refresh: "invalid", expires: .now, sources: [.calendar])
        let rows = try await api.rows(for: .calendar, grant: grant)
        XCTAssertEqual(rows.map(\.title), ["Exam", "Office hours"])
        XCTAssertEqual(rows.first?.detail, "2027-01-12 · All day")
        XCTAssertNil(rows.first?.eventStart)
        let officeHours = try Date("2027-01-12T12:34:56.789Z", strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true))
        XCTAssertEqual(rows.last?.eventStart, officeHours)
        XCTAssertFalse(rows.last?.detail.contains("T12:34") ?? true)
        do { _ = try await api.refresh(grant, client: client); XCTFail("Expected reconnect") }
        catch GoogleError.reconnect {}
    }

    func testCalendarDayReadsPastThePreviewLimitAndKeepsBusyIntervals() async throws {
        let grant = GoogleGrant(access: "calendar-day", refresh: "fixture", expires: .now, sources: [.calendar])
        let start = Date(timeIntervalSince1970: 1_799_712_000)
        let day = DateInterval(start: start, duration: 86_400)
        let events = try await api.calendarDayEvents(grant: grant, day: day)

        XCTAssertEqual(events.map(\.id), ["overnight", "carryover", "all-day", "one", "two", "three", "four", "free", "unknown"])
        XCTAssertEqual(events.first?.start, start.addingTimeInterval(-7200))
        XCTAssertNil(events.first?.end)
        XCTAssertEqual(events.first?.busy, true)
        let carryover = events.first { $0.id == "carryover" }
        XCTAssertEqual(carryover?.start, start.addingTimeInterval(-3600))
        XCTAssertEqual(carryover?.end, start.addingTimeInterval(3600))
        XCTAssertEqual(events.first(where: { $0.id == "all-day" })?.allDay, true)
        XCTAssertEqual(events.first(where: { $0.id == "free" })?.busy, false)
        XCTAssertNil(events.last?.end)
    }

    func testCalendarDayDoesNotReturnPartialCoverageAfterAnIncompletePage() async throws {
        let grant = GoogleGrant(access: "calendar-incomplete", refresh: "fixture", expires: .now, sources: [.calendar])
        let day = DateInterval(start: Date(timeIntervalSince1970: 1_799_712_000), duration: 86_400)
        do {
            _ = try await api.calendarDayEvents(grant: grant, day: day)
            XCTFail("An incomplete response cannot establish calendar coverage")
        } catch GoogleError.response {}
    }

    func testDriveCanBeAuthorizedAlone() async throws {
        let drive = try XCTUnwrap(GoogleSource(rawValue: "drive"))
        let url = GoogleAuthorization().url(client: try client, sources: [drive], redirect: "http://127.0.0.1:1234/")
        let query = try XCTUnwrap(URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems)
        XCTAssertEqual(query.first { $0.name == "scope" }?.value, "https://www.googleapis.com/auth/drive.metadata.readonly")

        let api = api
        let grant = try await api.exchange(code: "drive-only", verifier: "synthetic", redirect: "http://127.0.0.1:54321/",
                                           client: client, sources: [drive])
        XCTAssertEqual(grant.sources, [drive])
        let renewed = try await api.refresh(grant, client: client)
        XCTAssertEqual(renewed.sources, [drive])
    }

    func testExistingGrantRefreshKeepsCalendarAndGmailScopes() async throws {
        let old = try JSONDecoder().decode(GoogleGrant.self, from: Data(
            #"{"access":"fixture","refresh":"synthetic-refresh","expires":0,"sources":["calendar","gmail"]}"#.utf8
        ))
        let refreshed = try await api.refresh(old, client: client)
        XCTAssertEqual(refreshed.sources, [.calendar, .gmail])
    }

    func testDriveListsFiveRecentFilesWithSafeOpenLinks() async throws {
        let grant = GoogleGrant(access: "fixture", refresh: "synthetic-refresh", expires: .now, sources: [.drive])
        let rows = try await api.rows(for: .drive, grant: grant)
        XCTAssertEqual(rows.map(\.title), ["Project notes", "Spreadsheet", "Untrusted link", "Untrusted route", "Unknown file ID"])
        let modified = Date(timeIntervalSince1970: 1_799_757_296.789)
        XCTAssertEqual(rows.first?.detail, modified.formatted(date: .abbreviated, time: .shortened))
        XCTAssertEqual(rows.map { $0.openURL?.absoluteString }, [
            "https://docs.google.com/document/d/notes-1/edit?usp=drivesdk&resourcekey=0-abc",
            "https://drive.google.com/file/d/sheet_2/view",
            "https://drive.google.com/file/d/file-3/view",
            "https://drive.google.com/file/d/file-4/view",
            nil
        ])
    }

    func testDriveEmptyResponseReturnsNoRows() async throws {
        let grant = GoogleGrant(access: "drive-empty", refresh: "synthetic-refresh", expires: .now, sources: [.drive])
        let rows = try await api.rows(for: .drive, grant: grant)
        XCTAssertTrue(rows.isEmpty)
    }

    func testFitbitAuthorizesReadOnlyAndReadsOneCivilDayOfSteps() async throws {
        let fitbit = try XCTUnwrap(GoogleSource(rawValue: "fitbit"))
        let url = GoogleAuthorization().url(client: try client, sources: [fitbit], redirect: "http://127.0.0.1:1234/")
        let query = try XCTUnwrap(URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems)
        XCTAssertEqual(query.first { $0.name == "scope" }?.value, "https://www.googleapis.com/auth/googlehealth.activity_and_fitness.readonly")

        let api = api
        let grant = try await api.exchange(code: "fitbit-only", verifier: "synthetic", redirect: "http://127.0.0.1:54321/",
                                           client: client, sources: [fitbit])
        XCTAssertEqual(grant.sources, [fitbit])
        let day = try XCTUnwrap(Calendar(identifier: .gregorian).date(from: DateComponents(year: 2026, month: 2, day: 28, hour: 12)))
        let rows = try await api.rows(for: fitbit, grant: grant, now: day)
        XCTAssertEqual(rows, [GoogleRow(id: "today-steps", title: 3822.formatted(), detail: "Steps today")])
    }

    func testFitbitDistinguishesZeroStepsFromAnUnsyncedDay() async throws {
        let fitbit = try XCTUnwrap(GoogleSource(rawValue: "fitbit"))
        let day = try XCTUnwrap(Calendar(identifier: .gregorian).date(from: DateComponents(year: 2026, month: 2, day: 28, hour: 12)))
        let zero = GoogleGrant(access: "fitbit-zero", refresh: "fixture", expires: .now, sources: [fitbit])
        let empty = GoogleGrant(access: "fitbit-empty", refresh: "fixture", expires: .now, sources: [fitbit])
        let zeroRows = try await api.rows(for: fitbit, grant: zero, now: day)
        XCTAssertEqual(zeroRows.map(\.title), ["0"])
        let emptyRows = try await api.rows(for: fitbit, grant: empty, now: day)
        XCTAssertTrue(emptyRows.isEmpty)
    }

    func testFitbitReadStatusRequiresASuccessfulCheckForThisDay() throws {
        let day = Date(timeIntervalSince1970: 1_800_000_000)
        func status(authorized: Bool = true, requested: Bool = true, failure: GoogleError? = nil,
                    fetched: Date? = nil, hasSample: Bool = false) -> FitbitReadStatus {
            FitbitReadStatus(authorized: authorized, requested: requested, failure: failure,
                             fetched: fetched, hasSample: hasSample, now: day)
        }
        XCTAssertEqual(status(authorized: false, requested: false), .disconnected)
        XCTAssertEqual(status(authorized: false), .needsConsent)
        XCTAssertEqual(status(), .granted)
        XCTAssertEqual(status(fetched: day), .noSamples)
        XCTAssertEqual(status(fetched: day, hasSample: true), .verified)
        XCTAssertEqual(status(fetched: day.addingTimeInterval(-86400), hasSample: true), .stale)
        XCTAssertEqual(status(failure: .restricted, fetched: day, hasSample: true), .failed(.restricted))
        XCTAssertFalse(status(failure: .offline, fetched: day).readVerified)
    }

    func testFitbitRequiresALinkedGoogleHealthAccount() async throws {
        let fitbit = try XCTUnwrap(GoogleSource(rawValue: "fitbit"))
        let pending = try await api.exchange(code: "fitbit-unlinked", verifier: "synthetic", redirect: "http://127.0.0.1:54321/",
                                             client: client, sources: [fitbit])
        XCTAssertTrue(pending.sources.isEmpty)
        XCTAssertEqual(pending.authorizedSources, [fitbit])
        XCTAssertEqual(pending.fitbitSetupError, .fitbitUnlinked)
        let saved = try JSONDecoder().decode(GoogleGrant.self, from: JSONEncoder().encode(pending))
        let refreshed = try await api.refresh(saved, client: client)
        XCTAssertEqual(refreshed.fitbitSetupError, .fitbitUnlinked)
        XCTAssertTrue(refreshed.sources.isEmpty)
        let verified = try await api.verifyFitbit(refreshed)
        XCTAssertEqual(verified.sources, [fitbit])
        XCTAssertNil(verified.fitbitSetupError)
    }

    func testFitbitSetupFailureKeepsOtherGrantedSources() async throws {
        for (code, failure) in [("partial-unlinked", GoogleError.fitbitUnlinked), ("partial-disabled", .enableAPI),
                                ("partial-restricted", .fitbitPreviewRestricted)] {
            let api = api
            let grant = try await api.exchange(code: code, verifier: "synthetic", redirect: "http://127.0.0.1:54321/",
                                               client: client, sources: [.calendar, .fitbit, .drive])
            XCTAssertEqual(grant.sources, [.calendar])
            XCTAssertEqual(grant.fitbitSetupError, failure)
            let rows = try await api.rows(for: .calendar, grant: grant)
            XCTAssertEqual(rows.first?.title, "Exam")
            let refreshed = try await api.refresh(grant, client: client)
            XCTAssertEqual(refreshed.sources, [.calendar])
        }
    }

    func testTillerConsentDoesNotRequestDriveAccess() throws {
        let tiller = try XCTUnwrap(GoogleSource(rawValue: "tiller"))
        let url = GoogleAuthorization().url(client: try client, sources: [tiller], redirect: "http://127.0.0.1:1234/")
        let query = try XCTUnwrap(URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems)
        XCTAssertEqual(query.first { $0.name == "scope" }?.value, "https://www.googleapis.com/auth/spreadsheets.readonly")
    }

    @MainActor
    func testBrowserLoopbackReturnsToOriginalSignIn() async throws {
        let api = api
        let client = try client
        let attempt = Task {
            try await GoogleLoopback().authorize(client: client, sources: [.gmail], api: api) { url in
                guard let query = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems,
                      let redirect = query.first(where: { $0.name == "redirect_uri" })?.value,
                      let state = query.first(where: { $0.name == "state" })?.value,
                      let wrong = URL(string: redirect + "?state=wrong&code=bad"),
                      let right = URL(string: redirect + "?state=" + state + "&code=allowed") else { return false }
                Task {
                    do {
                        let (_, incorrect) = try await URLSession.shared.data(from: wrong)
                        XCTAssertEqual((incorrect as? HTTPURLResponse)?.statusCode, 400)
                        let (_, correct) = try await URLSession.shared.data(from: right)
                        XCTAssertEqual((correct as? HTTPURLResponse)?.statusCode, 200)
                    } catch { XCTFail("Local callback failed") }
                }
                return true
            }
        }
        let deadline = Task {
            try await Task.sleep(for: .seconds(8))
            attempt.cancel()
        }
        defer { deadline.cancel() }
        let grant = try await attempt.value
        XCTAssertEqual(grant.sources, [.gmail])
    }
}

private final class GoogleStub: URLProtocol {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}

    override func startLoading() {
        let url = request.url!
        let query = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []
        var status = 200
        let body: String
        switch (url.host, url.path) {
        case ("oauth2.googleapis.com", "/token"):
            XCTAssertEqual(request.httpMethod, "POST")
            let fields = Self.fields(request)
            XCTAssertEqual(fields["client_id"], "example.apps.googleusercontent.com")
            if fields["grant_type"] == "authorization_code" {
                XCTAssertNotNil(fields["code_verifier"])
                let access: String
                let scope: String
                switch fields["code"] {
                case "drive-only": (access, scope) = ("fixture", "drive.metadata.readonly")
                case "fitbit-only": (access, scope) = ("fitbit", "googlehealth.activity_and_fitness.readonly")
                case "fitbit-unlinked": (access, scope) = ("fitbit-unlinked", "googlehealth.activity_and_fitness.readonly")
                case "partial-unlinked", "partial-disabled":
                    access = fields["code"] == "partial-unlinked" ? "fitbit-unlinked" : "fitbit-disabled"
                    scope = "googlehealth.activity_and_fitness.readonly " + GoogleSource.calendar.scope
                case "partial-restricted":
                    (access, scope) = ("fitbit-restricted", "googlehealth.activity_and_fitness.readonly " + GoogleSource.calendar.scope)
                default:
                    XCTAssertEqual(fields["code"], "allowed")
                    (access, scope) = ("fixture", "gmail.metadata")
                }
                let refresh: String
                switch fields["code"] {
                case "partial-unlinked", "partial-disabled", "partial-restricted": refresh = "partial-refresh"
                case "fitbit-unlinked": refresh = "fitbit-linked-later"
                default: refresh = "synthetic-refresh"
                }
                body = #"{"token_type":"Bearer","access_token":"\#(access)","refresh_token":"\#(refresh)","expires_in":3600,"scope":"https://www.googleapis.com/auth/\#(scope)"}"#
            } else if fields["refresh_token"] == "fitbit-linked-later" {
                body = #"{"token_type":"Bearer","access_token":"fitbit","expires_in":3600}"#
            } else if fields["refresh_token"] == "invalid" {
                status = 400
                body = #"{"error":"invalid_grant"}"#
            } else if fields["refresh_token"] == "partial-refresh" {
                body = #"{"token_type":"Bearer","access_token":"fixture","expires_in":3600,"scope":"\#(GoogleSource.calendar.scope) \#(GoogleSource.fitbit.scope)"}"#
            } else {
                body = #"{"token_type":"Bearer","access_token":"fixture","expires_in":3600}"#
            }
        case ("oauth2.googleapis.com", "/revoke"):
            XCTAssertEqual(Self.fields(request)["token"], "synthetic-refresh")
            body = ""
        case ("gmail.googleapis.com", "/gmail/v1/users/me/messages"):
            let failureBodies = [
                "Bearer permission": #"{"error":{"details":[{"reason":"ACCESS_TOKEN_SCOPE_INSUFFICIENT"}]}}"#,
                "Bearer disabled": #"{"error":{"errors":[{"reason":"accessNotConfigured"}]}}"#,
                "Bearer policy": #"{"error":{"errors":[{"reason":"domainPolicy"}]}}"#,
                "Bearer quota": #"{"error":{"errors":[{"reason":"userRateLimitExceeded"}]}}"#,
                "Bearer unknown": "{}"
            ]
            let auth = request.value(forHTTPHeaderField: "Authorization")
            if let auth, let failure = failureBodies[auth] {
                status = 403
                body = failure
            } else {
                XCTAssertEqual(auth, "Bearer fixture")
                XCTAssertNil(query.first { $0.name == "q" })
                XCTAssertEqual(query.first { $0.name == "labelIds" }?.value, "INBOX")
                body = #"{"messages":[{"id":"a1"}]}"#
            }
        case ("gmail.googleapis.com", "/gmail/v1/users/me/messages/a1"):
            XCTAssertEqual(query.first { $0.name == "format" }?.value, "metadata")
            XCTAssertEqual(Set(query.filter { $0.name == "metadataHeaders" }.compactMap(\.value)), ["Subject", "From"])
            body = #"{"payload":{"headers":[{"name":"subject","value":"A synthetic message"},{"name":"FROM","value":"Example Sender"}]}}"#
        case ("www.googleapis.com", "/calendar/v3/calendars/primary/events"):
            XCTAssertEqual(query.first { $0.name == "singleEvents" }?.value, "true")
            XCTAssertEqual(query.first { $0.name == "orderBy" }?.value, "startTime")
            let authorization = request.value(forHTTPHeaderField: "Authorization")
            if authorization == "Bearer calendar-day" || authorization == "Bearer calendar-incomplete" {
                let fields = Dictionary(uniqueKeysWithValues: query.map { ($0.name, $0.value ?? "") })
                XCTAssertEqual(request.httpMethod, "GET")
                XCTAssertEqual(fields["timeMin"], "2027-01-12T00:00:00Z")
                XCTAssertEqual(fields["timeMax"], "2027-01-13T00:00:00Z")
                XCTAssertEqual(fields["maxAttendees"], "1")
                switch fields["pageToken"] {
                case nil:
                    body = #"""
                    {"nextPageToken":"tail","items":[
                        {"id":"overnight","start":{"dateTime":"2027-01-11T22:00:00Z"},"endTimeUnspecified":true},
                        {"id":"carryover","summary":"Overnight appointment","start":{"dateTime":"2027-01-11T23:00:00Z"},"end":{"dateTime":"2027-01-12T01:00:00Z"}},
                        {"id":"all-day","start":{"date":"2027-01-12"},"end":{"date":"2027-01-13"}},
                        {"id":"one","start":{"dateTime":"2027-01-12T07:00:00Z"},"end":{"dateTime":"2027-01-12T07:30:00Z"}},
                        {"id":"two","start":{"dateTime":"2027-01-12T07:30:00Z"},"end":{"dateTime":"2027-01-12T08:00:00Z"}},
                        {"id":"three","start":{"dateTime":"2027-01-12T08:00:00Z"},"end":{"dateTime":"2027-01-12T08:30:00Z"}},
                        {"id":"four","start":{"dateTime":"2027-01-12T08:30:00Z"},"end":{"dateTime":"2027-01-12T09:00:00Z"}},
                        {"id":"del","status":"cancelled"}
                    ]}
                    """#
                case "tail" where authorization == "Bearer calendar-incomplete":
                    body = #"{"nextPageToken":"tail","items":[]}"#
                case "tail":
                    body = #"""
                    {"items":[
                        {"id":"free","transparency":"transparent","start":{"dateTime":"2027-01-12T11:00:00Z"},"end":{"dateTime":"2027-01-12T12:00:00Z"}},
                        {"id":"declined","attendees":[{"self":true,"responseStatus":"declined"}],"start":{"dateTime":"2027-01-12T12:00:00Z"},"end":{"dateTime":"2027-01-12T13:00:00Z"}},
                        {"id":"unknown","start":{"dateTime":"2027-01-12T13:00:00Z"},"end":{"dateTime":"2027-01-12T14:00:00Z"},"endTimeUnspecified":true}
                    ]}
                    """#
                default:
                    XCTFail("Unexpected page token")
                    status = 400
                    body = "{}"
                }
            } else {
                body = #"{"items":[{"id":"1","summary":"Exam","start":{"date":"2027-01-12"}},{"id":"2","summary":"Office hours","start":{"dateTime":"2027-01-12T12:34:56.789Z"}}]}"#
            }
        case ("www.googleapis.com", "/drive/v3/files"):
            let fields = Dictionary(uniqueKeysWithValues: query.map { ($0.name, $0.value ?? "") })
            XCTAssertEqual(request.httpMethod, "GET")
            XCTAssertEqual(fields["orderBy"], "modifiedTime desc")
            XCTAssertEqual(fields["q"], "trashed = false and mimeType != 'application/vnd.google-apps.folder'")
            XCTAssertEqual(fields["fields"], "nextPageToken,files(id,name,modifiedTime,webViewLink)")
            XCTAssertEqual(fields["spaces"], "drive")
            XCTAssertEqual(fields["supportsAllDrives"], "true")
            XCTAssertEqual(fields["includeItemsFromAllDrives"], "true")
            XCTAssertNil(fields["alt"])
            switch (request.value(forHTTPHeaderField: "Authorization"), fields["pageToken"]) {
            case ("Bearer drive-empty", nil):
                body = #"{}"#
            case ("Bearer fixture", nil):
                XCTAssertEqual(fields["pageSize"], "5")
                body = #"""
                {"nextPageToken":"more","files":[
                    {"id":"notes-1","name":"Project\nnotes","modifiedTime":"2027-01-12T12:34:56.789Z","webViewLink":"https://docs.google.com/document/d/notes-1/edit?usp=drivesdk&resourcekey=0-abc"},
                    {"id":"sheet_2","name":"Spreadsheet","modifiedTime":"2027-01-11T12:34:56Z"},
                    {"id":"file-3","name":"Untrusted link","modifiedTime":"2027-01-10T12:34:56Z","webViewLink":"https://drive.google.com.example.invalid/file/d/file-3/view"},
                    {"id":"file-4","name":"Untrusted route","modifiedTime":"2027-01-09T12:34:56Z","webViewLink":"https://drive.google.com/url?q=https://example.invalid"}
                ]}
                """#
            case ("Bearer fixture", "more"):
                XCTAssertEqual(fields["pageSize"], "1")
                body = #"""
                {"files":[
                    {"id":"file/../five","name":"Unknown file ID","modifiedTime":"2027-01-08T12:34:56Z","webViewLink":"https://example.invalid/"},
                    {"id":"older","name":"Older file","modifiedTime":"2027-01-07T12:34:56Z"}
                ]}
                """#
            default:
                XCTFail("Unexpected Drive request")
                status = 400
                body = "{}"
            }
        case ("health.googleapis.com", "/v4/users/me/identity"):
            XCTAssertEqual(request.httpMethod, "GET")
            if request.value(forHTTPHeaderField: "Authorization") == "Bearer fitbit-unlinked" {
                status = 400
                body = #"{"error":{"status":"FAILED_PRECONDITION","details":[{"reason":"ACCOUNT_NOT_LINKED","domain":"health.googleapis.com"}]}}"#
            } else if request.value(forHTTPHeaderField: "Authorization") == "Bearer fitbit-disabled" {
                status = 403
                body = #"{"error":{"status":"PERMISSION_DENIED","details":[{"reason":"SERVICE_DISABLED"}]}}"#
            } else if request.value(forHTTPHeaderField: "Authorization") == "Bearer fitbit-restricted" {
                status = 403
                body = #"{"error":{"status":"PERMISSION_DENIED","details":[{"reason":"API_PRIVATE_PREVIEW_ACCESS_DENIED"}]}}"#
            } else {
                XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "Bearer fitbit")
                body = #"{"name":"users/me/identity","healthUserId":"example-id"}"#
            }
        case ("health.googleapis.com", "/v4/users/me/dataTypes/steps/dataPoints:dailyRollUp"):
            XCTAssertEqual(request.httpMethod, "POST")
            XCTAssertEqual(request.value(forHTTPHeaderField: "Content-Type"), "application/json")
            let parameters = try? JSONSerialization.jsonObject(with: Self.bodyData(request)) as? [String: Any]
            let range = parameters?["range"] as? [String: [String: [String: Int]]]
            XCTAssertEqual(parameters?["windowSizeDays"] as? Int, 1)
            XCTAssertEqual(parameters?["dataSourceFamily"] as? String, "users/me/dataSourceFamilies/google-wearables")
            XCTAssertEqual(range?["start"]?["date"], ["year": 2026, "month": 2, "day": 28])
            XCTAssertEqual(range?["end"]?["date"], ["year": 2026, "month": 3, "day": 1])
            switch request.value(forHTTPHeaderField: "Authorization") {
            case "Bearer fitbit": body = #"{"rollupDataPoints":[{"steps":{"countSum":"3822"}}]}"#
            case "Bearer fitbit-zero": body = #"{"rollupDataPoints":[{"steps":{"countSum":"0"}}]}"#
            case "Bearer fitbit-empty": body = #"{"rollupDataPoints":[{"civilStartTime":{"date":{"year":2026,"month":2,"day":28}}}]}"#
            default:
                XCTFail("Unexpected Google Health request")
                status = 400
                body = "{}"
            }
        default:
            XCTFail("Unexpected endpoint")
            status = 404
            body = "{}"
        }
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: url, statusCode: status, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(body.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }

    private static func bodyData(_ request: URLRequest) -> Data {
        var data = request.httpBody ?? Data()
        if data.isEmpty, let stream = request.httpBodyStream {
            stream.open()
            defer { stream.close() }
            var bytes = [UInt8](repeating: 0, count: 512)
            while true {
                let length = stream.read(&bytes, maxLength: bytes.count)
                guard length > 0 else { break }
                data.append(contentsOf: bytes.prefix(length))
            }
        }
        return data
    }

    private static func fields(_ request: URLRequest) -> [String: String] {
        var parts = URLComponents()
        parts.percentEncodedQuery = String(decoding: bodyData(request), as: UTF8.self)
        return Dictionary(uniqueKeysWithValues: (parts.queryItems ?? []).map { ($0.name, $0.value ?? "") })
    }
}
