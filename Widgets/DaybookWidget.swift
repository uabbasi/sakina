import SwiftUI
import WidgetKit

private struct TimerEntry: TimelineEntry {
    let date: Date
    let state: DaybookTimerState?
}

private struct TimerProvider: TimelineProvider {
    func placeholder(in context: Context) -> TimerEntry {
        TimerEntry(date: .now, state: .init(start: .now.addingTimeInterval(-3600), target: 16 * 3600))
    }

    func getSnapshot(in context: Context, completion: @escaping (TimerEntry) -> Void) {
        completion(context.isPreview ? placeholder(in: context) : TimerEntry(date: .now, state: DaybookTimerState.read()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<TimerEntry>) -> Void) {
        let now = Date()
        let state = DaybookTimerState.read()
        var entries = [TimerEntry(date: now, state: state)]
        if let state, let start = state.start, start.addingTimeInterval(state.target) > now {
            entries.append(TimerEntry(date: start.addingTimeInterval(state.target), state: state))
        }
        completion(Timeline(entries: entries, policy: .after(now.addingTimeInterval(3600))))
    }
}

private struct TimerFace: View {
    let entry: TimerEntry
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Label("Daybook", systemImage: "book.pages").font(.caption.weight(.semibold))
            if let state = entry.state, let start = state.start {
                let end = start.addingTimeInterval(state.target)
                if entry.date < end {
                    Text(timerInterval: start...end, countsDown: true).font(.title2.monospacedDigit())
                    Text("Until your fasting goal").font(.caption)
                } else {
                    Text("Goal reached").font(.headline)
                    Text(start, style: .timer).font(.caption.monospacedDigit())
                }
            } else if entry.state != nil {
                Text("Ready to start").font(.headline)
                Text("Open your fasting timer").font(.caption)
            } else {
                Text("Open Daybook").font(.headline)
                Text("Turn on the timer widget in Daybook settings.").font(.caption)
            }
        }
        .privacySensitive()
        .frame(maxWidth: .infinity, alignment: .leading)
        .containerBackground(for: .widget) { Color(red: 0.12, green: 0.15, blue: 0.14) }
        .foregroundStyle(.white)
        .widgetURL(DaybookTimerState.address)
    }
}

private struct QuickEntry: TimelineEntry {
    let date = Date()
}
private struct QuickProvider: TimelineProvider {
    func placeholder(in context: Context) -> QuickEntry { QuickEntry() }
    func getSnapshot(in context: Context, completion: @escaping (QuickEntry) -> Void) { completion(QuickEntry()) }
    func getTimeline(in context: Context, completion: @escaping (Timeline<QuickEntry>) -> Void) {
        completion(Timeline(entries: [QuickEntry()], policy: .never))
    }
}

private struct QuickNoteWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "SakinaNewNote", provider: QuickProvider()) { _ in
            VStack(alignment: .leading, spacing: 8) {
                Image(systemName: "square.and.pencil").font(.title)
                Text("New note").font(.headline)
            }
            .foregroundStyle(Color(red: 0.6, green: 0.89, blue: 0.79))
            .containerBackground(for: .widget) { Color(red: 0.09, green: 0.15, blue: 0.18) }
            .widgetURL(URL(string: "sakina-rune://new-note"))
        }
        .configurationDisplayName("New note")
        .description("Start writing in Sakina.")
        #if os(iOS)
        .supportedFamilies([.systemSmall, .accessoryRectangular])
        #else
        .supportedFamilies([.systemSmall])
        #endif
    }
}

@main
struct SakinaWidgets: WidgetBundle {
    var body: some Widget {
        DaybookWidget()
        QuickNoteWidget()
    }
}

#if os(iOS)
import AppIntents

struct SaveQuickNote: AppIntent {
    static var title: LocalizedStringResource = "Save quick note"
    static var description = IntentDescription("Capture text on this device. If you connected a vault Inbox, Sakina files it the next time you open the app.")
    static var authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
    @Parameter(title: "Text") var text: String

    func perform() async throws -> some IntentResult & ProvidesDialog {
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              text.utf8.count <= 65536, !text.utf8.contains(0) else {
            throw $text.needsValueError("Enter a short plain text note.")
        }
        guard let group = DaybookTimerState.file?.deletingLastPathComponent() else {
            throw CocoaError(.fileWriteNoPermission)
        }
        var inbox = group.appendingPathComponent("QuickNotes", isDirectory: true)
        try FileManager.default.createDirectory(at: inbox, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try inbox.setResourceValues(values)
        let marker = group.appendingPathComponent("quick-note-route")
        let route = (try? String(contentsOf: marker, encoding: .utf8)).flatMap { UUID(uuidString: $0) }
        let prefix = route.map { $0.uuidString + "_" } ?? ""
        let file = inbox.appendingPathComponent(prefix + UUID().uuidString + ".md")
        try Data(text.utf8).write(to: file, options: [.atomic, .completeFileProtection])
        if route != nil {
            return .result(dialog: "Saved on this iPhone. Open Sakina to file it in your vault Inbox.")
        }
        return .result(dialog: "Saved in Sakina’s inbox on this iPhone.")
    }
}
#endif
struct DaybookWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: DaybookTimerState.kind, provider: TimerProvider()) { TimerFace(entry: $0) }
            .configurationDisplayName("Daybook timer")
            .description("Keep your fasting timer in view and open your journal.")
            .supportedFamilies([.systemSmall, .systemMedium])
    }
}
