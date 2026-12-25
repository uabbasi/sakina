import XCTest

final class Smoke: XCTestCase {
    @MainActor func launchExample() -> XCUIApplication {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "org.sakina.workspace.iphone.rune")
        app.launchArguments = ["--example"]
        app.launch()
        XCTAssertTrue(app.buttons["personal"].waitForExistence(timeout: 8))
        return app
    }

    @MainActor private func visit(_ section: String, in app: XCUIApplication) {
        let button = app.buttons["nav-" + section]
        if !button.exists {
            XCTAssertTrue(app.buttons["nav-more"].waitForExistence(timeout: 3))
            app.buttons["nav-more"].tap()
        }
        XCTAssertTrue(button.waitForExistence(timeout: 3))
        if !button.isHittable { app.swipeUp() }
        button.tap()
    }

    @MainActor func testTourReachesEditablePerson() {
        let app = launchExample()
        for key in ["sample-people", "sample-look", "knowledge-jot"] {
            let action = app.buttons[key]
            XCTAssertTrue(action.waitForExistence(timeout: 3))
            if !action.isHittable { app.swipeUp() }
            action.tap()
        }
        XCTAssertTrue(app.descendants(matching: .any)["knowledge-body"].waitForExistence(timeout: 3))
    }

    @MainActor func testPlanAndDismiss() {
        let app = launchExample()
        app.buttons["accept"].tap()
        XCTAssertTrue(app.buttons["unsave-0"].waitForExistence(timeout: 3))
        app.buttons["unsave-0"].tap()
        app.buttons["dismiss"].tap()
        XCTAssertTrue(app.buttons["restore"].waitForExistence(timeout: 3))
    }

    @MainActor func testTaskAndNote() {
        let app = launchExample()
        visit("tasks", in: app)
        app.buttons["toggle-0"].tap()
        XCTAssertTrue(app.buttons["toggle-0"].label.contains("Mark incomplete"))
        visit("notes", in: app)
        app.buttons["note-0"].tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label CONTAINS[c] 'Dinner for six'")).firstMatch.waitForExistence(timeout: 3))
    }

    @MainActor func testKeyboardCaptureAndResume() {
        let app = launchExample()
        visit("tasks", in: app)
        let field = app.descendants(matching: .any)["input"]
        XCTAssertTrue(field.waitForExistence(timeout: 3))
        field.tap()
        app.typeText("Pack the telescope")
        app.buttons["capture"].tap()
        let task = app.staticTexts["Pack the telescope"]
        XCTAssertTrue(task.waitForExistence(timeout: 3))
        XCUIDevice.shared.press(.home)
        XCTAssertTrue(app.wait(for: .runningBackground, timeout: 5))
        app.activate()
        XCTAssertTrue(task.waitForExistence(timeout: 5))
    }

    @MainActor func testDaybookCancelAndUndo() {
        let app = launchExample()
        visit("daybook", in: app)
        if app.buttons["start-fast"].exists { app.buttons["start-fast"].tap() }
        app.buttons["end-fast"].tap()
        app.buttons["keep-fast"].tap()
        app.buttons["end-fast"].tap()
        app.buttons["confirm-fast"].tap()
        app.buttons["undo-fast"].tap()
        XCTAssertTrue(app.buttons["end-fast"].waitForExistence(timeout: 3))
    }

    @MainActor func testAllSectionsAndRotation() {
        let app = launchExample()
        if app.buttons["nav-more"].exists {
            app.buttons["nav-more"].tap()
            app.buttons["nav-close"].tap()
            XCTAssertTrue(app.buttons["accept"].exists)
        }
        for section in ["ask", "knowledge", "daybook", "finance", "sources", "settings", "today"] {
            visit(section, in: app)
            XCTAssertTrue(app.buttons["personal"].exists)
        }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        visit("finance", in: app)
        XCTAssertTrue(app.staticTexts["Example finances"].waitForExistence(timeout: 3))
    }
}
