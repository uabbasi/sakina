import XCTest
@testable import SakinaCore

final class ModuleHelpTests: XCTestCase {
    func testBuiltinGuideNeverInterpolatesUnknownIDsOrPersonalModuleTitles() {
        let sentinel = "Private family · https://example.invalid/secret"
        let guide = ModuleHelpGuide(moduleID: sentinel)
        XCTAssertEqual(guide.module.id, "workspace")
        XCTAssertFalse(guide.context(status: nil, recent: []).contains(sentinel))
        for id in ["trello", "fitbit", "tiller", "news", "providers", "hermes"] {
            let specific = ModuleHelpGuide(moduleID: id)
            XCTAssertEqual(specific.module.id, id)
            XCTAssertEqual(specific.starters.count, 2)
            XCTAssertFalse(specific.starters[0] == specific.starters[1])
        }
    }

    func testMessagingModulesAreLiveAndNameTheirPairingSurface() {
        for id in ["signal", "telegram", "whatsapp"] {
            let guide = ModuleHelpGuide(moduleID: id)
            XCTAssertEqual(guide.module.actions, [.coachMessaging])
            XCTAssertTrue(guide.guide.contains("Settings → Messaging"))
            XCTAssertTrue(guide.guide.contains("recipient"))
        }
    }

    func testGooglePermissionAndActualReadStatesAreDistinct() {
        for source in [GoogleSource.calendar, .gmail, .drive] {
            XCTAssertTrue(ModuleHelpGuide.googleStatus(source, authorized: false, readVerified: true, failure: nil).contains("missing"))
            XCTAssertTrue(ModuleHelpGuide.googleStatus(source, authorized: true, readVerified: false, failure: nil).contains("pending"))
            XCTAssertTrue(ModuleHelpGuide.googleStatus(source, authorized: true, readVerified: true, failure: nil).contains("verified"))
            let failure = ModuleHelpGuide.googleStatus(source, authorized: true, readVerified: true, failure: .enableAPI)
            XCTAssertTrue(failure.contains("latest read failed"))
            XCTAssertFalse(failure.contains("verified"))
        }
    }

    func testPrivateLinksAndCredentialFormatsDoNotBecomeQuestions() {
        for text in ["webcal://trello.com/calendar/private.ics", "HTTPS://docs.google.com/spreadsheets/d/test",
                     "trello.com/calendar/synthetic.ics", "docs.google.com/spreadsheets/d/demo/edit",
                     "SCHOOL.instructure.com/feeds/calendars/demo.ics", "example.school.edu/feeds/calendars/demo",
                     "/feeds/calendars/synthetic.ics", "12345:synthetic_fake_token_value", "Bearer synthetic-value", "sk-synthetic-private-value", "eyJxxx.eyJyyy.test"] {
            XCTAssertTrue(ModuleHelpGuide.containsPrivateLinkOrCredential(text))
        }
        XCTAssertFalse(ModuleHelpGuide.containsPrivateLinkOrCredential("Which link do I need to use?"))
        XCTAssertFalse(ModuleHelpGuide.topics.flatMap { ModuleHelpGuide(moduleID: $0.id).starters }
            .contains(where: ModuleHelpGuide.containsPrivateLinkOrCredential))
    }

    func testFollowUpExcludesUnselectedStateOlderTurnsAndProvenance() throws {
        let guide = ModuleHelpGuide(moduleID: "tiller")
        let turns = (1...3).map {
            ModuleHelpGuide.Turn(question: "question-\($0)", answer: "answer-\($0)", credit: "private-session-label")
        }
        let context = guide.context(status: "Workbook preview ready.", recent: turns)
        let question = "What should I check next?"
        let prompt = ChatGPTPlanInference.reviewedInput(question: question, excerpt: context, purpose: .moduleHelp)
        XCTAssertTrue(prompt.contains("Workbook preview ready."))
        XCTAssertTrue(prompt.contains("question-2"))
        XCTAssertTrue(prompt.contains("answer-3"))
        XCTAssertFalse(prompt.contains("answer-1"))
        XCTAssertFalse(prompt.contains("private-session-label"))
        XCTAssertTrue(prompt.hasSuffix(question))
        let reduced = guide.context(status: nil, recent: [])
        XCTAssertFalse(reduced.contains("Workbook preview ready."))
        XCTAssertFalse(reduced.contains("answer-3"))
        let unsafe = guide.context(status: nil, recent: [.init(question: "Where?", answer: "See webcal://private.invalid/feed", credit: "Test")])
        XCTAssertFalse(unsafe.contains("private.invalid"))
        XCTAssertTrue(unsafe.contains("left out"))
        let permit = try CamelCloudPermit(question: question, excerpt: reduced, accountID: "reviewed", revision: 1, purpose: .moduleHelp)
        XCTAssertThrowsError(try permit.authorize(question: question, excerpt: context, accountID: "reviewed", revision: 1, cloudEnabled: true))
        XCTAssertThrowsError(try permit.authorize(question: question, excerpt: reduced, accountID: "other", revision: 1, cloudEnabled: true))
        XCTAssertThrowsError(try permit.authorize(question: question, excerpt: reduced, accountID: "reviewed", revision: 1, cloudEnabled: false))
    }
}
