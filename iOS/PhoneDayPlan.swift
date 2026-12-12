import SakinaCore
import SwiftUI

struct PhoneDayPlan: View {
    let now: Date
    let events: [RhythmEvent]
    let tasks: [RhythmTask]
    let calendarCovered: Bool
    let source: String
    let example: Bool
    let allPhoneTasksComplete: Bool
    @AppStorage private var saved: Data
    @State private var issue: String?

    private struct Slot: Codable, Identifiable {
        let id: String
        let start: Date
        let end: Date
    }
    private struct Choices: Codable {
        let scope: String
        var added: [Slot] = []
        var dismissed: Set<String> = []
    }

    init(now: Date, events: [RhythmEvent], tasks: [RhythmTask], calendarCovered: Bool, source: String, example: Bool, allPhoneTasksComplete: Bool = false) {
        self.now = now
        self.events = events
        self.tasks = tasks
        self.calendarCovered = calendarCovered
        self.source = source
        self.example = example
        self.allPhoneTasksComplete = allPhoneTasksComplete
        _saved = AppStorage(wrappedValue: Data(), example ? "iphoneExampleDayPlan" : "iphonePersonalDayPlan")
    }

    private func key(_ task: RhythmTask) -> String { task.source + "|" + task.id }
    private var scope: String { DaybookDate.key(now) + "|" + source }
    private var choices: Choices {
        guard let data = try? JSONDecoder().decode(Choices.self, from: saved), data.scope == scope else { return Choices(scope: scope) }
        return data
    }
    private var accepted: [Slot] {
        guard calendarCovered else { return [] }
        let live = Set(tasks.map(key))
        return choices.added.filter { live.contains($0.id) }
    }
    private var proposed: RhythmStep? {
        let occupied = accepted.map { RhythmEvent(id: $0.id, title: "Your day plan", start: $0.start, end: $0.end, source: "Your day plan") }
        let unavailable = choices.dismissed.union(accepted.map(\.id))
        return DailyRhythm.make(now: now, events: events + occupied, tasks: tasks.filter { !unavailable.contains(key($0)) },
                                calendarCovered: calendarCovered).step
    }

    var body: some View {
        let brief = DailyRhythm.make(now: now, events: events, tasks: tasks, calendarCovered: calendarCovered)
        if !brief.dueToday.isEmpty {
            Section("Due today") {
                ForEach(brief.dueToday) { task in
                    VStack(alignment: .leading) {
                        Text(task.title)
                        Text([task.source, task.allDay ? nil : task.due?.formatted(date: .omitted, time: .shortened)].compactMap { $0 }.joined(separator: " · "))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
        }
        Section("Day plan") {
            ForEach(accepted) { slot in
                if let task = tasks.first(where: { key($0) == slot.id }) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(task.title).font(.headline)
                        Text(range(slot.start, slot.end)).font(.subheadline)
                        Button("Remove from plan") { change { $0.added.removeAll { $0.id == slot.id } } }
                    }
                }
            }
            if let step = proposed {
                VStack(alignment: .leading, spacing: 6) {
                    Text(step.task.title).font(.headline)
                    Text(range(step.start, step.end))
                    Text(step.reason).font(.subheadline).foregroundStyle(.secondary)
                }
                Button("Add to day plan") {
                    change { $0.added.append(Slot(id: key(step.task), start: step.start, end: step.end)) }
                }
                Button("Dismiss suggestion") { change { $0.dismissed.insert(key(step.task)) } }
                Text("Blocks you add are saved in Sakina for today.").font(.footnote).foregroundStyle(.secondary)
            } else if allPhoneTasksComplete && tasks.isEmpty {
                Text("All phone tasks are complete.").foregroundStyle(.secondary)
            } else if !calendarCovered {
                Text(tasks.isEmpty ? "Add a task or select a Reminders list to start planning." : "Connect Apple Calendar in Settings to find a time for a task.")
                    .foregroundStyle(.secondary)
            } else if accepted.isEmpty && choices.dismissed.isEmpty {
                Text(tasks.isEmpty ? "No open tasks to plan." : "No 15-minute block fits the remaining planning window.").foregroundStyle(.secondary)
            }
            if !choices.dismissed.isEmpty { Button("Restore dismissed suggestions") { change { $0.dismissed.removeAll() } } }
            if example && (!choices.added.isEmpty || !choices.dismissed.isEmpty) {
                Button("Reset example plan") { change { $0 = Choices(scope: scope) } }
            }
            if let issue { Text(issue) }
        }
        .onChange(of: scope) { _, new in
            if (try? JSONDecoder().decode(Choices.self, from: saved).scope) != new { saved = Data() }
        }
    }

    private func range(_ start: Date, _ end: Date) -> String {
        start.formatted(date: .omitted, time: .shortened) + " – " + end.formatted(date: .omitted, time: .shortened)
    }

    private func change(_ edit: (inout Choices) -> Void) {
        var next = choices
        edit(&next)
        do { saved = try JSONEncoder().encode(next); issue = nil }
        catch { issue = error.localizedDescription }
    }
}

struct PhoneExampleDay: View {
    @State private var prepared = Date.now

    var body: some View {
        let fixture = DailyRhythm.example(now: prepared)
        let brief = DailyRhythm.make(now: fixture.now, events: fixture.events, tasks: fixture.tasks, calendarCovered: true)
        List {
            Section("Morning brief · Fictional example") {
                if let event = brief.next {
                    LabeledContent("Up next", value: event.title + " · " + event.start.formatted(date: .omitted, time: .shortened))
                }
                if let next = brief.ahead { LabeledContent("Coming up", value: next.title) }
                Text("Example time " + fixture.now.formatted(date: .omitted, time: .shortened)).font(.caption)
                LabeledContent("Prepared", value: prepared.formatted(date: .omitted, time: .shortened))
                Button("Refresh example brief") { prepared = .now }
            }
            PhoneDayPlan(now: fixture.now, events: fixture.events, tasks: fixture.tasks, calendarCovered: true,
                         source: "example", example: true)
            Section("Meeting prep") {
                if let event = brief.next { Text(event.title).font(.headline) }
                ForEach(fixture.notes) { passage in
                    NavigationLink {
                        ScrollView { Text(passage.text).textSelection(.enabled).padding() }.navigationTitle(passage.title)
                    } label: { Label(passage.title, systemImage: "doc.text") }
                }
            }
        }.navigationTitle("Example day")
    }
}
