// This isolated fixture omits Bridge.swift and its EventKit dependencies.
func milliseconds(_ date: Date) -> Int64 {
    Int64((date.timeIntervalSince1970 * 1000).rounded())
}

// Compile against Notes, then run only an in-memory list of AppleScript records.
for library in [true, false] {
    let source = notesScript(library)
    var error: NSDictionary?
    precondition(NSAppleScript(source: source)!.compileAndReturnError(&error), "Invalid Notes script")
    let records = """
    set picked to {}
    repeat with folderLabel in {"Recently Deleted", "Trash", "Deleted", "Zuletzt gelöscht", missing value}
        set end of picked to {container:{name:contents of folderLabel}, password protected:false}
    end repeat
    set end of picked to {container:{name:"Work"}, password protected:true}
    set end of picked to {container:{name:"Work"}, password protected:false, id:"1", name:"Deleted", plaintext:"Keep", body:"Keep", attachments:{}, shared:false}
    """
    let fixture = source
        .replacingOccurrences(of: "tell application", with: "using terms from application")
        .replacingOccurrences(of: "end tell", with: "end using terms from")
        .replacingOccurrences(of: library ? "set picked to every note" : "set picked to selection", with: records)
    precondition(!fixture.contains("tell application"))
    let rows = NSAppleScript(source: fixture)!.executeAndReturnError(&error)
    precondition(error == nil, String(describing: error))
    precondition(rows.numberOfItems == 1 && rows.atIndex(1)?.atIndex(3)?.stringValue == "Keep")
}
