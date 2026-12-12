import SwiftUI
import Charts
#if canImport(SakinaCore)
import SakinaCore
#endif

struct DaybookTrends: View {
    let book: DaybookJournal
    @State private var range = 30
    static func phase(_ seconds: Int64) -> String {
        switch seconds / 3600 {
        case ..<4: return "Food energy"
        case ..<12: return "Stored glucose"
        case ..<18: return "Fat switch"
        case ..<24: return "Fat burning"
        default: return "Extended fast"
        }
    }
    static func hours(_ seconds: Int64) -> String { "\(seconds / 3600)h \(seconds / 60 % 60)m" }
    static func weight(_ kg: Double, _ book: DaybookJournal) -> String {
        book.settings.displayWeight(kg).formatted(.number.precision(.fractionLength(1))) + " " + book.settings.weightUnit
    }

    var body: some View {
        let calendar = DaybookDate.calendar
        let start = calendar.date(byAdding: .day, value: 1 - range, to: calendar.startOfDay(for: .now))!
        let fasts = book.sessions.filter { $0.endEpochMillis != nil && $0.startEpochMillis >= DaybookDate.millis(start) }
        let durations = fasts.map { ($0.endEpochMillis! - $0.startEpochMillis) / 1000 }
        let weights = book.weights.filter { $0.recordedEpochMillis >= DaybookDate.millis(start) }.sorted { $0.recordedEpochMillis < $1.recordedEpochMillis }
        let entries = book.mood.entries.filter { $0.date >= DaybookDate.key(start) }
        return List {
            Picker("Period", selection: $range) { Text("Week").tag(7); Text("Month").tag(30); Text("Year").tag(365) }.pickerStyle(.segmented)
            Section("Fasting") {
                let fastDays = Set(book.sessions.filter { $0.endEpochMillis != nil }.map { DaybookDate.key(DaybookDate.instant($0.startEpochMillis)) })
                let cursor = calendar.startOfDay(for: .now)
                let streak = Self.streak(days: fastDays, today: cursor)
                LabeledContent("Current streak", value: "\(streak) \(streak == 1 ? "day" : "days")")
                if fasts.isEmpty { Text("No finished fasts in this period.").foregroundStyle(.secondary) }
                else {
                    Chart(fasts, id: \.startEpochMillis) { fast in
                        BarMark(x: .value("Start", DaybookDate.instant(fast.startEpochMillis), unit: .day),
                                y: .value("Hours", Double(fast.endEpochMillis! - fast.startEpochMillis) / 3_600_000))
                    }.frame(height: 130)
                    LabeledContent("Completed", value: String(fasts.count))
                    LabeledContent("Total", value: Self.hours(durations.reduce(0, +)))
                    LabeledContent("Average", value: Self.hours(durations.reduce(0, +) / Int64(fasts.count)))
                    LabeledContent("Longest", value: Self.hours(durations.max() ?? 0))
                    let hits = zip(fasts, durations).filter { $0.1 >= $0.0.targetSeconds }.count
                    LabeledContent("Reached target", value: "\(hits) of \(fasts.count)")
                }
            }
            Section("Weight") {
                if let last = weights.last, let first = weights.first {
                    Chart(Array(weights.enumerated()), id: \.offset) { _, w in
                        LineMark(x: .value("Date", DaybookDate.instant(w.recordedEpochMillis)), y: .value(book.settings.weightUnit, book.settings.displayWeight(w.weightKg)))
                            .symbol(.circle)
                    }.frame(height: 130).chartYScale(domain: .automatic(includesZero: false))
                    LabeledContent("Latest", value: Self.weight(last.weightKg, book))
                    if weights.count > 1 { LabeledContent("Change", value: Self.weight(last.weightKg - first.weightKg, book)) }
                    if let target = book.settings.targetWeightKg {
                        LabeledContent("Goal", value: Self.weight(target, book))
                        if let date = projection(weights, target: target) {
                            LabeledContent("Estimated at this pace", value: date.formatted(date: .abbreviated, time: .omitted))
                        }
                    }
                } else { Text("No weigh-ins in this period.").foregroundStyle(.secondary) }
            }
            Section("Mood") {
                LabeledContent("Days logged", value: String(Set(entries.map(\.date)).count))
                let moods = Dictionary(grouping: entries, by: \.moodUid)
                ForEach(book.mood.moods.filter { moods[$0.uid] != nil }.sorted { $0.level > $1.level }) {
                    LabeledContent($0.name, value: "\(moods[$0.uid]?.count ?? 0)")
                }
                ForEach(book.mood.scales.sorted { $0.order < $1.order }) { scale in
                    let values = entries.compactMap { $0.scaleValues[scale.uid] }
                    if !values.isEmpty {
                        let sum = values.reduce(0, +)
                        LabeledContent("\(scale.name) · \(scale.metric)", value: scale.label(scale.metric == "sum" ? sum : Int((Double(sum) / Double(values.count)).rounded())))
                    }
                }
            }
        }
    }
    static func streak(days: Set<String>, today: Date) -> Int {
        let calendar = DaybookDate.calendar
        var cursor = days.contains(DaybookDate.key(today)) ? today : calendar.date(byAdding: .day, value: -1, to: today)!
        var count = 0
        while days.contains(DaybookDate.key(cursor)) {
            count += 1
            cursor = calendar.date(byAdding: .day, value: -1, to: cursor)!
        }
        return count
    }
    func projection(_ weights: [DaybookWeight], target: Double) -> Date? {
        var seen = Set<Int64>()
        let points = weights.filter { seen.insert($0.recordedEpochMillis).inserted }
        guard let first = points.first, let last = points.last, points.count > 1 else { return nil }
        let x = points.map { Double($0.recordedEpochMillis - first.recordedEpochMillis) / 86_400_000 }
        let meanX = x.reduce(0, +) / Double(points.count)
        let meanY = points.map(\.weightKg).reduce(0, +) / Double(points.count)
        let numerator = zip(x, points).reduce(0.0) { $0 + ($1.0 - meanX) * ($1.1.weightKg - meanY) }
        let denominator = x.reduce(0.0) { $0 + ($1 - meanX) * ($1 - meanX) }
        let days = (target - last.weightKg) / (numerator / denominator)
        guard days.isFinite, days > 0 else { return nil }
        return DaybookDate.instant(last.recordedEpochMillis).addingTimeInterval(days * 86_400)
    }
}
