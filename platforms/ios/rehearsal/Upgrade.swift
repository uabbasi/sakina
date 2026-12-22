import XCTest

final class Upgrade: XCTestCase {
    @MainActor func testReviewAndRestart() {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "__REHEARSAL_ID__")
        app.launch()
        XCTAssertTrue(app.buttons["nav-settings"].waitForExistence(timeout: 10))
        app.buttons["nav-settings"].tap()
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
        XCTAssertTrue(app.buttons["nav-tasks"].exists)
        app.terminate()
        app.launch()
        XCTAssertTrue(app.buttons["nav-tasks"].waitForExistence(timeout: 10))
        app.buttons["nav-tasks"].tap()
        XCTAssertTrue(app.buttons["toggle-0"].waitForExistence(timeout: 5))
        app.buttons["nav-notes"].tap()
        XCTAssertTrue(app.buttons["note-0"].waitForExistence(timeout: 5))
        app.terminate()
    }
}
