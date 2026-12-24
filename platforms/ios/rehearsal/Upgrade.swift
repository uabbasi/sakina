import XCTest

final class Upgrade: XCTestCase {
    @MainActor func testReviewAndRestart() {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "__REHEARSAL_ID__")
        app.launch()
        func visit(_ section: String) {
            XCTAssertTrue(app.buttons["nav-today"].waitForExistence(timeout: 10))
            let button = app.buttons["nav-" + section]
            if !button.exists { app.buttons["nav-more"].tap() }
            XCTAssertTrue(button.waitForExistence(timeout: 5))
            button.tap()
        }
        visit("settings")
        func reach(_ name: String) {
            let button = app.buttons[name]
            for _ in 0..<14 {
                if button.exists && button.isHittable { break }
                app.swipeUp(velocity: .slow)
            }
            XCTAssertTrue(button.isHittable, "Missing " + name)
            button.tap()
        }
        reach("upgrade-apple")
        reach("upgrade-confirm")
        visit("tasks")
        app.terminate()
        app.launch()
        visit("tasks")
        XCTAssertTrue(app.buttons["toggle-0"].waitForExistence(timeout: 5))
        visit("notes")
        XCTAssertTrue(app.buttons["note-0"].waitForExistence(timeout: 5))
        app.terminate()
    }
}
