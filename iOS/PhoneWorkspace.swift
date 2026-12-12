import Foundation
import SakinaCore
import SwiftUI

@MainActor
final class PhoneWorkspace: ObservableObject {
    private static let bookmarkKey = "iphoneVaultBookmark"
    @Published private(set) var workspace = Workspace(root: nil, student: false, samples: false)
    @Published private(set) var snapshot: TodaySnapshot?
    @Published private(set) var recent: [RecentVaultNote] = []
    @Published private(set) var vaultName = "No folder selected"
    @Published private(set) var external = false
    @Published private(set) var grantID = ""
    @Published private(set) var prepared: Date?
    @Published var problem: String?

    init() {
        do {
            if let bookmark = UserDefaults.standard.data(forKey: Self.bookmarkKey) {
                var stale = false
                let folder = try URL(resolvingBookmarkData: bookmark, options: [.withoutUI],
                                     relativeTo: nil, bookmarkDataIsStale: &stale)
                try connect(folder, restoring: true)
            } else {
                try useLocalFolder(restoring: true)
            }
        } catch {
            problem = "Couldn’t open your notes folder. Choose it again in Settings. " + error.localizedDescription
        }
    }

    func connect(_ folder: URL, restoring: Bool = false) throws {
        guard folder.startAccessingSecurityScopedResource() else { throw CocoaError(.fileReadNoPermission) }
        do {
            let bookmark = try folder.bookmarkData(options: .minimalBookmark, includingResourceValuesForKeys: nil, relativeTo: nil)
            replace(with: folder, scoped: true, restoring: restoring)
            UserDefaults.standard.set(bookmark, forKey: Self.bookmarkKey)
        } catch {
            folder.stopAccessingSecurityScopedResource()
            throw error
        }
    }

    func useLocalFolder(restoring: Bool = false) throws {
        let folder = URL.documentsDirectory.appending(path: "Notes", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        replace(with: folder, scoped: false, restoring: restoring)
        UserDefaults.standard.removeObject(forKey: Self.bookmarkKey)
    }

    private func replace(with folder: URL, scoped: Bool, restoring: Bool) {
        let key = "iphoneVaultGrantID"
        grantID = (restoring ? UserDefaults.standard.string(forKey: key) : nil) ?? UUID().uuidString
        UserDefaults.standard.set(grantID, forKey: key)
        prepared = nil
        workspace.revoke()
        workspace = Workspace(root: folder, student: false, samples: false, ownsSecurityScope: scoped)
        snapshot = nil
        recent = []
        vaultName = scoped ? folder.lastPathComponent : "On My iPhone › Sakina › Notes"
        external = scoped
        problem = nil
    }

    func reload() async {
        let current = workspace
        do {
            let today = try await current.today()
            let notes = try await current.recentNotes()
            guard workspace === current, !Task.isCancelled else { return }
            snapshot = today
            recent = notes
            prepared = .now
        } catch {
            if workspace === current, !Task.isCancelled { problem = error.localizedDescription }
        }
    }

    func capture(_ title: String, id: UUID) async throws {
        let current = workspace
        let result = try await current.capture(id: id, title: title)
        if current === workspace { snapshot = result; prepared = .now }
    }

    func toggle(_ task: VaultTask) async {
        let current = workspace
        do {
            let result = try await current.complete(id: task.id, completed: !task.completed)
            if current === workspace { snapshot = result; prepared = .now }
        } catch {
            if current === workspace { problem = error.localizedDescription }
        }
    }
}
