import XCTest

final class PhoneWorkspaceUITests: XCTestCase {
    override func setUp() {
        super.setUp()
        continueAfterFailure = false
    }

    func testLocalTaskNoteAndSearchSurviveRelaunch() throws {
        let app = XCUIApplication()
        let suffix = String(UUID().uuidString.prefix(6))
        let task = "Return sketchbook " + suffix
        let title = "Workshop " + suffix
        app.launch()
        app.buttons["Add a task"].tap()
        app.textFields["Task"].tap()
        app.textFields["Task"].typeText(task)
        app.buttons["Save"].tap()
        let saved = app.buttons[task]
        XCTAssertTrue(saved.waitForExistence(timeout: 6))
        saved.tap()
        XCTAssertEqual(saved.value as? String, "Completed")
        app.tabBars.buttons["Notes"].tap()
        app.buttons["New note"].tap()
        app.textFields["Title"].tap()
        app.textFields["Title"].typeText(title)
        let body = app.textFields["Write a note"]
        body.tap()
        body.typeText("Bring the folded trail map.")
        app.buttons["Save"].tap()
        XCTAssertTrue(app.staticTexts[title].waitForExistence(timeout: 6))

        app.terminate()
        app.launch()
        XCTAssertTrue(app.buttons[task].waitForExistence(timeout: 6))
        XCTAssertEqual(app.buttons[task].value as? String, "Completed")
        app.tabBars.buttons["Notes"].tap()
        let query = app.textFields["Ask a question or find a phrase"]
        query.tap()
        query.typeText("folded trail map")
        app.buttons["Search notes"].tap()
        XCTAssertTrue(app.staticTexts["Matching passages"].waitForExistence(timeout: 12))
        app.buttons.containing(.staticText, identifier: title).firstMatch.tap()
        XCTAssertTrue(app.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", "Bring the folded trail map.")).firstMatch.waitForExistence(timeout: 6))
    }

    func testWidgetLinkOpensDaybook() throws {
        let app = XCUIApplication()
        app.launch()
        let today = XCTAttachment(screenshot: app.screenshot())
        today.name = "Sakina Today"
        today.lifetime = .keepAlways
        add(today)
        app.open(try XCTUnwrap(URL(string: "sakina://daybook")))
        let prompt = XCUIApplication(bundleIdentifier: "com.apple.springboard").alerts.buttons["Open"]
        if prompt.waitForExistence(timeout: 2) { prompt.tap() }
        XCTAssertTrue(app.buttons["Log mood"].waitForExistence(timeout: 8))
        XCTAssertTrue(app.tabBars.buttons["Daybook"].isSelected)
        let daybook = XCTAttachment(screenshot: app.screenshot())
        daybook.name = "Sakina Daybook"
        daybook.lifetime = .keepAlways
        add(daybook)
    }

    func testDaybookFinanceAndMacSetup() throws {
        let app = XCUIApplication()
        app.launch()
        app.tabBars.buttons["Daybook"].tap()
        XCTAssertTrue(app.buttons["Log mood"].waitForExistence(timeout: 6))
        app.buttons["Log mood"].tap()
        let picker = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Mood,")).firstMatch
        XCTAssertTrue(picker.waitForExistence(timeout: 6))
        picker.tap()
        app.buttons["good"].tap()
        app.buttons["Save"].tap()
        XCTAssertTrue(app.buttons["Save"].waitForNonExistence(timeout: 6))
        XCTAssertTrue(app.buttons["Log mood"].waitForExistence(timeout: 6))
        app.tabBars.buttons["Finance"].tap()
        app.buttons["Fictional example"].tap()
        app.buttons["Spending"].tap()
        XCTAssertTrue(app.staticTexts["Cash flow"].waitForExistence(timeout: 6))
        app.tabBars.buttons["Today"].tap()
        app.buttons["Settings"].tap()
        app.buttons["Paired Mac workspace"].tap()
        XCTAssertTrue(app.secureTextFields["One-time pairing code"].waitForExistence(timeout: 6))
        XCTAssertFalse(app.buttons["Pair with Mac"].isEnabled)
    }
}
