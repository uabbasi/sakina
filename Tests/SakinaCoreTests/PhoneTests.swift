import XCTest
import Network
@testable import SakinaCore

final class PhoneTests: XCTestCase {
    private let origin = "https://example.tailnet.ts.net"
    private let owner = "owner@example.test"

    func testBoundedRequestParsing() throws {
        let header = "POST /api/v1/tasks HTTP/1.1\r\nHost: example\r\nContent-Length: 2\r\n\r\n"
        XCTAssertNil(try PhoneRequest.parse(Data((header + "{").utf8)))
        XCTAssertEqual(try PhoneRequest.parse(Data((header + "{}").utf8))?.body, Data("{}".utf8))
        XCTAssertThrowsError(try PhoneRequest.parse(Data(repeating: 65, count: PhoneRequest.headerLimit)))
        for fields in ["Content-Length: 8193", "Content-Length: -1", "Content-Length: 1\r\nContent-Length: 2", "Transfer-Encoding: chunked"] {
            XCTAssertThrowsError(try PhoneRequest.parse(Data("POST / HTTP/1.1\r\n\(fields)\r\n\r\n".utf8)))
        }
    }

    @MainActor func testInvalidServeOrigins() async {
        let server = PhoneServer(service: Workspace(root: nil, student: false, samples: false), port: 0)
        for address in ["http://example.tailnet.ts.net", "https://foreign.example", "https://example.ts.net/path",
                        "https://name@example.ts.net", "https://example.ts.net?x=1"] {
            do { _ = try await server.start(origin: address, owner: owner); server.stop(); XCTFail("Accepted \(address)") }
            catch { XCTAssertTrue(error.localizedDescription.contains("HTTPS")) }
        }
    }

    @MainActor func testStoppingClosesAnOpenConnection() async throws {
        let server = PhoneServer(service: Workspace(root: nil, student: false, samples: false), port: 0)
        server.onUnexpectedStop = { error in XCTFail("Explicit stop reported an unexpected failure: \(error)") }
        let sharing = try await server.start(origin: origin, owner: owner)
        defer { server.stop() }
        let peer = NWConnection(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: sharing.port)!, using: .tcp)
        defer { peer.cancel() }
        let sent = expectation(description: "sent a partial request")
        let closed = expectation(description: "sharing closed the connection")
        peer.start(queue: .global())
        peer.send(content: Data("GET / HTTP/1.1\r\n".utf8), completion: .contentProcessed { error in
            XCTAssertNil(error)
            sent.fulfill()
        })
        peer.receive(minimumIncompleteLength: 1, maximumLength: 256) { _, _, finished, error in
            XCTAssertTrue(finished || error != nil)
            closed.fulfill()
        }
        await fulfillment(of: [sent], timeout: 3)
        server.stop()
        await fulfillment(of: [closed], timeout: 3)
    }

    @MainActor func testPairReadWriteReplayAndRevoke() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let service = Workspace(root: root, student: true, samples: true)
        let server = PhoneServer(service: service, port: 0, readTimeout: 0.75)
        var sharing = try await server.start(origin: origin, owner: owner)
        defer { server.stop() }
        let client = URLSession(configuration: .ephemeral)
        defer { client.invalidateAndCancel() }
        var cookie: String?
        func call(_ path: String, _ body: [String: Any]? = nil, headers: [String: String] = [:]) async throws -> (Data, HTTPURLResponse) {
            let url = URL(string: "http://127.0.0.1:\(sharing.port)\(path)")!
            var request = URLRequest(url: url)
            request.timeoutInterval = 3
            request.httpShouldHandleCookies = false
            request.allHTTPHeaderFields = ["X-Forwarded-Proto": "https", "X-Forwarded-Host": "example.tailnet.ts.net", "Tailscale-User-Login": owner]
            if let cookie { request.setValue(cookie, forHTTPHeaderField: "Cookie") }
            if let body {
                request.httpMethod = "POST"
                request.setValue(origin, forHTTPHeaderField: "Origin")
                request.setValue("application/json", forHTTPHeaderField: "Content-Type")
                request.httpBody = try JSONSerialization.data(withJSONObject: body)
            }
            for (key, value) in headers { request.setValue(value, forHTTPHeaderField: key) }
            let (data, response) = try await client.data(for: request)
            return (data, try XCTUnwrap(response as? HTTPURLResponse))
        }
        var verifiedReads = 0
        server.onAuthenticatedRead = { verifiedReads += 1 }
        let page = try await call("/")
        XCTAssertEqual(page.1.statusCode, 200)
        XCTAssertEqual(page.1.value(forHTTPHeaderField: "Cache-Control"), "no-store")
        XCTAssertTrue(String(decoding: page.0, as: UTF8.self).contains("Pair this browser"))
        let guest = try await call("/api/v1/today")
        XCTAssertEqual(guest.1.statusCode, 401)
        let code = ["code": try XCTUnwrap(server.renewPairingCode())]
        let staleCode = try await call("/api/v1/pair", ["code": sharing.code])
        XCTAssertEqual(staleCode.1.statusCode, 401)
        let wrongOrigin = try await call("/api/v1/pair", code, headers: ["Origin":"https://other.tailnet.ts.net"])
        XCTAssertEqual(wrongOrigin.1.statusCode, 403)
        let wrongOwner = try await call("/api/v1/pair", code, headers: ["Tailscale-User-Login":"someone@example.test"])
        XCTAssertEqual(wrongOwner.1.statusCode, 403)
        let pair = try await call("/api/v1/pair", code)
        XCTAssertEqual(pair.1.statusCode, 204)
        let header = try XCTUnwrap(pair.1.value(forHTTPHeaderField: "Set-Cookie"))
        for flag in ["__Host-sakina=", "Secure", "HttpOnly", "SameSite=Strict", "Path=/"] { XCTAssertTrue(header.contains(flag)) }
        cookie = header.components(separatedBy: ";").first
        let reuse = try await call("/api/v1/pair", code)
        XCTAssertEqual(reuse.1.statusCode, 401)
        let wrongHost = try await call("/api/v1/today", headers: ["X-Forwarded-Host": "other.tailnet.ts.net"])
        XCTAssertEqual(wrongHost.1.statusCode, 403)
        let fromFunnel = try await call("/api/v1/today", headers: ["Tailscale-Funnel-Request": "?1"])
        XCTAssertEqual(fromFunnel.1.statusCode, 403)
        let snapshot = try await call("/api/v1/today")
        XCTAssertEqual(snapshot.1.statusCode, 200)
        XCTAssertEqual(verifiedReads, 1)
        XCTAssertEqual(try JSONDecoder().decode(TodaySnapshot.self, from: snapshot.0).sample?.evidence.count, 3)
        XCTAssertNil(try JSONDecoder().decode(TodaySnapshot.self, from: snapshot.0).sharedSections)
        let section = PhoneSection(title: "Inbox", source: "Example inbox", lines: ["Library workshop"], example: true)
        server.sharedSections = { [section] }
        let included = try await call("/api/v1/today")
        XCTAssertEqual(try JSONDecoder().decode(TodaySnapshot.self, from: included.0).sharedSections, [section])
        let query = ["conversationID": "optional-planner", "question": "What is next?"]
        let notEnabled = try await call("/api/v1/ask", query)
        XCTAssertEqual(notEnabled.1.statusCode, 403)
        server.answerQuestion = { _, scope, question in
            scope == "optional-planner" ? PhoneAnswer(text: "Workshop", credit: "On this Mac", sources: ["Example calendar"]) : nil
        }
        let localReply = try await call("/api/v1/ask", query)
        XCTAssertEqual(try JSONDecoder().decode(PhoneAnswer.self, from: localReply.0).sources, ["Example calendar"])
        let unknownScope = try await call("/api/v1/ask", ["conversationID": "other", "question": "What is next?"])
        XCTAssertEqual(unknownScope.1.statusCode, 403)
        server.sharedSections = { [] }
        let removed = try await call("/api/v1/today")
        XCTAssertEqual(try JSONDecoder().decode(TodaySnapshot.self, from: removed.0).sharedSections, [])
        let id = UUID(), task = "Synthetic seminar outline"
        let create = ["id":id.uuidString, "title":task]
        let denied = try await call("/api/v1/tasks", create, headers:["Origin":"null"])
        XCTAssertEqual(denied.1.statusCode, 403)
        let deniedData = try await service.today()
        XCTAssertTrue(deniedData.tasks.isEmpty)
        for _ in 0..<2 {
            let result = try await call("/api/v1/tasks", create)
            XCTAssertEqual(result.1.statusCode, 200)
            XCTAssertEqual(try JSONDecoder().decode(TodaySnapshot.self, from: result.0).tasks.count, 1)
        }
        for _ in 0..<2 {
            let result = try await call("/api/v1/tasks/complete", ["id":id.uuidString, "completed":true])
            XCTAssertEqual(result.1.statusCode, 200)
        }
        let local = try await service.today()
        XCTAssertEqual(local.tasks, [VaultTask(id:id, title:task, completed:true)])
        let cloudInput = ["conversationID": "notes", "question": "What did I agree to bring?"]
        let cloudOff = try await call("/api/v1/cloud/review", cloudInput)
        XCTAssertEqual(cloudOff.1.statusCode, 409)
        var draft: (device: UUID, id: UUID)?
        var sent = 0
        server.cloudReview = { device, scope, question, excerpt in
            guard scope == "notes" else { return nil }
            let review = PhoneCloudReview(recipient: "Fictional test account", question: question, excerpt: excerpt ?? "Bring the map.")
            draft = (device, review.id)
            return review
        }
        server.cloudSend = { device, id in
            guard draft?.device == device, draft?.id == id else { return nil }
            draft = nil; sent += 1
            // A fully received request can take longer to answer than an incomplete header can take to arrive.
            try await Task.sleep(for: .seconds(1))
            return PhoneAnswer(text: "The map.", credit: "Test transport", sources: ["Workshop"])
        }
        let beforeReview = try await call("/api/v1/cloud/send", ["reviewID": UUID().uuidString])
        XCTAssertEqual(beforeReview.1.statusCode, 409)
        let reviewResult = try await call("/api/v1/cloud/review", cloudInput)
        let review = try JSONDecoder().decode(PhoneCloudReview.self, from: reviewResult.0)
        XCTAssertEqual(review.message, ChatGPTPlanInference.reviewedInput(question: cloudInput["question"]!, excerpt: "Bring the map."))
        XCTAssertEqual(sent, 0)
        let confirmation = ["reviewID": review.id.uuidString]
        let sendResult = try await call("/api/v1/cloud/send", confirmation)
        XCTAssertEqual(sendResult.1.statusCode, 200)
        let replay = try await call("/api/v1/cloud/send", confirmation)
        XCTAssertEqual(replay.1.statusCode, 409)
        XCTAssertEqual(sent, 1)
        let firstCookie = cookie
        var devices: [PhoneServer.PairedPhone] = []
        server.onPairingsChanged = { devices = $0 }
        let second = try await call("/api/v1/pair", ["code": try XCTUnwrap(server.renewPairingCode())])
        XCTAssertEqual(second.1.statusCode, 204)
        let secondCookie = try XCTUnwrap(second.1.value(forHTTPHeaderField: "Set-Cookie")?.components(separatedBy: ";").first)
        XCTAssertEqual(devices.count, 2)
        cookie = firstCookie
        let stillPaired = try await call("/api/v1/today")
        XCTAssertEqual(stillPaired.1.statusCode, 200)
        server.revokePhone(devices[0].id)
        let removedPhone = try await call("/api/v1/today")
        XCTAssertEqual(removedPhone.1.statusCode, 401)
        cookie = secondCookie
        let keptPhone = try await call("/api/v1/today")
        XCTAssertEqual(keptPhone.1.statusCode, 200)
        server.stop()
        sharing = try await server.start(origin: origin, owner: owner)
        let revoked = try await call("/api/v1/today")
        XCTAssertEqual(revoked.1.statusCode, 401)
    }
}
