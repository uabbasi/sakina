import EventKit
import SakinaCore
import SwiftUI

@main
struct SakinaPhoneApp: App {
    @StateObject private var phone = PhoneWorkspace()
    @StateObject private var agenda = AppleAgenda()
    @StateObject private var reminders = AppleReminders()
    @Environment(\.scenePhase) private var phase

    init() { DaybookAutomation.start() }

    var body: some Scene {
        WindowGroup {
            PhoneTabs()
                .environmentObject(phone)
                .environmentObject(agenda)
                .environmentObject(reminders)
                .task(id: ObjectIdentifier(phone.workspace)) { await phone.reload() }
                .onChange(of: phase) { _, next in
                    if next == .active {
                        agenda.refresh()
                        reminders.refresh()
                        Task { await phone.reload() }
                    }
                }
                .onReceive(NotificationCenter.default.publisher(for: .EKEventStoreChanged)) { _ in
                    agenda.refresh()
                    reminders.refresh()
                }
        }
        .backgroundTask(.appRefresh(DaybookAutomation.refreshID)) { await DaybookAutomation.backgroundRefresh() }
    }
}

private struct PhoneTabs: View {
    @EnvironmentObject var phone: PhoneWorkspace
    @State private var settings = false
    @State private var tab = 0

    var body: some View {
        TabView(selection: $tab) {
            NavigationStack {
                PhoneToday().toolbar {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button { settings = true } label: { Image(systemName: "gearshape") }.accessibilityLabel("Settings")
                    }
                }
            }.id(ObjectIdentifier(phone.workspace))
                .tabItem { Label("Today", systemImage: "sun.horizon") }.tag(0)
            NavigationStack { DaybookView() }
                .tabItem { Label("Daybook", systemImage: "book.pages") }.tag(1)
            NavigationStack { PhoneNotes() }.id(ObjectIdentifier(phone.workspace))
                .tabItem { Label("Notes", systemImage: "text.magnifyingglass") }.tag(2)
            NavigationStack { PhoneFinance() }
                .tabItem { Label("Finance", systemImage: "chart.bar") }.tag(3)
        }
        .onOpenURL { if $0 == DaybookTimerState.address { settings = false; tab = 1 } }
        .sheet(isPresented: $settings) { NavigationStack { PhoneSettings() } }
        .alert("Workspace", isPresented: Binding(get: { phone.problem != nil }, set: { if !$0 { phone.problem = nil } })) {
            Button("OK") { phone.problem = nil }
        } message: { Text(phone.problem ?? "") }
    }
}
