import XCTest
@testable import SakinaCore

@MainActor
final class AIActivityLogTests: XCTestCase {
    private func temporaryFile() -> URL {
        let directory = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        addTeardownBlock { try? FileManager.default.removeItem(at: directory) }
        return directory.appending(path: "history.json")
    }

    func testCloudAttemptsPersistTheirExactBodyAndReplyUnderOwnerOnlyPermissions() async throws {
        let file = temporaryFile()
        let log = AIActivity(file: file)
        let body = #"{"input":[{"role":"user","content":"Some exact lines\nA passage"}]}"#
        let prompt = "Some exact lines\nA passage"
        let pending = try log.beginCloud(model: "gpt-test", prompt: prompt, request: body, consent: .reviewed)
        let reopened = AIActivity(file: file)
        XCTAssertEqual(reopened.entries.first?.id, pending)
        XCTAssertEqual(reopened.entries.first?.outcome, .unconfirmed)
        let retry = try reopened.beginCloud(model: "gpt-test", prompt: prompt, request: body, consent: .chatGPTPreference)
        log.finishCloud(pending, model: nil, response: nil, detail: "Request interrupted.")
        reopened.finishCloud(retry, model: "gpt-test-actual", response: "Exact answer.\n")
        log.reload()
        let success = try XCTUnwrap(log.entries.first)
        XCTAssertEqual(log.entries.map(\.id), [retry, pending])
        XCTAssertEqual(log.entries.map(\.outcome), [.completed, .failed])
        XCTAssertEqual(success.consent, .chatGPTPreference)
        XCTAssertEqual(success.model, "gpt-test-actual")
        XCTAssertEqual(success.prompt, prompt)
        XCTAssertEqual(success.request, body)
        XCTAssertEqual(success.response, "Exact answer.\n")
        XCTAssertGreaterThanOrEqual(try XCTUnwrap(success.duration), 0)
        XCTAssertEqual(success.provider, "OpenAI")
        XCTAssertEqual(log.entries.last?.detail, "Request interrupted.")
        for (path, mode) in [(file, 0o600), (file.deletingLastPathComponent(), 0o700)] {
            let attributes = try FileManager.default.attributesOfItem(atPath: path.path)
            XCTAssertEqual((attributes[.posixPermissions] as? NSNumber)?.intValue, mode)
        }
        XCTAssertEqual(try file.deletingLastPathComponent().resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup, true)
    }

    func testPairedReviewKeepsItsDeviceAndRecipientAfterAnotherDeviceSends() throws {
        let file = temporaryFile(), log = AIActivity(file: file)
        let first = AIActivityEntry.PhoneReview(deviceID: UUID(), deviceLabel: "iPhone", recipient: "Personal · abc123 at OpenAI")
        let second = AIActivityEntry.PhoneReview(deviceID: UUID(), deviceLabel: "iPhone", recipient: "Work · def456 at OpenAI")
        let firstID = try log.beginCloud(model: "gpt-test", prompt: "A", request: "{}", consent: .reviewed, phoneReview: first)
        let secondID = try log.beginCloud(model: "gpt-test", prompt: "B", request: "{}", consent: .reviewed, phoneReview: second)
        log.finishCloud(secondID, model: nil, response: nil)
        log.finishCloud(firstID, model: nil, response: "A reply")
        let rows = AIActivity(file: file).entries
        XCTAssertEqual(rows.map(\.phoneReview), [second, first])
        XCTAssertEqual(rows.map(\.request), ["{}", "{}"])
        XCTAssertEqual(rows.map(\.outcome), [.failed, .completed])
    }

    func testAccountOperationsOnlyStoreMetadataAndClearingWinsOverALateResponse() async throws {
        let file = temporaryFile(), log = AIActivity(file: file)
        let account = try log.accountContact(.models)
        log.finishContact(account, succeeded: true)
        let rows = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [[String: Any]])
        XCTAssertEqual(Set(rows[0].keys), ["id", "kind", "outcome", "time", "duration"])
        let id = try log.beginLocal(model: "Gemma", purpose: .summary, source: "calendar",
                                    instructions: "Exact instructions", prompt: "private prompt")
        let before = AIActivity(file: file).entries.first
        XCTAssertEqual(before?.model, "Gemma")
        XCTAssertEqual(before?.localPurpose, .summary)
        XCTAssertEqual(before?.source, "calendar")
        XCTAssertEqual(before?.prompt, "private prompt")
        XCTAssertEqual(before?.instructions, "Exact instructions")
        log.finishLocal(id, model: "Gemma 3 1B", response: "private reply")
        XCTAssertEqual(AIActivity(file: file).entries.first?.response, "private reply")
        let late = try log.beginCloud(model: "gpt-test", prompt: "private", request: "{}", consent: .reviewed)
        log.clear()
        log.finishCloud(late, model: "gpt-test", response: "late private answer")
        XCTAssertTrue(AIActivity(file: file).entries.isEmpty)
        XCTAssertFalse(String(decoding: try Data(contentsOf: file), as: UTF8.self).contains("private"))
    }

    func testUnreadableHistoryStopsSendingAndCanBeExplicitlyCleared() async throws {
        let file = temporaryFile(), log = AIActivity(file: file)
        _ = try log.accountContact(.models)
        let corrupt = Data("unreadable".utf8)
        try corrupt.write(to: file)
        XCTAssertThrowsError(try log.beginCloud(model: "gpt-test", prompt: "q", request: "{}", consent: .reviewed))
        XCTAssertThrowsError(try log.accountContact(.refresh))
        XCTAssertThrowsError(try log.beginLocal(model: "Gemma", purpose: .question, source: nil, instructions: nil, prompt: "q"))
        XCTAssertNotNil(log.issue)
        XCTAssertEqual(try Data(contentsOf: file), corrupt)
        log.clear()
        XCTAssertNil(log.issue)
        XCTAssertTrue(AIActivity(file: file).entries.isEmpty)
    }

    func testConnectionFailuresRedactPrivateURLsAndCorruptHistoryBlocksContact() async throws {
        let file = temporaryFile(), activity = AIActivity(file: file)
        do {
            try await activity.contact(.trello) {
                throw NSError(domain: "fixture", code: 1, userInfo: [NSLocalizedDescriptionKey: "secret-board-feed"])
            }
            XCTFail("The connection should fail")
        } catch {}
        XCTAssertEqual(activity.entries.first?.kind, .connection(.trello))
        XCTAssertEqual(activity.entries.first?.outcome, .failed)
        XCTAssertNil(activity.entries.first?.detail)
        let publisher = try XCTUnwrap(NewsSource.catalog.first)
        let returned = try await activity.contact(.headlines, newsSource: publisher) { "private-headline" }
        XCTAssertEqual(returned, "private-headline")
        XCTAssertEqual(activity.entries.first?.provider, publisher.name)
        let data = try String(contentsOf: file, encoding: .utf8)
        XCTAssertFalse(data.contains("private-headline"))
        XCTAssertFalse(data.contains("secret-board-feed"))
        try Data("unreadable".utf8).write(to: file)
        do {
            try await activity.contact(.tillerRead) { XCTFail("No network operation should run when the receipt cannot be saved") }
            XCTFail("The receipt write should fail")
        } catch {}
    }

    func testEarlierMetadataOnlyRecordsStillOpen() async throws {
        let file = temporaryFile(), log = AIActivity(file: file)
        _ = try log.accountContact(.models)
        let id = UUID()
        let legacy = [["id": id.uuidString, "time": 1000, "kind": ["localGeneration": [:]], "outcome": "completed",
                       "model": "Apple Intelligence"]] as [[String: Any]]
        try JSONSerialization.data(withJSONObject: legacy).write(to: file)
        let reopened = AIActivity(file: file)
        XCTAssertNil(reopened.issue)
        XCTAssertEqual(reopened.entries.first?.id, id)
        XCTAssertNil(reopened.entries.first?.localPurpose)
        XCTAssertNil(reopened.entries.first?.phoneReview)
        XCTAssertNil(reopened.entries.first?.prompt)
        XCTAssertEqual(reopened.entries.first?.outcome, .completed)
    }
}
