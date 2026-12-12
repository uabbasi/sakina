import XCTest

final class AIProviderUITests: XCTestCase {
    @MainActor
    func testLegacyClaudeAndGeminiOpenLocalSettings() {
        continueAfterFailure = false
        let app = XCUIApplication()
        for legacy in ["Claude", "Gemini"] {
            app.launchArguments = [
                "-hasVisitedWelcome", "NO", "-light", "NO", "-answerMode", legacy, "-ai.answerRoute", "legacy",
                "-ai.macEngine", "Apple Intelligence", "-ai.skipSavedPlan", "YES",
                "-savedKey.claude", "YES", "-savedKey.gemini", "YES"
            ]
            app.launch()
            app.buttons["welcome.module.ai"].click()
            let engine = app.radioButtons["Apple Intelligence"]
            XCTAssertTrue(engine.waitForExistence(timeout: 5), "\(legacy) should open on-device settings")
            XCTAssertTrue(app.buttons["ai.route.mac"].exists)
            XCTAssertTrue(app.radioButtons["Gemma 3 1B"].exists)
            XCTAssertTrue(app.checkBoxes["ai.summaries"].exists)
            XCTAssertFalse(app.buttons["ai.chatGPT.signIn"].exists)
            app.terminate()
        }
    }

    @MainActor
    func testSubscriptionReviewsExactNoteExcerptAndCanReturnToQwen() throws {
        continueAfterFailure = false
        let fixtures = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let name = try String(contentsOf: fixtures.appendingPathComponent("Assistant.current"), encoding: .utf8)
            .trimmingCharacters(in: .newlines)
        XCTAssertTrue(name.hasPrefix("Assistant.") && !name.contains("/"))
        let vault = fixtures.appendingPathComponent(name, isDirectory: true)
        let app = XCUIApplication()
        app.launchArguments = [
            "-hasVisitedWelcome", "NO", "-light", "NO", "-samples", "NO", "-courseExample", "NO",
            "-showAppleCalendar", "NO", "-googleConnectionInKeychain", "NO", "-news.subscriptions", "()",
            "-answerMode", "On this Mac", "-ai.macEngine", "Apple Intelligence",
            "-ai.automaticSummaries", "NO", "-ai.skipSavedPlan", "YES"
        ]
        app.launchEnvironment["SAKINA_PICKER_DIRECTORY"] = vault.path
        app.launch()

        let disconnect = app.buttons["Disconnect vault"]
        if disconnect.exists { disconnect.click() }
        app.buttons["welcome.browse"].click()
        let panel = app.dialogs["open-panel"]
        let useFolder = panel.buttons["Use this folder"]
        XCTAssertTrue(useFolder.waitForExistence(timeout: 8))
        XCTAssertEqual(panel.popUpButtons["where popup"].value as? String, name)
        useFolder.click()
        XCTAssertTrue(disconnect.waitForExistence(timeout: 10))

        app.buttons["welcome.module.ai"].click()
        let engine = app.radioButtons["Qwen2.5 1.5B"]
        XCTAssertTrue(engine.waitForExistence(timeout: 5))
        engine.click()
        app.buttons["ai.route.subscription"].click()
        let signIn = app.buttons["ai.chatGPT.signIn"]
        XCTAssertTrue(signIn.waitForExistence(timeout: 5))
        recordWindow("AI preferences", of: app)
        app.buttons["settings.back"].click()
        app.buttons["welcome.today"].click()
        app.descendants(matching: .any)["nav-search"].firstMatch.click()

        let title = "How the Night Garden Works"
        let question = "What does the night garden article recommend for moths?"
        let highlight = "Leave a shallow dish of water beneath the rowan tree for moths every evening."
        let field = app.textFields["ask.question"]
        field.click()
        field.typeText(question)
        XCTAssertFalse(app.buttons["Search"].exists)
        app.buttons["Preview before sending"].click()
        let heading = app.staticTexts["Review what you’ll send to ChatGPT"]
        let evidence = app.staticTexts["Note title: " + title + "\nPassage: " + highlight]
        XCTAssertTrue(heading.waitForExistence(timeout: 8))
        XCTAssertTrue(app.staticTexts[question].exists)
        XCTAssertTrue(evidence.exists)
        XCTAssertTrue(signIn.waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["Send to ChatGPT"].exists)
        XCTAssertFalse(app.buttons["search.copyChat"].exists)
        recordWindow("Review a ChatGPT question", of: app)
        app.buttons["Share less"].click()
        let editor = app.textViews["Excerpt to send"]
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        editor.click()
        editor.typeKey("a", modifierFlags: .command)
        editor.typeText("a shallow dish of water")
        let inspect = app.buttons["Show exact message, including instructions"]
        inspect.click()
        let outgoing = app.descendants(matching: .any)["ai.inspectedText"].firstMatch
        XCTAssertTrue(outgoing.waitForExistence(timeout: 5))
        let message = outgoing.value as? String ?? outgoing.label
        XCTAssertTrue(message.hasPrefix("Answer the question concisely"))
        XCTAssertTrue(message.hasSuffix("a shallow dish of water"))
        XCTAssertFalse(message.contains(title))
        XCTAssertFalse(message.contains("rowan tree"))
        app.buttons["Hide exact message, including instructions"].click()

        app.buttons["Cancel"].click()
        XCTAssertTrue(heading.waitForNonExistence(timeout: 5))
        XCTAssertTrue(app.buttons["ask.submit"].isEnabled)
        app.buttons["nav-settings"].click()
        app.buttons["AI preferences"].click()
        app.buttons["ai.route.mac"].click()
        XCTAssertEqual((engine.value as? NSNumber)?.stringValue ?? engine.value as? String, "1")
        app.buttons["settings.back"].click()
        app.buttons["Notes folder"].click()
        disconnect.click()

    }

    @MainActor
    func testLocalWorkshopAnswerAndActivity() throws {
        continueAfterFailure = false
        let fixtures = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let folder = try String(contentsOf: fixtures.appendingPathComponent("Assistant.current"), encoding: .utf8)
            .trimmingCharacters(in: .newlines)
        XCTAssertTrue(folder.hasPrefix("Assistant.") && !folder.contains("/"))
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-light", "NO", "-samples", "NO", "-showAppleCalendar", "NO",
                               "-answerMode", "On this Mac", "-ai.macEngine", "Apple Intelligence",
                               "-ai.automaticSummaries", "NO", "-ai.skipSavedPlan", "YES", "-ai.answerRoute", "Only on this Mac", "-news.subscriptions", "()"]
        app.launchEnvironment["SAKINA_PICKER_DIRECTORY"] = fixtures.appendingPathComponent(folder).path
        app.launch()
        let disconnect = app.buttons["Disconnect vault"]
        if disconnect.exists { disconnect.click() }
        app.buttons["welcome.browse"].click()
        let panel = app.dialogs["open-panel"]
        let use = panel.buttons["Use this folder"]
        XCTAssertTrue(use.waitForExistence(timeout: 8))
        XCTAssertEqual(panel.popUpButtons["where popup"].value as? String, folder)
        use.click()
        XCTAssertTrue(disconnect.waitForExistence(timeout: 8))
        app.buttons["welcome.today"].click()
        app.descendants(matching: .any)["nav-search"].firstMatch.click()
        let field = app.textFields["ask.question"]
        field.click()
        field.typeText("What did I say I’d bring?")
        app.buttons["ask.submit"].click()
        let answer = app.staticTexts["answer.text"]
        XCTAssertTrue(answer.waitForExistence(timeout: 75))
        let credit = app.staticTexts["answer.receipt"]
        if (app.staticTexts["answer.location"].label == "Source only") || ((credit.value as? String) == "Source passage on this Mac") {
            throw XCTSkip("Apple Intelligence is unavailable on this Mac")
        }
        XCTAssertTrue((answer.value as? String ?? answer.label).localizedCaseInsensitiveContains("sketchbook"))
        try checkAppleReceipt(credit)
        let source = app.descendants(matching: .any)["answer.source"].firstMatch
        XCTAssertTrue(source.exists)
        XCTAssertEqual(source.label, "Read source: Workshop packing list")
        XCTAssertTrue(app.staticTexts["answer.evidence"].exists)
        recordWindow("Answer on this Mac", of: app)
        XCTAssertFalse(app.descendants(matching: .any)["nav-activity"].firstMatch.exists)
        app.buttons["nav-settings"].click()
        app.buttons["AI & cloud activity"].click()
        XCTAssertTrue(app.staticTexts["ai.activity.title"].waitForExistence(timeout: 4))
        app.buttons["ai.activity.inspect"].firstMatch.click()
        let prompt = app.staticTexts["ai.activity.prompt"]
        XCTAssertTrue(prompt.waitForExistence(timeout: 4))
        XCTAssertTrue((prompt.value as? String ?? prompt.label).contains("What did I say I’d bring?"))
        let response = app.staticTexts["ai.activity.response"]
        XCTAssertTrue((response.value as? String ?? response.label).localizedCaseInsensitiveContains("sketchbook"))
        XCTAssertTrue(app.staticTexts["ai.activity.duration"].exists)
        recordWindow("AI request details", of: app)
        app.buttons["nav-settings"].click()
        app.buttons["Notes folder"].click()
        disconnect.click()
    }

}
