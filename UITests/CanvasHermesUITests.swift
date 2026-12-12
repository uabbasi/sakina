import XCTest

@MainActor
final class CanvasHermesUITests: XCTestCase {
    func testFictionalCourseWithAndWithoutHermes() throws {
        #if !arch(arm64)
        throw XCTSkip("The bundled Hermes runtime requires Apple silicon.")
        #endif
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO"]
        app.launch()

        let welcome = app.buttons["welcome.canvas"]
        XCTAssertTrue(welcome.waitForExistence(timeout: 10))
        let status = app.descendants(matching: .any)["welcome.hermesStatus"].firstMatch
        XCTAssertTrue(status.exists)
        XCTAssertTrue([status.label, status.value as? String].contains("Hermes is available and off"))
        click(welcome, in: app)
        click(app.buttons["canvas.preview"], in: app)
        let reading = app.staticTexts["Read chapter 3 on pollination"].firstMatch
        XCTAssertTrue(reading.waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["canvas.disconnect"].exists)
        XCTAssertFalse(app.buttons["canvas.prepare"].exists)

        let toggle = app.buttons["hermes.toggle"]
        XCTAssertEqual(toggle.label, "Turn on Hermes")
        click(toggle, in: app)
        let prepare = app.buttons["canvas.prepare"]
        XCTAssertTrue(prepare.waitForExistence(timeout: 10))
        click(prepare, in: app)
        let report = app.descendants(matching: .any)["canvas.study.result"].firstMatch
        XCTAssertTrue(report.waitForExistence(timeout: 10))
        for title in ["Due next", "Time to start", "Before class"] {
            XCTAssertTrue(report.staticTexts[title].exists, title)
        }
        let prep = NSPredicate(format: "value CONTAINS[c] %@ AND value CONTAINS[c] %@", "BIO 101 seminar", "Read chapter 3")
        XCTAssertTrue(report.staticTexts.matching(prep).firstMatch.exists)
        reveal(report.staticTexts["Before class"], in: app)
        recordWindow("Canvas course brief", of: app)

        click(toggle, in: app)
        XCTAssertTrue(report.wait(for: \.exists, toEqual: false, timeout: 5))
        XCTAssertFalse(prepare.exists)
        XCTAssertTrue(reading.exists)
        XCTAssertTrue(app.staticTexts["Prepare field notes"].exists)
        XCTAssertFalse(app.buttons["canvas.disconnect"].exists)
    }

    private func reveal(_ element: XCUIElement, in app: XCUIApplication) {
        let window = app.windows.firstMatch
        for _ in 0..<16 {
            if element.isHittable { break }
            let delta = element.frame.midY < window.frame.midY ? 250.0 : -250.0
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.70, dy: 0.60))
                .scroll(byDeltaX: 0, deltaY: delta)
        }
    }

    private func click(_ element: XCUIElement, in app: XCUIApplication) {
        XCTAssertTrue(element.waitForExistence(timeout: 5))
        reveal(element, in: app)
        XCTAssertTrue(element.isHittable)
        element.click()
    }
}
