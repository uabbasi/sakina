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

    public static let builtIn = Self(id: "sakina.quotes", name: "Quotes", presets: [
        .init(text: "Only that day dawns to which we are awake.", attribution: "Henry David Thoreau", work: "Walden",
              source: URL(string: "https://digitalthoreau.org/walden/fluid/text/18.html"), landscape: "DawnMeadow"),
        .init(text: "I exist as I am, that is enough", attribution: "Walt Whitman", work: "Song of Myself, §20",
              source: URL(string: "https://whitmanarchive.org/item/ppp.01663_01690"), landscape: "Tideland"),
        .init(text: "Forever – is composed of Nows –", attribution: "Emily Dickinson", work: "Poem 690",
              source: URL(string: "https://www.poetryfoundation.org/poems/52202/forever-is-composed-of-nows-690"), landscape: "Moonlake")
    ] + sayings.enumerated().map { index, text in
        Preset(text: text, attribution: "Traditional saying", work: nil, source: nil,
               landscape: ["Tideland", "DawnMeadow", "Moonlake"][index % 3])
    })

    private static let sayings = [
        "A stitch in time saves nine.",
        "Measure twice, cut once.",
        "Still waters run deep.",
        "All that glitters is not gold.",
        "Where there is a will, there is a way.",
        "A journey of a thousand miles begins with a single step.",
        "Make hay while the sun shines.",
        "Many hands make light work.",
        "Necessity is the mother of invention.",
        "The proof of the pudding is in the eating.",
        "A little knowledge is a dangerous thing.",
        "A new broom sweeps clean.",
        "Look before you leap.",
        "Practice makes perfect.",
        "A rolling stone gathers no moss.",
        "A bird in the hand is worth two in the bush.",
        "Every cloud has a silver lining.",
        "Haste makes waste.",
        "Well begun is half done.",
        "Actions speak louder than words.",
        "Fortune favors the bold.",
        "You reap what you sow.",
        "The early bird catches the worm.",
        "Two heads are better than one.",
        "A friend in need is a friend indeed.",
        "Slow and steady wins the race.",
        "One good turn deserves another.",
        "A chain is only as strong as its weakest link.",
        "Never look a gift horse in the mouth.",
        "An ounce of prevention is worth a pound of cure.",
        "A penny saved is a penny earned.",
        "Experience is the best teacher.",
        "Rome was not built in a day.",
        "Time and tide wait for no one.",
        "Better late than never.",
        "Good things come to those who wait.",
        "Little strokes fell great oaks.",
        "A smooth sea never made a skilled sailor.",
        "Strike while the iron is hot.",
        "Variety is the spice of life.",
        "A place for everything and everything in its place.",
        "You can lead a horse to water, but you cannot make it drink.",
        "Every little helps.",
        "Live and learn.",
        "Mighty oaks from little acorns grow.",
        "There is no time like the present.",
        "Tomorrow is another day.",
    ]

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
