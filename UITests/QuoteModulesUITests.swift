import XCTest

final class QuoteModulesUITests: XCTestCase {
    @MainActor
    func testPreviewInstallAndRemoveAnIndependentQuoteModule() throws {
        continueAfterFailure = false
        let root = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let folder = try String(contentsOf: root.appendingPathComponent("Imports.current"), encoding: .utf8)
            .trimmingCharacters(in: .newlines)
        let imports = root.appendingPathComponent(folder, isDirectory: true)
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "YES"]
        app.launchEnvironment["SAKINA_IMPORT_DIRECTORY"] = imports.path
        app.launch()

        let route = { (id: String) in app.descendants(matching: .any)["nav-" + id].firstMatch }
        let imported = route("org.example.field-notes")
        let builtIn = route("sakina.quotes")
        app.buttons["nav-settings"].click()
        app.buttons["Modules"].click()

        app.buttons["Import Quote Module…"].click()
        pickFixture(imports.appendingPathComponent("QuoteModule.json"), prompt: "Preview Module", in: app)
        XCTAssertTrue(app.staticTexts["Review Quote Module"].waitForExistence(timeout: 5))
        XCTAssertFalse(imported.exists)
        app.buttons["Add Module"].click()

        XCTAssertTrue(imported.waitForExistence(timeout: 5))
        XCTAssertTrue(builtIn.exists)
        imported.click()
        XCTAssertTrue(app.staticTexts["quotes.readingPage"].waitForExistence(timeout: 5))
        recordWindow("Independent reading page", of: app)
        let quote = app.staticTexts["quotes.text"]
        XCTAssertTrue(quote.waitForExistence(timeout: 5))
        XCTAssertTrue((quote.value as? String)?.contains("Take the longer way home.") == true)
        app.terminate()

        app.launch()
        XCTAssertTrue(imported.waitForExistence(timeout: 5))
        app.buttons["nav-settings"].click()
        app.buttons["Modules"].click()
        app.buttons["Disable Quotes"].click()
        XCTAssertTrue(app.buttons["Enable Quotes"].waitForExistence(timeout: 5))
        XCTAssertFalse(builtIn.exists)
        XCTAssertTrue(imported.exists)
        app.buttons["Remove Field Notes Quotes…"].click()
        app.buttons["Remove Module"].click()
        XCTAssertTrue(imported.waitForNonExistence(timeout: 5))
        app.buttons["Enable Quotes"].click()
        XCTAssertTrue(builtIn.waitForExistence(timeout: 5))
    }
}
