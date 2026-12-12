import XCTest
@testable import SakinaCore

final class WorkspaceTests: XCTestCase {
    func testWorkshopExampleHasAHalfHourOpeningAndATaskDueTomorrow() async throws {
        let workspace = Workspace(root: nil, student: false, samples: true)
        let snapshot = try await workspace.today()
        let sample = try XCTUnwrap(snapshot.sample)

        XCTAssertTrue(sample.agenda.contains { $0.time == "2:30–3:00 PM" && $0.title == "Open focus block" })
        let evidence = Dictionary(uniqueKeysWithValues: sample.evidence.map { ($0.label, $0.detail) })
        XCTAssertTrue(evidence["Example calendar"]?.contains("2:30–3:00 PM") == true)
        XCTAssertTrue(evidence["Example task list"]?.contains("Due tomorrow at 4 PM") == true)
        XCTAssertTrue(evidence["Example note"]?.contains("Workshop journal") == true)
        XCTAssertEqual(sample.suggestion, "Draft the library workshop outline")
        XCTAssertTrue(snapshot.tasks.isEmpty)
    }

    func testSamplePromotionIsExplicitAndSurvivesPreferenceChangesAndRestart() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let space = Workspace(root: root, student: true, samples: true)
        let demo = try await space.today()
        let plan = try XCTUnwrap(demo.sample)
        XCTAssertEqual(plan.evidence.count, 3)
        XCTAssertTrue(plan.trends.allSatisfy { $0.weeks.count == 5 })
        XCTAssertTrue(demo.tasks.isEmpty)
        let id = UUID()
        _ = try await space.capture(id: id, title: plan.suggestion)
        let retried = try await space.capture(id: id, title: plan.suggestion)
        XCTAssertEqual(retried.tasks.map(\.id), [id])
        let hidden = try await space.preferences(student: false, samples: false)
        XCTAssertNil(hidden.sample)
        XCTAssertEqual(hidden.tasks.first?.title, plan.suggestion)
        let reopened = Workspace(root: root, student: false, samples: true)
        _ = try await reopened.complete(id: id, completed: true)
        let completed = try await space.today()
        XCTAssertEqual(completed.tasks.first?.completed, true)
    }

    func testRevokedWorkspaceRejectsPersonalReadsAndWrites() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let old = Workspace(root: root, student: false, samples: false)
        let id = UUID()
        _ = try await old.capture(id: id, title: "Private note")
        old.revoke()
        do { _ = try await old.today(); XCTFail("Returned a revoked snapshot") } catch WorkspaceError.vaultRequired {}
        do { _ = try await old.search("private"); XCTFail("Searched revoked notes") } catch WorkspaceError.vaultRequired {}
        do { _ = try await old.capture(id: UUID(), title: "Late"); XCTFail("Wrote after revoke") } catch WorkspaceError.vaultRequired {}
        do { _ = try await old.complete(id: id, completed: true); XCTFail("Completed after revoke") } catch WorkspaceError.vaultRequired {}
        XCTAssertEqual(try VaultFiles(root: root).tasks(), [.init(id: id, title: "Private note", completed: false)])
    }

    func testCoachMemoryKeepsObsidianEditsAndStaysOutOfGeneralNoteSources() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let space = Workspace(root: root, student: false, samples: false)
        let note = root.appendingPathComponent("Sakina Coach - quotes.example.module.md")
        let coach = "quotes.example.module"
        let previous = "# My reflections\r\n\r\nOrchard lantern.\r\n"
        let entry = "Make the call.\nAsk one question."
        try Data(previous.utf8).write(to: note)
        try await space.saveCoachMemory(entry, coachID: coach)
        try await space.saveCoachMemory("Another reflection.", coachID: coach)
        try await space.saveCoachMemory(entry, coachID: coach)
        let memory = try await space.coachMemory(coach)
        XCTAssertEqual(memory, previous + "\r\nMake the call.\r\nAsk one question.\r\n\r\nAnother reflection.\r\n")
        let url = try await space.coachMemoryURL(coach)
        XCTAssertEqual(url, note)
        let unrelated = try await space.coachMemory("notes")
        XCTAssertTrue(unrelated.isEmpty)
        let search = try await space.search("orchard lantern")
        let prep = try await space.prepPassages(for: "Orchard lantern")
        let recent = try await space.recentNotes()
        XCTAssertTrue(search.isEmpty)
        XCTAssertTrue(prep.isEmpty)
        XCTAssertTrue(recent.isEmpty)
    }

    func testCoachMemoryRejectsLinkedNotesAndUnsafeIDs() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let space = Workspace(root: root, student: false, samples: false)
        let note = root.appendingPathComponent("Sakina Coach - notes.md")
        let target = root.appendingPathComponent("Other.md")
        try Data("Private bytes".utf8).write(to: target)
        try FileManager.default.createSymbolicLink(at: note, withDestinationURL: target)
        do {
            _ = try await space.coachMemory("notes")
            XCTFail("Read through a symbolic link")
        } catch WorkspaceError.unsafeFile {}
        do {
            try await space.saveCoachMemory("Overwrite", coachID: "notes")
            XCTFail("Wrote through a symbolic link")
        } catch WorkspaceError.unsafeFile {}
        do {
            _ = try await space.coachMemoryURL("notes")
            XCTFail("Opened a symbolic link")
        } catch WorkspaceError.unsafeFile {}
        for unsafeID in ["../Other", "notes/../../Other", "notes..other", "Notes", String(repeating: "a", count: 113)] {
            do {
                try await space.saveCoachMemory("Overwrite", coachID: unsafeID)
                XCTFail("Accepted an unsafe file name")
            } catch WorkspaceError.unsafeFile {}
        }
        XCTAssertEqual(try String(contentsOf: target, encoding: .utf8), "Private bytes")
    }

    func testSimultaneousCoachMemoryAndTaskRetriesKeepEveryDistinctEntry() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let space = Workspace(root: root, student: false, samples: false)
        let id = UUID()
        try await withThrowingTaskGroup(of: Void.self) { group in
            for text in ["Take a walk.", "Make the call.", "Take a walk."] {
                group.addTask { try await space.saveCoachMemory(text, coachID: "notes") }
                group.addTask { _ = try await space.capture(id: id, title: "Make the call") }
            }
            try await group.waitForAll()
        }
        let memory = try await space.coachMemory("notes")
        XCTAssertEqual(memory.components(separatedBy: "Take a walk.").count, 2)
        XCTAssertEqual(memory.components(separatedBy: "Make the call.").count, 2)
        let snapshot = try await space.today()
        XCTAssertEqual(snapshot.tasks.map(\.id), [id])
    }

    func testSwitchingVaultsRevokesAWaitingCoachMemoryWrite() async throws {
        let parent = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let oldRoot = parent.appendingPathComponent("Old")
        let newRoot = parent.appendingPathComponent("New")
        try FileManager.default.createDirectory(at: oldRoot, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: newRoot, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: parent) }
        let old = Workspace(root: oldRoot, student: false, samples: false)
        let new = Workspace(root: newRoot, student: false, samples: false)
        let note = oldRoot.appendingPathComponent("Sakina Coach - notes.md")
        let original = Data("# Old memory\n".utf8)
        try original.write(to: note)
        let waiting = expectation(description: "Coach memory requested coordinated write access")
        let presenter = HoldingPresenter(url: note, waiting: waiting)
        NSFileCoordinator.addFilePresenter(presenter)
        defer { NSFileCoordinator.removeFilePresenter(presenter) }
        let request = Task { try await old.saveCoachMemory("Stale reflection", coachID: "notes") }
        await fulfillment(of: [waiting], timeout: 3)
        old.revoke()
        presenter.release.signal()
        try await new.saveCoachMemory("New reflection", coachID: "notes")
        do {
            try await request.value
            XCTFail("Wrote after switching away from the old vault")
        } catch WorkspaceError.vaultRequired {}
        XCTAssertEqual(try Data(contentsOf: note), original)
        let current = try await new.coachMemory("notes")
        XCTAssertTrue(current.contains("New reflection"))
        XCTAssertFalse(current.contains("Stale reflection"))
    }

    func testCancelledRequestCannotWriteOrRead() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let space = Workspace(root: root, student: true, samples: false)
        let request = Task {
            withUnsafeCurrentTask { $0?.cancel() }
            do { _ = try await space.capture(id: UUID(), title: "Late"); XCTFail("Captured after cancellation") } catch is CancellationError {}
            do { _ = try await space.search("late"); XCTFail("Searched after cancellation") } catch is CancellationError {}
        }
        try await request.value
        XCTAssertTrue(try VaultFiles(root: root).tasks().isEmpty)
    }

    func testRequestRevokedOrCancelledWhileWaitingForFileCoordinatorCannotCommit() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let note = root.appendingPathComponent("Sakina Tasks.md")
        let original = Data("My task list\n".utf8)
        try original.write(to: note)
        for revoke in [true, false] {
            let space = Workspace(root: root, student: false, samples: false)
            let waiting = expectation(description: "Capture requested coordinated write access")
            let presenter = HoldingPresenter(url: note, waiting: waiting)
            NSFileCoordinator.addFilePresenter(presenter)
            defer { NSFileCoordinator.removeFilePresenter(presenter) }
            let request = Task { try await space.capture(id: UUID(), title: "In flight") }
            await fulfillment(of: [waiting], timeout: 3)
            if revoke { space.revoke() } else { request.cancel() }
            presenter.release.signal()
            do { _ = try await request.value; XCTFail("Committed an invalidated request") }
            catch WorkspaceError.vaultRequired where revoke {}
            catch is CancellationError where !revoke {}
            XCTAssertEqual(try Data(contentsOf: note), original)
        }
    }

    func testDemoWorksWithoutPermissionAndCannotPretendToCapture() async throws {
        let space = Workspace(root: nil, student: false, samples: true)
        let demo = try await space.today()
        XCTAssertNotNil(demo.sample)
        XCTAssertFalse(demo.vaultReady)
        do {
            _ = try await space.capture(id: UUID(), title: "Buy a notebook")
            XCTFail("Capture must require an authorized folder")
        } catch WorkspaceError.vaultRequired { }
    }
}

private final class HoldingPresenter: NSObject, NSFilePresenter {
    let presentedItemURL: URL?
    let presentedItemOperationQueue = OperationQueue()
    let release = DispatchSemaphore(value: 0)
    private let waiting: XCTestExpectation

    init(url: URL, waiting: XCTestExpectation) {
        presentedItemURL = url
        self.waiting = waiting
        presentedItemOperationQueue.maxConcurrentOperationCount = 1
    }

    func relinquishPresentedItem(toWriter writer: @escaping @Sendable ((@Sendable () -> Void)?) -> Void) {
        waiting.fulfill()
        _ = release.wait(timeout: .now() + 5)
        writer(nil)
    }
}
