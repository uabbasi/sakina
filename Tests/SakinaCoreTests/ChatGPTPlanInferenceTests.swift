import XCTest
@testable import SakinaCore

private final class PlanProtocol: AIStubProtocol {
    static let started = Notification.Name("PlanProtocolStartedCancelablePost")
    static let stopped = Notification.Name("PlanProtocolStoppedCancelablePost")

    override func stopLoading() {
        if request.url?.path == "/v1/responses", request.value(forHTTPHeaderField: "Authorization") == "Bearer cancel-in-flight" {
            NotificationCenter.default.post(name: Self.stopped, object: nil)
        }
    }

    override func startLoading() {
        do {
            let url = try XCTUnwrap(request.url)
            XCTAssertEqual(url.host, "api.openai.com")
            XCTAssertNil(url.query)
            let key = try XCTUnwrap(request.value(forHTTPHeaderField: "Authorization"))
            if url.path == "/v1/models" {
                XCTAssertEqual(request.httpMethod, "GET")
                switch key {
                case "Bearer no-model": respond(200, #"{"models":[{"slug":"hidden","visibility":"hide"},{"slug":"not a model ID","visibility":"list"}]}"#)
                case "Bearer unauthorized": respond(401, "")
                default: respond(200, #"{"models":[{"slug":"hidden","visibility":"hide"},{"slug":"available","visibility":"list"}]}"#)
                }
                return
            }
            XCTAssertEqual(url.path, "/v1/responses")
            XCTAssertEqual(request.httpMethod, "POST")
            let payload = try body()
            XCTAssertEqual(Set(payload.keys), ["model", "input", "store", "stream"])
            XCTAssertEqual(payload["store"] as? Bool, false)
            XCTAssertEqual(payload["stream"] as? Bool, true)
            XCTAssertEqual(payload["model"] as? String, "available")
            let input = try XCTUnwrap(payload["input"] as? [[String: String]])
            let expected = key == "Bearer module-help" ? ChatGPTPlanInference.reviewedInput(question: "Next check?", excerpt: "Synthetic guide", purpose: .moduleHelp) :
                ChatGPTPlanInference.reviewedInput(question: "When?", excerpt: "Noon")
            XCTAssertEqual(input, [["role": "user", "content": expected]])
            let delta = #"data: {"type":"response.output_text.delta","delta":"At noon."}"# + "\r\n\r\n"
            let terminal: String
            switch key {
            case "Bearer complete": terminal = #"{"type":"response.completed"}"#
            case "Bearer identified", "Bearer module-help": terminal = #"{"type":"response.completed","response":{"model":"gpt-6.2-2026-11-18"}}"#
            case "Bearer invalid-model": terminal = #"{"type":"response.completed","response":{"model":"unexpected\nmessage"}}"#
            case "Bearer early-model":
                return respond(200, #"data: {"type":"response.created","response":{"model":"gpt-6.2"}}"# + "\n\n" + delta + "data: {\"type\":\"response.completed\"}\n\n")
            case "Bearer incomplete": terminal = #"{"type":"response.incomplete"}"#
            case "Bearer exhausted": terminal = #"{"type":"response.failed","response":{"error":{"code":"subscription_sharing_usage_limit_exceeded"}}}"#
            case "Bearer disconnected": return respond(200, delta)
            case "Bearer forbidden": return respond(403, #"{"error":{"code":"subscription_sharing_user_not_eligible"}}"#)
            case "Bearer empty": return respond(200, "data: {\"type\":\"response.completed\"}\n\n")
            case "Bearer cancel-in-flight":
                NotificationCenter.default.post(name: Self.started, object: nil)
                return
            case "Bearer oversized-error": return respond(403, String(repeating: "x", count: 64 * 1024 + 1))
            case "Bearer oversized-answer": return respond(200, String(repeating: "x", count: 2 * 1024 * 1024 + 1))
            case "Bearer unfinished-connection":
                let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1",
                                               headerFields: ["Content-Type": "text/event-stream"])!
                client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
                let heartbeat = ":" + String(repeating: " ", count: 16 * 1024) + "\n\n"
                client?.urlProtocol(self, didLoad: Data((heartbeat + delta + "data: {\"type\":\"response.completed\"}\n\n").utf8))
                return
            default:
                XCTFail("A denied or unexpected POST reached the transport")
                return respond(500, "")
            }
            respond(200, ": heartbeat\r\n\r\n" + delta + "event: result\r\ndata: " + terminal + "\r\n\r\n")
        } catch { client?.urlProtocol(self, didFailWithError: error) }
    }
}

final class ChatGPTPlanInferenceTests: XCTestCase {
    private func simulatedAnswer(question: String, excerpt: String, accessToken: String, session: URLSession,
                                 cloudEnabled: Bool = true,
                                 record: @MainActor @Sendable (ChatGPTPlanInference.Outgoing) throws -> Void = { _ in }) async throws -> (text: String, model: String) {
        let permit = try CamelCloudPermit(question: question, excerpt: excerpt, accountID: "fixture", revision: 12)
        return try await ChatGPTPlanInference.answer(question: question, excerpt: excerpt, accessToken: accessToken, session: session,
                                                     permit: permit, accountID: "fixture", policy: { (12, cloudEnabled) }, record: record)
    }

    func testLocalOnlyBlocksPostEvenAfterDiscoveringCloudModel() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        do {
            _ = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: "never-post", session: session, cloudEnabled: false) { _ in
                XCTFail("A denied request cannot be recorded as transmitted")
            }
            XCTFail("Local-only must block sending")
        } catch { XCTAssertTrue(error.localizedDescription.contains("Review")) }
    }

    func testUsesFirstVisibleModelAndRequiresCompletedStream() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        let result = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: "complete", session: session)
        XCTAssertEqual(result.text, "At noon.")
        XCTAssertEqual(result.model, "available")
    }

    func testAccountChangeStopsTheRequestBeforeSendingAnExcerpt() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        do {
            _ = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: "cancel-before-post", session: session) { outgoing in
                XCTAssertEqual(outgoing.model, "available")
                XCTAssertEqual(outgoing.prompt, ChatGPTPlanInference.reviewedInput(question: "When?", excerpt: "Noon"))
                let body = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(outgoing.body.utf8)) as? [String: Any])
                XCTAssertEqual(body["input"] as? [[String: String]], [["role": "user", "content": outgoing.prompt]])
                XCTAssertNil(body["Authorization"])
                throw CancellationError()
            }
            XCTFail("The previous account must not receive the excerpt")
        } catch is CancellationError {}
    }

    func testAuditWriteFailurePreventsThePost() async throws {
        struct AuditFailure: Error {}
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        do {
            _ = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: "audit-failed", session: session) { _ in
                throw AuditFailure()
            }
            XCTFail("Sending requires a successful audit write")
        } catch is AuditFailure {}
    }

    func testCancelAfterDispatchStopsTheURLTask() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        let started = expectation(forNotification: PlanProtocol.started, object: nil)
        let stopped = expectation(forNotification: PlanProtocol.stopped, object: nil)
        let answer = Task {
            try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: "cancel-in-flight", session: session)
        }
        await fulfillment(of: [started], timeout: 3)
        answer.cancel()
        do { _ = try await answer.value; XCTFail("Cancellation should stop inference") }
        catch is CancellationError {}
        await fulfillment(of: [stopped], timeout: 3)
    }

    func testStreamsFinishOnTheCompletedEventAndEnforceBodyLimits() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        let answer = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: "unfinished-connection", session: session)
        XCTAssertEqual(answer.text, "At noon.")
        for token in ["oversized-answer", "oversized-error"] {
            do {
                _ = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: token, session: session)
                XCTFail("Oversize bodies should fail")
            } catch { XCTAssertEqual((error as? URLError)?.code, .dataLengthExceedsMaximum) }
        }
    }

    @MainActor
    func testModuleFollowUpTransmitsOnlyReviewedMessageAndRecordsActualModel() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        let question = "Next check?", excerpt = "Synthetic guide"
        let permit = try CamelCloudPermit(question: question, excerpt: excerpt, accountID: "reviewed", revision: 3, purpose: .moduleHelp)
        let directory = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let history = AIActivity(file: directory.appending(path: "history.json"))
        let reply = try await ChatGPTPlanInference.answer(question: question, excerpt: excerpt, accessToken: "module-help", session: session,
                                                          permit: permit, accountID: "reviewed", policy: { (3, true) }) { outgoing in
            _ = try history.beginCloud(model: outgoing.model, prompt: outgoing.prompt, request: outgoing.body, consent: .reviewed, purpose: permit.purpose)
        }
        let entry = try XCTUnwrap(history.entries.first)
        history.finishCloud(entry.id, model: reply.model, response: reply.text)
        XCTAssertEqual(entry.prompt, ChatGPTPlanInference.reviewedInput(question: question, excerpt: excerpt, purpose: .moduleHelp))
        XCTAssertEqual(entry.source, "Module help")
        XCTAssertEqual(entry.consent, .reviewed)
        XCTAssertEqual(history.entries.first?.model, "gpt-6.2-2026-11-18")
        XCTAssertEqual(history.entries.first?.response, "At noon.")
    }

    func testUsesReportedModelIDWhenAvailable() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        for (token, expected) in [("identified", "gpt-6.2-2026-11-18"), ("early-model", "gpt-6.2"), ("invalid-model", "available")] {
            let answer = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: token, session: session)
            XCTAssertEqual(answer.model, expected)
        }
    }

    func testRejectedAndPartialStreamsNeverReturnPartialText() async throws {
        let session = PlanProtocol.session()
        defer { session.invalidateAndCancel() }
        let cases: [(String, ChatGPTPlanInference.Problem)] = [
            ("unauthorized", .unauthorized), ("no-model", .noModels), ("incomplete", .interrupted),
            ("disconnected", .interrupted), ("empty", .noText),
            ("forbidden", .rejected(status: 403, code: "subscription_sharing_user_not_eligible")),
            ("exhausted", .rejected(status: nil, code: "subscription_sharing_usage_limit_exceeded"))
        ]
        for (token, expected) in cases {
            do {
                _ = try await simulatedAnswer(question: "When?", excerpt: "Noon", accessToken: token, session: session)
                XCTFail("Expected \(token) to fail")
            } catch { XCTAssertEqual(error as? ChatGPTPlanInference.Problem, expected) }
        }
    }
}
