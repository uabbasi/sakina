// Mail has no read-only Automation permission. Keep the only AppleScript
// fixed, pass dates as typed arguments and never include a message in a reply.
#if os(macOS)
import Foundation
import Carbon

private let sentScript = """
on checksent(firstDay, asOf)
    set scanBegin to current date
    set samplesFound to {}
    with timeout of 3 seconds
        if not (application id "com.apple.mail" is running) then error number -600
        tell application id "com.apple.mail"
            set totalSent to count of messages of sent mailbox
            set checkedSize to totalSent
            if checkedSize > 40 then set checkedSize to 40
            repeat with mailIndex from 1 to checkedSize
                if ((current date) - scanBegin) > 20 then error number -1712
                set oneMail to message mailIndex of sent mailbox
                set sentStamp to date sent of oneMail
                if sentStamp is not missing value and sentStamp >= firstDay and sentStamp <= asOf then
                    set directCount to count of to recipients of oneMail
                    if directCount > 0 and directCount <= 5 then
                        set fromAddress to extract address from sender of oneMail
                        set toAddresses to (get address of every to recipient of oneMail)
                        set toNames to (get name of every to recipient of oneMail)
                        set end of samplesFound to {sentStamp, fromAddress, toAddresses, toNames}
                    end if
                end if
            end repeat
        end tell
    end timeout
    return {checkedSize, (totalSent > checkedSize), samplesFound}
end checksent
"""

private struct SentRecipient: Encodable {
    let address, name, day: String
}

private struct SentPreview: Encodable {
    let rows: [SentRecipient]
    let owners: [String]
    let checked: Int
    let limited: Bool
}

private func sentAddress(_ value: String?) -> String? {
    guard let text = value?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased(),
          text.utf8.count <= 254, text.rangeOfCharacter(from: .controlCharacters) == nil,
          !text.contains(where: { $0.isWhitespace || ",;<>/?#".contains($0) }) else { return nil }
    let parts = text.split(separator: "@", omittingEmptySubsequences: false)
    guard parts.count == 2, !parts[0].isEmpty, !parts[1].isEmpty else { return nil }
    return text
}

private struct SentWindow {
    let since, now: Date
    let format: DateFormatter

    init?(now: Date, zone: TimeZone) {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = zone
        guard let oldest = calendar.date(byAdding: .day, value: -29, to: now) else { return nil }
        self.since = calendar.startOfDay(for: oldest)
        self.now = now
        format = DateFormatter()
        format.locale = Locale(identifier: "en_US_POSIX")
        format.calendar = calendar
        format.timeZone = zone
        format.dateFormat = "yyyy-MM-dd"
    }

    func request() -> NSAppleEventDescriptor {
        let dates = NSAppleEventDescriptor.list()
        dates.insert(NSAppleEventDescriptor(date: since), at: 0)
        dates.insert(NSAppleEventDescriptor(date: now), at: 0)
        let event = NSAppleEventDescriptor(
            eventClass: AEEventClass(kASAppleScriptSuite), eventID: AEEventID(kASSubroutineEvent),
            targetDescriptor: nil, returnID: AEReturnID(kAutoGenerateReturnID),
            transactionID: AETransactionID(kAnyTransactionID))
        event.setDescriptor(NSAppleEventDescriptor(string: "checksent"), forKeyword: AEKeyword(keyASSubroutineName))
        event.setDescriptor(dates, forKeyword: AEKeyword(keyDirectObject))
        return event
    }

    func preview(_ reply: NSAppleEventDescriptor) -> SentPreview? {
        guard reply.numberOfItems == 3, let count = reply.atIndex(1)?.int32Value,
              (0...40).contains(count), let limited = reply.atIndex(2)?.booleanValue,
              !limited || count == 40,
              let samples = reply.atIndex(3), samples.descriptorType == DescType(typeAEList),
              samples.numberOfItems <= Int(count) else { return nil }
        var owners = Set<String>()
        var rows: [SentRecipient] = []
        for i in 0..<samples.numberOfItems {
            guard let fields = samples.atIndex(i + 1), fields.numberOfItems == 4,
                  let stamp = fields.atIndex(1)?.dateValue, stamp >= since, stamp <= now,
                  let sender = sentAddress(fields.atIndex(2)?.stringValue),
                  let addresses = fields.atIndex(3), let names = fields.atIndex(4),
                  (1...5).contains(addresses.numberOfItems),
                  addresses.numberOfItems == names.numberOfItems else { continue }
            owners.insert(sender)
            let day = format.string(from: stamp)
            var seen = Set<String>()
            for j in 1...addresses.numberOfItems {
                guard let address = sentAddress(addresses.atIndex(j)?.stringValue),
                      seen.insert(address).inserted else { continue }
                let name = names.atIndex(j)?.stringValue?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                let safe = name.utf8.count <= 200 && name.rangeOfCharacter(from: .controlCharacters) == nil
                rows.append(SentRecipient(address: address, name: safe ? name : "", day: day))
            }
        }
        return SentPreview(rows: rows.filter { !owners.contains($0.address) },
                           owners: owners.sorted(), checked: Int(count), limited: limited)
    }
}

// Require an installed application with an explanation for the prompt.
// The system returns procNotFound when Mail is closed. Never launch it here.
func automationAccess(_ bundle: String, prompt: Bool) -> Int {
    guard Bundle.main.object(forInfoDictionaryKey: "NSAppleEventsUsageDescription") != nil
        else { return -90001 }
    let target = NSAppleEventDescriptor(bundleIdentifier: bundle)
    return withExtendedLifetime(target) {
        guard let address = target.aeDesc else { return -600 }
        return Int(AEDeterminePermissionToAutomateTarget(
            address, AEEventClass(typeWildCard), AEEventID(typeWildCard), prompt))
    }
}

@_cdecl("sakina_mail_permitted")
public func sakinaMailPermitted() -> Bool {
    autoreleasepool { automationAccess("com.apple.mail", prompt: false) == 0 }
}

// Rust serializes this entry point and keeps the buffer alive on a worker.
// Return only a bounded JSON projection or a numeric status. Script errors
// can contain mailbox data, so never return the system's error descriptions.
@_cdecl("sakina_mail_scan")
public func sakinaMailScan(_ output: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
    autoreleasepool {
        let started = ProcessInfo.processInfo.systemUptime
        let status = automationAccess("com.apple.mail", prompt: true)
        guard status == 0 else { return status }
        guard ProcessInfo.processInfo.systemUptime - started < 30 else { return -1712 }
        let zone = TimeZone.current
        guard let window = SentWindow(now: Date(), zone: zone),
              let script = NSAppleScript(source: sentScript) else { return 0 }
        var error: NSDictionary?
        // Despite the Objective-C declaration, execution can return nil on error.
        guard script.compileAndReturnError(&error),
              let reply = script.executeAppleEvent(window.request(), error: &error) as NSAppleEventDescriptor?,
              error == nil else {
            return (error?["NSAppleScriptErrorNumber"] as? NSNumber)?.intValue ?? 0
        }
        guard zone == TimeZone.current, let preview = window.preview(reply),
              let data = try? JSONEncoder().encode(preview), data.count <= capacity else { return 0 }
        let final = automationAccess("com.apple.mail", prompt: false)
        guard final == 0 else { return final }
        data.copyBytes(to: output, count: data.count)
        return data.count
    }
}
#endif
