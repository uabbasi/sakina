import Foundation

struct FinanceDateReader {
    private let readers: [DateFormatter]
    init() {
        readers = ["yyyy-MM-dd", "M/d/yyyy"].map { format in
            let formatter = DateFormatter()
            formatter.locale = Locale(identifier: "en_US_POSIX")
            formatter.calendar = Calendar(identifier: .gregorian)
            formatter.timeZone = TimeZone(secondsFromGMT: 0)
            formatter.dateFormat = format
            formatter.isLenient = false
            return formatter
        }
    }

    func iso(_ text: String) -> String? {
        guard text.count <= 10, text.range(of: #"^(?:[0-9]{4}-[0-9]{2}-[0-9]{2}|[0-9]{1,2}/[0-9]{1,2}/[0-9]{4})$"#, options: .regularExpression) != nil,
              let date = readers.compactMap({ $0.date(from: text) }).first else { return nil }
        return readers[0].string(from: date)
    }
}

enum FinanceCSV {
    // Currency and quantities are validated before Decimal parsing, which otherwise accepts prefixes.
    static func number(_ raw: String, places: Int) -> Decimal? {
        var text = raw
        if text.hasPrefix("("), text.hasSuffix(")") { text = "-" + text.dropFirst().dropLast() }
        if text.hasPrefix("-$") { text = "-" + text.dropFirst(2) }
        else if text.hasPrefix("$") { text.removeFirst() }
        let pattern = #"^[+-]?(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]{1,"# + String(places) + #"})?$"#
        guard text.count < 30, text.range(of: pattern, options: .regularExpression) != nil else { return nil }
        return Decimal(string: text.replacingOccurrences(of: ",", with: ""), locale: Locale(identifier: "en_US_POSIX"))
    }

    struct Table {
        let columns: [String]
        let rows: [[String]]
        init(_ data: Data) throws {
            guard data.count <= 2_000_000, var text = String(data: data, encoding: .utf8) else {
                throw Statement.Problem("Choose a UTF-8 CSV under 2 MB.")
            }
            if text.first == "\u{FEFF}" { text.removeFirst() }
            let input = try Statement.records(text)
            guard input.count >= 2 else { throw Statement.Problem("Include a header and at least one data row.") }
            columns = input[0].map { $0.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() }
            guard Set(columns).count == columns.count else { throw Statement.Problem("Give each column a different name.") }
            let width = columns.count
            rows = try input.dropFirst().enumerated().map { index, row in
                guard row.count == width else { throw Statement.Problem("Check the number of columns in record \(index + 2).") }
                return row.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            }
        }
        func column(_ names: String...) -> Int? { names.compactMap { columns.firstIndex(of: $0) }.first }
        func requireUSD(_ row: [String]) throws {
            if let i = column("currency"), row[i].uppercased() != "USD" { throw Statement.Problem("Choose a statement in USD.") }
        }
    }

    static func quote(_ value: String) -> String {
        // Excel and Numbers interpret leading operators in text cells as formulas.
        let neutral = value.first.map { "=+-@\t\r\n".contains($0) } == true ? "'" + value : value
        return "\"" + neutral.replacingOccurrences(of: "\"", with: "\"\"") + "\""
    }
}

public struct FinanceBalance: Codable, Equatable, Sendable {
    public let date: String
    public let account: String
    public let balance: Decimal
    public let accountClass: String
    public let accountID: String

    public init(date: String, account: String, balance: Decimal, accountClass: String, accountID: String) {
        self.date = date; self.account = account; self.balance = balance
        self.accountClass = accountClass; self.accountID = accountID.isEmpty ? account : accountID
    }

    public static func read(_ csv: Data) throws -> [Self] {
        let table = try FinanceCSV.Table(csv), dates = FinanceDateReader()
        guard let day = table.column("date", "as of"), let account = table.column("account", "account name"),
              let amount = table.column("signed balance", "balance", "amount") else {
            throw Statement.Problem("Balances need Date, Account and Balance columns. Use a negative balance for a debt.")
        }
        let type = table.column("class", "account class"), key = table.column("account id")
        let balances = try table.rows.enumerated().map { i, fields in
            try table.requireUSD(fields)
            guard let date = dates.iso(fields[day]), !fields[account].isEmpty, let money = FinanceCSV.number(fields[amount], places: 2) else {
                throw Statement.Problem("Check the date, account and balance in record \(i + 2).")
            }
            let accountClass = type.map { fields[$0] } ?? ""
            // Some exports use a positive debt magnitude and a Liability class.
            let debt = table.columns[amount] != "signed balance" && ["liability", "liabilities"].contains(accountClass.lowercased())
            return Self(date: date, account: fields[account], balance: debt ? -abs(money) : money,
                        accountClass: accountClass, accountID: key.map { fields[$0] } ?? fields[account])
        }
        var seen = Set<[String]>()
        guard balances.allSatisfy({ seen.insert([$0.accountID, $0.date]).inserted }) else {
            throw Statement.Problem("Keep one balance per account per date.")
        }
        return balances
    }

    public static func csv(_ records: [Self]) -> String {
        (["Date,Account,Signed Balance,Class,Account ID"] + records.map { row in
            [FinanceCSV.quote(row.date), FinanceCSV.quote(row.account), NSDecimalNumber(decimal: row.balance).stringValue,
             FinanceCSV.quote(row.accountClass), FinanceCSV.quote(row.accountID)].joined(separator: ",")
        }).joined(separator: "\r\n")
    }

    /// Carry each account's latest reported balance forward, retaining its actual observation date.
    public static func accounts(_ records: [Self], asOf: String) -> [Self] {
        var latest: [String: Self] = [:]
        for row in records where row.date <= asOf && row.date >= (latest[row.accountID]?.date ?? "") { latest[row.accountID] = row }
        return latest.values.sorted { ($0.account, $0.accountID) < ($1.account, $1.accountID) }
    }
}

public struct FinancePosition: Codable, Equatable, Sendable {
    public let date, account, symbol, name, group, assetClass: String
    public let value: Decimal
    public let quantity, basis, netFlows: Decimal?

    public static func read(_ csv: Data, asOf: String? = nil) throws -> [Self] {
        let table = try FinanceCSV.Table(csv), dates = FinanceDateReader()
        guard let value = table.column("market value", "current value", "value"),
              let identifier = table.column("symbol", "ticker", "holding", "name", "description") else {
            throw Statement.Problem("Holdings need a Symbol or Name and Market Value. Include Date and Account when available.")
        }
        let day = table.column("date", "as of", "as of date"), account = table.column("account", "account name", "account number")
        let title = table.column("name", "description", "holding"), group = table.column("group", "allocation group")
        let type = table.column("asset class", "class"), qty = table.column("quantity", "shares")
        let cost = table.column("cost basis total", "cost basis", "basis"), flow = table.column("cumulative net flows")
        func label(_ fields: [String], _ column: Int?, _ fallback: String) -> String {
            guard let column, !fields[column].isEmpty else { return fallback }
            return fields[column]
        }
        var seen = Set<[String]>()
        return try table.rows.enumerated().map { i, fields in
            try table.requireUSD(fields)
            func number(_ column: Int?, places: Int = 2) throws -> Decimal? {
                guard let column, !fields[column].isEmpty, fields[column] != "--" else { return nil }
                guard let amount = FinanceCSV.number(fields[column], places: places) else { throw Statement.Problem("Check \(table.columns[column]) in record \(i + 2).") }
                return amount
            }
            guard let date = dates.iso(label(fields, day, asOf ?? "")), let amount = try number(value),
                  amount >= 0, !fields[identifier].isEmpty else {
                throw Statement.Problem("Record \(i + 2) needs a date, holding and nonnegative market value. For undated exports, set the statement date before choosing a file.")
            }
            let accountName = label(fields, account, "Portfolio"), id = fields[identifier]
            guard seen.insert([date, accountName, id]).inserted else {
                throw Statement.Problem("Combine lots of \(id) into one position per account and date.")
            }
            return try Self(date: date, account: accountName, symbol: id, name: label(fields, title, id),
                            group: label(fields, group, "Investments"), assetClass: label(fields, type, "Unclassified"),
                            value: amount, quantity: number(qty, places: 12), basis: number(cost), netFlows: number(flow))
        }
    }

    public static func csv(_ rows: [Self]) -> String {
        let heading = "Date,Account,Symbol,Name,Group,Asset Class,Market Value,Quantity,Cost Basis,Cumulative Net Flows"
        return ([heading] + rows.map { row in
            let labels = [row.date, row.account, row.symbol, row.name, row.group, row.assetClass].map(FinanceCSV.quote)
            let numbers = [row.value, row.quantity, row.basis, row.netFlows].map { $0.map { NSDecimalNumber(decimal: $0).stringValue } ?? "" }
            return (labels + numbers).joined(separator: ",")
        }).joined(separator: "\r\n")
    }
}

public struct FinancePortfolio: Codable, Sendable {
    public private(set) var positions: [FinancePosition] = []
    public private(set) var balances: [FinanceBalance] = []
    private var importedLots: [FinanceLot]?
    public var lots: [FinanceLot] { importedLots ?? [] }
    public init() {}

    public mutating func importLots(_ rows: [FinanceLot]) {
        let keys = Set(rows.map { [$0.account, $0.date, $0.symbol] })
        importedLots = lots.filter { !keys.contains([$0.account, $0.date, $0.symbol]) } + rows
    }

    public static func snapshotWindow(_ days: [String], months: Int?) -> [String] {
        guard let months, let last = days.last else { return days }
        let format = Date.ISO8601FormatStyle(timeZone: .gmt).year().month().day().dateSeparator(.dash)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        guard let end = try? format.parse(last), let start = calendar.date(byAdding: .month, value: -months, to: end) else { return days }
        let earliest = start.formatted(format)
        return days.filter { $0 >= earliest }
    }

    /// Each brokerage file supplies complete snapshots for the account/date pairs it contains.
    public mutating func importPositions(_ additions: [FinancePosition]) {
        let keys = Set(additions.map { [$0.account, $0.date] })
        positions.removeAll { keys.contains([$0.account, $0.date]) }
        positions.append(contentsOf: additions)
    }

    public mutating func importBalances(_ additions: [FinanceBalance]) {
        let keys = Set(additions.map { [$0.accountID, $0.date] })
        balances.removeAll { keys.contains([$0.accountID, $0.date]) }
        balances.append(contentsOf: additions)
    }
}

public struct FinanceNetWorthPoint: Identifiable, Sendable {
    public let id: String
    public let assets, liabilities: Decimal
    public let accounts: Int
    public var net: Decimal { assets - liabilities }

    public static func history(_ records: [FinanceBalance]) -> [Self] {
        var latest: [String: Decimal] = [:]
        var assets: Decimal = 0, liabilities: Decimal = 0
        let dated = Dictionary(grouping: records, by: \.date)
        return dated.keys.sorted().map { date in
            for row in dated[date, default: []] {
                let previous = latest.updateValue(row.balance, forKey: row.accountID) ?? 0
                assets += max(0, row.balance) - max(0, previous)
                liabilities += max(0, -row.balance) - max(0, -previous)
            }
            return Self(id: date, assets: assets, liabilities: liabilities, accounts: latest.count)
        }
    }
}

/// Open tax lots are attached only to a position with the same account, report date and symbol.
public struct FinanceLot: Codable, Equatable, Sendable {
    public let account, date, symbol, acquired: String
    public let quantity, basis: Decimal

    public static func read(_ csv: Data) throws -> [Self] {
        let table = try FinanceCSV.Table(csv), dates = FinanceDateReader()
        guard let date = table.column("as of", "date", "as of date"), let account = table.column("account", "account name"),
              let symbol = table.column("symbol", "ticker"), let acquired = table.column("acquired", "date acquired", "acquisition date"),
              let quantity = table.column("quantity", "shares"), let basis = table.column("cost basis", "cost basis total", "basis") else {
            throw Statement.Problem("Open lots need Date, Account, Symbol, Date Acquired, Quantity and Cost Basis.")
        }
        return try table.rows.enumerated().map { i, row in
            try table.requireUSD(row)
            guard let asOf = dates.iso(row[date]), let bought = dates.iso(row[acquired]), bought <= asOf,
                  !row[account].isEmpty, !row[symbol].isEmpty, let qty = FinanceCSV.number(row[quantity], places: 12), qty > 0,
                  let paid = FinanceCSV.number(row[basis], places: 2), paid >= 0 else {
                throw Statement.Problem("Check the report date, acquisition date, account, symbol, shares and basis in lot record \(i + 2).")
            }
            return Self(account: row[account], date: asOf, symbol: row[symbol], acquired: bought, quantity: qty, basis: paid)
        }
    }
}

public struct FinanceHoldingMove: Identifiable, Sendable {
    public let id, name: String
    public let change: Decimal
    public let changeFraction, moved, market: Decimal?

    public static func compare(start: [FinancePosition], end: [FinancePosition]) -> [Self] {
        let opening = Dictionary(grouping: start) { [$0.account, $0.symbol] }
        return end.compactMap { row in
            guard let previous = opening[[row.account, row.symbol]]?.first else { return nil }
            let flow = row.netFlows.flatMap { current in previous.netFlows.map { current - $0 } }
            let change = row.value - previous.value
            return Self(id: row.symbol, name: row.name, change: change,
                        changeFraction: previous.value == 0 ? nil : change / previous.value,
                        moved: flow, market: flow.map { change - $0 })
        }
    }
}
