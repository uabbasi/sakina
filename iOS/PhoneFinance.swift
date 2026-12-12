import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

private struct CSVExport: FileDocument {
    static let readableContentTypes = [UTType.commaSeparatedText]
    var data: Data
    init(_ text: String) { data = Data(text.utf8) }
    init(configuration: ReadConfiguration) throws {
        guard let bytes = configuration.file.regularFileContents else { throw CocoaError(.fileReadCorruptFile) }
        data = bytes
    }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}

struct PhoneFinance: View {
    @State private var statement: Statement?
    @State private var portfolio = FinancePortfolio()
    @State private var example = false
    @State private var importKind = Kind.statement
    @State private var importing = false
    @State private var supplyDate = false
    @State private var statementDate = Date.now
    @State private var pending: Preview?
    @State private var busy = false
    @State private var problem: String?
    @State private var exportFile = CSVExport("")
    @State private var filename = ""
    @State private var exporting = false
    private enum Kind: String, CaseIterable { case statement = "Transactions", balance = "Balances", holdings = "Holdings", lots = "Tax lots" }
    private enum Preview {
        case statement(Statement), balances([FinanceBalance]), positions([FinancePosition]), lots([FinanceLot])
        var description: String {
            switch self {
            case .statement(let data): return "\(data.rows.count) transactions. Importing replaces the previous statement on this iPhone."
            case .balances(let rows): return "\(rows.count) balances. Updates matching accounts and dates."
            case .positions(let rows): return "\(rows.count) holdings. Replaces snapshots for the accounts and dates in the file."
            case .lots(let rows): return "\(rows.count) tax lots. Updates the matching account, symbol and date."
            }
        }
        var examples: [String] {
            switch self {
            case .statement(let file): return file.rows.prefix(3).map { "\($0.date) · \($0.description) · \($0.amount.formatted(.currency(code: "USD")))" }
            case .balances(let rows): return rows.prefix(3).map { "\($0.date) · \($0.account) · \($0.balance.formatted(.currency(code: "USD")))" }
            case .positions(let rows): return rows.prefix(3).map { "\($0.account) · \($0.symbol) · \($0.value.formatted(.currency(code: "USD")))" }
            case .lots(let rows): return rows.prefix(3).map { "\($0.account) · \($0.symbol) · acquired \($0.acquired)" }
            }
        }
    }

    var body: some View {
        List {
            Picker("Data", selection: $example) {
                Text("My files").tag(false); Text("Fictional example").tag(true)
            }.pickerStyle(.segmented)
            Section(example ? "Fictional household" : "On this iPhone") {
                NavigationLink {
                    ScrollView {
                        FinanceSpendingView(rows: example ? FinanceExample.spending : statement.map(FinanceTransaction.from) ?? [], export: export).padding()
                    }.navigationTitle("Spending")
                } label: { Label("Spending", systemImage: "creditcard") }
                NavigationLink {
                    ScrollView {
                        FinanceNetWorthView(balances: example ? FinanceExample.balances : portfolio.balances, export: export).padding()
                    }.navigationTitle("Net worth")
                } label: { Label("Net worth", systemImage: "chart.line.uptrend.xyaxis") }
                NavigationLink {
                    if example { FinanceExampleAtlas().navigationTitle("Example portfolio").navigationBarTitleDisplayMode(.inline) }
                    else if portfolio.positions.isEmpty { ContentUnavailableView("No holdings yet", systemImage: "chart.pie", description: Text("Import a dated holdings CSV to explore your portfolio.")) }
                    else {
                        ScrollView { FinanceImportedAtlas(positions: portfolio.positions, lots: portfolio.lots).padding() }.navigationTitle("Portfolio")
                    }
                } label: { Label("Portfolio Atlas", systemImage: "chart.pie") }
            }
            if !example {
                Section("Import a CSV file") {
                    Picker("File contains", selection: $importKind) {
                        ForEach(Kind.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                    }
                    if importKind == .holdings {
                        Toggle("Set a date for undated holdings", isOn: $supplyDate)
                        if supplyDate { DatePicker("Statement date", selection: $statementDate, displayedComponents: .date) }
                    }
                    Button("Choose CSV…") { importing = true }.disabled(busy || pending != nil)
                    if busy { ProgressView("Reading file…") }
                    if let pending {
                        Text(pending.description)
                        ForEach(Array(pending.examples.enumerated()), id: \.offset) { _, row in Text(row).font(.footnote) }
                        Button("Import reviewed data") { apply(pending) }
                        Button("Cancel") { self.pending = nil }
                    }
                }
            }
            if let problem { Section { Text(problem) } }
        }
        .navigationTitle("Finance")
        .onAppear { load() }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.commaSeparatedText, .plainText]) { result in
            do { let url = try result.get(); read(url, kind: importKind) }
            catch { if (error as NSError).code != NSUserCancelledError { problem = error.localizedDescription } }
        }
        .fileExporter(isPresented: $exporting, document: exportFile, contentType: .commaSeparatedText, defaultFilename: filename) { result in
            if case .failure(let error) = result { problem = error.localizedDescription }
        }
    }

    private func export(_ csv: String, _ name: String) {
        filename = name
        exportFile = CSVExport(csv)
        exporting = true
    }

    private func load() {
        do {
            statement = try FinanceLocalStore.spendingStatement()
            portfolio = try FinanceLocalStore.portfolio()
            problem = nil
        } catch { problem = error.localizedDescription }
    }

    private func read(_ url: URL, kind: Kind) {
        busy = true
        problem = nil
        let asOf = supplyDate ? statementDate.formatted(Date.ISO8601FormatStyle(timeZone: .current).year().month().day().dateSeparator(.dash)) : nil
        Task {
            defer { busy = false }
            do {
                pending = try await Task.detached(priority: .userInitiated) {
                    let access = url.startAccessingSecurityScopedResource()
                    defer { if access { url.stopAccessingSecurityScopedResource() } }
                    let file = try FileHandle(forReadingFrom: url)
                    defer { try? file.close() }
                    let bytes = try file.read(upToCount: 2_000_001) ?? Data()
                    switch kind {
                    case .statement: return Preview.statement(try Statement(csv: bytes))
                    case .balance: return Preview.balances(try FinanceBalance.read(bytes))
                    case .holdings: return Preview.positions(try FinancePosition.read(bytes, asOf: asOf))
                    case .lots: return Preview.lots(try FinanceLot.read(bytes))
                    }
                }.value
            } catch { problem = error.localizedDescription }
        }
    }

    private func apply(_ item: Preview) {
        do {
            if case .statement(let new) = item { try FinanceLocalStore.save(new) }
            else {
                var merged = try FinanceLocalStore.portfolio()
                switch item {
                case .balances(let rows): merged.importBalances(rows)
                case .positions(let rows): merged.importPositions(rows)
                case .lots(let rows): merged.importLots(rows)
                case .statement: break
                }
                try FinanceLocalStore.save(merged)
            }
            pending = nil
            load()
        } catch { problem = error.localizedDescription }
    }
}
