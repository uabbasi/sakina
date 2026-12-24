// Appended to People.swift for a Mac-only check using value fixtures.
// Never open a store or ask for Calendar permission in this script.
let formatter = ISO8601DateFormatter()
let now = formatter.date(from: "2025-03-30T17:00:00Z")!
let zone = "America/Los_Angeles"
var scan = CalendarPeople(day: "2025-03-30", zone: zone, now: now)!
precondition(scan.since == formatter.date(from: "2025-03-01T08:00:00Z")!)
precondition(CalendarPeople(day: "2025-03-29", zone: zone, now: now) == nil)
precondition(CalendarPeople(day: "2025-03-30", zone: "Invalid/Zone", now: now) == nil)

func guest(_ url: String = "mailto:Robin%40example.org",
           current: Bool = false, status: EKParticipantStatus = .accepted,
           kind: EKParticipantType = .person) -> Guest {
    Guest(current: current, kind: kind, status: status, url: URL(string: url)!, name: " Robin ")
}

let me = guest("mailto:me@example.org", current: true)
let host = guest("mailto:host@example.org", current: true)
let robin = guest()
let group = [me, robin]
let first = scan.since
precondition(scan.collect(start: first.addingTimeInterval(-1), canceled: false, host: nil, attendees: group))
precondition(scan.collect(start: now.addingTimeInterval(1), canceled: false, host: nil, attendees: group))
precondition(scan.collect(start: now, canceled: true, host: nil, attendees: group))
precondition(scan.collect(start: now, canceled: false, host: nil, attendees: [robin]))
precondition(scan.collect(start: now, canceled: false, host: host, attendees: Array(repeating: robin, count: 13)))
for status: EKParticipantStatus in [.declined, .delegated] {
    let declined = guest("mailto:me@example.org", current: true, status: status)
    precondition(scan.collect(start: now, canceled: false, host: nil, attendees: [declined, robin]))
    precondition(scan.collect(start: now, canceled: false, host: nil, attendees: [me, guest(status: status)]))
}
let ignored = [me, guest("mailto:me@example.org"), guest(kind: .group), guest(kind: .room),
               guest(kind: .resource), guest("https://example.org/"), guest("mailto:a@example.org?cc=b"),
               guest("mailto:a@example.org,b@example.org"), guest("mailto:bad%0Aaddress@example.org")]
precondition(scan.collect(start: now, canceled: false, host: nil, attendees: ignored))
precondition(scan.results.isEmpty)
precondition(scan.owners == ["me@example.org"])
precondition(scan.collect(start: now, canceled: false, host: nil,
                          attendees: [me, guest("mailto:host@example.org"), guest("urn:uuid:unknown", current: true)]))
precondition(scan.collect(start: first, canceled: false, host: nil, attendees: group + [robin]))
precondition(scan.collect(start: now, canceled: false, host: host, attendees: Array(repeating: robin, count: 11)))
precondition(scan.results.map(\.day) == ["2025-03-01", "2025-03-30"])
precondition(scan.results.allSatisfy { $0.address == "robin@example.org" && $0.name == "Robin" })
precondition(scan.owners == ["me@example.org", "host@example.org"])

// EventKit may list the other person only as an organizer. An explicit
// decline or room/resource entry must take precedence over either copy.
var invites = CalendarPeople(day: "2025-03-30", zone: zone, now: now)!
let same = guest("mailto:ROBIN@example.org")
for excluded in [guest(status: .declined), guest(status: .delegated), guest(kind: .room),
                 guest(kind: .resource), guest(kind: .group)] {
    precondition(invites.collect(start: now, canceled: false, host: excluded, attendees: [me]))
    precondition(invites.collect(start: now, canceled: false, host: same, attendees: [me, excluded]))
    precondition(invites.collect(start: now, canceled: false, host: excluded, attendees: [me, same]))
}
let declinedMe = guest("mailto:me@example.org", current: true, status: .declined)
precondition(invites.collect(start: now, canceled: false, host: robin, attendees: [declinedMe]))
precondition(invites.collect(start: now, canceled: true, host: robin, attendees: [me]))
precondition(invites.collect(start: now, canceled: false, host: robin, attendees: [same]))
precondition(invites.collect(start: now, canceled: false, host: robin, attendees: Array(repeating: me, count: 13)))
precondition(invites.results.isEmpty)
precondition(invites.collect(start: first, canceled: false, host: robin, attendees: [me]))
precondition(invites.collect(start: now, canceled: false, host: same, attendees: [me, robin]))
precondition(invites.results.map(\.day) == ["2025-03-01", "2025-03-30"])
precondition(invites.results.allSatisfy { $0.address == "robin@example.org" })
precondition(invites.owners == ["me@example.org"])

// A host outside a full guest list would be participant thirteen.
var boundary = CalendarPeople(day: "2025-03-30", zone: zone, now: now)!
let twelve = (0..<12).map { guest("mailto:guest\($0)@example.org") }
precondition(boundary.collect(start: now, canceled: false, host: me, attendees: twelve))
precondition(boundary.collect(start: now, canceled: false, host: robin, attendees: [me] + Array(twelve.prefix(11))))
precondition(boundary.results.isEmpty)
precondition(boundary.collect(start: now, canceled: false, host: me, attendees: [me] + Array(twelve.prefix(11))))
precondition(boundary.results.count == 11)

let changed = Notification.Name("test.calendar.changed")
let calendarVersion = AppleStoreRevision(changed)
let contactVersion = AppleStoreRevision(Notification.Name("test.contacts.changed"))
let previousCalendar = calendarVersion.current()
let previousContacts = contactVersion.current()
NotificationCenter.default.post(name: changed, object: nil)
precondition(calendarVersion.current() != previousCalendar)
precondition(contactVersion.current() == previousContacts)
