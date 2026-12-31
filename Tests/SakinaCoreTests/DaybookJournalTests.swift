import XCTest
@testable import SakinaCore

final class DaybookJournalTests: XCTestCase {
    func testLegacyBackupKeepsShortFastsAndRestoresDefaultSettings() throws {
        let file = Data(#"{"schemaVersion":3,"exportedAtEpochMillis":1000,"sessions":[{"planId":"16_8","planName":"16:8","targetSeconds":57600,"startEpochMillis":1000,"endEpochMillis":2000,"createdEpochMillis":1000,"updatedEpochMillis":2000}],"weights":[{"weightKg":75,"recordedEpochMillis":1000,"createdEpochMillis":1000},{"weightKg":5,"recordedEpochMillis":1000,"createdEpochMillis":1000}]}"#.utf8)
        let imported = try DaybookJournal.readBackup(file)
        XCTAssertEqual(imported.skipped, 1)
        XCTAssertEqual(imported.journal.settings.weightUnit, "lb")
        let merged = try DaybookJournal.fresh.merging(imported.journal)
        XCTAssertEqual(merged.sessions.count, 1)
        XCTAssertEqual(merged.weights.count, 1)
        XCTAssertEqual(merged.mood.moods.count, 5)
        XCTAssertEqual(try merged.merging(imported.journal), merged)
        XCTAssertEqual(try DaybookJournal.readBackup(merged.backup()).journal.sessions, merged.sessions)
    }

    func testAFastWithAnImpossibleTimeIsSkipped() throws {
        let file = Data(#"{"schemaVersion":3,"exportedAtEpochMillis":1000,"sessions":[{"planId":"16_8","planName":"16:8","targetSeconds":57600,"startEpochMillis":9223372036854775000,"createdEpochMillis":1000,"updatedEpochMillis":2000}],"weights":[{"weightKg":75,"recordedEpochMillis":1000,"createdEpochMillis":1000}]}"#.utf8)
        let imported = try DaybookJournal.readBackup(file)
        XCTAssertEqual(imported.skipped, 1)
        XCTAssertTrue(imported.journal.sessions.isEmpty)
    }

    func testFutureAndWhollyUnreadableImportsFail() {
        for s in [#"{"schemaVersion":5,"exportedAtEpochMillis":1}"#, #"{"schemaVersion":4,"exportedAtEpochMillis":1,"weights":[{}]}"#, "{}"] {
            XCTAssertThrowsError(try DaybookJournal.readBackup(Data(s.utf8)))
        }
    }

    func testTimerCrossesRelaunchAndUndoRestoresShortFast() throws {
        let now = DaybookDate.date("2025-01-01")!
        var book = DaybookJournal.fresh
        try book.startFast(at: now)
        XCTAssertThrowsError(try book.startFast(at: now.addingTimeInterval(1)))
        book = try DaybookJournal.readBackup(book.backup()).journal
        let running = try book.endFast(at: now.addingTimeInterval(9 * 3600))
        XCTAssertTrue(book.sessions.isEmpty)
        try book.saveFast(running, at: now.addingTimeInterval(9 * 3600))
        try book.endFast(at: now.addingTimeInterval(10 * 3600))
        XCTAssertNil(book.activeFast)
        XCTAssertEqual(book.sessions.count, 1)
    }

    func testMergePrefersShorterFastAndLocallyEditedMood() throws {
        let start = DaybookDate.date("2025-01-01")!
        var book = DaybookJournal.fresh
        try book.startFast(at: start)
        var other = book
        try other.endFast(at: start.addingTimeInterval(12 * 3600))
        book.mood.moods[0].name = "great"
        book.mood.moods[0].updatedEpochMillis = 9
        other.mood.moods[0].name = "excellent"
        other.mood.moods[0].updatedEpochMillis = 8
        let merged = try book.merging(other, now: start.addingTimeInterval(24 * 3600))
        XCTAssertNil(merged.activeFast)
        XCTAssertEqual(merged.sessions, other.sessions)
        XCTAssertEqual(merged.mood.moods.first?.name, "great")
    }

    func testDaylioCSVUsesStableIDsAndRetainsMultilineNotesAndScales() throws {
        let csv = """
        full_date,time,mood,activities,scales,note_title,note
        2025-03-04,9:00 PM,good,Outside | Read,Energy: High 3/3 | Water: 3/8 cups,Evening,"one,
        two"
        2025-03-04,09:00,meh,Read,,,
        """
        var book = DaybookJournal.fresh
        let imported = try book.readDaylioCSV(Data(csv.utf8), importedAt: DaybookDate.date("2025-04-01")!)
        XCTAssertEqual(imported.skipped, 0)
        let e = try XCTUnwrap(imported.journal.mood.entries.last)
        XCTAssertEqual(e.uid, DaybookID.stable("entry", "2025-03-04:1"))
        XCTAssertEqual(e.noteHtml, "one,\ntwo")
        XCTAssertEqual(e.scaleValues.count, 2)
        book = try book.merging(imported.journal)
        var edited = e
        edited.noteTitle = "Local edit"
        try book.saveEntry(edited)
        let later = try book.readDaylioCSV(Data(csv.utf8), importedAt: Date().addingTimeInterval(100))
        book = try book.merging(later.journal)
        XCTAssertEqual(book.mood.entries.count, 2)
        XCTAssertEqual(book.mood.entries.first { $0.uid == e.uid }?.noteTitle, "Local edit")
    }

    func testCompressedDaylioCompanionRestoresFavoritesCustomMoodGroupsAndGoals() throws {
        // A synthetic deflated backup.daylio member containing one chess activity, a
        // weekly goal, the custom mood Calm and a favorite at 09:00 on March 4.
        let archive = try XCTUnwrap(Data(base64Encoded: "UEsDBBQAAAAIAAAAIQD4E7bUMwEAAOgBAAANAAAAYmFja3VwLmRheWxpb21QT2+CMBT/StRmW3rwgDCkzcCIAUpvlIpUKZqgaPn0a4FkW7JDD32/v+8dNTkLGjt8BWK+QpdK43cc3D+wikEFk4Fn6FHkoMXn6wlf4oZvHfnluZLnaGAB6iqFQBWgG/OMzieIHp4n3CUNAwsWRnInN/yoycL57LFHfnm+2pKaLJXKOnMs5hS5GC2Ww16W+d7o3XHKVMGdHYyHR/xym42mq+XfTA+rqRkkg6Cu5b8Wr46vgv5np/ZCoelm/35kcc3opi1oUouwfU7ePv47V0Ev8tR6atuhgMTOW5PZiHkfGI0pjMfiGfmueZv5Bippjmn2EKHpR/+9wRvLA233jM6ujicNGHiXXKeZXDymTnvLv3KYTfzdzL3xLnPmzu50h8phjVBIl6af5ZlswCgQ9X69/gZQSwECFAMUAAAACAAAACEA+BO21DMBAADoAQAADQAAAAAAAAAAAAAAgAEAAAAAYmFja3VwLmRheWxpb1BLBQYAAAAAAQABADsAAABeAQAAAAA="))
        let csv = Data("full_date,time,mood,activities\n2025-03-04,09:00,Calm,Chess".utf8)
        let initial = DaybookJournal.fresh
        let imported = try initial.readDaylioCSV(csv, archive: archive)
        let book = try imported.applying(to: initial)
        let entry = try XCTUnwrap(book.mood.entries.first)
        XCTAssertTrue(entry.favorite)
        XCTAssertEqual(book.mood.moods.first { $0.uid == entry.moodUid }?.level, 4)
        XCTAssertEqual(book.mood.goals.first?.times, 2)
        let activity = try XCTUnwrap(book.mood.activities.first { $0.uid == entry.activityUids.first })
        XCTAssertEqual(book.mood.groups.first { $0.uid == activity.groupUid }?.name, "Leisure")
    }

    func testDaylioRefreshRequiresCoverageAndProtectsDaybookDays() throws {
        let now = DaybookDate.date("2025-03-20")!
        let first = Data("full_date,time,mood\n2025-03-01,09:00,good\n2025-03-02,09:00,rad".utf8)
        var book = DaybookJournal.fresh
        book = try book.readDaylioCSV(first, importedAt: now).applying(to: book)
        let partial = Data("full_date,time,mood\n2025-03-02,09:00,rad".utf8)
        XCTAssertThrowsError(try book.readDaylioCSV(partial, importedAt: now))
        var local = book.newEntry(now: now)
        local.date = "2025-03-01"
        local.moodUid = "mood-5"
        try book.saveEntry(local, now: now)
        let changed = Data("full_date,time,mood\n2025-03-01,09:00,bad\n2025-03-02,09:00,bad".utf8)
        let updated = try book.readDaylioCSV(changed, importedAt: now.addingTimeInterval(2)).applying(to: book)
        XCTAssertEqual(updated.mood.entries.first { $0.source == "daylio" && $0.date == "2025-03-01" }?.moodUid, "mood-4")
        XCTAssertEqual(updated.mood.entries.first { $0.date == "2025-03-02" }?.moodUid, "mood-2")
    }

    func testOvernightAndGoalDistinctDays() throws {
        let now = DaybookDate.date("2025-03-04", minute: 60)!
        var book = DaybookJournal.fresh
        var e = book.newEntry(now: now)
        XCTAssertEqual(e.date, "2025-03-03")
        XCTAssertEqual(e.minuteOfDay, 1439)
        e.moodUid = "mood-4"
        e.activityUids = [book.mood.activities[0].uid]
        try book.saveEntry(e, now: now)
        XCTAssertEqual(book.newEntry(now: now).date, "2025-03-04")
        e.uid = DaybookID.new()
        try book.saveEntry(e, now: now)
        var goal = DaybookGoal()
        goal.uid = DaybookID.new()
        goal.startDate = "2025-03-03"
        goal.activityUid = e.activityUids[0]
        goal.repeat = "weekly"
        goal.times = 3
        try book.saveGoal(goal)
        let p = try XCTUnwrap(book.periods(for: goal, today: now).first)
        XCTAssertEqual(p.done, 1)
        XCTAssertEqual(p.needed, 3)
        XCTAssertFalse(p.finished)
        XCTAssertFalse(p.met)
        let copy = try DaybookJournal.readBackup(book.backup())
        XCTAssertEqual(copy.journal.mood.entries.count, 2)
        XCTAssertEqual(copy.journal.mood.goals, [book.mood.goals[0]])
    }
}
