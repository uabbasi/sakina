import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

struct PhoneQuotes: View {
    @EnvironmentObject private var phone: PhoneWorkspace
    @AppStorage("iphoneQuoteManifest") private var manifest = Data()
    @AppStorage("iphoneQuoteSource") private var source = "Daily readings"
    @State private var collection: [VaultQuote] = []
    @State private var importing = false
    @State private var problem: String?

    private var module: QuoteModuleDefinition {
        (try? QuoteModuleDefinition(manifest: manifest)) ?? .builtIn
    }

    var body: some View {
        List {
            Section {
                TimelineView(.periodic(from: .now, by: 60)) { time in
                    let day = Calendar.current.ordinality(of: .day, in: .era, for: time.date) ?? 0
                    let presets = source == "Notes folder" ? [] : module.presets
                    let quotes = source == "Daily readings" ? [] : collection
                    switch DailyQuote.select(day: day, presetCount: presets.count, collection: quotes) {
                    case .preset(let index):
                        let preset = presets[index]
                        reading(preset.text, credit: [preset.attribution, preset.work].compactMap { $0 }.joined(separator: ", "))
                        if let url = preset.source { Link("Read the source", destination: url) }
                    case .collection(let quote):
                        reading(quote.text, credit: quote.attribution ?? quote.source.lastPathComponent)
                    case nil:
                        Text("Add a numbered or bulleted quote collection to Quotes.md in your notes folder.").foregroundStyle(.secondary)
                    }
                }
            }
            Section(module.name) {
                Picker("Read from", selection: $source) {
                    ForEach(["Daily readings", "Notes folder", "Both"], id: \.self) { Text($0) }
                }
                Button("Import quote module…") { importing = true }
                if !manifest.isEmpty { Button("Use Sakina’s readings") { manifest = Data() } }
            }
            if let problem { Text(problem) }
        }
        .navigationTitle("Quote of the day")
        .task(id: ObjectIdentifier(phone.workspace)) {
            do { collection = try await phone.workspace.quoteCollection(selection: nil) }
            catch { problem = error.localizedDescription }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.json]) { result in
            do {
                let url = try result.get()
                let access = url.startAccessingSecurityScopedResource()
                defer { if access { url.stopAccessingSecurityScopedResource() } }
                let selected = try QuoteModuleDefinition.read(at: url)
                manifest = try JSONEncoder().encode(selected)
                source = "Daily readings"
                problem = nil
            } catch { if (error as NSError).code != NSUserCancelledError { problem = error.localizedDescription } }
        }
    }

    private func reading(_ text: String, credit: String) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("“" + text + "”").font(.system(.title, design: .serif)).textSelection(.enabled)
            if !credit.isEmpty { Text(credit).foregroundStyle(.secondary) }
            ShareLink(item: text + (credit.isEmpty ? "" : " — " + credit))
        }.padding(.vertical, 14)
    }
}
