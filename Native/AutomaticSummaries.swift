import SakinaCore
import SwiftUI

@MainActor
struct AutomaticSummaries: ViewModifier {
    @ObservedObject var model: AppModel
    @ObservedObject var qwen: QwenModel
    @ObservedObject var gemma: QwenModel
    @EnvironmentObject private var google: GoogleConnection
    @EnvironmentObject private var apple: AppleAgenda
    @EnvironmentObject private var tiller: TillerConnection
    @EnvironmentObject private var summaries: ConnectionSummaryStore

    func body(content: Content) -> some View {
        content
            .onChange(of: model.snapshot?.tasks, initial: true) { _, _ in tasks() }
            .onChange(of: apple.refreshed, initial: true) { _, _ in calendar() }
            .onChange(of: google.fetched, initial: true) { _, _ in googleItems() }
            .onChange(of: google.accountRevision) { _, _ in
                tiller.cancel()
                for source in GoogleSource.allCases where source != .tiller { summaries.clear(source: source.rawValue) }
                googleItems()
            }
            .onChange(of: tiller.workbook?.updated, initial: true) { _, _ in workbook() }
            .onChange(of: model.automaticMode) { _, _ in refreshModel() }
            .onChange(of: model.inferenceRevision) { _, _ in refreshModel() }
            .onChange(of: qwen.state == .ready && qwen.unavailableReason == nil) { _, _ in
                if model.automaticMode == .qwen { refreshModel() }
            }
            .onChange(of: gemma.state == .ready && gemma.unavailableReason == nil) { _, _ in
                if model.automaticMode == .gemma { refreshModel() }
            }
    }

    private func refreshModel() {
        for (source, entry) in summaries.entries {
            update(source, entry.facts)
        }
    }
    private func update(_ source: String, _ facts: String?) {
        summaries.update(source: source, facts: facts, model: model)
    }
    private func tasks() {
        guard model.vaultName != nil, let list = model.snapshot?.tasks, !list.isEmpty else {
            update("tasks", nil)
            return
        }
        if let task = list.last(where: { !$0.completed }) {
            update("tasks", "One open task in Sakina Tasks: " + task.title.prefix(120))
        } else {
            update("tasks", "All \(list.count) tasks in Sakina Tasks are complete.")
        }
    }
    private func calendar() {
        guard let refreshed = apple.refreshed,
              let event = apple.nextTimedEvent(at: refreshed) ?? apple.entries.first(where: { $0.start == nil })
        else { update("apple-calendar", nil); return }
        let date = refreshed.formatted(date: .abbreviated, time: .omitted)
        update("apple-calendar", "Apple Calendar · \(date) · \(event.time) · " + event.title.prefix(120))
    }
    private func googleItems() {
        for source in GoogleSource.allCases where source != .tiller {
            guard google.connected.contains(source), let fetched = google.fetched[source], let rows = google.rows[source],
                  let first = rows.first(where: { row in
                      source != .drive || row.title.range(of: #"^[0-9a-fA-F-]{24,}(\..*)?$"#, options: .regularExpression) == nil
                  }) else { update(source.rawValue, nil); continue }
            let facts: String
            switch source {
            case .gmail: facts = rows.prefix(3).map { String($0.title.prefix(100)) }.joined(separator: "\n")
            case .fitbit: facts = fetched.formatted(date: .abbreviated, time: .omitted) + " · " + first.title + " steps"
            case .drive: facts = "File name: " + first.title.prefix(100) + "\nLast modified: " + first.detail.prefix(65)
            case .calendar: facts = String(first.title.prefix(100)) + " · " + first.detail.prefix(65)
            case .tiller: continue
            }
            update(source.rawValue, source.name + "\n" + facts)
        }
    }
    private func workbook() {
        guard let saved = tiller.workbook else { update("tiller", nil); return }
        let data = saved.snapshot
        let spending = data.transactions.map { FinanceTransaction(date: $0.date, description: $0.description, amount: $0.amount, category: $0.category, account: $0.account, type: $0.type) }
        let facts: String?
        if let month = FinanceMonth.history(spending).last {
            facts = month.recordedCashFlow
        } else {
            var balances = [String: Decimal]()
            for row in data.balances { balances[row.accountID] = row.balance }
            facts = data.balances.last.map { row in
                "The latest recorded balances through \(row.date) total \(balances.values.reduce(0, +).formatted(.currency(code: "USD")))."
            }
        }
        update("tiller", facts)
    }
}

extension FinanceMonth {
    var recordedCashFlow: String {
        let net = (income - expense).formatted(.currency(code: "USD"))
        return "In the imported transactions for \(id), income minus spending was \(net)."
    }
}
