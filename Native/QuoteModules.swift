import AppKit
import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

@MainActor
final class QuoteModules: ObservableObject {
    private struct Configuration: Codable {
        var builtInEnabled = true
        var installed: [QuoteModuleDefinition] = []
    }

    private static let installLimit = 16
    private static let storageLimit = 8 * 1024 * 1024
    private let storage = URL.applicationSupportDirectory.appendingPathComponent("Sakina", isDirectory: true)
        .appendingPathComponent("quote-modules.json", isDirectory: false)
    @Published private var configuration = Configuration()
    @Published private(set) var pending: QuoteModuleDefinition?
    @Published private(set) var issue: String?
    private(set) var canChange = true

    var builtInEnabled: Bool { configuration.builtInEnabled }
    var installed: [QuoteModuleDefinition] { [.builtIn] + configuration.installed }
    var enabled: [QuoteModuleDefinition] { builtInEnabled ? installed : configuration.installed }

    init() {
        do {
            let handle = try FileHandle(forReadingFrom: storage)
            defer { try? handle.close() }
            let data = try handle.read(upToCount: Self.storageLimit + 1) ?? Data()
            guard data.count <= Self.storageLimit else { throw CocoaError(.fileReadCorruptFile) }
            let restored = try JSONDecoder().decode(Configuration.self, from: data)
            let ids = restored.installed.map(\.id)
            guard ids.count <= Self.installLimit, Set(ids).count == ids.count,
                  !restored.installed.contains(where: \.hasReservedID) else { throw CocoaError(.fileReadCorruptFile) }
            configuration = restored
        } catch let error as CocoaError where error.code == .fileReadNoSuchFile || error.code == .fileNoSuchFile {
        } catch {
            canChange = false
            issue = "Sakina couldn’t read the saved quote modules. The built-in Quotes module is available."
        }
    }

    func choose() {
        guard canChange else { return }
        guard configuration.installed.count < Self.installLimit else {
            issue = "Remove a quote module before adding another. Sakina can store up to \(Self.installLimit) imported quote modules."
            return
        }
        let panel = NSOpenPanel()
        #if SAKINA_UI_TESTING
        if let directory = ProcessInfo.processInfo.environment["SAKINA_IMPORT_DIRECTORY"] {
            panel.directoryURL = URL(fileURLWithPath: directory, isDirectory: true)
        }
        #endif
        panel.allowedContentTypes = [.json]
        panel.prompt = "Preview Module"
        panel.message = "Choose a JSON quote module to review."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        do {
            let definition = try QuoteModuleDefinition.read(at: url)
            guard !installed.contains(where: { $0.id == definition.id }) else {
                issue = "A quote module with this ID is already installed."
                return
            }
            pending = definition
            issue = nil
        } catch { issue = error.localizedDescription }
    }

    func cancelImport() {
        pending = nil
        issue = nil
    }

    func add() {
        guard let pending else { return }
        var updated = configuration
        updated.installed.append(pending)
        QuoteModuleState.removeSavedPreferences(for: pending.id)
        if save(updated) { self.pending = nil }
    }

    func toggleBuiltIn() {
        var updated = configuration
        updated.builtInEnabled.toggle()
        _ = save(updated)
    }

    func remove(_ id: String) {
        guard configuration.installed.contains(where: { $0.id == id }) else { return }
        var updated = configuration
        updated.installed.removeAll { $0.id == id }
        if save(updated) { QuoteModuleState.removeSavedPreferences(for: id) }
    }

    private func save(_ updated: Configuration) -> Bool {
        guard canChange else { return false }
        do {
            let data = try JSONEncoder().encode(updated)
            guard data.count <= Self.storageLimit else { throw CocoaError(.fileWriteOutOfSpace) }
            try FileManager.default.createDirectory(at: storage.deletingLastPathComponent(), withIntermediateDirectories: true)
            try data.write(to: storage, options: .atomic)
            configuration = updated
            issue = nil
            return true
        } catch {
            issue = "Sakina couldn’t save the quote modules on this Mac."
            return false
        }
    }
}

struct QuoteModulesView: View {
    @ObservedObject var store: QuoteModules
    @State private var removal: QuoteModuleDefinition?
    @State private var confirmingRemoval = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Quote modules").font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
            if let pending = store.pending {
                Text("Review Quote Module").font(.headline).accessibilityAddTraits(.isHeader)
                Text(verbatim: pending.name).font(.headline)
                Text(verbatim: pending.id).font(.caption.monospaced()).foregroundStyle(.secondary)
                Text("\(pending.presets.count) \(pending.presets.count == 1 ? "preset" : "presets") · \(pending.usesReadingPage ? "Reading page" : "Landscape")")
                    .font(.callout).foregroundStyle(.secondary)
                if let quote = pending.presets.first {
                    Text(verbatim: "“\(quote.text)”").lineLimit(3)
                }
                HStack {
                    Button("Add Module", action: store.add).buttonStyle(.borderedProminent)
                    Button("Cancel", action: store.cancelImport)
                }
            } else {
                Button("Import Quote Module…", systemImage: "plus", action: store.choose).disabled(!store.canChange)
            }
            if let issue = store.issue { Text(issue).font(.callout).foregroundStyle(.secondary) }
            ForEach(store.installed) { definition in
                let item = Catalog.quoteModule(definition)
                Divider()
                HStack(alignment: .top, spacing: 16) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: item.name).font(.headline)
                        Text(item.detail).font(.callout).foregroundStyle(.secondary)
                    }
                    Spacer()
                    if definition.isBuiltIn {
                        Button(store.builtInEnabled ? "Disable Quotes" : "Enable Quotes", action: store.toggleBuiltIn)
                    } else {
                        Button("Remove…") {
                            removal = definition
                            confirmingRemoval = true
                        }.accessibilityLabel("Remove \(item.name)…")
                    }
                }.disabled(!store.canChange)
            }
        }
        .confirmationDialog("Remove Quote Module?", isPresented: $confirmingRemoval, presenting: removal) { definition in
            Button("Remove Module", role: .destructive) { store.remove(definition.id) }
        } message: { definition in
            Text("\(definition.name) and its settings will be removed from Sakina. Your original files stay on this Mac.")
        }
    }
}
