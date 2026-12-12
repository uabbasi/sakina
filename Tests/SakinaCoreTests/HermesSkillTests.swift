import Darwin
import XCTest
@testable import SakinaCore

final class HermesSkillTests: XCTestCase {
    func testPreservesInstructionsAndReadsOnlyTopLevelMetadata() throws {
        let body = "\r\n# Meeting prep\r\n\r\n!`./build-context`\r\n[Template](references/template.md)\r\n"
        let document = "\u{feff}---\r\nname: meeting-prep # label\r\nmetadata:\r\n  name: ignored\r\n  description: also ignored\r\ndescription: \"Meeting prep: read #notes.\" # comment\r\n---\r\n" + body
        let skill = try HermesSkill(markdown: Data(document.utf8))
        XCTAssertEqual(skill.name, "meeting-prep")
        XCTAssertEqual(skill.summary, "Meeting prep: read #notes.")
        XCTAssertEqual(skill.instructions, body)
        XCTAssertEqual(try JSONDecoder().decode(HermesSkill.self, from: JSONEncoder().encode(skill)), skill)
    }

    func testReadsSingleQuotesFoldedLiteralAndMultilineDescriptions() throws {
        let examples = [
            ("'It''s a # note.' # comment", "It's a # note."),
            ("'First line\n  second line'", "First line second line"),
            ("First line\n  second line", "First line second line"),
            ("\n  First line\n  second line", "First line second line"),
            ("# label\n  \"It's a \\\"note\\\".\"\n  # trailing comment", "It's a \"note\"."),
            (" >- # comment\n  First line\n  second line\n\n  New paragraph", "First line second line\nNew paragraph"),
            (" |2-\n  First line\n  ---\n    indented", "First line\n---\n  indented"),
            (" >\n  First line\n    indented\n  last line", "First line\n  indented\nlast line\n"),
            (" |+\n  First line\n", "First line\n\n")
        ]
        for (provided, expected) in examples {
            let skill = try HermesSkill(markdown: Data("---\nname: >-\n  meeting-prep\ndescription: \(provided)\n---\nDo a thing.\n".utf8))
            XCTAssertEqual(skill.name, "meeting-prep")
            XCTAssertEqual(skill.summary, expected, provided)
        }
    }

    func testRejectsMissingDuplicateMalformedAndUnsupportedRequiredFields() throws {
        let invalidHeaders = [
            "name: sample", "name: ../sample\ndescription: Valid", "name: Sample\ndescription: Valid",
            "metadata:\n  name: sample\ndescription: Valid", "name: sample\n'name': duplicate\ndescription: Valid",
            "name: sample\ndescription: [not, a, string]", "name: sample\ndescription: *missing",
            "name: sample\ndescription: false", "name: sample\ndescription: \"unterminated",
            "name: sample\ndescription: 'valid' extra", "name: sample\ndescription: text: mapping",
            "name: sample\ndescription: 'valid'\n  # comment\n  unexpected text",
            "name: sample\ndescription: \n  - list", "name: sample\ndescription: Valid\n\tinvalid indent",
            "name: sample\ndescription: |2\n one space", "name: sample\ndescription: \t",
            "name: a--b\ndescription: Valid"
        ]
        for header in invalidHeaders {
            XCTAssertThrowsError(try HermesSkill(markdown: Data("---\n\(header)\n---\nDo a thing.\n".utf8)), header)
        }
        XCTAssertThrowsError(try HermesSkill(markdown: Data([0xFF])))
        XCTAssertThrowsError(try HermesSkill(markdown: Data("---\nname: sample\ndescription: Valid\n---\n\n".utf8)))
        XCTAssertThrowsError(try HermesSkill(markdown: Data("---\nname: sample\ndescription: Valid\n".utf8)))
        XCTAssertThrowsError(try HermesSkill(markdown: Data(repeating: 65, count: 48 * 1024 + 1)))
        XCTAssertThrowsError(try JSONDecoder().decode(HermesSkill.self, from: Data(#"{"name":"../outside","summary":"Valid","instructions":"Do something."}"#.utf8)))
    }

    func testReadRequiresBoundedRegularFileWithNoLinks() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let selection = root.appendingPathComponent("SKILL.md")
        let alias = root.appendingPathComponent("alias.md")
        let pipe = root.appendingPathComponent("pipe.md")
        let prefix = "---\nname: sample\ndescription: Valid\n---\n"
        let maximum = prefix + String(repeating: "A", count: 48 * 1024 - prefix.utf8.count)
        try Data(maximum.utf8).write(to: selection)
        XCTAssertEqual(try HermesSkill.read(at: selection).name, "sample")
        try Data((maximum + "!").utf8).write(to: selection)
        XCTAssertThrowsError(try HermesSkill.read(at: selection))
        try Data(maximum.utf8).write(to: selection)
        try FileManager.default.createSymbolicLink(at: alias, withDestinationURL: selection)
        XCTAssertThrowsError(try HermesSkill.read(at: alias))
        try FileManager.default.removeItem(at: alias)
        try FileManager.default.linkItem(at: selection, to: alias)
        XCTAssertThrowsError(try HermesSkill.read(at: alias))
        XCTAssertThrowsError(try HermesSkill.read(at: selection))
        XCTAssertEqual(mkfifo(pipe.path, 0o600), 0)
        XCTAssertThrowsError(try HermesSkill.read(at: pipe))
        XCTAssertThrowsError(try HermesSkill.read(at: root))
    }
}
