import XCTest

@MainActor
final class CoachRoomUITests: XCTestCase {
    private func open(_ app: XCUIApplication, examples: Bool) {
        continueAfterFailure = false
        app.launchArguments = ["-hasVisitedWelcome", "YES", "-samples", examples ? "YES" : "NO",
                               "-ai.answerRoute", "Paused", "-hermes.useLocalTools", "NO"]
        app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = "{}"
        app.launch()
    }

    private func room(_ id: String, in app: XCUIApplication) {
        let row = app.descendants(matching: .any)["nav-coach-" + id].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10))
        row.click()
        XCTAssertTrue(app.buttons["coach.memory"].waitForExistence(timeout: 5))
    }

    private func reply(in app: XCUIApplication, contains text: String) {
        let element = app.staticTexts.matching(identifier: "coach.reply").allElementsBoundByIndex.last
        XCTAssertNotNil(element)
        guard let element else { return }
        XCTAssertTrue((element.value as? String ?? element.label).localizedCaseInsensitiveContains(text))
    }

    func testExamplesHaveSeparateConversationsAndDrafts() {
        let app = XCUIApplication()
        open(app, examples: true)
        for id in ["day", "gmail", "news", "health", "finance"] {
            XCTAssertTrue(app.descendants(matching: .any)["nav-coach-" + id].firstMatch.exists, id)
        }
        for id in ["tasks", "canvas", "notes", "apple-calendar", "drive"] {
            XCTAssertFalse(app.descendants(matching: .any)["nav-coach-" + id].firstMatch.exists, id)
        }
        room("health", in: app)
        app.buttons["coach.starter"].click()
        XCTAssertTrue(app.staticTexts["coach.reply"].waitForExistence(timeout: 8))
        reply(in: app, contains: "4,320")
        recordWindow("Health conversation", of: app)
        let composer = app.descendants(matching: .any)["coach.composer"].firstMatch
        composer.click()
        composer.typeText("When did it sync?")
        room("gmail", in: app)
        XCTAssertFalse(app.staticTexts["coach.reply"].exists)
        XCTAssertFalse(app.buttons["coach.send"].isEnabled)
        app.buttons["coach.starter"].click()
        XCTAssertTrue(app.staticTexts["coach.reply"].waitForExistence(timeout: 8))
        reply(in: app, contains: "library")
        recordWindow("Inbox conversation", of: app)
        room("health", in: app)
        reply(in: app, contains: "4,320")
        XCTAssertTrue(app.buttons["coach.send"].isEnabled)
        app.buttons["coach.memory"].click()
        XCTAssertTrue(app.staticTexts["This fictional conversation keeps no vault memory."].exists)
    }

    func testSavedMemoryAndTaskAreReadableInTheSelectedVault() throws {
        let fixtures = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let selected = try String(contentsOf: fixtures.appendingPathComponent("Named.current"), encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let vault = fixtures.appendingPathComponent(selected)
        let app = XCUIApplication()
        continueAfterFailure = false
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-samples", "NO", "-ai.answerRoute", "Paused"]
        app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = "{}"
        app.launchEnvironment["SAKINA_PICKER_DIRECTORY"] = vault.path
        app.launch()
        if app.buttons["Disconnect vault"].exists { app.buttons["Disconnect vault"].click() }
        app.buttons["welcome.browse"].click()
        let picker = app.dialogs["open-panel"]
        XCTAssertTrue(picker.buttons["Use this folder"].waitForExistence(timeout: 8))
        XCTAssertEqual(picker.popUpButtons["where popup"].value as? String, selected)
        picker.buttons["Use this folder"].click()
        XCTAssertTrue(app.buttons["Disconnect vault"].waitForExistence(timeout: 8))
        app.buttons["welcome.today"].click()
        room("day", in: app)
        let composer = app.descendants(matching: .any)["coach.composer"].firstMatch
        let thought = "Bring the star chart to the workshop"
        composer.click()
        composer.typeText(thought)
        app.buttons["coach.send"].click()
        XCTAssertTrue(app.staticTexts["coach.reply"].waitForExistence(timeout: 8))
        app.buttons["Remember…"].firstMatch.click()
        app.buttons["coach.confirm"].click()
        XCTAssertTrue(app.staticTexts["coach.notice"].waitForExistence(timeout: 5))
        let note = vault.appendingPathComponent("Sakina Coach - day.md")
        XCTAssertTrue(try String(contentsOf: note, encoding: .utf8).contains(thought))
        app.buttons["Make a to-do…"].firstMatch.click()
        app.buttons["coach.confirm"].click()
        XCTAssertTrue(app.staticTexts["coach.notice"].waitForExistence(timeout: 5))
        XCTAssertTrue(try String(contentsOf: vault.appendingPathComponent("Sakina Tasks.md"), encoding: .utf8)
            .contains("- [ ] " + thought))
        app.terminate()
        open(app, examples: false)
        room("day", in: app)
        composer.click()
        composer.typeText("What do you remember?")
        app.buttons["coach.send"].click()
        XCTAssertTrue(app.staticTexts["coach.reply"].waitForExistence(timeout: 8))
        reply(in: app, contains: thought)
    }

    func testPlanMyMorningInPlainLanguage() {
        let app = XCUIApplication()
        open(app, examples: false)
        room("day", in: app)
        let composer = app.descendants(matching: .any)["coach.composer"].firstMatch
        composer.click()
        composer.typeText("Brief me at 7:30 every morning.")
        app.buttons["coach.send"].click()
        let confirmation = app.buttons["coach.schedule.confirm"]
        XCTAssertTrue(confirmation.waitForExistence(timeout: 5))
        XCTAssertTrue(confirmation.label.contains("7:30"))
        confirmation.click()
        XCTAssertTrue(app.staticTexts["coach.notice"].waitForExistence(timeout: 4))
    }
}
