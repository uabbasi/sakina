import SakinaCore
import SwiftUI

private let workspaceGoogleSources: [GoogleSource] = [.calendar, .gmail, .drive]

private extension GoogleSource {
    var accessDescription: String {
        switch self {
        case .calendar: "Upcoming events from your primary calendar"
        case .gmail: "Inbox subjects and senders"
        case .drive: "Names, dates and links for your five most recent files"
        case .fitbit: "Today’s steps from Google Health"
        case .tiller: "A Google Sheets workbook you choose in Finance"
        }
    }

    var todayHeading: String {
        switch self {
        case .calendar: "Coming up on Google Calendar"
        case .gmail: "From your Gmail inbox"
        case .drive: "Recently modified in Google Drive"
        case .fitbit, .tiller: ""
        }
    }

    var emptyMessage: String {
        switch self {
        case .calendar: "No events in the next seven days."
        case .gmail: "Your inbox is empty."
        case .drive: "No files to show from Google Drive."
        case .fitbit, .tiller: ""
        }
    }
}

@MainActor
struct GoogleSetupView: View {
    @EnvironmentObject private var summaries: ConnectionSummaryStore
    @ObservedObject var connection: GoogleConnection
    @State private var disconnecting = false

    private var changesPending: Bool { !connection.authorized.isEmpty && connection.selection != connection.authorized }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Choose what to show in Sakina. Your Mac reads these items directly from Google.")
                .font(.callout).foregroundStyle(.secondary)
            VStack(alignment: .leading, spacing: 6) {
                ForEach(GoogleSource.allCases, id: \.self) { source in
                    Toggle(isOn: Binding(get: { connection.selection.contains(source) }, set: { selected in
                        if selected { connection.selection.insert(source) } else { connection.selection.remove(source) }
                    })) {
                        Text(source.name).fontWeight(.medium) + Text(" · " + source.accessDescription).foregroundColor(.secondary)
                    }
                    .toggleStyle(.checkbox)
                    .accessibilityIdentifier("google.source." + source.rawValue)
                }
            }
            .disabled(connection.busy != nil)
            if connection.configured {
                Text(connection.usesReleaseClient ? "Using Sakina’s connection" : "Using your personal Google connection")
                    .font(.caption).foregroundStyle(.secondary)
                    .accessibilityIdentifier("google.connectionMethod")
                GoogleProjectServicesView(connection: connection, sources: connection.selection)
                if connection.selection.contains(.fitbit), !connection.authorized.contains(.fitbit) {
                    Text("For Fitbit, sign in to Google Health on your phone using this Google account before continuing.")
                        .font(.callout).foregroundStyle(.secondary)
                }
            }
            if let busy = connection.busy {
                HStack {
                    ProgressView().controlSize(.small)
                    Text(busy).font(.callout)
                    Button("Cancel", action: connection.cancel)
                }
            } else if connection.configured || connection.hasSavedClient {
                HStack {
                    if connection.configured {
                        Button(connection.authorized.isEmpty ? "Sign in with Google" : (changesPending ? "Apply changes with Google" : "Reconnect with Google"), action: connection.connect)
                            .buttonStyle(.borderedProminent).disabled(connection.selection.isEmpty)
                            .accessibilityIdentifier("google.authorize")
                    }
                    if !connection.authorized.isEmpty {
                        Button("Refresh", action: connection.refresh)
                    }
                    if connection.hasSavedClient {
                        Button("Disconnect…") { disconnecting = true }
                    }
                }
            } else {
                GoogleSetupOptions(connection: connection, sources: connection.selection)
                    .disabled(connection.selection.isEmpty)
            }
            if changesPending {
                Text(connection.selection.isEmpty ? "Choose Disconnect to remove the Google connection." : "Your changes take effect after Google consent.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            if connection.selection.isEmpty && connection.authorized.isEmpty {
                Text("Select at least one source to continue.").font(.caption).foregroundStyle(.secondary)
            }
            if let message = connection.message { Text(message).font(.callout) }
            if connection.hasSavedClient || connection.message != nil {
                Link("Review Google Account permissions", destination: URL(string: "https://myaccount.google.com/connections")!)
                    .buttonStyle(.plain).foregroundStyle(.tint).underline()
                    .font(.caption)
            }
            ForEach(GoogleSource.allCases.filter(connection.selection.intersection(connection.lastRequested).contains), id: \.self) { source in
                if source == .fitbit {
                    FitbitStatusView(connection: connection)
                } else if !connection.authorized.contains(source) {
                    Text(source.name + " · Google hasn’t granted read access. Apply changes to review permissions.")
                        .font(.callout)
                } else if let failure = connection.failures[source] {
                    Label(source.name + " · " + failure.localizedDescription, systemImage: "exclamationmark.circle").font(.callout)
                } else {
                    Label(source.name + (connection.fetched[source] == nil ? " · Access approved" : " · Connected"),
                          systemImage: connection.fetched[source] == nil ? "key" : "checkmark.circle.fill")
                        .font(.callout.weight(.semibold)).foregroundStyle(.tint)
                }
                if source == .tiller, connection.authorized.contains(.tiller) {
                    Text("Open Finance to choose and preview your Tiller workbook.")
                        .font(.callout)
                } else if connection.connected.contains(source), source != .fitbit || connection.fitbitStatus == .verified {
                    ConnectionSummaryView(store: summaries, source: source.rawValue)
                }
            }
        }
        .confirmationDialog("Disconnect Google?", isPresented: $disconnecting) {
            if !connection.authorized.isEmpty {
                Button("Revoke Google access and remove from Mac", role: .destructive) { connection.disconnect(revoke: true) }
            }
            Button("Remove from this Mac only", role: .destructive) { connection.disconnect(revoke: false) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Removing the connection clears the saved Google sign-in and Today items. Manage your imported Tiller workbook in Finance. Revoking also removes this project’s access at Google.")
        }
    }
}

@MainActor
struct GoogleSetupOptions: View {
    @ObservedObject var connection: GoogleConnection
    let sources: Set<GoogleSource>
    @State private var showPersonalSetup = false
    @State private var selectionError: String?
    @State private var dropTargeted = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button(showPersonalSetup ? "Hide personal setup steps" : "Create my own connection") { showPersonalSetup.toggle() }
                .accessibilityIdentifier("google.personalSetup")
            if showPersonalSetup {
                VStack(alignment: .leading, spacing: 8) {
                    Text("1. Create your personal connection").font(.headline)
                    Text("Use the Google account you want to connect. If Google asks you to accept its Cloud terms, review them and reopen this link. Choose Desktop app, then Continue and Download JSON.")
                    Text(GoogleSource.allCases.filter(sources.contains).map(\.name).joined(separator: ", "))
                        .font(.caption).foregroundStyle(.secondary).accessibilityIdentifier("google.setupSources")
                    Link("Open Google’s Personal setup", destination: GoogleSource.personalSetupURL(for: sources))
                        .buttonStyle(.plain).foregroundStyle(.tint).underline()
                        .accessibilityIdentifier("google.openPersonalSetup")
                    Text("2. Add the file to Sakina").font(.headline)
                    Text("Drop client.json here or choose the file from Downloads.")
                    Button("Choose setup file…") {
                        selectionError = nil
                        _ = connection.chooseClient(sources: sources)
                    }.accessibilityIdentifier("google.importFile")
                    if sources.contains(.fitbit) {
                        Text("For Fitbit, first open Google Health on your phone and sign in with this account.")
                    }
                    if sources.contains(.tiller) {
                        Link("Find my workbook in Tiller", destination: URL(string: "https://my.tiller.com")!)
                            .buttonStyle(.plain).foregroundStyle(.tint).underline()
                    }
                }
                .font(.callout)
                .frame(maxWidth: .infinity, alignment: .leading).padding(12)
                .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 8))
                .overlay {
                    RoundedRectangle(cornerRadius: 8).strokeBorder(dropTargeted ? Color.accentColor : .clear)
                        .allowsHitTesting(false)
                }
                .dropDestination(for: URL.self) { files, _ in
                    guard files.count == 1, let file = files.first, file.isFileURL else {
                        selectionError = "Drop one Google setup file from Finder."
                        return false
                    }
                    selectionError = nil
                    return connection.importSetupFile(at: file, sources: sources)
                } isTargeted: { dropTargeted = $0 }
            } else {
                Text("You own the Google project and can turn access off at any time.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Button("Use Sakina’s connection") {
                do {
                    try connection.useBundledClient(sources: sources)
                    connection.connect()
                } catch { selectionError = error.localizedDescription }
            }
            .disabled(!connection.hasBundledClient)
            .accessibilityIdentifier("google.bundledSignIn")
            Text(connection.hasBundledClient ? "Sign in with Google and choose what to share." : "Sakina’s sign-in is unavailable in this build.")
                .font(.caption).foregroundStyle(.secondary)
            if let selectionError { Text(selectionError).font(.callout) }
        }.disabled(connection.busy != nil || connection.hasSavedClient || sources.isEmpty)
    }
}

@MainActor
struct GoogleProjectServicesView: View {
    @ObservedObject var connection: GoogleConnection
    let sources: Set<GoogleSource>

    var body: some View {
        let disabled = sources.filter { connection.failures[$0] == .enableAPI }
        let required = sources.subtracting(connection.lastRequested).union(disabled)
        if let url = connection.personalServicesURL(for: required) {
            VStack(alignment: .leading, spacing: 4) {
                if connection.authorized.isEmpty {
                    Text("Google may call your project “personal-mode-app” when you sign in. Use the account that created it.")
                        .font(.callout)
                }
                Text(disabled.isEmpty ? "To turn these services on together, open the list and choose Enable. If Google asks for a project, select the one that supplied your setup file." : "Choose Enable in your Google project, then return here and refresh.")
                    .font(.callout).foregroundStyle(.secondary)
                Link("Review selected services at Google", destination: url)
                    .buttonStyle(.plain).foregroundStyle(.tint).underline()
                    .accessibilityIdentifier("google.enableServices")
                    .help(GoogleSource.allCases.filter(required.contains).map(\.apiName).joined(separator: ", "))
            }
        } else if !disabled.isEmpty && connection.usesReleaseClient {
            Text("Sakina’s Google project needs this service enabled by the app publisher.")
                .font(.callout).foregroundStyle(.secondary)
        }
    }
}

@MainActor
struct GoogleTodayView: View {
    @ObservedObject var connection: GoogleConnection
    @EnvironmentObject private var summaries: ConnectionSummaryStore
    var onCapture: ((String) -> Void)? = nil

    var body: some View {
        let sources = workspaceGoogleSources.filter { connection.connected.contains($0) }
        if !sources.isEmpty {
            VStack(alignment: .leading, spacing: 14) {
                ForEach(sources, id: \.self) { source in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text(source.todayHeading)
                                .font(.headline)
                            Spacer()
                            if let time = connection.fetched[source] {
                                Text("Updated \(time.formatted(date: .abbreviated, time: .shortened))")
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                        }
                        let items = connection.rows[source] ?? []
                        if items.isEmpty, connection.fetched[source] != nil {
                            Text(source.emptyMessage)
                                .font(.callout).foregroundStyle(.secondary)
                        }
                        ForEach(items) { item in
                            HStack {
                                VStack(alignment: .leading, spacing: 2) {
                                    if let url = item.openURL {
                                        Link(destination: url) {
                                            HStack(spacing: 5) {
                                                Text(verbatim: item.title).lineLimit(2)
                                                Image(systemName: "arrow.up.right.square")
                                                    .font(.caption).accessibilityHidden(true)
                                            }
                                        }.buttonStyle(.plain).foregroundStyle(.tint).help("Open in Google Drive")
                                    } else {
                                        Text(verbatim: item.title).lineLimit(2)
                                    }
                                    if !item.detail.isEmpty {
                                        Text(verbatim: item.detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                    }
                                }
                                Spacer()
                                if source != .drive, let onCapture {
                                    Button("Make a task") { onCapture(item.title) }
                                        .controlSize(.small)
                                        .accessibilityLabel("Make a task from " + item.title)
                                }
                            }
                        }
                        if let problem = connection.failures[source] { Text(problem.localizedDescription).font(.caption) }
                        ConnectionSummaryView(store: summaries, source: source.rawValue)
                    }
                }
                if let status = connection.busy {
                    Text(status).font(.caption).foregroundStyle(.secondary)
                } else {
                    Button("Refresh Google items", action: connection.refresh).controlSize(.small)
                }
            }
        }
    }
}

@MainActor
private struct FitbitStatusView: View {
    @ObservedObject var connection: GoogleConnection

    var body: some View {
        let status = connection.fitbitStatus
        VStack(alignment: .leading, spacing: 5) {
            Text(status.title).font(.headline).accessibilityIdentifier("fitbit.status")
            switch status {
            case .verified:
                if let steps = connection.rows[.fitbit]?.first {
                    Text("\(steps.title) steps today").monospacedDigit()
                }
            case .noSamples:
                Text("With your tracker nearby, pull down on Today in the Google Health phone app. Then refresh Fitbit here.")
                Link("Google’s tracker sync guide", destination: URL(string: "https://support.google.com/googlehealth/answer/14236618")!)
            case .stale, .granted:
                Text("Refresh Fitbit to check today’s steps.")
            case .failed(.fitbitUnlinked):
                Text("Open Google Health on your phone with the same Google account. Create a profile or move your Fitbit account, then refresh Fitbit here.")
                Link("Link Fitbit to Google Health", destination: URL(string: "https://fitbit.google.com/auth/signup")!)
            case .failed(.enableAPI):
                if let url = connection.personalServicesURL(for: [.fitbit]) {
                    Text("Enable the Google Health API in the project that supplied your setup file, then refresh Fitbit.")
                    Link("Enable Google Health API", destination: url)
                } else {
                    Text("Ask the Sakina publisher to enable the Google Health API, then refresh Fitbit.")
                }
            case .failed(.restricted):
                Text("Ask the Google project owner or your account administrator to check access to the Google Health activity and fitness scope. Refresh Fitbit once access is available.")
                Link("Google Health access requirements", destination: URL(string: "https://developers.google.com/health/setup")!)
            case .failed(.fitbitPreviewRestricted):
                Text("Google says this account is ineligible for private preview access. Ask the project owner about eligibility, then refresh Fitbit after Google grants access.")
                Link("Google Health access errors", destination: URL(string: "https://developers.google.com/health/reference/rest/Shared.Types/errors")!)
            case .failed(.missingPermission), .failed(.reconnect), .failed(.denied):
                Text("Reconnect Fitbit in Settings and approve read access to activity and fitness.")
            case .failed(.forbidden):
                Text("In the Google Health phone app, check that you used Sign in with Google for this account. Then refresh Fitbit.")
                Link("Google Health connection help", destination: URL(string: "https://developers.google.com/health/troubleshooting")!)
            case .failed(let error): Text(error.localizedDescription)
            case .needsConsent: Text("Connect Fitbit and allow Google to share activity and fitness data.")
            case .disconnected: EmptyView()
            }
            if let date = connection.fetched[.fitbit] {
                Text("Last successful check · " + date.formatted(date: .abbreviated, time: .shortened))
                    .font(.caption).foregroundStyle(.secondary)
            }
        }.font(.callout).fixedSize(horizontal: false, vertical: true)
    }
}

@MainActor
struct FitbitSetupView: View {
    @EnvironmentObject private var summaries: ConnectionSummaryStore
    @ObservedObject var connection: GoogleConnection
    @State private var removing = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            FitbitStatusView(connection: connection)
            Text("Show today’s steps from your Fitbit tracker on Today.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if !connection.authorized.contains(.fitbit) {
                Text("Sign in to the Google Health mobile app with the Google account you’ll use here. Move your existing Fitbit account in the app if prompted.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Link("Set up Google Health", destination: URL(string: "https://fitbit.google.com/auth/signup")!)
                    .buttonStyle(.plain).foregroundStyle(.tint).underline()
                if !connection.connected.isEmpty {
                    Text("Choose the same Google account to keep your existing Google connections.")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            if connection.configured && connection.failures[.fitbit] != .enableAPI {
                GoogleProjectServicesView(connection: connection, sources: [.fitbit])
            }
            if let status = connection.busy {
                HStack {
                    ProgressView().controlSize(.small)
                    Text(status).font(.callout)
                    Button("Cancel", action: connection.cancel)
                }
            } else if connection.configured {
                HStack {
                    if connection.authorized.contains(.fitbit) {
                        Button("Refresh Fitbit", action: connection.refreshFitbit)
                            .buttonStyle(.borderedProminent)
                        Button("Reconnect Fitbit") { connection.connectAdditional(.fitbit) }
                        Button("Remove Fitbit…") { removing = true }
                    } else {
                        Button("Connect Fitbit") { connection.connectAdditional(.fitbit) }
                            .buttonStyle(.borderedProminent)
                            .accessibilityIdentifier("fitbit.connect")
                    }
                }
            } else if !connection.hasSavedClient {
                GoogleSetupOptions(connection: connection, sources: [.fitbit])
            }
            if let message = connection.message { Text(message).font(.callout) }
            if connection.fitbitStatus == .verified { ConnectionSummaryView(store: summaries, source: "fitbit") }
            ModuleHelpButton(moduleID: "fitbit")
            Text("Sakina’s use of Google Health data follows Google’s [Limited Use requirements](https://developers.google.com/health/policies/health-api-developer-user-data-policy).")
                .font(.caption).foregroundStyle(.secondary)
        }
        .confirmationDialog("Remove Fitbit?", isPresented: $removing) {
            Button("Remove Fitbit", role: .destructive) { connection.removeAdditional(.fitbit) }
        } message: {
            Text(connection.authorized == [.fitbit]
                ? "This clears Fitbit from Sakina and revokes its Google access."
                : "Google will ask you to confirm access for your remaining sources.")
        }
    }
}

@MainActor
struct FitbitTodayView: View {
    @ObservedObject var connection: GoogleConnection
    @EnvironmentObject private var summaries: ConnectionSummaryStore

    var body: some View {
        if connection.authorized.contains(.fitbit) {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Label("Fitbit activity", systemImage: "figure.walk").font(.headline)
                    Spacer()
                    Button("Refresh Fitbit", action: connection.refreshFitbit)
                        .controlSize(.small).disabled(connection.busy != nil)
                }
                FitbitStatusView(connection: connection)
                if connection.fitbitStatus == .verified {
                    ConnectionSummaryView(store: summaries, source: "fitbit")
                }
            }
            .accessibilityIdentifier("fitbit.today")
            .onReceive(NotificationCenter.default.publisher(for: .NSCalendarDayChanged)) { _ in connection.refreshFitbit() }
        }
    }
}
