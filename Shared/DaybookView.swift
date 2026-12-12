import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#endif
#if canImport(SakinaCore)
import SakinaCore
#endif

@MainActor
final class DaybookStore: ObservableObject {
    static let shared = DaybookStore()
    @Published private(set) var journal = DaybookJournal.fresh
    @Published var message: String?
    @Published private(set) var loadIssue: String?
    private let url: URL
    private let protectedDataAvailable: () -> Bool
    private var existingFileRequired = false

    private convenience init() {
        let directory = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        #if SAKINA_APP_TESTING || SAKINA_UI_TESTING
        let url = directory.appendingPathComponent("Sakina-Testing/Daybook/journal.json")
        #else
        let url = directory.appendingPathComponent("Sakina/Daybook/journal.json")
        #endif
        self.init(url: url) {
            #if os(iOS)
            UIApplication.shared.isProtectedDataAvailable
            #else
            true
            #endif
        }
    }

    init(url: URL, protectedDataAvailable: @escaping () -> Bool) {
        self.url = url
        self.protectedDataAvailable = protectedDataAvailable
        load()
    }

    func markLocked() {
        loadIssue = "Unlock this iPhone to open your Daybook journal."
    }

    func retryLoadingIfNeeded() {
        if !protectedDataAvailable() { markLocked() }
        else if loadIssue != nil { load() }
    }

    private func load() {
        guard protectedDataAvailable() else { markLocked(); return }
        let previousIssue = loadIssue
        do {
            let data = try Data(contentsOf: url)
            existingFileRequired = true
            let decoded = try JSONDecoder().decode(DaybookJournal.self, from: data)
            guard (3...4).contains(decoded.schemaVersion) else { throw DaybookError("Unsupported journal version.") }
            journal = decoded
            loadIssue = nil
        } catch let error as NSError where error.domain == NSCocoaErrorDomain && error.code == NSFileReadNoSuchFileError && !existingFileRequired {
            // On an unlocked device, a genuinely new journal can be created by the first save.
            loadIssue = nil
        } catch {
            existingFileRequired = true
            #if os(iOS)
            loadIssue = "Daybook could not read your saved journal. Keep Sakina installed and tap Try again. If you have a Daybook backup, you can restore it on another device in Daybook settings under Import records."
            #else
            loadIssue = "Daybook could not read your saved journal. In Finder, choose Go → Go to Folder and open " + url.deletingLastPathComponent().path + ". Keep a copy of journal.json before restoring a known-good copy, then choose Try again."
            #endif
        }
        if loadIssue == nil, let previousIssue, message == previousIssue { message = nil }
    }

    func readJournal() throws -> DaybookJournal {
        retryLoadingIfNeeded()
        if let loadIssue { throw DaybookError(loadIssue) }
        return journal
    }

    @discardableResult func change(_ update: (inout DaybookJournal) throws -> Void) -> Bool {
        do {
            var next = try readJournal()
            try update(&next)
            try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            let data = try next.backup()
            #if os(iOS)
            try data.write(to: url, options: [.atomic, .completeFileProtection])
            #else
            try data.write(to: url, options: .atomic)
            #endif
            existingFileRequired = true
            journal = next
            DaybookFolderBackup.shared.save(data)
            DaybookReminders.refresh(next)
            if UserDefaults.standard.bool(forKey: DaybookWidgetStore.preference) {
                do { try DaybookWidgetStore.refresh(next, enabled: true) }
                catch { message = "Journal saved. " + error.localizedDescription }
            }
            return true
        } catch {
            message = error.localizedDescription
            return false
        }
    }
}

enum DaybookScreen: String, CaseIterable {
    case today = "Today", mood = "Mood", log = "Log", trends = "Trends", settings = "Settings"
}

struct DaybookView: View {
    @ObservedObject private var store = DaybookStore.shared
    @State private var section = DaybookScreen.today
    @State private var sheet: Sheet?
    @State private var ended: DaybookFast?
    @State private var query = ""
    @State private var favorites = false

    enum Sheet: Identifiable {
        case entry(DaybookEntry), fast(DaybookFast?), weight(DaybookWeight?), goal(DaybookGoal?), goals
        var id: String {
            switch self {
            case .entry(let e): return "entry-" + e.uid
            case .fast(let f): return "fast-" + String(f?.startEpochMillis ?? 0)
            case .weight(let w): return "weight-" + String(w?.recordedEpochMillis ?? 0)
            case .goal(let g): return "goal-" + (g?.uid ?? "")
            case .goals: return "goals"
            }
        }
    }

    var book: DaybookJournal { store.journal }

    var body: some View {
        Group {
            if let issue = store.loadIssue {
                ContentUnavailableView {
                    Label("Journal unavailable", systemImage: "lock.doc")
                } description: {
                    Text(issue)
                } actions: {
                    Button("Try again") { store.retryLoadingIfNeeded() }
                }
            } else { journalContent }
        }
        .onChange(of: store.loadIssue) { _, issue in
            if issue != nil { sheet = nil }
        }
        .navigationTitle("Daybook")
    }

    private var journalContent: some View {
        VStack(alignment: .leading, spacing: 10) {
            Picker("Daybook section", selection: $section) {
                ForEach(DaybookScreen.allCases, id: \.self) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .padding(.horizontal)
            .padding(.top, 12)
            switch section {
            case .today: today
            case .mood: mood
            case .log: log
            case .trends: DaybookTrends(book: book)
            case .settings: DaybookSettingsView(store: store, showGoals: { sheet = .goals })
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .sheet(item: $sheet) { selection in
            switch selection {
            case .entry(let entry): DaybookEntryEditor(store: store, entry: entry)
            case .fast(let fast): DaybookFastEditor(store: store, original: fast)
            case .weight(let weight): DaybookWeightEditor(store: store, original: weight)
            case .goal(let goal): DaybookGoalEditor(store: store, original: goal)
            case .goals: DaybookGoals(store: store)
            }
        }
        .alert("Daybook", isPresented: Binding(get: { store.message != nil && sheet == nil }, set: { if !$0 { store.message = nil } })) {
            Button("OK") { store.message = nil }
        } message: { Text(store.message ?? "") }
    }

    var today: some View {
        List {
            Section("Fast") {
                if let fast = book.activeFast {
                    TimelineView(.periodic(from: .now, by: 1)) { tick in
                        let seconds = max(0, (DaybookDate.millis(tick.date) - fast.startEpochMillis) / 1000)
                        let goal = DaybookDate.instant(fast.startEpochMillis + fast.targetSeconds * 1000)
                        VStack(alignment: .leading, spacing: 7) {
                            Text(fast.planName == "OMAD" ? "One meal" : fast.planName).font(.headline)
                            Text(String(format: "%02lld:%02lld:%02lld", seconds / 3600, seconds / 60 % 60, seconds % 60))
                                .font(.system(.largeTitle, design: .rounded).monospacedDigit())
                            ProgressView(value: min(1, Double(seconds) / Double(fast.targetSeconds)))
                            Text("\(seconds >= fast.targetSeconds ? "Goal reached" : "Goal") · \(goal.formatted(date: .abbreviated, time: .shortened))")
                            Text(DaybookTrends.phase(seconds)).foregroundStyle(.secondary)
                        }
                    }
                    Button("Edit fast") { sheet = .fast(fast) }
                    Button("End fast") {
                        var completed: DaybookFast?
                        if store.change({ completed = try $0.endFast() }) { ended = completed }
                    }
                } else {
                    LabeledContent("Plan", value: book.settings.plan.label)
                    Button("Start fast") {
                        if store.change({ try $0.startFast() }) { ended = nil }
                    }.buttonStyle(.borderedProminent)
                    if let ended {
                        let saved = book.sessions.contains { $0.startEpochMillis == ended.startEpochMillis }
                        Text(saved ? "Fast saved to your log." : "Fast ended. Fasts under 10 hours are left out of the log.").font(.footnote)
                        Button("Resume fast") {
                            if store.change({ try $0.saveFast(ended, replacing: ended.startEpochMillis) }) { self.ended = nil }
                        }
                    }
                }
            }
            Section("Check in") {
                Button("Log mood") { sheet = .entry(book.newEntry()) }
                Button("Add weigh-in") { sheet = .weight(nil) }
                if let last = book.weights.max(by: { $0.recordedEpochMillis < $1.recordedEpochMillis }) {
                    LabeledContent("Last weigh-in", value: DaybookTrends.weight(last.weightKg, book))
                }
            }
            Section("This week") {
                week
                let days = Set(book.mood.entries.map(\.date))
                let yesterday = DaybookDate.calendar.date(byAdding: .day, value: -1, to: Date())!
                let before = DaybookDate.calendar.date(byAdding: .day, value: -2, to: Date())!
                if !days.contains(DaybookDate.key(yesterday)), days.contains(DaybookDate.key(before)) {
                    Button("Add yesterday’s mood") { openDay(yesterday) }
                }
            }
            Section("Goals") {
                let today = DaybookDate.key(.now)
                ForEach(book.mood.goals.filter { !$0.archived && $0.startDate <= today && ($0.endDate ?? "9999") >= today && $0.scheduled(on: .now) && !book.settings.goalsHiddenFromToday.contains($0.uid) }) { goal in
                    Button {
                        var entry = book.newEntry()
                        entry.date = today
                        entry.minuteOfDay = DaybookDate.minute(.now)
                        entry.activityUids = [goal.activityUid]
                        sheet = .entry(entry)
                    } label: {
                        let period = book.periods(for: goal).last
                        LabeledContent(book.goalName(goal), value: "\(period?.done ?? 0) of \(period?.needed ?? goal.times)")
                    }
                }
                Button("Manage goals") { sheet = .goals }
            }
        }
    }

    var week: some View {
        let calendar = DaybookDate.calendar
        let monday = calendar.dateInterval(of: .weekOfYear, for: Date())!.start
        let fasts = Dictionary(grouping: book.sessions, by: { DaybookDate.key(DaybookDate.instant($0.startEpochMillis)) })
        let entries = Dictionary(grouping: book.mood.entries, by: \.date)
        let levels = Dictionary(book.mood.moods.map { ($0.uid, $0.level) }, uniquingKeysWith: { a, _ in a })
        return HStack {
            ForEach(0..<7) { i in
                let day = calendar.date(byAdding: .day, value: i, to: monday)!
                let key = DaybookDate.key(day)
                let fast = fasts[key]?.first
                let values = entries[key, default: []].compactMap { levels[$0.moodUid] }
                let mean = values.isEmpty ? nil : Int((Double(values.reduce(0, +)) / Double(values.count)).rounded())
                let face = mean.flatMap { value in DaybookMood.defaults.first { $0.level == value }?.name }
                Button { openDay(day) } label: {
                    VStack(spacing: 4) {
                        Text(day.formatted(.dateTime.weekday(.narrow))).font(.subheadline.bold())
                        Image(systemName: fast.map { $0.endEpochMillis == nil ? "timer" : "checkmark.circle.fill" } ?? "circle")
                        Text(face ?? "–").font(.caption2).lineLimit(1).minimumScaleFactor(0.65)
                    }.frame(maxWidth: .infinity, minHeight: 46)
                }
                .buttonStyle(.plain)
                .disabled(day > Date())
                .accessibilityLabel(day.formatted(date: .complete, time: .omitted) + ", " + (fast == nil ? "no fast" : "fast logged") + ", " + (face ?? "no mood entry"))
            }
        }
    }

    func openDay(_ day: Date) {
        let key = DaybookDate.key(day)
        if book.mood.entries.contains(where: { $0.date == key }) {
            favorites = false
            query = key
            section = .mood
        } else {
            var entry = book.newEntry()
            entry.date = key
            entry.minuteOfDay = key == DaybookDate.key(.now) ? DaybookDate.minute(.now) : 1260
            sheet = .entry(entry)
        }
    }

    var mood: some View {
        let names = Dictionary(book.mood.moods.map { ($0.uid, $0.name) }, uniquingKeysWith: { a, _ in a })
        let activities = Dictionary(book.mood.activities.map { ($0.uid, $0.name) }, uniquingKeysWith: { a, _ in a })
        let entries = book.mood.entries.filter { entry in
            if favorites && !entry.favorite { return false }
            if query.isEmpty { return true }
            let terms = [entry.date, entry.noteTitle, daybookPlainNote(entry.noteHtml), names[entry.moodUid] ?? ""] + entry.activityUids.compactMap { activities[$0] }
            return terms.contains { $0.localizedCaseInsensitiveContains(query) }
        }.sorted { ($0.date, $0.minuteOfDay, $0.createdEpochMillis) > ($1.date, $1.minuteOfDay, $1.createdEpochMillis) }
        return List {
            Section {
                Button("Log mood") { sheet = .entry(book.newEntry()) }
                TextField("Search mood, date, activities or notes", text: $query)
                Toggle("Favorites only", isOn: $favorites)
            }
            Section("Entries") {
                if entries.isEmpty { Text(book.mood.entries.isEmpty ? "Your mood entries will appear here." : "No matching entries.").foregroundStyle(.secondary) }
                ForEach(entries) { entry in
                    Button { sheet = .entry(entry) } label: {
                        VStack(alignment: .leading, spacing: 3) {
                            let when = DaybookDate.date(entry.date, minute: entry.minuteOfDay)?.formatted(date: .abbreviated, time: .shortened) ?? entry.date
                            Text("\(names[entry.moodUid] ?? "Mood") · \(when)\(entry.favorite ? " ★" : "")").font(.headline)
                            if !entry.noteTitle.isEmpty { Text(entry.noteTitle) }
                            if !entry.noteHtml.isEmpty { DaybookRichNote(html: entry.noteHtml).lineLimit(2) }
                            if !entry.activityUids.isEmpty { Text(entry.activityUids.compactMap { activities[$0] }.joined(separator: " · ")).font(.caption) }
                        }
                    }.buttonStyle(.plain)
                }
            }
        }
    }

    var log: some View {
        List {
            Section("Fasts") {
                Button("Log a finished fast") { sheet = .fast(nil) }
                ForEach(book.sessions.sorted { $0.startEpochMillis > $1.startEpochMillis }, id: \.startEpochMillis) { fast in
                    Button { sheet = .fast(fast) } label: {
                        let start = DaybookDate.instant(fast.startEpochMillis)
                        LabeledContent(start.formatted(date: .abbreviated, time: .shortened),
                                       value: fast.endEpochMillis.map { DaybookTrends.hours(($0 - fast.startEpochMillis) / 1000) } ?? "In progress")
                    }
                }
            }
            Section("Weigh-ins") {
                Button("Add weigh-in") { sheet = .weight(nil) }
                ForEach(Array(book.weights.sorted { $0.recordedEpochMillis > $1.recordedEpochMillis }.enumerated()), id: \.offset) { _, weight in
                    Button { sheet = .weight(weight) } label: {
                        LabeledContent(DaybookDate.instant(weight.recordedEpochMillis).formatted(date: .abbreviated, time: .shortened), value: DaybookTrends.weight(weight.weightKg, book))
                    }
                }
            }
        }
    }
}
