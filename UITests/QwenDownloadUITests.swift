import XCTest

final class QwenDownloadUITests: XCTestCase {
    /// Opt in with SAKINA_LIVE_MODEL_TEST=YES on the xcodebuild command line.
    /// The real 1.12 GB download lives in the UI-test app's sandbox.
    @MainActor
    func testDownloadAndAskFromASyntheticNote() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["SAKINA_LIVE_MODEL_TEST"] == "YES")
        continueAfterFailure = false
        let root = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let name = try String(contentsOf: root.appendingPathComponent("Model.current"), encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        let vault = root.appendingPathComponent(name)
        let app = XCUIApplication()
        app.launchEnvironment["SAKINA_PICKER_DIRECTORY"] = vault.path
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-ai.answerRoute", "Only on this Mac", "-ai.macEngine", "Qwen"]
        app.launch()
        if app.buttons["Disconnect vault"].exists { app.buttons["Disconnect vault"].click() }
        app.buttons["welcome.browse"].click()
        let panel = app.dialogs["open-panel"]
        XCTAssertEqual(panel.popUpButtons["where popup"].value as? String, vault.lastPathComponent)
        panel.buttons["Use this folder"].click()
        XCTAssertTrue(app.buttons["Disconnect vault"].waitForExistence(timeout: 10))
        app.buttons["welcome.module.ai"].click()
        let qwen = app.radioButtons["Qwen2.5 1.5B"]
        XCTAssertTrue(qwen.waitForExistence(timeout: 5))
        qwen.click()
        let remove = app.buttons["Remove downloaded model"]
        let download = app.buttons["Download Qwen (1.12 GB)"]
        if !remove.exists {
            XCTAssertTrue(download.waitForExistence(timeout: 5))
            download.click()
            XCTAssertTrue(remove.waitForExistence(timeout: 600), "The download must pass its checksum and become ready.")
        }
        app.buttons["settings.back"].click()
        app.buttons["welcome.today"].click()
        app.descendants(matching: .any)["nav-search"].firstMatch.click()
        let query = app.textFields["ask.question"]
        query.click()
        query.typeText("Where should I return the telescope?")
        app.buttons["ask.submit"].click()
        let localAnswer = app.staticTexts["answer.text"]
        XCTAssertTrue(localAnswer.waitForExistence(timeout: 40))
        XCTAssertTrue((localAnswer.value as? String ?? localAnswer.label).localizedCaseInsensitiveContains("Cedar Room"))
        let credit = app.staticTexts["answer.receipt"]
        XCTAssertTrue((credit.value as? String ?? credit.label).contains("Qwen2.5 1.5B"))
        app.buttons["Settings"].click()
        app.buttons["Notes folder"].click()
        app.buttons["Disconnect vault"].click()
    }
}
