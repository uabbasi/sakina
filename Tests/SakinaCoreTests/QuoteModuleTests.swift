import XCTest
@testable import SakinaCore

final class QuoteModuleTests: XCTestCase {
    private let manifest = #"{"version":1,"id":"org.example.field-notes","name":"Field Notes Quotes","presentation":"readingPage","presets":[{"text":"Take the longer way home.","attribution":"Field notes","work":"A pocket guide","source":"https://example.org/notes","landscape":"Tideland"}]}"#

    func testAnImportedDefinitionKeepsItsStableIDAndOptionalAttribution() throws {
        let module = try QuoteModuleDefinition(manifest: Data(manifest.utf8))
        XCTAssertEqual(module.id, "org.example.field-notes")
        XCTAssertEqual(module.name, "Field Notes Quotes")
        XCTAssertFalse(module.isBuiltIn)
        XCTAssertTrue(module.usesReadingPage)
        XCTAssertEqual(module.presets.first?.text, "Take the longer way home.")
        XCTAssertEqual(module.presets.first?.attribution, "Field notes")
        XCTAssertEqual(module.presets.first?.work, "A pocket guide")
        XCTAssertEqual(module.presets.first?.source?.absoluteString, "https://example.org/notes")
        XCTAssertEqual(module.presets.first?.landscape, "Tideland")
        XCTAssertEqual(try JSONDecoder().decode(QuoteModuleDefinition.self, from: JSONEncoder().encode(module)), module)
        XCTAssertEqual(Catalog.quoteModule(module).actions, [.readQuotes])
        XCTAssertEqual(QuoteModuleDefinition.builtIn.id, "sakina.quotes")
        let presets = QuoteModuleDefinition.builtIn.presets
        XCTAssertEqual(presets.count, 7)
        XCTAssertEqual(Set(presets.map(\.text)).count, presets.count)
        XCTAssertFalse(QuoteModuleDefinition.builtIn.usesReadingPage)
    }

    func testInvalidVersionsIdentitiesAndResourcesAreRejected() {
        let invalid = [(#""version":1"#, #""version":2"#),
                       ("readingPage", "html"),
                       ("org.example.field-notes", "sakina.quotes"),
                       ("org.example.field-notes", "not-namespaced"),
                       ("org.example.field-notes", "org..example"),
                       ("org.example.field-notes", "org.example.notes "),
                       ("Field Notes Quotes", "   "),
                       ("Take the longer way home.", "   "),
                       ("https://example.org/notes", "file:///tmp/notes"),
                       ("https://example.org/notes", "https://person:password@example.org/"),
                       ("https://example.org/notes", "https:///notes"),
                       ("Tideland", "../../other-image")]
        for (original, replacement) in invalid {
            let data = Data(manifest.replacingOccurrences(of: original, with: replacement).utf8)
            XCTAssertThrowsError(try QuoteModuleDefinition(manifest: data), "Accepted \(replacement)")
        }
        XCTAssertThrowsError(try QuoteModuleDefinition(manifest: Data(repeating: 0x20, count: 131_073)))
        XCTAssertThrowsError(try QuoteModuleDefinition(manifest: Data(#"{"version":1,"id":"org.example.empty","name":"Empty","presets":[]}"#.utf8)))
    }
}
