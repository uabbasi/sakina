import XCTest

extension XCTestCase {
    @MainActor func pickFixture(_ file: URL, prompt: String, in app: XCUIApplication) {
        let panel = app.dialogs["open-panel"]
        let allow = panel.buttons[prompt]
        XCTAssertTrue(allow.waitForExistence(timeout: 8))
        XCTAssertEqual(panel.popUpButtons["where popup"].value as? String, file.deletingLastPathComponent().lastPathComponent)
        let filename = NSPredicate(format: "value == %@ OR value == %@", file.lastPathComponent,
                                   file.deletingPathExtension().lastPathComponent)
        let row = panel.outlineRows.containing(filename).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 5), file.lastPathComponent)
        // Each Finder column selects the same file. Use a visible cell in its row.
        guard let cell = row.cells.allElementsBoundByIndex.last(where: \.isHittable) else {
            XCTFail("No visible file row for " + file.lastPathComponent)
            return
        }
        cell.click()
        XCTAssertTrue(allow.wait(for: \.isEnabled, toEqual: true, timeout: 5))
        allow.click()
    }

    @MainActor func recordWindow(_ name: String, of app: XCUIApplication) {
        let image = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        image.name = name
        image.lifetime = .keepAlways
        add(image)
    }

    @MainActor func checkAppleReceipt(_ element: XCUIElement) throws {
        XCTAssertTrue(element.waitForExistence(timeout: 5))
        let credit = try XCTUnwrap(element.value as? String)
        XCTAssertTrue(credit.hasPrefix("Apple Intelligence · Generated on this Mac in "))
        let time = try XCTUnwrap(credit.range(of: #"[0-9]+([.,][0-9]+)? (ms|s)$"#, options: .regularExpression))
        let amount = credit[time].split(separator: " ")[0].replacingOccurrences(of: ",", with: ".")
        XCTAssertGreaterThan(try XCTUnwrap(Double(amount)), 0)
    }

    func checkAppleUnavailable(_ reason: String) {
        XCTAssertTrue([
            "Sakina can use Apple Intelligence on macOS 26 or later.",
            "Apple Intelligence is turned off on this Mac.",
            "macOS is still preparing Apple Intelligence.",
            "This Mac doesn’t support Apple Intelligence.",
            "Apple Intelligence is unavailable right now."
        ].contains(reason), reason)
    }
}

final class SakinaUITests: XCTestCase {
    @MainActor
    func testExistingVaultCaptureAndRestore() throws {
        try checkVault(starter: false)
    }

    @MainActor
    func testNamedVaultCaptureAndRestore() throws {
        try checkVault(starter: true)
    }

    @MainActor
    private func checkVault(starter: Bool) throws {
        continueAfterFailure = false
        let rootPath = try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"])
        let fixtures = URL(fileURLWithPath: rootPath, isDirectory: true)
        let kind = starter ? "Named" : "Existing"
        let name = try String(contentsOf: fixtures.appendingPathComponent(kind + ".current"), encoding: .utf8)
            .trimmingCharacters(in: .newlines)
        XCTAssertTrue(name.hasPrefix(kind + ".") && !name.contains("/"))
        let parent = fixtures.appendingPathComponent(name, isDirectory: true)
        let run = UUID().uuidString.prefix(8)
        let newVaultName = "Field Notes " + run
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-samples", "NO", "-courseExample", "NO", "-answerMode", "On this Mac", "-ai.macEngine", "Apple Intelligence", "-ai.automaticSummaries", "YES"]
        app.launchEnvironment["SAKINA_PICKER_DIRECTORY"] = parent.path
        app.launch()
        let disconnect = app.buttons["Disconnect vault"]
        if disconnect.waitForExistence(timeout: 1) { disconnect.click() }
        if starter {
            app.buttons["welcome.create"].click()
            let field = app.textFields["welcome.vaultName"]
            field.click()
            field.typeText(newVaultName)
            app.buttons["welcome.createLocation"].click()
        } else {
            app.buttons["welcome.browse"].click()
        }
        let panel = app.dialogs["open-panel"]
        let allow = panel.buttons[starter ? "Create vault here" : "Use this folder"]
        XCTAssertTrue(allow.waitForExistence(timeout: 8))
        XCTAssertEqual(panel.popUpButtons["where popup"].value as? String, parent.lastPathComponent,
                       "The picker must be in the test folder.")
        allow.click()
        XCTAssertTrue(disconnect.waitForExistence(timeout: 10))
        let vault = starter ? parent.appendingPathComponent(newVaultName) : parent
        XCTAssertTrue(app.staticTexts[vault.lastPathComponent].exists)
        app.buttons["welcome.today"].click()
        app.buttons["New task"].click()
        let taskTitle = "Bring the map to the trailhead " + run
        let field = app.textFields["task-input"]
        XCTAssertTrue(field.waitForExistence(timeout: 8))
        field.click()
        field.typeText(taskTitle + "\n")
        let note = vault.appendingPathComponent("Sakina Tasks.md")
        waitForText("- [ ] " + taskTitle, at: note)
        if starter {
            try checkAutomaticSummary("tasks", containsFact: taskTitle, in: app)
            recordWindow("Task capture", of: app)
        }
        app.terminate()

        app.launchArguments = ["-hasVisitedWelcome", "YES", "-samples", "NO"]
        app.launch()
        if !starter {
            app.staticTexts["Quotes"].firstMatch.click()
            app.buttons["quotes.library"].click()
            app.buttons["quotes.useVault"].click()
            app.buttons["Done"].click()
            XCTAssertTrue(app.buttons["quotes.source"].waitForExistence(timeout: 8))
            XCTAssertTrue((app.staticTexts["quotes.text"].value as? String)?.contains("A map remembers the way home.") == true)
            app.buttons["quotes.library"].click()
            app.radioButtons["Presets"].click()
            app.buttons["Done"].click()
            app.staticTexts["Today"].firstMatch.click()
        }
        app.descendants(matching: .any)["nav-tasks"].firstMatch.click()
        let task = app.buttons[taskTitle]
        XCTAssertTrue(task.waitForExistence(timeout: 10))
        task.click()
        waitForText("- [x] " + taskTitle, at: note)
        app.buttons["nav-settings"].click()
        app.buttons["Notes folder"].click()
        disconnect.click()
        app.descendants(matching: .any)["nav-today"].firstMatch.click()
    }

    @MainActor
    func testExploreAndReadQuotes() throws {
        continueAfterFailure = false
        let root = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let folder = try String(contentsOf: root.appendingPathComponent("Existing.current"), encoding: .utf8)
            .trimmingCharacters(in: .newlines)
        let reading = root.appendingPathComponent(folder).appendingPathComponent("Reading", isDirectory: true)
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO"]
        app.launchEnvironment["SAKINA_QUOTE_DIRECTORY"] = reading.path
        app.launch()
        let disconnect = app.buttons["Disconnect vault"]
        if disconnect.exists { disconnect.click() }
        app.buttons["welcome.today"].click()
        XCTAssertTrue(app.buttons["Hide example"].waitForExistence(timeout: 8))
        app.staticTexts["Quotes"].firstMatch.click()
        let text = app.staticTexts["quotes.text"]
        XCTAssertTrue(text.waitForExistence(timeout: 8))
        let first = try XCTUnwrap(text.value as? String)
        XCTAssertFalse(first.isEmpty)
        XCTAssertFalse(app.buttons["Next quote"].exists)
        app.staticTexts["Today"].firstMatch.click()
        app.staticTexts["Quotes"].firstMatch.click()
        XCTAssertEqual(text.value as? String, first)
        app.terminate()
        app.launchArguments = ["-hasVisitedWelcome", "YES"]
        app.launch()
        app.staticTexts["Quotes"].firstMatch.click()
        XCTAssertEqual(text.value as? String, first)

        app.buttons["quotes.library"].click()
        recordWindow("Quote library", of: app)
        app.buttons["quotes.chooseFile"].click()
        pickFixture(reading.appendingPathComponent("Final Quotes.md"), prompt: "Use Quote File", in: app)
        XCTAssertTrue(app.staticTexts["Final Quotes.md"].waitForExistence(timeout: 8))
        app.buttons["Done"].click()
        XCTAssertTrue(app.buttons["quotes.source"].waitForExistence(timeout: 8))
        let personal = try XCTUnwrap(text.value as? String)
        XCTAssertTrue(personal.contains("A map remembers the way home."))

        app.terminate()
        app.launch()
        app.staticTexts["Quotes"].firstMatch.click()
        XCTAssertTrue(app.buttons["quotes.source"].waitForExistence(timeout: 8))
        XCTAssertEqual(text.value as? String, personal)
        app.buttons["quotes.library"].click()
        app.radioButtons["Presets"].click()
        app.buttons["Done"].click()
        XCTAssertEqual(text.value as? String, first)
    }

    @MainActor
    func testWelcomeOffersIndependentConnections() throws {
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "NO", "-googleConnectionInKeychain", "NO"]
        app.launch()
        app.buttons["welcome.module.calendar"].click()
        XCTAssertTrue(app.buttons["Allow Calendar Access"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["Open Calendar"].exists)
        XCTAssertTrue(app.buttons["google.personalSetup"].exists)
        XCTAssertFalse(app.buttons["google.importFile"].exists)
        XCTAssertFalse(app.buttons["google.authorize"].exists)
        XCTAssertTrue(app.checkBoxes["google.source.drive"].exists)
        recordWindow("Calendar connections", of: app)
        app.buttons["settings.back"].click()
        app.buttons["welcome.module.ai"].click()
        XCTAssertTrue(app.buttons["ai.route.mac"].waitForExistence(timeout: 5))
        app.buttons["settings.back"].click()
        app.buttons["welcome.module.news"].click()
        XCTAssertTrue(app.checkBoxes["news.source.hacker-news"].waitForExistence(timeout: 5))
        app.buttons["Cancel"].click()
        app.buttons["welcome.today"].click()
        app.buttons["nav-settings"].click()
        app.buttons["Phone"].click()
        XCTAssertTrue(app.staticTexts["Connect your iPhone"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.state, .runningForeground)
    }

    @MainActor func testSetupReminderAndTrelloAreInline() {
        continueAfterFailure = false
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "YES",
                               "-trello.calendar.connected", "NO", "-googleConnectionInKeychain", "NO"]
        app.launch()
        XCTAssertFalse(app.descendants(matching: .any)["nav-phone"].firstMatch.exists)
        XCTAssertFalse(app.descendants(matching: .any)["nav-modules"].firstMatch.exists)
        XCTAssertFalse(app.descendants(matching: .any)["nav-activity"].firstMatch.exists)
        let reminder = app.buttons["Dismiss setup reminder"]
        if !reminder.exists {
            app.buttons["nav-settings"].click()
            app.buttons["Show setup progress in the sidebar"].click()
        }
        reminder.click()
        XCTAssertTrue(reminder.waitForNonExistence(timeout: 5))
        app.descendants(matching: .any)["nav-tasks"].firstMatch.click()
        XCTAssertTrue(app.staticTexts["Todoist · Planned"].exists)
        app.buttons["Connect a Trello board"].click()
        let link = app.secureTextFields["trello.link"]
        XCTAssertTrue(link.waitForExistence(timeout: 5))
        XCTAssertFalse(app.sheets.firstMatch.exists)
        link.click()
        link.typeText("https://trello.com/b/Ab12Cd34")
        XCTAssertEqual(app.buttons["trello.connect"].label, "Open board in Trello")
        XCTAssertTrue(app.buttons["trello.public"].exists)
        link.typeKey("a", modifierFlags: .command)
        link.typeText("https://example.invalid/not-trello")
        XCTAssertEqual(app.buttons["trello.connect"].label, "Connect board")
        XCTAssertFalse(app.buttons["trello.public"].exists)
        app.buttons["trello.connect"].click()
        XCTAssertTrue(app.staticTexts["Paste the personal calendar link from your Trello board."].waitForExistence(timeout: 5))
        app.buttons["settings.back"].click()
        XCTAssertTrue(app.buttons["AI & cloud activity"].exists)
        recordWindow("Workspace settings", of: app)
        app.buttons["Revisit welcome"].click()
        XCTAssertTrue(app.buttons["welcome.today"].waitForExistence(timeout: 5))
        app.buttons["welcome.today"].click()
        XCTAssertTrue(app.descendants(matching: .any)["nav-today"].firstMatch.waitForExistence(timeout: 5))
    }

    @MainActor
    func testImportStatementAndRestore() throws {
        continueAfterFailure = false
        let folder = try importFixtureDirectory()
        let app = XCUIApplication()
        app.launchArguments = ["-hasVisitedWelcome", "YES", "-samples", "NO", "-answerMode", "On this Mac", "-ai.macEngine", "Apple Intelligence", "-ai.automaticSummaries", "YES"]
        app.launchEnvironment["SAKINA_IMPORT_DIRECTORY"] = folder.path
        app.launch()

        func openLocalFinance() {
            app.staticTexts["Finance"].firstMatch.click()
            XCTAssertTrue(app.buttons["finance.tiller"].waitForExistence(timeout: 5))
            let data = app.popUpButtons["Data"]
            if data.exists, data.value as? String != "Local CSV" {
                data.click()
                app.menuItems["Local CSV"].click()
            }
        }

        openLocalFinance()
        app.buttons["Choose statement CSV…"].click()
        pickFixture(folder.appendingPathComponent("Statement.csv"), prompt: "Preview statement", in: app)
        XCTAssertTrue(app.staticTexts["Review your statement"].waitForExistence(timeout: 7))
        recordWindow("Statement import review", of: app)
        app.buttons["Import statement"].click()
        try checkAutomaticSummary("finance", containsFact: "imported transactions for 2026-11", in: app)
        app.terminate()
        app.launch()
        openLocalFinance()
        XCTAssertTrue(app.staticTexts["Test bookstore"].waitForExistence(timeout: 5))
        app.buttons["Remove from Sakina"].click()
    }

    @MainActor
    func testGooglePersonalSetupKeepsChoicesThroughImport() throws {
        continueAfterFailure = false
        let folder = try importFixtureDirectory()
        let app = XCUIApplication()
        let launchArguments = ["-hasVisitedWelcome", "YES", "-samples", "NO"]
        app.launchArguments = launchArguments
        app.launchEnvironment["SAKINA_GOOGLE_TEST_ID"] = UUID().uuidString
        app.launchEnvironment["SAKINA_IMPORT_DIRECTORY"] = folder.path
        app.launch()

        func openCalendar() {
            app.buttons["nav-settings"].click()
            app.buttons["Calendar, mail & files"].click()
        }

        func checkSelected(_ expected: Bool, _ source: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
            let value = source.value
            XCTAssertEqual((value as? NSNumber)?.stringValue ?? value as? String, expected ? "1" : "0",
                           source.identifier, file: file, line: line)
        }

        checkIndependentSetup(in: app)
        openCalendar()
        let personalClient = app.buttons["google.personalSetup"]
        let chooseClient = app.buttons["google.importFile"]
        let authorize = app.buttons["google.authorize"]
        let connectionMethod = app.staticTexts["google.connectionMethod"]
        XCTAssertTrue(personalClient.waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["google.bundledSignIn"].exists)
        XCTAssertFalse(app.buttons["google.bundledSignIn"].isEnabled)
        XCTAssertFalse(authorize.exists)

        let calendar = app.checkBoxes["google.source.calendar"]
        let optionalSources = ["gmail", "drive", "fitbit", "tiller"].map { "google.source." + $0 }
        checkSelected(true, calendar)
        clickInScrollView("google.source.calendar", type: .checkBox, in: app)
        for source in optionalSources {
            checkSelected(false, app.checkBoxes[source])
            clickInScrollView(source, type: .checkBox, in: app)
        }

        clickInScrollView("google.personalSetup", in: app)
        XCTAssertTrue(chooseClient.waitForExistence(timeout: 5))
        checkSetupSources("Gmail, Google Drive, Fitbit, Tiller", in: app)
        XCTAssertTrue(app.links["google.openPersonalSetup"].exists)
        recordWindow("Google Personal setup", of: app)
        clickInScrollView("google.personalSetup", in: app)
        XCTAssertTrue(personalClient.waitForExistence(timeout: 5))
        XCTAssertFalse(chooseClient.exists)
        checkSelected(false, calendar)
        for source in optionalSources { checkSelected(true, app.checkBoxes[source]) }

        clickInScrollView("google.personalSetup", in: app)
        XCTAssertTrue(chooseClient.waitForExistence(timeout: 5))
        clickInScrollView("google.importFile", in: app)
        pickFixture(folder.appendingPathComponent("Client.json"), prompt: "Use setup file", in: app)
        XCTAssertTrue(connectionMethod.waitForExistence(timeout: 8))
        XCTAssertTrue(app.links["google.enableServices"].exists)
        checkSelected(false, calendar)
        for source in optionalSources { checkSelected(true, app.checkBoxes[source]) }
        XCTAssertTrue(authorize.isEnabled)

        app.terminate()
        app.launchArguments = launchArguments
        app.launch()
        openCalendar()
        XCTAssertTrue(connectionMethod.waitForExistence(timeout: 8))
        XCTAssertEqual(connectionMethod.value as? String, "Using your personal Google connection")
        XCTAssertEqual(authorize.label, "Sign in with Google")
        XCTAssertTrue(authorize.isEnabled)
        checkSelected(false, calendar)
        for source in optionalSources {
            checkSelected(true, app.checkBoxes[source])
            clickInScrollView(source, type: .checkBox, in: app)
        }
        XCTAssertFalse(authorize.isEnabled)
        clickInScrollView("google.source.tiller", type: .checkBox, in: app)
        XCTAssertTrue(authorize.isEnabled)
        app.buttons["settings.back"].click()
        checkIndependentConsent(in: app)
        openCalendar()
        clickInScrollView("Disconnect…", in: app)
        app.buttons["Remove from this Mac only"].click()
        XCTAssertTrue(app.staticTexts["Removed from this Mac. Review access in your Google Account."].waitForExistence(timeout: 8))
        XCTAssertTrue(personalClient.waitForExistence(timeout: 8))
        XCTAssertFalse(chooseClient.exists)
        XCTAssertFalse(authorize.exists)
    }

    private func importFixtureDirectory() throws -> URL {
        let root = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["SAKINA_UI_FIXTURES"]))
        let folder = try String(contentsOf: root.appendingPathComponent("Imports.current"), encoding: .utf8)
            .trimmingCharacters(in: .newlines)
        return root.appendingPathComponent(folder, isDirectory: true)
    }

    @MainActor
    private func clickInScrollView(_ identifier: String, type: XCUIElement.ElementType = .button, in app: XCUIApplication) {
        let element = app.descendants(matching: type)[identifier]
        XCTAssertTrue(element.waitForExistence(timeout: 5))
        let scroll = app.scrollViews.containing(type, identifier: identifier).firstMatch
        for _ in 0..<8 where !element.isHittable {
            let delta = element.frame.midY < scroll.frame.midY ? 220.0 : -220.0
            scroll.scroll(byDeltaX: 0, deltaY: delta)
        }
        XCTAssertTrue(element.isHittable, identifier)
        element.click()
    }

    @MainActor
    private func checkSetupSources(_ expected: String, in app: XCUIApplication, file: StaticString = #filePath, line: UInt = #line) {
        let sources = app.staticTexts["google.setupSources"]
        XCTAssertTrue(sources.waitForExistence(timeout: 5), file: file, line: line)
        XCTAssertEqual(sources.value as? String, expected, file: file, line: line)
    }

    @MainActor
    private func checkIndependentSetup(in app: XCUIApplication) {
        app.descendants(matching: .any)["nav-finance"].firstMatch.click()
        app.buttons["finance.tiller"].click()
        clickInScrollView("google.personalSetup", in: app)
        checkSetupSources("Google Drive, Tiller", in: app)
        clickInScrollView("google.personalSetup", in: app)
        clickInScrollView("tiller.findInDrive", type: .checkBox, in: app)
        clickInScrollView("google.personalSetup", in: app)
        checkSetupSources("Tiller", in: app)
        clickInScrollView("google.personalSetup", in: app)
        app.buttons["Done"].click()

        app.buttons["nav-settings"].click()
        app.buttons["Fitbit"].click()
        clickInScrollView("google.personalSetup", in: app)
        checkSetupSources("Fitbit", in: app)
        clickInScrollView("google.personalSetup", in: app)
        app.buttons["settings.back"].click()
    }

    @MainActor
    private func checkIndependentConsent(in app: XCUIApplication) {
        app.descendants(matching: .any)["nav-finance"].firstMatch.click()
        app.buttons["finance.tiller"].click()
        let allowSheets = app.buttons["Use a sheet link"]
        XCTAssertTrue(allowSheets.waitForExistence(timeout: 5))
        XCTAssertTrue(allowSheets.isEnabled)
        XCTAssertTrue(app.buttons["Find my workbook in Drive"].exists)
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "value CONTAINS %@", "Your bank sign-in stays with Tiller.")).firstMatch.exists)
        XCTAssertFalse(app.textFields["Paste a Google Sheets link"].exists)
        XCTAssertFalse(app.buttons["Import into Finance"].exists)
        XCTAssertFalse(app.buttons["fitbit.connect"].exists)
        recordWindow("Tiller consent", of: app)
        app.buttons["Done"].click()
        XCTAssertTrue(allowSheets.waitForNonExistence(timeout: 5))

        app.buttons["nav-settings"].click()
        app.buttons["Fitbit"].click()
        let connectFitbit = app.buttons["fitbit.connect"]
        XCTAssertTrue(connectFitbit.waitForExistence(timeout: 5))
        XCTAssertTrue(connectFitbit.isEnabled)
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "value CONTAINS %@", "steps from your Fitbit tracker")).firstMatch.exists)
        XCTAssertFalse(allowSheets.exists)
        XCTAssertFalse(app.buttons["google.authorize"].exists)
        recordWindow("Fitbit consent", of: app)
        app.buttons["settings.back"].click()
        XCTAssertTrue(connectFitbit.waitForNonExistence(timeout: 5))
        app.descendants(matching: .any)["nav-today"].firstMatch.click()
        XCTAssertFalse(app.buttons["Refresh Fitbit"].exists)
        XCTAssertEqual(app.state, .runningForeground)
    }

    @MainActor
    private func checkAutomaticSummary(_ source: String, containsFact fact: String, in app: XCUIApplication) throws {
        let identifier = "summary." + source
        let output = app.staticTexts.matching(NSPredicate(format: "identifier IN %@", [
            identifier + ".generated", identifier + ".source"
        ])).firstMatch
        XCTAssertTrue(output.waitForExistence(timeout: 90))
        let contents = try XCTUnwrap(output.value as? String)
        let receipt = app.staticTexts[identifier + ".receipt"]
        if output.identifier == identifier + ".generated" {
            XCTAssertFalse(contents.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            try checkAppleReceipt(receipt)
        } else {
            XCTAssertTrue(contents.contains(fact))
            XCTAssertFalse(receipt.exists)
            let reason = app.staticTexts.matching(NSPredicate(format: "value CONTAINS %@", "Apple Intelligence")).firstMatch
            XCTAssertTrue(reason.exists)
            checkAppleUnavailable(try XCTUnwrap(reason.value as? String))
        }
    }

    private func waitForText(_ needle: String, at url: URL) {
        let predicate = NSPredicate { _, _ in
            (try? String(contentsOf: url, encoding: .utf8).contains(needle)) == true
        }
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: predicate, object: nil)], timeout: 10), .completed)
    }
}
