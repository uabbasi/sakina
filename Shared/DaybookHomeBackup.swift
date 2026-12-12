import SwiftUI
import SakinaCore

struct DaybookHomeBackupView: View {
    var export: () throws -> Data
    var restore: (Data) throws -> Void
    @AppStorage("daybook.home.address") private var address = ""
    @AppStorage("daybook.home.install") private var installID = ""
    @State private var listing: DaybookHomeListing?
    @State private var message = ""
    @State private var working = false
    @State private var confirming = false

    var body: some View {
        Section("Private backup server") {
            TextField("Private HTTPS address", text: $address)
                .disabled(working)
                .onChange(of: address) { _, _ in listing = nil; message = "" }
            Button("Check server") {
                run {
                    listing = nil
                    listing = try await DaybookHomeClient(address: address).listing()
                }
            }
            if let listing {
                Text("Signed in as " + listing.login)
                Button("Back up this journal…") { confirming = true }
                ForEach(listing.installs, id: \.id) { install in
                    ForEach(install.backups, id: \.name) { copy in
                        Button {
                            run {
                                let data = try await DaybookHomeClient(address: address).download(install: install.id, name: copy.name)
                                try restore(data)
                            }
                        } label: {
                            VStack(alignment: .leading) {
                                Text("Preview backup · " + copy.name)
                                Text([copy.platform ?? "Imported file", "\(copy.sessions) fasts", "\(copy.weights) weights", "\(copy.moodEntries ?? 0) mood entries"].joined(separator: " · "))
                                    .font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
                Button("Forget server") { address = ""; self.listing = nil }
            }
            if working { ProgressView() }
            if !message.isEmpty { Text(message).font(.callout) }
        }
        .disabled(working)
        .alert("Back up your journal to this server?", isPresented: $confirming) {
            Button("Cancel", role: .cancel) {}
            Button("Send backup") {
                guard let login = listing?.login else { return }
                run {
                    let client = try DaybookHomeClient(address: address)
                    let id = UUID(uuidString: installID) ?? UUID()
                    installID = id.uuidString
                    try await client.upload(export(), install: id, login: login)
                    message = "Backup saved and verified."
                    listing = try await client.listing()
                }
            }
        } message: {
            Text("Your fasting, weight, mood, goals and settings will be stored as readable JSON at " + address + " for " + (listing?.login ?? "") + ".")
        }
    }

    private func run(_ action: @escaping @MainActor () async throws -> Void) {
        guard !working else { return }
        working = true
        message = ""
        Task { @MainActor in
            defer { working = false }
            do { try await action() } catch { message = error.localizedDescription }
        }
    }
}
