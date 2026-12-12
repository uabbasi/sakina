import Foundation

/// A study slot is time to start an assignment, never an estimate of time to finish it.
public struct CanvasStudy {
    public let due: CanvasAssignment?
    public let step: RhythmStep?
    public let nextClass: RhythmEvent?
    public let reading: CanvasAssignment?

    public init(course: CanvasCourse, assignments: [CanvasAssignment], now: Date,
                events: [RhythmEvent], calendarCovered: Bool, calendar: Calendar = .current) {
        let pending = Self.upcoming(assignments, now: now, calendar: calendar)
        due = pending.first { $0.dueAt != nil }
        let tasks = pending.map {
            RhythmTask(id: String($0.id), title: $0.name, due: $0.dueAt, source: course.name, allDay: $0.allDay)
        }
        let day = DailyRhythm.make(now: now, events: events, tasks: tasks, calendarCovered: calendarCovered, calendar: calendar)
        step = day.step
        func words(_ text: String) -> [String] {
            text.lowercased().split(whereSeparator: { !$0.isLetter && !$0.isNumber })
                .flatMap { token -> [String] in
                    var pieces: [String] = []
                    for character in token {
                        if let last = pieces.last?.last, last.isNumber == character.isNumber {
                            pieces[pieces.count - 1].append(character)
                        } else { pieces.append(String(character)) }
                    }
                    return pieces
                }
        }
        let courseWords = words(course.name)
        let upcomingEvents = events.filter { $0.start >= now && calendar.isDate($0.start, inSameDayAs: now) && $0.busy && !$0.allDay }
        nextClass = calendarCovered ? upcomingEvents.sorted { $0.start < $1.start }.first { event in
            let title = words(event.title)
            guard !courseWords.isEmpty else { return false }
            if title == courseWords { return true }
            guard courseWords.count >= 2, title.count >= courseWords.count else { return false }
            return (0...(title.count - courseWords.count)).contains {
                title[$0..<($0 + courseWords.count)].elementsEqual(courseWords)
            }
        } : nil
        if let nextClass {
            let limit = calendar.date(byAdding: .day, value: 1, to: nextClass.start) ?? nextClass.start
            reading = pending.first {
                guard let date = $0.dueAt, date <= limit else { return false }
                return !Set(words($0.name)).isDisjoint(with: ["read", "reading", "chapter", "chapters"])
            }
        } else { reading = nil }
    }

    public static func upcoming(_ assignments: [CanvasAssignment], now: Date, calendar: Calendar = .current) -> [CanvasAssignment] {
        func deadline(_ item: CanvasAssignment) -> Date {
            guard let date = item.dueAt else { return .distantFuture }
            return item.allDay ? (calendar.dateInterval(of: .day, for: date)?.end ?? date) : date
        }
        return assignments.filter { item in
            guard let date = item.dueAt else { return true }
            return item.allDay ? date >= calendar.startOfDay(for: now) : date >= now
        }.sorted { (deadline($0), $0.id) < (deadline($1), $1.id) }
    }
}
