// EventKit and FoundationModels have asynchronous callbacks. Keep Apple
// objects here and return value records to Rust using the request ID.
import Foundation
import EventKit
import OSLog

private let bridgeLog = Logger(subsystem: "org.sakina.workspace.rune", category: "Bridge")
#if os(iOS)
import UIKit

@_cdecl("sakina_protected_data_available")
public func protectedDataAvailable() -> Bool {
    // No blocking dispatch from a worker and no access in app extensions
    // or command-line hosts that do not own a UIApplication.
    guard Thread.isMainThread, Bundle.main.bundleURL.pathExtension == "app" else { return false }
    return MainActor.assumeIsolated {
        UIApplication.shared.isProtectedDataAvailable
    }
}
#endif
#if canImport(FoundationModels)
import FoundationModels
#endif

@_cdecl("sakina_language_model_ready")
public func languageModelReady() -> Bool {
    #if canImport(FoundationModels)
    if #available(macOS 26, iOS 26, *) {
        return SystemLanguageModel.default.availability == .available
    }
    #endif
    return false
}

private struct Input: Decodable {
    enum Kind: String, Decodable {
        case catalog, change, create, calendar, calendars, lists, reminders, allReminders, contacts, contact, answer, timer
        case people, phone, match
    }
    var kind: Kind
    var list: String?
    var day, zone: String?
    var promptAllowed, events, reminders, directory, done: Bool?
    var value: String?
    #if os(macOS)
    var item: VaultItem?
    var start, end: Int64?
    #endif
    var name: String?
    var handles: [String]?
    var revision: UInt64?
    var instructions: String?
    var prompt: String?
    var timer: TimerProjection?
}
private struct Event: Encodable {
    let id, title: String
    let start, end: Int64
    let allDay, busy: Bool
}
private struct Day: Encodable { let day: String; let scope: String?; let events: [Event] }
private struct ListInfo: Encodable { let id, name: String; let account: String? }
private struct Reminder: Encodable {
    let id, list, title: String
    let due: Int64?
    let allDay: Bool
}

func milliseconds(_ date: Date) -> Int64 {
    Int64((date.timeIntervalSince1970 * 1000).rounded())
}

private func reminder(_ item: EKReminder, list: String) -> Reminder? {
    guard !item.isCompleted, item.calendar?.calendarIdentifier == list else { return nil }
    let allDay = item.dueDateComponents?.hour == nil
    let due = item.dueDateComponents.flatMap { components -> Int64? in
        guard components.year != nil, components.month != nil, components.day != nil else { return nil }
        var civil = components
        civil.timeZone = allDay ? .current : components.timeZone ?? .current
        return (components.calendar ?? Calendar(identifier: .gregorian)).date(from: civil).map(milliseconds)
    }
    let title = item.title?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    return Reminder(id: item.calendarItemIdentifier, list: list, title: title.isEmpty ? "Untitled reminder" : title,
                    due: due, allDay: due != nil && allDay)
}

@_cdecl("sakina_apple_allowed")
public func allowed(_ events: Bool) -> Bool {
    EKEventStore.authorizationStatus(for: events ? .event : .reminder) == .fullAccess
}

@MainActor
private func read(_ input: Input) async throws -> Data? {
    let encoder = JSONEncoder()
    #if os(macOS)
    if input.kind == .catalog {
        return try await catalog(events: input.events == true, reminders: input.reminders == true,
                                 directory: input.directory == true, prompt: input.promptAllowed == true)
    }
    if input.kind == .create, let kind = input.name, let value = input.value {
        guard try createRecord(kind, value, input.day, input.start, input.end) else { return nil }
        return try encoder.encode(VaultCatalog())
    }
    if input.kind == .change, let item = input.item, let value = input.value {
        return try change(item, value, input.done == true) ? try encoder.encode(VaultCatalog()) : nil
    }
    #endif
    if input.kind == .timer, let timer = input.timer { return try await applyTimer(timer) }
    if input.kind == .answer {
        #if canImport(FoundationModels)
        if #available(macOS 26, iOS 26, *), let instructions = input.instructions, let prompt = input.prompt,
           SystemLanguageModel.default.availability == .available {
            try Task.checkCancellation()
            let session = LanguageModelSession(model: SystemLanguageModel.default, instructions: instructions)
            let reply = try await session.respond(to: prompt)
            return try encoder.encode(["answer": reply.content])
        }
        #endif
        return nil
    }

    if input.kind == .match {
        #if os(iOS)
        guard protectedDataAvailable() else { return nil }
        #endif
        guard let handles = input.handles, input.promptAllowed == true else { return nil }
        let result = try await matchedContactNames(handles)
        #if os(iOS)
        guard protectedDataAvailable() else { return nil }
        #endif
        return result
    }
    if input.kind == .people || input.kind == .phone {
        #if os(iOS)
        guard protectedDataAvailable() else { return nil }
        #endif
        guard let revision = input.revision, revision != 0 else { return nil }
        let result: Data?
        if input.kind == .people {
            guard let day = input.day, let zone = input.zone else { return nil }
            result = try await calendarPeople(day: day, zone: zone, scope: input.list, revision: revision)
        } else {
            guard let id = input.list else { return nil }
            result = try await selectedPhone(id: id, revision: revision)
        }
        #if os(iOS)
        guard protectedDataAvailable() else { return nil }
        #endif
        return result
    }
    if input.kind == .contacts || input.kind == .contact {
        return try await contactResults(name: input.name, id: input.list, expected: input.revision,
                                        prompt: input.kind == .contacts && input.promptAllowed == true)
    }
    let store = EKEventStore()
    if input.kind == .calendar || input.kind == .calendars {
        if !allowed(true) {
            guard input.promptAllowed == true, try await store.requestFullAccessToEvents() else { return nil }
        }
        try Task.checkCancellation()
        let calendar = Calendar.current
        guard allowed(true), let day = calendar.dateInterval(of: .day, for: Date()) else { return nil }
        if input.kind == .calendars {
            let calendars = store.calendars(for: .event).map {
                ListInfo(id: $0.calendarIdentifier, name: $0.title, account: $0.source?.title)
            }.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
            return try encoder.encode(["calendars": calendars])
        }
        // No accessible calendars is different from a calendar with an empty day.
        var scope = store.calendars(for: .event)
        if let id = input.list {
            scope = scope.filter { $0.calendarIdentifier == id }
        }
        guard !scope.isEmpty else { return nil }
        let predicate = store.predicateForEvents(withStart: day.start, end: day.end, calendars: scope)
        let events = store.events(matching: predicate).enumerated().compactMap { index, event -> Event? in
            if let id = input.list, event.calendar?.calendarIdentifier != id { return nil }
            let declined = event.attendees?.contains { $0.isCurrentUser && $0.participantStatus == .declined } == true
            guard !declined, event.status != .canceled, let start = event.startDate, let end = event.endDate else { return nil }
            let id = (event.eventIdentifier ?? String(index)) + "-" + String(start.timeIntervalSinceReferenceDate)
            return Event(id: id, title: event.title ?? "Untitled event", start: milliseconds(start), end: milliseconds(end),
                         allDay: event.isAllDay, busy: event.availability != .free)
        }.sorted { $0.start < $1.start }
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.calendar = Calendar(identifier: .gregorian)
        formatter.timeZone = .current
        formatter.dateFormat = "yyyy-MM-dd"
        guard allowed(true) else { return nil }
        if let id = input.list, store.calendar(withIdentifier: id) == nil { return nil }
        return try encoder.encode(["calendar": Day(day: formatter.string(from: day.start), scope: input.list, events: events)])
    }
    if input.kind == .lists || input.kind == .allReminders {
        if !allowed(false) {
            guard input.promptAllowed == true, try await store.requestFullAccessToReminders() else { return nil }
        }
        try Task.checkCancellation()
        guard allowed(false) else { return nil }
        if input.kind == .lists {
            let lists = store.calendars(for: .reminder).map {
                ListInfo(id: $0.calendarIdentifier, name: $0.title, account: $0.source?.title)
            }.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
            return try encoder.encode(["lists": lists])
        }
    }
    guard allowed(false) else { return nil }
    var scope: [EKCalendar]?
    if input.kind != .allReminders {
        guard input.kind == .reminders, let id = input.list, !id.isEmpty,
              let selected = store.calendars(for: .reminder).first(where: { $0.calendarIdentifier == id }) else { return nil }
        scope = [selected]
    }
    try Task.checkCancellation()
    let predicate = store.predicateForIncompleteReminders(withDueDateStarting: nil, ending: nil, calendars: scope)
    let rows: [Reminder]? = await withCheckedContinuation { continuation in
        store.fetchReminders(matching: predicate) { items in
            continuation.resume(returning: items?.compactMap { item in
                guard let id = input.list ?? item.calendar?.calendarIdentifier else { return nil }
                return reminder(item, list: id)
            })
        }
    }
    guard allowed(false), let rows else { return nil }
    if let id = input.list, store.calendar(withIdentifier: id) == nil { return nil }
    return try encoder.encode([input.kind == .allReminders ? "allReminders" : "reminders": rows])
}

public typealias Delivery = @convention(c) (UInt64, UnsafePointer<UInt8>?, Int) -> Void

private func respond(_ id: UInt64, _ data: Data?, _ delivery: Delivery) {
    let bytes = data ?? Data("{}".utf8)
    bytes.withUnsafeBytes { delivery(id, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
}
@MainActor private var jobs: [UInt64: Task<Void, Never>] = [:]

@_cdecl("sakina_apple_start")
public func start(_ id: UInt64, _ bytes: UnsafePointer<UInt8>, _ count: Int, _ delivery: @escaping Delivery) {
    guard let input = try? JSONDecoder().decode(Input.self, from: Data(bytes: bytes, count: count)) else {
        respond(id, nil, delivery)
        return
    }
    DispatchQueue.main.async {
        jobs[id] = Task { @MainActor in
            defer { jobs[id] = nil }
            guard !Task.isCancelled else { return }
            let data: Data?
            do {
                data = try await read(input)
            } catch {
                bridgeLog.error("Request \(input.kind.rawValue, privacy: .public) failed: \(String(describing: type(of: error)), privacy: .public)")
                data = nil
            }
            if !Task.isCancelled { respond(id, data, delivery) }
        }
    }
}

@_cdecl("sakina_apple_cancel")
public func cancel(_ id: UInt64) {
    DispatchQueue.main.async { jobs.removeValue(forKey: id)?.cancel() }
}
