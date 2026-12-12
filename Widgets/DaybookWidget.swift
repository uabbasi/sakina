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

@main
struct DaybookWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: DaybookTimerState.kind, provider: TimerProvider()) { TimerFace(entry: $0) }
            .configurationDisplayName("Daybook timer")
            .description("Keep your fasting timer in view and open your journal.")
            .supportedFamilies([.systemSmall, .systemMedium])
    }
}
