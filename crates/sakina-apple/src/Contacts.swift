// Search and detail are deliberately separate. The first query reads name
// components and identifiers only. Selecting a match fetches that one card.
import Contacts
import Foundation

private struct Name: Encodable {
    let id, name: String
    init(_ person: CNContact) {
        id = person.identifier
        var components = PersonNameComponents()
        components.givenName = person.givenName
        components.familyName = person.familyName
        let display = PersonNameComponentsFormatter.localizedString(from: components, style: .default)
        name = display.isEmpty ? "Unnamed contact" : display
    }
}

private struct Matches: Encodable {
    let revision: UInt64
    let names: [Name]
}

private struct Card: Encodable {
    let revision: UInt64
    let id, name: String
    let email, organization: String?
}

// Apple's status may remain .limited while the person changes which cards
// are visible. Invalidate results on any store change, including an edit.
private final class ContactRevision {
    private let lock = NSLock()
    private var value: UInt64 = 1
    private var observation: NSObjectProtocol?

    init() {
        observation = NotificationCenter.default.addObserver(
            forName: .CNContactStoreDidChange, object: nil, queue: nil
        ) { [weak self] _ in
            self?.increment()
        }
    }

    func current() -> UInt64 {
        lock.lock()
        defer { lock.unlock() }
        return value
    }

    private func increment() {
        lock.lock()
        value &+= 1
        lock.unlock()
    }
}

private let changes = ContactRevision()

@_cdecl("sakina_contacts_revision")
public func contactsRevision() -> UInt64 {
    let status = CNContactStore.authorizationStatus(for: .contacts)
    if status == .authorized { return changes.current() }
    #if os(iOS)
    if #available(iOS 18.0, *), status == .limited { return changes.current() }
    #endif
    return 0
}

// Stay off the main actor for synchronous Contacts lookups. A notification
// or permission change during either read invalidates the entire result.
func contactResults(name: String?, id: String?, expected: UInt64?, prompt: Bool) async throws -> Data? {
    let store = CNContactStore()
    if prompt, CNContactStore.authorizationStatus(for: .contacts) == .notDetermined {
        _ = try await store.requestAccess(for: .contacts)
    }
    try Task.checkCancellation()
    let revision = contactsRevision()
    guard revision != 0 else { return nil }
    let keys: [CNKeyDescriptor] = [
        CNContactIdentifierKey as CNKeyDescriptor, CNContactGivenNameKey as CNKeyDescriptor,
        CNContactFamilyNameKey as CNKeyDescriptor
    ]
    let encoder = JSONEncoder()
    if let name, !name.isEmpty, name.count <= 120, id == nil {
        let request = CNContactFetchRequest(keysToFetch: keys)
        request.predicate = CNContact.predicateForContacts(matchingName: name)
        var names: [Name] = []
        try store.enumerateContacts(with: request) { contact, stop in
            names.append(Name(contact))
            if names.count >= 20 { stop.pointee = true }
        }
        guard revision == contactsRevision() else { return nil }
        return try encoder.encode(["matches": Matches(revision: revision, names: names)])
    }
    guard let id, !id.isEmpty, expected == revision else { return nil }
    let details = try store.unifiedContact(withIdentifier: id, keysToFetch: keys + [
        CNContactOrganizationNameKey as CNKeyDescriptor, CNContactEmailAddressesKey as CNKeyDescriptor
    ])
    guard revision == contactsRevision(), details.identifier == id else { return nil }
    let organization = details.organizationName.trimmingCharacters(in: .whitespacesAndNewlines)
    let email = details.emailAddresses.first.map { ($0.value as String).trimmingCharacters(in: .whitespacesAndNewlines) }
    let card = Card(revision: revision, id: id, name: Name(details).name,
                    email: email?.isEmpty == false ? email : nil,
                    organization: organization.isEmpty ? nil : organization)
    return try encoder.encode(["contact": card])
}
