import Darwin
import Foundation

public enum VaultSetupFiles {
    public struct Registration: Sendable {
        public let url: URL
        public let id: String
    }

    public static func registeredVaults(at registry: URL) throws -> [URL] {
        try registrations(at: registry).map(\.url)
    }

    public static func registrations(at registry: URL) throws -> [Registration] {
        let fd = open(registry.path, O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW)
        guard fd >= 0 else {
            switch errno {
            case ENOENT: throw CocoaError(.fileReadNoSuchFile)
            case EACCES, EPERM: throw CocoaError(.fileReadNoPermission)
            default: throw CocoaError(.fileReadUnknown)
            }
        }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
              info.st_size >= 0, info.st_size <= 1024 * 1024 else { throw CocoaError(.fileReadCorruptFile) }
        let bytes = try file.read(upToCount: Int(info.st_size) + 1) ?? Data()
        guard bytes.count == info.st_size else { throw CocoaError(.fileReadCorruptFile) }
        return try registrations(in: bytes)
    }

    public static func registeredVaults(in data: Data) throws -> [URL] {
        try registrations(in: data).map(\.url)
    }

    private static func registrations(in data: Data) throws -> [Registration] {
        guard let settings = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let entries = settings["vaults"] as? [String: Any] else {
            throw CocoaError(.fileReadCorruptFile)
        }
        // Read only the registry. Folder access starts after a person selects a vault.
        let vaults = entries.compactMap { id, entry -> (url: URL, id: String, isOpen: Bool, lastUsed: Double)? in
            guard let fields = entry as? [String: Any], let path = fields["path"] as? String,
                  path.hasPrefix("/"), !path.contains("\0") else { return nil }
            let components = (path as NSString).pathComponents
            guard components.count > 1, !components.contains("."), !components.contains("..") else { return nil }
            return (URL(fileURLWithPath: path, isDirectory: true), id,
                    fields["open"] as? Bool ?? false, fields["ts"] as? Double ?? 0)
        }
        let ordered = vaults.sorted {
            if $0.isOpen != $1.isOpen { return $0.isOpen }
            if $0.lastUsed != $1.lastUsed { return $0.lastUsed > $1.lastUsed }
            let byName = $0.url.lastPathComponent.localizedStandardCompare($1.url.lastPathComponent)
            if byName != .orderedSame { return byName == .orderedAscending }
            return $0.url.path == $1.url.path ? $0.id < $1.id : $0.url.path < $1.url.path
        }
        var seen: Set<String> = []
        return ordered.compactMap { seen.insert($0.url.path).inserted ? Registration(url: $0.url, id: $0.id) : nil }
    }

    public static func folderName(_ input: String) throws -> String {
        let name = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, !name.hasPrefix("."), !name.contains("/"), !name.contains(":"),
              name.rangeOfCharacter(from: .controlCharacters) == nil,
              name.utf8.count <= Int(NAME_MAX) else { throw CreationError.invalidName }
        return name
    }

    public static func createVault(named input: String, in parent: URL) throws -> URL {
        let name = try folderName(input)
        let folder = parent.appendingPathComponent(name, isDirectory: true)
        // mkdir fails if anything already has this name, including a symbolic link.
        guard mkdir(folder.path, 0o700) == 0 else {
            if errno == EEXIST { throw CreationError.alreadyExists(name) }
            throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
        }
        do {
            let welcome = "# Welcome to Sakina\n\nNew tasks are saved in Sakina Tasks.md. Keep your own notes in this folder to search them from Today.\n"
            try Data(welcome.utf8).write(to: folder.appendingPathComponent("Welcome to Sakina.md"), options: .withoutOverwriting)
        } catch {
            // Only remove an empty directory. A concurrent addition must survive.
            rmdir(folder.path)
            throw error
        }
        return folder
    }

    private enum CreationError: LocalizedError {
        case invalidName, alreadyExists(String)

        var errorDescription: String? {
            switch self {
            case .invalidName:
                return "Enter a folder name without a leading dot, slash, colon, or control character."
            case .alreadyExists(let name):
                return "“\(name)” already exists here. Choose a different name or connect the existing folder."
            }
        }
    }
}
