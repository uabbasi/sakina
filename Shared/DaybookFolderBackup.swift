import Foundation
import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

/// Each installation owns its daily file, even when two devices share the same destination folder.
@MainActor
final class DaybookFolderBackup: ObservableObject {
    static let shared = DaybookFolderBackup()
    @Published private(set) var folderName: String?
    @Published private(set) var lastSaved: Date?
    @Published private(set) var issue: String?
    private let defaults = UserDefaults.standard
    private let key = "daybook.dailyFolder"
    private let writer = DispatchQueue(label: "Daybook daily folder backup", qos: .utility)
    private var generation = UUID()

    private init() {
        folderName = defaults.string(forKey: key + ".name")
        lastSaved = defaults.object(forKey: key + ".saved") as? Date
    }

    func select(_ folder: URL, journal: DaybookJournal) throws {
        let access = folder.startAccessingSecurityScopedResource()
        defer { if access { folder.stopAccessingSecurityScopedResource() } }
        var directory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: folder.path, isDirectory: &directory), directory.boolValue else {
            throw DaybookError("Choose a folder you can write to.")
        }
        #if os(macOS)
        let options = URL.BookmarkCreationOptions.withSecurityScope
        #else
        let options = URL.BookmarkCreationOptions.minimalBookmark
        #endif
        let bookmark = try folder.bookmarkData(options: options, includingResourceValuesForKeys: nil, relativeTo: nil)
        let backup = try journal.backup()
        generation = UUID()
        defaults.set(bookmark, forKey: key)
        defaults.set(folder.lastPathComponent, forKey: key + ".name")
        folderName = folder.lastPathComponent
        lastSaved = nil
        defaults.removeObject(forKey: key + ".saved")
        save(backup)
    }

    func stop() {
        generation = UUID()
        defaults.removeObject(forKey: key)
        defaults.removeObject(forKey: key + ".name")
        defaults.removeObject(forKey: key + ".saved")
        folderName = nil
        lastSaved = nil
        issue = nil
    }

    func save(_ data: Data) {
        guard let bookmark = defaults.data(forKey: key) else { return }
        let revision = generation
        let id = defaults.string(forKey: key + ".install") ?? UUID().uuidString
        defaults.set(id, forKey: key + ".install")
        let date = Date.now
        let day = date.formatted(Date.ISO8601FormatStyle(timeZone: .current).year().month().day().dateSeparator(.dash))
        let filename = "Daybook-" + id + "-" + day + ".json"
        // Recheck the selected destination on the writer queue just before committing a copy.
        let bookmarkKey = key
        writer.async {
            guard UserDefaults.standard.data(forKey: bookmarkKey) == bookmark else { return }
            do {
                var stale = false
                #if os(macOS)
                let options = URL.BookmarkResolutionOptions.withSecurityScope
                #else
                let options = URL.BookmarkResolutionOptions.withoutUI
                #endif
                let folder = try URL(resolvingBookmarkData: bookmark, options: options, relativeTo: nil, bookmarkDataIsStale: &stale)
                guard !stale else { throw DaybookError("Choose the backup folder again in Daybook settings.") }
                let access = folder.startAccessingSecurityScopedResource()
                defer { if access { folder.stopAccessingSecurityScopedResource() } }
                let target = folder.appendingPathComponent(filename)
                var coordination: NSError?
                var failure: Error?
                NSFileCoordinator().coordinate(writingItemAt: target, options: .forReplacing, error: &coordination) { url in
                    guard UserDefaults.standard.data(forKey: bookmarkKey) == bookmark else { return }
                    do { try data.write(to: url, options: .atomic) } catch { failure = error }
                }
                if let error = coordination ?? failure as NSError? { throw error }
                Task { @MainActor in
                    guard self.generation == revision else { return }
                    self.lastSaved = date
                    self.defaults.set(date, forKey: self.key + ".saved")
                    self.issue = nil
                }
            } catch {
                Task { @MainActor in
                    guard self.generation == revision else { return }
                    self.issue = "Your journal is saved on this device. The folder backup needs attention. " + error.localizedDescription
                }
            }
        }
    }
}

struct DaybookFolderBackupView: View {
    let journal: () throws -> DaybookJournal
    @ObservedObject private var backup = DaybookFolderBackup.shared
    @State private var choosing = false
    @State private var error: String?

    var body: some View {
        Section("Daily folder backup") {
            if let name = backup.folderName {
                Text(name)
                if let date = backup.lastSaved { Text("Last saved " + date.formatted()).font(.caption) }
                Button("Stop folder backups") { backup.stop(); error = nil }
            } else {
                Text("Daybook can keep a dated copy of your journal, including mood entries, in a folder you choose. A synced folder such as Google Drive will share those copies with its provider.").font(.callout)
                Button("Choose backup folder…") { choosing = true }
            }
            if let message = error ?? backup.issue {
                Text(message).font(.callout)
                Button("Choose folder again…") { choosing = true }
            }
        }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.folder]) { result in
            do {
                try backup.select(result.get(), journal: journal())
                error = nil
            } catch { if (error as NSError).code != NSUserCancelledError { self.error = error.localizedDescription } }
        }
    }
}
