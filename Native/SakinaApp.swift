import SwiftUI

#if !SAKINA_APP_TESTING
@main
#endif
struct SakinaApp: App {
    @StateObject private var model = AppModel()
    @StateObject private var rhythm = RhythmStore()
    @StateObject private var reminders = AppleReminders()
    @StateObject private var google = GoogleConnection()
    @StateObject private var news = NewsDesk()
    @StateObject private var apple = AppleAgenda()
    @StateObject private var summaries = ConnectionSummaryStore()
    @StateObject private var canvas = CanvasConnection()
    @StateObject private var trello = TrelloConnection()
    @StateObject private var tiller = TillerConnection()
    @Environment(\.scenePhase) private var phase
    @AppStorage("daybook.menuBar") private var showDaybookTimer = false

    init() { DaybookAutomation.start() }

    var body: some Scene {
        Window("Sakina", id: "main") {
            RootView(model: model)
                .environmentObject(rhythm).environmentObject(reminders).environmentObject(canvas)
                .environmentObject(google).environmentObject(news).environmentObject(apple)
                .environmentObject(model).environmentObject(trello).environmentObject(summaries).environmentObject(tiller)
                .preferredColorScheme(model.light ? .light : .dark)
                .onChange(of: phase) { _, state in
                    if state == .active { model.refresh() }
                }
        }
        .defaultSize(width: 1120, height: 780)
        .commands {
            CommandGroup(after: .appSettings) {
                Button("Sakina Settings…") { NotificationCenter.default.post(name: .sakinaSettings, object: nil) }
                    .keyboardShortcut(",", modifiers: .command)
                Button("Refresh Today") { model.refresh(); rhythm.refreshBrief() }
                    .keyboardShortcut("r", modifiers: .command)
            }
        }

        MenuBarExtra("Daybook timer", systemImage: "timer", isInserted: $showDaybookTimer) {
            DaybookMenuTimer()
        }

        Window("Module help", id: "module-help") {
            ModuleHelpView()
                .environmentObject(model).environmentObject(google).environmentObject(tiller).environmentObject(trello)
                .environmentObject(news).environmentObject(canvas).environmentObject(reminders).environmentObject(apple)
                .frame(minWidth: 500, minHeight: 420)
                .preferredColorScheme(model.light ? .light : .dark)
        }
        .defaultSize(width: 660, height: 650)
    }
}

extension Notification.Name { static let sakinaSettings = Notification.Name("sakina.openSettings") }

private struct DaybookMenuTimer: View {
    @ObservedObject private var store = DaybookStore.shared
    @Environment(\.openWindow) private var openWindow
    var body: some View {
        if store.loadIssue != nil {
            Text("Daybook journal unavailable")
        } else if let fast = store.journal.activeFast {
            let start = Date(timeIntervalSince1970: Double(fast.startEpochMillis) / 1000)
            Text("Started " + start.formatted(date: .abbreviated, time: .shortened))
            Text("Goal " + start.addingTimeInterval(Double(fast.targetSeconds)).formatted(date: .abbreviated, time: .shortened))
        } else {
            Text("No fast running")
            Button("Start " + store.journal.settings.plan.label) { store.change { try $0.startFast() } }
        }
        Button("Open Daybook") {
            openWindow(id: "main")
            NSApp.activate(ignoringOtherApps: true)
            DispatchQueue.main.async { NotificationCenter.default.post(name: .sakinaDaybook, object: nil) }
        }
    }
}

extension Notification.Name { static let sakinaDaybook = Notification.Name("sakina.openDaybook") }
