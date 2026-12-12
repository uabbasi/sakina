import CryptoKit
import Foundation

public struct TillerSnapshot: Codable, Equatable, Sendable {
    public struct Transaction: Codable, Equatable, Sendable {
        public let date: String
        public let description: String
        public let amount: Decimal
        public let category: String
        public let account: String
        public let type: String
    }
    public struct Balance: Codable, Equatable, Sendable {
        public let date: String
        public let account: String
        public let balance: Decimal
        public let accountClass: String
        public let accountID: String
    }
    public let transactions: [Transaction]
    public let balances: [Balance]
}

public struct TillerWorkbook: Codable, Sendable {
    public let id: String
    public let title: String
    public let updated: Date
    public let snapshot: TillerSnapshot
    private(set) public var firstImported: Date? = nil

    public var conversationIdentity: String {
        id + ":" + String((firstImported ?? updated).timeIntervalSince1970)
    }

    public mutating func preserveConnection(to previous: Self?) {
        if let previous, previous.id == id { firstImported = previous.firstImported ?? previous.updated }
    }
}

public struct TillerIssue: LocalizedError {
    public let errorDescription: String?
    init(_ text: String) { errorDescription = text }
}

public enum TillerSheet {
    public static func spreadsheetID(_ input: String) -> String? {
        let text = input.trimmingCharacters(in: .whitespacesAndNewlines)
        var candidate = text
        if let url = URL(string: text), url.scheme != nil {
            guard url.scheme == "https", url.host?.lowercased() == "docs.google.com",
                  url.user == nil, url.password == nil, url.port == nil else { return nil }
            let path = url.pathComponents
            guard path.starts(with: ["/", "spreadsheets"]), let d = path.firstIndex(of: "d"),
                  path.indices.contains(d + 1) else { return nil }
            candidate = path[d + 1]
        }
        guard (10...160).contains(candidate.utf8.count),
              candidate.utf8.allSatisfy({ (65...90).contains($0) || (97...122).contains($0) ||
                  (48...57).contains($0) || $0 == 45 || $0 == 95 }) else { return nil }
        return candidate
    }
}

// Google returns native numbers for both amounts and spreadsheet date serials.
enum SheetCell: Decodable {
    case string(String), number(Decimal), blank
    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if let s = try? c.decode(String.self) { self = .string(s) }
        else if let n = try? c.decode(Decimal.self) { self = .number(n) }
        else { self = .blank }
    }
    var text: String {
        switch self {
        case .string(let s): return s.trimmingCharacters(in: .whitespacesAndNewlines)
        case .number(let n): return NSDecimalNumber(decimal: n).stringValue
        case .blank: return ""
        }
    }
    var dollars: Decimal? {
        guard var value = amount else { return nil }
        var rounded = Decimal()
        NSDecimalRound(&rounded, &value, 2, .plain)
        return rounded
    }
    var amount: Decimal? {
        if case .number(let n) = self { return n }
        let raw = text
        guard raw.range(of: #"^[+-]?(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]+)?$"#, options: .regularExpression) != nil else { return nil }
        return Decimal(string: raw.replacingOccurrences(of: ",", with: ""), locale: Locale(identifier: "en_US_POSIX"))
    }
}

struct TillerTable {
    var columns: [String: [SheetCell]] = [:]
    var count: Int { columns.values.map(\.count).max() ?? 0 }
    func cell(_ key: String, _ index: Int) -> SheetCell {
        guard let values = columns[key], values.indices.contains(index) else { return .blank }
        return values[index]
    }
    func checkCurrency(at index: Int) throws {
        let currency = cell("currency", index).text.uppercased()
        if !currency.isEmpty && currency != "USD" { throw TillerIssue("This workbook contains a non-USD currency. Choose a USD workbook.") }
    }
}

extension TillerSnapshot {
    static func read(tables: [String: TillerTable], locale: String) throws -> Self {
        let iso = DateFormatter()
        iso.locale = Locale(identifier: "en_US_POSIX")
        iso.calendar = Calendar(identifier: .gregorian)
        iso.timeZone = TimeZone(secondsFromGMT: 0)
        iso.dateFormat = "yyyy-MM-dd"
        let epoch = iso.date(from: "1899-12-30")!
        let us = DateFormatter()
        us.locale = iso.locale
        us.calendar = iso.calendar
        us.timeZone = iso.timeZone
        us.dateFormat = "M/d/yyyy"
        func date(_ cell: SheetCell) -> String? {
            if case .number(let n) = cell {
                let days = NSDecimalNumber(decimal: n).doubleValue.rounded(.down)
                guard (1...150000).contains(days) else { return nil }
                return iso.string(from: epoch.addingTimeInterval(days * 86400))
            }
            let text = cell.text
            if let value = iso.date(from: text), iso.string(from: value) == text { return text }
            if locale.hasPrefix("en_US"), text.range(of: #"^\d{1,2}/\d{1,2}/\d{4}$"#, options: .regularExpression) != nil,
               let value = us.date(from: text) { return iso.string(from: value) }
            return nil
        }
        var categories = [String: String]()
        if let t = tables["Categories"] {
            for i in 0..<t.count { categories[t.cell("category", i).text.lowercased()] = t.cell("type", i).text }
        }
        var transactions = [Transaction]()
        var seen = Set<String>()
        if let t = tables["Transactions"] {
            for i in 0..<t.count {
                if ["date","description","amount"].allSatisfy({ t.cell($0, i).text.isEmpty }) { continue }
                guard let day = date(t.cell("date", i)), let amount = t.cell("amount", i).dollars,
                      !t.cell("description", i).text.isEmpty else {
                    throw TillerIssue("Check the date, description and amount in Transactions, row \(i + 2). Your previous import is still available.")
                }
                try t.checkCurrency(at: i)
                let id = t.cell("transaction id", i).text
                if !id.isEmpty && !seen.insert(id).inserted { continue }
                let category = t.cell("category", i).text
                transactions.append(.init(date: day, description: t.cell("description", i).text, amount: amount,
                                          category: category, account: t.cell("account", i).text,
                                          type: categories[category.lowercased()] ?? ""))
            }
        }
        var balances = [String: (time: Decimal, record: Balance)]()
        if let t = tables["Balance History"] {
            func identity(at i: Int) -> String {
                [t.cell("institution", i).text, t.cell("account", i).text, t.cell("account #", i).text].joined(separator: "\u{1f}")
            }
            var knownIDs = [String: Set<String>]()
            for i in 0..<t.count {
                let id = t.cell("account id", i).text
                if !id.isEmpty { knownIDs[identity(at: i), default: []].insert(id) }
            }
            for i in 0..<t.count {
                if ["date","account","balance"].allSatisfy({ t.cell($0, i).text.isEmpty }) { continue }
                let account = t.cell("account", i).text
                guard let day = date(t.cell("date", i)), let raw = t.cell("balance", i).dollars, !account.isEmpty else {
                    throw TillerIssue("Check the date, account and balance in Balance History, row \(i + 2).")
                }
                try t.checkCurrency(at: i)
                let kind = t.cell("class", i).text
                guard ["asset","liability"].contains(kind.lowercased()) else { throw TillerIssue("Set Class to Asset or Liability in Balance History, row \(i + 2), so net worth can be calculated.") }
                let signed = kind.lowercased() == "liability" ? -raw : raw
                var id = t.cell("account id", i).text
                if id.isEmpty {
                    let legacy = identity(at: i)
                    let matches = knownIDs[legacy] ?? []
                    guard matches.count <= 1 else {
                        throw TillerIssue("More than one account matches Balance History row \(i + 2). Add the Account ID in Tiller and try again.")
                    }
                    id = matches.first ?? "legacy:" + SHA256.hash(data: Data(legacy.utf8)).map { String(format: "%02x", $0) }.joined()
                }
                let key = id + "|" + day
                let serial = t.cell("date", i).amount ?? 0
                let wholeDays = Decimal(NSDecimalNumber(decimal: serial).intValue)
                let fraction = serial - wholeDays
                let rawTime = t.cell("time", i).amount ?? 0
                let clockTime = rawTime - Decimal(NSDecimalNumber(decimal: rawTime).intValue)
                let time = fraction > 0 ? fraction : clockTime
                if let existing = balances[key], existing.time >= time { continue }
                balances[key] = (time, .init(date: day, account: account, balance: signed, accountClass: kind, accountID: id))
            }
        }
        guard !transactions.isEmpty || !balances.isEmpty else { throw TillerIssue("The selected workbook has no transaction or balance records yet.") }
        return .init(transactions: transactions, balances: balances.values.map(\.record).sorted { ($0.date, $0.accountID) < ($1.date, $1.accountID) })
    }
}

extension GoogleAPI {
    private struct SheetMetadata: Decodable {
        struct Properties: Decodable { let title: String; let locale: String? }
        struct Tab: Decodable { let properties: Properties }
        let properties: Properties
        let sheets: [Tab]
    }
    private struct Ranges: Decodable {
        struct Values: Decodable { let values: [[SheetCell]]? }
        let valueRanges: [Values]
    }

    private func sheetsGet<T: Decodable>(_ contact: CloudContact, _ endpoint: String, query: [URLQueryItem], token: String) async throws -> T {
        var url = URLComponents(string: endpoint)!
        url.queryItems = query
        var request = URLRequest(url: url.url!)
        request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
        let data = try await perform(request, contact: contact)
        guard data.count <= 48_000_000 else { throw TillerIssue("This workbook is too large for this preview. Choose a smaller copy.") }
        return try JSONDecoder().decode(T.self, from: data)
    }

    public func tillerSpreadsheets(token: String) async throws -> [GoogleRow] {
        struct List: Decodable {
            struct File: Decodable { let id: String; let name: String }
            let files: [File]
        }
        let list: List = try await sheetsGet(.tillerList, "https://www.googleapis.com/drive/v3/files", query: [
            .init(name: "q", value: "trashed = false and mimeType = 'application/vnd.google-apps.spreadsheet'"),
            .init(name: "orderBy", value: "modifiedTime desc"), .init(name: "pageSize", value: "12"),
            .init(name: "fields", value: "files(id,name)"), .init(name: "spaces", value: "drive")
        ], token: token)
        return list.files.compactMap { TillerSheet.spreadsheetID($0.id) == nil ? nil : GoogleRow(id: $0.id, title: $0.name, detail: "") }
    }

    public func readTiller(id: String, token: String) async throws -> TillerWorkbook {
        guard TillerSheet.spreadsheetID(id) == id else { throw TillerIssue("Paste the link to a Google spreadsheet.") }
        let base = "https://sheets.googleapis.com/v4/spreadsheets/" + id
        let meta: SheetMetadata = try await sheetsGet(.tillerRead, base, query: [.init(name: "fields", value: "properties(title,locale),sheets(properties(title))")], token: token)
        let definitions: [(name: String, required: [String], optional: [String])] = [
            ("Transactions", ["date","description","amount"], ["category","account","transaction id","currency"]),
            ("Balance History", ["date","account","balance","class"], ["account id","account #","institution","time","currency"]),
            ("Categories", ["category","type"], [])
        ]
        let available = Set(meta.sheets.map(\.properties.title))
        let tabs = definitions.filter { available.contains($0.name) }
        guard tabs.contains(where: { $0.name != "Categories" }) else { throw TillerIssue("Choose a Tiller workbook with a Transactions or Balance History tab.") }
        func ranges(_ values: [String], byColumn: Bool) async throws -> Ranges {
            let query = values.map { URLQueryItem(name: "ranges", value: $0) } + [
                .init(name: "valueRenderOption", value: "UNFORMATTED_VALUE"),
                .init(name: "dateTimeRenderOption", value: "SERIAL_NUMBER"),
                .init(name: "majorDimension", value: byColumn ? "COLUMNS" : "ROWS")
            ]
            return try await sheetsGet(.tillerRead, base + "/values:batchGet", query: query, token: token)
        }
        let headers = try await ranges(tabs.map { "'" + $0.name + "'!1:1" }, byColumn: false)
        guard headers.valueRanges.count == tabs.count else { throw GoogleError.response }
        var fields = [(tab: String, key: String, range: String)]()
        for (tab, result) in zip(tabs, headers.valueRanges) {
            let names = result.values?.first?.map { $0.text.lowercased() } ?? []
            guard tab.required.allSatisfy(names.contains) else {
                if tab.name == "Categories" { continue }
                throw TillerIssue("The \(tab.name) tab needs these column headings: " + tab.required.joined(separator: ", ") + ".")
            }
            for key in tab.required + tab.optional {
                guard let index = names.firstIndex(of: key) else { continue }
                var column = ""
                var n = index + 1
                while n > 0 {
                    column = String(UnicodeScalar(65 + (n - 1) % 26)!) + column
                    n = (n - 1) / 26
                }
                fields.append((tab.name, key, "'\(tab.name)'!\(column)2:\(column)"))
            }
        }
        let data = try await ranges(fields.map(\.range), byColumn: true)
        guard data.valueRanges.count == fields.count else { throw GoogleError.response }
        var tables = [String: TillerTable]()
        for (field, result) in zip(fields, data.valueRanges) {
            tables[field.tab, default: TillerTable()].columns[field.key] = result.values?.first ?? []
        }
        return try TillerWorkbook(id: id, title: meta.properties.title, updated: Date(), snapshot: .read(tables: tables, locale: meta.properties.locale ?? ""))
    }
}
