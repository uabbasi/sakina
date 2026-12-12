import AppKit
import SakinaCore
import SwiftUI
import UniformTypeIdentifiers

@MainActor
struct TodayWatchSettings: View {
    @Binding var enabled: Bool
    @Binding var watchesCalendar: Bool
    @Binding var watchesTasks: Bool
    @Binding var watchesNotes: Bool
    let reset: () -> Void
    @AppStorage("rhythm.briefMinute") private var briefMinute = DailyRhythm.defaultBriefMinute
    @AppStorage("rhythm.showPlan") private var showPlan = true
    @AppStorage("rhythm.showPrep") private var showPrep = true
    @State private var exportError: String?

    var body: some View {
        Toggle("Prepare my day on this Mac", isOn: $enabled)
            .toggleStyle(.checkbox).accessibilityIdentifier("today-assistant.enabled")
        VStack(alignment: .leading, spacing: 15) {
            DatePicker("Morning brief time", selection: Binding(get: {
                let minute = min(1439, max(0, briefMinute))
                return Calendar.current.date(bySettingHour: minute / 60, minute: minute % 60, second: 0, of: .now) ?? .now
            }, set: { value in
                let parts = Calendar.current.dateComponents([.hour, .minute], from: value)
                briefMinute = (parts.hour ?? 7) * 60 + (parts.minute ?? 30)
            }), displayedComponents: .hourAndMinute).accessibilityIdentifier("rhythm.settings.time")
            Text("Sakina prepares the brief while it’s running. If your Mac is asleep or Sakina is closed, it catches up when you return.")
                .font(.callout).foregroundStyle(.secondary)
            Divider()
            Text("Sources for your brief, plan and prep").font(.headline)
            Toggle("My connected calendars", isOn: $watchesCalendar)
                .accessibilityIdentifier("today-assistant.watch.calendar")
            Toggle("My Sakina tasks and selected Reminders list", isOn: $watchesTasks)
                .accessibilityIdentifier("today-assistant.watch.tasks")
            Toggle("Related notes in my selected folder", isOn: $watchesNotes)
                .accessibilityIdentifier("today-assistant.watch.notes")
            Divider()
            Text("What appears on Today").font(.headline)
            Toggle("Show a suggested next step", isOn: $showPlan)
                .accessibilityIdentifier("rhythm.settings.plan")
            Toggle("Show matching notes within 30 minutes of a meeting", isOn: $showPrep)
                .accessibilityIdentifier("rhythm.settings.prep")
            HStack {
                Button("Export watch preferences…", action: export)
                Button("Reset watch preferences", action: reset)
            }
            if let exportError { Text(exportError).font(.callout) }
        }.toggleStyle(.checkbox)
    }

    private func export() {
        exportError = nil
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.json]
        panel.nameFieldStringValue = "Sakina Today preferences.json"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let settings: [String: Any] = ["briefMinute": briefMinute, "showPlan": showPlan, "showPrep": showPrep, "showOnToday": enabled, "watchCalendar": watchesCalendar,
                        "watchTasks": watchesTasks, "watchRecentNotes": watchesNotes]
        do {
            let data = try JSONSerialization.data(withJSONObject: settings, options: [.prettyPrinted, .sortedKeys])
            try data.write(to: url, options: .atomic)
        } catch {
            exportError = error.localizedDescription
        }
    }
}
