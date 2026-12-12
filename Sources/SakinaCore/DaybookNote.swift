import Foundation

/// Daybook's note dialect contains inline styles, lists, line breaks and entities.
public struct DaybookNote {
    public struct Style: OptionSet, Equatable {
        public let rawValue: Int
        public init(rawValue: Int) { self.rawValue = rawValue }
        public static let bold = Self(rawValue: 1)
        public static let italic = Self(rawValue: 2)
        public static let underline = Self(rawValue: 4)
        public static let strike = Self(rawValue: 8)
    }
    public struct Span: Equatable { public var text: String; public let style: Style }
    public var spans: [Span] = []
    public var text: String { spans.map(\.text).joined() }
    public var formatted = false

    private static let token = try! NSRegularExpression(pattern: #"<(/?)([a-zA-Z][a-zA-Z0-9]*)\b[^<>]*>|&(#[0-9]{1,7}|#[xX][0-9A-Fa-f]{1,6}|[a-zA-Z]+);|\r\n|\r|\n"#)
    private static let named = ["nbsp": " ", "amp": "&", "lt": "<", "gt": ">", "quot": "\"", "apos": "'"]
    public init(html: String) {
        if !html.contains("<") && !html.contains("&") && !html.contains("\r") {
            spans = [Span(text: html, style: [])]
            return
        }
        let input = html as NSString
        var counters = [0, 0, 0, 0]
        let flags: [Style] = [.bold, .italic, .underline, .strike]
        var lists: [Int?] = [] // nil is an unordered list, otherwise its current number.
        var breakBeforeText = false
        var pending = [Span]()
        func emit(_ text: String) {
            guard !text.isEmpty else { return }
            let style = flags.enumerated().reduce(into: Style()) { if counters[$1.offset] > 0 { $0.insert($1.element) } }
            var run = text
            if breakBeforeText && run != "\n" {
                if let previous = pending.last?.text.last, previous != "\n" { run = "\n" + run }
                breakBeforeText = false
            }
            if pending.last?.style == style { pending[pending.count - 1].text.append(run) }
            else { pending.append(Span(text: run, style: style)) }
        }
        func newLine() {
            if let last = pending.last?.text.last, last != "\n" { emit("\n") }
        }
        var position = 0
        for m in Self.token.matches(in: html, range: NSRange(location: 0, length: input.length)) {
            emit(input.substring(with: NSRange(location: position, length: m.range.location - position)))
            position = NSMaxRange(m.range)
            if m.range(at: 3).location != NSNotFound {
                let key = input.substring(with: m.range(at: 3)).lowercased()
                let scalar: UInt32?
                if key.hasPrefix("#x") { scalar = UInt32(key.dropFirst(2), radix: 16) }
                else if key.hasPrefix("#") { scalar = UInt32(key.dropFirst()) } else { scalar = nil }
                let decoded = scalar.flatMap { $0 == 0 ? nil : Unicode.Scalar($0) }.map(String.init)
                emit(Self.named[key] ?? decoded ?? input.substring(with: m.range))
                continue
            }
            guard m.range(at: 2).location != NSNotFound else { emit("\n"); continue }
            let tag = input.substring(with: m.range(at: 2)).lowercased()
            let open = m.range(at: 1).length == 0
            let styleIndex: Int?
            switch tag {
            case "b", "strong": styleIndex = 0
            case "i", "em": styleIndex = 1
            case "u": styleIndex = 2
            case "s", "del", "strike": styleIndex = 3
            default: styleIndex = nil
            }
            if let index = styleIndex {
                counters[index] = max(0, counters[index] + (open ? 1 : -1))
                formatted = true
            } else {
                switch tag {
                case "br": emit("\n")
                case "div", "p": if open { newLine() } else { breakBeforeText = true }
                case "ul", "ol":
                    formatted = true
                    if open { newLine(); lists.append(tag == "ol" ? 0 : nil) }
                    else { _ = lists.popLast(); breakBeforeText = true }
                case "li" where open:
                    formatted = true
                    newLine(); breakBeforeText = false
                    if let count = lists.last ?? nil {
                        lists[lists.count - 1] = count + 1
                        emit("\(count + 1). ")
                    } else { emit("• ") }
                default: break // Attributes and unknown tags are inert. Display their text only.
                }
            }
        }
        emit(input.substring(from: position))
        spans = pending
    }

    public static func storing(_ text: String, original: String) -> String {
        if DaybookNote(html: original).text == text { return original }
        return text.replacingOccurrences(of: "<", with: "&lt;").replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").replacingOccurrences(of: "\n", with: "<br>")
    }
}
