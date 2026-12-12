import AppKit
import SwiftUI

extension View {
    @MainActor
    func sakinaError(_ model: AppModel, inSetup: Bool) -> some View {
        alert("Sakina", isPresented: Binding(
            get: { model.error != nil && model.showSetup == inSetup },
            set: { if !$0 { model.error = nil } }
        )) {
            if model.offerPlanUsage {
                Button("Manage ChatGPT usage") { NSWorkspace.shared.open(ChatGPTConnection.usageURL) }
            }
            Button("OK", role: .cancel) { model.error = nil }
        } message: {
            Text(model.error ?? "")
        }
    }
}

@MainActor
struct SetupView: View {
    @ObservedObject var model: AppModel
    var vaultOnly = false
    var hasWorkspaceSources = false
    @EnvironmentObject private var apple: AppleAgenda
    @EnvironmentObject private var google: GoogleConnection
    @EnvironmentObject private var news: NewsDesk
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.colorScheme) private var scheme
    @EnvironmentObject private var canvas: CanvasConnection
    @AppStorage(HermesRuntime.preference) private var hermesEnabled = false
    @State private var obsidianFound = false
    @State private var discovered = false
    @State private var connection: FirstConnection?
    @State private var creating = false
    @State private var vaultTitle = ""
    @State private var chosen: URL?
    @FocusState private var naming: Bool

    private var selected: URL? {
        if let chosen, model.discoveredVaults.contains(chosen) { return chosen }
        return model.discoveredVaults.first
    }

    var body: some View {
        ScrollViewReader { proxy in
          GeometryReader { geo in
            if vaultOnly {
                ScrollView { vaultChoices.padding(24) }
            } else if let connection {
                ScrollView {
                    ConnectionDetail(selection: connection, model: model) { self.connection = nil }
                        .padding(32).frame(maxWidth: 760).frame(maxWidth: .infinity)
                }
            } else if geo.size.width >= 820 {
                HStack(spacing: 0) {
                    landscape(compact: false)
                        .frame(width: min(geo.size.width * 0.40, 560))
                    ScrollView {
                        choices(proxy)
                            .padding(.horizontal, 36)
                            .padding(.top, geo.size.height >= 720 ? 54 : 30)
                            .padding(.bottom, 30)
                            .frame(maxWidth: 620)
                            .frame(minHeight: geo.size.height, alignment: .top)
                            .frame(maxWidth: .infinity)
                    }
                }
            } else {
                ScrollView {
                    VStack(spacing: 0) {
                        landscape(compact: true).frame(height: 195)
                        choices(proxy).padding(24)
                    }
                }
            }
          }
        }
        .frame(minWidth: 540, minHeight: 420)
        .background(scheme == .dark ? Color(red: 0.060, green: 0.093, blue: 0.122) : Color(red: 0.975, green: 0.973, blue: 0.956))
        .onAppear(perform: discover)
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in discover() }
        .sakinaError(model, inSetup: true)
    }

    private func landscape(compact: Bool) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            if !compact { Spacer() }
            Text("Welcome to Sakina.")
                .font(.system(size: compact ? 38 : 57, weight: .regular, design: .serif))
                .tracking(-2)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
            VStack(alignment: .leading, spacing: 6) {
                Text("Your life is personal. Keep your AI that way.")
                    .font(.system(size: compact ? 16 : 19, weight: .medium))
                Text("It starts on your Mac. You decide what goes anywhere else.")
                    .font(.system(size: compact ? 15 : 17))
            }
                .foregroundStyle(.white.opacity(0.90))
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 470, alignment: .leading)
        }
        .padding(compact ? 24 : 36)
        .padding(.bottom, compact ? 0 : 24)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
        .foregroundStyle(.white)
        .background {
            GeometryReader { geo in
                Image("Moonlake").resizable().scaledToFill()
                    .frame(width: geo.size.width, height: geo.size.height)
                    .clipped().accessibilityHidden(true)
                    .overlay(LinearGradient(colors: [.black.opacity(0.03), .black.opacity(0.06), .black.opacity(0.72)], startPoint: .top, endPoint: .bottom))
            }
        }
    }

    private func choices(_ proxy: ScrollViewProxy) -> some View {
        VStack(alignment: .leading, spacing: 21) {
            VStack(alignment: .leading, spacing: 9) {
                Text("Make Today yours.")
                    .font(.system(size: 31, weight: .semibold, design: .rounded))
                    .accessibilityAddTraits(.isHeader)
                Text("Start with a morning brief. Make a plan for the day. Walk into your next meeting or class ready.")
                    .foregroundStyle(.secondary)
            }
            Button(hasWorkspaceSources ? "Open Today" : "Try a fictional example day") {
                model.samples = !hasWorkspaceSources
                model.showSetup = false
            }
            .controlSize(.large).buttonStyle(.borderedProminent).accessibilityIdentifier("welcome.today")
            if discovered {
                VStack(alignment: .leading, spacing: 5) {
                    HStack {
                        Label(HermesRuntime.available ? (hermesEnabled ? "Hermes is on" : "Hermes is available and off") : "Hermes tools unavailable on this Mac",
                              systemImage: "puzzlepiece.extension").font(.callout)
                            .accessibilityIdentifier("welcome.hermesStatus")
                        if HermesRuntime.available {
                            Button("Manage") { connection = .hermes }.buttonStyle(.borderless)
                                .accessibilityLabel("Manage optional Hermes tools")
                        }
                    }
                    Button { connection = .canvas } label: {
                        Text(canvas.connected ? "Manage your Canvas connection" : "Use Canvas for school? Try a course")
                    }.buttonStyle(.borderless).accessibilityIdentifier("welcome.canvas")
                }
            }
            WelcomeAssistantView(model: model, hasVault: model.vaultName != nil,
                                 hasCalendar: apple.enabled || google.connected.contains(.calendar),
                                 hasNews: !news.subscribed.isEmpty) { next in
                switch next {
                case .calendar: connection = .calendar
                case .news: connection = .news
                case .notes: proxy.scrollTo("welcome-vault", anchor: .center)
                }
            }
            VStack(alignment: .leading, spacing: 10) {
                Label("Your vault", systemImage: "folder").font(.headline)
                if model.vaultName == nil {
                    Text(obsidianFound ? "Obsidian is here. Connect a vault to see your recent notes and save tasks there." : "Choose a folder for the notes and tasks you want to keep together.")
                        .foregroundStyle(.secondary)
                }
                vaultChoices
            }
            .padding(16)
            .background(.primary.opacity(scheme == .dark ? 0.06 : 0.035), in: RoundedRectangle(cornerRadius: 16))
            .id("welcome-vault")
            VStack(alignment: .leading, spacing: 8) {
                Text("Set up your connections").font(.headline)
                Text("Use your calendar to find time, your tasks to make a plan, and your notes to prepare for a meeting.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                if discovered {
                    ForEach(FirstConnection.welcome) { item in
                        Button {
                            connection = item
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: item.icon).font(.title3).frame(width: 26).foregroundStyle(.secondary)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(item.rawValue).fontWeight(.medium)
                                    Text(item.detail).font(.callout).foregroundStyle(.secondary)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                                Spacer()
                                Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                            }.padding(.vertical, 5).contentShape(Rectangle())
                        }.buttonStyle(.plain).accessibilityIdentifier("welcome.module." + String(describing: item))
                        if item != .news { Divider() }
                    }
                }
            }
        }
    }

    @ViewBuilder private var vaultChoices: some View {
        VStack(alignment: .leading, spacing: 13) {
            if let vault = model.vaultName {
                Label(vault, systemImage: "folder.badge.checkmark")
                    .font(.title3.weight(.semibold))
                if let location = model.vaultLocation {
                    Text(location).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                }
                HStack {
                    if model.canOpenVaultInObsidian {
                        Button("Open in Obsidian", action: model.openVaultInObsidian)
                    }
                    Button("Disconnect vault", action: model.disconnectVault)
                }.controlSize(.small)
            } else if creating {
                Text("Name your new vault").font(.headline)
                TextField("Vault name", text: $vaultTitle, prompt: Text("e.g. Field Notes"))
                    .textFieldStyle(.roundedBorder).controlSize(.large)
                    .focused($naming)
                    .onSubmit(createVault)
                    .accessibilityIdentifier("welcome.vaultName")
                Text("Choose the location next. Sakina will create the folder there.")
                    .font(.callout).foregroundStyle(.secondary)
                HStack {
                    Button("Choose location…", action: createVault)
                        .disabled(vaultTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        .accessibilityIdentifier("welcome.createLocation")
                    Button("Back") { creating = false }.buttonStyle(.borderless)
                }
            } else {
                if let selected {
                    Text("Found in Obsidian").font(.callout).foregroundStyle(.secondary)
                    Picker("Vault", selection: Binding(get: { selected }, set: { chosen = $0 })) {
                        ForEach(model.discoveredVaults, id: \.self) { url in
                            Text(model.discoveredVaults.filter { $0.lastPathComponent == url.lastPathComponent }.count > 1
                                 ? url.abbreviatedPath : url.lastPathComponent).tag(url)
                        }
                    }
                    .labelsHidden().controlSize(.large)
                    Button("Connect this vault…") { model.connectVault(selected) }
                        .buttonStyle(.borderedProminent)
                        .accessibilityIdentifier("welcome.connectSuggested")
                    Text("macOS will ask you to allow access to this folder.").font(.caption).foregroundStyle(.secondary)
                    Divider()
                } else if model.vaultRegistryState == .needsPermission && obsidianFound {
                    Text("Sakina can look up your vault names in Obsidian. You choose which folder to open.")
                        .font(.callout).foregroundStyle(.secondary)
                    Button("Find my Obsidian vaults…", action: model.requestVaultListAccess)
                }
                HStack(spacing: 12) {
                    Button("Create a new vault") {
                        creating = true
                        naming = true
                    }.accessibilityIdentifier("welcome.create")
                    Button("Choose a folder…") { model.connectVault() }
                        .accessibilityIdentifier("welcome.browse")
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func createVault() {
        guard !vaultTitle.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        model.createVault(named: vaultTitle)
        if model.vaultName != nil { creating = false }
    }

    private func discover() {
        obsidianFound = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "md.obsidian") != nil
        model.refreshDiscoveredVaults()
        withAnimation(reduceMotion ? nil : .easeOut(duration: 0.35)) { discovered = true }
    }
}

private extension URL {
    var abbreviatedPath: String { (path as NSString).abbreviatingWithTildeInPath }
}
