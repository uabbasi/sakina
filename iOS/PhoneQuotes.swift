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
                        reading(preset.text, credit: [preset.attribution, preset.work].compactMap { $0 }.joined(separator: ", "), landscape: preset.landscape)
                        if let url = preset.source { Link("Read the source", destination: url) }
                    case .collection(let quote):
                        reading(quote.text, credit: quote.attribution ?? "")
                        NavigationLink {
                            PhoneNoteReader(title: quote.source.deletingPathExtension().lastPathComponent, url: quote.source)
                        } label: { Label(quote.source.lastPathComponent, systemImage: "doc.text") }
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

    @ViewBuilder private func reading(_ text: String, credit: String, landscape: String? = nil) -> some View {
        let quote = VStack(alignment: .leading, spacing: 14) {
            Text("“" + text + "”").font(.system(.title, design: .serif)).textSelection(.enabled)
            if !credit.isEmpty { Text(credit).font(.subheadline) }
            ShareLink(item: text + (credit.isEmpty ? "" : " — " + credit))
        }
        if module.usesReadingPage {
            quote.padding(.vertical, 14)
        } else {
            quote
                .foregroundStyle(.white).tint(.white)
                .padding(20).frame(maxWidth: .infinity, minHeight: 205, alignment: .bottomLeading)
                .background { PhoneLandscape(name: landscape ?? "DawnMeadow").overlay(.black.opacity(0.38)) }
                .clipShape(RoundedRectangle(cornerRadius: 14))
                .padding(.vertical, 3)
        }
    }
}

struct PhoneLandscape: View {
    var name = "DawnMeadow"
    private static let meadow = Bundle.main.url(forResource: "landscape", withExtension: "jpg")
        .flatMap { UIImage(contentsOfFile: $0.path) }

    var body: some View {
        GeometryReader { size in
            ZStack {
                if UIImage(named: name) != nil {
                    Image(name).resizable().scaledToFill()
                        .frame(width: size.size.width, height: size.size.height).clipped()
                } else if let meadow = Self.meadow {
                    Image(uiImage: meadow).resizable().scaledToFill()
                        .frame(width: size.size.width, height: size.size.height).clipped()
                }
                LinearGradient(colors: [.black.opacity(0.12), .black.opacity(0.74)], startPoint: .top, endPoint: .bottom)
            }
        }
    }
}
