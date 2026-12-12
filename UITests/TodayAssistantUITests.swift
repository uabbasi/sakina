import XCTest

@MainActor
final class TodayAssistantUITests: XCTestCase {
    private func configure(_ app: XCUIApplication) {
        continueAfterFailure = false
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-light", "NO", "-samples", "NO",
                               "-ai.answerRoute", "Only on this Mac", "-ai.macEngine", "Gemma",
                               "-ai.automaticSummaries", "YES", "-showAppleCalendar", "NO",
                               "-todayAssistantEnabled", "YES", "-todayAssistantWatchTasks", "YES",
                               "-todayAssistantWatchNotes", "YES", "-todayAssistantWatchCalendar", "YES",
                               "-rhythm.briefMinute", "480", "-rhythm.showPlan", "YES", "-rhythm.showPrep", "YES"]
    }

    private func read(_ element: XCUIElement, contains text: String, file: StaticString = #filePath, line: UInt = #line) {
        let predicate = NSPredicate { _, _ in
            element.exists && (element.value as? String ?? element.label).localizedCaseInsensitiveContains(text)
        }
        let done = XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: predicate, object: element)], timeout: 8)
        XCTAssertEqual(done, .completed, "Expected \(text) in \(element)", file: file, line: line)
    }

    private func showExample(_ app: XCUIApplication, date: String) {
        configure(app)
        app.launchArguments += ["-rhythm.exampleDay", "fresh-test-day"]
        app.launchEnvironment["SAKINA_RHYTHM_NOW"] = date
        app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = "{}"
        app.launch()
        if app.buttons["Disconnect vault"].exists { app.buttons["Disconnect vault"].click() }
        let tryDay = app.buttons["welcome.today"]
        XCTAssertTrue(tryDay.waitForExistence(timeout: 8))
        XCTAssertEqual(tryDay.label, "Try a fictional example day")
        tryDay.click()
        read(app.staticTexts["rhythm.brief.text"], contains: "Harbor workshop")
    }

    private func reveal(_ element: XCUIElement, in app: XCUIApplication) {
        let window = app.windows.firstMatch
        for _ in 0..<8 {
            let bounds = window.frame
            if element.exists && element.isHittable && element.frame.midY < bounds.maxY - 60 { break }
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.69, dy: 0.60))
                .scroll(byDeltaX: 0, deltaY: -230)
        }
    }

    func testExampleMorningPlanAndPrep() {
        let app = XCUIApplication()
        showExample(app, date: "2034-04-05T16:35:00Z")
        read(app.staticTexts["rhythm.brief.text"], contains: "twelve handouts")
        read(app.staticTexts["rhythm.brief.time"], contains: "Prepared at")
        read(app.staticTexts["rhythm.brief.mode"], contains: "unavailable")
        recordWindow("01 Morning brief", of: app)
        let add = app.buttons["rhythm.plan.accept"]
        reveal(add, in: app)
        add.click()
        XCTAssertTrue(app.staticTexts["Saved in Sakina on this Mac."].waitForExistence(timeout: 5))
        recordWindow("02 Day plan", of: app)
        let source = app.buttons["rhythm.prep.source"]
        reveal(source, in: app)
        source.click()
        let passage = app.staticTexts["rhythm.prep.reader"]
        read(passage, contains: "Who will lead the first exercise?")
        reveal(passage, in: app)
        recordWindow("03 Meeting prep", of: app)
    }

    func testDismissSuggestionAndOpenPrepOnDemand() {
        let app = XCUIApplication()
        showExample(app, date: "2034-04-06T16:35:00Z")
        let dismiss = app.buttons["rhythm.plan.dismiss"]
        reveal(dismiss, in: app)
        dismiss.click()
        XCTAssertTrue(dismiss.waitForNonExistence(timeout: 4))
        let prepDismiss = app.buttons["rhythm.prep.dismiss"]
        reveal(prepDismiss, in: app)
        prepDismiss.click()
        XCTAssertFalse(app.buttons["rhythm.prep.source"].exists)
        app.buttons["rhythm.prep.open"].click()
        XCTAssertTrue(app.buttons["rhythm.prep.source"].waitForExistence(timeout: 5))
        app.buttons["nav-settings"].click()
        app.descendants(matching: .any)["nav-today"].firstMatch.click()
        XCTAssertFalse(app.buttons["rhythm.plan.accept"].exists)
    }

    func testSelectedLocalVaultAndRemindersOffline() throws {
        let fixtures = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let folder = try String(contentsOf: fixtures.appendingPathComponent("Rhythm.current"), encoding: .utf8)
            .trimmingCharacters(in: .newlines)
        let calendar = Calendar.current
        let iso = ISO8601DateFormatter()
        func at(_ hour: Int, _ minute: Int = 0) -> String {
            iso.string(from: calendar.date(bySettingHour: hour, minute: minute, second: 0, of: .now)!)
        }
        let fixture: [String: Any] = [
            "calendar": [["id": "garden", "title": "Signal garden workshop", "start": at(10), "end": at(11)]],
            "reminderLists": [
                ["id": "green", "name": "Garden errands", "tasks": [["id": "seed", "title": "Collect the seed envelopes", "due": at(11)]]],
                ["id": "blue", "name": "Other errands", "tasks": [["id": "other", "title": "Return the lamps", "due": at(11)]]]
            ]
        ]
        let app = XCUIApplication()
        configure(app)
        app.launchArguments += ["-rhythm.personalDay", "fresh-test-day"]
        app.launchEnvironment["SAKINA_RHYTHM_NOW"] = at(9, 35)
        app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = String(decoding: try JSONSerialization.data(withJSONObject: fixture), as: UTF8.self)
        app.launchEnvironment["SAKINA_PICKER_DIRECTORY"] = fixtures.appendingPathComponent(folder).path
        app.launch()
        let disconnect = app.buttons["Disconnect vault"]
        if disconnect.exists { disconnect.click() }
        app.buttons["welcome.browse"].click()
        let panel = app.dialogs["open-panel"]
        let use = panel.buttons["Use this folder"]
        XCTAssertTrue(use.waitForExistence(timeout: 8))
        XCTAssertEqual(panel.popUpButtons["where popup"].value as? String, folder)
        use.click()
        XCTAssertTrue(disconnect.waitForExistence(timeout: 8))
        app.buttons["welcome.today"].click()

        let home = app.descendants(matching: .any)["nav-today"].firstMatch
        let brief = app.staticTexts["rhythm.brief.text"]
        read(brief, contains: "folded tide chart")
        read(brief, contains: "Print the plant labels")
        func openReminders() {
            app.buttons["nav-settings"].click()
            app.buttons["Apple Reminders"].click()
        }
        openReminders()
        if app.buttons["Disconnect Reminders"].exists { app.buttons["Disconnect Reminders"].click() }
        app.buttons["Allow Reminders Access"].click()
        app.popUpButtons["reminders.list"].click()
        app.menuItems["Garden errands"].click()
        home.click()
        read(brief, contains: "Collect the seed envelopes")
        XCTAssertFalse((brief.value as? String ?? brief.label).contains("Return the lamps"))
        read(app.staticTexts["rhythm.brief.mode"], contains: "unavailable")
        let add = app.buttons["rhythm.plan.accept"]
        reveal(add, in: app)
        add.click()
        XCTAssertTrue(app.staticTexts["Saved in Sakina on this Mac."].waitForExistence(timeout: 5))
        let source = app.buttons["rhythm.prep.source"]
        reveal(source, in: app)
        source.click()
        read(app.staticTexts["rhythm.prep.reader"], contains: "folded tide chart")
        XCTAssertTrue(app.buttons["rhythm.prep.original"].exists)
        openReminders()
        app.buttons["Disconnect Reminders"].click()
        home.click()
        app.buttons["rhythm.brief.refresh"].click()
        read(brief, contains: "Print the plant labels")
        XCTAssertFalse((brief.value as? String ?? brief.label).contains("Collect the seed envelopes"))
        app.buttons["nav-settings"].click()
        app.buttons["Notes folder"].click()
        disconnect.click()
        home.click()
        app.buttons["rhythm.brief.refresh"].click()
        read(brief, contains: "Signal garden workshop")
        let text = brief.value as? String ?? brief.label
        XCTAssertFalse(text.contains("Print the plant labels") || text.contains("tide chart"))
        XCTAssertFalse(app.buttons["rhythm.prep.source"].exists)
        XCTAssertFalse(app.staticTexts["Saved in Sakina on this Mac."].exists)
    }
}
