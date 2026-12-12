import XCTest
@testable import SakinaCore

final class HermesStarterTests: XCTestCase {
    func testUsesOriginalLinesWhenModelChangesTheFactsOrTheirPriority() {
        let next = "Next up is the workshop at 10 AM."
        let today = "Due today: print the twelve handouts."
        let tomorrow = "Due tomorrow: return the pencils."
        let brief = HermesBriefSnapshot(example: true, prepared: .now, facts: [tomorrow, today, next])
        let expected = next + "\n" + today
        XCTAssertNil(brief.starterFallback(for: expected + "\n"))
        XCTAssertEqual(brief.starterFallback(for: next + "\n" + tomorrow), expected)
        XCTAssertEqual(brief.starterFallback(for: "On December 7, she will attend the workshop."), expected)
        let oneFact = HermesBriefSnapshot(example: false, prepared: .now, facts: [today])
        XCTAssertNil(oneFact.starterFallback(for: today))
        XCTAssertEqual(oneFact.starterFallback(for: ""), today)
    }
}
