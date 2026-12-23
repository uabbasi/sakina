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
precondition(scan.collect(start: now, canceled: false, host: robin, attendees: [me]))
precondition(scan.collect(start: now, canceled: false, host: nil,
                          attendees: [me, guest("mailto:host@example.org"), guest("urn:uuid:unknown", current: true)]))
precondition(scan.collect(start: first, canceled: false, host: nil, attendees: group + [robin]))
precondition(scan.collect(start: now, canceled: false, host: host, attendees: Array(repeating: robin, count: 12)))
precondition(scan.results.map(\.day) == ["2025-03-01", "2025-03-30"])
precondition(scan.results.allSatisfy { $0.address == "robin@example.org" && $0.name == "Robin" })
precondition(scan.owners == ["me@example.org", "host@example.org"])
