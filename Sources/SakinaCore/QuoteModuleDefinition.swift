import Darwin
import Foundation

public struct QuoteModuleDefinition: Codable, Equatable, Identifiable, Sendable {
    public struct Preset: Codable, Equatable, Sendable {
        public let text: String
        public let attribution: String?
        public let work: String?
        public let source: URL?
        public let landscape: String?
    }

    public let version: Int
    public let id: String
    public let name: String
    public let presets: [Preset]
    public var usesReadingPage: Bool { presentation == .readingPage }
    public var isBuiltIn: Bool { id == Self.builtIn.id }
    public var hasReservedID: Bool { id.hasPrefix("sakina.") }

    private enum Presentation: String, Codable, Sendable { case landscape, readingPage }
    private let presentation: Presentation
    private enum CodingKeys: String, CodingKey { case version, id, name, presets, presentation }
    private static let byteLimit = 128 * 1024

    public static let builtIn: Self = {
        if let url = Bundle.module.url(forResource: "preset-readings", withExtension: "json", subdirectory: "Readings"),
           let data = try? Data(contentsOf: url), let module = try? JSONDecoder().decode(Self.self, from: data) {
            return module
        }
        return Self(id: "sakina.quotes", name: "Quotes", presets: [
            Preset(text: "Measure twice, cut once.", attribution: "Traditional saying", work: nil, source: nil, landscape: "DawnMeadow")
        ])
    }()

    public init(manifest: Data) throws {
        guard manifest.count <= Self.byteLimit else { throw ManifestError.unreadable }
        do { self = try JSONDecoder().decode(Self.self, from: manifest) }
        catch let error as ManifestError { throw error }
        catch { throw ManifestError.invalid }
        guard !hasReservedID else { throw ManifestError.reservedID }
    }

    public static func read(at url: URL) throws -> Self {
        guard url.isFileURL, url.pathExtension.lowercased() == "json",
              let data = try? VaultFiles.read(url.path, in: AT_FDCWD, limit: byteLimit) else {
            throw ManifestError.unreadable
        }
        return try Self(manifest: data)
    }

    public init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        version = try values.decode(Int.self, forKey: .version)
        guard version == 1 else { throw ManifestError.version }
        id = try values.decode(String.self, forKey: .id)
        guard id.utf8.count <= 80,
              id.range(of: #"\A[a-z][a-z0-9-]*(\.[a-z][a-z0-9-]*)+\z"#, options: .regularExpression) != nil else {
            throw ManifestError.id
        }
        name = try values.decode(String.self, forKey: .name).trimmingCharacters(in: .whitespacesAndNewlines)
        guard Self.valid(name, limit: 52) else { throw ManifestError.name }
        presentation = try values.decodeIfPresent(Presentation.self, forKey: .presentation) ?? .landscape
        presets = try values.decode([Preset].self, forKey: .presets)
        guard (1...160).contains(presets.count), presets.allSatisfy(Self.valid) else { throw ManifestError.presets }
    }

    private init(id: String, name: String, presets: [Preset]) {
        version = 1
        self.id = id
        self.name = name
        self.presets = presets
        presentation = .landscape
    }

    private static func valid(_ preset: Preset) -> Bool {
        guard valid(preset.text, limit: 800, multiline: true) else { return false }
        for credit in [preset.attribution, preset.work].compactMap({ $0 }) {
            guard valid(credit, limit: 160) else { return false }
        }
        if let asset = preset.landscape, !["DawnMeadow", "Tideland", "Moonlake"].contains(asset) { return false }
        if let source = preset.source {
            guard source.scheme?.lowercased() == "https", let host = source.host, !host.isEmpty,
                  source.user == nil, source.password == nil, source.absoluteString.utf8.count <= 2_048 else { return false }
        }
        return true
    }

    private static func valid(_ value: String, limit: Int, multiline: Bool = false) -> Bool {
        !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && value.count <= limit &&
            value.unicodeScalars.allSatisfy { scalar in
                if multiline, [9, 10, 13].contains(scalar.value) { return true }
                return scalar.value >= 32 && scalar.value != 127 && !CharacterSet.newlines.contains(scalar)
            }
    }

    private enum ManifestError: LocalizedError {
        case unreadable, invalid, version, id, reservedID, name, presets

        var errorDescription: String? {
            switch self {
            case .unreadable: "Choose a readable JSON module up to 128 KB."
            case .invalid: "This file isn’t a valid quote module. Check its JSON and supported fields."
            case .version: "This version of Sakina supports version 1 quote modules."
            case .id: "Use a lowercase ID with at least two parts separated by dots."
            case .reservedID: "Sakina reserves IDs starting with sakina. Choose another ID."
            case .name: "Give the module a name of up to 52 characters."
            case .presets: "Include 1 to 160 valid preset quotes. Check the text, attribution, source links and landscape names."
            }
        }
    }
}
