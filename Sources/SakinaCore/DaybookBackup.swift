import Foundation

public struct DaybookImport {
    public var journal: DaybookJournal
    public var skipped: Int
    public var repairedLinks: Int
    public var isDaylio = false

    /// A new Daylio export may remove unedited imported records. Preserve the exact
    /// original rows until confirmation so an intervening edit stays on the device.
    public var removedEntries: [DaybookEntry] = []
    public var overlappingLocalEntries: [DaybookEntry] = []

    public func applying(to current: DaybookJournal, replaceLocalDays: Bool = false) throws -> DaybookJournal {
        var base = current
        var incoming = journal
        if isDaylio {
            let deletions = removedEntries + (replaceLocalDays ? overlappingLocalEntries : [])
            let old = Dictionary(deletions.map { ($0.uid, $0) }, uniquingKeysWith: { a, _ in a })
            base.mood.entries.removeAll { old[$0.uid] == $0 }
            let protected = Set(base.mood.entries.filter {
                $0.source != "daylio" || $0.updatedEpochMillis > ($0.importedEpochMillis ?? 0)
            }.map(\.date))
            incoming.mood.entries.removeAll { protected.contains($0.date) }
        }
        var book = try base.merging(incoming)
        if isDaylio {
            book.settings.moodEnabled = true
            book.settings.daylioExportDate = incoming.settings.daylioExportDate
            book.settings.daylioImportedAt = incoming.settings.daylioImportedAt
            let previouslyUsed = Set(current.mood.entries.filter { $0.source == "daylio" }.flatMap(\.activityUids))
            let stillUsed = Set(book.mood.entries.flatMap(\.activityUids) + book.mood.goals.map(\.activityUid) + incoming.mood.activities.map(\.uid))
            for i in book.mood.activities.indices where previouslyUsed.contains(book.mood.activities[i].uid) && !stillUsed.contains(book.mood.activities[i].uid) {
                book.mood.activities[i].archived = true
                book.mood.activities[i].updatedEpochMillis = incoming.settings.daylioImportedAt ?? DaybookDate.millis()
            }
        }
        return book
    }

    public init(journal: DaybookJournal, skipped: Int = 0, repairedLinks: Int = 0) {
        self.journal = journal
        self.skipped = skipped
        self.repairedLinks = repairedLinks
    }
}

public extension DaybookJournal {
    func backup(at date: Date = Date()) throws -> Data {
        var copy = self
        copy.schemaVersion = 4
        copy.exportedAtEpochMillis = DaybookDate.millis(date)
        #if os(iOS)
        copy.platform = "ios"
        #else
        copy.platform = "macos"
        #endif
        copy.device = nil
        copy.appVersion = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
        copy.sessions.sort { $0.startEpochMillis < $1.startEpochMillis }
        copy.weights.sort { $0.recordedEpochMillis < $1.recordedEpochMillis }
        copy.mood.entries.sort { ($0.date, $0.minuteOfDay, $0.createdEpochMillis, $0.uid) < ($1.date, $1.minuteOfDay, $1.createdEpochMillis, $1.uid) }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return try encoder.encode(copy)
    }

    static func readBackup(_ data: Data) throws -> DaybookImport {
        typealias Object = [String: Any]
        guard let tree = try JSONSerialization.jsonObject(with: data) as? Object,
              let exported = tree["exportedAtEpochMillis"] as? NSNumber else { throw DaybookError("Choose a Daybook JSON backup.") }
        let version = (tree["schemaVersion"] as? Int) ?? 4
        guard (3...4).contains(version) else { throw DaybookError("This file uses an unsupported Daybook backup version.") }
        let decoder = JSONDecoder()
        let encoder = JSONEncoder()
        var skipped = 0, repaired = 0
        func fields<T: Encodable>(_ initial: T) throws -> Object {
            try JSONSerialization.jsonObject(with: encoder.encode(initial)) as? Object ?? [:]
        }
        func decode<T: Decodable>(_ type: T.Type, _ object: Object, _ defaults: Object) throws -> T {
            let merged = defaults.merging(object) { _, incoming in incoming }
            return try decoder.decode(type, from: JSONSerialization.data(withJSONObject: merged))
        }
        func rows<T: Codable>(_ tree: Object, _ key: String, _ initial: T, good: (T) -> Bool) throws -> [T] {
            guard let value = tree[key] else { return [] }
            guard let array = value as? [Any] else { throw DaybookError("The backup’s \(key) list is unreadable.") }
            let defaults = try fields(initial)
            return array.compactMap {
                if let object = $0 as? Object, let row = try? decode(T.self, object, defaults), good(row) { return row }
                skipped += 1
                return nil
            }
        }
        var book = Self()
        book.exportedAtEpochMillis = exported.int64Value
        book.platform = tree["platform"] as? String
        book.device = tree["device"] as? String
        book.appVersion = tree["appVersion"] as? String
        book.settings = try decode(DaybookSettings.self, tree["settings"] as? Object ?? [:], fields(DaybookSettings()))
        book.settings.customFastingMinutes = min(10080, max(30, book.settings.customFastingMinutes))
        book.settings.fastStartMinute = min(1439, max(0, book.settings.fastStartMinute))
        book.settings.fastDays = DaybookDate.weekdays.filter(book.settings.fastDays.contains)
        book.settings.weightUnit = book.settings.weightUnit == "kg" ? "kg" : "lb"
        book.settings.targetWeightKg = book.settings.targetWeightKg.map { min(500, max(20, $0)) }
        book.sessions = try rows(tree, "sessions", DaybookFast()) { fast in
            // Later sums of a time near Int64.max would trap. Nothing real is past the year 2100.
            let sane: ClosedRange<Int64> = 1...4_102_444_800_000
            return !fast.planId.isEmpty && !fast.planName.isEmpty && (1800...604800).contains(fast.targetSeconds) &&
                sane.contains(fast.startEpochMillis) &&
                (fast.endEpochMillis.map { $0 > fast.startEpochMillis && sane.contains($0) } ?? true)
        }
        book.weights = try rows(tree, "weights", DaybookWeight()) {
            (20...500).contains($0.weightKg) && $0.recordedEpochMillis > 0 && $0.createdEpochMillis > 0
        }
        let m = tree["mood"] as? Object ?? [:]
        book.mood.moods = try rows(m, "moods", DaybookMood()) {
            !$0.uid.isEmpty && (1...5).contains($0.level) && (1...30).contains($0.name.count) && !$0.icon.isEmpty && !($0.archived && $0.isDefault)
        }
        book.mood.groups = try rows(m, "groups", DaybookGroup()) { !$0.uid.isEmpty && (1...40).contains($0.name.count) }
        book.mood.activities = try rows(m, "activities", DaybookActivity()) { !$0.uid.isEmpty && (1...40).contains($0.name.count) && !$0.name.contains("|") }
        book.mood.scales = try rows(m, "scales", DaybookScale()) { !$0.uid.isEmpty && $0.validDefinition }
        let activityIDs = Set(book.mood.activities.map(\.uid))
        let moodIDs = Set((book.mood.moods + DaybookMood.defaults).map(\.uid))
        let scales = Dictionary(book.mood.scales.map { ($0.uid, $0) }, uniquingKeysWith: { a, _ in a })
        book.mood.goals = try rows(m, "goals", DaybookGoal()) { !$0.uid.isEmpty && activityIDs.contains($0.activityUid) && $0.isValid }
        book.mood.entries = try rows(m, "entries", DaybookEntry()) { !$0.uid.isEmpty && DaybookDate.date($0.date, minute: $0.minuteOfDay) != nil && moodIDs.contains($0.moodUid) }
        for i in book.mood.entries.indices {
            var entry = book.mood.entries[i]
            var seen = Set<String>()
            let activities = entry.activityUids.filter { activityIDs.contains($0) && seen.insert($0).inserted }
            let values = entry.scaleValues.filter { scales[$0.key]?.range?.contains($0.value) == true }
            repaired += entry.activityUids.count - activities.count + entry.scaleValues.count - values.count
            entry.activityUids = activities
            entry.scaleValues = values
            if entry.noteHtml.count > 200_000 { entry.noteHtml = String(entry.noteHtml.prefix(200_000)); repaired += 1 }
            book.mood.entries[i] = entry
        }
        if skipped > 0 && book.sessions.isEmpty && book.weights.isEmpty && book.mood.entries.isEmpty && book.mood.activities.isEmpty {
            throw DaybookError("None of the records could be read.")
        }
        return DaybookImport(journal: book, skipped: skipped, repairedLinks: repaired)
    }

    /// Fasts keep the shorter of overlapping intervals. Mood rows resolve independently by uid and edit time.
    func merging(_ copy: Self, now: Date = Date()) throws -> Self {
        var result = self
        let timestamps = DaybookDate.millis(now)
        func duration(_ fast: DaybookFast) -> Int64 { max(0, (fast.endEpochMillis ?? timestamps) - fast.startEpochMillis) }
        var intervals = Set<FastKey>()
        let candidates = (sessions + copy.sessions).filter { intervals.insert(FastKey(start: $0.startEpochMillis, end: $0.endEpochMillis)).inserted }
        var kept: [DaybookFast] = []
        for fast in candidates.sorted(by: { duration($0) < duration($1) }) {
            var low = 0, high = kept.count
            while low < high {
                let mid = (low + high) / 2
                if kept[mid].startEpochMillis < fast.startEpochMillis { low = mid + 1 } else { high = mid }
            }
            if low > 0 && (kept[low - 1].endEpochMillis ?? .max) > fast.startEpochMillis { continue }
            if low < kept.count && kept[low].startEpochMillis < (fast.endEpochMillis ?? .max) { continue }
            kept.insert(fast, at: low)
        }
        result.sessions = kept
        var weighIns = Set<WeightKey>()
        result.weights = (weights + copy.weights).filter { weighIns.insert(WeightKey(time: $0.recordedEpochMillis, kg: $0.weightKg)).inserted }
        func merge<T: DaybookMoodRow>(_ ours: [T], _ incoming: [T]) -> [T] {
            var rows: [T] = []
            var offsets: [String: Int] = [:]
            for row in ours + incoming {
                if let i = offsets[row.uid] {
                    if row.updatedEpochMillis > rows[i].updatedEpochMillis { rows[i] = row }
                } else {
                    offsets[row.uid] = rows.count
                    rows.append(row)
                }
            }
            return rows
        }
        result.mood.moods = merge(mood.moods, DaybookMood.defaults + copy.mood.moods)
        result.mood.groups = merge(mood.groups, copy.mood.groups)
        result.mood.activities = merge(mood.activities, copy.mood.activities)
        result.mood.entries = merge(mood.entries, copy.mood.entries)
        result.mood.goals = merge(mood.goals, copy.mood.goals)
        result.mood.scales = merge(mood.scales, copy.mood.scales)
        let starter = Self.fresh.mood
        let original = Dictionary(uniqueKeysWithValues: starter.activities.map { ($0.uid, $0) })
        if copy.mood.activities.contains(where: { original[$0.uid] != $0 }) {
            let used = Set(result.mood.entries.flatMap(\.activityUids) + result.mood.goals.map(\.activityUid))
            result.mood.activities.removeAll { original[$0.uid] == $0 && !used.contains($0.uid) }
            if let everyday = starter.groups.first, !result.mood.activities.contains(where: { $0.groupUid == everyday.uid }) {
                result.mood.groups.removeAll { $0 == everyday }
            }
        }
        let groups = Set(result.mood.groups.map(\.uid))
        let other = DaybookGroup.named("Other")
        for i in result.mood.activities.indices where !groups.contains(result.mood.activities[i].groupUid) {
            result.mood.activities[i].groupUid = other.uid
            if !result.mood.groups.contains(where: { $0.uid == other.uid }) { result.mood.groups.append(other) }
        }
        // A locally chosen setting wins. Unconfigured fields can take the imported value.
        let defaults = DaybookSettings()
        func pick<T: Equatable>(_ key: WritableKeyPath<DaybookSettings, T>) {
            if settings[keyPath: key] == defaults[keyPath: key] { result.settings[keyPath: key] = copy.settings[keyPath: key] }
        }
        pick(\.defaultPlanId)
        pick(\.customFastingMinutes)
        pick(\.weightUnit)
        pick(\.targetWeightKg)
        if !settings.scheduleSet {
            result.settings.fastDays = copy.settings.fastDays
            result.settings.fastStartMinute = copy.settings.fastStartMinute
            result.settings.nudgeLastMeal = copy.settings.nudgeLastMeal
            result.settings.nudgeBegin = copy.settings.nudgeBegin
            result.settings.nudgeGoal = copy.settings.nudgeGoal
            result.settings.scheduleSet = copy.settings.scheduleSet
        }
        pick(\.moodEnabled)
        pick(\.moodPalette)
        pick(\.showGroups)
        pick(\.activitySort)
        pick(\.daylioExportDate)
        pick(\.daylioImportedAt)
        pick(\.goalsHiddenFromToday)
        pick(\.checkInMinute)
        pick(\.checkInDays)
        pick(\.checkInOn)
        return result
    }
}

private struct FastKey: Hashable { let start: Int64; let end: Int64? }
private struct WeightKey: Hashable { let time: Int64; let kg: Double }

public extension DaybookScale {
    var validDefinition: Bool {
        guard (1...22).contains(name.count), name.range(of: "^[A-Za-z][A-Za-z ]*$", options: .regularExpression) != nil,
              range != nil, ["average", "sum"].contains(metric) else { return false }
        if type == "number" { return (unit ?? "").range(of: "^[A-Za-z]{0,10}$", options: .regularExpression) != nil }
        if type == "text" { return steps.allSatisfy { (1...20).contains($0.count) && !$0.contains(where: { $0.isNumber || "|:".contains($0) }) } }
        return true
    }
}
