import SakinaCore
import SwiftUI

struct FinancePortfolioImport: View {
    @Binding var portfolio: FinancePortfolio
    let changed: () -> Void
    @State private var selectedDate = Date.now
    @State private var supplyDate = false
    @State private var pending: Preview?
    @State private var busy = false
    @State private var problem: String?
    @State private var guide = false
    @State private var confirmRemove = false

    private enum FileKind: String { case holdings, balances, lots }
    private enum Preview {
        case positions([FinancePosition]), balances([FinanceBalance]), lots([FinanceLot])
        var count: Int {
            switch self { case .positions(let rows): rows.count; case .balances(let rows): rows.count; case .lots(let rows): rows.count }
        }
        var dates: [String] {
            switch self { case .positions(let rows): rows.map(\.date); case .balances(let rows): rows.map(\.date); case .lots(let rows): rows.map(\.date) }
        }
        var accounts: [String] {
            switch self { case .positions(let rows): rows.map(\.account); case .balances(let rows): rows.map(\.account); case .lots(let rows): rows.map(\.account) }
        }
    }

    var body: some View {
        GroupBox {
            VStack(alignment: .leading, spacing: 10) {
                if let pending { preview(pending) }
                else {
                    HStack {
                        Text("Add account data").font(.headline)
                        Spacer()
                        Button("What to download") { guide.toggle() }.buttonStyle(.borderless)
                    }
                    if guide {
                        Text("For investments, export positions from your brokerage as a CSV. Include Symbol or Name and Market Value. Add Account, Date, Asset Class, Group, Quantity or Cost Basis when available. For historical attribution, include Cumulative Net Flows at each snapshot.").font(.callout)
                        Text("For bank, credit or loan balances, use Date, Account and Balance. Use signed USD amounts or add a Liability class for debt. A balance for an investment account can go here while its individual holdings go in the Atlas.").font(.callout)
                        Text("For open tax lots, export Date, Account, Symbol, Date Acquired, Quantity and Cost Basis. The holding inspector matches lots to the same account, symbol and statement date.").font(.callout)
                    }
                    HStack {
                        Button("Choose holdings CSV…") { choose(.holdings) }
                        Button("Choose balances CSV…") { choose(.balances) }
                        Button("Choose tax lots CSV…") { choose(.lots) }
                    }.disabled(busy)
                    Toggle("Set a statement date for undated holdings", isOn: $supplyDate).font(.caption)
                    if supplyDate {
                        DatePicker("Statement date", selection: $selectedDate, displayedComponents: [.date]).fixedSize()
                    }
                    if busy { ProgressView("Reading file…").controlSize(.small) }
                    if !portfolio.positions.isEmpty || !portfolio.balances.isEmpty || !portfolio.lots.isEmpty {
                        Button("Remove imported portfolio data…") { confirmRemove = true }.font(.caption)
                    }
                }
                if let problem { Text(problem).foregroundStyle(.secondary).font(.callout) }
            }.frame(maxWidth: .infinity, alignment: .leading).padding(5)
        }
        .confirmationDialog("Remove locally imported holdings, balances and lots?", isPresented: $confirmRemove) {
            Button("Remove holdings, balances and lots", role: .destructive) { save(FinancePortfolio()) }
            Button("Cancel", role: .cancel) {}
        }
    }

    private func preview(_ item: Preview) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Review your file").font(.headline)
            Text("\(item.count) rows · \(Set(item.accounts).count) accounts · \(item.dates.min() ?? "") to \(item.dates.max() ?? "")").font(.callout)
            switch item {
            case .positions(let rows):
                ForEach(Array(rows.prefix(5).enumerated()), id: \.offset) { _, row in
                    LabeledContent(row.account + " · " + row.symbol, value: row.value.formatted(.currency(code: "USD")))
                }
                Text("This replaces all holdings for each account and date in the file. Other snapshots are kept.").font(.caption)
            case .lots(let rows):
                ForEach(Array(rows.prefix(5).enumerated()), id: \.offset) { _, row in
                    LabeledContent(row.account + " · " + row.symbol + " · " + row.acquired, value: row.basis.formatted(.currency(code: "USD")))
                }
                Text("This replaces lots for each matching account, symbol and statement date. Open the corresponding holding in Portfolio Atlas to view them.").font(.caption)
            case .balances(let rows):
                ForEach(Array(rows.prefix(5).enumerated()), id: \.offset) { _, row in
                    LabeledContent(row.account + " · " + row.date, value: row.balance.formatted(.currency(code: "USD")))
                }
                Text("Each balance replaces the earlier entry for the same account and date.").font(.caption)
            }
            HStack {
                Button("Import reviewed data") {
                    do {
                        var next = try FinanceLocalStore.portfolio()
                        switch item { case .positions(let rows): next.importPositions(rows); case .balances(let rows): next.importBalances(rows); case .lots(let rows): next.importLots(rows) }
                        save(next)
                    } catch { problem = "Couldn’t merge with the saved portfolio. " + error.localizedDescription }
                }.buttonStyle(.borderedProminent)
                Button("Cancel") { pending = nil }
            }
        }
    }

    private func save(_ next: FinancePortfolio) {
        do {
            try FinanceLocalStore.save(next)
            portfolio = next
            pending = nil; problem = nil; changed()
        } catch { problem = error.localizedDescription }
    }

    private func choose(_ kind: FileKind) {
        guard let url = FinanceFile.choose(prompt: "Preview " + kind.rawValue) else { return }
        let date: String? = supplyDate ? selectedDate.formatted(Date.ISO8601FormatStyle(timeZone: .current).year().month().day().dateSeparator(.dash)) : nil
        busy = true; problem = nil
        Task {
            defer { busy = false }
            do {
                pending = try await Task.detached(priority: .userInitiated) {
                    let data = try FinanceFile.read(url)
                    switch kind {
                    case .holdings: return try Preview.positions(FinancePosition.read(data, asOf: date))
                    case .balances: return try Preview.balances(FinanceBalance.read(data))
                    case .lots: return try Preview.lots(FinanceLot.read(data))
                    }
                }.value
            } catch { problem = error.localizedDescription }
        }
    }
}
