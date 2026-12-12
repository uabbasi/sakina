import XCTest

final class FinanceUITests: XCTestCase {
    @MainActor func testSpendingAndNetWorthOpenOriginalAtlasAndHoldingInspector() throws {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "YES", "-samples", "YES"]
        app.launch()
        app.staticTexts["nav-finance"].click()
        if app.buttons["Explore example"].exists { app.buttons["Explore example"].click() }
        XCTAssertTrue(app.staticTexts["Example finances"].exists)
        XCTAssertTrue(app.staticTexts["Cash flow"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Spending by category"].exists)
        let mode = app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", "Net Worth")).firstMatch
        XCTAssertTrue(mode.waitForExistence(timeout: 5))
        mode.click()
        XCTAssertTrue(app.staticTexts["Balance history"].exists)
        app.buttons["finance.atlas.example"].click()

        let web = app.webViews.firstMatch
        XCTAssertTrue(app.buttons["Done"].waitForExistence(timeout: 10), "The native Portfolio Atlas sheet must be visible.")
        XCTAssertTrue(web.checkBoxes["Over time"].waitForExistence(timeout: 15))
        recordWindow("Finance Portfolio Atlas", of: app)
        web.checkBoxes["3M"].click()
        func drill(_ name: String) throws {
            let choices = web.buttons.matching(identifier: name)
            XCTAssertTrue(choices.firstMatch.waitForExistence(timeout: 5))
            // The inspector also lists children. Pick the visible history link above the chart.
            let link = try XCTUnwrap(choices.allElementsBoundByIndex.filter(\.isHittable).min { $0.frame.minY < $1.frame.minY })
            link.click()
            let inside = web.buttons["Go inside →"]
            if inside.exists && inside.isHittable { inside.click() }
        }
        try drill("Growth")
        try drill("US equities")
        web.checkBoxes["Map"].click()
        XCTAssertTrue(web.buttons["Play"].exists)
        web.checkBoxes["Ledger"].click()
        let namedHoldings = web.buttons.matching(identifier: "Broad market fund")
        let inTable = web.tables.buttons.matching(identifier: "Broad market fund").allElementsBoundByIndex
        let candidates = inTable + namedHoldings.allElementsBoundByIndex
        let holding = try XCTUnwrap(candidates.filter(\.isHittable).min { $0.frame.minX < $1.frame.minX },
                                    "The active ledger must have a visible holding link.")
        holding.click()
        func text(_ fragment: String) -> XCUIElement {
            web.descendants(matching: .staticText).matching(NSPredicate(
                format: "label CONTAINS[c] %@ OR value CONTAINS[c] %@ OR title CONTAINS[c] %@",
                fragment, fragment, fragment
            )).firstMatch
        }
        XCTAssertTrue(text("Trades on record").waitForExistence(timeout: 5))
        XCTAssertTrue(text("Example brokerage").exists)
        recordWindow("Finance holding inspector", of: app)
        app.buttons["Done"].click()
    }
}
