#if os(macOS)
  import Contacts
  import EventKit
  import Foundation

  struct VaultItem: Codable {
    let kind, id, title: String
    var detail = "", location = ""
    var people = [String]()
    var start: Int64?
    var writable = false, completed = false
    var modified: Int64?
    var html: String?
  }

  struct VaultCatalog: Encodable {
    var contacts: UInt64?
    var items = [VaultItem]()
  }

  private let directoryKeys = [
    CNContactIdentifierKey, CNContactGivenNameKey, CNContactFamilyNameKey,
    CNContactOrganizationNameKey,
  ].map { $0 as CNKeyDescriptor }

  func catalog(events: Bool, reminders: Bool, directory: Bool, prompt: Bool) async throws -> Data {
    var result = VaultCatalog()
    if directory {
      let contacts = CNContactStore()
      if prompt && CNContactStore.authorizationStatus(for: .contacts) == .notDetermined {
        _ = try? await contacts.requestAccess(for: .contacts)
      }
      try Task.checkCancellation()
      let revision = contactsRevision()
      if revision != 0 {
        var people = [VaultItem]()
        do {
          try contacts.enumerateContacts(with: CNContactFetchRequest(keysToFetch: directoryKeys)) {
            c, _ in
            let name = displayName(c)
            let title = name.isEmpty ? c.organizationName : name
            guard !title.isEmpty else { return }
            people.append(
              VaultItem(
                kind: "Contacts", id: c.identifier, title: title,
                detail: c.organizationName, writable: true))
          }
          if revision == contactsRevision() {
            result.contacts = revision
            result.items = people
          }
        } catch { /* Preserve independent EventKit reads. */  }
      }
    }
    let store = EKEventStore()
    if events && allowed(true) {
      // Bound recurring series. Today is still read separately for planning.
      let now = Date()
      let predicate = store.predicateForEvents(
        withStart: now.addingTimeInterval(-365 * 86400),
        end: now.addingTimeInterval(365 * 86400), calendars: nil)
      for e in store.events(matching: predicate) {
        guard let id = e.eventIdentifier, let start = e.startDate, e.status != .canceled else {
          continue
        }
        let people = (e.attendees ?? []).compactMap { $0.isCurrentUser ? nil : $0.name }
        result.items.append(
          VaultItem(
            kind: "Calendar", id: id, title: e.title ?? "Untitled event",
            detail: e.calendar.title, location: e.location ?? "", people: people,
            start: milliseconds(start),
            writable: e.calendar.allowsContentModifications && !e.hasAttendees
              && !e.hasRecurrenceRules && !e.isDetached,
            modified: e.lastModifiedDate.map(milliseconds)))
      }
      if !allowed(true) { result.items.removeAll { $0.kind == "Calendar" } }
    }
    try Task.checkCancellation()
    if reminders && allowed(false) {
      let predicate = store.predicateForReminders(in: nil)
      let rows: [VaultItem]? = await withCheckedContinuation { continuation in
        store.fetchReminders(matching: predicate) { reminders in
          continuation.resume(
            returning: reminders?.compactMap { r in
              guard let list = r.calendar else { return nil }
              return VaultItem(
                kind: "Reminders", id: r.calendarItemIdentifier,
                title: r.title ?? "Untitled reminder",
                detail: list.title, start: r.dueDateComponents?.date.map(milliseconds),
                writable: list.allowsContentModifications && !r.hasRecurrenceRules,
                completed: r.isCompleted, modified: r.lastModifiedDate.map(milliseconds))
            })
        }
      }
      if let rows, allowed(false) { result.items += rows }
    }
    try Task.checkCancellation()
    return try JSONEncoder().encode(result)
  }

  func createRecord(_ kind: String, _ value: String, _ day: String?, _ start: Int64?, _ end: Int64?) throws -> Bool {
    guard !value.isEmpty else { return false }
    if kind == "Notes" { return createNote(value) }
    let store = EKEventStore()
    switch kind {
    case "Reminders":
      guard allowed(false), let list = store.defaultCalendarForNewReminders(),
        list.allowsContentModifications else { return false }
      let reminder = EKReminder(eventStore: store)
      reminder.calendar = list
      reminder.title = value
      if let day {
        let parts = day.split(separator: "-").compactMap { Int($0) }
        guard parts.count == 3 else { return false }
        let date = DateComponents(calendar: Calendar(identifier: .gregorian),
          year: parts[0], month: parts[1], day: parts[2])
        guard date.isValidDate else { return false }
        reminder.dueDateComponents = date
      }
      try store.save(reminder, commit: true)
    case "Calendar":
      guard allowed(true), let calendar = store.defaultCalendarForNewEvents,
        calendar.allowsContentModifications, let start, let end, end > start else { return false }
      let event = EKEvent(eventStore: store)
      event.calendar = calendar
      event.title = value
      event.startDate = Date(timeIntervalSince1970: Double(start) / 1000)
      event.endDate = Date(timeIntervalSince1970: Double(end) / 1000)
      try store.save(event, span: .thisEvent, commit: true)
    default: return false
    }
    return true
  }

  // Reload by native identity and compare the version before changing any field.
  func change(_ item: VaultItem, _ value: String, _ done: Bool) throws -> Bool {
    guard !item.id.isEmpty, !value.isEmpty, item.writable else { return false }
    switch item.kind {
    case "Notes":
      if done, let original = item.html, !original.isEmpty {
        return noteAction(item.id, original: original, replacement: value)
      }
      return !done && noteAction(item.id)
    case "Contacts":
      guard contactsRevision() != 0 else { return false }
      let store = CNContactStore()
      let c = try store.unifiedContact(withIdentifier: item.id, keysToFetch: directoryKeys)
      guard c.identifier == item.id, c.organizationName == item.detail,
        (displayName(c).isEmpty ? c.organizationName : displayName(c)) == item.title,
        let edit = c.mutableCopy() as? CNMutableContact
      else { return false }
      edit.organizationName = value
      let request = CNSaveRequest()
      request.update(edit)
      try store.execute(request)
    case "Calendar":
      let store = EKEventStore()
      guard allowed(true), let e = store.event(withIdentifier: item.id),
        e.calendar.allowsContentModifications,
        !e.hasAttendees, !e.hasRecurrenceRules, !e.isDetached, e.title == item.title,
        milliseconds(e.startDate) == item.start, let changed = e.lastModifiedDate,
        milliseconds(changed) == item.modified
      else { return false }
      e.title = value
      try store.save(e, span: .thisEvent, commit: true)
    case "Reminders":
      let store = EKEventStore()
      guard allowed(false), let r = store.calendarItem(withIdentifier: item.id) as? EKReminder,
        r.calendar.allowsContentModifications, !r.hasRecurrenceRules, r.title == item.title,
        r.isCompleted == item.completed, let changed = r.lastModifiedDate,
        milliseconds(changed) == item.modified
      else { return false }
      r.title = value
      if r.isCompleted != done { r.isCompleted = done }
      try store.save(r, commit: true)
    default: return false
    }
    return true
  }
#endif
