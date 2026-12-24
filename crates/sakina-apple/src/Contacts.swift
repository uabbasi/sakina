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
private let changes = AppleStoreRevision(.CNContactStoreDidChange)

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

// Phone matching is a separate opt-in on the already selected card. Never
// read numbers from name search, email preview or the rest of the directory.
private struct SelectedPhone: Encodable {
    let id: String
    let revision: UInt64
    let number: String?
}

func selectedPhone(id: String, revision: UInt64) async throws -> Data? {
    try Task.checkCancellation()
    guard !id.isEmpty, revision != 0, contactsRevision() == revision else { return nil }
    let keys: [CNKeyDescriptor] = [CNContactIdentifierKey as CNKeyDescriptor, CNContactPhoneNumbersKey as CNKeyDescriptor]
    let card = try CNContactStore().unifiedContact(withIdentifier: id, keysToFetch: keys)
    try Task.checkCancellation()
    guard card.identifier == id, contactsRevision() == revision else { return nil }
    let number = card.phoneNumbers.first?.value.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    let result = SelectedPhone(id: id, revision: revision, number: number?.isEmpty == false ? number : nil)
    return try JSONEncoder().encode(["phone": result])
}
