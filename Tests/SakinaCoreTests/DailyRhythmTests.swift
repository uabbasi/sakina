import XCTest
@testable import SakinaCore

final class DailyRhythmTests: XCTestCase {
    private let calendar: Calendar = {
        var result = Calendar(identifier: .gregorian)
        result.timeZone = TimeZone(identifier: "America/Los_Angeles")!
        return result
    }()

    private func at(_ hour: Int, _ minute: Int = 0, day: Int = 23) -> Date {
        calendar.date(from: DateComponents(year: 2026, month: 11, day: day, hour: hour, minute: minute))!
    }

    private func event(_ name: String, _ start: Date, _ end: Date?, allDay: Bool = false, busy: Bool = true) -> RhythmEvent {
        RhythmEvent(id: name, title: name, start: start, end: end, source: "Calendar", allDay: allDay, busy: busy)
    }

    private func task(_ name: String, _ due: Date?, allDay: Bool = false) -> RhythmTask {
        RhythmTask(id: name, title: name, due: due, source: "Tasks", allDay: allDay)
    }

    func testPicksFirstUsableGapAcrossOverlapsAndNearestActionableDeadline() throws {
        let early = task("Return library key", at(9, 20))
        let handouts = task("Print handouts", at(11))
        let tomorrow = task("Share recap", at(0, day: 24))
        let call = event("Workshop", at(10, 45), at(11, 15))
        let clash = event("Delivery", at(9), at(10, 15))
        let events = [call, clash, event("Other calendar", at(8), at(9, 35)),
                      event("Availability", at(10, 20), at(12), busy: false)]
        let plan = DailyRhythm.make(now: at(9, 10), events: events,
                                    tasks: [tomorrow, task("Undated", nil), handouts, early], calendarCovered: true,
                                    calendar: calendar)
        XCTAssertEqual(plan.next, call)
        XCTAssertEqual(plan.dueToday, [early, handouts])
        XCTAssertEqual(plan.ahead, tomorrow)
        let step = try XCTUnwrap(plan.step)
        XCTAssertEqual(step.task, handouts)
        XCTAssertEqual(step.start, at(10, 15))
        XCTAssertEqual(step.end, at(10, 30))
        XCTAssertEqual(step.boundary, call)
        XCTAssertTrue(step.reason.contains("30"))
    }

    func testSkipsUnverifiedWindowsAndKeepsDayOnlyDeadlineEligible() {
        let task = task("Due today", at(0), allDay: true)
        func plan(_ events: [RhythmEvent], time: Date? = nil, covered: Bool = true) -> DailyRhythm {
            DailyRhythm.make(now: time ?? at(14), events: events, tasks: [task], calendarCovered: covered, calendar: calendar)
        }
        XCTAssertNil(plan([], covered: false).step)
        XCTAssertNil(plan([event("Busy all day", at(0), at(0, day: 24), allDay: true)]).step)
        XCTAssertNil(plan([event("Unknown duration", at(13), nil)]).step)
        XCTAssertNil(plan([event("Invalid duration", at(13), at(12))]).step)
        XCTAssertNil(plan([], time: at(16, 46)).step)
        XCTAssertEqual(plan([], time: at(16, 45)).step?.end, at(17))
        XCTAssertEqual(plan([event("Holiday", at(0), nil, allDay: true, busy: false)]).step?.task, task)
        let midnight = self.task("Expired at midnight", at(0))
        XCTAssertNil(DailyRhythm.make(now: at(14), events: [], tasks: [midnight], calendarCovered: true,
                                      calendar: calendar).step)
    }

    func testVaultDeadlinesUseExplicitValidLocalDates() {
        func convert(_ title: String) -> RhythmTask {
            RhythmTask.vault(VaultTask(id: UUID(), title: title, completed: false), now: at(12), calendar: calendar)
        }
        for suffix in ["due 2026-11-23", "Due: 2026-11-23", "📅 2026-11-23"] {
            let result = convert("Print handouts " + suffix)
            XCTAssertEqual(result.title, "Print handouts")
            XCTAssertEqual(result.due, at(0))
        }
        for title in ["Review 2026-11-23 minutes", "Fall due 2026-02-30", "See 2026-01-02", "Due tomorrow",
                      "Print by due 2026-11-23 at 4pm"] {
            XCTAssertNil(convert(title).due)
            XCTAssertEqual(convert(title).title, title)
        }
    }

    func testOrdinaryUndatedVaultTaskGetsASuggestedStartOnlyInAVerifiedGap() throws {
        let saved = VaultTask(id: UUID(), title: "Write to the library", completed: false)
        let open = RhythmTask.vault(saved, now: at(9), calendar: calendar)
        let meeting = event("Library committee", at(10), at(11))
        let tasks = [task("Too close to deadline", at(9, 5)), open]
        let plan = DailyRhythm.make(now: at(9), events: [meeting], tasks: tasks, calendarCovered: true, calendar: calendar)
        let step = try XCTUnwrap(plan.step)
        XCTAssertEqual(plan.ahead, open)
        XCTAssertEqual(step.task, open)
        XCTAssertEqual(step.task.source, "Sakina Tasks.md")
        XCTAssertEqual(step.end, at(9, 15))
        XCTAssertEqual(step.boundary, meeting)
        XCTAssertTrue(step.reason.contains("no due date"))
        XCTAssertNil(DailyRhythm.make(now: at(9), events: [meeting], tasks: tasks, calendarCovered: false,
                                      calendar: calendar).step)
    }

    func testExampleExercisesRealPlanAndProvidesOneRelatedSource() throws {
        let example = DailyRhythm.example(now: at(22), calendar: calendar)
        let plan = DailyRhythm.make(now: example.now, events: example.events, tasks: example.tasks,
                                    calendarCovered: true, calendar: calendar)
        let step = try XCTUnwrap(plan.step)
        XCTAssertEqual(step.start, at(9, 35))
        XCTAssertEqual(step.boundary, plan.next)
        XCTAssertTrue(step.reason.contains("25"))
        XCTAssertEqual(plan.dueToday, [step.task])
        XCTAssertNotNil(plan.ahead)
        XCTAssertTrue(example.notes[0].text.contains("Open question"))
        XCTAssertFalse(example.notes[0].url.isFileURL)
    }

    func testPrepUsesExactEventEvidenceInEligibleNotesAndHonorsRevocation() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        func note(_ path: String, _ text: String) throws {
            let url = root.appendingPathComponent(path)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data(text.utf8).write(to: url)
        }
        let question = "Open question: Who will bring the printed handouts?"
        try note("Harbor workshop.md", "Last month we met on a rainy day.\n\n" + question)
        try note("Other.md", "For the Harbor workshop we need extra paper.")
        try note("Typo.md", "Harbor workshp participants asked for extra paper.")
        try note("Code.md", "```text\nFor the Harbor workshop we need secret ink.\n```")
        try note("Hidden.md", "%%For the Harbor workshop we need secret ink.%%")
        for path in ["Private/Harbor workshop.md", "Archive/Harbor workshop.md", "Sakina Tasks.md", "Quotes.md"] {
            try note(path, "Harbor workshop: who will bring the private file?")
        }
        let space = Workspace(root: root, student: false, samples: false)
        let matches = try await space.prepPassages(for: "Weekly Harbor workshop")
        XCTAssertEqual(Set(matches.map(\.title)), ["Harbor workshop", "Other"])
        XCTAssertEqual(matches.first { $0.title == "Harbor workshop" }?.text, question)
        for generic in ["Weekly meeting", "1:1", "Project status update", "Harbor"] {
            let results = try await space.prepPassages(for: generic)
            XCTAssertTrue(results.isEmpty)
        }
        space.revoke()
        do { _ = try await space.prepPassages(for: "Harbor workshop"); XCTFail("Read a disconnected vault") }
        catch WorkspaceError.vaultRequired {}
    }
}
