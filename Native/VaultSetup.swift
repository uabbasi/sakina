import AppKit
import Darwin
import SakinaCore
import UniformTypeIdentifiers

enum VaultRegistryState {
    case available, missing, needsPermission, unreadable
}

@MainActor
enum VaultSetup {
    // Foundation's current-user Documents and Application Support URLs point into
    // the sandbox. The system panel needs the actual account's Documents folder.
    static var accountHome: URL? {
        guard let path = getpwuid(getuid())?.pointee.pw_dir else { return nil }
        return URL(fileURLWithPath: String(cString: path), isDirectory: true)
    }

    static var registry: URL? {
        accountHome?.appendingPathComponent("Library/Application Support/obsidian/obsidian.json", isDirectory: false)
    }

    nonisolated static func readRegistry(at registry: URL, savedBookmark: Data?, selection: URL?) throws
        -> (vaults: [VaultSetupFiles.Registration], bookmark: Data?) {
        let url: URL
        var renew = false
        if let selection {
            // The system panel already started this temporary scope.
            url = selection
            renew = true
        } else if let savedBookmark {
            guard let restored = try? URL(resolvingBookmarkData: savedBookmark, options: [.withSecurityScope, .withoutUI],
                                          relativeTo: nil, bookmarkDataIsStale: &renew),
                  restored.startAccessingSecurityScopedResource() else { throw CocoaError(.fileReadNoPermission) }
            url = restored
        } else {
            return (try VaultSetupFiles.registrations(at: registry), nil)
        }
        defer { url.stopAccessingSecurityScopedResource() }
        guard url.standardizedFileURL == registry.standardizedFileURL else { throw CocoaError(.fileReadNoPermission) }
        let vaults = try VaultSetupFiles.registrations(at: url)
        let bookmark = renew ? try url.bookmarkData(options: [.withSecurityScope, .securityScopeAllowOnlyReadAccess],
                                                    includingResourceValuesForKeys: nil, relativeTo: nil) : nil
        return (vaults, bookmark)
    }

    static func folderPanel(at location: URL?, prompt: String, message: String) -> URL? {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.directoryURL = location
        #if SAKINA_UI_TESTING
        // Start in the test vault. The native panel still has to grant access.
        if let folder = ProcessInfo.processInfo.environment["SAKINA_PICKER_DIRECTORY"] {
            panel.directoryURL = URL(fileURLWithPath: folder, isDirectory: true)
        }
        #endif
        panel.prompt = prompt
        panel.message = message
        return panel.runModal() == .OK ? panel.url : nil
    }

    static func registryPanel(for registry: URL) -> URL? {
        let panel = NSOpenPanel()
        panel.directoryURL = registry.deletingLastPathComponent()
        panel.nameFieldStringValue = registry.lastPathComponent
        panel.allowedContentTypes = [.json]
        panel.prompt = "Read vault list"
        panel.message = "Choose obsidian.json so Sakina can show the names of your Obsidian vaults."
        return panel.runModal() == .OK ? panel.url : nil
    }
}
