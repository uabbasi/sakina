#if os(macOS)
import AppKit
#endif
import Charts
import SakinaCore
import SwiftUI

#if os(macOS)
private enum FinanceMode: String, CaseIterable { case spending = "Spending", netWorth = "Net Worth" }
private enum FinanceSource: String { case files = "Local CSV", tiller = "Tiller", example = "Example" }

@MainActor
struct FinanceDashboardView: View {
    let showExamples: Bool
    let tiller: TillerSnapshot?
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var summaries: ConnectionSummaryStore
    @State private var mode = FinanceMode.spending
    @State private var source = FinanceSource.files
    @State private var examplesOpened = false
    @State private var statement: Statement?
    @State private var transactions: [FinanceTransaction] = []
    @State private var portfolio = FinancePortfolio()
    @State private var portfolioProblem: String?
    @State private var problem: String?
    @State private var exampleAtlas = false

    private var sources: [FinanceSource] {
        [.files] + (tiller == nil ? [] : [.tiller]) + (showExamples || examplesOpened ? [.example] : [])
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 15) {
            if source == .example {
                HStack(spacing: 12) {
                    Image(systemName: "theatermasks.fill").font(.title2)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Example finances").font(.title2.bold())
                        Text("Every amount, account and holding here belongs to a fictional household.").font(.callout)
                    }
                    Spacer()
                    Button("Use my data") { source = tiller == nil ? .files : .tiller }
                }.padding(14).background(.orange.opacity(0.17), in: RoundedRectangle(cornerRadius: 10))
                 .accessibilityIdentifier("finance.example-banner")
            }
            Picker("Finance", selection: $mode) {
                ForEach(FinanceMode.allCases, id: \.self) { Text($0.rawValue).tag($0) }
            }.pickerStyle(.segmented).accessibilityIdentifier("finance.mode")
            HStack {
                if sources.count > 1 {
                    Picker("Data", selection: $source) {
                        ForEach(sources, id: \.self) { Text($0.rawValue).tag($0) }
                    }.fixedSize()
                }
                if source == .example {
                    Label("Fictional household", systemImage: "person.2").font(.callout).foregroundStyle(.secondary)
                    Button("Import my data…") { source = .files }.buttonStyle(.borderless)
                } else {
                    Button("Explore example") { examplesOpened = true; source = .example }.buttonStyle(.borderless)
                }
            }
            if source == .files { ConnectionSummaryView(store: summaries, source: "finance") }
            if source == .tiller { ConnectionSummaryView(store: summaries, source: "tiller") }
            if mode == .spending {
                if source == .files {
                    FinanceStatementView(statement: statement) { result in
                        statement = result
                        transactions = result.map(FinanceTransaction.from) ?? []
                        updateSummary()
                    }
                }
                FinanceSpendingView(rows: spending, export: export).id(source)
            } else {
                if source == .example {
                    Button("Open Portfolio Atlas") { exampleAtlas = true }.buttonStyle(.borderedProminent)
                        .accessibilityIdentifier("finance.atlas.example")
                    Text("Explore eight fictional holdings across 410 days of prices, purchases and cost basis.").font(.callout).foregroundStyle(.secondary)
                }
                FinanceNetWorthView(balances: balances, export: export).id(source)
                if source == .files {
                    if let portfolioProblem {
                        Text(portfolioProblem).foregroundStyle(.secondary)
                        Button("Reload local portfolio", action: loadPortfolio)
                    } else {
                        FinancePortfolioImport(portfolio: $portfolio) { updateSummary() }
                    }
                }
                if source != .example {
                    Divider()
                    Text("Portfolio Atlas").font(.title2.bold())
                }
                if source == .files, !portfolio.positions.isEmpty {
                    Text("Brokerage positions from local CSV · Portfolio values are shown separately from account balances.").font(.callout).foregroundStyle(.secondary)
                    FinanceImportedAtlas(positions: portfolio.positions, lots: portfolio.lots)
                    Button("Export holdings CSV…") { export(FinancePosition.csv(portfolio.positions), "Sakina holdings.csv") }
                } else if source != .example {
                    Text("Import a holdings CSV to explore the portfolio map, ledger and dated history.").foregroundStyle(.secondary)
                    if source == .tiller { Button(portfolio.positions.isEmpty ? "Add a holdings file" : "View local brokerage holdings") { source = .files } }
                    Button("Open example Portfolio Atlas") { exampleAtlas = true }
                }
            }
            if let problem { Text(problem).font(.callout).foregroundStyle(.secondary) }
        }
        .padding(source == .example ? 15 : 0)
        .background(source == .example ? Color.orange.opacity(0.075) : .clear, in: RoundedRectangle(cornerRadius: 16))
        .overlay { if source == .example { RoundedRectangle(cornerRadius: 16).strokeBorder(.orange.opacity(0.65), style: StrokeStyle(lineWidth: 1, dash: [5, 4])).allowsHitTesting(false) } }
        .tint(source == .example ? .orange : nil)
        .onAppear {
            do {
                statement = try FinanceLocalStore.spendingStatement()
                transactions = statement.map(FinanceTransaction.from) ?? []
            } catch { problem = "Couldn’t open the saved bank statement. " + error.localizedDescription }
            loadPortfolio()
            if tiller != nil { source = .tiller }
            else if statement == nil && portfolio.positions.isEmpty && portfolio.balances.isEmpty && showExamples { source = .example }
        }
        .onChange(of: tiller) { _, current in
            if current != nil { source = .tiller } else if source == .tiller { source = .files }
        }
        .onChange(of: showExamples) { _, visible in
            if !visible { examplesOpened = false; if source == .example { source = .files } }
        }
        .sheet(isPresented: $exampleAtlas) {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Example Portfolio Atlas").font(.title2.bold()).foregroundStyle(.orange)
                        Text("Fictional holdings · 7 October 2025 – 20 November 2026").font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Done") { exampleAtlas = false }.keyboardShortcut(.cancelAction)
                }.padding(14)
                Divider()
                FinanceExampleAtlas()
            }.frame(width: atlasSize.width, height: atlasSize.height)
        }
    }

    private var atlasSize: CGSize {
        let screen = NSApp.mainWindow?.screen ?? NSApp.keyWindow?.screen ?? NSScreen.main
        let available = screen?.visibleFrame.size ?? CGSize(width: 1100, height: 760)
        return CGSize(width: min(1180, max(360, available.width - 64)),
                      height: min(780, max(320, available.height - 86)))
    }

    private var spending: [FinanceTransaction] {
        switch source {
        case .files: return transactions
        case .example: return FinanceExample.spending
        case .tiller:
            return (tiller?.transactions ?? []).map {
                FinanceTransaction(date: $0.date, description: $0.description, amount: $0.amount, category: $0.category, account: $0.account, type: $0.type)
            }
        }
    }
    private var balances: [FinanceBalance] {
        switch source {
        case .files: return portfolio.balances
        case .example: return FinanceExample.balances
        case .tiller: return (tiller?.balances ?? []).map {
            FinanceBalance(date: $0.date, account: $0.account, balance: $0.balance, accountClass: $0.accountClass, accountID: $0.accountID)
        }
        }
    }

    private func loadPortfolio() {
        do {
            portfolio = try FinanceLocalStore.portfolio()
            portfolioProblem = nil
        } catch {
            portfolioProblem = "Couldn’t read the saved portfolio. Its file has been preserved. " + error.localizedDescription
        }
        updateSummary()
    }

    private func updateSummary() {
        let facts: String?
        if let month = FinanceMonth.history(transactions).last {
            facts = month.recordedCashFlow
        } else if let point = FinanceNetWorthPoint.history(portfolio.balances).last {
            facts = "The latest recorded net balance through \(point.id) was \(point.net.formatted(.currency(code: "USD")))."
        } else {
            facts = portfolio.positions.map(\.date).max().map { "The latest imported holdings are dated \($0)." }
        }
        summaries.update(source: "finance", facts: facts, model: model)
    }

    private func export(_ contents: String, _ name: String) {
        do { try FinanceFile.export(contents, filename: name); problem = nil }
        catch { problem = error.localizedDescription }
    }
}

#endif

private struct FinanceFigure: View {
    let title: String
    let value: Decimal
    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).font(.caption).foregroundStyle(.secondary)
            Text(value.formatted(.currency(code: "USD"))).monospacedDigit().font(.title3.weight(.semibold))
        }.frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct FinanceSpendingView: View {
    let rows: [FinanceTransaction]
    let export: (String, String) -> Void
    @State private var chosenMonth: String?
    @State private var category: String?
    @State private var search = ""
    @State private var limit = 30

    private func totalsByCategory(_ selected: [FinanceTransaction]) -> [(name: String, amount: Decimal)] {
        var totals: [String: Decimal] = [:]
        for row in selected where row.expense != 0 { totals[row.category, default: 0] += row.expense }
        return totals.map { (name: $0.key, amount: $0.value) }.sorted { a, b in
            if a.amount == b.amount { return a.name < b.name }
            return a.amount > b.amount
        }
    }

    var body: some View {
        if rows.isEmpty {
            Text("Monthly cash flow, spending by category and the transaction ledger appear here when you add transactions.").font(.callout).foregroundStyle(.secondary)
        } else {
            let history = FinanceMonth.history(rows)
            let month = chosenMonth == "All months" || history.contains(where: { $0.id == chosenMonth }) ? (chosenMonth ?? "") : (history.last?.id ?? "")
            let selected = rows.filter { month == "All months" || $0.date.hasPrefix(month) }
            let income: Decimal = selected.reduce(Decimal.zero) { $0 + $1.income }
            let expenses: Decimal = selected.reduce(Decimal.zero) { $0 + $1.expense }
            let groups = totalsByCategory(selected)
            let activeCategory = groups.contains(where: { $0.name == category }) ? category : nil
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    Text("Cash flow").font(.title2.bold())
                    Spacer()
                    Picker("Period", selection: Binding(get: { month }, set: { chosenMonth = $0; category = nil; limit = 30 })) {
                        Text("All months").tag("All months")
                        ForEach(history.reversed()) { Text($0.id).tag($0.id) }
                    }.fixedSize()
                }
                HStack {
                    FinanceFigure(title: "Income", value: income)
                    FinanceFigure(title: "Spending", value: expenses)
                    FinanceFigure(title: "After spending", value: income - expenses)
                }
                if history.count > 1 {
                    Chart(history.suffix(24)) { point in
                        BarMark(x: .value("Month", point.id), y: .value("USD", NSDecimalNumber(decimal: point.income).doubleValue))
                            .foregroundStyle(by: .value("Flow", "Income")).position(by: .value("Flow", "Income"))
                        BarMark(x: .value("Month", point.id), y: .value("USD", NSDecimalNumber(decimal: point.expense).doubleValue))
                            .foregroundStyle(by: .value("Flow", "Spending")).position(by: .value("Flow", "Spending"))
                    }.chartYAxisLabel("USD").frame(height: 155)
                }
                if selected.contains(where: { $0.type.caseInsensitiveCompare("Transfer") == .orderedSame }) {
                    Text("Cash flow excludes transfers. The ledger includes them.").font(.caption).foregroundStyle(.secondary)
                }
                if !groups.isEmpty {
                    Text("Spending by category").font(.headline)
                    ForEach(groups, id: \.name) { group in
                        Button { category = category == group.name ? nil : group.name; limit = 30 } label: {
                            HStack {
                                Text(group.name)
                                if category == group.name { Image(systemName: "checkmark") }
                                Spacer()
                                Text(group.amount.formatted(.currency(code: "USD"))).monospacedDigit()
                            }.contentShape(Rectangle())
                        }.buttonStyle(.borderless)
                    }
                }
                Divider()
                Text("Transaction ledger").font(.headline)
                HStack {
                    TextField("Search description, account or category", text: $search)
                    if activeCategory != nil { Button("All categories") { category = nil; limit = 30 } }
                }
                let ledger = selected.filter { row in
                    (activeCategory == nil || row.category == activeCategory) && (search.isEmpty || [row.description, row.account, row.category].contains { $0.localizedCaseInsensitiveContains(search) })
                }.sorted { $0.date > $1.date }
                Text("\(ledger.count) transactions · USD").font(.caption).foregroundStyle(.secondary)
                ForEach(Array(ledger.prefix(limit).enumerated()), id: \.offset) { _, row in
                    HStack {
                        Text(row.date).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(row.description)
                            Text([row.account, row.category, row.type].filter { !$0.isEmpty }.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text(row.amount.formatted(.currency(code: "USD"))).monospacedDigit()
                    }
                    Divider()
                }
                HStack {
                    if ledger.count > limit { Button("Show more transactions") { limit += 50 } }
                    Button("Export visible selection…") { export(FinanceTransaction.csv(ledger), "Sakina transactions.csv") }.disabled(ledger.isEmpty)
                }
            }
        }
    }
}

struct FinanceNetWorthView: View {
    let balances: [FinanceBalance]
    let export: (String, String) -> Void
    @State private var chosenDate = ""
    @State private var map = false
    @State private var chosenAccount: String?

    var body: some View {
        let points = FinanceNetWorthPoint.history(balances)
        if let end = points.last {
            let point = points.first { $0.id == chosenDate } ?? end
            let accounts = FinanceBalance.accounts(balances, asOf: point.id)
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("Balance history").font(.title2.bold())
                    Spacer()
                    Picker("As of", selection: Binding(get: { point.id }, set: { chosenDate = $0 })) {
                        ForEach(points.reversed()) { Text($0.id).tag($0.id) }
                    }.fixedSize()
                }
                HStack {
                    FinanceFigure(title: "Net worth", value: point.net)
                    FinanceFigure(title: "Assets", value: point.assets)
                    FinanceFigure(title: "Liabilities", value: point.liabilities)
                }
                if points.count > 1 {
                    Chart(points) { row in
                        if let date = try? Date.ISO8601FormatStyle().year().month().day().parse(row.id) {
                            LineMark(x: .value("Date", date), y: .value("Net worth (USD)", NSDecimalNumber(decimal: row.net).doubleValue))
                                .interpolationMethod(.stepEnd)
                        }
                    }.frame(height: 155).chartYAxisLabel("USD")
                }
                Picker("Accounts", selection: $map) {
                    Text("Account list").tag(false)
                    Text("Account map").tag(true)
                }.pickerStyle(.segmented)
                if map {
                    let areas = accounts.map { row in
                        AtlasBucket(key: row.accountID, signedValue: row.balance,
                                    name: row.account + (row.balance < 0 ? " · Debt" : " · Asset"), value: abs(row.balance))
                    }.sorted { $0.value > $1.value }
                    Text("Area shows the size of each account balance. Debts carry a minus sign.").font(.caption).foregroundStyle(.secondary)
                    AllocationTiles(buckets: areas) { chosenAccount = $0.id }
                    if let detail = accounts.first(where: { $0.accountID == chosenAccount }) {
                        Text("\(detail.account) · \(detail.balance.formatted(.currency(code: "USD"))) · last reported \(detail.date)").font(.callout)
                    }
                }
                ForEach(accounts, id: \.accountID) { row in
                    HStack {
                        VStack(alignment: .leading) {
                            Text(row.account); Text([row.accountClass, row.date].filter { !$0.isEmpty }.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text(row.balance.formatted(.currency(code: "USD"))).monospacedDigit()
                    }
                }
                Text("Each account contributes its last reported balance through the selected date. Holdings do not add a second balance.").font(.caption).foregroundStyle(.secondary)
                Button("Export balance history…") { export(FinanceBalance.csv(balances), "Sakina balances.csv") }
            }
        } else {
            Text("Add dated balances for your assets and debts to see net worth over time.").foregroundStyle(.secondary)
        }
    }
}

enum FinanceExample {
    static let spending: [FinanceTransaction] = (9...11).flatMap { month in
        let prefix = String(format: "2026-%02d-", month)
        return [("01","Paycheck",5850,"Income"), ("03","Rent",-1700,"Housing"),
                ("09","Neighborhood market",-475 + month,"Groceries"), ("14","Transit pass",-85,"Transport"),
                ("19","Books and supplies",-100 - month,"Education"), ("20","Utilities",-50,"Utilities")].map { day, title, value, category in
            FinanceTransaction(date: prefix + day, description: title, amount: Decimal(value), category: category,
                               account: "Example checking", type: value > 0 ? "Income" : "Expense")
        }
    }
    static let balances: [FinanceBalance] = [
        ("2026-09-20", 177850, 1980), ("2026-10-20", 182480, 1740), ("2026-11-20", 184620, 1530)
    ].flatMap { date, assets, debt in
        [FinanceBalance(date: date, account: "Investment and cash accounts", balance: Decimal(assets), accountClass: "Asset", accountID: "example-assets"),
         FinanceBalance(date: date, account: "Credit card", balance: -Decimal(debt), accountClass: "Liability", accountID: "example-card")]
    }
}
