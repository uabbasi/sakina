import Foundation
import XCTest
@testable import SakinaCore

final class HermesExchangeTests: XCTestCase {
    private func fixture(_ test: (URL) throws -> Void) throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: directory) }
        try test(directory)
    }

    func testInstallsBundledFilesAndPreservesConflictingPlugin() throws {
        try fixture { profile in
            try HermesExchange.install(in: profile)
            try HermesExchange.install(in: profile)
            let plugin = profile.appendingPathComponent("plugins/sakina")
            XCTAssertEqual(Set(try FileManager.default.contentsOfDirectory(atPath: plugin.path)), ["SKILL.md", "plugin.yaml", "__init__.py"])
            let extra = plugin.appendingPathComponent("references")
            try FileManager.default.createDirectory(at: extra, withIntermediateDirectories: false)
            XCTAssertThrowsError(try HermesExchange.install(in: profile))
            try FileManager.default.removeItem(at: extra)
            let cache = plugin.appendingPathComponent("__pycache__")
            try FileManager.default.createDirectory(at: cache, withIntermediateDirectories: false)
            let bytecode = cache.appendingPathComponent("__init__.cpython-313.pyc")
            let header = Data([0xcb, 0x0d, 0x0d, 0x0a] + Array(repeating: 0, count: 12))
            try header.write(to: bytecode)
            let unknown = cache.appendingPathComponent("mine.txt")
            try Data("keep".utf8).write(to: unknown)
            XCTAssertThrowsError(try HermesExchange.install(in: profile))
            XCTAssertEqual(try Data(contentsOf: bytecode), header)
            XCTAssertEqual(try String(contentsOf: unknown), "keep")
            try FileManager.default.removeItem(at: unknown)
            try HermesExchange.install(in: profile)
            XCTAssertFalse(FileManager.default.fileExists(atPath: cache.path))
            let entry = plugin.appendingPathComponent("__init__.py")
            try Data("custom".utf8).write(to: entry)
            XCTAssertThrowsError(try HermesExchange.install(in: profile))
            XCTAssertEqual(try String(contentsOf: entry), "custom")
            XCTAssertFalse(FileManager.default.fileExists(atPath: profile.appendingPathComponent(HermesExchange.briefName).path))
        }
    }

    func testOnlyReviewedFieldsLeaveAndUnrelatedFilesSurvive() throws {
        try fixture { profile in
            let brief = HermesBriefSnapshot(example: true, prepared: .now, facts: ["Bring the tide chart."])
            let file = profile.appendingPathComponent(HermesExchange.briefName)
            try HermesExchange.share(brief, in: profile)
            XCTAssertEqual(try Data(contentsOf: file), try brief.encoded())
            let fields = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any])
            XCTAssertEqual(Set(fields.keys), ["example", "preparedAt", "facts", "version"])
            XCTAssertEqual(try FileManager.default.attributesOfItem(atPath: file.path)[.posixPermissions] as? Int, 0o600)
            let second = HermesBriefSnapshot(example: true, prepared: .now, facts: ["Updated time."])
            try HermesExchange.share(second, in: profile)
            XCTAssertEqual(try Data(contentsOf: file), try second.encoded())
            try Data("someone else's file".utf8).write(to: file)
            XCTAssertThrowsError(try HermesExchange.share(second, in: profile))
            XCTAssertEqual(try String(contentsOf: file), "someone else's file")
            let huge = HermesBriefSnapshot(example: false, prepared: .now, facts: [String(repeating: "🌙", count: 251)])
            XCTAssertThrowsError(try huge.encoded())
        }
    }

    func testLinksCannotRedirectInstallationOrSharing() throws {
        try fixture { profile in
            try fixture { other in
                let files = FileManager.default
                try files.createSymbolicLink(at: profile.appendingPathComponent("plugins"), withDestinationURL: other)
                XCTAssertThrowsError(try HermesExchange.install(in: profile))
                let outside = other.appendingPathComponent("private.json")
                let bytes = Data("private".utf8)
                try bytes.write(to: outside)
                try files.createSymbolicLink(at: profile.appendingPathComponent(HermesExchange.briefName), withDestinationURL: outside)
                let snapshot = HermesBriefSnapshot(example: true, prepared: .now, facts: ["example"])
                XCTAssertThrowsError(try HermesExchange.share(snapshot, in: profile))
                XCTAssertEqual(try Data(contentsOf: outside), bytes)
                XCTAssertEqual(try files.contentsOfDirectory(atPath: other.path), ["private.json"])
            }
        }
    }

    @MainActor func testLocalToolReceiptPreservesWireDataAndProvider() throws {
        try fixture { folder in
            let file = folder.appendingPathComponent("history/log.json")
            let log = AIActivity(file: file)
            let request = #"{"op":"brief","facts":["Example deadline."]}"#
            let reply = #"{"facts":["Example deadline."]}"#
            let id = try log.beginHermesTool(source: "Morning brief", request: request)
            log.finishLocal(id, model: nil, response: reply)
            let entry = try XCTUnwrap(AIActivity(file: file).entries.first)
            XCTAssertEqual(entry.kind, .hermesTool)
            XCTAssertEqual(entry.provider, "Hermes Agent · This Mac")
            XCTAssertEqual(entry.request, request)
            XCTAssertEqual(entry.response, reply)
            XCTAssertEqual(entry.outcome, .completed)
            XCTAssertNil(entry.model)
            XCTAssertNotNil(entry.duration)
        }
    }

    @MainActor func testExportReceiptMatchesFileAndRecordsFailedSave() throws {
        try fixture { profile in
            let audit = AIActivity(file: profile.appendingPathComponent("audit/history.json"))
            let snapshot = HermesBriefSnapshot(example: true, prepared: .now, facts: ["Review the handouts."])
            try audit.shareWithHermes(snapshot, in: profile)
            let file = profile.appendingPathComponent(HermesExchange.briefName)
            XCTAssertEqual(audit.entries.first?.request, try String(contentsOf: file))
            XCTAssertEqual(audit.entries.first?.kind, .hermesBriefExport)
            XCTAssertEqual(audit.entries.first?.outcome, .completed)
            try Data("unrelated".utf8).write(to: file)
            XCTAssertThrowsError(try audit.shareWithHermes(snapshot, in: profile))
            XCTAssertEqual(audit.entries.first?.outcome, .failed)
            XCTAssertEqual(try String(contentsOf: file), "unrelated")
        }
    }
}
