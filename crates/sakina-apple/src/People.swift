// A second, explicit read on Mac and iOS. No EKEvent or contact card crosses this
// boundary. Even the time of a meeting is reduced to a local calendar day.
import EventKit
import Foundation
#if os(iOS)
import UIKit
#endif

struct Guest {
    let current: Bool
    let kind: EKParticipantType
    let status: EKParticipantStatus
    let url: URL
    let name: String

    var eligible: Bool {
        !current && status != .declined && status != .delegated && (kind == .person || kind == .unknown)
    }

    var address: String? {
        guard let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.scheme?.lowercased() == "mailto", parts.host == nil,
              parts.query == nil, parts.fragment == nil else { return nil }
        let address = parts.path.lowercased()
        let pair = address.split(separator: "@", omittingEmptySubsequences: false)
        guard address.utf8.count <= 254, pair.count == 2, !pair[0].isEmpty, !pair[1].isEmpty,
              !address.contains(where: { $0.isWhitespace || ",;<>/?#".contains($0) }),
              address.rangeOfCharacter(from: .controlCharacters) == nil else { return nil }
        return address
    }
}

private extension Guest {
    init(_ participant: EKParticipant) {
        self.init(current: participant.isCurrentUser, kind: participant.participantType,
                  status: participant.participantStatus, url: participant.url, name: participant.name ?? "")
    }
}

struct Attendance: Encodable {
    let day, address, name: String
}

struct CalendarPeople {
    static let groupLimit = 12
    let since, now: Date
    private let formatter: DateFormatter
    private(set) var owners = Set<String>()
    private var rows: [Attendance] = []

    init?(day: String, zone: String, now: Date) {
        var calendar = Calendar(identifier: .gregorian)
        guard let timeZone = TimeZone(identifier: zone) else { return nil }
        calendar.timeZone = timeZone
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_US_POSIX")
        format.calendar = calendar
        format.timeZone = timeZone
        format.dateFormat = "yyyy-MM-dd"
        guard format.string(from: now) == day,
              let oldest = calendar.date(byAdding: .day, value: -29, to: now) else { return nil }
        self.since = calendar.startOfDay(for: oldest)
        self.now = now
        self.formatter = format
    }

    var results: [Attendance] { rows.filter { !owners.contains($0.address) } }

    // Ignore shared calendars' meetings when there is no evidence that this
    // user was invited or hosted. Declines and delegated invites do not count.
    mutating func collect(start: Date, canceled: Bool, host: Guest?, attendees: [Guest]) -> Bool {
        guard start >= since, start <= now, !canceled,
              attendees.count <= Self.groupLimit else { return true }
        // At the boundary, require evidence that the organizer is already
        // part of the guest list. Never count a thirteenth participant.
        if attendees.count == Self.groupLimit, let host {
            guard let address = host.address,
                  attendees.contains(where: { $0.address == address }) else { return true }
        }
        let me = attendees.filter(\.current)
        guard host?.current == true || !me.isEmpty,
              !me.contains(where: { $0.status == .declined || $0.status == .delegated }) else { return true }
        // Rely only on EventKit's account-owner flag and mailto URLs. An
        // organizer need not also be listed as an attendee on their event.
        if let host, host.current, let address = host.address { owners.insert(address) }
        owners.formUnion(me.compactMap(\.address))
        guard owners.count <= 256 else { return false }
        // EventKit may omit the organizer from attendees. Include them once,
        // unless either copy of the address is a decline, resource or owner.
        var participants = attendees
        if let host { participants.append(host) }
        var seen = Set(participants.filter { !$0.eligible }.compactMap(\.address))
        let day = formatter.string(from: start)
        for attendee in participants where attendee.eligible {
            guard let address = attendee.address, seen.insert(address).inserted else { continue }
            guard rows.count < 4096 else { return false }
            let name = attendee.name.trimmingCharacters(in: .whitespacesAndNewlines)
            let safe = name.utf8.count <= 200 && name.rangeOfCharacter(from: .controlCharacters) == nil
            rows.append(Attendance(day: day, address: address, name: safe ? name : ""))
        }
        return true
    }
}

// Contacts and Calendar have independent revisions. Invalidate both when
// protected data becomes unavailable, even if the device unlocks between polls.
final class AppleStoreRevision {
    private let lock = NSLock()
    private var value: UInt64 = 1
    private var observations: [NSObjectProtocol] = []

    init(_ change: Notification.Name) {
        #if os(iOS)
        let notifications = [change, UIApplication.protectedDataWillBecomeUnavailableNotification]
        #else
        let notifications = [change]
        #endif
        observations = notifications.map { name in
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: nil) { [weak self] _ in
                guard let self else { return }
                self.lock.lock()
                self.value &+= 1
                self.lock.unlock()
            }
        }
    }

    deinit {
        for observation in observations { NotificationCenter.default.removeObserver(observation) }
    }

    func current() -> UInt64 {
        lock.lock()
        defer { lock.unlock() }
        return value
    }
}

private let calendarChanges = AppleStoreRevision(.EKEventStoreChanged)

@_cdecl("sakina_calendar_revision")
public func calendarRevision() -> UInt64 {
    EKEventStore.authorizationStatus(for: .event) == .fullAccess ? calendarChanges.current() : 0
}

private struct PeopleResult: Encodable {
    let revision: UInt64
    let scope: String?
    let rows: [Attendance]
    let owners: [String]
}

// A nonisolated async function keeps synchronous EventKit enumeration off
// the main actor. The store and all participants stay on this worker.
func calendarPeople(day: String, zone: String, scope: String?, revision: UInt64) async throws -> Data? {
    guard revision != 0, revision == calendarRevision(), !Task.isCancelled,
          var scan = CalendarPeople(day: day, zone: zone, now: Date()) else { return nil }
    let store = EKEventStore()
    var calendars: [EKCalendar]?
    if let id = scope {
        guard !id.isEmpty,
              let selected = store.calendars(for: .event).first(where: { $0.calendarIdentifier == id }) else { return nil }
        calendars = [selected]
    }
    let predicate = store.predicateForEvents(withStart: scan.since, end: scan.now, calendars: calendars)
    var count = 0
    var overflow = false
    store.enumerateEvents(matching: predicate) { event, stop in
        count += 1
        guard count <= 2048, !Task.isCancelled else {
            overflow = true
            stop.pointee = true
            return
        }
        if let id = scope, event.calendar?.calendarIdentifier != id { return }
        guard let start = event.startDate, start >= scan.since, start <= scan.now,
              let attendees = event.attendees, attendees.count <= CalendarPeople.groupLimit else { return }
        let host = event.organizer.map(Guest.init)
        if !scan.collect(start: start, canceled: event.status == .canceled,
                         host: host, attendees: attendees.map(Guest.init)) {
            overflow = true
            stop.pointee = true
        }
    }
    try Task.checkCancellation()
    guard !overflow, revision == calendarRevision() else { return nil }
    if let id = scope, store.calendar(withIdentifier: id) == nil { return nil }
    return try JSONEncoder().encode(PeopleResult(revision: revision, scope: scope,
                                                 rows: scan.results, owners: scan.owners.sorted()))
}
