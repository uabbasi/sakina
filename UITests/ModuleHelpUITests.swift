import XCTest

final class ModuleHelpUITests: XCTestCase {
    @MainActor
    func testContextualWindowReviewAndLocalOnlyControls() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = [
            "-hasVisitedWelcome", "YES", "-samples", "NO", "-ai.answerRoute", "Start on my Mac",
            "-ai.automaticSummaries", "NO", "-ai.skipSavedPlan", "YES", "-news.subscriptions", "()"
        ]
        app.launch()
        app.buttons["nav-settings"].click()
        app.buttons["settings.moduleHelp"].click()
        let help = app.windows["Module help"]
        XCTAssertTrue(help.waitForExistence(timeout: 5))
        let picker = help.popUpButtons["moduleHelp.topic"]
        picker.click()
        app.menuItems["Fitbit"].firstMatch.click()
        let starter = help.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Fitbit sign-in finished")).firstMatch
        XCTAssertTrue(starter.waitForExistence(timeout: 5))
        starter.click()
        let review = help.buttons["moduleHelp.review"]
        review.click()
        let exact = help.staticTexts["moduleHelp.exactMessage"]
        XCTAssertTrue(exact.waitForExistence(timeout: 5))
        let text = exact.value as? String ?? exact.label
        XCTAssertTrue(text.contains("Google Health"))
        XCTAssertTrue(text.contains("Current question\nFitbit sign-in finished"))
        XCTAssertFalse(help.buttons["moduleHelp.send"].exists)
        XCTAssertTrue(help.buttons["ai.chatGPT.signIn"].exists)
        help.buttons["moduleHelp.cancelReview"].click()
        help.descendants(matching: .any)["moduleHelp.settings"].firstMatch.click()
        help.buttons["ai.route.mac"].click()
        XCTAssertTrue(help.buttons["moduleHelp.askLocal"].exists)
        XCTAssertFalse(review.exists)
    }
}
