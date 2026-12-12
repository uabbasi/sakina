import Foundation

public struct DaybookBackupPermission: Codable, Equatable, Sendable {
    public let origin: String
    public let login: String
    public let includeMood: Bool
    public let install: UUID

    public init(origin: String, login: String, includeMood: Bool, install: UUID) {
        self.origin = origin
        self.login = login
        self.includeMood = includeMood
        self.install = install
    }

    public func payload(from journal: DaybookJournal, at date: Date) throws -> Data? {
        guard !journal.sessions.isEmpty || !journal.weights.isEmpty || (includeMood && !journal.mood.entries.isEmpty) else { return nil }
        if includeMood { return try journal.backup(at: date) }

        // A v3 fasting-only envelope has no mood object or mood preference keys. Even
        // activity and goal identifiers and the date of a Daylio import stay private.
        var fasting = DaybookJournal()
        fasting.settings = journal.settings
        fasting.sessions = journal.sessions
        fasting.weights = journal.weights
        var object = try JSONSerialization.jsonObject(with: fasting.backup(at: date)) as! [String: Any]
        object["schemaVersion"] = 3
        object.removeValue(forKey: "mood")
        let fastingKeys: Set<String> = ["defaultPlanId", "customFastingMinutes", "weightUnit", "targetWeightKg",
                                       "fastStartMinute", "fastDays", "nudgeLastMeal", "nudgeBegin", "nudgeGoal", "scheduleSet"]
        object["settings"] = (object["settings"] as? [String: Any])?.filter { fastingKeys.contains($0.key) }
        return try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys, .withoutEscapingSlashes])
    }

    public static func isDue(now: Date, lastSuccess: Date?, lastAttempt: Date?) -> Bool {
        if let lastSuccess, now >= lastSuccess, now.timeIntervalSince(lastSuccess) < 86_400 { return false }
        if let lastAttempt, now >= lastAttempt, now.timeIntervalSince(lastAttempt) < 900 { return false }
        return true
    }
}

public enum DaybookReminderAction: String { case start = "Daybook.start", skip = "Daybook.skip" }

public extension DaybookJournal {
    /// A delivered reminder may outlive its schedule or a newer fast. Only a matching
    /// begin reminder can change the journal or skip its scheduled day.
    func acceptsReminder(delivered: Date, weekday: String, startMinute: Int, skippedDay: String?, now: Date) -> Bool {
        let cal = DaybookDate.calendar
        let scheduledDay = DaybookDate.key(delivered)
        guard settings.scheduleSet, settings.nudgeBegin, settings.fastDays.contains(weekday),
              DaybookDate.weekdays[(cal.component(.weekday, from: delivered) + 5) % 7] == weekday,
              settings.fastStartMinute == startMinute, scheduledDay != skippedDay, activeFast == nil,
              let expected = DaybookDate.date(scheduledDay, minute: startMinute), now >= expected,
              now.timeIntervalSince(expected) < 12 * 3600 else { return false }
        let expectedMillis = DaybookDate.millis(expected)
        return !sessions.contains { $0.startEpochMillis >= expectedMillis || ($0.endEpochMillis ?? 0) >= expectedMillis }
    }
}
