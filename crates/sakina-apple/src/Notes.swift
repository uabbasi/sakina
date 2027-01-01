#if os(macOS)
import AppKit
import OSLog

private let notesLog = Logger(subsystem: "org.sakina.workspace.rune", category: "Notes")
private struct Library: Encodable {
    var rows = [NativeNote]()
    var skipped = 0
    var limited = 0
    var code = 0
    mutating func issue(_ value: Int) {
        if code == 0 { code = value }
    }
}

@_cdecl("sakina_open_notes")
public func sakinaOpenNotes() -> Bool {
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Notes") else { return false }
    return NSWorkspace.shared.open(url)
}

// Notes exposes the containing folder's localized name, but no deletion flag.
// Resolve the container first. Notes rejects a nested name-of-container specifier (-1728).
private let deletedFolders = """
{missing value, "", "Recently Deleted", "Trash", "Deleted", "Deleted Notes", "Deleted Items", \
"Apagadas", "Baru Dihapus", "Eliminadas", "Eliminades fa poc", "Eliminate", "Nedavno izbrisano", \
"Nedavno obrisano", "Nedávno smazané", "Nedávno vymazané", "Nemrég törölt", "Nylig slettet", \
"Ostatnio usunięte", "Recent verwijderd", "Recién eliminado", "Senast raderade", "Slettet for nylig", \
"Son Silinenler", "Suppr. récentes", "Terbaru Dipadam", "Zuletzt gelöscht", "Äskettäin poistetut", \
"Đã xóa gần đây", "Șterse recent", "Πρόσφατες διαγραφές", "Недавно видалені", "Недавно удаленные", \
"נמחקו לאחרונה", "المحذوفة مؤخرًا", "हालिया डिलीट किए गए", "ที่ลบล่าสุด", "最近删除", "最近刪除", "最近削除した項目", \
"최근 삭제된 항목"}
"""

// Only these fixed queries can run. No note content becomes script source.
private func notesScript(_ library: Bool) -> String {
    let query = library ? "set picked to every note" : """
        set picked to selection
        if (count of picked) > 50 then error number -90002
        """
    let eligible = "(password protected of itemRef) is false and (name of (get container of itemRef)) is not in \(deletedFolders)"
    let extract = library ? """
        try
            if \(eligible) then
                set noteKey to id of itemRef
                set noteTitle to name of itemRef
                set noteText to plaintext of itemRef
                set noteHTML to body of itemRef
                set filesFound to {}
                set issueCode to 0
                set isSharedNote to true
                try
                    repeat with fileRef in attachments of itemRef
                        set end of filesFound to {id of fileRef, name of fileRef}
                    end repeat
                    set isSharedNote to shared of itemRef
                on error number errNum
                    if errNum is in {-1743, -1744, -10004, -1712, -600} then error number errNum
                    set issueCode to errNum
                end try
                set editedAt to missing value
                try
                    set editedAt to modification date of itemRef
                on error number errNum
                    if errNum is in {-1743, -1744, -10004, -1712, -600} then error number errNum
                end try
                set end of rowsFound to {noteKey, noteTitle, noteText, noteHTML, filesFound, isSharedNote, issueCode, editedAt}
            end if
        on error number errNum
            if errNum is in {-1743, -1744, -10004, -1712, -600} then error number errNum
            set end of rowsFound to {errNum}
        end try
        """ : """
        if \(eligible) then
            set end of rowsFound to {id of itemRef, name of itemRef, plaintext of itemRef}
        end if
        """
    return """
with timeout of 30 seconds
    set rowsFound to {}
    tell application id "com.apple.Notes"
        \(query)
        repeat with itemRef in picked
            \(extract)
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
    notesLog.notice("Read started. Library \(library, privacy: .public), interactive \(prompt, privacy: .public)")
    let result: Int = autoreleasepool {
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
            return (error?["NSAppleScriptErrorNumber"] as? NSNumber)?.intValue ?? -90004
        }
        guard reply.descriptorType == typeAEList else { return -90004 }
        if !library && reply.numberOfItems == 0 { return -90003 }
        if !library && reply.numberOfItems > 50 { return -90002 }
        var rows = [[String]]()
        var records = Library()
        var unnamed = 0, missingID = 0
        var remaining = capacity
        for i in 0..<reply.numberOfItems {
            guard let item = reply.atIndex(i + 1) else { return -90004 }
            guard item.numberOfItems == (library ? 8 : 3),
                  let id = item.atIndex(1)?.stringValue, !id.isEmpty,
                  let title = item.atIndex(2)?.stringValue,
                  let body = item.atIndex(3)?.stringValue else {
                if !library { return -90004 }
                records.skipped += 1
                records.issue(item.numberOfItems == 1 ? Int(item.atIndex(1)?.int32Value ?? -90004) : -90004)
                continue
            }
            remaining -= title.utf8.count + body.utf8.count
            guard remaining >= 0 else { return -90002 }
            if library {
                guard let html = item.atIndex(4)?.stringValue, let files = item.atIndex(5), files.descriptorType == typeAEList else {
                    records.skipped += 1
                    records.issue(-90004)
                    continue
                }
                var issue = Int(item.atIndex(7)?.int32Value ?? -90004)
                var names = [[String]]()
                for j in 0..<files.numberOfItems {
                    guard let file = files.atIndex(j + 1), file.numberOfItems == 2 else {
                        issue = -90005
                        continue
                    }
                    // Embedded objects can lack file metadata. Keep the entry so the
                    // editor never offers to replace an attachment-bearing note.
                    let key = file.atIndex(1)?.stringValue ?? ""
                    let name = file.atIndex(2)?.stringValue ?? ""
                    if key.isEmpty { missingID += 1 }
                    if name.isEmpty { unnamed += 1 }
                    names.append([key, name.isEmpty ? "Attachment \(j + 1)" : name])
                }
                remaining -= html.utf8.count
                guard remaining >= 0 else {return -90002}
                if issue != 0 {
                    records.limited += 1
                    records.issue(issue)
                }
                // Never replace a note when the attachment/share check was incomplete.
                records.rows.append(NativeNote(id:id, title:title, text:body, html:html, files:names,
                                               shared:issue != 0 || (item.atIndex(6)?.booleanValue ?? true),
                                               modified:item.atIndex(8)?.dateValue.map(milliseconds)))
            } else {
                rows.append([title,body])
            }
        }
        guard let data = try? (library ? JSONEncoder().encode(records) : JSONEncoder().encode(rows)), data.count <= capacity else { return -90002 }
        let final = automationAccess(target, prompt: false)
        guard final == 0 else { return final }
        notesLog.notice("Read complete. Notes \(records.rows.count + rows.count, privacy: .public), skipped \(records.skipped, privacy: .public), limited \(records.limited, privacy: .public), unnamed \(unnamed, privacy: .public), missing ID \(missingID, privacy: .public), code \(records.code, privacy: .public)")
        data.copyBytes(to: output, count: data.count)
        return data.count
    }
    if result <= 0 { notesLog.error("Read failed. Code \(result, privacy: .public)") }
    return result
}
#endif

#if os(macOS)
// Pass the opaque identifier as an Apple event parameter, never script text.
private struct NativeNote: Encodable {
    let id, title, text, html: String
    let files: [[String]]
    let shared:Bool
    let modified: Int64?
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
                  if (password protected of picked) or (name of (get container of picked)) is in \(deletedFolders) then error number -90003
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

// The browser host runs without the desktop event loop. Use the same
// identity, permission and original-HTML checks as the desktop editor.
@_cdecl("sakina_note_action")
public func sakinaNoteAction(_ id: UnsafePointer<CChar>, _ original: UnsafePointer<CChar>,
                             _ replacement: UnsafePointer<CChar>) -> Bool {
    autoreleasepool {
        noteAction(String(cString:id), original:String(cString:original),
                   replacement:String(cString:replacement))
    }
}

@_cdecl("sakina_attachment")
public func exportAttachment(_ note: UnsafePointer<CChar>, _ file: UnsafePointer<CChar>,
                             _ path: UnsafePointer<CChar>) -> Bool {
    autoreleasepool {
        noteAction(String(cString:note),file:String(cString:file),path:String(cString:path))
    }
}
#endif
