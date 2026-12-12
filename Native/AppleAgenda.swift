#if os(macOS)
import AppKit
#endif
import EventKit
import SakinaCore
import SwiftUI

@MainActor
final class AppleAgenda: ObservableObject {
    struct Entry: Identifiable {
        let id: String
        let time: String
        let title: String
        let start: Date?
        let rhythm: RhythmEvent?
    }
    @Published private(set) var enabled: Bool
    @Published private(set) var entries: [Entry] = []
    @Published private(set) var refreshed: Date?
    @Published private(set) var message = ""
    @Published private(set) var requesting = false
    private lazy var store = EKEventStore()

    init() {
        #if SAKINA_UI_TESTING
        if RhythmSourceFixture.configured {
            enabled = RhythmSourceFixture.loaded?.calendar != nil
            return
        }
        #endif
        enabled = UserDefaults.standard.bool(forKey: "showAppleCalendar")
    }

    var rhythmCalendarCovered: Bool {
        enabled && hasAccess && refreshed.map { Calendar.current.isDateInToday($0) } == true
    }

    var rhythmEvents: [RhythmEvent] { rhythmCalendarCovered ? entries.compactMap(\.rhythm) : [] }

    private var hasAccess: Bool {
        #if SAKINA_UI_TESTING
        if RhythmSourceFixture.configured { return RhythmSourceFixture.loaded?.calendar != nil }
        #endif
        return EKEventStore.authorizationStatus(for: .event) == .fullAccess
    }

    func connect() async {
        guard !requesting else { return }
        requesting = true
        defer { requesting = false }
        do {
            if !hasAccess {
                #if SAKINA_UI_TESTING
                if RhythmSourceFixture.configured { return }
                #endif
                guard try await store.requestFullAccessToEvents() else {
                    message = "To use Apple Calendar, allow access in System Settings under Privacy & Security → Calendars."
                    return
                }
            }
            enabled = true
            UserDefaults.standard.set(true, forKey: "showAppleCalendar")
            refresh()
        } catch { message = error.localizedDescription }
    }

    func disconnect() {
        enabled = false
        UserDefaults.standard.removeObject(forKey: "showAppleCalendar")
        entries = []
        refreshed = nil
        message = ""
    }

    func refresh() {
        guard enabled else { return }
        guard hasAccess else {
            disconnect()
            message = "Calendar access has changed. Connect again to show upcoming events."
            return
        }
        let now = Date.now
        guard let day = Calendar.current.dateInterval(of: .day, for: now) else { return }
        #if SAKINA_UI_TESTING
        if let fixture = RhythmSourceFixture.loaded?.calendar {
            entries = fixture.sorted { $0.start < $1.start }.map { event in
                let allDay = event.allDay ?? false
                let rhythm = RhythmEvent(id: event.id, title: event.title, start: event.start, end: event.end,
                                         source: "Apple Calendar", allDay: allDay, busy: event.busy ?? true)
                return Entry(id: event.id, time: allDay ? "All day" : event.start.formatted(date: .omitted, time: .shortened),
                             title: event.title, start: allDay ? nil : event.start, rhythm: rhythm)
            }
            refreshed = now
            message = ""
            return
        }
        #endif
        let events = store.events(matching: store.predicateForEvents(withStart: day.start, end: day.end, calendars: nil))
            .sorted { $0.startDate < $1.startDate }
        entries = events.enumerated().map { index, event in
            let title = event.title ?? "Untitled event"
            let declined = event.attendees?.contains { $0.isCurrentUser && $0.participantStatus == .declined } == true
            let rhythm = event.status == .canceled || declined ? nil : RhythmEvent(
                id: (event.eventIdentifier ?? String(index)) + "-" + String(event.startDate.timeIntervalSinceReferenceDate),
                title: title, start: event.startDate, end: event.endDate, source: "Apple Calendar",
                allDay: event.isAllDay, busy: event.availability != .free)
            return Entry(id: String(index), time: event.isAllDay ? "All day" : event.startDate.formatted(date: .omitted, time: .shortened),
                         title: title, start: event.isAllDay ? nil : event.startDate, rhythm: rhythm)
        }
        refreshed = now
        message = ""
    }

    func nextTimedEvent(at now: Date) -> Entry? {
        let calendar = Calendar.current
        guard enabled, hasAccess,
              let refreshed, calendar.isDate(refreshed, inSameDayAs: now) else { return nil }
        return entries.first { entry in
            guard let start = entry.start else { return false }
            return start > now && calendar.isDate(start, inSameDayAs: now)
        }
    }

    func visibleEntries(at now: Date) -> [Entry] {
        let first = entries.prefix(12)
        if let next = nextTimedEvent(at: now), !first.contains(where: { $0.id == next.id }) {
            return Array(first.dropLast()) + [next]
        }
        return Array(first)
    }
}

#if os(macOS)
struct AppleAgendaSetup: View {
    @ObservedObject var agenda: AppleAgenda
    @EnvironmentObject private var summaries: ConnectionSummaryStore
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Calendar on this Mac").font(.title3.weight(.semibold))
            Text("Show today’s events from accounts synced with Apple Calendar, including iCloud, Google and Exchange. macOS asks for full calendar access. Sakina uses it to read events on this Mac.")
                .font(.callout).foregroundStyle(.secondary)
            HStack {
                if agenda.enabled {
                    Button("Disconnect Calendar", action: agenda.disconnect)
                } else {
                    Button(agenda.requesting ? "Requesting access…" : "Allow Calendar Access") {
                        Task { await agenda.connect() }
                    }.buttonStyle(.borderedProminent).disabled(agenda.requesting)
                }
                Button("Open Calendar") {
                    guard let calendar = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.iCal") else { return }
                    NSWorkspace.shared.openApplication(at: calendar, configuration: .init())
                }
            }
            Text("To sync another account, choose Calendar → Add Account in Apple Calendar. Apple Mail inbox access is unavailable in Sakina.")
                .font(.caption).foregroundStyle(.secondary)
            ConnectionSummaryView(store: summaries, source: "apple-calendar")
            if !agenda.message.isEmpty { Text(agenda.message).font(.callout) }
        }
    }
}
#endif
