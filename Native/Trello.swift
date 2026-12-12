import SakinaCore
import SwiftUI

@MainActor
final class TrelloConnection: ObservableObject {
    private(set) var connectionScope = UUID()
    @Published private(set) var connected = UserDefaults.standard.bool(forKey: "trello.calendar.connected")
    @Published private(set) var usesPublicBoard = false
    @Published private(set) var cards: [TrelloCard] = []
    @Published private(set) var busy = false
    @Published private(set) var removing = false
    @Published private(set) var lastLoaded: Date?
    @Published private(set) var refreshFailed = false
    @Published private(set) var status: String?
    private var loading: Task<Void, Never>?
    private let key = "trello.board.calendar"

    func refresh(link: String? = nil, publicBoard: URL? = nil) {
        guard !busy else { return }
        let newLink = publicBoard?.absoluteString ?? link
        if newLink == nil && !connected { return }
        if newLink != nil && connected { return }
        busy = true
        status = nil
        loading = Task {
            defer { if !Task.isCancelled { busy = false } }
            do {
                let raw: String
                if let newLink { raw = newLink }
                else {
                    let data = try await Task.detached { [key] in try LocalSecrets.read(key) }.value
                    try Task.checkCancellation()
                    guard let data, let saved = String(data: data, encoding: .utf8) else {
                        clearBoard()
                        status = "Your saved Trello link is missing. Paste it again to reconnect."
                        return
                    }
                    raw = saved
                }
                let board = newLink == nil ? TrelloCalendar.boardLink(raw) : publicBoard
                usesPublicBoard = board != nil
                let url = try board ?? TrelloCalendar.link(raw)
                let result = if let board { try await TrelloCalendar.fetchPublicBoard(board) }
                             else { try await TrelloCalendar.fetch(url.absoluteString) }
                try Task.checkCancellation()
                if newLink != nil {
                    try await Task.detached { [key] in try LocalSecrets.save(Data(url.absoluteString.utf8), account: key) }.value
                }
                UserDefaults.standard.set(true, forKey: "trello.calendar.connected")
                connected = true
                cards = result
                lastLoaded = .now
                refreshFailed = false
                status = result.isEmpty ? "Connected. No dated cards found." : "Trello refreshed."
            } catch {
                guard !Task.isCancelled else { return }
                refreshFailed = true
                if error is LocalSecrets.Failure { status = "Couldn’t open the Mac’s Keychain. Unlock it and try again." }
                else { status = error is TrelloCalendar.Problem ? error.localizedDescription : "Couldn’t refresh Trello. Check the connection and try again." }
            }
        }
    }

    func disconnect() {
        connectionScope = UUID()
        guard connected, !removing else { return }
        loading?.cancel()
        busy = true
        removing = true
        loading = Task {
            defer { busy = false; removing = false }
            do {
                try await Task.detached { [key] in try LocalSecrets.remove(key) }.value
                clearBoard()
                status = nil
            } catch { status = "Couldn’t remove the saved calendar link from Keychain." }
        }
    }

    func clearSetupMessage() {
        status = nil
        refreshFailed = false
        usesPublicBoard = false
    }

    private func clearBoard() {
        UserDefaults.standard.removeObject(forKey: "trello.calendar.connected")
        connected = false
        usesPublicBoard = false
        cards = []
        lastLoaded = nil
        refreshFailed = false
    }
}

struct TrelloSetup: View {
    @ObservedObject var trello: TrelloConnection
    @Environment(\.openURL) private var openURL
    @State private var link = ""
    @State private var board: URL?
    @State private var showSteps = false

    var body: some View {
        let draftBoard = TrelloCalendar.boardLink(link)
        VStack(alignment: .leading, spacing: 12) {
            if trello.connected {
                Text(trello.usesPublicBoard ? "Saved public board" : "Saved Trello board").font(.headline)
                Text("Sakina shows cards with due dates. Edit them in Trello.")
                HStack {
                    Button("Refresh board") { trello.refresh() }.disabled(trello.busy)
                    Button("Disconnect board") { trello.disconnect() }.disabled(trello.removing)
                }
            } else {
                Text(board == nil ? "Paste your Trello board link to get started. If you have its personal calendar link, paste that to connect."
                                      : "Copy your board’s personal calendar link in Trello and paste it here.")
                SecureField(board == nil ? "Paste a Trello board or calendar link" : "Paste your Trello calendar link", text: $link)
                    .textFieldStyle(.roundedBorder).accessibilityIdentifier("trello.link")
                    .onSubmit(submit)
                Text("Your board can stay private. Anyone with the calendar link can see its dated cards. Sakina saves that link in this device’s Keychain.")
                    .font(.callout).foregroundStyle(.secondary)
                HStack {
                    Button(draftBoard == nil ? "Connect board" : "Open board in Trello", action: submit)
                        .disabled(link.isEmpty || trello.busy).accessibilityIdentifier("trello.connect")
                    if let draftBoard {
                        Button("Connect public board") { trello.refresh(publicBoard: draftBoard) }
                            .disabled(trello.busy).accessibilityIdentifier("trello.public")
                    } else if let board {
                        Link("Return to board in Trello", destination: board)
                    }
                }
                DisclosureGroup("Where to find the calendar link", isExpanded: $showSteps) {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("**Calendar view**\nChoose **Calendar** from the board’s view menu, then **Sync to personal calendar**. If the URL is disabled, use **… → Enable**, then select **Copy**.")
                        Text("**Calendar Power-Up**\nIf you don’t see Calendar view, add **Calendar** from **Power-Ups**. Open its settings, select **Enable sync**, then copy **Your personal iCalendar feed**. A board admin may need to enable the iCalendar feed first.")
                        HStack {
                            Link("Calendar view guide", destination: URL(string: "https://support.atlassian.com/trello/docs/using-trello-with-google-calendar/")!)
                            Link("Calendar Power-Up guide", destination: URL(string: "https://support.atlassian.com/trello/docs/using-the-calendar-power-up/")!)
                        }
                    }.font(.callout).padding(.vertical, 6)
                }
            }
            if trello.busy { ProgressView(trello.removing ? "Removing board…" : "Reading Trello…").controlSize(.small) }
            if let status = trello.status { Text(status).font(.callout) }
            #if os(macOS)
            ModuleHelpButton(moduleID: "trello")
            #endif
        }.onChange(of: trello.connected) { _, connected in
            if connected {
                link = ""
                board = nil
                showSteps = false
            }
        }.onChange(of: trello.refreshFailed) { _, failed in
            if failed, draftBoard != nil { showSteps = true }
        }
    }

    private func submit() {
        guard !link.isEmpty, !trello.busy else { return }
        if let url = TrelloCalendar.boardLink(link) {
            trello.clearSetupMessage()
            board = url
            link = ""
            showSteps = true
            openURL(url)
        } else {
            trello.refresh(link: link)
        }
    }
}
