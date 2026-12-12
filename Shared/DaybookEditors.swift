import SwiftUI
#if canImport(SakinaCore)
import SakinaCore
#endif

func daybookPlainNote(_ html: String) -> String {
    var text = html.replacingOccurrences(of: #"(?i)<br\s*/?>|</(?:p|div)>"#, with: "\n", options: .regularExpression)
    text = text.replacingOccurrences(of: #"(?i)<li(?:\s[^>]*)?>"#, with: "• ", options: .regularExpression)
    text = text.replacingOccurrences(of: #"</?[a-zA-Z][^<>]*>"#, with: "", options: .regularExpression)
    for (encoded, plain) in [("&nbsp;", " "), ("&quot;", "\""), ("&#39;", "'"), ("&apos;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")] {
        text = text.replacingOccurrences(of: encoded, with: plain)
    }
    return text
}

struct DaybookForm<Content: View>: View {
    @Environment(\.dismiss) private var dismiss
    @ObservedObject var store: DaybookStore
    let title: String
    let submit: () -> Bool
    @ViewBuilder var content: () -> Content
    var body: some View {
        NavigationStack {
            Form { content() }
                .formStyle(.grouped)
                .navigationTitle(title)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                    ToolbarItem(placement: .confirmationAction) { Button("Save") { if submit() { dismiss() } } }
                }
        }
        #if os(macOS)
        .frame(minWidth: 440, idealWidth: 540, minHeight: 430, idealHeight: 620)
        #endif
        .alert("Daybook", isPresented: Binding(get: { store.message != nil }, set: { if !$0 { store.message = nil } })) {
            Button("OK") { store.message = nil }
        } message: { Text(store.message ?? "") }
    }
}

struct DaybookDelete: View {
    let title: String
    let action: () -> Void
    @State private var asking = false
    var body: some View {
        Button(title, role: .destructive) { asking = true }
            .confirmationDialog(title + "?", isPresented: $asking) {
                Button(title, role: .destructive, action: action)
                Button("Cancel", role: .cancel) {}
            }
    }
}

struct DaybookEntryEditor: View {
    @ObservedObject var store: DaybookStore
    @Environment(\.dismiss) private var dismiss
    @State private var entry: DaybookEntry
    @State private var moment: Date
    @State private var note: String
    @State private var newActivity = ""
    @State private var extra: [DaybookActivity] = []
    @State private var search = ""

    init(store: DaybookStore, entry: DaybookEntry) {
        self.store = store
        _entry = State(initialValue: entry)
        _moment = State(initialValue: DaybookDate.date(entry.date, minute: entry.minuteOfDay) ?? Date())
        _note = State(initialValue: daybookPlainNote(entry.noteHtml))
    }
    var book: DaybookJournal { store.journal }
    var body: some View {
        DaybookForm(store: store, title: entry.createdEpochMillis == 0 ? "Log mood" : "Mood entry", submit: save) {
            Section {
                DatePicker("When", selection: $moment, in: ...Date())
                Picker("Mood", selection: $entry.moodUid) {
                    Text("Choose mood").tag("")
                    ForEach(book.mood.moods.filter { !$0.archived || $0.uid == entry.moodUid }.sorted { ($0.level, -$0.order) > ($1.level, -$1.order) }) {
                        Text($0.name).tag($0.uid)
                    }
                }
                Toggle("Favorite", isOn: $entry.favorite)
            }
            Section("Activities") {
                TextField("Find an activity", text: $search)
                activityChoices
                HStack {
                    TextField("New activity", text: $newActivity)
                    Button("Add", action: addActivity).disabled(newActivity.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            ForEach(book.mood.scales.filter { !$0.archived || entry.scaleValues[$0.uid] != nil }.sorted { $0.order < $1.order }) { scale in
                if let range = scale.range {
                    Section(scale.name) {
                        Toggle("Include \(scale.name)", isOn: Binding(get: { entry.scaleValues[scale.uid] != nil }, set: {
                            entry.scaleValues[scale.uid] = $0 ? range.lowerBound : nil
                        }))
                        if let value = entry.scaleValues[scale.uid] {
                            let binding = Binding(get: { entry.scaleValues[scale.uid] ?? range.lowerBound }, set: { entry.scaleValues[scale.uid] = $0 })
                            if scale.type == "text" {
                                Picker(scale.name, selection: binding) { ForEach(Array(range), id: \.self) { Text(scale.label($0)).tag($0) } }
                            } else {
                                TextField(scale.type == "time" ? "Minutes" : scale.name, value: binding, format: .number)
                                Stepper(scale.label(value), value: binding, in: range)
                            }
                        }
                    }
                }
            }
            Section("Note") {
                TextField("Title", text: $entry.noteTitle)
                TextField("Write a note", text: $note, axis: .vertical).lineLimit(3...15)
            }
            if entry.createdEpochMillis != 0 {
                DaybookDelete(title: "Delete entry") {
                    if store.change({ $0.mood.entries.removeAll { $0.uid == entry.uid } }) { dismiss() }
                }
            }
        }
    }

    var activityChoices: some View {
        let groups = Dictionary(book.mood.groups.map { ($0.uid, $0) }, uniquingKeysWith: { a, _ in a })
        let counts = book.settings.activitySort == "count" ? Dictionary(grouping: book.mood.entries.flatMap(\.activityUids), by: { $0 }).mapValues(\.count) : [:]
        let all = (book.mood.activities + extra).filter {
            (entry.activityUids.contains($0.uid) || (!$0.archived && groups[$0.groupUid]?.archived != true)) &&
            (search.isEmpty || $0.name.localizedCaseInsensitiveContains(search))
        }.sorted { a, b in
            if book.settings.activitySort == "az" { return a.name.localizedCaseInsensitiveCompare(b.name) == .orderedAscending }
            if book.settings.activitySort == "count", counts[a.uid, default: 0] != counts[b.uid, default: 0] { return counts[a.uid, default: 0] > counts[b.uid, default: 0] }
            return (groups[a.groupUid]?.order ?? 0, a.order, a.name) < (groups[b.groupUid]?.order ?? 0, b.order, b.name)
        }
        return ForEach(all) { activity in
            Toggle(isOn: Binding(get: { entry.activityUids.contains(activity.uid) }, set: { on in
                entry.activityUids.removeAll { $0 == activity.uid }
                if on { entry.activityUids.append(activity.uid) }
            })) {
                VStack(alignment: .leading) {
                    Text(activity.name)
                    if book.settings.showGroups, let group = groups[activity.groupUid] { Text(group.name).font(.caption).foregroundStyle(.secondary) }
                }
            }
        }
    }
    func addActivity() {
        let name = newActivity.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...40).contains(name.count), !name.contains("|"), !(book.mood.activities + extra).contains(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) else {
            store.message = "Give the activity a unique name up to 40 characters, without a vertical bar."
            return
        }
        var a = DaybookActivity()
        a.uid = DaybookID.new()
        a.name = name
        a.groupUid = DaybookGroup.named("Other").uid
        a.createdEpochMillis = DaybookDate.millis()
        a.updatedEpochMillis = a.createdEpochMillis
        extra.append(a)
        entry.activityUids.append(a.uid)
        search = ""
        newActivity = ""
    }
    func save() -> Bool {
        entry.date = DaybookDate.key(moment)
        entry.minuteOfDay = DaybookDate.minute(moment)
        if note != daybookPlainNote(entry.noteHtml) {
            entry.noteHtml = note.replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;")
                .replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\n", with: "<br>")
        }
        return store.change { book in
            if !extra.isEmpty {
                let other = DaybookGroup.named("Other")
                if !book.mood.groups.contains(where: { $0.uid == other.uid }) { book.mood.groups.append(other) }
                book.mood.activities += extra
            }
            try book.saveEntry(entry)
        }
    }
}

struct DaybookFastEditor: View {
    @ObservedObject var store: DaybookStore
    @Environment(\.dismiss) private var dismiss
    let original: DaybookFast?
    @State private var start: Date
    @State private var end: Date
    @State private var name: String
    @State private var target: Int

    init(store: DaybookStore, original: DaybookFast?) {
        self.store = store
        self.original = original
        _start = State(initialValue: original.map { DaybookDate.instant($0.startEpochMillis) } ?? Date().addingTimeInterval(-16 * 3600))
        _end = State(initialValue: original.map { DaybookDate.instant($0.endEpochMillis ?? $0.startEpochMillis + $0.targetSeconds * 1000) } ?? Date())
        _name = State(initialValue: original?.planName ?? "Manual fast")
        _target = State(initialValue: Int(original?.targetSeconds ?? 57600) / 60)
    }
    var running: Bool { original != nil && original?.endEpochMillis == nil }
    var body: some View {
        DaybookForm(store: store, title: original == nil ? "Log fast" : "Edit fast", submit: save) {
            TextField("Plan name", text: $name)
            DatePicker("Start", selection: $start, in: ...Date())
            DatePicker(running ? "Goal time" : "End", selection: $end)
            if !running { TextField("Target in minutes", value: $target, format: .number) }
            if let original {
                DaybookDelete(title: "Delete fast") {
                    if store.change({ $0.sessions.removeAll { $0.startEpochMillis == original.startEpochMillis } }) { dismiss() }
                }
            }
        }
    }
    func save() -> Bool {
        var fast = original ?? DaybookFast()
        fast.startEpochMillis = DaybookDate.millis(start)
        fast.endEpochMillis = running ? nil : DaybookDate.millis(end)
        guard (30...10080).contains(target) else { store.message = "Choose a target between 30 minutes and 7 days."; return false }
        fast.targetSeconds = running ? Int64(end.timeIntervalSince(start).rounded()) : Int64(target * 60)
        let custom = running && original?.targetSeconds != fast.targetSeconds
        fast.planId = custom ? "custom" : original?.planId ?? "manual"
        fast.planName = custom ? "Custom" : name
        return store.change { try $0.saveFast(fast, replacing: original?.startEpochMillis) }
    }
}

struct DaybookWeightEditor: View {
    @ObservedObject var store: DaybookStore
    @Environment(\.dismiss) private var dismiss
    let original: DaybookWeight?
    @State private var value: Double?
    @State private var date: Date
    init(store: DaybookStore, original: DaybookWeight?) {
        self.store = store
        self.original = original
        _value = State(initialValue: original.map { store.journal.settings.displayWeight($0.weightKg) })
        _date = State(initialValue: original.map { DaybookDate.instant($0.recordedEpochMillis) } ?? Date())
    }
    var body: some View {
        DaybookForm(store: store, title: "Weigh-in", submit: {
            guard let value else { store.message = "Enter a weight."; return false }
            return store.change { try $0.saveWeight($0.settings.kilograms(value), recorded: date, replacing: original) }
        }) {
            TextField("Weight (\(store.journal.settings.weightUnit))", value: $value, format: .number)
            DatePicker("When", selection: $date, in: ...Date())
            if let original {
                DaybookDelete(title: "Delete weigh-in") {
                    if store.change({ $0.weights.removeAll { $0 == original } }) { dismiss() }
                }
            }
        }
    }
}
