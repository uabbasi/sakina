import AppKit
import CoreImage.CIFilterBuiltins
import SakinaCore
import SwiftUI

struct CoachChannelsSettings: View {
    @ObservedObject var channels: CoachChannels
    let coaches: [CoachProfile]
    @State private var selected = Messenger.signal
    @State private var requested = ""
    @State private var credential = ""

    private var realCoaches: [CoachProfile] { coaches.filter { !$0.example } }
    private var target: String {
        if let bound = channels.routeCoach(selected) { return bound }
        return realCoaches.first(where: { $0.id == requested })?.id ?? realCoaches.first?.id ?? ""
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            Picker("Messaging app", selection: $selected) {
                ForEach(Messenger.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("coach.messaging.channel")
            .onChange(of: selected) { _, _ in credential = "" }

            Text(details).font(.callout).foregroundStyle(.secondary)
            if realCoaches.isEmpty {
                Text("Leave the example workspace and choose a conversation to connect.")
            } else if channels.routeCoach(selected) == nil || realCoaches.contains(where: { $0.id == target }) {
                Picker("Receive questions for", selection: Binding(get: { target }, set: { requested = $0 })) {
                    ForEach(realCoaches) { Text($0.title + " · " + $0.source).tag($0.id) }
                }
                .disabled(channels.routeCoach(selected) != nil).accessibilityIdentifier("coach.messaging.coach")
            }
            if channels.routeCoach(selected) != nil {
                if selected == .signal, let uri = channels.signalQR, let image = qr(uri) {
                    Image(nsImage: image).interpolation(.none).resizable().frame(width: 200, height: 200)
                        .padding(12).background(.white)
                        .accessibilityLabel("Signal QR code for linking Sakina to your phone")
                }
                if let code = channels.pairingCode[selected] {
                    Text(code).font(.body.monospaced()).textSelection(.enabled)
                        .accessibilityLabel("Pairing code, " + code)
                }
                Button("Disconnect " + selected.rawValue) { channels.disconnect(selected) }
                    .accessibilityIdentifier("coach.messaging.disconnect")
            } else if selected == .signal && !CoachSignal.available {
                Text(MessengerError.unavailable.localizedDescription)
            } else if !realCoaches.isEmpty {
                if selected != .signal {
                    SecureField(selected == .telegram ? "Telegram bot token" : "WhatsApp agent API key", text: $credential)
                        .textFieldStyle(.roundedBorder).accessibilityIdentifier("coach.messaging.key")
                }
                Button(selected == .signal ? "Link Signal" : "Pair " + selected.rawValue) {
                    channels.connect(selected, coach: target, credential: credential)
                    credential = ""
                }
                .disabled(target.isEmpty || (selected != .signal && credential.isEmpty))
                .accessibilityIdentifier("coach.messaging.connect")
            }
            if let status = channels.status[selected] {
                Text(status).font(.callout).textSelection(.enabled).accessibilityIdentifier("coach.messaging.status")
            }
            Text("Questions arrive in your selected conversation while Sakina is open. You choose which questions to ask and review each reply before sending.")
                .font(.callout).foregroundStyle(.secondary)
        }
    }

    private var details: String {
        switch selected {
        case .signal: "Signal is built in. Link your phone, then write /ask followed by your question in Note to Self. Signal delivers account traffic to the linked device. Sakina keeps only those questions. You can also remove Sakina in Signal’s Linked devices."
        case .telegram: "Create a dedicated bot with @BotFather and enter its token. Pair your own private chat using the code below. Telegram handles bot chats on its servers."
        case .whatsApp: "In WhatsApp, open Settings → Agents, create an agent, then copy its API key from Chat info. Agent chats are available on eligible accounts and WhatsApp processes their contents."
        }
    }

    private func qr(_ uri: String) -> NSImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(uri.utf8)
        guard let image = filter.outputImage, let cg = CIContext().createCGImage(image, from: image.extent) else { return nil }
        return NSImage(cgImage: cg, size: image.extent.size)
    }
}
