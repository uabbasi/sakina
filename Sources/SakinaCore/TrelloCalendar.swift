import Foundation

public struct TrelloCard: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let date: Date
    public let allDay: Bool
}

public enum TrelloCalendar {
    public enum Problem: LocalizedError {
        case link, read, boardAccess, boardRead, boardTooLarge
        public var errorDescription: String? {
            switch self {
            case .link: "Paste the personal calendar link from your Trello board."
            case .read: "Trello couldn’t return this board calendar. Check that calendar sync is enabled and copy its current link."
            case .boardAccess: "Sakina couldn’t verify this board is public. Try again or open it in Trello to copy its personal calendar link."
            case .boardRead: "Sakina couldn’t read this public board’s cards. Try again or use its personal calendar link."
            case .boardTooLarge: "Use the personal calendar link for a board with 1,000 or more cards."
            }
        }
    }

    private static let responseLimit = 4 * 1024 * 1024

    public static func boardLink(_ raw: String) -> URL? {
        guard let parts = trelloURL(raw), parts.scheme?.lowercased() == "https" else { return nil }
        let path = parts.percentEncodedPath
        guard let board = path.range(of: #"^/b/[A-Za-z0-9]{8}(?=/|$)"#, options: .regularExpression) else { return nil }
        return URL(string: "https://trello.com\(path[board])")
    }

    public static func link(_ raw: String) throws -> URL {
        guard var parts = trelloURL(raw), ["https", "webcal"].contains(parts.scheme?.lowercased()),
              parts.fragment == nil, parts.percentEncodedPath.hasPrefix("/calendar/"), parts.path.count > 10 else { throw Problem.link }
        parts.scheme = "https"
        guard let url = parts.url else { throw Problem.link }
        return url
    }

    private static func trelloURL(_ raw: String) -> URLComponents? {
        guard raw.utf8.count < 2048,
              let parts = URLComponents(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)),
              parts.host?.lowercased() == "trello.com", parts.user == nil, parts.password == nil, parts.port == nil else { return nil }
        return parts
    }

    public static func fetch(_ raw: String) async throws -> [TrelloCard] {
        let url = try link(raw)
        return try await AIActivity.shared.contact(.trello) { try await read(url) }
    }

    public static func fetchPublicBoard(_ board: URL) async throws -> [TrelloCard] {
        let session = AIHTTP.session()
        defer { session.invalidateAndCancel() }
        return try await AIActivity.shared.contact(.trelloPublicBoard) {
            try await fetchPublicBoard(board) { url in
                let (bytes, response) = try await session.bytes(from: url)
                guard let http = response as? HTTPURLResponse, http.url == url, http.statusCode == 200,
                      http.mimeType == "application/json", http.expectedContentLength <= Int64(responseLimit) else { throw Problem.boardRead }
                return try await AIHTTP.read(bytes, limit: responseLimit)
            }
        }
    }

    static func fetchPublicBoard(_ board: URL, read: (URL) async throws -> Data) async throws -> [TrelloCard] {
        struct Prefs: Decodable { let permissionLevel: String }
        struct Card: Decodable {
            let id: String
            let name: String
            let due: String?
            let dueComplete: Bool
        }

        guard let board = boardLink(board.absoluteString),
              let base = URL(string: "https://api.trello.com/1/boards/\(board.lastPathComponent)") else { throw Problem.link }
        let decoder = JSONDecoder()
        let prefs = try? decoder.decode(Prefs.self, from: await read(base.appending(path: "prefs")))
        try Task.checkCancellation()
        guard prefs?.permissionLevel == "public" else { throw Problem.boardAccess }

        // shortcut: one API page of visible cards, add pagination for boards with 1,000 or more.
        let pageLimit = 1_000
        let endpoint = base.appending(path: "cards/visible").appending(queryItems: [
            .init(name: "fields", value: "id,name,due,dueComplete"), .init(name: "limit", value: String(pageLimit))
        ])
        let cards: [Card]
        do { cards = try decoder.decode([Card].self, from: await read(endpoint)) }
        catch {
            try Task.checkCancellation()
            throw Problem.boardRead
        }
        try Task.checkCancellation()
        guard cards.count < pageLimit else { throw Problem.boardTooLarge }

        let fractional = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
        let whole = Date.ISO8601FormatStyle()
        return cards.compactMap { card -> TrelloCard? in
            guard !card.id.isEmpty, !card.name.isEmpty, !card.dueComplete, let due = card.due,
                  let date = (try? fractional.parse(due)) ?? (try? whole.parse(due)) else { return nil }
            return TrelloCard(id: card.id, title: String(card.name.prefix(300)), date: date, allDay: false)
        }.sorted(by: dateOrder)
    }

    private static func read(_ url: URL) async throws -> [TrelloCard] {
        let session = AIHTTP.session()
        defer { session.invalidateAndCancel() }
        let (bytes, response) = try await session.bytes(from: url)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw Problem.read }
        return try await parse(AIHTTP.read(bytes, limit: responseLimit))
    }

    public static func parse(_ data: Data) throws -> [TrelloCard] {
        guard data.count <= responseLimit, let text = String(data: data, encoding: .utf8) else { throw Problem.read }
        let lines = text.replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\n ", with: "").replacingOccurrences(of: "\n\t", with: "")
            .split(separator: "\n")
        guard lines.first == "BEGIN:VCALENDAR", lines.last == "END:VCALENDAR" else { throw Problem.read }
        var event: [String: String]?
        var cards = [String: TrelloCard]()
        var nested = 0
        let dateParser = DateFormatter()
        dateParser.locale = Locale(identifier: "en_US_POSIX")
        dateParser.calendar = Calendar(identifier: .gregorian)
        dateParser.isLenient = false
        for line in lines {
            if line == "BEGIN:VEVENT" { event = [:]; nested = 0; continue }
            guard event != nil else { continue }
            if line == "END:VEVENT" {
                if let fields = event, fields["STATUS"] != "CANCELLED", let id = fields["UID"], !id.isEmpty,
                   let title = fields["SUMMARY"], !title.isEmpty, let value = fields["DTSTART"] {
                    let allDay = value.count == 8
                    dateParser.dateFormat = allDay ? "yyyyMMdd" : (value.hasSuffix("Z") ? "yyyyMMdd'T'HHmmss'Z'" : "yyyyMMdd'T'HHmmss")
                    dateParser.timeZone = value.hasSuffix("Z") ? TimeZone(secondsFromGMT: 0) : (fields["TZID"].flatMap(TimeZone.init(identifier:)) ?? .current)
                    if let date = dateParser.date(from: value) {
                        let name = title.replacingOccurrences(of: #"\\([,;\\])"#, with: "$1", options: .regularExpression)
                            .replacingOccurrences(of: #"\\[nN]"#, with: " ", options: .regularExpression)
                        cards[id] = TrelloCard(id: id, title: String(name.prefix(300)), date: date, allDay: allDay)
                    }
                }
                event = nil
            } else if line.hasPrefix("BEGIN:") { nested += 1 }
            else if line.hasPrefix("END:") { nested = max(0, nested - 1) }
            else if nested == 0, let colon = line.firstIndex(of: ":") {
                let keys = line[..<colon].split(separator: ";")
                guard let key = keys.first, ["UID","SUMMARY","DTSTART","STATUS"].contains(key) else { continue }
                event?[String(key)] = String(line[line.index(after: colon)...])
                if key == "DTSTART", let zone = keys.first(where: { $0.hasPrefix("TZID=") }) { event?["TZID"] = String(zone.dropFirst(5)) }
            }
        }
        return cards.values.sorted(by: dateOrder)
    }

    private static func dateOrder(_ first: TrelloCard, _ second: TrelloCard) -> Bool {
        first.date == second.date ? first.id < second.id : first.date < second.date
    }
}
