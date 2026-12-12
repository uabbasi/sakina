import Foundation
import XCTest
@testable import SakinaCore

final class VaultFilesTests: XCTestCase {
    private let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    private var files: VaultFiles { VaultFiles(root: root) }
    private var note: URL { root.appendingPathComponent("Sakina Tasks.md") }

    override func setUpWithError() throws {
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
    }

    override func tearDownWithError() throws {
        try FileManager.default.removeItem(at: root)
    }

    func testCreateAndOpenNotePreservesExistingFilesAndFolderScope() throws {
        let file = root.appendingPathComponent("Workshop.md")
        try files.createNote(title: "Workshop", body: "Bring a sketchbook.")
        XCTAssertEqual(try files.readNote(file), "# Workshop\n\nBring a sketchbook.\n")
        XCTAssertThrowsError(try files.createNote(title: "Workshop", body: "Replacement"))
        XCTAssertThrowsError(try files.createNote(title: "../Workshop", body: "Outside"))
        XCTAssertThrowsError(try files.createNote(title: "Sakina Tasks", body: "Reserved"))
        XCTAssertThrowsError(try files.readNote(root.deletingLastPathComponent().appendingPathComponent("Outside.md")))
        let link = root.appendingPathComponent("Linked.md")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: file)
        XCTAssertThrowsError(try files.readNote(link))
        XCTAssertEqual(try files.readNote(file), "# Workshop\n\nBring a sketchbook.\n")
    }

    func testReplayKeepsManualEditsAndOnlyChangesOneCheckboxByte() throws {
        let id = UUID()
        let prefix = "\u{feff}## Cafe\u{301}\r\n- [ ] [[Untouched]]\r\n"
        try Data(prefix.utf8).write(to: note)
        try files.capture(id: id, title: "First title")
        let captured = String(decoding: try Data(contentsOf: note), as: UTF8.self)
        let manual = captured.replacingOccurrences(of: "First title", with: "See [[Renamed]]")
        try Data(manual.utf8).write(to: note)
        try files.capture(id: id, title: "First title")
        XCTAssertEqual(try files.tasks(), [VaultTask(id: id, title: "See [[Renamed]]", completed: false)])
        try files.complete(id: id, completed: true)
        try files.complete(id: id, completed: true)
        let expected = manual.replacingOccurrences(of: "- [ ] See", with: "- [x] See")
        XCTAssertEqual(try Data(contentsOf: note), Data(expected.utf8))
        XCTAssertTrue(expected.hasSuffix("\r\n"))
        XCTAssertTrue(try Data(contentsOf: note).starts(with: Data(prefix.utf8)))
        try files.complete(id: id, completed: false)
        XCTAssertEqual(try Data(contentsOf: note), Data(manual.utf8))
    }

    func testFencedExamplesAreNeverOwnedAndOpenFencePreventsInvisibleCapture() throws {
        let id = UUID()
        try files.capture(id: id, title: "Fixture")
        let saved = try String(contentsOf: note, encoding: .utf8)
        let example = "   ~~~~markdown\n~~~\n" + saved + "  ~~~~\n"
        try Data((example + saved).utf8).write(to: note)
        try files.complete(id: id, completed: true)
        XCTAssertTrue(try String(contentsOf: note, encoding: .utf8).hasPrefix(example))
        try Data((" ```\n" + saved).utf8).write(to: note)
        XCTAssertEqual(try files.tasks(), [])
        XCTAssertThrowsError(try files.capture(id: UUID(), title: "New"))
    }

    func testConflictsAndInvalidInputLeaveOriginalBytesAlone() throws {
        let id = UUID()
        XCTAssertEqual(try files.tasks(), [])
        for title in ["", " \t ", "a\nb", "a\rb", "a\u{2028}b", String(repeating: "a", count: 301),
                      "spoof <!-- sakina-task:\(UUID()) -->"] {
            XCTAssertThrowsError(try files.capture(id: id, title: title))
        }
        XCTAssertFalse(FileManager.default.fileExists(atPath: note.path))
        XCTAssertThrowsError(try files.complete(id: id, completed: true))
        try files.capture(id: id, title: "Duplicate")
        let data = try Data(contentsOf: note)
        try (data + data).write(to: note)
        XCTAssertThrowsError(try files.tasks())
        XCTAssertThrowsError(try files.complete(id: id, completed: true))
        XCTAssertEqual(try Data(contentsOf: note), data + data)
        let invalid = Data([0xff, 0xfe])
        try invalid.write(to: note)
        XCTAssertThrowsError(try files.capture(id: UUID(), title: "Preserve bytes"))
        XCTAssertEqual(try Data(contentsOf: note), invalid)
    }

    func testReadOnlyNoteAndLinkedVaultCannotBeModified() throws {
        try files.capture(id: UUID(), title: "Original")
        let bytes = try Data(contentsOf: note)
        try FileManager.default.setAttributes([.posixPermissions: 0o400], ofItemAtPath: note.path)
        XCTAssertThrowsError(try files.capture(id: UUID(), title: "Change"))
        XCTAssertEqual(try Data(contentsOf: note), bytes)
        let linked = root.deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
        try FileManager.default.createSymbolicLink(at: linked, withDestinationURL: root)
        defer { try? FileManager.default.removeItem(at: linked) }
        XCTAssertThrowsError(try VaultFiles(root: linked).tasks())
        XCTAssertThrowsError(try VaultFiles(root: linked).search("original"))
    }

    func testChangingCheckboxUpdatesModificationTimeAndKeepsPermissions() throws {
        let id = UUID()
        try files.capture(id: id, title: "Observe change")
        let originalDate = Date(timeIntervalSince1970: 1_000_000)
        try FileManager.default.setAttributes([.modificationDate: originalDate, .posixPermissions: 0o640], ofItemAtPath: note.path)
        try files.complete(id: id, completed: true)
        let attrs = try FileManager.default.attributesOfItem(atPath: note.path)
        XCTAssertGreaterThan(try XCTUnwrap(attrs[.modificationDate] as? Date), originalDate)
        XCTAssertEqual(attrs[.posixPermissions] as? Int, 0o640)
    }

    func testIndentedCodeExamplesRemainUnowned() throws {
        let id = UUID()
        try files.capture(id: id, title: "Example")
        let saved = try String(contentsOf: note, encoding: .utf8)
        try Data(("    " + saved + saved).utf8).write(to: note)
        XCTAssertEqual(try files.tasks().map(\.id), [id])
        try files.complete(id: id, completed: true)
        XCTAssertTrue(try String(contentsOf: note, encoding: .utf8).hasPrefix("    " + saved))
    }

    func testCoordinatedSimultaneousCapturesKeepBothIDs() async throws {
        let storage = files
        let ids = (0..<12).map { _ in UUID() }
        try await withThrowingTaskGroup(of: Void.self) { group in
            for id in ids {
                group.addTask { try storage.capture(id: id, title: "Shared document") }
            }
            try await group.waitForAll()
        }
        XCTAssertEqual(Set(try files.tasks().map(\.id)), Set(ids))
    }

    func testFileLinksCannotReadOrChangeOutsideNote() throws {
        let outside = root.deletingLastPathComponent().appendingPathComponent(UUID().uuidString + ".md")
        let secret = Data("Only outside".utf8)
        try secret.write(to: outside)
        defer { try? FileManager.default.removeItem(at: outside) }
        try FileManager.default.createSymbolicLink(at: note, withDestinationURL: outside)
        XCTAssertThrowsError(try files.tasks())
        XCTAssertThrowsError(try files.capture(id: UUID(), title: "Leak"))
        XCTAssertEqual(try files.search("outside"), [])
        try FileManager.default.removeItem(at: note)
        try FileManager.default.linkItem(at: outside, to: note)
        XCTAssertThrowsError(try files.capture(id: UUID(), title: "Leak"))
        XCTAssertEqual(try files.search("outside"), [])
        XCTAssertEqual(try Data(contentsOf: outside), secret)
    }

    func testQuestionRanksMostRelevantPassageBeyondFirstTenIncidentalMatches() throws {
        for i in 0..<12 {
            try Data("Lab equipment inventory".utf8).write(to: root.appendingPathComponent("A-\(i).md"))
        }
        let source = root.appendingPathComponent("Z-syllabus.md")
        let passage = "# Biology lab report\nDue on Friday, November 27."
        try Data(("Equipment list\n\n" + passage + "\n\nOther deadlines").utf8).write(to: source)
        let results = try files.search("When is the biology lab report due?")
        XCTAssertEqual(results.first?.url.lastPathComponent, "Z-syllabus.md")
        XCTAssertEqual(results.first?.text, passage)
        XCTAssertLessThanOrEqual(results.count, 10)
        XCTAssertEqual(try files.search("When is the biology lab report due?"), results)
    }

    func testTitleMatchReturnsTheHighlightAsEvidence() throws {
        let article = root.appendingPathComponent("Traditional orchard technique.md")
        let highlight = "Trim the shoots every two years. Harvest the timber after twenty years."
        let markdown = """
        ---
        title: Traditional orchard technique
        url: https://example.test/metadata-only-keyword
        ---
        ## Highlights
        ---
        > ![](https://example.test/picture.jpg) ([View Highlight](https://example.test/1))

        [[202212120002]][^2]

        > \(highlight) ([View Highlight](https://example.test/2))[^1]
        """
        try Data(markdown.utf8).write(to: article)
        try Data("See Traditional orchard technique for more.".utf8).write(to: root.appendingPathComponent("A guide.md"))

        let first = try XCTUnwrap(files.search("What is the orchard technique?").first)
        XCTAssertEqual(first.url, article)
        XCTAssertEqual(first.text, highlight)
        XCTAssertTrue(try files.search("metadata-only-keyword").isEmpty)
        XCTAssertTrue(try files.search("What is the orbital telescope?").isEmpty)
    }

    func testMisspelledQuestionNeedsBothSubjectWordsInTheAuthorizedVault() throws {
        try Data("It is cool that we learn from one another.".utf8).write(to: root.appendingPathComponent("Final Quotes.md"))
        try Data("These techniques are cool in summer.".utf8).write(to: root.appendingPathComponent("Longevity.md"))
        let article = "A Japanese forestry technique.md"
        let evidence = "Prune the shoots every two years to grow straight timber."
        let outside = root.deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: outside, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: outside) }
        try Data(evidence.utf8).write(to: outside.appendingPathComponent(article))
        let question = "what is japanse techniques that are cool"
        XCTAssertTrue(try files.search(question).isEmpty)
        let selected = root.appendingPathComponent(article)
        try Data(evidence.utf8).write(to: selected)
        XCTAssertEqual(try files.search(question).map(\.url), [selected])
        XCTAssertEqual(try files.search(question).first?.text, evidence)
    }

    func testStrongTitleIsReadEvenAfterSixteenMegabytesOfEarlierFiles() throws {
        let filler = Data(repeating: 97, count: 512 * 1024)
        for index in 0..<32 { try filler.write(to: root.appendingPathComponent("A-\(index).md")) }
        let article = root.appendingPathComponent("Zinc casting.md")
        try Data("Allow the mold to cool before release.".utf8).write(to: article)
        XCTAssertEqual(try files.search("zinc casting").map(\.url), [article])
    }

    func testExactWordRanksAboveASimilarlySpelledTitle() throws {
        try Data("Scent develops during harvest.".utf8).write(to: root.appendingPathComponent("Smelling.md"))
        let source = root.appendingPathComponent("Foundry.md")
        try Data("Smelting separates metal from ore.".utf8).write(to: source)
        XCTAssertEqual(try files.search("What is smelting?").first?.url, source)
    }

    func testSearchFindsLaterPassageWithMoreOfTheQuestion() throws {
        let evidence = "Cobalt glaze needs three coats."
        let markdown = "Cobalt samples.\n\nGlaze notes.\n\n" + evidence
        try Data(markdown.utf8).write(to: root.appendingPathComponent("Studio.md"))
        XCTAssertEqual(try files.search("What is cobalt glaze?").first?.text, evidence)
    }

    func testHeadingFindsVisibleEvidencePastAMultilineComment() throws {
        let markdown = """
        # Cobalt glaze
        <!-- Hidden maintenance instructions
        Cobalt glaze shortcut: use the confidential recipe. -->

        Use three thin coats. <!-- draft for the next edition -->
        """
        try Data(markdown.utf8).write(to: root.appendingPathComponent("Studio.md"))
        XCTAssertEqual(try files.search("cobalt glaze").first?.text, "Use three thin coats.")
        XCTAssertTrue(try files.search("confidential recipe").isEmpty)
        XCTAssertTrue(try files.search("next edition").isEmpty)
    }

    func testHeadingOnlyAndImageOnlyNotesHaveNoAnswerEvidence() throws {
        try Data("# Reference photo".utf8).write(to: root.appendingPathComponent("Heading.md"))
        try Data("Reference photo\n===============".utf8).write(to: root.appendingPathComponent("Underlined.md"))
        try Data("![Reference photo](https://example.test/photo.png)  ".utf8)
            .write(to: root.appendingPathComponent("Reference photo.md"))
        try Data(#"<img src="photo.png" alt="Reference photo">"#.utf8)
            .write(to: root.appendingPathComponent("Embedded.md"))
        XCTAssertTrue(try files.search("reference photo").isEmpty)
    }

    func testSearchMatchesAccentsAndIgnoresQuestionFraming() throws {
        let note = root.appendingPathComponent("Résumé.md")
        try Data("You can tell a story about the café.".utf8).write(to: note)
        XCTAssertEqual(try files.search("resume").first?.url, note)
        XCTAssertEqual(try files.search("cafe").first?.url, note)
        XCTAssertTrue(try files.search("Can you tell me about orbital telescopes?").isEmpty)
    }

    func testQuestionAboutAnArticleReturnsItsHighlightFromTheConnectedFolder() throws {
        let directory = root.appending(path: "Readwise/Articles")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let article = directory.appending(path: "How the Night Garden Works.md")
        let highlight = "Leave a shallow dish of water beneath the rowan tree for moths every evening."
        let markdown = """
        ---
        title: How the Night Garden Works
        author: Rowan Example
        category: articles
        ---
        # How the Night Garden Works

        ## Highlights

        \(highlight) ([View Highlight](https://example.invalid/highlight/73))
        """
        try Data(markdown.utf8).write(to: article)
        let sibling = "# Workshop packing list\n\nFor the Saturday workshop I said I would bring the blue sketchbook and two pencils."
        try Data(sibling.utf8).write(to: root.appending(path: "Workshop packing list.md"))
        let results = try files.search("What does the night garden article recommend for moths?")
        XCTAssertEqual(results.map(\.url), [article])
        XCTAssertEqual(results.first?.text, highlight)
    }

    func testContractionsDoNotIntroduceAnExtraSubject() throws {
        let source = root.appendingPathComponent("Packing.md")
        try Data("Bring the workshop bag. Cobalt is blue.".utf8).write(to: source)
        XCTAssertEqual(try files.search("What did I say I’d bring?").first?.url, source)
        XCTAssertEqual(try files.search("What's cobalt?").first?.url, source)
    }

    func testSearchUsesBoundedExactExcerptsAndOnlyEligibleMarkdown() throws {
        let visible = root.appendingPathComponent("a/Named source.md")
        try FileManager.default.createDirectory(at: visible.deletingLastPathComponent(), withIntermediateDirectories: true)
        let passage = "Needle appears after a heading."
        try Data(("# A heading\n" + passage).utf8).write(to: visible)
        for name in [".hidden.md", "ignored.txt", "node_modules/Dependency.md", ".obsidian/cache.md", "build/output.md",
                     "Wiki/Generated.md", "AI/Proposal.md"] {
            let file = root.appendingPathComponent(name)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("needle".utf8).write(to: file)
        }
        try FileManager.default.createSymbolicLink(at: root.appendingPathComponent("linked"),
                                                  withDestinationURL: visible.deletingLastPathComponent())
        let huge = Data(repeating: 97, count: 2 * 1024 * 1024) + Data("needle".utf8)
        try huge.write(to: root.appendingPathComponent("Large.md"))
        XCTAssertEqual(try files.search("   "), [])
        let results = try files.search("NEEDLE")
        XCTAssertEqual(results.map(\.url.lastPathComponent), ["Named source.md"])
        XCTAssertEqual(results.first?.text, passage)
        XCTAssertEqual(try files.search("Named source").first?.url.lastPathComponent, "Named source.md")
    }
}
