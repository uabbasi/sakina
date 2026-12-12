import CryptoKit
import Darwin
import Foundation

public struct RecentVaultNote: Identifiable, Equatable, Sendable {
    public var id: URL { url }
    public var title: String { url.deletingPathExtension().lastPathComponent }
    public let url: URL
    public let modified: Date
}

public struct VaultQuotePointer: Codable, Equatable, Sendable {
    let source: [String]
    let fingerprint: Data
}

public struct VaultQuote: Equatable, Sendable {
    public let text: String
    public let attribution: String?
    public let source: URL
    public let pointer: VaultQuotePointer

    init(text: String, attribution: String?, source: URL, relativePath: [String]) {
        self.text = text
        self.attribution = attribution
        self.source = source
        let bytes = Data((text + "\0" + (attribution ?? "")).utf8)
        pointer = VaultQuotePointer(source: relativePath, fingerprint: Data(SHA256.hash(data: bytes)))
    }
}

public enum QuoteCollection {
    public enum ReadError: LocalizedError {
        case notMarkdown, unreadable, noQuotes

        public var errorDescription: String? {
            switch self {
            case .notMarkdown: "Choose a Markdown file ending in .md."
            case .unreadable: "The quote file couldn’t be read. Choose a UTF-8 Markdown file up to 256 KB."
            case .noQuotes: "No quotes were found. Start each quote line with > and leave a blank line between quotes."
            }
        }
    }

    public static func read(at source: URL) throws -> [VaultQuote] {
        guard source.isFileURL, source.pathExtension.lowercased() == "md" else { throw ReadError.notMarkdown }
        guard let data = try? VaultFiles.read(source.path, in: AT_FDCWD, limit: VaultQuoteNote.byteLimit),
              let markdown = String(data: data, encoding: .utf8) else { throw ReadError.unreadable }
        let quotes = VaultQuoteNote.quotes(in: markdown, source: source, relativePath: [],
                                          legacy: source.lastPathComponent.lowercased() == "final quotes.md")
        guard !quotes.isEmpty else { throw ReadError.noQuotes }
        return quotes
    }
}

public enum DailyQuote: Equatable, Sendable {
    case preset(Int)
    case collection(VaultQuote)

    public enum Pointer: Codable, Sendable {
        case preset(Int)
        case collection(VaultQuotePointer)

        public var collectionPointer: VaultQuotePointer? {
            if case .collection(let pointer) = self { return pointer }
            return nil
        }
    }

    public var pointer: Pointer {
        switch self {
        case .preset(let index): .preset(index)
        case .collection(let quote): .collection(quote.pointer)
        }
    }

    public static func select(day: Int, presetCount: Int, collection: [VaultQuote],
                              selection: Pointer? = nil) -> Self? {
        guard presetCount >= 0 else { return nil }
        switch selection {
        case .preset(let index) where index >= 0 && index < presetCount: return .preset(index)
        case .collection(let pointer):
            if let quote = collection.first(where: { $0.pointer == pointer }) { return .collection(quote) }
        default: break
        }
        let count = presetCount + collection.count
        guard count > 0 else { return nil }
        let dayIndex = day % count
        let index = dayIndex < 0 ? dayIndex + count : dayIndex
        return index < presetCount ? .preset(index) : .collection(collection[index - presetCount])
    }
}

enum VaultQuoteNote {
    static let names = ["final quotes.md", "sakina quotes.md", "daily quotes.md", "quotes.md"]
    static let byteLimit = 256 * 1024

    private static let listItem = try! NSRegularExpression(pattern: #"^(?:[0-9]+[.)]|[-+*])[ \t]+"#)
    private static let comments = try! NSRegularExpression(pattern: #"<!--.*?(?:-->|$)|%%.*?(?:%%|$)"#,
                                                           options: .dotMatchesLineSeparators)

    static func quotes(in markdown: String, source: URL, relativePath: [String], legacy: Bool = true) -> [VaultQuote] {
        let contents = markdown.first == "\u{feff}" ? markdown.dropFirst() : markdown[...]
        var lines = contents.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)[...]
        if lines.first?.trimmingCharacters(in: .whitespaces) == "---",
           let end = lines.dropFirst().firstIndex(where: {
               let line = $0.trimmingCharacters(in: .whitespaces)
               return line == "---" || line == "..."
           }) {
            lines = lines[(end + 1)...]
        }
        let body = lines.joined(separator: "\n")
        let visible = comments.stringByReplacingMatches(in: body, range: NSRange(body.startIndex..., in: body), withTemplate: "")
        var entries: [VaultQuote] = []
        var seen: Set<Data> = []
        var block: [String] = []
        var list: [String] = []
        var fence: Substring?

        func add(_ parts: [String], isBlock: Bool = false) {
            let value = parts.joined(separator: " ").trimmingCharacters(in: .whitespaces)
            guard !value.isEmpty, !value.hasPrefix("[!"), !value.hasPrefix("[ "), !value.hasPrefix("[x]"),
                  !value.hasPrefix("[X]"), !value.hasPrefix("![["), value.count <= 800 else { return }
            var text = value
            var attribution: String?
            if isBlock, let end = parts.lastIndex(where: { !$0.isEmpty }), parts[end].hasPrefix("— ") {
                text = parts[..<end].joined(separator: " ").trimmingCharacters(in: .whitespaces)
                attribution = parts[end].dropFirst().trimmingCharacters(in: .whitespaces)
            } else if legacy {
                for separator in ["—", " – ", " - "] {
                    guard let range = value.range(of: separator, options: .backwards) else { continue }
                    let tail = value[range.upperBound...].trimmingCharacters(in: .whitespaces)
                    guard !tail.isEmpty, tail.count <= 160, tail.contains(where: \.isLetter),
                          separator != " - " || tail.first?.isUppercase == true else { continue }
                    text = value[..<range.lowerBound].trimmingCharacters(in: .whitespaces)
                    attribution = tail
                    break
                }
            }
            if (text.hasPrefix("“") && text.hasSuffix("”")) || (text.hasPrefix("\"") && text.hasSuffix("\"")) {
                text = String(text.dropFirst().dropLast()).trimmingCharacters(in: .whitespaces)
            }
            guard !text.isEmpty, !legacy || text.contains(where: \.isLetter) else { return }
            let entry = VaultQuote(text: text, attribution: attribution, source: source, relativePath: relativePath)
            if seen.insert(entry.pointer.fingerprint).inserted { entries.append(entry) }
        }

        for raw in visible.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline) {
            let leading = raw.drop(while: { $0 == " " })
            let indentation = raw.count - leading.count
            let line = leading.trimmingCharacters(in: .whitespaces)
            if indentation <= 3, let char = leading.first, char == "`" || char == "~" {
                let marker = leading.prefix(while: { $0 == char })
                if marker.count >= 3 {
                    if let current = fence {
                        if char == current.first, marker.count >= current.count,
                           leading.dropFirst(marker.count).allSatisfy(\.isWhitespace) { fence = nil }
                    } else {
                        add(block, isBlock: true)
                        block.removeAll()
                        add(list)
                        list.removeAll()
                        fence = marker
                    }
                    continue
                }
            }
            guard fence == nil else { continue }
            if indentation <= 3, line.hasPrefix(">") {
                add(list)
                list.removeAll()
                block.append(line.dropFirst().trimmingCharacters(in: .whitespaces))
                continue
            }
            add(block, isBlock: true)
            block.removeAll()
            guard legacy else { continue }
            if indentation >= 4, !list.isEmpty, !line.isEmpty {
                list.append(line)
                continue
            }
            add(list)
            list.removeAll()
            guard indentation <= 3, raw.first != "\t" else { continue }
            if let match = listItem.firstMatch(in: line, range: NSRange(line.startIndex..., in: line)),
               let prefix = Range(match.range, in: line) {
                list = [String(line[prefix.upperBound...])]
            } else if line.hasPrefix("“") || line.hasPrefix("\"") {
                add([line])
            }
        }
        add(block, isBlock: true)
        add(list)
        return entries
    }
}
