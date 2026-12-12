import SakinaCore
import SwiftUI

@MainActor
final class TillerConnection: ObservableObject {
    @Published private(set) var workbook: TillerWorkbook?
    @Published private(set) var preview: TillerWorkbook?
    @Published private(set) var choices: [GoogleRow] = []
    @Published private(set) var reading: GoogleSource?
    var working: Bool { reading != nil }
    @Published private(set) var message: String?
    @Published private(set) var failedRead: (source: GoogleSource, error: GoogleError, project: String?)?
    @Published private(set) var invalidWorkbook = false
    @Published private(set) var listedDrive = false
    private var selectedID: String?
    private let api = GoogleAPI()
    private nonisolated static let url = URL.applicationSupportDirectory.appendingPathComponent("Sakina/tiller-workbook.json")
    private var work: Task<Void, Never>?

    init() {
        do { workbook = try Self.savedWorkbook() }
        catch { message = "Your saved workbook could not be read. Preview it again to replace the local copy." }
    }

    nonisolated static func savedWorkbook() throws -> TillerWorkbook? {
        guard FileManager.default.fileExists(atPath: url.path) else { return nil }
        return try JSONDecoder().decode(TillerWorkbook.self, from: Data(contentsOf: url))
    }

    func cancel() {
        work?.cancel()
        work = nil
        reading = nil
        preview = nil
        choices = []
        listedDrive = false
        selectedID = nil
        message = nil
        invalidWorkbook = false
        failedRead = nil
    }

    func list(_ google: GoogleConnection) {
        request(.drive, google: google) { [api] token in
            try await api.tillerSpreadsheets(token: token)
        } apply: { [self] result in
            choices = result
            listedDrive = true
            if result.isEmpty { message = "No recent spreadsheets appeared. You can still paste a sheet link." }
        }
    }

    func load(_ input: String, google: GoogleConnection) {
        guard !working else { return }
        guard let id = TillerSheet.spreadsheetID(input) else {
            message = "Paste a Google Sheets link or spreadsheet ID."
            return
        }
        preview = nil
        selectedID = id
        request(.tiller, google: google) { [api] token in
            try await api.readTiller(id: id, token: token)
        } apply: { [self] in preview = $0 }
    }

    func retry(_ google: GoogleConnection) {
        if failedRead?.source == .drive { list(google) }
        else if let selectedID { load(selectedID, google: google) }
    }

    func helpStatus(google: GoogleConnection) -> String {
        let drive = listedDrive ? "Drive file list verified. " : ""
        if invalidWorkbook { return drive + "Google Sheets returned the workbook, but its layout or data is unsupported. Check the import explanation in Tiller setup." }
        if let failedRead {
            return drive + failedRead.source.apiName + " read failed. " + failedRead.error.localizedDescription
        }
        if let reading { return drive + "Checking " + reading.apiName + "." }
        if preview != nil { return drive + "Workbook preview ready for import." }
        if workbook != nil { return drive + "Local workbook imported." }
        if google.connected.contains(.tiller) { return drive + "Sheets permission granted. Choose a workbook to preview." }
        return "Google Sheets permission needed."
    }

    private func request<T>(_ source: GoogleSource, google: GoogleConnection,
                            fetch: @escaping (String) async throws -> T, apply: @escaping (T) -> Void) {
        guard !working else { return }
        let revision = google.accountRevision
        reading = source
        if source == .drive { listedDrive = false }
        message = nil
        invalidWorkbook = false
        failedRead = nil
        work = Task {
            defer { if !Task.isCancelled { reading = nil; work = nil } }
            do {
                let result: T
                do { result = try await fetch(google.accessToken(for: source)) }
                catch GoogleError.reconnect { result = try await fetch(google.accessToken(for: source, forceRefresh: true)) }
                try Task.checkCancellation()
                guard revision == google.accountRevision, google.connected.contains(source) else { return }
                apply(result)
            } catch {
                if !Task.isCancelled && revision == google.accountRevision {
                    invalidWorkbook = error is TillerIssue
                    let issue = GoogleError.reading(error)
                    failedRead = (source, issue, (error as? GoogleDisabledService)?.projectNumber)
                    if issue != .enableAPI {
                        message = (error as? LocalizedError)?.errorDescription ?? issue.localizedDescription
                    }
                }
            }
        }
    }

    func save() {
        guard var preview else { return }
        preview.preserveConnection(to: workbook)
        do {
            try FileManager.default.createDirectory(at: Self.url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONEncoder().encode(preview).write(to: Self.url, options: .atomic)
            workbook = preview
            self.preview = nil
            message = "Saved on this Mac."
        } catch { message = "The workbook could not be saved on this Mac." }
    }

    func remove() {
        do {
            if FileManager.default.fileExists(atPath: Self.url.path) { try FileManager.default.removeItem(at: Self.url) }
            cancel()
            workbook = nil
        } catch { message = "The saved workbook could not be removed." }
    }
}

struct TillerSetupView: View {
    @ObservedObject var tiller: TillerConnection
    var onClose: (() -> Void)? = nil
    @EnvironmentObject private var google: GoogleConnection
    @EnvironmentObject private var summaries: ConnectionSummaryStore
    @Environment(\.dismiss) private var dismiss
    @State private var link = ""
    @State private var findInDrive = true
    @State private var confirmingRemoval = false
    @State private var stopAccess = false
    @State private var openPickerAfterSignIn = false

    private var sheetLinkFirst: Bool {
        google.selection.contains(.tiller) && !google.selection.contains(.drive)
    }

    private func authorizeWorkbook(findInDrive: Bool) {
        openPickerAfterSignIn = findInDrive
        if findInDrive { google.connectTillerWithDrive() }
        else { google.connectAdditional(.tiller) }
    }

    @ViewBuilder private var readStatus: some View {
        if tiller.listedDrive { Label("Drive file list verified", systemImage: "checkmark.circle").font(.callout) }
        if let reading = tiller.reading {
            ProgressView(reading == .drive ? "Listing spreadsheets in Drive…" : "Reading the workbook in Sheets…")
                .controlSize(.small)
        }
        if let failed = tiller.failedRead {
            let service = failed.source.apiName
            VStack(alignment: .leading, spacing: 6) {
                Text(failed.error == .enableAPI ? service + " is disabled" : (failed.source == .drive ? "Couldn’t list Drive spreadsheets" : "Couldn’t preview this workbook"))
                    .font(.headline)
                if failed.error == .enableAPI {
                    if let url = google.personalServicesURL(for: [failed.source], reportedProject: failed.project) {
                        if let project = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.first(where: { $0.name == "project" })?.value {
                            Text("Open Google Cloud project \(project) and choose Enable. Allow a few minutes for the change, then retry here.")
                        } else {
                            Text("Select the project that supplied your Google setup file and choose Enable. Allow a few minutes for the change, then retry here.")
                        }
                        Link("Enable " + service, destination: url)
                            .accessibilityIdentifier("tiller.enableService")
                    } else {
                        Text("Ask the Sakina publisher to enable the " + service + " in its Google project, then retry here.")
                    }
                } else if let message = tiller.message { Text(message) }
                Button(failed.source == .drive ? "Retry Drive file list" : "Retry selected workbook") { tiller.retry(google) }
                    .accessibilityIdentifier("tiller.retry")
            }.font(.callout).padding(10).frame(maxWidth: .infinity, alignment: .leading)
                .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 8))
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Connect a Tiller workbook").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                Spacer()
                Button("Done") { if let onClose { onClose() } else { dismiss() } }.keyboardShortcut(.cancelAction)
            }
            Divider()
            ScrollView {
                VStack(alignment: .leading, spacing: 15) {
                    Text("Use a USD spreadsheet you already fill with Tiller. Transactions feed Spending. Balance History feeds Net Worth. If your workbook has Categories, Sakina uses it to recognize transfers.")
                    if let saved = tiller.workbook {
                        Text(saved.title).font(.headline)
                        Text("Saved on this Mac · " + saved.updated.formatted()).font(.callout)
                        HStack {
                            if google.connected.contains(.tiller) {
                                Button("Preview latest from Tiller") { tiller.load(saved.id, google: google) }
                            }
                            Button("Remove local copy…") { confirmingRemoval = true }
                        }
                        Divider()
                    }
                    if !google.connected.contains(.tiller) {
                        Text("Google asks for permission to read your spreadsheets. Sakina reads the workbook you choose. Your bank sign-in stays with Tiller.").foregroundStyle(.secondary)
                        if google.lastRequested.contains(.tiller) {
                            Text("Google hasn’t granted spreadsheet access. Sign in again to review permissions.").font(.callout)
                        }
                        if google.configured {
                            GoogleProjectServicesView(connection: google, sources: sheetLinkFirst ? [.tiller] : [.tiller, .drive])
                            Text("With Drive, you can choose a workbook and see recent files in Today. A sheet link needs only spreadsheet access.").font(.callout)
                            HStack {
                                Button(sheetLinkFirst ? "Use a sheet link" : "Find my workbook in Drive") {
                                    authorizeWorkbook(findInDrive: !sheetLinkFirst)
                                }.buttonStyle(.borderedProminent)
                                Button(sheetLinkFirst ? "Find my workbook in Drive" : "Use a sheet link") {
                                    authorizeWorkbook(findInDrive: sheetLinkFirst)
                                }
                            }.disabled(google.busy != nil)
                        } else {
                            Toggle("Find my workbook in Google Drive", isOn: $findInDrive)
                                .accessibilityIdentifier("tiller.findInDrive")
                            Text("Drive also shows recent files in Today. Turn this off to use just a spreadsheet link.").font(.callout)
                            GoogleSetupOptions(connection: google, sources: findInDrive ? [.drive, .tiller] : [.tiller])
                        }
                        if let status = google.busy { HStack { Text(status); Button("Cancel", action: google.cancel) } }
                        if let status = google.message { Text(status).font(.callout) }
                    } else {
                        readStatus
                        TextField("Paste a Google Sheets link", text: $link)
                            .textFieldStyle(.roundedBorder).onSubmit { tiller.load(link, google: google) }
                        HStack {
                            Button("Preview workbook") { tiller.load(link, google: google) }
                                .disabled(TillerSheet.spreadsheetID(link) == nil || tiller.working)
                            if google.connected.contains(.drive) {
                                Button("Choose from Drive") { tiller.list(google) }.disabled(tiller.working)
                            } else {
                                Button("Find in Google Drive…") {
                                    openPickerAfterSignIn = true
                                    google.connectAdditional(.drive)
                                }.disabled(google.busy != nil)
                            }
                        }
                        Button("Disconnect Google Sheets…") { stopAccess = true }.disabled(google.busy != nil || tiller.working)
                        if let status = google.busy { HStack { Text(status); Button("Cancel", action: google.cancel) } }
                        if let status = google.message { Text(status).font(.callout) }
                        ForEach(tiller.choices) { choice in
                            Button(choice.title) { link = choice.id; tiller.load(choice.id, google: google) }.disabled(tiller.working)
                        }
                    }
                    if let preview = tiller.preview {
                        Divider()
                        Text(preview.title).font(.headline)
                        Text("\(preview.snapshot.transactions.count) transactions · \(preview.snapshot.balances.count) dated account balances")
                        if let latest = preview.snapshot.transactions.max(by: { $0.date < $1.date }) {
                            Text("Latest transaction · \(latest.date) · \(latest.description) · \(latest.amount.formatted(.currency(code: "USD")))")
                                .font(.callout)
                        }
                        Text("Import replaces the previous Tiller copy on this Mac. CSV imports stay separate.").font(.callout)
                        Button("Import into Finance", action: tiller.save).buttonStyle(.borderedProminent)
                    }
                    if tiller.failedRead == nil, let status = tiller.message { Text(status).font(.callout) }
                    ModuleHelpButton(moduleID: "tiller")
                    ConnectionSummaryView(store: summaries, source: "tiller")
                }.frame(maxWidth: .infinity, alignment: .leading)
            }
        }.padding(24)
        .frame(minWidth: 465, idealWidth: 540, minHeight: 420, idealHeight: 560)
        .onChange(of: google.busy) { _, status in
            if openPickerAfterSignIn && status == nil {
                openPickerAfterSignIn = false
                if google.connected.isSuperset(of: [.drive, .tiller]) { tiller.list(google) }
            }
        }
        .onDisappear { tiller.cancel() }
        .confirmationDialog("Disconnect Google Sheets?", isPresented: $stopAccess) {
            Button("Disconnect Sheets") { tiller.cancel(); google.removeAdditional(.tiller) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Your imported copy stays in Finance until you remove it. Google may ask you to confirm access for the other services you keep.")
        }
        .confirmationDialog("Remove the Tiller copy from this Mac?", isPresented: $confirmingRemoval) {
            Button("Remove local copy", role: .destructive, action: tiller.remove)
        }
    }
}
