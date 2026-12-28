#if os(macOS)
import AppKit

@_cdecl("sakina_open_notes")
public func sakinaOpenNotes() -> Bool {
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Notes") else { return false }
    return NSWorkspace.shared.open(url)
}

// Automation grants more than read access. Keep this fixed and selection-only.
private let selectionScript = """
with timeout of 10 seconds
    set rowsFound to {}
    tell application id "com.apple.Notes"
        set picked to selection
        if (count of picked) > 50 then error number -90002
        repeat with itemRef in picked
            if (password protected of itemRef) is false then
                set end of rowsFound to {name of itemRef, plaintext of itemRef}
            end if
        end repeat
    end tell
    return rowsFound
end timeout
"""

@_cdecl("sakina_notes_selection")
public func sakinaNotesSelection(_ output: UnsafeMutablePointer<UInt8>, _ capacity: Int) -> Int {
    autoreleasepool {
        let target = "com.apple.Notes"
        let status = automationAccess(target, prompt: true)
        guard status == 0 else { return status }
        var error: NSDictionary?
        guard let script = NSAppleScript(source: selectionScript),
              let reply = script.executeAndReturnError(&error) as NSAppleEventDescriptor?,
              error == nil else {
            return (error?["NSAppleScriptErrorNumber"] as? NSNumber)?.intValue ?? 0
        }
        guard reply.numberOfItems > 0 else { return -90003 }
        guard reply.numberOfItems <= 50 else { return -90002 }
        var rows = [[String]]()
        var remaining = capacity
        for i in 1...reply.numberOfItems {
            guard let item = reply.atIndex(i), item.numberOfItems == 2,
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
