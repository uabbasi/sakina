import Foundation

// A stale bookmark may resolve to an unrelated replacement at the old path.
// Match the directory on its volume before exposing the resolved URL to Rust.
private struct DirectoryID: Codable, Equatable {
    let fileNumber: UInt64
    let volume: String?

    init?(_ url: URL) throws {
        guard url.isFileURL else { return nil }
        let values = try url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey, .volumeUUIDStringKey])
        guard values.isDirectory == true, values.isSymbolicLink != true,
              let inode = try FileManager.default.attributesOfItem(atPath: url.path)[.systemFileNumber] as? NSNumber
        else { return nil }
        fileNumber = inode.uint64Value
        volume = values.volumeUUIDString
    }
}

private struct SavedFolder: Codable {
    let identity: DirectoryID
    var bookmark: Data
}

// Keep the exact resolved URL alive. A URL rebuilt from its path does not
// carry the grant. Each successful start owns exactly one corresponding stop.
private final class VaultAccess {
    let url: URL
    let active: Bool
    let snapshot: NSData

    init(_ url: URL, active: Bool, snapshot: NSData) {
        self.url = url
        self.active = active
        self.snapshot = snapshot
    }

    deinit {
        if active { url.stopAccessingSecurityScopedResource() }
    }

    #if os(macOS)
    static let creation: URL.BookmarkCreationOptions = .withSecurityScope
    static let resolution: URL.BookmarkResolutionOptions = [.withSecurityScope, .withoutUI, .withoutMounting]
    #else
    static let creation: URL.BookmarkCreationOptions = .minimalBookmark
    static let resolution: URL.BookmarkResolutionOptions = [.withoutUI, .withoutMounting, .withoutImplicitStartAccessing]
    #endif

    static func open(_ source: String, restoring: Bool) throws -> VaultAccess? {
        var record: SavedFolder
        if restoring {
            guard let saved = Data(base64Encoded: source), !saved.isEmpty else { return nil }
            record = try PropertyListDecoder().decode(SavedFolder.self, from: saved)
        } else {
            // Rune still holds the document picker's initial grant here.
            guard source.hasPrefix("/"), !source.utf8.contains(0) else { return nil }
            let selection = URL(fileURLWithPath: source, isDirectory: true)
            guard let identity = try DirectoryID(selection) else { return nil }
            let bookmark = try selection.bookmarkData(options: creation,
                includingResourceValuesForKeys: nil, relativeTo: nil)
            record = SavedFolder(identity: identity, bookmark: bookmark)
        }
        var stale = false
        let scoped = try URL(resolvingBookmarkData: record.bookmark, options: resolution,
                             relativeTo: nil, bookmarkDataIsStale: &stale)
        guard scoped.isFileURL else { return nil }
        let started = scoped.startAccessingSecurityScopedResource()
        var transferred = false
        defer {
            if started && !transferred { scoped.stopAccessingSecurityScopedResource() }
        }
        #if os(iOS)
        // In-container URLs have no extension to consume. An external path
        // without a grant must never inherit the picker's temporary access.
        if !started {
            let home = URL(fileURLWithPath: NSHomeDirectory()).resolvingSymlinksInPath().path
            guard scoped.resolvingSymlinksInPath().path.hasPrefix(home + "/") else { return nil }
        }
        #else
        guard started else { return nil }
        #endif
        guard try DirectoryID(scoped) == record.identity else { return nil }
        if stale {
            record.bookmark = try scoped.bookmarkData(options: creation,
                includingResourceValuesForKeys: nil, relativeTo: nil)
        }
        let token = restoring && !stale ? source : try PropertyListEncoder().encode(record).base64EncodedString()
        let snapshot = try JSONSerialization.data(withJSONObject: ["path": scoped.path, "bookmark": token])
        transferred = true
        return VaultAccess(scoped, active: started, snapshot: snapshot as NSData)
    }
}

@_cdecl("sakina_vault_open")
public func sakinaVaultOpen(
    _ bytes: UnsafePointer<UInt8>, _ count: Int, _ restoring: Bool,
    _ snapshot: UnsafeMutablePointer<UnsafeRawPointer?>, _ length: UnsafeMutablePointer<Int>
) -> UnsafeMutableRawPointer? {
    autoreleasepool {
        guard let source = String(bytes: UnsafeBufferPointer(start: bytes, count: count), encoding: .utf8),
              let scope = try? VaultAccess.open(source, restoring: restoring) else { return nil }
        snapshot.pointee = scope.snapshot.bytes
        length.pointee = scope.snapshot.length
        return Unmanaged.passRetained(scope).toOpaque()
    }
}

@_cdecl("sakina_vault_close")
public func sakinaVaultClose(_ object: UnsafeMutableRawPointer) {
    Unmanaged<VaultAccess>.fromOpaque(object).release()
}
