import EventKit
import SakinaCore
import SwiftUI

@MainActor
final class AppleReminders: ObservableObject {
    struct ReminderList: Identifiable {
        let id: String
        let name: String
        var account: String? = nil
    }

    private static let selectionKey = "rhythmReminderListID"
    @Published private(set) var selectedListID = UserDefaults.standard.string(forKey: AppleReminders.selectionKey)
    @Published private(set) var lists: [ReminderList] = []
    @Published private(set) var choosingList = false
    @Published private(set) var requesting = false
    @Published private(set) var message = ""
    @Published private var tasks: [RhythmTask]?
    private lazy var store = EKEventStore()
    private var fetchRequest: Any?
    private var fetchRevision = 0

    var selectedListName: String? { hasAccess ? lists.first(where: { $0.id == selectedListID })?.name : nil }
    var hasLoadedSelectedList: Bool { selectedListName != nil && tasks != nil }
    var rhythmTasks: [RhythmTask] { hasLoadedSelectedList ? tasks ?? [] : [] }

    private var hasAccess: Bool {
        #if SAKINA_UI_TESTING
        if RhythmSourceFixture.configured { return RhythmSourceFixture.loaded?.reminderLists != nil }
        #endif
        return EKEventStore.authorizationStatus(for: .reminder) == .fullAccess
    }

    func connect() async {
        guard !requesting else { return }
        requesting = true
        defer { requesting = false }
        do {
            if !hasAccess {
                #if SAKINA_UI_TESTING
                if RhythmSourceFixture.configured {
                    message = "No Reminders lists were supplied for this test."
                    return
                }
                #endif
                guard try await store.requestFullAccessToReminders() else {
                    message = "Allow Sakina in System Settings → Privacy & Security → Reminders."
                    return
                }
            }
            choosingList = true
            refresh()
        } catch {
            message = "Couldn’t open Reminders. Try again."
        }
    }

    func selectList(_ id: String?) {
        guard id != selectedListID, id == nil || lists.contains(where: { $0.id == id }) else { return }
        cancelFetch()
        tasks = nil
        selectedListID = id
        UserDefaults.standard.set(id, forKey: Self.selectionKey)
        refresh()
    }

    func disconnect() {
        cancelFetch()
        tasks = nil
        lists = []
        selectedListID = nil
        choosingList = false
        message = ""
        UserDefaults.standard.removeObject(forKey: Self.selectionKey)
    }

    func refresh() {
        guard choosingList || selectedListID != nil else { return }
        guard hasAccess else {
            disconnect()
            message = "Reminders access has changed. Reconnect to choose a list."
            return
        }
        cancelFetch()
        choosingList = true
        message = ""
        #if SAKINA_UI_TESTING
        if RhythmSourceFixture.configured {
            let fixtureLists = RhythmSourceFixture.loaded?.reminderLists ?? []
            lists = fixtureLists.map { ReminderList(id: $0.id, name: $0.name) }
            if let id = selectedListID {
                guard let selected = fixtureLists.first(where: { $0.id == id }) else { missingList(); return }
                tasks = selected.tasks.map {
                    RhythmTask(id: $0.id, title: $0.title, due: $0.due, source: "Apple Reminders", allDay: $0.allDay ?? false)
                }
            }
            return
        }
        #endif

        let available = store.calendars(for: .reminder)
        lists = available.map { ReminderList(id: $0.calendarIdentifier, name: $0.title, account: $0.source?.title) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        guard let id = selectedListID else { return }
        guard let selected = available.first(where: { $0.calendarIdentifier == id }) else { missingList(); return }
        let predicate = store.predicateForIncompleteReminders(withDueDateStarting: nil, ending: nil, calendars: [selected])
        let revision = fetchRevision
        fetchRequest = store.fetchReminders(matching: predicate) { @Sendable [weak self] reminders in
            let result = reminders?.compactMap { Self.task(from: $0, listID: id) }
            Task { @MainActor in
                guard let self, self.fetchRevision == revision, self.selectedListID == id else { return }
                self.fetchRequest = nil
                self.tasks = self.hasAccess ? result : nil
                if result == nil { self.message = "Couldn’t read the selected Reminders list." }
            }
        }
    }

    private func cancelFetch() {
        fetchRevision += 1
        if let fetchRequest { store.cancelFetchRequest(fetchRequest) }
        fetchRequest = nil
    }

    private func missingList() {
        tasks = nil
        selectedListID = nil
        UserDefaults.standard.removeObject(forKey: Self.selectionKey)
        message = "The selected Reminders list is unavailable. Choose a list to reconnect."
    }

    nonisolated private static func task(from reminder: EKReminder, listID: String) -> RhythmTask? {
        guard !reminder.isCompleted, reminder.calendar?.calendarIdentifier == listID else { return nil }
        let components = reminder.dueDateComponents
        let allDay = components?.hour == nil
        let due = components.flatMap { components -> Date? in
            guard components.year != nil, components.month != nil, components.day != nil else { return nil }
            var civil = components
            // A date-only deadline stays on its named day when the user travels.
            civil.timeZone = allDay ? .current : components.timeZone ?? .current
            return (components.calendar ?? Calendar(identifier: .gregorian)).date(from: civil)
        }
        let title = reminder.title?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return RhythmTask(id: reminder.calendarItemIdentifier, title: title.isEmpty ? "Untitled reminder" : title,
                          due: due, source: "Apple Reminders", allDay: due != nil && allDay)
    }
}

struct AppleRemindersSetup: View {
    @ObservedObject var reminders: AppleReminders

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Apple Reminders").font(.title3.weight(.semibold))
            Text("Choose one list for Today. macOS asks for full Reminders access. Sakina only reads incomplete reminders from the list you choose.")
                .font(.callout).foregroundStyle(.secondary)
            if reminders.choosingList {
                if reminders.lists.isEmpty {
                    Text("There are no Reminders lists available on this Mac.").font(.callout)
                } else {
                    Picker("Reminders list", selection: Binding(get: { reminders.selectedListID }, set: reminders.selectList)) {
                        Text("Choose a list").tag(String?.none)
                        ForEach(reminders.lists) { list in
                            Text(list.account.map { list.name + " · " + $0 } ?? list.name).tag(Optional(list.id))
                        }
                    }.accessibilityIdentifier("reminders.list")
                }
                Button("Disconnect Reminders", action: reminders.disconnect)
            } else {
                Button(reminders.requesting ? "Requesting access…" : "Allow Reminders Access") {
                    Task { await reminders.connect() }
                }.buttonStyle(.borderedProminent).disabled(reminders.requesting)
            }
            if !reminders.message.isEmpty { Text(reminders.message).font(.callout) }
        }.onAppear { reminders.refresh() }
    }
}

#if SAKINA_UI_TESTING
struct RhythmSourceFixture: Decodable {
    struct Event: Decodable {
        let id: String
        let title: String
        let start: Date
        let end: Date?
        let allDay: Bool?
        let busy: Bool?
    }

    struct ReminderList: Decodable {
        struct Reminder: Decodable {
            let id: String
            let title: String
            let due: Date?
            let allDay: Bool?
        }
        let id: String
        let name: String
        let tasks: [Reminder]
    }

    let calendar: [Event]?
    let reminderLists: [ReminderList]?

    private static let json = ProcessInfo.processInfo.environment["SAKINA_RHYTHM_FIXTURE_JSON"]
    private static let path = ProcessInfo.processInfo.environment["SAKINA_RHYTHM_CALENDAR_FIXTURE"]
    static let configured = json != nil || path != nil
    static let loaded: Self? = {
        let data = json.map { Data($0.utf8) } ?? path.flatMap { try? Data(contentsOf: URL(fileURLWithPath: $0)) }
        guard let data else { return nil }
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return try? decoder.decode(Self.self, from: data)
    }()
}
#endif
