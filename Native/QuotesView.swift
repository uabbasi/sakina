import AppKit
import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

@MainActor
struct QuotesView: View {
    @ObservedObject var model: AppModel
    @Environment(\.colorScheme) private var colorScheme
    @StateObject private var library: QuoteModuleState
    @State private var copied = false
    @State private var showingLibrary = false
    private let module: QuoteModuleDefinition

    init(model: AppModel, module: QuoteModuleDefinition) {
        self.model = model
        self.module = module
        _library = StateObject(wrappedValue: QuoteModuleState(moduleID: module.id, model: model))
    }

    var body: some View {
        if showingLibrary {
            ScrollView { quoteLibrary.frame(maxWidth: 640).frame(maxWidth: .infinity) }
        } else {
        TimelineView(.everyMinute) { timeline in
            let day = Calendar.current.ordinality(of: .day, in: .era, for: timeline.date) ?? 0
            let request = library.request(for: day)
            let selected = library.dailyQuote?.request == request ? library.dailyQuote?.reading : nil
            let preset = preset(for: selected, day: day)
            let personal = collectionReading(from: selected)
            let quote = personal?.text ?? preset.text
            let credits = [preset.attribution, preset.work].compactMap { $0 }
            let attribution = personal == nil ? (credits.isEmpty ? nil : credits.joined(separator: ", ")) : personal?.attribution
            let loading = library.quoteMode != .presets && selected == nil

            GeometryReader { geo in
                ZStack {
                    background(preset: preset, size: geo.size)
                    VStack(spacing: 12) {
                        HStack {
                            Text("Quote of the day")
                                .font(.title3.weight(.semibold)).accessibilityAddTraits(.isHeader)
                                .accessibilityIdentifier(module.usesReadingPage ? "quotes.readingPage" : "quotes.heading")
                            Spacer()
                            Button("Quote Library…", systemImage: "books.vertical") {
                                showingLibrary = true
                            }
                            .buttonStyle(.borderless)
                            .accessibilityIdentifier("quotes.library")
                            Button(copied ? "Copied" : "Copy quote", systemImage: copied ? "checkmark" : "doc.on.doc") {
                                let board = NSPasteboard.general
                                board.clearContents()
                                let credit = attribution.map { " — " + $0 } ?? ""
                                copied = board.setString("“\(quote)”" + credit, forType: .string)
                            }
                            .buttonStyle(.borderless)
                            .disabled(loading)
                        }
                        if loading {
                            ProgressView("Finding today's quote…").frame(maxWidth: .infinity, maxHeight: .infinity)
                        } else {
                            GeometryReader { space in
                                ScrollView {
                                    VStack(alignment: module.usesReadingPage ? .leading : .center, spacing: 19) {
                                        Text(verbatim: "“\(quote)”")
                                            .font(.system(size: min(50, max(27, geo.size.width * 0.052)), weight: .regular, design: .serif))
                                            .multilineTextAlignment(module.usesReadingPage ? .leading : .center)
                                            .textSelection(.enabled)
                                            .accessibilityIdentifier("quotes.text")
                                        source(personal, preset: preset, credits: credits)
                                    }
                                    .frame(maxWidth: module.usesReadingPage ? 590 : 650,
                                           alignment: module.usesReadingPage ? .leading : .center)
                                    .frame(maxWidth: .infinity, minHeight: space.size.height)
                                    .shadow(color: module.usesReadingPage ? .clear : .black.opacity(0.45), radius: 6, y: 1)
                                }
                            }
                            if let issue = library.quoteIssue {
                                Text(issue + (personal == nil ? " Showing this module’s presets." : ""))
                                    .font(.caption).multilineTextAlignment(.center)
                                    .accessibilityIdentifier("quotes.status")
                            }
                        }
                    }
                    .foregroundStyle(module.usesReadingPage ? Color.primary : .white)
                    .padding(geo.size.width < 550 ? 24 : 38)
                }
            }
            .task(id: request) {
                await library.loadDailyQuote(request, presetCount: module.presets.count)
            }
            .onChange(of: quote) { _, _ in copied = false }
        }
        }
    }

    @ViewBuilder private func background(preset: QuoteModuleDefinition.Preset, size: CGSize) -> some View {
        if module.usesReadingPage {
            (colorScheme == .dark
                ? Color(red: 0.12, green: 0.11, blue: 0.10)
                : Color(red: 0.97, green: 0.95, blue: 0.92))
                .accessibilityHidden(true)
        } else {
            Image(preset.landscape ?? "Moonlake")
                .resizable().scaledToFill()
                .frame(width: size.width, height: size.height)
                .clipped().accessibilityHidden(true)
            LinearGradient(colors: [.black.opacity(0.24), .black.opacity(0.40), .black.opacity(0.72)],
                           startPoint: .top, endPoint: .bottom)
                .accessibilityHidden(true)
        }
    }

    private func preset(for selected: DailyQuote?, day: Int) -> QuoteModuleDefinition.Preset {
        if case .preset(let index) = selected { return module.presets[index] }
        return module.presets[day % module.presets.count]
    }

    private func collectionReading(from selected: DailyQuote?) -> VaultQuote? {
        if case .collection(let quote) = selected { return quote }
        return nil
    }

    private var quoteLibrary: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Quote Library").font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
            Picker("Daily quotes", selection: Binding(get: { library.quoteMode }, set: { library.setQuoteMode($0) })) {
                ForEach(QuoteMode.allCases, id: \.self) { mode in Text(mode.title).tag(mode) }
            }
            .pickerStyle(.radioGroup)
            .disabled(library.choosingQuoteFile)

            VStack(alignment: .leading, spacing: 8) {
                Text(library.quoteCollectionName ?? "No collection selected")
                    .foregroundStyle(.secondary)
                HStack {
                    Button("Choose Markdown File…") { library.chooseQuoteCollection() }
                        .accessibilityIdentifier("quotes.chooseFile")
                    if model.vaultName != nil {
                        Button("Use Vault Collection") { library.useVaultQuoteCollection() }
                            .accessibilityIdentifier("quotes.useVault")
                            .help("Use a quote note such as Final Quotes.md in your connected vault.")
                    }
                }
                .disabled(library.choosingQuoteFile)
                if library.quoteCollectionName != nil {
                    Button("Disconnect collection") { library.disconnectCollection() }
                        .buttonStyle(.link)
                        .disabled(library.choosingQuoteFile)
                }
                if library.choosingQuoteFile {
                    ProgressView("Reading quote file…").controlSize(.small)
                }
                if let issue = library.quoteFileIssue ?? library.quoteIssue {
                    Text(issue).foregroundStyle(.secondary)
                }
            }

            Divider()
            VStack(alignment: .leading, spacing: 8) {
                Text("Markdown format").font(.headline).accessibilityAddTraits(.isHeader)
                Text("Start each quote line with a greater-than sign and a space. You can add the author on a final quote line after an em dash. Leave a blank line between quotes.")
                    .fixedSize(horizontal: false, vertical: true)
                Text(verbatim: """
                    > Leave room for a good surprise.
                    > — Field notes

                    > Take the longer way home.
                    """)
                    .font(.system(.callout, design: .monospaced))
                    .textSelection(.enabled)
            }

            HStack {
                Spacer()
                Button("Done") { showingLibrary = false }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(24)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private func source(_ quote: VaultQuote?, preset: QuoteModuleDefinition.Preset, credits: [String]) -> some View {
        Text(quote != nil ? "From your Markdown collection" :
             (module.isBuiltIn ? "From Sakina’s collection · 50 readings" : "From " + module.name))
            .font(.caption.weight(.medium)).accessibilityIdentifier("quotes.origin")
        if let quote {
            if let attribution = quote.attribution {
                Text(verbatim: attribution).font(.callout).multilineTextAlignment(.center)
            }
            Button {
                library.openDailyQuoteSource(quote)
            } label: {
                Label(quote.source.deletingPathExtension().lastPathComponent, systemImage: "arrow.up.right")
            }
            .buttonStyle(.borderless)
            .accessibilityIdentifier("quotes.source")
            .help("Open quote note")
        } else if let url = preset.source {
            Link(destination: url) {
                HStack(spacing: 5) {
                    Text(credits.isEmpty ? "Read source" : credits.joined(separator: " · "))
                    Image(systemName: "arrow.up.right").font(.caption)
                }
            }
            .help("Read the source")
        } else if !credits.isEmpty {
            Text(verbatim: credits.joined(separator: " · ")).font(.callout).multilineTextAlignment(.center)
        }
    }
}

enum QuoteMode: String, CaseIterable, Codable {
    case presets, collection, mixed

    var title: String {
        switch self {
        case .presets: "Presets"
        case .collection: "My collection"
        case .mixed: "Mix both"
        }
    }
}

@MainActor
final class QuoteModuleState: ObservableObject {
    struct ReadingRequest: Equatable {
        let day: Int
        let revision: Int
        let vault: String?
    }

    @Published private(set) var dailyQuote: (request: ReadingRequest, reading: DailyQuote)?
    private var quoteRevision = 0
    @Published private(set) var quoteIssue: String?
    @Published private(set) var quoteFileIssue: String?
    @Published private(set) var choosingQuoteFile = false
    @Published private var quoteSettings = QuoteSettings()

    private static var generations: [String: Int] = [:]

    private let defaults = UserDefaults.standard
    private let moduleID: String
    private let model: AppModel
    private let generation: Int

    init(moduleID: String, model: AppModel) {
        self.moduleID = moduleID
        self.model = model
        generation = Self.generations[moduleID, default: 0]
        if let data = defaults.data(forKey: Self.settingsKey(moduleID)),
           let settings = try? JSONDecoder().decode(QuoteSettings.self, from: data) {
            quoteSettings = settings
        }
    }

    private static func settingsKey(_ id: String) -> String { "quoteSettings." + id }
    private static func selectionKey(_ id: String) -> String { "dailyQuoteSelection." + id }

    static func removeSavedPreferences(for id: String) {
        generations[id, default: 0] += 1
        UserDefaults.standard.removeObject(forKey: settingsKey(id))
        UserDefaults.standard.removeObject(forKey: selectionKey(id))
    }

    static func forgetVaultSelections() {
        let defaults = UserDefaults.standard
        for (key, value) in defaults.dictionaryRepresentation() where key.hasPrefix("dailyQuoteSelection.") {
            guard let data = value as? Data,
                  let saved = try? JSONDecoder().decode(QuoteSelection.self, from: data),
                  let source = saved.source else { continue }
            if source == "vault" || source.hasPrefix("/") { defaults.removeObject(forKey: key) }
        }
    }

    private var isInstalled: Bool { Self.generations[moduleID, default: 0] == generation }

    private enum QuoteSource: Codable {
        case vault
        case file(id: UUID, name: String, bookmark: Data)
    }

    private struct QuoteSettings: Codable {
        var mode: QuoteMode = .presets
        var source: QuoteSource?
    }

    private struct QuoteSelection: Codable {
        let mode: QuoteMode
        let source: String?
        let day: Int
        let pointer: DailyQuote.Pointer
    }

    var quoteMode: QuoteMode { quoteSettings.mode }

    var quoteCollectionName: String? {
        switch quoteSettings.source {
        case .file(_, let name, _): name
        case .vault: "Vault quote collection"
        case nil: nil
        }
    }

    func setQuoteMode(_ mode: QuoteMode) {
        guard mode != quoteMode else { return }
        saveQuoteSettings(QuoteSettings(mode: mode, source: quoteSettings.source))
    }

    func useVaultQuoteCollection() {
        guard model.vaultLocation != nil else { return }
        useQuoteCollection(.vault)
    }

    func disconnectCollection() {
        quoteFileIssue = nil
        defaults.removeObject(forKey: Self.selectionKey(moduleID))
        saveQuoteSettings(QuoteSettings())
    }

    func chooseQuoteCollection() {
        guard !choosingQuoteFile else { return }
        let panel = NSOpenPanel()
        panel.directoryURL = model.vaultLocation.map { URL(fileURLWithPath: $0, isDirectory: true) }
        #if SAKINA_UI_TESTING
        if let directory = ProcessInfo.processInfo.environment["SAKINA_QUOTE_DIRECTORY"] {
            panel.directoryURL = URL(fileURLWithPath: directory, isDirectory: true)
        }
        #endif
        panel.allowedContentTypes = [UTType(filenameExtension: "md") ?? .plainText]
        panel.prompt = "Use Quote File"
        panel.message = "Choose a Markdown file containing your quotes."
        guard panel.runModal() == .OK, let url = panel.url else { return }
        quoteFileIssue = nil
        choosingQuoteFile = true
        Task {
            defer { choosingQuoteFile = false; url.stopAccessingSecurityScopedResource() }
            do {
                let bookmark = try await Task.detached(priority: .userInitiated) {
                    _ = try QuoteCollection.read(at: url)
                    return try Self.quoteBookmark(for: url)
                }.value
                useQuoteCollection(.file(id: UUID(), name: url.lastPathComponent, bookmark: bookmark))
            } catch {
                quoteFileIssue = (error as? QuoteCollection.ReadError)?.localizedDescription
                    ?? "Access to that quote file couldn’t be saved. Choose the file again."
            }
        }
    }

    private func useQuoteCollection(_ source: QuoteSource) {
        quoteFileIssue = nil
        saveQuoteSettings(QuoteSettings(mode: quoteMode == .presets ? .collection : quoteMode, source: source))
    }

    private func saveQuoteSettings(_ settings: QuoteSettings, reload: Bool = true) {
        guard isInstalled else { return }
        guard let data = try? JSONEncoder().encode(settings) else {
            quoteFileIssue = "The quote preferences couldn’t be saved."
            return
        }
        defaults.set(data, forKey: Self.settingsKey(moduleID))
        quoteSettings = settings
        if reload {
            dailyQuote = nil
            quoteIssue = nil
            quoteRevision += 1
        }
    }

    nonisolated private static func quoteBookmark(for url: URL) throws -> Data {
        try url.bookmarkData(options: [.withSecurityScope, .securityScopeAllowOnlyReadAccess],
                             includingResourceValuesForKeys: nil, relativeTo: nil)
    }

    nonisolated private static func withQuoteFile<T>(_ bookmark: Data, _ read: (URL, Bool) throws -> T) throws -> T {
        var stale = false
        guard let url = try? URL(resolvingBookmarkData: bookmark, options: [.withSecurityScope, .withoutUI],
                                 relativeTo: nil, bookmarkDataIsStale: &stale),
              url.startAccessingSecurityScopedResource() else { throw CocoaError(.fileReadNoPermission) }
        defer { url.stopAccessingSecurityScopedResource() }
        return try read(url, stale)
    }

    func request(for day: Int) -> ReadingRequest {
        let vault: String?
        if case .vault = quoteSettings.source, quoteMode != .presets { vault = model.vaultLocation }
        else { vault = nil }
        return ReadingRequest(day: day, revision: quoteRevision, vault: vault)
    }

    func loadDailyQuote(_ request: ReadingRequest, presetCount: Int) async {
        guard dailyQuote?.request != request || quoteIssue != nil else { return }
        let day = request.day
        let settings = quoteSettings
        let sourceID: String?
        switch settings.source {
        case .file(let id, _, _): sourceID = id.uuidString
        case .vault: sourceID = request.vault == nil ? nil : "vault"
        case nil: sourceID = nil
        }
        let saved = defaults.data(forKey: Self.selectionKey(moduleID))
            .flatMap { try? JSONDecoder().decode(QuoteSelection.self, from: $0) }
        let selection = saved?.mode == settings.mode && saved?.source == sourceID && saved?.day == day ? saved?.pointer : nil
        var collection: [VaultQuote] = []
        var issue: String?
        var renewed: QuoteSource?
        if settings.mode != .presets {
            switch settings.source {
            case .file(let id, let name, let bookmark):
                do {
                    let loaded = try await Task.detached(priority: .utility) {
                        try Self.withQuoteFile(bookmark) { url, stale in
                            let quotes = try QuoteCollection.read(at: url)
                            return (quotes, stale ? try? Self.quoteBookmark(for: url) : nil)
                        }
                    }.value
                    collection = loaded.0
                    if let bookmark = loaded.1 { renewed = .file(id: id, name: name, bookmark: bookmark) }
                } catch {
                    issue = (error as? QuoteCollection.ReadError)?.localizedDescription
                        ?? "Access to the quote file was lost. Choose it again in Quote Library."
                }
            case .vault:
                if sourceID == nil {
                    issue = "Connect your vault or choose a Markdown file in Quote Library."
                } else {
                    collection = (try? await model.vaultQuoteCollection(selection: selection?.collectionPointer)) ?? []
                    if collection.isEmpty { issue = "No readable quote collection was found in your vault." }
                }
            case nil:
                issue = "Choose a Markdown file in Quote Library."
            }
        }
        guard self.request(for: day) == request, isInstalled, !Task.isCancelled else { return }
        if let renewed { saveQuoteSettings(QuoteSettings(mode: settings.mode, source: renewed), reload: false) }
        let availablePresets = settings.mode == .collection && issue == nil ? 0 : presetCount
        guard let reading = DailyQuote.select(day: day, presetCount: availablePresets, collection: collection,
                                              selection: issue == nil ? selection : nil) else { return }
        dailyQuote = (request, reading)
        quoteIssue = issue
        if issue == nil {
            let saved = QuoteSelection(mode: settings.mode, source: sourceID, day: day, pointer: reading.pointer)
            defaults.set(try? JSONEncoder().encode(saved), forKey: Self.selectionKey(moduleID))
        }
    }

    func openDailyQuoteSource(_ reading: VaultQuote) {
        guard isInstalled, dailyQuote?.reading == .collection(reading) else { return }
        switch quoteSettings.source {
        case .vault:
            model.openVaultQuoteSource(reading)
        case .file(_, _, let bookmark):
            let opened = try? Self.withQuoteFile(bookmark) { url, _ in
                let values = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
                guard url.pathExtension.lowercased() == "md", values.isRegularFile == true,
                      values.isSymbolicLink != true else { return false }
                return NSWorkspace.shared.open(url)
            }
            if opened != true { quoteIssue = "The quote file couldn’t be opened. Choose it again in Quote Library." }
        case nil: break
        }
    }
}
