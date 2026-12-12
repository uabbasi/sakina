import XCTest

@MainActor
final class HermesSourceUITests: XCTestCase {
    func testMovingAMeetingNotePreventsUsingItsOldText() throws {
        continueAfterFailure = false
        let fixtures = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let directory = fixtures.appendingPathComponent(UUID().uuidString)
        let vault = directory.appendingPathComponent("Workshop")
        try FileManager.default.createDirectory(at: vault, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let title = "Signal garden workshop"
        let note = vault.appendingPathComponent(title + ".md")
        let marker = "Indigo ledger " + UUID().uuidString
        try ("# " + title + "\n\n" + marker).write(to: note, atomically: true, encoding: .utf8)

        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-samples", "NO", "-ai.answerRoute", "Only on this Mac",
                               "-ai.macEngine", "Qwen", "-ai.automaticSummaries", "NO", "-todayAssistantEnabled", "YES",
                               "-todayAssistantWatchTasks", "NO", "-todayAssistantWatchNotes", "YES",
                               "-todayAssistantWatchCalendar", "YES", "-rhythm.briefMinute", "0"]
        app.launchEnvironment["SAKINA_PICKER_DIRECTORY"] = vault.path
        app.launchEnvironment["SAKINA_RHYTHM_NOW"] = "2038-06-16T16:40:00Z"
        app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = """
            {"calendar":[{"id":"garden","title":"Signal garden workshop","start":"2038-06-16T17:00:00Z","end":"2038-06-16T18:00:00Z"}]}
            """
        app.launch()
        let disconnect = app.buttons["Disconnect vault"]
        if disconnect.exists { disconnect.click() }
        app.buttons["welcome.browse"].click()
        app.dialogs["open-panel"].buttons["Use this folder"].click()
        XCTAssertTrue(disconnect.waitForExistence(timeout: 8))
        app.buttons["welcome.today"].click()
        app.buttons["nav-settings"].click()
        app.buttons["Modules"].click()
        app.buttons["modules.hermes"].click()
        app.buttons["hermes.starter"].click()
        if app.buttons["hermes.use"].exists { app.buttons["hermes.use"].click() }
        else { app.buttons["Done"].click() }
        let facts = app.staticTexts["hermes.facts"]
        let includesNote = NSPredicate { _, _ in facts.exists && (facts.value as? String ?? facts.label).contains(marker) }
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: includesNote, object: nil)], timeout: 10), .completed)
        let run = app.buttons["hermes.run"]
        try XCTSkipUnless(run.isEnabled, "Requires Qwen installed in this UI-test app.")

        try FileManager.default.moveItem(at: note, to: directory.appendingPathComponent("Moved.md"))
        run.click()
        XCTAssertTrue(app.staticTexts["hermes.run.issue"].waitForExistence(timeout: 10))
        XCTAssertFalse(app.staticTexts["hermes.result"].exists)
        let removesNote = NSPredicate { _, _ in facts.exists && !(facts.value as? String ?? facts.label).contains(marker) }
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: removesNote, object: nil)], timeout: 10), .completed)
        app.buttons["nav-settings"].click()
        app.buttons["AI & cloud activity"].click()
        let latest = app.buttons["ai.activity.inspect"].firstMatch
        if latest.exists {
            latest.click()
            let prompt = app.staticTexts["ai.activity.prompt"]
            XCTAssertFalse(prompt.exists && (prompt.value as? String ?? prompt.label).contains(marker))
        }
        app.buttons["nav-settings"].click()
        app.buttons["Modules"].click()
        app.buttons["modules.hermes"].click()
        run.click()
        let shortDraft = app.staticTexts["hermes.result"]
        XCTAssertTrue(shortDraft.waitForExistence(timeout: 40))
        let answer = shortDraft.value as? String ?? shortDraft.label
        XCTAssertTrue(answer.localizedCaseInsensitiveContains("garden") || answer.localizedCaseInsensitiveContains("workshop"), answer)
        XCTAssertFalse(answer.contains(marker))
        if app.staticTexts["hermes.sourceDraft"].exists {
            XCTAssertFalse(app.staticTexts["hermes.modelCredit"].exists)
            XCTAssertTrue(app.staticTexts["hermes.attemptCredit"].exists)
            XCTAssertEqual(answer, facts.value as? String ?? facts.label)
        } else {
            XCTAssertTrue(app.staticTexts["hermes.modelCredit"].exists)
        }
        recordWindow("On-device draft after a source changes", of: app)
    }
}
