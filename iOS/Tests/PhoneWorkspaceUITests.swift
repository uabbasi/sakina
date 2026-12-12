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
        let add = app.buttons["Add a task"]
        for _ in 0..<4 where !add.isHittable { app.swipeUp() }
        add.tap()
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
        for _ in 0..<5 where !app.buttons[task].exists { app.swipeUp() }
        XCTAssertTrue(app.buttons[task].exists)
        XCTAssertEqual(app.buttons[task].value as? String, "Completed")
        app.tabBars.buttons["Notes"].tap()
        let query = app.textFields["Ask a question or find a phrase"]
        query.tap()
        query.typeText("folded trail map")
        app.buttons["Ask my notes"].tap()
        XCTAssertTrue(app.staticTexts["Matching passages"].waitForExistence(timeout: 12))
        app.buttons.containing(.staticText, identifier: title).firstMatch.tap()
        XCTAssertTrue(app.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", "Bring the folded trail map.")).firstMatch.waitForExistence(timeout: 6))
    }

    func testExampleBriefPlanAndPrep() throws {
        let app = XCUIApplication()
        app.launch()
        app.buttons["Explore a fictional day"].tap()
        let reset = app.buttons["Reset example plan"]
        if reset.exists { reset.tap() }
        XCTAssertTrue(app.staticTexts["Due today"].firstMatch.waitForExistence(timeout: 6))
        attachScreenshot("Sakina Example Brief", app: app)
        let add = app.buttons["Add to day plan"]
        for _ in 0..<4 where !add.isHittable { app.swipeUp() }
        add.tap()
        XCTAssertTrue(app.buttons["Remove from plan"].waitForExistence(timeout: 6))
        let added = app.buttons["Remove from plan"]
        for _ in 0..<3 where !added.isHittable { app.swipeUp() }
        attachScreenshot("Sakina Example Plan", app: app)
        let dismiss = app.buttons["Dismiss suggestion"]
        for _ in 0..<4 where !dismiss.isHittable { app.swipeUp() }
        dismiss.tap()
        XCTAssertTrue(app.buttons["Restore dismissed suggestions"].waitForExistence(timeout: 6))

        app.terminate()
        app.launch()
        app.buttons["Explore a fictional day"].tap()
        XCTAssertTrue(app.buttons["Remove from plan"].waitForExistence(timeout: 6))
        XCTAssertTrue(app.buttons["Restore dismissed suggestions"].exists)
        let source = app.buttons["Harbor workshop notes"]
        for _ in 0..<4 where !source.isHittable { app.swipeUp() }
        source.tap()
        XCTAssertTrue(app.staticTexts.containing(NSPredicate(format: "label CONTAINS %@", "print twelve handouts")).firstMatch.waitForExistence(timeout: 6))
        attachScreenshot("Sakina Example Prep", app: app)
    }

    private func attachScreenshot(_ name: String, app: XCUIApplication) {
        let image = XCTAttachment(screenshot: app.screenshot())
        image.name = name
        image.lifetime = .keepAlways
        add(image)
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

        app.tabBars.buttons["Today"].tap()
        let quotes = app.buttons["Quote of the day"]
        for _ in 0..<6 where !quotes.isHittable { app.swipeUp() }
        quotes.tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "“")).firstMatch.waitForExistence(timeout: 6))
        let quote = XCTAttachment(screenshot: app.screenshot())
        quote.name = "Sakina Quote"
        quote.lifetime = .keepAlways
        add(quote)
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Settings"].tap()
        app.buttons["Inspect activity and prompts"].tap()
        XCTAssertTrue(app.staticTexts["ai.activity.title"].waitForExistence(timeout: 6))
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
