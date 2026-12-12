import XCTest

final class WelcomeAssistantUITests: XCTestCase {
    @MainActor
    private func openAssistant(mode: String = "On this Mac") -> XCUIApplication {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-answerMode", mode, "-ai.answerRoute", "legacy", "-ai.macEngine", "Apple Intelligence"]
        app.launch()
        XCTAssertFalse(app.buttons["assistant.sample"].exists)
        app.buttons["welcome.assistant"].click()
        return app
    }

    @MainActor
    func testSampleAnswersFromFictionalNoteBeforeSetup() throws {
        let app = openAssistant()
        app.buttons["assistant.sample"].click()
        XCTAssertTrue(app.staticTexts["Fictional note · Neighborhood picnic"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "value CONTAINS %@", "Bring a blanket.")).firstMatch.exists)
        if let answer = try finishedReply(in: app) {
            XCTAssertTrue(answer.localizedCaseInsensitiveContains("Sunday"))
            XCTAssertTrue(answer.localizedCaseInsensitiveContains("Cedar"))
        }
        XCTAssertFalse(app.dialogs["open-panel"].exists)
        recordWindow("Welcome assistant fictional note", of: app)
    }

    @MainActor
    func testPassagesOnlyShowsTheSampleSourceWithoutGeneration() {
        let app = openAssistant(mode: "Passages only")
        app.buttons["assistant.sample"].click()
        XCTAssertTrue(app.staticTexts["assistant.unavailable"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Fictional note · Neighborhood picnic"].exists)
        XCTAssertFalse(app.staticTexts["assistant.receipt"].exists)
        XCTAssertFalse(app.staticTexts["assistant.generated"].exists)
    }

    @MainActor
    func testScheduleAdviceOpensCalendarSetup() throws {
        let app = openAssistant()
        app.buttons["assistant.setup"].click()
        app.buttons["assistant.priority.calendar"].click()
        let setup = app.buttons["assistant.open.calendar"]
        XCTAssertTrue(setup.waitForExistence(timeout: 3))
        XCTAssertTrue(setup.isEnabled)
        if let answer = try finishedReply(in: app) {
            XCTAssertFalse(answer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } else {
            XCTAssertTrue(app.staticTexts["Sakina setup guide"].exists)
        }
        setup.click()
        XCTAssertTrue(app.staticTexts["Calendar on this Mac"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["Open Calendar"].exists)
    }

    @MainActor
    private func finishedReply(in app: XCUIApplication) throws -> String? {
        let result = app.staticTexts.matching(NSPredicate(format: "identifier IN %@", [
            "assistant.generated", "assistant.unavailable", "assistant.failed"
        ])).firstMatch
        XCTAssertTrue(result.waitForExistence(timeout: 90))
        XCTAssertNotEqual(result.identifier, "assistant.failed", "Generation failed on a Mac reporting Apple Intelligence as available.")
        if result.identifier == "assistant.generated" {
            try checkAppleReceipt(app.staticTexts["assistant.receipt"])
            return try XCTUnwrap(result.value as? String)
        }
        checkAppleUnavailable(try XCTUnwrap(result.value as? String))
        return nil
    }
}
