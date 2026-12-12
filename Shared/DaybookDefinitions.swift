import SwiftUI
#if canImport(SakinaCore)
import SakinaCore
#endif

struct DaybookDefinitions: View {
    @ObservedObject var store: DaybookStore
    @Environment(\.dismiss) private var dismiss
    @State private var kind = "Activities"
    @State private var name = ""
    @State private var group = ""
    @State private var level = 3
    @State private var type = "number"
    @State private var minimum = 1
    @State private var maximum = 10
    @State private var steps = ""
    @State private var unit = ""
    @State private var metric = "average"
    @State private var editID: String?
    var book: DaybookJournal { store.journal }

    var body: some View {
        NavigationStack {
            Form {
                Picker("Manage", selection: $kind) {
                    ForEach(["Activities", "Groups", "Moods", "Scales"], id: \.self) { Text($0).tag($0) }
                }.pickerStyle(.segmented)
                Section(editID == nil ? "Add" : "Edit") {
                    TextField("Name", text: $name)
                    if kind == "Activities" {
                        Picker("Group", selection: $group) {
                            Text("Other").tag("")
                            ForEach(book.mood.groups.filter { !$0.archived }) { Text($0.name).tag($0.uid) }
                        }
                    }
                    if kind == "Moods" { Stepper("Level \(level) of 5", value: $level, in: 1...5) }
                    if kind == "Scales" {
                        Picker("Scale type", selection: $type) {
                            ForEach(["number", "text", "time"], id: \.self) { Text($0.capitalized).tag($0) }
                        }.disabled(editID != nil)
                        if type == "number" {
                            TextField("Minimum", value: $minimum, format: .number)
                            TextField("Maximum", value: $maximum, format: .number)
                            TextField("Unit", text: $unit)
                        }
                        if type == "text" { TextField("Step labels, separated by commas", text: $steps) }
                        Picker("Summary", selection: $metric) { Text("Average").tag("average"); Text("Sum").tag("sum") }
                    }
                    Button(editID == nil ? "Add" : "Save", action: save)
                        .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    if editID != nil { Button("Cancel edit", action: reset) }
                }
                Section(kind) {
                    ForEach(rows, id: \.id) { r in
                        HStack {
                            Button { edit(r.id) } label: { Text(r.name) }.buttonStyle(.plain)
                            Spacer()
                            if r.canArchive {
                                Button(r.archived ? "Restore" : "Archive") { archive(r.id, !r.archived) }
                                    .font(.caption)
                            }
                        }
                    }
                }
            }.formStyle(.grouped).navigationTitle("Journal settings").toolbar { Button("Done") { dismiss() } }
        }
        .onChange(of: kind) { _, _ in reset() }
        .alert("Daybook", isPresented: Binding(get: { store.message != nil }, set: { if !$0 { store.message = nil } })) {
            Button("OK") { store.message = nil }
        } message: { Text(store.message ?? "") }
        #if os(macOS)
        .frame(minWidth: 460, minHeight: 460)
        #endif
    }
    private struct Row { var id: String; var name: String; var archived: Bool; var canArchive = true }
    private var rows: [Row] {
        switch kind {
        case "Groups": return book.mood.groups.map { Row(id: $0.uid, name: $0.name, archived: $0.archived) }
        case "Moods": return book.mood.moods.map { Row(id: $0.uid, name: $0.name, archived: $0.archived, canArchive: !$0.isDefault) }
        case "Scales": return book.mood.scales.map { Row(id: $0.uid, name: $0.name, archived: $0.archived) }
        default: return book.mood.activities.map { Row(id: $0.uid, name: $0.name, archived: $0.archived) }
        }
    }
    func edit(_ id: String) {
        editID = id
        name = rows.first { $0.id == id }?.name ?? ""
        if let a = book.mood.activities.first(where: { $0.uid == id }) { group = a.groupUid }
        if let m = book.mood.moods.first(where: { $0.uid == id }) { level = m.level }
        if let s = book.mood.scales.first(where: { $0.uid == id }) {
            type = s.type; minimum = s.min ?? 1; maximum = s.max ?? 10; steps = s.steps.joined(separator: ", "); unit = s.unit ?? ""; metric = s.metric
        }
    }
    func reset() { editID = nil; name = ""; group = ""; level = 3; type = "number"; minimum = 1; maximum = 10; steps = ""; unit = ""; metric = "average" }
    func archive(_ id: String, _ archived: Bool) {
        store.change { b in
            let now = DaybookDate.millis()
            switch kind {
            case "Groups": if let i = b.mood.groups.firstIndex(where: { $0.uid == id }) { b.mood.groups[i].archived = archived; b.mood.groups[i].updatedEpochMillis = now }
            case "Moods": if let i = b.mood.moods.firstIndex(where: { $0.uid == id }), !b.mood.moods[i].isDefault { b.mood.moods[i].archived = archived; b.mood.moods[i].updatedEpochMillis = now }
            case "Scales": if let i = b.mood.scales.firstIndex(where: { $0.uid == id }) { b.mood.scales[i].archived = archived; b.mood.scales[i].updatedEpochMillis = now }
            default: if let i = b.mood.activities.firstIndex(where: { $0.uid == id }) { b.mood.activities[i].archived = archived; b.mood.activities[i].updatedEpochMillis = now }
            }
        }
    }
    func save() {
        let id = editID ?? DaybookID.new()
        let title = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let now = DaybookDate.millis()
        let saved = store.change { b in
            guard (1...40).contains(title.count) else { throw DaybookError("Use a name of 1 to 40 characters.") }
            switch kind {
            case "Groups":
                var g = b.mood.groups.first { $0.uid == id } ?? DaybookGroup()
                g.uid = id; g.name = title; g.updatedEpochMillis = now
                if g.createdEpochMillis == 0 { g.createdEpochMillis = now }
                b.mood.groups.removeAll { $0.uid == id }
                b.mood.groups.append(g)
            case "Moods":
                guard title.count <= 30 else { throw DaybookError("Mood names can have up to 30 characters.") }
                var m = b.mood.moods.first { $0.uid == id } ?? DaybookMood()
                m.uid = id; m.name = title; m.level = m.isDefault ? m.level : level; m.updatedEpochMillis = now
                if m.createdEpochMillis == 0 { m.createdEpochMillis = now }
                b.mood.moods.removeAll { $0.uid == id }
                b.mood.moods.append(m)
            case "Scales":
                var s = b.mood.scales.first { $0.uid == id } ?? DaybookScale()
                s.uid = id; s.name = title; s.type = type; s.metric = metric; s.updatedEpochMillis = now
                s.min = type == "number" ? minimum : nil; s.max = type == "number" ? maximum : nil
                s.unit = type == "number" ? unit : nil
                s.steps = type == "text" ? steps.components(separatedBy: ",").map { $0.trimmingCharacters(in: .whitespaces) } : []
                guard s.validDefinition, let range = s.range else { throw DaybookError("Use a name of 1–22 letters and spaces. Number scales need a range within 0–10,000 and a unit up to 10 letters. Text scales need 3–10 labels without numbers, colons or vertical bars.") }
                guard b.mood.entries.compactMap({ $0.scaleValues[id] }).allSatisfy(range.contains) else { throw DaybookError("This range would exclude a value in your history.") }
                if s.createdEpochMillis == 0 { s.createdEpochMillis = now }
                b.mood.scales.removeAll { $0.uid == id }
                b.mood.scales.append(s)
            default:
                guard !title.contains("|"), !b.mood.activities.contains(where: { $0.uid != id && $0.name.caseInsensitiveCompare(title) == .orderedSame }) else { throw DaybookError("Use a unique activity name without a vertical bar.") }
                var a = b.mood.activities.first { $0.uid == id } ?? DaybookActivity()
                let other = DaybookGroup.named("Other")
                if group.isEmpty && !b.mood.groups.contains(where: { $0.uid == other.uid }) { b.mood.groups.append(other) }
                a.uid = id; a.name = title; a.groupUid = group.isEmpty ? other.uid : group; a.updatedEpochMillis = now
                if a.createdEpochMillis == 0 { a.createdEpochMillis = now }
                b.mood.activities.removeAll { $0.uid == id }
                b.mood.activities.append(a)
            }
        }
        if saved { reset() }
    }
}
