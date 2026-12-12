import Darwin
import Foundation

/// This is the entire file Hermes can read. Keep the encoded fields in sync with the bundled tool.
public struct HermesBriefSnapshot: Codable, Equatable, Sendable {
    public let version: Int
    public let example: Bool
    public let preparedAt: String
    public let facts: [String]

    public init(example: Bool, prepared: Date, facts: [String]) {
        version = 1
        self.example = example
        preparedAt = ISO8601DateFormatter().string(from: prepared)
        self.facts = facts
    }

    public func encoded() throws -> Data {
        guard version == 1, ISO8601DateFormatter().date(from: preparedAt) != nil,
              facts.count <= 8, facts.allSatisfy({ !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && $0.utf8.count <= 1000 })
        else { throw HermesExchange.Issue.size }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        let bytes = try encoder.encode(self)
        guard bytes.count <= 16384 else { throw HermesExchange.Issue.size }
        return bytes
    }
}

public enum HermesExchange {
    public static let briefName = "sakina-brief.json"
    public static var connectorURL: URL { (Bundle.module.resourceURL ?? Bundle.module.bundleURL).appendingPathComponent("HermesConnector") }
    private static let components = ["plugin.yaml", "__init__.py", "SKILL.md"]
    private static let directoryFlags = O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC

    enum Issue: LocalizedError {
        case folder, existing, size, write
        var errorDescription: String? {
            switch self {
            case .folder: "Choose a Hermes profile folder you can write to."
            case .existing: "A different file or connector already uses that name. Choose another profile or move it yourself."
            case .size: "This brief is too large to share. Refresh Today after narrowing its sources."
            case .write: "Sakina couldn’t save the file in that profile. Check the folder’s permissions and try again."
            }
        }
    }

    private static func openProfile(_ url: URL) throws -> Int32 {
        guard url.isFileURL else { throw Issue.folder }
        let directory = open(url.path, directoryFlags)
        guard directory >= 0 else { throw Issue.folder }
        return directory
    }

    private static func write(_ bytes: Data, name: String, in directory: Int32) throws {
        let fd = openat(directory, name, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)
        guard fd >= 0 else { throw Issue.write }
        defer { close(fd) }
        try FileHandle(fileDescriptor: fd, closeOnDealloc: false).write(contentsOf: bytes)
        guard fsync(fd) == 0 else { throw Issue.write }
    }

    private static func entries(in directory: Int32, limit: Int) throws -> Set<String> {
        let copy = dup(directory)
        guard copy >= 0 else { throw Issue.folder }
        guard let stream = fdopendir(copy) else { close(copy); throw Issue.folder }
        defer { closedir(stream) }
        var entries = Set<String>()
        while true {
            errno = 0
            guard let entry = readdir(stream) else {
                guard errno == 0 else { throw Issue.folder }
                return entries
            }
            let name = withUnsafePointer(to: &entry.pointee.d_name) {
                $0.withMemoryRebound(to: CChar.self, capacity: Int(MAXPATHLEN)) { String(validatingCString: $0) }
            }
            guard let name else { throw Issue.existing }
            if name == "." || name == ".." { continue }
            entries.insert(name)
            guard entries.count <= limit else { throw Issue.existing }
        }
    }

    private static func checkInstalled(_ directory: Int32) throws {
        var found = try entries(in: directory, limit: components.count + 1)
        let cached = found.remove("__pycache__") != nil
        guard found == Set(components) else { throw Issue.existing }
        for name in components {
            let original = try Data(contentsOf: connectorURL.appendingPathComponent(name))
            guard try VaultFiles.read(name, in: directory, limit: original.count) == original else { throw Issue.existing }
        }
        // On explicit reinstall Python should compile our verified source again.
        guard cached else { return }
        let cache = openat(directory, "__pycache__", directoryFlags)
        guard cache >= 0 else { throw Issue.existing }
        defer { close(cache) }
        let names = try entries(in: cache, limit: 8)
        for name in names {
            var info = stat()
            guard name.range(of: #"\A__init__\.cpython-3[0-9]{1,3}(?:\.opt-[12])?\.pyc\z"#, options: .regularExpression) != nil,
                  fstatat(cache, name, &info, AT_SYMLINK_NOFOLLOW) == 0, info.st_uid == geteuid(),
                  let bytes = try VaultFiles.read(name, in: cache, limit: 65536),
                  bytes.count >= 16, bytes[2] == 13, bytes[3] == 10 else { throw Issue.existing }
        }
        for name in names {
            guard unlinkat(cache, name, 0) == 0 else { throw Issue.write }
        }
        guard unlinkat(directory, "__pycache__", AT_REMOVEDIR) == 0 else { throw Issue.existing }
    }

    /// Install our three immutable resources as one directory, keeping any existing installation intact.
    public static func install(in profile: URL) throws {
        let root = try openProfile(profile)
        defer { close(root) }
        guard mkdirat(root, "plugins", 0o700) == 0 || errno == EEXIST else { throw Issue.folder }
        let plugins = openat(root, "plugins", directoryFlags)
        guard plugins >= 0 else { throw Issue.folder }
        defer { close(plugins) }
        let existing = openat(plugins, "sakina", directoryFlags)
        if existing >= 0 {
            defer { close(existing) }
            try checkInstalled(existing)
            return
        }
        guard errno == ENOENT else { throw Issue.existing }
        let stage = ".sakina-install-" + UUID().uuidString
        guard mkdirat(plugins, stage, 0o700) == 0 else { throw Issue.write }
        defer { unlinkat(plugins, stage, AT_REMOVEDIR) }
        let fd = openat(plugins, stage, directoryFlags)
        guard fd >= 0 else { throw Issue.write }
        var installed = false
        defer {
            if !installed { for name in components { unlinkat(fd, name, 0) } }
            close(fd)
        }
        for name in components {
            try write(Data(contentsOf: connectorURL.appendingPathComponent(name)), name: name, in: fd)
        }
        guard renameatx_np(plugins, stage, plugins, "sakina", UInt32(RENAME_EXCL)) == 0 else { throw Issue.existing }
        installed = true
    }

    public static func share(_ snapshot: HermesBriefSnapshot, in profile: URL) throws {
        let bytes = try snapshot.encoded()
        let root = try openProfile(profile)
        defer { close(root) }
        let previous = try VaultFiles.read(briefName, in: root, limit: 16384)
        if let previous {
            guard let old = try? JSONDecoder().decode(HermesBriefSnapshot.self, from: previous),
                  (try? old.encoded()) != nil,
                  let keys = try JSONSerialization.jsonObject(with: previous) as? [String: Any],
                  Set(keys.keys) == ["version", "preparedAt", "example", "facts"] else { throw Issue.existing }
        }
        let temp = ".sakina-brief-" + UUID().uuidString
        defer { unlinkat(root, temp, 0) }
        try write(bytes, name: temp, in: root)
        guard try VaultFiles.read(briefName, in: root, limit: 16384) == previous,
              renameatx_np(root, temp, root, briefName, previous == nil ? UInt32(RENAME_EXCL) : 0) == 0 else { throw Issue.existing }
    }
}
