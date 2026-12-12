import Foundation

public struct RhythmEvent: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let start: Date
    public let end: Date?
    public let source: String
    public let allDay: Bool
    public let busy: Bool

    public init(id: String, title: String, start: Date, end: Date?, source: String,
                allDay: Bool = false, busy: Bool = true) {
        self.id = id
        self.title = title
        self.start = start
        self.end = end
        self.source = source
        self.allDay = allDay
        self.busy = busy
    }
}

public struct RhythmTask: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let due: Date?
    public let source: String
    public let allDay: Bool

    public init(id: String, title: String, due: Date?, source: String, allDay: Bool = false) {
        self.id = id
        self.title = title
        self.due = due
        self.source = source
        self.allDay = allDay
    }

    public static func vault(_ task: VaultTask, now _: Date, calendar: Calendar = .current) -> Self {
        // Recognize explicit deadlines only. A date in the task's subject may mean something else.
        let title = task.title
        let pattern = #"(?i)(?:\bdue\b(?:\s+on)?\s*:?\s*|📅\s*)[0-9]{4}-[0-9]{2}-[0-9]{2}(?![\w-]|\s+(?:at\b|noon\b|midnight\b|[0-9]{1,2}(?::|\s*[ap]m\b)))"#
        var due: Date?
        var label = title
        if let range = title.range(of: pattern, options: .regularExpression) {
            let parts = title[range].suffix(10).split(separator: "-").compactMap { Int($0) }
            var gregorian = Calendar(identifier: .gregorian)
            gregorian.timeZone = calendar.timeZone
            let values = DateComponents(year: parts[0], month: parts[1], day: parts[2])
            if let candidate = gregorian.date(from: values),
               gregorian.dateComponents([.year, .month, .day], from: candidate) == values {
                due = candidate
                let remaining = title.replacingCharacters(in: range, with: "")
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                if !remaining.isEmpty { label = remaining }
            }
        }
        return Self(id: task.id.uuidString, title: label, due: due, source: "Sakina Tasks.md", allDay: due != nil)
    }
}

public struct RhythmStep: Equatable, Sendable {
    public let task: RhythmTask
    public let start: Date
    public let end: Date
    public let reason: String
    public let boundary: RhythmEvent?

    public init(task: RhythmTask, start: Date, end: Date, reason: String, boundary: RhythmEvent?) {
        self.task = task
        self.start = start
        self.end = end
        self.reason = reason
        self.boundary = boundary
    }
}

public struct DailyRhythm: Equatable, Sendable {
    public static let defaultBriefMinute = 7 * 60 + 30

    public let next: RhythmEvent?
    public let dueToday: [RhythmTask]
    public let ahead: RhythmTask?
    public let step: RhythmStep?

    public init(next: RhythmEvent?, dueToday: [RhythmTask], ahead: RhythmTask?, step: RhythmStep?) {
        self.next = next
        self.dueToday = dueToday
        self.ahead = ahead
        self.step = step
    }

    public static func make(now: Date, events: [RhythmEvent], tasks: [RhythmTask],
                            calendarCovered: Bool, calendar: Calendar = .current) -> Self {
        let day = calendar.dateInterval(of: .day, for: now)!
        let dated = tasks.compactMap { task -> (task: RhythmTask, due: Date, deadline: Date)? in
            guard let due = task.due else { return nil }
            return (task, due, task.allDay ? calendar.dateInterval(of: .day, for: due)!.end : due)
        }.sorted { ($0.deadline, $0.task.source, $0.task.id) < ($1.deadline, $1.task.source, $1.task.id) }
        let today = dated.filter { calendar.isDate($0.due, inSameDayAs: now) }.map(\.task)
        let horizon = calendar.date(byAdding: .day, value: 7, to: day.end)!
        let undated = tasks.first { $0.due == nil }
        let ahead = dated.first { $0.due >= day.end && $0.due < horizon }?.task ?? undated
        let ordered = events.sorted { ($0.start, $0.source, $0.id) < ($1.start, $1.source, $1.id) }
        let next = ordered.first { $0.busy && !$0.allDay && $0.start >= now && $0.start < day.end }
        var step: RhythmStep?
        if calendarCovered, !tasks.isEmpty {
            let morning = calendar.date(bySettingHour: 9, minute: 0, second: 0, of: now)!
            let limit = calendar.date(bySettingHour: 17, minute: 0, second: 0, of: now)!
            // Use a whole-minute start so the displayed block always contains the promised time.
            var start = max(morning, Date(timeIntervalSince1970: ceil(now.timeIntervalSince1970 / 60) * 60))
            let duration: TimeInterval = 15 * 60
            var boundary: RhythmEvent?
            for event in ordered where event.busy && event.start <= limit {
                let end = event.end.flatMap { $0 > event.start ? $0 : nil } ?? day.end
                guard end > start else { continue }
                if event.start.timeIntervalSince(start) >= duration {
                    boundary = event
                    break
                }
                start = max(start, Date(timeIntervalSince1970: ceil(end.timeIntervalSince1970 / 60) * 60))
            }
            let end = start.addingTimeInterval(duration)
            let item = dated.first { $0.deadline >= end && $0.due < horizon }
            if end <= limit, let task = item?.task ?? undated {
                let due = item?.deadline ?? limit
                if let event = boundary, event.start > due { boundary = nil }
                let freeUntil = min(boundary?.start ?? limit, due)
                let remaining = Duration.seconds(Int(freeUntil.timeIntervalSince(start) / 60) * 60)
                    .formatted(.units(allowed: [.hours, .minutes], width: .wide))
                let before = boundary?.title ?? (due < limit ? "the task is due" : "the 9 AM–5 PM planning window ends")
                let suggestion = task.due == nil ? "This task has no due date. Try a 15-minute start."
                                                 : "Use 15 minutes to get started."
                let reason = "Your calendar has " + remaining + " open before " + before + ". " + suggestion
                step = RhythmStep(task: task, start: start, end: end, reason: reason, boundary: boundary)
            }
        }
        return Self(next: next, dueToday: today, ahead: ahead, step: step)
    }

    public static func example(now: Date, calendar: Calendar = .current)
        -> (now: Date, events: [RhythmEvent], tasks: [RhythmTask], notes: [Passage]) {
        func at(_ hour: Int) -> Date {
            calendar.date(bySettingHour: hour, minute: 0, second: 0, of: now)!
        }
        let task = RhythmTask(id: "print-handouts", title: "Print the Harbor workshop handouts",
                              due: at(10), source: "Example task list")
        let followUp = RhythmTask(id: "send-recap", title: "Send the Harbor workshop recap",
                                  due: calendar.date(byAdding: .day, value: 1, to: at(16)), source: "Example task list")
        let event = RhythmEvent(id: "harbor-workshop", title: "Harbor workshop", start: at(10), end: at(11),
                                source: "Example calendar")
        let note = Passage(url: URL(string: "sakina-example://notes/harbor-workshop")!, title: "Harbor workshop notes",
                           text: "We agreed to print twelve handouts. Each table will mark a route on its map before we compare routes.\n\nOpen question: Who will lead the first exercise?")
        let morning = calendar.date(bySettingHour: 9, minute: 35, second: 0, of: now)!
        return (morning, [event], [task, followUp], [note])
    }
}
