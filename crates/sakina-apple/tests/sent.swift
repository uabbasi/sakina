// Compile the constant against the system dictionary. Execute ONLY this
// literal fixture, which never talks to an application or reads a mailbox.
private func verifySent() {
    var error: NSDictionary?
    let readOnly = NSAppleScript(source: sentScript)!
    precondition(readOnly.compileAndReturnError(&error), "The Mail dictionary rejected the script.")
    let clock = ISO8601DateFormatter()
    let now = clock.date(from: "2026-03-29T16:10:00Z")!
    let window = SentWindow(now: now, zone: TimeZone(identifier: "America/Los_Angeles")!)!
    precondition(window.since == clock.date(from: "2026-02-28T08:00:00Z")!)
    let fixture = NSAppleScript(source: """
    on checksent(firstDay, asOf)
        set sentList to {}
        set end of sentList to {firstDay - 1, "old@example.org", {"old@example.org"}, {"Early"}}
        set end of sentList to {firstDay, "me@example.org", {"guest@example.org", "GUEST@example.org", "writer@example.org"}, {"Guest", "Again", "Self"}}
        set end of sentList to {asOf, "writer@example.org", {"me@example.org", "friend@example.org"}, {"Owner", "Friend"}}
        set end of sentList to {asOf + 1, "future@example.org", {"late@example.org"}, {"Later"}}
        set end of sentList to {asOf, "me@example.org", {"bad", "also bad"}, {"Bad", "Bad"}}
        set end of sentList to {asOf, "me@example.org", {"1@ex.org", "2@ex.org", "3@ex.org", "4@ex.org", "5@ex.org", "6@ex.org"}, {"A", "B", "C", "D", "E", "F"}}
        return {40, true, sentList}
    end checksent
    """)!
    precondition(fixture.compileAndReturnError(&error))
    let reply = fixture.executeAppleEvent(window.request(), error: &error)
    precondition(error == nil)
    let result = window.preview(reply)!
    precondition(result.limited && result.checked == 40)
    precondition(result.owners == ["me@example.org", "writer@example.org"])
    precondition(result.rows.map(\.address) == ["guest@example.org", "friend@example.org"])
    precondition(result.rows.map(\.name) == ["Guest", "Friend"])
    precondition(result.rows.map(\.day) == ["2026-02-28", "2026-03-29"])
    precondition(window.preview(NSAppleEventDescriptor.list()) == nil)
}

verifySent()
