// Value fixtures only. Never open CNContactStore or request access.
let testCard = CNMutableContact()
testCard.phoneNumbers = [CNLabeledValue(label: nil, value: CNPhoneNumber(stringValue: "+1 (202) 555-0123"))]
testCard.emailAddresses = [CNLabeledValue(label: nil, value: "Robin@example.org" as NSString)]
precondition(ContactLookup(handle: "+12025550123").exact(testCard))
precondition(!ContactLookup(handle: "2025550123").exact(testCard))
precondition(!ContactLookup(handle: "12025550123").exact(testCard))
precondition(!ContactLookup(handle: "+12025550124").exact(testCard))
precondition(!matchesNumber("+1 (202) 555-0123 ext. 12", "+1202555012312"))
precondition(ContactLookup(handle: "robin@example.org").exact(testCard))
precondition(!ContactLookup(handle: "robin+tag@example.org").exact(testCard))
precondition(!ContactLookup(handle: "ro.bin@example.org").exact(testCard))
for handle in ["robin@example.org", "+12025550123"] {
    let request = ContactLookup(handle: handle).request()
    precondition(request.predicate != nil && request.keysToFetch.count == 3)
}
