#if os(macOS)
import AppKit

@_cdecl("sakina_open_notes")
public func sakinaOpenNotes() -> Bool {
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Notes") else { return false }
    return NSWorkspace.shared.open(url)
}

// Only these fixed queries can run. No note content becomes script source.
private func notesScript(_ library: Bool) -> String {
    let query = library ? "set picked to every note whose password protected is false" : """
        set picked to selection
        if (count of picked) > 50 then error number -90002
        """
    return """
with timeout of 30 seconds
    set rowsFound to {}
    tell application id "com.apple.Notes"
        \(query)
        repeat with itemRef in picked
            if (password protected of itemRef) is false then
                set end of rowsFound to {name of itemRef, plaintext of itemRef}
            end if
        end repeat
    end tell
    return rowsFound
end timeout
"""

}

// Called off the main thread. Only a user's Connect request may launch Notes.
private func startNotes() -> Bool {
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Notes") else { return false }
    let ready = DispatchSemaphore(value: 0)
    let config = NSWorkspace.OpenConfiguration()
    config.activates = false
    NSWorkspace.shared.openApplication(at: url, configuration: config) { _, _ in ready.signal() }
    return ready.wait(timeout: .now() + 10) == .success
}

@_cdecl("sakina_notes_read")
public func sakinaNotesRead(_ output: UnsafeMutablePointer<UInt8>, _ capacity: Int,
                            _ library: Bool, _ prompt: Bool) -> Int {
    autoreleasepool {
        let target = "com.apple.Notes"
        if library && prompt && NSRunningApplication.runningApplications(withBundleIdentifier: target).isEmpty {
            guard startNotes() else { return -600 }
        }
        let status = automationAccess(target, prompt: prompt)
        guard status == 0 else { return status }
        var error: NSDictionary?
        guard let script = NSAppleScript(source: notesScript(library)),
              let reply = script.executeAndReturnError(&error) as NSAppleEventDescriptor?,
              error == nil else {
            return (error?["NSAppleScriptErrorNumber"] as? NSNumber)?.intValue ?? 0
        }
        if !library && reply.numberOfItems == 0 { return -90003 }
        if !library && reply.numberOfItems > 50 { return -90002 }
        var rows = [[String]]()
        var remaining = capacity
        for i in 0..<reply.numberOfItems {
            guard let item = reply.atIndex(i + 1), item.numberOfItems == 2,
                  let title = item.atIndex(1)?.stringValue,
                  let body = item.atIndex(2)?.stringValue else { return 0 }
            remaining -= title.utf8.count + body.utf8.count
            guard remaining >= 0 else { return -90002 }
            rows.append([title, body])
        }
        guard let data = try? JSONEncoder().encode(rows), data.count <= capacity else { return -90002 }
        let final = automationAccess(target, prompt: false)
        guard final == 0 else { return final }
        data.copyBytes(to: output, count: data.count)
        return data.count
    }
}
#endif
