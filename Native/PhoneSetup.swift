import AppKit
import SakinaCore
import SwiftUI

@MainActor
enum TailscaleClient {
    // Finder and Launch Services also know about copies in Downloads and on
    // mounted installers. Resolve only an installed client for the handoff.
    static var app: URL? {
        let ids = ["io.tailscale.ipn.macos", "io.tailscale.ipn.macsys"]
        let directories = [URL(fileURLWithPath: "/Applications", isDirectory: true),
                           VaultSetup.accountHome?.appendingPathComponent("Applications", isDirectory: true)].compactMap { $0 }
        return directories.map { $0.appendingPathComponent("Tailscale.app") }.first { url in
            Bundle(url: url)?.bundleIdentifier.map(ids.contains) == true
        }
    }

    static var executable: URL? {
        if let app, let executable = Bundle(url: app)?.executableURL,
           FileManager.default.isExecutableFile(atPath: executable.path) { return executable }
        return ["/opt/homebrew/bin/tailscale", "/usr/local/bin/tailscale"]
            .first(where: FileManager.default.isExecutableFile(atPath:))
            .map { URL(fileURLWithPath: $0) }
    }

}

@MainActor
struct PhoneSetupView: View {
    @ObservedObject var model: AppModel
    var sections: [CoachProfile] = []
    @State private var request: String?
    @State private var message: String?
    @State private var existingAddress = ""
    @State private var existingAccount = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Connect your phone").font(.title2.weight(.semibold)).accessibilityAddTraits(.isHeader)
            if model.phoneActive {
                pairing
                if !sections.isEmpty {
                    Text("Include on my paired phone").font(.headline)
                    Text("Choose the summaries your phone can read and ask about. Answers use the sources on this Mac. Refresh your phone after changing access.")
                        .font(.callout).foregroundStyle(.secondary)
                    if model.ai.route.allowsCloud && model.chatGPT.activeAccount?.canUsePlan == true {
                        Toggle("Allow reviewed ChatGPT questions from paired phones", isOn: $model.phoneShareCloud)
                        Text("Each send requires the exact message and account to be reviewed on your phone. Choose Ask my notes below to enable it.")
                            .font(.caption).foregroundStyle(.secondary)
                    }
                    Toggle("Include saved coach reflections from my vault", isOn: $model.phoneShareMemory)
                    ForEach(sections) { section in
                        Toggle(section.title + " · " + (section.example ? "Fictional example" : section.source), isOn: Binding(
                            get: { model.phoneSharedScopes.contains(section.scope) },
                            set: { included in
                                if included { model.phoneSharedScopes.insert(section.scope) }
                                else { model.phoneSharedScopes.remove(section.scope) }
                            }
                        ))
                        if section.id == "paired-vault" { Text(section.subtitle).font(.caption).foregroundStyle(.secondary) }
                    }
                }
            } else if model.phoneStarting {
                ProgressView("Preparing the phone connection…")
            } else {
                statusLine
                if model.vaultName == nil {
                    Text("Choose a notes folder before connecting your phone.").foregroundStyle(.secondary)
                    Button("Choose a folder") { model.showSetup = true }
                } else if TailscaleClient.executable != nil {
                    setupActions
                }
            }
            if let message { Text(message).font(.callout).foregroundStyle(.secondary) }
        }
    }

    @ViewBuilder private var statusLine: some View {
        if TailscaleClient.executable != nil {
            Label("Tailscale is installed", systemImage: "checkmark.circle")
            Text("When you connect, Sakina’s helper finds this Mac’s private address and signed-in account. Sign in to the same account on your phone.")
                .foregroundStyle(.secondary)
        } else {
            Text("Install Tailscale on your Mac and phone to reach Today privately.")
            Link("Get Tailscale for Mac", destination: URL(string: "https://tailscale.com/download/mac")!)
        }
    }

    @ViewBuilder private var setupActions: some View {
        if request == nil {
            Text("The setup command opens a private link while Sakina and Terminal are running. Tailscale may ask you to approve HTTPS.")
                .font(.callout).foregroundStyle(.secondary)
            Button("Copy setup command and open Terminal", action: openTerminal)
                .buttonStyle(.borderedProminent)
        } else {
            Text("Paste the command in Terminal and press Return. Come back here when Terminal says the details are ready.")
            Button("Use copied details", action: useDetails).buttonStyle(.borderedProminent)
            Button("Copy setup command again", action: openTerminal).buttonStyle(.link)
        }
        DisclosureGroup("Use a private link you already set up") {
            VStack(alignment: .leading, spacing: 8) {
                Text("Use a private Tailscale Serve link that already forwards to Sakina on port 47832.")
                    .font(.callout).foregroundStyle(.secondary)
                TextField("Private HTTPS address", text: $existingAddress)
                TextField("Tailscale account", text: $existingAccount)
                Button("Use this link") {
                    message = nil
                    model.sharePhone(origin: existingAddress.trimmingCharacters(in: .whitespacesAndNewlines),
                                     owner: existingAccount.trimmingCharacters(in: .whitespacesAndNewlines))
                }
                .disabled(existingAddress.isEmpty || existingAccount.isEmpty)
            }.textFieldStyle(.roundedBorder).padding(.top, 6)
        }
        .font(.callout)
    }

    @ViewBuilder private var pairing: some View {
        if let seen = model.lastBrowserRead {
            Label("Your phone opened Today at " + seen.formatted(date: .omitted, time: .shortened),
                  systemImage: "checkmark.circle")
        }
        ForEach(model.phoneDevices) { device in
            HStack {
                Text(device.label + " · " + device.pairedAt.formatted(date: .omitted, time: .shortened))
                Button("Remove access") { model.revokePhone(device.id) }
            }
        }
        if let address = model.phoneAddress, let code = model.phoneCode {
            Label("Sakina is ready on this Mac.", systemImage: "desktopcomputer")
            Text("If you used Terminal, check its HTTPS status. Connect your phone to Tailscale, open this address in your browser and enter the code.")
            Text(address).textSelection(.enabled).font(.callout)
            HStack {
                Text(code).font(.system(.title3, design: .monospaced).weight(.semibold)).textSelection(.enabled)
                Button("Copy address") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(address, forType: .string)
                }
            }
            Button("Get a new code") { model.renewPhoneCode() }
            Text("Waiting for your phone. The code is good for ten minutes. Keep this Mac awake and Sakina open.")
                .font(.callout).foregroundStyle(.secondary)
        }
        if model.phoneCode == nil { Button("Pair another phone") { model.renewPhoneCode() } }
        Button("Stop sharing") { model.stopPhone(); request = nil; message = nil }
    }

    private func openTerminal() {
        guard let script = PhoneServer.setupScript, let client = TailscaleClient.executable,
              let terminal = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Terminal")
        else { message = "The setup command or Terminal could not be found on this Mac."; return }
        let id = UUID().uuidString
        let arguments = ["/bin/bash", script.path, "connect", client.path, String(ProcessInfo.processInfo.processIdentifier), id]
        let command = arguments.map { "'" + $0.replacingOccurrences(of: "'", with: "'\\''") + "'" }.joined(separator: " ")
        NSPasteboard.general.clearContents()
        guard NSPasteboard.general.setString(command, forType: .string) else { message = "Could not copy the setup command."; return }
        request = id
        message = nil
        NSWorkspace.shared.open(terminal)
    }

    private func useDetails() {
        do {
            let details = try PhoneSetupDetails.read(NSPasteboard.general.string(forType: .string), request: request)
            request = nil
            message = nil
            model.sharePhone(origin: details.origin, owner: details.owner)
        } catch PhoneSetupDetails.ReadError.expired {
            request = nil
            message = "These details expired after two minutes. Copy a new setup command and run it in Terminal."
        } catch {
            message = "The connection details aren’t on the clipboard yet. Check the message in Terminal and try again."
        }
    }
}
