import XCTest

@MainActor
final class HermesExchangeUITests: XCTestCase {
    func testExampleCanReviewInstallAndShareOneCopy() throws {
        continueAfterFailure = false
        let root = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let profile = root.appendingPathComponent("Hermes-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: profile, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: profile) }
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "YES", "-samples", "YES", "-todayAssistantEnabled", "YES",
                               "-todayAssistantWatchCalendar", "YES", "-todayAssistantWatchTasks", "YES",
                               "-rhythm.briefMinute", "0", "-ai.answerRoute", "Paused"]
        app.launchEnvironment["SAKINA_HERMES_PROFILE_PARENT"] = root.path
        app.launchEnvironment["SAKINA_RHYTHM_NOW"] = "2034-04-05T16:35:00Z"
        app.launchEnvironment["SAKINA_RHYTHM_FIXTURE_JSON"] = "{}"
        app.launch()
        let open = app.buttons["rhythm.hermes"]
        XCTAssertTrue(open.waitForExistence(timeout: 10))
        open.click()
        app.buttons["hermes.starter"].click()
        XCTAssertTrue(app.staticTexts["hermes.review"].exists)
        if app.buttons["hermes.use"].exists { app.buttons["hermes.use"].click() }
        else { app.buttons["Done"].click() }
        XCTAssertTrue(app.staticTexts["hermes.facts"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["hermes.run"].isEnabled)
        app.buttons["hermes.profile"].click()
        pickFixture(profile, prompt: "Use This Profile", in: app)
        app.buttons["hermes.install"].click()
        let export = profile.appendingPathComponent("sakina-brief.json")
        XCTAssertTrue(FileManager.default.fileExists(atPath: profile.appendingPathComponent("plugins/sakina/plugin.yaml").path))
        XCTAssertFalse(FileManager.default.fileExists(atPath: export.path))
        app.buttons["hermes.reviewShare"].click()
        app.buttons["Cancel"].click()
        XCTAssertFalse(FileManager.default.fileExists(atPath: export.path))
        app.buttons["hermes.reviewShare"].click()
        app.buttons["hermes.share"].click()
        XCTAssertTrue(app.buttons["Show shared copy in Finder"].waitForExistence(timeout: 10))
        let contents = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: export)) as? [String: Any])
        XCTAssertEqual(contents["example"] as? Bool, true)
        XCTAssertTrue((contents["facts"] as? [String])?.contains(where: { $0.contains("Harbor workshop") }) == true)
    }
}
