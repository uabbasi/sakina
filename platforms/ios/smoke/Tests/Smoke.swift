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
        app.buttons["nav-tasks"].tap()
        app.buttons["toggle-0"].tap()
        XCTAssertEqual(app.buttons["toggle-0"].label, "Reopen")
        app.buttons["nav-notes"].tap()
        app.buttons["note-0"].tap()
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label CONTAINS[c] 'Harbor'")).firstMatch.waitForExistence(timeout: 3))
    }

    @MainActor func testKeyboardCaptureAndResume() {
        let app = launchExample()
        app.buttons["nav-tasks"].tap()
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
        app.buttons["nav-daybook"].tap()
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
        for section in ["ask", "daybook", "finance", "sources", "settings", "today"] {
            app.buttons["nav-" + section].tap()
            XCTAssertTrue(app.buttons["personal"].exists)
        }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        XCTAssertTrue(app.buttons["nav-finance"].waitForExistence(timeout: 3))
        app.buttons["nav-finance"].tap()
        XCTAssertTrue(app.staticTexts["Example finances"].waitForExistence(timeout: 3))
    }
}
