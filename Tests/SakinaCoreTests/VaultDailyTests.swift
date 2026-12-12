import Foundation
import XCTest
@testable import SakinaCore

final class VaultDailyTests: XCTestCase {
    private let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    private var files: VaultFiles { VaultFiles(root: folder) }

    override func tearDownWithError() throws {
        try FileManager.default.removeItem(at: folder)
    }

    func testDailyQuotePrefersNestedFinalQuotesAndIgnoresMarkdownScaffolding() throws {
        try note("Sakina Quotes.md", "> A different collection.")
        try note(".obsidian/Final Quotes.md", "1. Private configuration")
        let source = try note("Reading/Final Quotes.md", """
            ---
            1. An example property
            ---
            > [!note]
            > Background about the collection.

            ```markdown
            1. A fake quote in a code sample
            ```

            ## Collected lines
            1) “Take the longer way home.” — Field notes
            2) A quiet walk can change the day. - Sample workshop

            > Leave room for a good surprise.
            > — Letter home
            """)
        let first = try XCTUnwrap(files.dailyQuote(day: 0))
        XCTAssertEqual(first.source, source)
        XCTAssertEqual(first.text, "Take the longer way home.")
        XCTAssertEqual(first.attribution, "Field notes")
        let second = try XCTUnwrap(files.dailyQuote(day: 1))
        XCTAssertEqual(second.text, "A quiet walk can change the day.")
        XCTAssertEqual(second.attribution, "Sample workshop")
        let third = try XCTUnwrap(files.dailyQuote(day: 2))
        XCTAssertEqual(third.text, "Leave room for a good surprise.")
        XCTAssertEqual(third.attribution, "Letter home")
        XCTAssertEqual(try files.dailyQuote(day: 3)?.text, first.text)
    }

    func testDailyPointerKeepsTheSameQuoteAfterReorderingAndInsertion() throws {
        try note("Sakina Quotes.md", "1. First light.\n2. Second thought.")
        let selection = try XCTUnwrap(files.dailyQuote(day: 0)).pointer
        try note("Sakina Quotes.md", "1. Second thought.\n2. Another line.\n3. First light.")
        XCTAssertEqual(try files.dailyQuote(day: 0, selection: selection)?.text, "First light.")
        XCTAssertEqual(try files.dailyQuote(day: 0)?.text, "Second thought.")
    }

    func testDailyQuoteSkipsLinkedAndNonCollectionFiles() throws {
        let target = try note("Reflection.md", "> A private passage.")
        try FileManager.default.createSymbolicLink(at: folder.appendingPathComponent("Final Quotes.md"),
                                                   withDestinationURL: target)
        XCTAssertNil(try files.dailyQuote(day: 0))
    }

    func testSelectedMarkdownReadsBlockquotesAndStandaloneAttributions() throws {
        let source = try note("Field Notes.md", """
            # Field notes

            - Ignore this ordinary list item.

            > Keep going — even slowly.
            > There is time.
            > — Field notes

            ```markdown
            > Ignore this example.
            ```

            > Leave room for a surprise.
            """)
        let quotes = try QuoteCollection.read(at: source)
        XCTAssertEqual(quotes.map(\.text), ["Keep going — even slowly. There is time.", "Leave room for a surprise."])
        XCTAssertEqual(quotes.map(\.attribution), ["Field notes", nil])
        XCTAssertEqual(quotes.map(\.source), [source, source])
    }

    func testSelectedFinalQuotesStillReadsLegacyLists() throws {
        let source = try note("Final Quotes.md", "1) “Take the longer way home.” — Field notes")
        let quote = try XCTUnwrap(QuoteCollection.read(at: source).first)
        XCTAssertEqual(quote.text, "Take the longer way home.")
        XCTAssertEqual(quote.attribution, "Field notes")
    }

    func testSelectedCollectionRejectsUnusableFiles() throws {
        let empty = try note("Empty.md", "# Heading\n- An ordinary list item")
        let target = try note("Valid.md", "> A quiet morning.")
        let link = folder.appendingPathComponent("Linked.md")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: target)
        let text = try note("Wrong.txt", "> A quiet morning.")
        XCTAssertThrowsError(try QuoteCollection.read(at: empty))
        XCTAssertThrowsError(try QuoteCollection.read(at: link))
        XCTAssertThrowsError(try QuoteCollection.read(at: text))
    }

    func testMixedSelectionKeepsTheSameReadingAfterCollectionEdits() throws {
        let source = try note("Field Notes.md", "> First light.\n\n> Second thought.")
        let quotes = try QuoteCollection.read(at: source)
        let preset = try XCTUnwrap(DailyQuote.select(day: 4, presetCount: 2, collection: quotes))
        let personal = try XCTUnwrap(DailyQuote.select(day: 7, presetCount: 2, collection: quotes))
        XCTAssertEqual(preset, .preset(0))
        XCTAssertEqual(personal, .collection(quotes[1]))

        try note("Field Notes.md", "> Second thought.\n\n> Another line.\n\n> First light.")
        let edited = try QuoteCollection.read(at: source)
        XCTAssertEqual(DailyQuote.select(day: 4, presetCount: 2, collection: edited, selection: preset.pointer), preset)
        XCTAssertEqual(DailyQuote.select(day: 7, presetCount: 2, collection: edited, selection: personal.pointer), personal)
        XCTAssertEqual(DailyQuote.select(day: 0, presetCount: 0, collection: edited), .collection(edited[0]))
    }

    func testRecentNotesUseModificationTimeAndSkipAppScratchAndLinks() throws {
        let older = Date(timeIntervalSince1970: 1_000_000)
        let newer = older.addingTimeInterval(5)
        let first = try note("Reading/Recent.md", "Private body", date: newer)
        let second = try note("Archive-sized.md", "Private body", date: older)
        try note(".obsidian/settings.md", "Hidden", date: newer)
        try note("Sakina Tasks.md", "App scratch", date: newer)
        try note("Generated/Output.md", "Generated", date: newer)
        try note("Reading/attachment.txt", "Attachment", date: newer)
        let link = folder.appendingPathComponent("linked.md")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: first)
        let recent = try files.recentNotes()
        XCTAssertEqual(recent.map(\.url), [first, second])
        XCTAssertEqual(recent.map(\.modified), [newer, older])
        XCTAssertTrue(try files.isOpenableNote(first))
        XCTAssertFalse(try files.isOpenableNote(link))
    }

    @discardableResult
    private func note(_ path: String, _ text: String, date: Date? = nil) throws -> URL {
        let url = folder.appendingPathComponent(path)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(text.utf8).write(to: url)
        if let date { try FileManager.default.setAttributes([.modificationDate: date], ofItemAtPath: url.path) }
        return url
    }
}
