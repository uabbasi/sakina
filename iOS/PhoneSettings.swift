import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

struct PhoneSettings: View {
    @EnvironmentObject private var phone: PhoneWorkspace
    @EnvironmentObject private var agenda: AppleAgenda
    @EnvironmentObject private var reminders: AppleReminders
    @Environment(\.dismiss) private var dismiss
    @State private var chooseFolder = false
    @State private var problem: String?

    var body: some View {
        Form {
            Section("Notes folder") {
                Text(phone.vaultName)
                Button("Choose a folder in Files…") { chooseFolder = true }
                if phone.external || phone.snapshot?.vaultReady != true {
                    Button("Use the Sakina folder on this iPhone") {
                        do { try phone.useLocalFolder(); problem = nil } catch { problem = error.localizedDescription }
                    }
                }
                if let problem { Text(problem) }
            }
            Section("Apple Calendar") {
                if agenda.enabled { Button("Disconnect Calendar", action: agenda.disconnect) }
                else { Button("Connect Apple Calendar") { Task { await agenda.connect() } }.disabled(agenda.requesting) }
                if !agenda.message.isEmpty { Text(agenda.message) }
            }
            Section("Apple Reminders") {
                if reminders.choosingList {
                    Picker("List", selection: Binding(get: { reminders.selectedListID }, set: reminders.selectList)) {
                        Text("Choose a list").tag(String?.none)
                        ForEach(reminders.lists) { list in Text(list.name).tag(Optional(list.id)) }
                    }
                    Button("Disconnect Reminders", action: reminders.disconnect)
                } else {
                    Button("Connect Apple Reminders") { Task { await reminders.connect() } }.disabled(reminders.requesting)
                }
                if !reminders.message.isEmpty { Text(reminders.message) }
            }
            Section("AI & cloud activity") {
                NavigationLink("Inspect activity and prompts") {
                    ScrollView { AIActivityView(activity: .shared).padding() }.navigationTitle("Activity")
                }
            }
            Section("Mac workspace") {
                NavigationLink("Paired Mac workspace") { MacTasksView() }
                Text("Mac integrations, downloaded models and scheduled jobs run in Sakina on your Mac.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
        }
        .navigationTitle("Settings")
        .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        .fileImporter(isPresented: $chooseFolder, allowedContentTypes: [.folder]) { result in
            do { try phone.connect(result.get()); problem = nil }
            catch { if (error as NSError).code != NSUserCancelledError { problem = error.localizedDescription } }
        }
    }
}
