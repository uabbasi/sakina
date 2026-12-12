import XCTest
@testable import SakinaCore

final class BriefScheduleTests: XCTestCase {
    func testDefaultAndExplicitRequest() {
        XCTAssertEqual(DailyRhythm.defaultBriefMinute, 450)
        XCTAssertEqual(BriefSchedule.requestedMinute("Brief me at 7:30 every morning."), 450)
        XCTAssertEqual(BriefSchedule.requestedMinute("Brief me at 12:15 PM every day."), 735)
        XCTAssertNil(BriefSchedule.requestedMinute("She said brief me at 7:30 every morning."))
        XCTAssertNil(BriefSchedule.requestedMinute("Brief me at 7:30 every day"))
        XCTAssertNil(BriefSchedule.requestedMinute("Brief me at 8:90 every morning."))
    }
}
