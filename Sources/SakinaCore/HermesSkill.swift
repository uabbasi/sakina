import Darwin
import Foundation

public struct HermesSkill: Codable, Equatable, Sendable {
    public let name: String
    public let summary: String
    public let instructions: String

    private static let byteLimit = 48 * 1024

    public static func read(at url: URL) throws -> Self {
        guard url.isFileURL, !url.path.utf8.contains(0),
              let data = try? VaultFiles.read(url.path, in: AT_FDCWD, limit: byteLimit) else {
            throw ParseError.unreadable
        }
        return try Self(markdown: data)
    }

    public init(markdown: Data) throws {
        guard markdown.count <= Self.byteLimit, !markdown.contains(0),
              let text = String(data: markdown, encoding: .utf8) else { throw ParseError.unreadable }
        let document = text.first == "\u{feff}" ? text.dropFirst() : text[...]
        let lines = document.split(omittingEmptySubsequences: false) { $0 == "\n" || $0 == "\r\n" || $0 == "\r" }
        guard lines.first?.trimmingCharacters(in: .whitespaces) == "---",
              let end = lines.dropFirst().firstIndex(where: {
                  $0.hasPrefix("---") && $0.trimmingCharacters(in: .whitespaces) == "---"
              }) else { throw ParseError.frontmatter }
        let fields = try Self.fields(in: lines[1..<end])
        guard let name = fields["name"] else { throw ParseError.field("name") }
        guard let summary = fields["description"] else { throw ParseError.field("description") }
        let body = end + 1 < lines.count ? String(document[lines[end + 1].startIndex...]) : ""
        try self.init(name: name, summary: summary, instructions: body)
    }

    public init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        try self.init(name: values.decode(String.self, forKey: .name),
                      summary: values.decode(String.self, forKey: .summary),
                      instructions: values.decode(String.self, forKey: .instructions))
    }

    private init(name: String, summary: String, instructions: String) throws {
        guard name.utf8.count <= 64,
              name.range(of: #"\A[a-z0-9]+(?:-[a-z0-9]+)*\z"#, options: .regularExpression) != nil
        else { throw ParseError.field("name") }
        guard summary.contains(where: { !$0.isWhitespace }), !summary.utf8.contains(0)
        else { throw ParseError.field("description") }
        guard instructions.contains(where: { !$0.isWhitespace }), !instructions.utf8.contains(0)
        else { throw ParseError.instructions }
        guard name.utf8.count + summary.utf8.count + instructions.utf8.count <= Self.byteLimit
        else { throw ParseError.unreadable }
        self.name = name
        self.summary = summary
        self.instructions = instructions
    }

    private static func fields(in lines: ArraySlice<Substring>) throws -> [String: String] {
        var fields: [String: String] = [:]
        var seen: Set<String> = []
        var index = lines.startIndex
        while index < lines.endIndex {
            let line = lines[index]
            index += 1
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty || trimmed.hasPrefix("#") { continue }
            guard line.first?.isWhitespace == false, let colon = line.firstIndex(of: ":")
            else { throw ParseError.frontmatter }
            let raw = line[line.index(after: colon)...]
            guard raw.isEmpty || raw.first == " " || raw.first == "\t" else { throw ParseError.frontmatter }
            var key = line[..<colon].trimmingCharacters(in: .whitespaces)
            if (key.hasPrefix("'") && key.hasSuffix("'")) || (key.hasPrefix("\"") && key.hasSuffix("\"")) {
                key = String(key.dropFirst().dropLast())
            }
            guard key.range(of: #"\A[A-Za-z_][A-Za-z0-9_.-]*\z"#, options: .regularExpression) != nil,
                  seen.insert(key).inserted else { throw ParseError.frontmatter }

            let start = index
            let readField = key == "name" || key == "description"
            // Ignore optional metadata, including YAML sequences indented at their parent's level.
            while index < lines.endIndex,
                  lines[index].isEmpty || lines[index].first?.isWhitespace == true || lines[index].hasPrefix("#") ||
                    (!readField && lines[index].hasPrefix("- ")) { index += 1 }
            if readField {
                fields[key] = try string(raw.trimmingCharacters(in: .whitespaces), lines[start..<index], key: key)
            }
        }
        return fields
    }

    // shortcut: only the two strings used by Sakina are parsed, use a full YAML parser if richer metadata becomes needed.
    private static func string(_ raw: String, _ continuation: ArraySlice<Substring>, key: String) throws -> String {
        let error = ParseError.field(key)
        var head = raw
        var tail = continuation
        if head.isEmpty || head.hasPrefix("#") {
            guard let first = tail.firstIndex(where: {
                let line = $0.trimmingCharacters(in: .whitespaces)
                return !line.isEmpty && !line.hasPrefix("#")
            }), tail[first].drop(while: { $0 == " " }).first != "\t" else { throw error }
            head = tail[first].trimmingCharacters(in: .whitespaces)
            tail = tail.dropFirst(first - tail.startIndex + 1)
        }
        if head.hasPrefix("|") || head.hasPrefix(">") {
            let marker = plainContent(head)
            guard marker.range(of: #"\A[>|](?:[1-9][+-]?|[+-][1-9]?)?\z"#, options: .regularExpression) != nil
            else { throw error }
            return try block(marker, tail, error: error)
        }
        var lines = [head] + tail.map { $0.trimmingCharacters(in: .whitespaces) }
        if head.hasPrefix("'") || head.hasPrefix("\"") {
            let source = lines.joined(separator: "\n")
            guard let quoted = source.range(of: #"\A(?:"(?:[^"\\]|\\.)*"|'(?:[^']|'')*')"#,
                                            options: .regularExpression),
                  source[quoted.upperBound...].range(of: #"\A(?:[ \t]+#[^\n]*)?[ \t]*(?:\n[ \t]*(?:#[^\n]*)?)*\z"#,
                                                     options: .regularExpression) != nil
            else { throw error }
            let value = folding(source[quoted].components(separatedBy: "\n"))
            if head.hasPrefix("'") {
                return value.dropFirst().dropLast().replacingOccurrences(of: "''", with: "'")
            }
            let json = value.replacingOccurrences(of: "\n", with: "\\n").replacingOccurrences(of: "\t", with: "\\t")
            guard let decoded = try? JSONDecoder().decode(String.self, from: Data(json.utf8)) else { throw error }
            return decoded
        }

        guard !tail.contains(where: { $0.drop(while: { $0 == " " }).first == "\t" }) else { throw error }
        var sawComment = false
        for index in lines.indices {
            let content = plainContent(lines[index])
            guard !sawComment || content.isEmpty else { throw error }
            sawComment = sawComment || lines[index] != content
            lines[index] = content
        }
        let value = folding(lines)
        guard let first = value.first, !"[]{}!&*|>'\"%@\u{60},".contains(first),
              value.range(of: #"\A[-?:](?:[ \t]|\z)|:(?:[ \t\n]|\z)"#, options: .regularExpression) == nil,
              value.range(of: #"\A(?:~|null|true|false|yes|no|on|off|[+-]?(?:[0-9][0-9_]*(?:\.[0-9_]*)?|\.[0-9_]+)(?:e[+-]?[0-9]+)?|[+-]?0[xbo][0-9a-f_]+|[+-]?[0-9]+(?::[0-5]?[0-9])+(?:\.[0-9_]*)?|[+-]?\.(?:inf|nan)|[0-9]{4}-[0-9]{2}-[0-9]{2}(?:[t ].*)?)\z"#,
                          options: [.regularExpression, .caseInsensitive]) == nil else { throw error }
        return value
    }

    private static func plainContent(_ line: String) -> String {
        guard let comment = line.range(of: #"(?:\A|[ \t])#"#, options: .regularExpression) else { return line }
        return line[..<comment.lowerBound].trimmingCharacters(in: .whitespaces)
    }

    private static func block(_ marker: String, _ source: ArraySlice<Substring>, error: ParseError) throws -> String {
        guard let first = source.firstIndex(where: { !$0.allSatisfy(\.isWhitespace) }) else { throw error }
        let explicitIndent = marker.compactMap(\.wholeNumberValue).first
        let indent = explicitIndent ?? source[first].prefix(while: { $0 == " " }).count
        guard indent > 0, explicitIndent != nil || source[..<first].allSatisfy({ $0.count <= indent })
        else { throw error }
        var lines: [String] = []
        var ended = false
        for line in source {
            let spaces = line.prefix(while: { $0 == " " }).count
            if spaces < indent && line.dropFirst(spaces).first == "\t" { throw error }
            if spaces < indent && !line.allSatisfy(\.isWhitespace) {
                guard line.trimmingCharacters(in: .whitespaces).hasPrefix("#") else { throw error }
                ended = true
            } else if !ended {
                lines.append(String(line.dropFirst(min(spaces, indent))))
            } else if !line.allSatisfy(\.isWhitespace) {
                throw error
            }
        }
        guard let last = lines.lastIndex(where: { !$0.isEmpty }) else { throw error }
        let body = Array(lines[...last])
        let value = marker.hasPrefix(">") ? folding(body, preserveIndentation: true) : body.joined(separator: "\n")
        let ending = marker.contains("-") ? 0 : (marker.contains("+") ? lines.count - last : 1)
        return value + String(repeating: "\n", count: ending)
    }

    private static func folding(_ lines: [String], preserveIndentation: Bool = false) -> String {
        var value = ""
        var previous: Int?
        for (index, line) in lines.enumerated() where !line.isEmpty {
            if let previous {
                let gap = index - previous
                let indented = preserveIndentation &&
                    (line.first?.isWhitespace == true || lines[previous].first?.isWhitespace == true)
                value += !indented && gap == 1 ? " " : String(repeating: "\n", count: gap - (indented ? 0 : 1))
            } else {
                value += String(repeating: "\n", count: index)
            }
            value += line
            previous = index
        }
        return value
    }

    private enum ParseError: LocalizedError {
        case unreadable, frontmatter, field(String), instructions

        var errorDescription: String? {
            switch self {
            case .unreadable: return "Choose a regular UTF-8 skill file up to 48 KB."
            case .frontmatter: return "The skill needs valid YAML metadata between two lines containing ---."
            case .field(let name): return "The skill is missing or has an unsupported \(name) field."
            case .instructions: return "The skill needs Markdown instructions after its metadata."
            }
        }
    }
}
