#if os(macOS)
import AppKit
#endif
import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

enum FinanceLocalStore {
    static let directory = URL.applicationSupportDirectory.appendingPathComponent("Sakina", isDirectory: true)
    static let statementFile = directory.appendingPathComponent("statement.json")
    private static let portfolioFile = directory.appendingPathComponent("portfolio.json")

    static var hasImports: Bool {
        [statementFile, portfolioFile].contains { FileManager.default.fileExists(atPath: $0.path) }
    }

    static var coachImportScope: String? {
        let versions = [statementFile, portfolioFile].compactMap { file -> String? in
            guard let info = try? FileManager.default.attributesOfItem(atPath: file.path),
                  let modified = info[.modificationDate] as? Date else { return nil }
            return file.lastPathComponent + ":" + String(modified.timeIntervalSince1970)
        }
        return versions.isEmpty ? nil : versions.joined(separator: "|")
    }

    static func spendingStatement() throws -> Statement? {
        guard FileManager.default.fileExists(atPath: statementFile.path) else { return nil }
        return try JSONDecoder().decode(Statement.self, from: Data(contentsOf: statementFile))
    }
    static func portfolio() throws -> FinancePortfolio {
        guard FileManager.default.fileExists(atPath: portfolioFile.path) else { return FinancePortfolio() }
        return try JSONDecoder().decode(FinancePortfolio.self, from: Data(contentsOf: portfolioFile))
    }
    static func save(_ statement: Statement) throws { try write(statement, to: statementFile) }
    static func save(_ portfolio: FinancePortfolio) throws { try write(portfolio, to: portfolioFile) }
    private static func write(_ value: some Encodable, to url: URL) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        try JSONEncoder().encode(value).write(to: url, options: .atomic)
    }
}

#if os(macOS)
@MainActor enum FinanceFile {
    static func choose(prompt: String) -> URL? {
        let panel = NSOpenPanel()
        #if SAKINA_UI_TESTING
        if let directory = ProcessInfo.processInfo.environment["SAKINA_IMPORT_DIRECTORY"] {
            panel.directoryURL = URL(fileURLWithPath: directory, isDirectory: true)
        }
        #endif
        panel.allowedContentTypes = [.commaSeparatedText]
        panel.prompt = prompt
        return panel.runModal() == .OK ? panel.url : nil
    }

    nonisolated static func read(_ url: URL) throws -> Data {
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        return try handle.read(upToCount: 2_000_001) ?? Data()
    }

    static func export(_ csv: String, filename: String) throws {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.commaSeparatedText]
        panel.nameFieldStringValue = filename
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        try Data(csv.utf8).write(to: url, options: .atomic)
    }
}

struct FinanceStatementView: View {
    let statement: Statement?
    let changed: (Statement?) -> Void
    @State private var pending: Statement?
    @State private var problem: String?
    @State private var busy = false

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text(pending != nil ? "Review your statement" : "Bank statement").font(.headline)
            if let pending {
                Text("\(pending.rows.count) \(pending.rows.count == 1 ? "transaction" : "transactions") · USD · \(pending.spent.formatted(.currency(code: "USD"))) out · \(pending.received.formatted(.currency(code: "USD"))) in")
                ForEach(Array(pending.rows.prefix(5).enumerated()), id: \.offset) { _, row in
                    LabeledContent(row.date + " · " + row.description, value: row.amount.formatted(.currency(code: "USD")))
                }
                Text("Import saves this statement on this Mac and replaces the previous bank statement.").font(.caption)
                HStack {
                    Button("Import statement") {
                        do { try FinanceLocalStore.save(pending); changed(pending); self.pending = nil; problem = nil }
                        catch { problem = error.localizedDescription }
                    }.buttonStyle(.borderedProminent)
                    Button("Cancel") { self.pending = nil }
                }
            } else {
                Text("Choose a USD CSV with Date, Description and signed Amount. Category, Account and Type are optional.").font(.callout).foregroundStyle(.secondary)
                HStack {
                    Button(busy ? "Reading…" : "Choose statement CSV…", action: choose).disabled(busy)
                    if statement != nil {
                        Button("Remove from Sakina") {
                            do { try FileManager.default.removeItem(at: FinanceLocalStore.statementFile); changed(nil); problem = nil }
                            catch { problem = error.localizedDescription }
                        }
                    }
                }
            }
            if let problem { Text(problem).font(.callout).foregroundStyle(.secondary) }
        }
    }

    private func choose() {
        guard let url = FinanceFile.choose(prompt: "Preview statement") else { return }
        busy = true; problem = nil
        Task {
            defer { busy = false }
            do { pending = try await Task.detached(priority: .userInitiated) { try Statement(csv: FinanceFile.read(url)) }.value }
            catch { problem = error.localizedDescription }
        }
    }
}
#endif
