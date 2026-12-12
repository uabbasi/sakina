import SwiftUI
#if canImport(SakinaCore)
import SakinaCore
#endif

struct DaybookGoals: View {
    @ObservedObject var store: DaybookStore
    @Environment(\.dismiss) private var dismiss
    @State private var edit: DaybookGoal?
    var book: DaybookJournal { store.journal }
    var body: some View {
        NavigationStack {
            List {
                Button("Add goal") {
                    var g = DaybookGoal()
                    g.uid = DaybookID.new()
                    g.startDate = DaybookDate.key(.now)
                    g.weekdays = DaybookDate.weekdays
                    edit = g
                }
                ForEach([false, true], id: \.self) { ended in
                    Section(ended ? "Ended goals" : "Active goals") {
                        ForEach(book.mood.goals.filter { ($0.archived || ($0.endDate ?? "9999") < DaybookDate.key(.now)) == ended }.sorted { $0.order < $1.order }) { goal in
                            DisclosureGroup(book.goalName(goal)) {
                                let periods = book.periods(for: goal)
                                let latest = periods.suffix(13)
                                let unit = goal.repeat == "monthly" ? "months" : "weeks"
                                let longest = periods.reduce((0, 0)) { pair, period in
                                    let run = period.met ? pair.0 + 1 : 0
                                    return (run, max(pair.1, run))
                                }.1
                                Text("\(goal.repeat.capitalized) · \(goal.startDate)\(goal.endDate.map { " – " + $0 } ?? "")")
                                if !goal.note.isEmpty { Text(goal.note) }
                                LabeledContent("Met", value: "\(latest.filter(\.met).count) of \(latest.filter { $0.met || $0.finished }.count) \(unit)")
                                LabeledContent("Longest run", value: "\(longest) \(unit)")
                                ForEach(latest.reversed()) { period in
                                    LabeledContent(period.id.formatted(date: .abbreviated, time: .omitted), value: "\(period.done) of \(period.needed)")
                                }
                                Button(ended ? "Start again" : "Edit goal") {
                                    var g = goal
                                    if ended {
                                        g.uid = DaybookID.new()
                                        g.createdEpochMillis = 0
                                        g.archived = false
                                        g.startDate = DaybookDate.key(.now)
                                        g.endDate = nil
                                    }
                                    edit = g
                                }
                            }
                        }
                    }
                }
            }.navigationTitle("Goals").toolbar { Button("Done") { dismiss() } }
        }
        .sheet(item: $edit) { DaybookGoalEditor(store: store, original: $0) }
        #if os(macOS)
        .frame(minWidth: 440, minHeight: 450)
        #endif
    }
}

struct DaybookGoalEditor: View {
    @ObservedObject var store: DaybookStore
    @Environment(\.dismiss) private var dismiss
    @State private var goal: DaybookGoal
    @State private var showToday: Bool
    init(store: DaybookStore, original: DaybookGoal?) {
        self.store = store
        var g = original ?? DaybookGoal()
        if g.uid.isEmpty { g.uid = DaybookID.new(); g.startDate = DaybookDate.key(.now); g.weekdays = DaybookDate.weekdays }
        _goal = State(initialValue: g)
        _showToday = State(initialValue: !store.journal.settings.goalsHiddenFromToday.contains(g.uid))
    }
    var body: some View {
        DaybookForm(store: store, title: goal.createdEpochMillis == 0 ? "Add goal" : "Edit goal", submit: save) {
            Picker("Activity", selection: $goal.activityUid) {
                Text("Choose an activity").tag("")
                ForEach(store.journal.mood.activities.filter { !$0.archived || $0.uid == goal.activityUid }.sorted { $0.name < $1.name }) { Text($0.name).tag($0.uid) }
            }
            TextField("Goal name (optional)", text: $goal.name)
            Picker("Repeat", selection: $goal.repeat) {
                ForEach(["daily", "weekly", "monthly"], id: \.self) { Text($0.capitalized).tag($0) }
            }
            if goal.repeat == "daily" {
                ForEach(DaybookDate.weekdays, id: \.self) { day in
                    Toggle(day.capitalized, isOn: Binding(get: { goal.weekdays.contains(day) }, set: { on in
                        goal.weekdays.removeAll { $0 == day }
                        if on { goal.weekdays.append(day) }
                    }))
                }
            } else {
                Stepper("\(goal.times) days per \(goal.repeat == "weekly" ? "week" : "month")", value: $goal.times, in: 1...(goal.repeat == "weekly" ? 6 : 31))
            }
            DatePicker("Start", selection: Binding(get: { DaybookDate.date(goal.startDate) ?? .now }, set: { goal.startDate = DaybookDate.key($0) }), displayedComponents: .date)
            Toggle("Set an end date", isOn: Binding(get: { goal.endDate != nil }, set: { goal.endDate = $0 ? max(goal.startDate, DaybookDate.key(.now)) : nil }))
            if let end = goal.endDate {
                DatePicker("End", selection: Binding(get: { DaybookDate.date(end) ?? .now }, set: { goal.endDate = DaybookDate.key($0) }), displayedComponents: .date)
            }
            TextField("Note", text: $goal.note, axis: .vertical)
            Toggle("Show on Today", isOn: $showToday)
            if goal.createdEpochMillis != 0 && !goal.archived {
                DaybookDelete(title: "End goal and keep its history") {
                    goal.archived = true
                    goal.endDate = max(goal.startDate, DaybookDate.key(.now))
                    if save() { dismiss() }
                }
            }
        }
    }
    func save() -> Bool {
        store.change { book in
            try book.saveGoal(goal)
            book.settings.goalsHiddenFromToday.removeAll { $0 == goal.uid }
            if !showToday { book.settings.goalsHiddenFromToday.append(goal.uid) }
        }
    }
}
