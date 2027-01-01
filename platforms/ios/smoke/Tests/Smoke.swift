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

    @MainActor func testLocalModes() {
        let app = XCUIApplication(bundleIdentifier: "org.sakina.workspace.iphone.rune")
        continueAfterFailure = false
        app.launch()
        if app.buttons["welcome-skip"].waitForExistence(timeout: 5) {
            app.buttons["welcome-skip"].tap()
        }
        for mode in ["Pace", "Folio", "Rhythm", "Compass", "Calm"] {
            let menu = app.buttons["nav-more"]
            XCTAssertTrue(menu.waitForExistence(timeout: 5))
            menu.tap()
            let choice = app.buttons["look-" + mode]
            XCTAssertTrue(choice.waitForExistence(timeout: 3))
            choice.tap()
            XCTAssertTrue(choice.waitForNonExistence(timeout: 3))
            if mode == "Rhythm" {
                for key in ["journal-today", "journal-entries", "journal-fasts", "journal-trends", "mood-1", "change-plan"] {
                    XCTAssertTrue(app.buttons[key].waitForExistence(timeout: 3), key)
                }
                XCTAssertTrue(app.buttons["start-fast"].isHittable)
                let home = XCTAttachment(screenshot: app.screenshot())
                home.name = "Daybook"
                home.lifetime = .keepAlways
                add(home)
            }
        }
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

    @MainActor func testNotebookToolbar() {
        let app = launchExample()
        XCTAssertFalse(app.buttons["nav-daybook"].exists)
        app.buttons["files"].tap()
        XCTAssertTrue(app.buttons["entry-0"].waitForExistence(timeout: 3))
        visit("search", in: app)
        XCTAssertTrue(app.descendants(matching: .any)["input"].waitForExistence(timeout: 3))
    }

    @MainActor func testAllSectionsAndRotation() {
        let app = launchExample()
        if app.buttons["nav-more"].exists {
            app.buttons["nav-more"].tap()
            app.buttons["nav-close"].tap()
            XCTAssertTrue(app.buttons["accept"].exists)
        }
        for section in ["search", "knowledge", "settings", "today"] {
            visit(section, in: app)
            XCTAssertTrue(app.buttons["personal"].exists)
        }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        XCTAssertFalse(app.buttons["nav-sources"].exists)
        visit("settings", in: app)
        app.buttons["settings-Sources"].tap()
        XCTAssertTrue(app.buttons["tour-pdf"].waitForExistence(timeout: 3))
    }
}
