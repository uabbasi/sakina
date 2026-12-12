import Foundation
import XCTest
@testable import SakinaCore

final class CanvasCalendarTests: XCTestCase {
    private let feed = URL(string: "https://school.example.edu/feeds/calendars/user_test-code.ics")!

    func testOnlyAcceptsPrivateHTTPSCanvasCalendarFeedLinks() throws {
        XCTAssertEqual(try CanvasCalendar.link(" \(feed.absoluteString)\n"), feed)
        XCTAssertEqual(try CanvasCalendar.link("HTTPS://SCHOOL.EXAMPLE.EDU:443/feeds/calendars/user_test-code.ics"), feed)
        for link in [
            "http://school.example.edu/feeds/calendars/user_test-code.ics",
            "https://school.example.edu@other.example/feeds/calendars/user_test-code.ics",
            "https://school.example.edu:8443/feeds/calendars/user_test-code.ics",
            "https://school.example.edu/feeds/calendars/course_test-code.ics",
            "https://school.example.edu/feeds/calendars/user_test%2Fcode.ics",
            "https://school.example.edu/feeds/calendars/user_test-code.ics?access_token=private",
            "https://school.example.edu/feeds/calendars/user_test-code.ics#calendar",
            "https://school.example.edu%2Eother.example/feeds/calendars/user_test-code.ics",
        ] {
            XCTAssertThrowsError(try CanvasCalendar.link(link), link)
        }
    }

    func testSelectedCourseUsesOnlyUpcomingAssignmentMetadataFromItsOrigin() async throws {
        let events = [
            event(id: 101, course: 5, uid: "event-assignment-101", date: "DTSTART;TZID=UTC:20310613T150000", title: "Read the wa\n ter report\\, part two [FIELD 1]"),
            event(id: 102, course: 9, uid: "event-assignment-102", date: "DTSTART:20310613T160000Z", title: "Other course [FIELD 2]"),
            event(id: 103, course: 5, uid: "event-calendar-event-103", date: "DTSTART:20310613T170000Z", title: "An appointment [FIELD 1]"),
            event(id: 104, course: 5, uid: "event-assignment-104", date: "DTSTART:20310610T120000Z", title: "Past assignment [FIELD 1]"),
            event(id: 105, course: 5, uid: "event-assignment-105", date: "DTSTART:20310613T180000Z", title: "Third-party link [FIELD 1]", host: "other.example.edu"),
            event(id: 106, course: 5, uid: "event-assignment-106", date: "DTSTART;VALUE=DATE:20310614", title: "Survey [FIELD 1]"),
            event(id: 101, course: 5, uid: "event-assignment-override-711", date: "DTSTART:20310613T160000Z", title: "Read the water report\\, part two\n  [FIELD 1]"),
            event(id: 107, course: 5, uid: "event-assignment-119", date: "DTSTART:20310613T180000Z", title: "Mismatched identity [FIELD 1]"),
        ].joined(separator: "\n")
        let payload = Data("BEGIN:VCALENDAR\nVERSION:2.0\n\(events)\nEND:VCALENDAR\n".replacingOccurrences(of: "\n", with: "\r\n").utf8)
        let snapshot = try await CanvasCalendar.fetch(feed) { request in
            XCTAssertEqual(request.url, self.feed)
            XCTAssertNil(request.value(forHTTPHeaderField: "Authorization"))
            return (payload, HTTPURLResponse(url: self.feed, statusCode: 200, httpVersion: nil, headerFields: nil)!)
        }
        XCTAssertEqual(snapshot.courses, [CanvasCourse(id: 5, name: "FIELD 1"), CanvasCourse(id: 9, name: "FIELD 2")])
        let now = try XCTUnwrap(ISO8601DateFormatter().date(from: "2031-06-12T00:00:00Z"))
        let rows = snapshot.assignments(for: 5, now: now)
        XCTAssertEqual(rows.map(\.id), [101, 106])
        XCTAssertEqual(rows.map(\.name), ["Read the water report, part two", "Survey"])
        XCTAssertEqual(rows.first?.dueAt, ISO8601DateFormatter().date(from: "2031-06-13T16:00:00Z"))
        XCTAssertEqual(rows.last?.allDay, true)
        XCTAssertEqual(rows.first?.url.absoluteString, "https://school.example.edu/courses/5/assignments/101")
    }

    func testRedirectedAndOversizedFeedsFailWithoutReturningData() async throws {
        let response = HTTPURLResponse(url: feed, statusCode: 200, httpVersion: nil, headerFields: nil)!
        let redirected = HTTPURLResponse(url: URL(string: "https://other.example.edu")!, statusCode: 200, httpVersion: nil, headerFields: nil)!
        let loginPage = Data("<html>Canvas sign-in</html>".utf8)
        for fixture in [(Data(), redirected), (Data(count: 4 * 1024 * 1024 + 1), response), (loginPage, response)] {
            do {
                _ = try await CanvasCalendar.fetch(feed) { _ in fixture }
                XCTFail("Expected Canvas to reject this response")
            } catch let problem as CanvasCalendar.Problem {
                XCTAssertEqual(problem, .read)
            }
        }
    }

    private func event(id: Int, course: Int, uid: String, date: String, title: String,
                       host: String = "school.example.edu") -> String {
        """
        BEGIN:VEVENT
        UID:\(uid)
        \(date)
        SUMMARY:\(title)
        DESCRIPTION:Private assignment body the importer discards.
        URL:https://\(host)/calendar?include_contexts=course_\(course)&month=06&year=2031#assignment_\(id)
        END:VEVENT
        """
    }
}
