import Foundation

public struct DaybookPlan: Identifiable, Hashable {
    public let id: String
    public let name: String
    public let minutes: Int
    public var label: String { id == "omad" ? "One meal" : name }
    public static let builtIns = [
        Self(id: "13_11", name: "13:11", minutes: 780), Self(id: "16_8", name: "16:8", minutes: 960),
        Self(id: "18_6", name: "18:6", minutes: 1080), Self(id: "20_4", name: "20:4", minutes: 1200),
        Self(id: "omad", name: "OMAD", minutes: 1380), Self(id: "24h", name: "24h", minutes: 1440)
    ]
    public static func custom(_ minutes: Int) -> Self { Self(id: "custom", name: "Custom", minutes: minutes) }
}

public extension DaybookSettings {
    var plan: DaybookPlan {
        DaybookPlan.builtIns.first { $0.id == defaultPlanId } ?? .custom(customFastingMinutes)
    }
    func displayWeight(_ kg: Double) -> Double { weightUnit == "kg" ? kg : kg * 2.2046226218487757 }
    func kilograms(_ displayWeight: Double) -> Double { weightUnit == "kg" ? displayWeight : displayWeight / 2.2046226218487757 }
}

public extension DaybookJournal {
    var activeFast: DaybookFast? { sessions.first { $0.endEpochMillis == nil } }

    mutating func choosePlan(_ plan: DaybookPlan) throws {
        guard (30...10080).contains(plan.minutes) else { throw DaybookError("Choose a target between 30 minutes and 7 days.") }
        settings.defaultPlanId = plan.id
        if plan.id == "custom" { settings.customFastingMinutes = plan.minutes }
        if let index = sessions.firstIndex(where: { $0.endEpochMillis == nil }) {
            sessions[index].planId = plan.id
            sessions[index].planName = plan.name
            sessions[index].targetSeconds = Int64(plan.minutes * 60)
            sessions[index].updatedEpochMillis = DaybookDate.millis()
        }
    }

    mutating func startFast(at now: Date = Date()) throws {
        var fast = DaybookFast()
        fast.planId = settings.plan.id
        fast.planName = settings.plan.name
        fast.targetSeconds = Int64(settings.plan.minutes * 60)
        fast.startEpochMillis = DaybookDate.millis(now)
        fast.createdEpochMillis = fast.startEpochMillis
        try saveFast(fast, at: now)
    }

    /// Returns the original running fast so ending it can be undone, including fasts under ten hours.
    @discardableResult mutating func endFast(at now: Date = Date()) throws -> DaybookFast {
        guard let active = activeFast else { throw DaybookError("There’s no fast in progress.") }
        let end = DaybookDate.millis(now)
        guard end >= active.startEpochMillis else { throw DaybookError("Check the start time.") }
        if end - active.startEpochMillis < 36_000_000 {
            sessions.removeAll { $0.startEpochMillis == active.startEpochMillis }
        } else {
            var fast = active
            fast.endEpochMillis = end
            try saveFast(fast, replacing: active.startEpochMillis, at: now)
        }
        return active
    }

    mutating func saveFast(_ proposed: DaybookFast, replacing start: Int64? = nil, at now: Date = Date()) throws {
        var fast = proposed
        let timestamp = DaybookDate.millis(now)
        guard !fast.planName.isEmpty, (1800...604800).contains(fast.targetSeconds) else {
            throw DaybookError("Choose a plan between 30 minutes and 7 days.")
        }
        guard fast.startEpochMillis > 0, fast.startEpochMillis <= timestamp else { throw DaybookError("Choose a start time in the past.") }
        if let end = fast.endEpochMillis {
            guard end <= timestamp + 60_000 else { throw DaybookError("The end time is in the future.") }
            guard end - fast.startEpochMillis >= 36_000_000 else { throw DaybookError("Fasts under 10 hours aren’t saved. Check the times.") }
        }
        guard !sessions.contains(where: {
            $0.startEpochMillis != start && $0.startEpochMillis < (fast.endEpochMillis ?? .max) && ($0.endEpochMillis ?? .max) > fast.startEpochMillis
        }) else { throw DaybookError("These times overlap another fast.") }
        if fast.createdEpochMillis == 0 { fast.createdEpochMillis = timestamp }
        fast.updatedEpochMillis = timestamp
        sessions.removeAll { $0.startEpochMillis == start }
        sessions.append(fast)
    }

    mutating func saveWeight(_ kg: Double, recorded: Date, replacing: DaybookWeight? = nil) throws {
        guard (20...500).contains(kg) else { throw DaybookError("Enter a weight between 20 and 500 kg, or the equivalent in pounds.") }
        var weight = DaybookWeight()
        weight.weightKg = kg
        weight.recordedEpochMillis = DaybookDate.millis(recorded)
        weight.createdEpochMillis = replacing?.createdEpochMillis ?? DaybookDate.millis()
        if let replacing { weights.removeAll { $0 == replacing } }
        weights.append(weight)
    }

    func newEntry(now: Date = Date()) -> DaybookEntry {
        let yesterday = DaybookDate.calendar.date(byAdding: .day, value: -1, to: now)!
        let previous = DaybookDate.key(yesterday)
        let backdate = DaybookDate.minute(now) < 180 && !mood.entries.contains { $0.date == previous }
        var entry = DaybookEntry()
        entry.uid = DaybookID.new()
        entry.date = backdate ? previous : DaybookDate.key(now)
        entry.minuteOfDay = backdate ? 1439 : DaybookDate.minute(now)
        return entry
    }

    mutating func saveEntry(_ proposed: DaybookEntry, now: Date = Date()) throws {
        var entry = proposed
        guard let date = DaybookDate.date(entry.date, minute: entry.minuteOfDay), date <= now else { throw DaybookError("Choose a date and time up to now.") }
        guard mood.moods.contains(where: { $0.uid == entry.moodUid }) else { throw DaybookError("Choose a mood.") }
        guard entry.noteTitle.count <= 200, entry.noteHtml.count <= 200_000 else { throw DaybookError("Use a title up to 200 characters and a note up to 200,000 characters.") }
        guard Set(entry.activityUids).isSubset(of: Set(mood.activities.map(\.uid))),
              entry.scaleValues.allSatisfy({ uid, value in mood.scales.first { $0.uid == uid }?.range?.contains(value) == true }) else {
            throw DaybookError("An activity or scale has changed. Review the entry.")
        }
        if entry.createdEpochMillis == 0 { entry.createdEpochMillis = DaybookDate.millis(now) }
        entry.updatedEpochMillis = DaybookDate.millis(now)
        mood.entries.removeAll { $0.uid == entry.uid }
        mood.entries.append(entry)
        settings.moodEnabled = true
    }

    func goalName(_ goal: DaybookGoal) -> String {
        goal.name.isEmpty ? mood.activities.first { $0.uid == goal.activityUid }?.name ?? "Activity" : goal.name
    }

    mutating func saveGoal(_ proposed: DaybookGoal) throws {
        var goal = proposed
        guard mood.activities.contains(where: { $0.uid == goal.activityUid }), goal.isValid else { throw DaybookError("Choose an activity, repeat schedule and valid dates.") }
        guard !mood.goals.contains(where: {
            $0.uid != goal.uid && $0.activityUid == goal.activityUid && !$0.archived && !goal.archived &&
            $0.startDate <= (goal.endDate ?? "9999") && goal.startDate <= ($0.endDate ?? "9999")
        }) else { throw DaybookError("This activity already has a goal during that period.") }
        if goal.createdEpochMillis == 0 { goal.createdEpochMillis = DaybookDate.millis() }
        goal.updatedEpochMillis = DaybookDate.millis()
        mood.goals.removeAll { $0.uid == goal.uid }
        mood.goals.append(goal)
    }
}

public extension DaybookGoal {
    var isValid: Bool {
        guard DaybookDate.date(startDate) != nil, endDate.map({ DaybookDate.date($0) != nil && $0 >= startDate }) ?? true,
              note.count <= 500 else { return false }
        switch `repeat` {
        case "daily": return !weekdays.isEmpty && Set(weekdays).isSubset(of: Set(DaybookDate.weekdays))
        case "weekly": return (1...6).contains(times)
        case "monthly": return (1...31).contains(times)
        default: return false
        }
    }
    func scheduled(on date: Date) -> Bool {
        let weekday = DaybookDate.weekdays[(DaybookDate.calendar.component(.weekday, from: date) + 5) % 7]
        return self.repeat != "daily" || weekdays.isEmpty || weekdays.contains(weekday)
    }
}

public struct DaybookGoalPeriod: Identifiable {
    public let id: Date
    public let done: Int
    public let needed: Int
    public let finished: Bool
    public var met: Bool { done >= needed }
}

public extension DaybookJournal {
    func periods(for goal: DaybookGoal, today: Date = Date()) -> [DaybookGoalPeriod] {
        let calendar = DaybookDate.calendar
        guard let start = DaybookDate.date(goal.startDate) else { return [] }
        let days = Set(mood.entries.filter { $0.activityUids.contains(goal.activityUid) }.map(\.date))
        let nextGoal = mood.goals.filter { $0.activityUid == goal.activityUid && $0.startDate > goal.startDate }.map(\.startDate).min()
        let lastDone = days.filter { $0 >= goal.startDate && (nextGoal == nil || $0 < nextGoal!) }.max()
        let stopKey = goal.endDate ?? (goal.archived ? lastDone ?? goal.startDate : nil)
        let stop = stopKey.flatMap { DaybookDate.date($0) }
        let last = min(today, stop ?? today)
        let unit: Calendar.Component = goal.repeat == "monthly" ? .month : .weekOfYear
        guard var period = calendar.dateInterval(of: unit, for: start)?.start else { return [] }
        var results: [DaybookGoalPeriod] = []
        while period <= last {
            guard let next = calendar.date(byAdding: unit, value: 1, to: period), next > period else { break }
            var day = max(start, period)
            var needed = 0, done = 0
            while day < next && (stop == nil || day <= stop!) {
                if goal.scheduled(on: day) {
                    needed += 1
                    if days.contains(DaybookDate.key(day)) { done += 1 }
                }
                day = calendar.date(byAdding: .day, value: 1, to: day)!
            }
            if goal.repeat != "daily" { needed = min(goal.times, needed) }
            let end = calendar.date(byAdding: .day, value: -1, to: next)!
            if needed > 0 {
                results.append(DaybookGoalPeriod(id: period, done: done, needed: needed, finished: next <= today && (stop == nil || stop! >= end)))
            }
            period = next
        }
        return results
    }

    func fastsCSV() -> Data {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        func quote(_ value: String) -> String {
            guard value.contains(where: { ",\"\r\n".contains($0) }) else { return value }
            return "\"" + value.replacingOccurrences(of: "\"", with: "\"\"") + "\""
        }
        var lines = ["id,plan_id,plan_name,target_seconds,start_iso,end_iso,duration_seconds"]
        for (i, fast) in sessions.sorted(by: { $0.startEpochMillis < $1.startEpochMillis }).enumerated() {
            let end = fast.endEpochMillis.map { formatter.string(from: DaybookDate.instant($0)) } ?? ""
            let duration = fast.endEpochMillis.map { String(($0 - fast.startEpochMillis) / 1000) } ?? ""
            let fields = [String(i + 1), fast.planId, fast.planName, String(fast.targetSeconds),
                          formatter.string(from: DaybookDate.instant(fast.startEpochMillis)), end, duration]
            lines.append(fields.map(quote).joined(separator: ","))
        }
        return Data((lines.joined(separator: "\n") + "\n").utf8)
    }
}
