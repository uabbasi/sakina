import Foundation

public protocol DaybookMoodRow: Identifiable, Codable, Equatable {
    var uid: String { get }
    var updatedEpochMillis: Int64 { get }
}

public extension DaybookMoodRow {
    var id: String { uid }
}

public struct DaybookSettings: Codable, Equatable {
    public var defaultPlanId: String = "16_8"
    public var customFastingMinutes: Int = 960
    public var weightUnit: String = "lb"
    public var targetWeightKg: Double? = nil
    public var fastStartMinute: Int = 1200
    public var fastDays: [String] = DaybookDate.weekdays
    public var nudgeLastMeal: Bool = true
    public var nudgeBegin: Bool = true
    public var nudgeGoal: Bool = true
    public var scheduleSet: Bool = false
    public var moodEnabled: Bool = false
    public var moodPalette: String = "mist"
    public var showGroups: Bool = true
    public var activitySort: String = "yours"
    public var daylioExportDate: String = ""
    public var daylioImportedAt: Int64? = nil
    public var goalsHiddenFromToday: [String] = []
    public var checkInMinute: Int? = nil
    public var checkInDays: [String]? = nil
    public var checkInOn: Bool? = nil

    public init() {}
}

public struct DaybookFast: Codable, Equatable {
    public var planId: String = ""
    public var planName: String = ""
    public var targetSeconds: Int64 = 0
    public var startEpochMillis: Int64 = 0
    public var endEpochMillis: Int64? = nil
    public var createdEpochMillis: Int64 = 0
    public var updatedEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookWeight: Codable, Equatable {
    public var weightKg: Double = 0
    public var recordedEpochMillis: Int64 = 0
    public var createdEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookMood: DaybookMoodRow {
    public var uid: String = ""
    public var name: String = ""
    public var level: Int = 0
    public var icon: String = "face"
    public var isDefault: Bool = false
    public var archived: Bool = false
    public var order: Int = 0
    public var createdEpochMillis: Int64 = 0
    public var updatedEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookGroup: DaybookMoodRow {
    public var uid: String = ""
    public var name: String = ""
    public var expanded: Bool = true
    public var archived: Bool = false
    public var order: Int = 0
    public var createdEpochMillis: Int64 = 0
    public var updatedEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookActivity: DaybookMoodRow {
    public var uid: String = ""
    public var name: String = ""
    public var groupUid: String = ""
    public var icon: String = ""
    public var archived: Bool = false
    public var order: Int = 0
    public var createdEpochMillis: Int64 = 0
    public var updatedEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookScale: DaybookMoodRow {
    public var uid: String = ""
    public var name: String = ""
    public var type: String = ""
    public var min: Int? = nil
    public var max: Int? = nil
    public var unit: String? = nil
    public var steps: [String] = []
    public var metric: String = "average"
    public var higherIsBetter: Bool = true
    public var icon: String = ""
    public var archived: Bool = false
    public var order: Int = 0
    public var createdEpochMillis: Int64 = 0
    public var updatedEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookGoal: DaybookMoodRow {
    public var uid: String = ""
    public var activityUid: String = ""
    public var name: String = ""
    public var `repeat`: String = "daily"
    public var weekdays: [String] = []
    public var times: Int = 1
    public var startDate: String = ""
    public var endDate: String? = nil
    public var note: String = ""
    public var archived: Bool = false
    public var order: Int = 0
    public var createdEpochMillis: Int64 = 0
    public var updatedEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookEntry: DaybookMoodRow {
    public var uid: String = ""
    public var date: String = ""
    public var minuteOfDay: Int = -1
    public var moodUid: String = ""
    public var activityUids: [String] = []
    public var scaleValues: [String:Int] = [:]
    public var noteTitle: String = ""
    public var noteHtml: String = ""
    public var favorite: Bool = false
    public var source: String = "daybook"
    public var importedEpochMillis: Int64? = nil
    public var createdEpochMillis: Int64 = 0
    public var updatedEpochMillis: Int64 = 0

    public init() {}
}

public struct DaybookMoodHistory: Codable, Equatable {
    public var moods: [DaybookMood] = []
    public var groups: [DaybookGroup] = []
    public var activities: [DaybookActivity] = []
    public var scales: [DaybookScale] = []
    public var goals: [DaybookGoal] = []
    public var entries: [DaybookEntry] = []

    public init() {}
}

public struct DaybookJournal: Codable, Equatable {
    public var schemaVersion = 4
    public var exportedAtEpochMillis: Int64 = 0
    public var appVersion: String?
    public var platform: String?
    public var device: String?
    public var settings = DaybookSettings()
    public var sessions: [DaybookFast] = []
    public var weights: [DaybookWeight] = []
    public var mood = DaybookMoodHistory()

    public init() {}
    public static var fresh: Self {
        var journal = Self()
        journal.mood.moods = DaybookMood.defaults
        let names = ["family", "friends", "work", "exercise", "walking", "reading", "cooking", "outside", "rest", "good sleep", "bad sleep", "tired"]
        let icons = ["family_home", "group", "work", "fitness_center", "directions_walk", "menu_book", "cooking", "forest", "weekend", "bedtime", "bedtime_off", "battery_low"]
        let group = DaybookGroup.named("Everyday")
        journal.mood.groups = [group]
        journal.mood.activities = names.enumerated().map { index, name in
            var activity = DaybookActivity()
            activity.uid = DaybookID.stable("activity", name)
            activity.name = name
            activity.icon = icons[index]
            activity.groupUid = group.uid
            activity.order = index
            return activity
        }
        return journal
    }
}

public extension DaybookGroup {
    static func named(_ name: String) -> Self {
        var group = Self()
        group.uid = DaybookID.stable("group", name.lowercased())
        group.name = name
        return group
    }
}

public extension DaybookMood {
    static let defaults: [Self] = ["awful", "bad", "meh", "good", "rad"].enumerated().reversed().map { index, name in
        var mood = Self()
        mood.uid = "mood-\(index + 1)"
        mood.level = index + 1
        mood.name = name
        mood.isDefault = true
        return mood
    }
}

public extension DaybookScale {
    var range: ClosedRange<Int>? {
        switch type {
        case "time": return 0...1440
        case "text": return (3...10).contains(steps.count) ? 1...steps.count : nil
        case "number":
            guard let min, let max, min >= 0, min < max, max <= 10_000 else { return nil }
            return min...max
        default: return nil
        }
    }

    func label(_ value: Int) -> String {
        switch type {
        case "time": return String(format: "%d:%02d", value / 60, value % 60)
        case "text" where value > 0 && value <= steps.count: return steps[value - 1]
        default: return [String(value), unit ?? ""].filter { !$0.isEmpty }.joined(separator: " ")
        }
    }
}

public enum DaybookID {
    private static let alphabet = Array("abcdefghijklmnopqrstuvwxyz234567")
    public static func new() -> String { String((0..<12).map { _ in alphabet.randomElement()! }) }
    public static func stable(_ kind: String, _ key: String) -> String {
        let hash = "\(kind):\(key)".utf8.reduce(UInt64(0xcbf29ce484222325)) { ($0 ^ UInt64($1)) &* 0x100000001b3 }
        return String((0..<12).map { alphabet[Int((hash >> (59 - $0 * 5)) & 31)] })
    }
}

public enum DaybookDate {
    public static let weekdays = ["MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY", "SUNDAY"]
    public static var calendar: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = .current
        c.firstWeekday = 2
        return c
    }
    public static func key(_ date: Date, calendar: Calendar = calendar) -> String {
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year!, c.month!, c.day!)
    }
    public static func date(_ key: String, minute: Int = 0, calendar: Calendar = calendar) -> Date? {
        let parts = key.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 3, (0..<1440).contains(minute),
              let d = calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2], hour: minute / 60, minute: minute % 60)),
              Self.key(d, calendar: calendar) == key else { return nil }
        return d
    }
    public static func minute(_ date: Date) -> Int {
        calendar.component(.hour, from: date) * 60 + calendar.component(.minute, from: date)
    }
    public static func millis(_ date: Date = Date()) -> Int64 { Int64((date.timeIntervalSince1970 * 1000).rounded()) }
    public static func instant(_ millis: Int64) -> Date { Date(timeIntervalSince1970: Double(millis) / 1000) }
}

public struct DaybookError: LocalizedError {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}
