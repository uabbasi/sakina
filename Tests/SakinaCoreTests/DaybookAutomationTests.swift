import XCTest
@testable import SakinaCore

final class DaybookAutomationTests: XCTestCase {
    func testFastingConsentOmitsEveryMoodDefinitionAndPreference() throws {
        var book = DaybookJournal.fresh
        let day = DaybookDate.date("2025-03-04", minute: 600)!
        try book.saveWeight(75, recorded: day)
        var entry = book.newEntry(now: day)
        entry.moodUid = "mood-5"; entry.noteHtml = "SYNTHETIC PRIVATE NOTE"
        try book.saveEntry(entry, now: day)
        book.settings.goalsHiddenFromToday = ["synthetic-goal-id"]
        book.settings.daylioExportDate = "2025-03-04"
        let grant = DaybookBackupPermission(origin: "https://sample.example.ts.net", login: "user@example.test", includeMood: false, install: UUID())
        let bytes = try XCTUnwrap(grant.payload(from: book, at: day))
        let root = try XCTUnwrap(JSONSerialization.jsonObject(with: bytes) as? [String: Any])
        let settings = try XCTUnwrap(root["settings"] as? [String: Any])
        XCTAssertNil(root["mood"])
        XCTAssertEqual(root["schemaVersion"] as? Int, 3)
        for key in ["moodEnabled", "moodPalette", "daylioExportDate", "goalsHiddenFromToday"] { XCTAssertNil(settings[key]) }
        XCTAssertFalse(String(decoding: bytes, as: UTF8.self).contains("SYNTHETIC PRIVATE NOTE"))
        XCTAssertEqual(try DaybookJournal.readBackup(bytes).journal.weights, book.weights)
        let full = DaybookBackupPermission(origin: grant.origin, login: grant.login, includeMood: true, install: UUID())
        XCTAssertEqual(try DaybookJournal.readBackup(XCTUnwrap(full.payload(from: book, at: day))).journal.mood.entries, [book.mood.entries[0]])
        book.weights.removeAll()
        XCTAssertNil(try grant.payload(from: book, at: day))
        XCTAssertNotNil(try full.payload(from: book, at: day))
        XCTAssertNil(try full.payload(from: .fresh, at: day))
    }

    func testDailyBackupCatchupAndRetrySpacing() {
        let date = Date(timeIntervalSince1970: 90_000)
        XCTAssertTrue(DaybookBackupPermission.isDue(now: date, lastSuccess: nil, lastAttempt: nil))
        XCTAssertFalse(DaybookBackupPermission.isDue(now: date, lastSuccess: date.addingTimeInterval(-86_399), lastAttempt: nil))
        XCTAssertFalse(DaybookBackupPermission.isDue(now: date, lastSuccess: nil, lastAttempt: date.addingTimeInterval(-899)))
        XCTAssertTrue(DaybookBackupPermission.isDue(now: date, lastSuccess: date.addingTimeInterval(-86_400), lastAttempt: date.addingTimeInterval(-900)))
    }

    func testNotificationActionsValidateScheduleAndLocalState() throws {
        var book = DaybookJournal.fresh
        book.settings.scheduleSet = true
        let start = DaybookDate.date("2025-03-03", minute: 1200)!
        func valid(skip: String? = nil, weekday: String = "MONDAY", minute: Int = 1200, now: Date? = nil) -> Bool {
            book.acceptsReminder(delivered: start, weekday: weekday, startMinute: minute, skippedDay: skip, now: now ?? start.addingTimeInterval(10))
        }
        XCTAssertTrue(valid())
        XCTAssertFalse(valid(skip: "2025-03-03"))
        XCTAssertFalse(valid(weekday: "TUESDAY"))
        XCTAssertFalse(valid(minute: 1100))
        XCTAssertFalse(valid(now: start.addingTimeInterval(86400)))
        book.settings.nudgeBegin = false
        XCTAssertFalse(valid())
        book.settings.nudgeBegin = true
        try book.startFast(at: start)
        XCTAssertFalse(valid())
    }

    func testNoteRenderingAndBytePreservation() {
        let html = #"<p><b>Hello <i>both</i></b></p><ol><li>A &amp; B</li><li><u>🌙</u> &#x1f334;</li></ol><a href="https://example.invalid">words</a><img src="https://example.invalid/image">"#
        let note = DaybookNote(html: html)
        XCTAssertEqual(note.text, "Hello both\n1. A & B\n2. 🌙 🌴\nwords")
        XCTAssertTrue(note.formatted)
        XCTAssertTrue(note.spans.contains { $0.text == "both" && $0.style == [.bold, .italic] })
        XCTAssertTrue(note.spans.contains { $0.text == "🌙" && $0.style == .underline })
        XCTAssertEqual(DaybookNote.storing(note.text, original: html), html)
        XCTAssertEqual(DaybookNote.storing("Fresh <note>\nLine", original: html), "Fresh &lt;note&gt;<br>Line")
    }
}
