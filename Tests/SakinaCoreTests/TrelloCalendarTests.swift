import XCTest
@testable import SakinaCore

final class TrelloCalendarTests: XCTestCase {
    func testCalendarSyncOnlyAcceptsDirectTrelloLinks() throws {
        XCTAssertEqual(try TrelloCalendar.link("webcal://trello.com/calendar/example.ics").scheme, "https")
        for url in ["https://trello.com.evil.invalid/calendar/a", "https://example.invalid/calendar/a", "https://trello.com/b/Ab12Cd34", "http://trello.com/calendar/a"] {
            XCTAssertThrowsError(try TrelloCalendar.link(url))
        }
    }

    func testBoardLinkOpensBoardWithoutForwardingOtherLinkData() {
        let board = "https://trello.com/b/Ab12Cd34"
        XCTAssertEqual(TrelloCalendar.boardLink(" \(board)\n")?.absoluteString, board)
        XCTAssertEqual(TrelloCalendar.boardLink("\(board)/my-board?invitation=example#calendar")?.absoluteString, board)
        for url in ["https://trello.com.evil.invalid/b/Ab12Cd34", "https://trello.com@elsewhere.invalid/b/Ab12Cd34",
                    "https://someone@trello.com/b/Ab12Cd34", "https://trello.com:8443/b/Ab12Cd34",
                    "http://trello.com/b/Ab12Cd34", "webcal://trello.com/b/Ab12Cd34", "https://trello.com/b//Ab12Cd34",
                    "https://trello.com/b/Ab12Cd%2F4", "https://trello.com/c/Ab12Cd34", "https://trello.com/calendar/feed.ics"] {
            XCTAssertNil(TrelloCalendar.boardLink(url))
        }
    }

    func testPublicBoardChecksVisibilityBeforeReadingOnlyCardFields() async throws {
        let board = try XCTUnwrap(TrelloCalendar.boardLink("https://trello.com/b/Ab12Cd34/title?invitation=example"))
        var paths = [String]()
        let cards = try await TrelloCalendar.fetchPublicBoard(board) { url in
            XCTAssertEqual(url.host, "api.trello.com")
            paths.append(url.path)
            if url.path.hasSuffix("/prefs") {
                XCTAssertNil(url.query)
                return Data(#"{"permissionLevel":"public"}"#.utf8)
            }
            XCTAssertEqual(url.query, "fields=id,name,due,dueComplete&limit=1000")
            return Data("""
                [
                  {"id":"a","name":"Later","due":"2026-11-25T20:00:00Z","dueComplete":false},
                  {"id":"b","name":"Sooner","due":"2026-11-24T20:00:00.000Z","dueComplete":false},
                  {"id":"c","name":"Done","due":"2026-11-24T20:00:00Z","dueComplete":true},
                  {"id":"d","name":"Undated","due":null,"dueComplete":false}
                ]
                """.utf8)
        }
        XCTAssertEqual(paths, ["/1/boards/Ab12Cd34/prefs", "/1/boards/Ab12Cd34/cards/visible"])
        XCTAssertEqual(cards.map(\.title), ["Sooner", "Later"])
        XCTAssertEqual(cards.first?.date, ISO8601DateFormatter().date(from: "2026-11-24T20:00:00Z"))
        XCTAssertEqual(cards.first?.allDay, false)
    }

    func testUnverifiedBoardVisibilityStopsBeforeRequestingCards() async throws {
        let board = try XCTUnwrap(TrelloCalendar.boardLink("https://trello.com/b/Ab12Cd34"))
        for visibility in [#"{"permissionLevel":"private"}"#, #"{"permissionLevel":"org"}"#, "unauthorized"] {
            do {
                _ = try await TrelloCalendar.fetchPublicBoard(board) { url in
                    XCTAssertEqual(url.path, "/1/boards/Ab12Cd34/prefs")
                    return Data(visibility.utf8)
                }
                XCTFail("Expected visibility approval before requesting card data")
            } catch let problem as TrelloCalendar.Problem {
                XCTAssertEqual(problem, .boardAccess)
            }
        }
    }

    func testFullPublicBoardPageAsksForCalendarLinkInsteadOfImportingPartialResults() async throws {
        let board = try XCTUnwrap(TrelloCalendar.boardLink("https://trello.com/b/Ab12Cd34"))
        let card = #"{"id":"a","name":"A card","due":"2026-11-24T20:00:00Z","dueComplete":false}"#
        do {
            _ = try await TrelloCalendar.fetchPublicBoard(board) { url in
                if url.path.hasSuffix("/prefs") { return Data(#"{"permissionLevel":"public"}"#.utf8) }
                return Data(("[" + Array(repeating: card, count: 1_000).joined(separator: ",") + "]").utf8)
            }
            XCTFail("Expected the direct connection to reject a potentially partial page")
        } catch let problem as TrelloCalendar.Problem {
            XCTAssertEqual(problem, .boardTooLarge)
        }
    }

    func testUnfoldsDatedCardsAndExcludesCancelledEventsAndAlarms() throws {
        let sample = """
        BEGIN:VCALENDAR
        BEGIN:VEVENT
        UID:one
        SUMMARY:Plan a field
         trip
        DTSTART;VALUE=DATE:20261124
        BEGIN:VALARM
        SUMMARY:Reminder
        END:VALARM
        END:VEVENT
        BEGIN:VEVENT
        UID:two
        SUMMARY:Cancelled
        DTSTART:20261124T193000Z
        STATUS:CANCELLED
        END:VEVENT
        END:VCALENDAR
        """
        let cards = try TrelloCalendar.parse(Data(sample.utf8))
        XCTAssertEqual(cards.map(\.title), ["Plan a fieldtrip"])
        XCTAssertEqual(cards.first?.allDay, true)
        XCTAssertThrowsError(try TrelloCalendar.parse(Data("<html>Sign in</html>".utf8)))
    }

}
