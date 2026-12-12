#if os(macOS)
import AppKit
#endif
import Charts
import SakinaCore
import SwiftUI
import WebKit

/// The same offline chart engine and fictional holdings used in the original Sakina dashboard.
struct FinanceExampleAtlas {
    func makeWebView() -> WKWebView {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        let view = WKWebView(frame: .zero, configuration: config)
        if let url = Bundle.main.url(forResource: "FinanceAtlas", withExtension: "html") {
            view.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
        }
        return view
    }
}
#if os(macOS)
extension FinanceExampleAtlas: NSViewRepresentable {
    func makeNSView(context: Context) -> WKWebView { makeWebView() }
    func updateNSView(_ view: WKWebView, context: Context) {}
}
#else
extension FinanceExampleAtlas: UIViewRepresentable {
    func makeUIView(context: Context) -> WKWebView { makeWebView() }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
#endif

enum FinanceLens: String, CaseIterable, Identifiable {
    case history = "Over time", map = "Map", ledger = "Ledger"
    var id: Self { self }
}

struct AtlasBucket: Identifiable {
    var id: String { key ?? name }
    var key: String? = nil
    var signedValue: Decimal? = nil
    let name: String
    let value: Decimal
}

/// A treemap divides each rectangle by the sum of its contents, so area measures value.
struct AllocationTiles: View {
    let buckets: [AtlasBucket]
    let select: (AtlasBucket) -> Void

    private func layout(_ items: ArraySlice<AtlasBucket>, in frame: CGRect) -> [(AtlasBucket, CGRect)] {
        guard let first = items.first else { return [] }
        if items.count == 1 { return [(first, frame)] }
        let total = items.reduce(0.0) { $0 + NSDecimalNumber(decimal: $1.value).doubleValue }
        var prefix = 0.0, split = items.startIndex
        for i in items.indices.dropLast() {
            let next = prefix + NSDecimalNumber(decimal: items[i].value).doubleValue
            if i != items.startIndex && abs(total / 2 - prefix) <= abs(total / 2 - next) { break }
            prefix = next
            split = i + 1
        }
        let edge: CGRectEdge = frame.width >= frame.height ? .minXEdge : .minYEdge
        let side = edge == .minXEdge ? frame.width : frame.height
        let parts = frame.divided(atDistance: side * prefix / total, from: edge)
        return layout(items[..<split], in: parts.slice) + layout(items[split...], in: parts.remainder)
    }

    var body: some View {
        GeometryReader { geometry in
            let tiles = layout(buckets.filter { $0.value > 0 }[...], in: CGRect(origin: .zero, size: geometry.size))
            ZStack(alignment: .topLeading) {
                ForEach(Array(tiles.enumerated()), id: \.element.0.id) { index, tile in
                    let (item, frame) = tile
                    Button { select(item) } label: {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(item.name).font(.headline)
                            Text((item.signedValue ?? item.value).formatted(.currency(code: "USD"))).font(.caption.monospacedDigit())
                        }
                        .padding(6).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                        .background(Color.accentColor.opacity([0.18, 0.32, 0.23, 0.4][index % 4]))
                    }
                    .buttonStyle(.plain).accessibilityLabel("\(item.name), \((item.signedValue ?? item.value).formatted(.currency(code: "USD")))")
                    .frame(width: max(0, frame.width - 2), height: max(0, frame.height - 2))
                    .clipped().position(x: frame.midX, y: frame.midY)
                }
            }
        }.frame(height: 250)
    }
}

struct FinanceImportedAtlas: View {
    let positions: [FinancePosition]
    let lots: [FinanceLot]
    @State private var rank = "Dollars"
    @State private var account = ""
    @State private var lens = FinanceLens.history
    @State private var range = "All dates"
    @State private var chosenDay = ""
    @State private var path: [String] = []
    @State private var holding: String?
    @State private var sort = "Value"
    @State private var descending = true
    private var accounts: [String] { Set(positions.map(\.account)).sorted() }
    private var currentAccount: String { accounts.contains(account) ? account : accounts.first ?? "" }
    private var records: [FinancePosition] { positions.filter { $0.account == currentAccount } }
    private var days: [String] { Set(records.map(\.date)).sorted() }
    private var window: [String] {
        FinancePortfolio.snapshotWindow(days, months: ["1 month": 1, "3 months": 3, "1 year": 12][range])
    }
    private var day: String { window.contains(chosenDay) ? chosenDay : window.last ?? "" }
    private func scoped(_ rows: [FinancePosition]) -> [FinancePosition] {
        rows.filter { row in (path.isEmpty || row.group == path[0]) && (path.count < 2 || row.assetClass == path[1]) }
    }
    private var latest: [FinancePosition] { scoped(records.filter { $0.date == day }) }
    private func buckets(_ rows: [FinancePosition]) -> [AtlasBucket] {
        let grouped = Dictionary(grouping: rows) { row in path.isEmpty ? row.group : path.count == 1 ? row.assetClass : row.symbol }
        return grouped.map { key, rows in
            AtlasBucket(name: key, value: rows.reduce(0) { $0 + $1.value })
        }.sorted { $0.value == $1.value ? $0.name < $1.name : $0.value > $1.value }
    }
    private func open(_ bucket: AtlasBucket) {
        if path.count < 2 { path.append(bucket.name); holding = nil } else { holding = bucket.name }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Picker("Account", selection: Binding(get: { currentAccount }, set: { account = $0; path = []; holding = nil; chosenDay = "" })) {
                    ForEach(accounts, id: \.self) { Text($0).tag($0) }
                }
                Picker("Range", selection: $range) {
                    ForEach(["1 month", "3 months", "1 year", "All dates"], id: \.self) { Text($0) }
                }
            }
            Picker("Portfolio view", selection: $lens) {
                ForEach(FinanceLens.allCases) { Text($0.rawValue).tag($0) }
            }.pickerStyle(.segmented)
            HStack {
                Button("All holdings") { path = []; holding = nil }.disabled(path.isEmpty && holding == nil)
                ForEach(Array(path.enumerated()), id: \.offset) { index, part in
                    Image(systemName: "chevron.right").font(.caption)
                    Button(part) { path = Array(path.prefix(index + 1)); holding = nil }
                }
            }.buttonStyle(.borderless)
            if let first = window.first, let last = window.last {
                Text(first == last ? "One recorded snapshot · \(last)" : "\(window.count) recorded snapshots · \(first) to \(last)").foregroundStyle(.secondary)
            }
            if lens == .history {
                history
            } else {
                if window.count > 1 {
                    HStack {
                        Text("As of")
                        Slider(value: Binding(get: { Double(window.firstIndex(of: day) ?? 0) }, set: { chosenDay = window[Int($0.rounded())] }),
                               in: 0...Double(window.count - 1), step: 1).accessibilityLabel("Snapshot date")
                        Text(day).monospacedDigit()
                    }
                }
                if lens == .map {
                    Text("Area shows market value · \(day)").font(.caption)
                    AllocationTiles(buckets: buckets(latest), select: open)
                    ForEach(buckets(latest)) { bucket in
                        Button { open(bucket) } label: { LabeledContent(bucket.name, value: bucket.value.formatted(.currency(code: "USD"))) }.buttonStyle(.borderless)
                    }
                } else { ledger }
            }
            if let holding, let selected = latest.first(where: { $0.symbol == holding }) {
                GroupBox("Holding details") {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(selected.name).font(.headline)
                        Text("\(selected.account) · \(selected.group) › \(selected.assetClass) · \(selected.date)").foregroundStyle(.secondary)
                        LabeledContent("Market value", value: selected.value.formatted(.currency(code: "USD")))
                        if let quantity = selected.quantity { LabeledContent("Shares", value: quantity.formatted()) }
                        if let basis = selected.basis {
                            LabeledContent("Cost basis", value: basis.formatted(.currency(code: "USD")))
                            LabeledContent("Unrealized gain / loss", value: (selected.value - basis).formatted(.currency(code: "USD")))
                        } else { Text("Cost basis unavailable in this snapshot.").foregroundStyle(.secondary) }
                        let reportedLots = lots.filter { $0.date == selected.date && $0.account == selected.account && $0.symbol == selected.symbol }.sorted { $0.acquired < $1.acquired }
                        if !reportedLots.isEmpty {
                            Text("Open lots").font(.headline)
                            ForEach(Array(reportedLots.enumerated()), id: \.offset) { _, lot in
                                LabeledContent("Acquired " + lot.acquired + " · " + lot.quantity.formatted() + " shares", value: lot.basis.formatted(.currency(code: "USD")) + " basis")
                            }
                        }
                        if let first = window.first, first < day, let start = records.first(where: { $0.date == first && $0.symbol == selected.symbol }) {
                            let change = selected.value - start.value
                            LabeledContent("Value change since \(first)", value: change.formatted(.currency(code: "USD")))
                            if let before = start.netFlows, let after = selected.netFlows {
                                LabeledContent("Net money moved", value: (after - before).formatted(.currency(code: "USD")))
                                LabeledContent("Market movement", value: (change - (after - before)).formatted(.currency(code: "USD")))
                            } else { Text("Market movement needs cumulative net flows in both snapshots.").font(.caption) }
                        }
                    }.frame(maxWidth: .infinity, alignment: .leading).padding(6)
                }
            }
        }
    }

    private struct Point: Identifiable {
        let date, series: String
        let value: Double
        var id: [String] { [date, series] }
    }
    @ViewBuilder private var history: some View {
        if window.count < 2 {
            Text("Import a second dated snapshot for this account to see its history. Map and Ledger show the recorded holdings.").foregroundStyle(.secondary)
        } else {
            let snapshots = Dictionary(grouping: scoped(records), by: \.date)
            let points = window.flatMap { date in buckets(snapshots[date] ?? []).map {
                Point(date: date, series: $0.name, value: NSDecimalNumber(decimal: $0.value).doubleValue)
            }}
            Chart(points) { point in
                BarMark(x: .value("Snapshot", point.date), y: .value("Value", point.value))
                    .foregroundStyle(by: .value("Allocation", point.series))
            }.chartYAxisLabel("Market value (USD)").frame(height: 230)
            rankings
            Text("Each bar is a recorded snapshot. Value change includes deposits, withdrawals and market movement.").font(.caption).foregroundStyle(.secondary)
        }
        ForEach(buckets(scoped(records.filter { $0.date == window.last }))) { bucket in
            Button { open(bucket); chosenDay = window.last ?? "" } label: { LabeledContent(bucket.name, value: bucket.value.formatted(.currency(code: "USD"))) }.buttonStyle(.borderless)
        }
    }

    private var rankings: some View {
        let scopedRows = scoped(records)
        let moves = FinanceHoldingMove.compare(start: scopedRows.filter { $0.date == window.first },
                                              end: scopedRows.filter { $0.date == window.last })
        func metric(_ move: FinanceHoldingMove) -> Decimal? {
            if rank == "Percent" { return move.changeFraction }
            if rank == "Market movement" { return move.market }
            return move.change
        }
        let ranked = moves.compactMap { move in metric(move).map { (move, $0) } }
            .sorted { abs($0.1) > abs($1.1) }
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Largest holding moves").font(.headline)
                Spacer()
                Picker("Rank by", selection: $rank) {
                    ForEach(["Dollars", "Percent", "Market movement"], id: \.self) { Text($0) }
                }.fixedSize()
            }
            Text(rank == "Market movement" ? "Change after net flows, for holdings reporting flows on both dates." : "Change in position value, including flows, for holdings recorded on both dates.").font(.caption).foregroundStyle(.secondary)
            if ranked.isEmpty { Text("No comparable records in this window.").font(.caption) }
            ForEach(Array(ranked.prefix(10)), id: \.0.id) { entry in
                Button {
                    holding = entry.0.id
                    chosenDay = window.last ?? ""
                } label: {
                    LabeledContent(entry.0.name, value: rank == "Percent" ? entry.1.formatted(.percent.precision(.fractionLength(1))) : entry.1.formatted(.currency(code: "USD")))
                }.buttonStyle(.borderless)
            }
        }
    }

    private var ledger: some View {
        let rows = latest.sorted { a, b in
            if sort == "Value", a.value != b.value { return descending ? a.value > b.value : a.value < b.value }
            if sort == "Basis", a.basis != b.basis {
                guard let lhs = a.basis else { return false }
                guard let rhs = b.basis else { return true }
                return descending ? lhs > rhs : lhs < rhs
            }
            return descending && sort == "Holding" ? a.symbol > b.symbol : a.symbol < b.symbol
        }
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Picker("Sort by", selection: $sort) { ForEach(["Value", "Basis", "Holding"], id: \.self) { Text($0) } }
                Button(descending ? "Descending" : "Ascending") { descending.toggle() }
            }
            ForEach(rows, id: \.symbol) { row in
                Button { holding = row.symbol } label: {
                    HStack { VStack(alignment: .leading) { Text(row.name); Text("\(row.symbol) · \(row.assetClass)").font(.caption).foregroundStyle(.secondary) }; Spacer(); Text(row.value.formatted(.currency(code: "USD"))).monospacedDigit() }
                }.buttonStyle(.plain)
                Divider()
            }
        }
    }
}
