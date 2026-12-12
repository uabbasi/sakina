import XCTest
import Darwin
@testable import SakinaCore

final class VaultSetupFilesTests: XCTestCase {
    func testRegistryReaderRequiresABoundedRegularFile() throws {
        let parent = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: parent) }
        let registry = parent.appendingPathComponent("obsidian.json")
        XCTAssertThrowsError(try VaultSetupFiles.registeredVaults(at: registry)) {
            XCTAssertEqual(($0 as? CocoaError)?.code, .fileReadNoSuchFile)
        }
        try Data(#"{"vaults":{"demo":{"path":"/Example/History"}}}"#.utf8).write(to: registry)
        XCTAssertEqual(try VaultSetupFiles.registeredVaults(at: registry).map(\.lastPathComponent), ["History"])
        try Data(repeating: 32, count: 1024 * 1024 + 1).write(to: registry)
        XCTAssertThrowsError(try VaultSetupFiles.registeredVaults(at: registry)) {
            XCTAssertEqual(($0 as? CocoaError)?.code, .fileReadCorruptFile)
        }
        let pipe = parent.appendingPathComponent("pipe")
        XCTAssertEqual(mkfifo(pipe.path, 0o600), 0)
        XCTAssertThrowsError(try VaultSetupFiles.registeredVaults(at: pipe)) {
            XCTAssertEqual(($0 as? CocoaError)?.code, .fileReadCorruptFile)
        }
    }

    func testRegistryKeepsDistinctVaultsWithTheSameNameAndSkipsInvalidPaths() throws {
        let registry = Data(#"{"vaults":{"a":{"path":"/Volumes/Drive/Notes"},"b":{"path":"/Users/test/Notes"},"c":{"path":"/Volumes/Drive/Notes/"},"d":{},"e":{"path":"relative"},"f":{"path":"/"}}}"#.utf8)
        let paths = try VaultSetupFiles.registeredVaults(in: registry).map(\.path)
        XCTAssertEqual(paths, ["/Users/test/Notes", "/Volumes/Drive/Notes"])
        XCTAssertThrowsError(try VaultSetupFiles.registeredVaults(in: Data("broken".utf8)))
    }

    func testRegistryPrioritizesOpenVaultsThenRecentUseBeforeNameAndPath() throws {
        let registry = Data("""
            {"vaults":{
              "1":{"path":"/Examples/Algebra","ts":900},
              "2":{"path":"/Examples/Zoology","open":true,"ts":800},
              "3":{"path":"/Examples/Lab","open":true,"ts":850},
              "4":{"path":"/Examples/Algebra/","ts":100},
              "5":{"path":"/Examples/History"},
              "6":{"path":"/Other/Archive"},
              "7":{"path":"/Examples/Archive"}
            }}
            """.utf8)
        XCTAssertEqual(try VaultSetupFiles.registeredVaults(in: registry).map(\.path), [
            "/Examples/Lab", "/Examples/Zoology", "/Examples/Algebra",
            "/Examples/Archive", "/Other/Archive", "/Examples/History"
        ])
    }

    func testNamedVaultIsCreatedOnceAndLeavesExistingItemsIntact() throws {
        let parent = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: parent) }
        for invalid in ["", "  ", ".", "..", "../Escape", "A/B", "A:B", ".hidden", "Bad\nname"] {
            XCTAssertThrowsError(try VaultSetupFiles.createVault(named: invalid, in: parent))
        }
        let vault = try VaultSetupFiles.createVault(named: "  Class Notes  ", in: parent)
        XCTAssertEqual(vault.lastPathComponent, "Class Notes")
        let welcome = vault.appendingPathComponent("Welcome to Sakina.md")
        XCTAssertTrue(FileManager.default.fileExists(atPath: welcome.path))
        try Data("Mine".utf8).write(to: welcome)
        XCTAssertThrowsError(try VaultSetupFiles.createVault(named: "Class Notes", in: parent))
        XCTAssertEqual(try Data(contentsOf: welcome), Data("Mine".utf8))
        let existingFile = parent.appendingPathComponent("Exam")
        try Data("Exam outline".utf8).write(to: existingFile)
        XCTAssertThrowsError(try VaultSetupFiles.createVault(named: "Exam", in: parent))
        XCTAssertEqual(try Data(contentsOf: existingFile), Data("Exam outline".utf8))
    }
}
