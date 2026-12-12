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

    private static let meadow = Bundle.main.url(forResource: "landscape", withExtension: "jpg")
        .flatMap { UIImage(contentsOfFile: $0.path) }

    private var scheduledFast: Date? {
        let settings = daybook.journal.settings
        let weekday = DaybookDate.weekdays[(DaybookDate.calendar.component(.weekday, from: now) + 5) % 7]
        guard settings.scheduleSet, settings.fastDays.contains(weekday) else { return nil }
        return DaybookDate.date(DaybookDate.key(now), minute: settings.fastStartMinute)
    }

    private var plan: DailyRhythm {
        let local = (phone.snapshot?.tasks ?? []).filter { !$0.completed }.map { RhythmTask.vault($0, now: now) }
        return DailyRhythm.make(now: now, events: agenda.rhythmEvents, tasks: local + reminders.rhythmTasks,
                                calendarCovered: agenda.rhythmCalendarCovered)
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
                .background {
                    GeometryReader { size in
                        ZStack {
                            if let meadow = Self.meadow {
                                Image(uiImage: meadow).resizable().scaledToFill()
                                    .frame(width: size.size.width, height: size.size.height).clipped()
                            }
                            LinearGradient(colors: [.black.opacity(0.12), .black.opacity(0.74)], startPoint: .top, endPoint: .bottom)
                        }
                    }
                }
                .accessibilityElement(children: .combine)
                .listRowInsets(EdgeInsets())
            }
            if let fast = daybook.journal.activeFast {
                Section("Daybook") {
                    let target = DaybookDate.instant(fast.startEpochMillis).addingTimeInterval(Double(fast.targetSeconds))
                    LabeledContent("Active fast", value: fast.planName)
                    LabeledContent(target <= now ? "Target reached" : "Target time",
                                   value: target.formatted(date: .abbreviated, time: .shortened))
                }
            } else if let start = scheduledFast {
                Section("Daybook") { LabeledContent("Scheduled fast", value: start.formatted(date: .omitted, time: .shortened)) }
            }
            Section("Day plan") {
                if let step = plan.step {
                    VStack(alignment: .leading, spacing: 5) {
                        Text(step.task.title).font(.headline)
                        Text(step.start.formatted(date: .omitted, time: .shortened) + " – " + step.end.formatted(date: .omitted, time: .shortened))
                        Text(step.reason).font(.subheadline).foregroundStyle(.secondary)
                    }
                } else if let ahead = plan.dueToday.first ?? plan.ahead {
                    Label(ahead.title, systemImage: "list.bullet").font(.headline)
                    Text(agenda.rhythmCalendarCovered ? "No 15-minute block fits the remaining planning window." : "Connect Apple Calendar in Settings to find a time for this task.")
                        .font(.subheadline).foregroundStyle(.secondary)
                } else {
                    Text("Add a task or select a Reminders list to start planning.").foregroundStyle(.secondary)
                }
            }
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
        .onReceive(Timer.publish(every: 60, on: .main, in: .common).autoconnect()) { date in
            if !Calendar.current.isDate(now, inSameDayAs: date) { agenda.refresh(); reminders.refresh() }
            now = date
        }
        .refreshable { now = .now; agenda.refresh(); reminders.refresh(); await phone.reload() }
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
            do {
                passages = try await phone.workspace.prepPassages(for: title)
                status = "No matching notes in this folder."
            } catch { status = error.localizedDescription }
        }
    }
}
