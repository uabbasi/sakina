import XCTest

@MainActor
final class HermesMeetingPrepUITests: XCTestCase {
    func testReviewUsesPublicExampleAndPausedAIKeepsPlainPrep() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-samples", "NO", "-ai.answerRoute", "Paused",
                               "-ai.macEngine", "Apple Intelligence", "-hermes.useLocalTools", "YES",
                               "-todayAssistantEnabled", "YES",
                               "-todayAssistantWatchNotes", "YES", "-rhythm.showPrep", "YES",
                               "-rhythm.exampleDay", "hermes-meeting-example"]
        app.launchEnvironment["SAKINA_RHYTHM_NOW"] = "2034-04-05T16:35:00Z"
        app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = "{}"
        app.launch()
        let example = app.buttons["welcome.today"]
        XCTAssertTrue(example.waitForExistence(timeout: 8))
        example.click()
        let review = app.buttons["rhythm.prep.hermes.example"]
        XCTAssertTrue(review.waitForExistence(timeout: 8))
        let window = app.windows.firstMatch
        for _ in 0..<10 where !review.isHittable || review.frame.midY > window.frame.maxY - 60 {
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.69, dy: 0.60)).scroll(byDeltaX: 0, deltaY: -220)
        }
        review.click()
        let excerpt = app.textViews["rhythm.prep.hermes.excerpt"]
        XCTAssertTrue(excerpt.waitForExistence(timeout: 5))
        XCTAssertTrue((excerpt.value as? String ?? "").contains("NOAA Tides & Currents"))
        let run = app.buttons["rhythm.prep.hermes.run"]
        XCTAssertTrue(run.exists)
        XCTAssertFalse(run.isEnabled)
        XCTAssertTrue(app.staticTexts["rhythm.prep.hermes.plain"].exists)
        XCTAssertFalse(app.staticTexts["rhythm.prep.hermes.result"].exists)
    }
}
