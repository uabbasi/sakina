import XCTest

@MainActor
final class RhythmScheduleUITests: XCTestCase {
    func testScheduledBriefCatchesUpAndKeepsItsTimeAcrossRelaunch() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        let calendar = Calendar.current
        let iso = ISO8601DateFormatter()
        let date = try XCTUnwrap(calendar.date(from: DateComponents(year: 2033, month: 5, day: 18)))

        func launch(day: Date, hour: Int, minute: Int, watch: Bool = true) throws {
            let time = try XCTUnwrap(calendar.date(bySettingHour: hour, minute: minute, second: 0, of: day))
            let event = try XCTUnwrap(calendar.date(bySettingHour: 11, minute: 0, second: 0, of: day))
            let fixture = ["calendar": [["id": "library", "title": "Library reading group", "start": iso.string(from: event),
                                          "end": iso.string(from: event.addingTimeInterval(3600))]]]
            app.launchArguments = ["-hasVisitedWelcome", "YES", "-samples", "NO", "-ai.answerRoute", "Paused",
                                   "-todayAssistantEnabled", "YES", "-todayAssistantWatchCalendar", watch ? "YES" : "NO",
                                   "-todayAssistantWatchNotes", "NO", "-todayAssistantWatchTasks", "NO", "-rhythm.briefMinute", "498"]
            app.launchEnvironment["SAKINA_RHYTHM_NOW"] = iso.string(from: time)
            app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = String(decoding: try JSONSerialization.data(withJSONObject: fixture), as: UTF8.self)
            app.launch()
        }
        func briefContains(_ text: String) -> Bool {
            let brief = app.staticTexts["rhythm.brief.text"]
            let matches = NSPredicate { _, _ in brief.exists && (brief.value as? String ?? brief.label).contains(text) }
            return XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: matches, object: nil)], timeout: 8) == .completed
        }

        // A different day makes the test independent of earlier test runs in the same app sandbox.
        try launch(day: try XCTUnwrap(calendar.date(byAdding: .day, value: -1, to: date)), hour: 9, minute: 0)
        XCTAssertTrue(briefContains("Library reading group"))
        app.terminate()

        try launch(day: date, hour: 8, minute: 17)
        XCTAssertTrue(app.buttons["rhythm.brief.refresh"].waitForExistence(timeout: 8))
        XCTAssertFalse(app.staticTexts["rhythm.brief.text"].exists)
        app.terminate()

        try launch(day: date, hour: 8, minute: 27)
        XCTAssertTrue(briefContains("Library reading group"))
        let time = app.staticTexts["rhythm.brief.time"]
        let prepared = try XCTUnwrap(time.value as? String)
        XCTAssertTrue(prepared.contains("27"))
        app.terminate()

        try launch(day: date, hour: 9, minute: 50)
        XCTAssertTrue(briefContains("Library reading group"))
        XCTAssertEqual(time.value as? String, prepared)
        app.terminate()

        try launch(day: date, hour: 9, minute: 51, watch: false)
        XCTAssertTrue(briefContains("Calendar and task watches are off"))
        XCTAssertFalse(app.buttons["rhythm.prep.open"].exists)
    }
}
