import SwiftUI
import UniformTypeIdentifiers
import UserNotifications
#if canImport(SakinaCore)
import SakinaCore
#endif

private struct DaybookDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.json, .commaSeparatedText] }
    let data: Data
    init(_ data: Data) { self.data = data }
    init(configuration: ReadConfiguration) throws { data = configuration.file.regularFileContents ?? Data() }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}

struct DaybookSettingsView: View {
    @ObservedObject var store: DaybookStore
    let showGoals: () -> Void
    #if os(macOS)
    @AppStorage("daybook.menuBar") private var showMenuBar = false
    #endif
    @AppStorage(DaybookWidgetStore.preference) private var widgetEnabled = false
    @AppStorage("SakinaDaybookReminders") private var remindersEnabled = false
    @AppStorage("daybook.skipScheduledStartDay") private var skippedDay = ""
    @State private var picking = false
    @State private var exporting = false
    @State private var exportType = UTType.json
    @State private var document: DaybookDocument?
    @State private var pending: DaybookImport?
    @State private var importInfo = ""
    @State private var reviewing = false
    @State private var target: Double?
    @State private var customMinutes = 960
    @State private var showScales = false
    var book: DaybookJournal { store.journal }
    func setting<T>(_ key: WritableKeyPath<DaybookSettings, T>) -> Binding<T> {
        Binding(get: { book.settings[keyPath: key] }, set: { value in _ = store.change { $0.settings[keyPath: key] = value } })
    }

    var body: some View {
        List {
            Section("Fasting plan") {
                Picker("Plan", selection: Binding(get: { book.settings.defaultPlanId }, set: { id in
                    let chosen = DaybookPlan.builtIns.first { $0.id == id } ?? .custom(customMinutes)
                    store.change { try $0.choosePlan(chosen) }
                })) {
                    ForEach(DaybookPlan.builtIns) { Text($0.label).tag($0.id) }
                    Text("Custom").tag("custom")
                }
                if book.settings.defaultPlanId == "custom" {
                    TextField("Target in minutes", value: $customMinutes, format: .number)
                    Button("Save target") { store.change { try $0.choosePlan(.custom(customMinutes)) } }
                }
            }
            Section("Fasting reminders") {
                Toggle("Use a weekly schedule", isOn: setting(\.scheduleSet))
                if book.settings.scheduleSet {
                    DatePicker("Usual start", selection: Binding(get: { DaybookDate.date(DaybookDate.key(.now), minute: book.settings.fastStartMinute) ?? .now },
                                                                 set: { date in store.change { $0.settings.fastStartMinute = DaybookDate.minute(date) } }), displayedComponents: .hourAndMinute)
                    DisclosureGroup("Scheduled days") {
                        ForEach(DaybookDate.weekdays, id: \.self) { day in
                            Toggle(day.capitalized, isOn: Binding(get: { book.settings.fastDays.contains(day) }, set: { on in
                                store.change { book in
                                    book.settings.fastDays.removeAll { $0 == day }
                                    if on { book.settings.fastDays.append(day) }
                                }
                            }))
                        }
                    }
                    Toggle("Last meal, 30 minutes before", isOn: setting(\.nudgeLastMeal))
                    Toggle("Time to begin", isOn: setting(\.nudgeBegin))
                }
                Toggle("Goal reached", isOn: setting(\.nudgeGoal))
                if remindersEnabled {
                    if skippedDay == DaybookDate.key(.now) { Text("Tonight’s start reminder was skipped.").font(.caption) }
                    Button("Turn off fasting notifications") { DaybookReminders.disable() }
                } else {
                    Button("Enable notifications on this device") {
                        Task {
                            do {
                                let allowed = try await UNUserNotificationCenter.current().requestAuthorization(options: [.alert])
                                if allowed { DaybookReminders.enable(store.journal) }
                                store.message = allowed ? "Fasting reminders enabled." : "Allow notifications for Sakina in system settings."
                            } catch { store.message = error.localizedDescription }
                        }
                    }
                }
            }
            Section("Weight") {
                Picker("Unit", selection: setting(\.weightUnit)) { Text("Pounds").tag("lb"); Text("Kilograms").tag("kg") }
                TextField("Target (\(book.settings.weightUnit))", value: $target, format: .number)
                Button("Save weight target") {
                    store.change { book in
                        let kg = target.map(book.settings.kilograms)
                        guard kg.map({ (20...500).contains($0) }) ?? true else { throw DaybookError("Choose a target between 20 and 500 kg, or the equivalent in pounds.") }
                        book.settings.targetWeightKg = kg
                    }
                }
            }
            Section("Mood") {
                Toggle("Show activity groups", isOn: setting(\.showGroups))
                Picker("Activity order", selection: setting(\.activitySort)) {
                    Text("Your order").tag("yours"); Text("A–Z").tag("az"); Text("Most used").tag("count")
                }
                Button("Activities, moods and scales") { showScales = true }
                Button("Manage goals", action: showGoals)
            }
            Section("Timer") {
                #if os(macOS)
                Toggle("Show Daybook in my menu bar", isOn: $showMenuBar)
                #endif
                if DaybookTimerState.file != nil {
                Toggle("Show my fasting timer in the widget", isOn: Binding(
                    get: { widgetEnabled },
                    set: { enabled in
                        do { try DaybookWidgetStore.refresh(store.journal, enabled: enabled); widgetEnabled = enabled }
                        catch { store.message = error.localizedDescription }
                    }
                ))
                Text("Only the start time and fasting goal are shared with the widget.").font(.caption)
                }
            }
            Section("Backups") {
                Button("Import records") { picking = true }
                Text("Choose a Daybook JSON backup or a Daylio CSV. Include the .daylio file to bring in favorites, groups and goals.").font(.caption).foregroundStyle(.secondary)
                Button("Export Daybook backup") { prepareExport(.json) }
                Button("Export fasting CSV") { prepareExport(.commaSeparatedText) }
                if !importInfo.isEmpty { Text(importInfo).font(.caption) }
            }
            DaybookFolderBackupView(journal: store.readJournal)
            DaybookHomeBackupView(export: { try store.readJournal().backup() }, restore: { data in
                pending = try DaybookJournal.readBackup(data)
                reviewing = true
            })
            DaybookScheduledBackupView()
        }
        .onAppear {
            customMinutes = book.settings.customFastingMinutes
            target = book.settings.targetWeightKg.map(book.settings.displayWeight)
        }
        .onChange(of: book.settings.weightUnit) { _, _ in target = book.settings.targetWeightKg.map(book.settings.displayWeight) }
        .sheet(isPresented: $showScales) { DaybookDefinitions(store: store) }
        .fileImporter(isPresented: $picking, allowedContentTypes: [.json, .commaSeparatedText, UTType(filenameExtension: "daylio") ?? .data], allowsMultipleSelection: true) { result in
            do {
                let files = try result.get()
                func read(_ url: URL) throws -> Data {
                    let scope = url.startAccessingSecurityScopedResource()
                    defer { if scope { url.stopAccessingSecurityScopedResource() } }
                    return try Data(contentsOf: url, options: .mappedIfSafe)
                }
                if files.count == 1, let url = files.first, url.pathExtension.lowercased() == "json" {
                    pending = try DaybookJournal.readBackup(read(url))
                } else {
                    let csvs = files.filter { $0.pathExtension.lowercased() == "csv" }
                    let archives = files.filter { $0.pathExtension.lowercased() == "daylio" }
                    guard csvs.count == 1, archives.count <= 1, files.count == csvs.count + archives.count else {
                        throw DaybookError("Choose one Daybook JSON backup, or a Daylio CSV together with its optional .daylio backup.")
                    }
                    pending = try book.readDaylioCSV(read(csvs[0]), archive: archives.first.map(read))
                }
                reviewing = true
            } catch let e as NSError where e.domain == NSCocoaErrorDomain && e.code == NSUserCancelledError {
            } catch { store.message = error.localizedDescription }
        }
        .fileExporter(isPresented: $exporting, document: document, contentType: exportType,
                      defaultFilename: "Daybook-\(DaybookDate.key(.now))") { result in
            if case .failure(let error) = result { store.message = error.localizedDescription }
        }
        .confirmationDialog("Bring these records into Daybook?", isPresented: $reviewing, titleVisibility: .visible) {
            Button("Merge records") { applyImport() }
            if let pending, !pending.overlappingLocalEntries.isEmpty {
                Button("Use Daylio on overlapping days", role: .destructive) { applyImport(replaceLocalDays: true) }
            }
            Button("Cancel", role: .cancel) { pending = nil }
        } message: {
            if let pending {
                let source = pending.journal
                Text("\(source.sessions.count) fasts, \(source.weights.count) weigh-ins, \(source.mood.entries.count) mood entries, \(source.mood.goals.count) goals and \(source.mood.activities.count) activities. Overlapping fasts keep the shorter interval. \(pending.skipped) unreadable records and \(pending.repairedLinks) invalid links or values. \(pending.removedEntries.count) previously imported entries removed in the new export. \(pending.overlappingLocalEntries.count) local entries on overlapping days.")
            }
        }
    }
    func applyImport(replaceLocalDays: Bool = false) {
        guard let pending else { return }
        if store.change({ $0 = try pending.applying(to: $0, replaceLocalDays: replaceLocalDays) }) {
            importInfo = "Import complete. \(pending.skipped) unreadable records skipped. \(pending.repairedLinks) links or values repaired."
        }
        self.pending = nil
    }
    func prepareExport(_ type: UTType) {
        do {
            let current = try store.readJournal()
            document = try DaybookDocument(type == .json ? current.backup() : current.fastsCSV())
            exportType = type
            exporting = true
        } catch { store.message = error.localizedDescription }
    }
}

@MainActor enum DaybookReminders {
    private static var enabledKey: String { "SakinaDaybookReminders" }
    static var enabled: Bool { UserDefaults.standard.bool(forKey: enabledKey) }
    static var skippedDay: String? { UserDefaults.standard.string(forKey: "daybook.skipScheduledStartDay") }
    static func skip(day: String, journal: DaybookJournal) {
        UserDefaults.standard.set(day, forKey: "daybook.skipScheduledStartDay")
        refresh(journal)
    }
    static func enable(_ book: DaybookJournal) {
        UserDefaults.standard.set(true, forKey: enabledKey)
        refresh(book)
    }
    private static var requestIDs: [String] {
        (["goal"] + DaybookDate.weekdays.flatMap { ["begin-" + $0, "meal-" + $0] }).map { "Daybook." + $0 }
    }
    static func disable() {
        UserDefaults.standard.set(false, forKey: enabledKey)
        let center = UNUserNotificationCenter.current()
        center.removePendingNotificationRequests(withIdentifiers: requestIDs)
        center.removeDeliveredNotifications(withIdentifiers: requestIDs)
    }
    static func refresh(_ book: DaybookJournal) {
        guard UserDefaults.standard.bool(forKey: enabledKey) else { return }
        let center = UNUserNotificationCenter.current()
        center.removePendingNotificationRequests(withIdentifiers: requestIDs)
        func add(_ id: String, _ title: String, _ trigger: UNNotificationTrigger, weekday: String? = nil) {
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = "Daybook"
            if let weekday {
                content.categoryIdentifier = "Daybook.begin"
                content.userInfo = ["weekday": weekday, "startMinute": book.settings.fastStartMinute]
            }
            center.add(UNNotificationRequest(identifier: "Daybook." + id, content: content, trigger: trigger))
        }
        if let fast = book.activeFast {
            let delay = DaybookDate.instant(fast.startEpochMillis + fast.targetSeconds * 1000).timeIntervalSinceNow
            if book.settings.nudgeGoal && delay > 0 { add("goal", "Fasting goal reached", UNTimeIntervalNotificationTrigger(timeInterval: max(1, delay), repeats: false)) }
            return
        }
        guard book.settings.scheduleSet else { return }
        for (i, day) in DaybookDate.weekdays.enumerated() where book.settings.fastDays.contains(day) {
            func weekly(_ minutes: Int) -> UNCalendarNotificationTrigger {
                let minute = (minutes + 1440) % 1440
                let weekday = ((i + 1 + (minutes < 0 ? -1 : 0)) % 7) + 1
                let date = DateComponents(hour: minute / 60, minute: minute % 60, weekday: weekday)
                return UNCalendarNotificationTrigger(dateMatching: date, repeats: true)
            }
            if book.settings.nudgeLastMeal { add("meal-" + day, "Last meal soon", weekly(book.settings.fastStartMinute - 30)) }
            if book.settings.nudgeBegin { add("begin-" + day, "Time to begin your fast", weekly(book.settings.fastStartMinute), weekday: day) }
        }
    }
}
