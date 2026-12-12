import Foundation

/// One user-selected USD statement. Re-importing replaces the local view of that statement.
public struct Statement: Codable, Sendable {
    public struct Row: Codable, Equatable, Sendable {
        public let date: String
        public let description: String
        public let amount: Decimal
        public let category: String?
        public let account: String?
        public let type: String?

        public init(date: String, description: String, amount: Decimal, category: String? = nil, account: String? = nil, type: String? = nil) {
            self.date = date; self.description = description; self.amount = amount
            self.category = category; self.account = account; self.type = type
        }
    }
    public let rows: [Row]
    public var spent: Decimal { -rows.lazy.map(\.amount).filter { $0 < 0 }.reduce(0, +) }
    public var received: Decimal { rows.lazy.map(\.amount).filter { $0 > 0 }.reduce(0, +) }

    public struct Problem: LocalizedError {
        public let errorDescription: String?
        init(_ message: String) { self.errorDescription = message }
    }

    public init(csv: Data) throws {
        guard csv.count <= 2_000_000, var text = String(data: csv, encoding: .utf8) else {
            throw Problem("Choose a UTF-8 CSV under 2 MB.")
        }
        if text.first == "\u{FEFF}" { text.removeFirst() }
        let records = try Self.records(text)
        guard let header = records.first else { throw Problem("This statement has no columns.") }
        let names = header.map { $0.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() }
        guard let date = names.firstIndex(of: "date"), let amount = names.firstIndex(of: "amount"),
              let detail = names.firstIndex(where: { ["description", "payee", "merchant"].contains($0) }) else {
            throw Problem("The CSV needs Date, Description (or Payee), and Amount columns. Use negative amounts for spending.")
        }
        let currency = names.firstIndex(of: "currency")
        let category = names.firstIndex(of: "category")
        let account = names.firstIndex(of: "account")
        let type = names.firstIndex(of: "type")
        let dates = FinanceDateReader()
        rows = try records.dropFirst().enumerated().map { offset, fields in
            let row = fields.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            guard row.count == names.count, let day = dates.iso(row[date]),
                  !row[detail].isEmpty else { throw Problem("Check the date and description in record \(offset + 2).") }
            if let currency, row[currency].uppercased() != "USD" { throw Problem("This preview reads USD statements only.") }
            guard let value = FinanceCSV.number(row[amount], places: 2)
            else { throw Problem("Check the signed amount in record \(offset + 2).") }
            return Row(date: day, description: row[detail], amount: value,
                       category: category.map { row[$0] }, account: account.map { row[$0] }, type: type.map { row[$0] })
        }
        guard !rows.isEmpty else { throw Problem("This statement has headings but no transactions.") }
    }

    static func records(_ text: String) throws -> [[String]] {
        var rows: [[String]] = [], row: [String] = [], field = ""
        var inQuotes = false, closed = false
        func finishField() { row.append(field); field = ""; closed = false }
        func finishRow() throws {
            finishField()
            if row.contains(where: { !$0.isEmpty }) {
                guard rows.count < 10_001 else { throw Problem("Choose a statement with up to 10,000 rows.") }
                rows.append(row)
            }
            row.removeAll(keepingCapacity: true)
        }
        for ch in text {
            if inQuotes {
                if ch == "\"" { inQuotes = false; closed = true }
                else { field.append(ch) }
            } else if ch == "\"" && (closed || field.isEmpty) {
                if closed { field.append("\""); closed = false }
                inQuotes = true
            } else if ch == "," { finishField() }
            else if ch.isNewline { try finishRow() }
            else if closed || ch == "\"" { throw Problem("A quoted CSV field is incomplete.") }
            else { field.append(ch) }
            guard row.count < 200, field.utf8.count <= 32_768 else {
                throw Problem("Choose a smaller statement with up to 10,000 rows.")
            }
        }
        guard !inQuotes else { throw Problem("The last quoted field is incomplete.") }
        if !row.isEmpty || !field.isEmpty || closed { try finishRow() }
        return rows
    }
}
