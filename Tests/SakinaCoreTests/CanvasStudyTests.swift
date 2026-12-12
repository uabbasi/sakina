import Foundation
import XCTest
@testable import SakinaCore

final class CanvasStudyTests: XCTestCase {
    func testDeadlineGapAndSourcedReadingRequireMatchingCalendar() {
        let now = ISO8601DateFormatter().date(from: "2026-11-24T09:30:00Z")!
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(secondsFromGMT: 0)!
        let start = now.addingTimeInterval(1800)
        let course = CanvasCourse(id: 7, name: "BIO101")
        let url = URL(string: "https://school.example/courses/7/assignments/1")!
        let reading = CanvasAssignment(id: 1, name: "Read chapter 3", dueAt: start, url: url)
        let stale = CanvasAssignment(id: 2, name: "Read chapter 1", dueAt: now.addingTimeInterval(-60), url: url)
        let later = CanvasAssignment(id: 3, name: "Read chapter 4", dueAt: start.addingTimeInterval(172800), url: url)
        let event = RhythmEvent(id: "lab", title: "BIO 101 seminar", start: start, end: start.addingTimeInterval(3600), source: "Selected calendar")
        func study(_ covered: Bool, _ items: [CanvasAssignment], _ events: [RhythmEvent]) -> CanvasStudy {
            CanvasStudy(course: course, assignments: items, now: now, events: events, calendarCovered: covered, calendar: calendar)
        }
        let full = study(true, [later, stale, reading], [event])
        XCTAssertEqual(full.due?.id, reading.id)
        XCTAssertEqual(full.step?.start, now)
        XCTAssertEqual(full.step?.end, now.addingTimeInterval(900))
        XCTAssertEqual(full.reading, reading)
        let unshared = study(false, [reading], [event])
        XCTAssertNil(unshared.step)
        XCTAssertNil(unshared.nextClass)
        XCTAssertNil(unshared.reading)
        XCTAssertNil(study(true, [later], [event]).reading)
        let unrelated = RhythmEvent(id: "other", title: "BIO 1010 seminar", start: start, end: nil, source: "Selected calendar")
        XCTAssertNil(study(true, [reading], [unrelated]).reading)
        let intervening = RhythmEvent(id: "walk", title: "Walk", start: now.addingTimeInterval(300), end: now.addingTimeInterval(600), source: "Selected calendar")
        XCTAssertEqual(study(true, [reading], [intervening, event]).nextClass?.id, event.id)
        XCTAssertEqual(study(true, [stale], []).due, nil)
    }
}
