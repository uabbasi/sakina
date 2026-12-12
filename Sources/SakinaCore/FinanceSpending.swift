import Foundation

public struct FinanceTransaction: Sendable, Equatable {
    public let date, description, category, account, type: String
    public let amount: Decimal

    public init(date: String, description: String, amount: Decimal, category: String, account: String, type: String) {
        self.date = date; self.description = description; self.amount = amount
        self.category = category.isEmpty ? "Uncategorized" : category
        self.account = account; self.type = type
    }

    public static func from(_ statement: Statement) -> [Self] {
        let dates = FinanceDateReader()
        return statement.rows.map { row in
            Self(date: dates.iso(row.date) ?? row.date, description: row.description, amount: row.amount,
                 category: row.category ?? "", account: row.account ?? "", type: row.type ?? "")
        }
    }

    public var income: Decimal {
        switch type.lowercased() {
        case "transfer", "expense": return 0
        case "income": return amount
        default: return max(0, amount)
        }
    }
    public var expense: Decimal {
        switch type.lowercased() {
        case "transfer", "income": return 0
        case "expense": return -amount
        default: return max(0, -amount)
        }
    }
    public static func csv(_ rows: [Self]) -> String {
        (["Date,Description,Amount,Category,Account,Type"] + rows.map { row in
            ([FinanceCSV.quote(row.date), FinanceCSV.quote(row.description), NSDecimalNumber(decimal: row.amount).stringValue,
              FinanceCSV.quote(row.category), FinanceCSV.quote(row.account), FinanceCSV.quote(row.type)]).joined(separator: ",")
        }).joined(separator: "\r\n")
    }
}

public struct FinanceMonth: Identifiable, Sendable {
    public let id: String
    public var income: Decimal = 0
    public var expense: Decimal = 0

    public static func history(_ rows: [FinanceTransaction]) -> [Self] {
        var months: [String: Self] = [:]
        for row in rows {
            let key = String(row.date.prefix(7))
            var month = months[key] ?? Self(id: key)
            month.income += row.income
            month.expense += row.expense
            months[key] = month
        }
        return months.values.sorted { $0.id < $1.id }
    }
}
