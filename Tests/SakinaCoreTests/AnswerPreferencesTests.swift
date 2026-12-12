import XCTest
@testable import SakinaCore

final class AnswerPreferencesTests: XCTestCase {
    func testLegacyChoicesPreserveTheirPrivacy() {
        for raw in [nil, "Gemini", "Claude", "unexpected"] as [String?] {
            XCTAssertEqual(AnswerPreferences(storedMode: raw, storedEngine: nil).route, .mac)
        }
        XCTAssertEqual(AnswerPreferences(storedMode: "OpenAI", storedEngine: nil).route, .localFirst)
        XCTAssertEqual(AnswerPreferences(storedMode: "Qwen", storedEngine: nil).answerMode, .qwen)
        let paused = AnswerPreferences(storedMode: "Passages only", storedEngine: nil)
        XCTAssertEqual(AnswerPreferences(storedMode: "No AI", storedEngine: nil).route, .off)
        XCTAssertEqual(paused.answerMode, .passages)
        XCTAssertEqual(paused.welcomeMode, .passages)
        XCTAssertEqual(paused.automaticMode, .passages)
    }

    func testCloudPreferenceOnlyAppliesToAskedQuestions() {
        var settings = AnswerPreferences(storedMode: "OpenAI", storedEngine: "Gemma", storedRoute: "Use my ChatGPT")
        XCTAssertEqual(settings.answerMode, .openAI)
        XCTAssertEqual(settings.automaticMode, .gemma)
        XCTAssertEqual(settings.welcomeMode, .gemma)
        settings.automaticSummaries = false
        XCTAssertEqual(settings.automaticMode, .passages)
        settings.route = .localFirst
        XCTAssertEqual(settings.answerMode, .gemma)
        XCTAssertTrue(settings.route.allowsCloud)
        XCTAssertFalse(settings.route.permits(.chatGPTPreference))
        XCTAssertTrue(AnswerRoute.subscription.permits(.chatGPTPreference))
        settings.route = .mac
        XCTAssertFalse(settings.route.allowsCloud)
        XCTAssertFalse(AnswerRoute.off.permits(.reviewed))
        XCTAssertEqual(settings.answerMode, .gemma)
    }
}
