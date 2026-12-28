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
    let extract = library ? """
        set filesFound to {}
        repeat with fileRef in attachments of itemRef
            set end of filesFound to {id of fileRef, name of fileRef}
        end repeat
        set end of rowsFound to {id of itemRef, name of itemRef, plaintext of itemRef, body of itemRef, filesFound, shared of itemRef}
        """ : "set end of rowsFound to {id of itemRef, name of itemRef, plaintext of itemRef}"
    return """
with timeout of 30 seconds
    set rowsFound to {}
    tell application id "com.apple.Notes"
        \(query)
        repeat with itemRef in picked
            if (password protected of itemRef) is false then
                \(extract)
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
        var records = [NativeNote]()
        var remaining = capacity
        for i in 0..<reply.numberOfItems {
            guard let item = reply.atIndex(i + 1), item.numberOfItems == (library ? 6 : 3),
                  let id = item.atIndex(1)?.stringValue, !id.isEmpty,
                  let title = item.atIndex(2)?.stringValue,
                  let body = item.atIndex(3)?.stringValue else { return 0 }
            remaining -= title.utf8.count + body.utf8.count
            guard remaining >= 0 else { return -90002 }
            if library {
                guard let html = item.atIndex(4)?.stringValue, let files = item.atIndex(5) else {return 0}
                var names = [[String]]()
                for j in 0..<files.numberOfItems {
                    guard let file = files.atIndex(j + 1), let key = file.atIndex(1)?.stringValue,
                          let name = file.atIndex(2)?.stringValue else {return 0}
                    names.append([key, name])
                }
                remaining -= html.utf8.count
                guard remaining >= 0 else {return -90002}
                records.append(NativeNote(id:id, title:title, text:body, html:html, files:names,shared:item.atIndex(6)?.booleanValue ?? true))
            } else {
                rows.append([title,body])
            }
        }
        guard let data = try? (library ? JSONEncoder().encode(records) : JSONEncoder().encode(rows)), data.count <= capacity else { return -90002 }
        let final = automationAccess(target, prompt: false)
        guard final == 0 else { return final }
        data.copyBytes(to: output, count: data.count)
        return data.count
    }
}
#endif

#if os(macOS)
// Pass the opaque identifier as an Apple event parameter, never script text.
private struct NativeNote: Encodable {
    let id, title, text, html: String
    let files: [[String]]
    let shared:Bool
}

func createNote(_ html: String) -> Bool {
    guard !html.isEmpty, automationAccess("com.apple.Notes", prompt: false) == 0,
          let script = NSAppleScript(source: """
          on run argv
              set newHTML to item 1 of argv
              tell application id "com.apple.Notes"
                  set destination to default folder of default account
                  make new note at destination with properties {body:newHTML}
              end tell
          end run
          """) else { return false }
    return runNoteScript(script, [html])
}

func noteAction(_ id: String, original: String = "", replacement: String = "", file: String = "", path: String = "") -> Bool {
    guard !id.isEmpty, automationAccess("com.apple.Notes", prompt: false) == 0,
          let script = NSAppleScript(source: """
          on run argv
              set noteID to item 1 of argv
              set priorHTML to item 2 of argv
              set newHTML to item 3 of argv
              set fileID to item 4 of argv
              set dest to item 5 of argv
              tell application id "com.apple.Notes"
                  set picked to note id noteID
                  if password protected of picked then error number -90003
                  if fileID is not "" then
                      set doc to attachment id fileID of picked
                      save doc in (POSIX file dest)
                  else if newHTML is not "" then
                      if shared of picked or (count of attachments of picked) is not 0 then error number -90004
                      considering case, diacriticals, punctuation, white space and hyphens
                          if (body of picked) is not priorHTML then error number -90005
                      end considering
                      set body of picked to newHTML
                  else
                      show picked
                      activate
                  end if
              end tell
          end run
          """) else {return false}
    return runNoteScript(script, [id, original, replacement, file, path])
}

private func runNoteScript(_ script: NSAppleScript, _ values: [String]) -> Bool {
    let event = NSAppleEventDescriptor(eventClass: AEEventClass(kCoreEventClass),
                                      eventID: AEEventID(kAEOpenApplication), targetDescriptor: nil,
                                      returnID: AEReturnID(kAutoGenerateReturnID), transactionID: AETransactionID(kAnyTransactionID))
    let args = NSAppleEventDescriptor.list()
    for value in values {
        args.insert(NSAppleEventDescriptor(string:value), at:0)
    }
    event.setParam(args, forKeyword: AEKeyword(keyDirectObject))
    var error: NSDictionary?
    _ = script.executeAppleEvent(event, error: &error)
    return error == nil
}

@_cdecl("sakina_attachment")
public func exportAttachment(_ note: UnsafePointer<CChar>, _ file: UnsafePointer<CChar>,
                             _ path: UnsafePointer<CChar>) -> Bool {
    autoreleasepool {
        noteAction(String(cString:note),file:String(cString:file),path:String(cString:path))
    }
}
#endif
