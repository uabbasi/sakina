import SakinaCore
import SwiftUI

struct PhoneToday: View {
    @EnvironmentObject private var phone: PhoneWorkspace
    @EnvironmentObject private var agenda: AppleAgenda
    @EnvironmentObject private var reminders: AppleReminders
    @StateObject private var news = NewsDesk()
    @ObservedObject private var daybook = DaybookStore.shared
    @State private var adding = false
    @State private var now = Date.now
    @State private var remindersPrepared: Date?

    private var scheduledFast: Date? {
        let settings = daybook.journal.settings
        let weekday = DaybookDate.weekdays[(DaybookDate.calendar.component(.weekday, from: now) + 5) % 7]
        guard settings.scheduleSet, settings.fastDays.contains(weekday) else { return nil }
        return DaybookDate.date(DaybookDate.key(now), minute: settings.fastStartMinute)
    }

    private var plan: DailyRhythm {
        DailyRhythm.make(now: now, events: agenda.rhythmEvents, tasks: tasks,
                                calendarCovered: agenda.rhythmCalendarCovered)
    }

    private var tasks: [RhythmTask] {
        (phone.snapshot?.tasks ?? []).filter { !$0.completed }.map { RhythmTask.vault($0, now: now) } + reminders.rhythmTasks
    }

    private func refresh() async {
        now = .now
        agenda.refresh()
        reminders.refresh()
        await phone.reload()
    }

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text(now.formatted(.dateTime.weekday(.wide).month(.wide).day())).font(.subheadline.weight(.semibold))
                    Text(plan.next.map { "Up next · " + $0.title } ?? (plan.dueToday.isEmpty ? "Your daily brief" : "\(plan.dueToday.count) due today"))
                        .font(.title2.weight(.semibold))
                }
                .foregroundStyle(.white).padding(18).frame(maxWidth: .infinity, minHeight: 132, alignment: .bottomLeading)
                .background { PhoneLandscape() }
                .accessibilityElement(children: .combine)
                .listRowInsets(EdgeInsets())
            }
            if daybook.loadIssue != nil {
                Section("Daybook") { Text("Journal unavailable. Open the Daybook tab to try again.") }
            } else if let fast = daybook.journal.activeFast {
                Section("Daybook") {
                    let target = DaybookDate.instant(fast.startEpochMillis).addingTimeInterval(Double(fast.targetSeconds))
                    LabeledContent("Active fast", value: fast.planName)
                    LabeledContent(target <= now ? "Target reached" : "Target time",
                                   value: target.formatted(date: .abbreviated, time: .shortened))
                }
            } else if let start = scheduledFast {
                Section("Daybook") { LabeledContent("Scheduled fast", value: start.formatted(date: .omitted, time: .shortened)) }
            }
            Section {
                HStack {
                    if let prepared = [phone.prepared, agenda.refreshed, remindersPrepared].compactMap({ $0 }).max() {
                        Text("Prepared " + prepared.formatted(date: .omitted, time: .shortened)).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Refresh brief") { Task { await refresh() } }
                }
                NavigationLink("Explore a fictional day") { PhoneExampleDay() }
            }
            PhoneDayPlan(now: now, events: agenda.rhythmEvents, tasks: tasks, calendarCovered: agenda.rhythmCalendarCovered,
                         source: phone.grantID + "|" + (reminders.selectedListID ?? "") + "|" + String(agenda.enabled), example: false,
                         allPhoneTasksComplete: phone.snapshot?.tasks.isEmpty == false && phone.snapshot?.tasks.allSatisfy(\.completed) == true)
            Section("Today’s calendar") {
                if agenda.enabled {
                    if agenda.entries.isEmpty { Text("No events today.").foregroundStyle(.secondary) }
                    ForEach(agenda.visibleEntries(at: now)) { entry in
                        NavigationLink { PhonePrep(title: entry.title, time: entry.time) } label: {
                            VStack(alignment: .leading) { Text(entry.title); Text(entry.time).font(.caption).foregroundStyle(.secondary) }
                        }
                    }
                } else {
                    Button("Connect Apple Calendar") { Task { await agenda.connect() } }.disabled(agenda.requesting)
                    if !agenda.message.isEmpty { Text(agenda.message).font(.caption) }
                }
            }
            Section("Tasks") {
                Button { adding = true } label: { Label("Add a task", systemImage: "plus") }
                ForEach(phone.snapshot?.tasks ?? []) { task in
                    Button { Task { await phone.toggle(task) } } label: {
                        Label(task.title, systemImage: task.completed ? "checkmark.circle.fill" : "circle")
                            .strikethrough(task.completed)
                    }.foregroundStyle(.primary)
                    .accessibilityValue(task.completed ? "Completed" : "Incomplete")
                }
            }
            Section("Projects and courses") {
                NavigationLink { PhoneBoards() } label: { Label("Trello board", systemImage: "rectangle.split.3x1") }
                NavigationLink { PhoneCourses() } label: { Label("Canvas assignments", systemImage: "graduationcap") }
            }
            Section("Reading") {
                NavigationLink { PhoneQuotes() } label: { Label("Quote of the day", systemImage: "quote.opening") }
                NavigationLink {
                    ScrollView { NewsTodayView(desk: news, sample: false).padding() }.navigationTitle("News")
                } label: { Label("News brief", systemImage: "newspaper") }
            }
            if let list = reminders.selectedListName {
                Section(list + " · Reminders") {
                    if reminders.rhythmTasks.isEmpty { Text(reminders.hasLoadedSelectedList ? "No incomplete reminders." : "Reading reminders…") }
                    ForEach(reminders.rhythmTasks) { item in
                        VStack(alignment: .leading) {
                            Text(item.title)
                            if let due = item.due { Text(due.formatted(date: .abbreviated, time: item.allDay ? .omitted : .shortened)).font(.caption) }
                        }
                    }
                }
            }
        }
        .navigationTitle("Today")
        .onChange(of: reminders.rhythmTasks) { _, _ in remindersPrepared = .now }
        .onReceive(Timer.publish(every: 60, on: .main, in: .common).autoconnect()) { date in
            if !Calendar.current.isDate(now, inSameDayAs: date) { agenda.refresh(); reminders.refresh() }
            now = date
        }
        .refreshable { await refresh() }
        .sheet(isPresented: $adding) { TaskComposer(save: phone.capture) }
    }
}

struct TaskComposer: View {
    let save: (String, UUID) async throws -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var id = UUID()
    @State private var dated = false
    @State private var due = Date.now
    @State private var saving = false
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Form {
                TextField("Task", text: $title)
                Toggle("Due date", isOn: $dated)
                if dated { DatePicker("Due", selection: $due, displayedComponents: .date) }
                if let problem { Text(problem) }
            }
            .navigationTitle("New task")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        saving = true
                        let suffix = dated ? " due " + due.formatted(Date.ISO8601FormatStyle(timeZone: .current).year().month().day().dateSeparator(.dash)) : ""
                        Task {
                            defer { saving = false }
                            do { try await save(title + suffix, id); dismiss() }
                            catch { problem = error.localizedDescription }
                        }
                    }.disabled(saving || title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .interactiveDismissDisabled(saving)
        }
    }
}

private struct PhonePrep: View {
    @EnvironmentObject private var phone: PhoneWorkspace
    let title: String
    let time: String
    @State private var passages: [Passage] = []
    @State private var status = "Finding related notes…"

    var body: some View {
        List {
            Section { Text(title).font(.title3.bold()); Text(time) }
            Section("Notes for this meeting") {
                if passages.isEmpty { Text(status).foregroundStyle(.secondary) }
                ForEach(passages) { PassageRow(passage: $0) }
            }
        }
        .navigationTitle("Meeting prep")
        .task(id: ObjectIdentifier(phone.workspace)) {
            passages = []
            let current = phone.workspace
            do {
                let found = try await current.prepPassages(for: title)
                guard !Task.isCancelled, current === phone.workspace else { return }
                passages = found
                status = "No matching notes in this folder."
            } catch {
                if !Task.isCancelled, current === phone.workspace { status = error.localizedDescription }
            }
        }
    }
}
