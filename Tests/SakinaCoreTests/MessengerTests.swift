import XCTest
@testable import SakinaCore

final class MessengerTests: XCTestCase {
    func testInboxTicketRequiresItsOriginalVerifiedScopeAndSession() {
        let original = UUID()
        XCTAssertTrue(MessengerScope.matches(ticket: original, route: original, saved: "vault-a", active: "vault-a"))
        XCTAssertFalse(MessengerScope.matches(ticket: original, route: original, saved: "vault-a", active: "vault-b"))
        XCTAssertFalse(MessengerScope.matches(ticket: original, route: original, saved: "vault-a", active: nil))
        XCTAssertFalse(MessengerScope.matches(ticket: original, route: UUID(), saved: "vault-a", active: "vault-a"))
    }

    func testSignalOnlyAcceptsOwnPrefixedNote() throws {
        let owner = "+15550000000"
        let aci = "00000000-0000-4111-8111-000000000019"
        func event(source: String, destination: String, text: String, group: Bool = false) -> [String: Any] {
            var sent: [String: Any] = ["destinationUuid": destination, "timestamp": Int64(33), "message": text]
            if group { sent["groupInfo"] = ["groupId": "demo"] }
            return ["method": "receive", "params": ["result": ["account": owner, "envelope":
                ["sourceUuid": source, "syncMessage": ["sentMessage": sent]]]]]
        }
        let note = signalCoachMessage(event(source: aci, destination: aci, text: "/coach plan today"), account: owner, aci: aci)
        XCTAssertEqual(note?.text, "plan today")
        XCTAssertEqual(signalCoachMessage(event(source: aci, destination: aci, text: "/ask what is next?"), account: owner, aci: aci)?.text, "what is next?")
        for bad in [event(source: "stranger", destination: aci, text: "/coach a"),
                    event(source: aci, destination: "stranger", text: "/coach a"),
                    event(source: aci, destination: aci, text: "personal note"),
                    event(source: aci, destination: aci, text: "/coach a", group: true)] {
            XCTAssertNil(signalCoachMessage(bad, account: owner, aci: aci))
        }
    }

    @MainActor func testReviewedMessageReceiptSurvivesRelaunch() throws {
        let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: dir) }
        let file = dir.appending(path: "history.json")
        let log = AIActivity(file: file)
        let id = try log.beginMessenger(.telegram, recipient: "Private chat · @demo", text: "exact reviewed words")
        XCTAssertEqual(log.entries.first?.outcome, .unconfirmed)
        log.finishContact(id, succeeded: true)
        let entry = try XCTUnwrap(AIActivity(file: file).entries.first)
        XCTAssertEqual(entry.source, "Private chat · @demo")
        XCTAssertEqual(entry.request, "exact reviewed words")
        XCTAssertEqual(entry.provider, "Telegram")
        XCTAssertEqual(entry.outcome, .completed)
    }

    func testTelegramPrivatePollingAndReviewedSend() async throws {
        class Telegram: AIStubProtocol {
            override func startLoading() {
                XCTAssertEqual(request.url?.host, "api.telegram.org")
                switch request.url?.lastPathComponent {
                case "getUpdates":
                    let params = try? body()
                    XCTAssertEqual(params?["offset"] as? Int, 8)
                    respond(200, #"{"ok":true,"result":[{"update_id":8,"message":{"from":{"id":11,"is_bot":false,"username":"demo"},"chat":{"id":11,"type":"private"},"text":"my question"}},{"update_id":9,"message":{"from":{"id":11,"is_bot":false},"chat":{"id":-42,"type":"group"},"text":"ignore"}},{"update_id":10,"message":{"from":{"id":23,"is_bot":false},"chat":{"id":11,"type":"private"},"text":"ignore"}}]}"#)
                case "sendMessage":
                    let params = try? body()
                    XCTAssertEqual(params?["chat_id"] as? Int, 11)
                    XCTAssertEqual(params?["text"] as? String, "exact reply")
                    respond(200, #"{"ok":true,"result":{"message_id":44}}"#)
                default: XCTFail("unexpected operation"); respond(400, "{}")
                }
            }
        }
        let service = try MessengerAPI(.telegram, credential: "123:fake", session: Telegram.session())
        let batch = try await service.poll(offset: 8)
        XCTAssertEqual(batch.next, 11)
        XCTAssertEqual(batch.messages.map(\.sender), ["11"])
        XCTAssertEqual(batch.messages.first?.recipient, "Telegram private chat · @demo")
        try await service.send("exact reply", to: "11")
        XCTAssertThrowsError(try MessengerAPI(.telegram, credential: "../wrong"))
    }

    func testWhatsAppPersonalAgentPollAndReply() async throws {
        class WhatsApp: AIStubProtocol {
            override func startLoading() {
                XCTAssertEqual(request.url?.host, "api.whatsapp.com")
                XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "Bearer fake")
                switch request.url?.path {
                case "/agent/v1/updates":
                    if request.url?.query?.contains("offset=9") == true {
                        respond(204, "")
                    } else {
                        respond(200, #"{"object":"whatsapp_agent_platform","entry":[{"changes":[{"field":"messages","value":{"messaging_product":"whatsapp","messages":[{"from":"user:23","type":"text","id":"wamid.demo","text":{"body":"a question"}},{"from":"agent:9","type":"text","id":"other","text":{"body":"ignore"}}]}}]}],"next_offset":9}"#)
                    }
                case "/agent/v1/messages":
                    let params = try? body()
                    XCTAssertEqual(params?["to"] as? String, "user:23")
                    XCTAssertEqual((params?["text"] as? [String: String])?["body"], "exact reply")
                    respond(200, #"{"messages":[{"id":"wamid.reply"}]}"#)
                default: XCTFail("unexpected operation"); respond(400, "{}")
                }
            }
        }
        let service = try MessengerAPI(.whatsApp, credential: "fake", session: WhatsApp.session())
        let batch = try await service.poll(offset: nil)
        XCTAssertEqual(batch.next, 9)
        XCTAssertEqual(batch.messages.map(\.text), ["a question"])
        let idle = try await service.poll(offset: batch.next)
        XCTAssertEqual(idle.next, 9)
        XCTAssertTrue(idle.messages.isEmpty)
        try await service.send("exact reply", to: "user:23")
    }
}
