import SakinaCore
import SwiftUI

@MainActor
struct RhythmCards: View {
    @ObservedObject var store: RhythmStore
    let model: AppModel
    let openHermes: () -> Void
    @State private var showBriefSources = false
    @State private var prepSource: URL?
    @State private var briefSource: URL?

    var body: some View {
        if let input = store.input, input.enabled {
            VStack(alignment: .leading, spacing: 16) {

                brief
                if !store.accepted.isEmpty { savedPlan }
                if let step = store.step { planStep(step) }
                if let next = store.next { prep(next) }
            }
            .onChange(of: store.next?.id) { _, _ in prepSource = nil }
        }
    }

    private var brief: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Morning brief", systemImage: "sunrise").font(.title3.weight(.semibold))
                Spacer()
                Button(store.brief == nil ? "Prepare now" : "Refresh", action: store.refreshBrief)
                    .accessibilityIdentifier("rhythm.brief.refresh")
            }
            if let brief = store.brief {
                Text("Prepared at " + RhythmStore.time(brief.prepared))
                    .font(.caption).foregroundStyle(.secondary).accessibilityIdentifier("rhythm.brief.time")
                Text(verbatim: brief.facts.map(\.sentence).joined(separator: " "))
                    .font(.system(size: 21, design: .serif)).fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled).accessibilityIdentifier("rhythm.brief.text")
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(brief.mode).font(.caption).foregroundStyle(.secondary).accessibilityIdentifier("rhythm.brief.mode")
                    if brief.facts.contains(where: { $0.source != nil }) {
                        Button(showBriefSources ? "Hide sources" : "See sources") { showBriefSources.toggle() }
                            .buttonStyle(.borderless).font(.callout).accessibilityIdentifier("rhythm.brief.evidence")
                        Button("Use a Hermes skill", action: openHermes)
                            .buttonStyle(.borderless).font(.callout).accessibilityIdentifier("rhythm.hermes")
                    }
                }
                if showBriefSources {
                    ForEach(Array(brief.facts.enumerated()), id: \.offset) { _, fact in
                        if let source = fact.source {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: source).font(.caption.weight(.semibold))
                                Text(verbatim: fact.detail ?? fact.sentence).font(.callout)
                                if let note = fact.note {
                                    sourceReader(note, selected: $briefSource, identifier: "rhythm.brief")
                                }
                            }
                        }
                    }
                }
            } else {
                let minute = min(1439, max(0, store.input?.briefMinute ?? DailyRhythm.defaultBriefMinute))
                if let scheduled = Calendar.current.date(bySettingHour: minute / 60, minute: minute % 60, second: 0, of: store.now) {
                    Text("Your brief is scheduled for " + RhythmStore.time(scheduled) + ".")
                        .foregroundStyle(.secondary).accessibilityIdentifier("rhythm.brief.time")
                }
            }
        }
        .padding(18).frame(maxWidth: .infinity, alignment: .leading)
        .background(.tint.opacity(0.08), in: RoundedRectangle(cornerRadius: 14))
        .accessibilityElement(children: .contain).accessibilityIdentifier("rhythm.brief")
    }

    private func planStep(_ step: RhythmStep) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Label("Make a plan", systemImage: "calendar.badge.plus").font(.headline)
            Text(verbatim: step.task.title).font(.system(size: 21, design: .serif))
            Text(verbatim: timeRange(step.start, step.end)).font(.callout.weight(.semibold))
            Text(verbatim: step.reason).font(.callout)
            if let due = step.task.due {
                let deadline = step.task.allDay ? due.formatted(date: .abbreviated, time: .omitted) :
                    due.formatted(date: .abbreviated, time: .shortened)
                Text(verbatim: step.task.source + " · Due " + deadline)
                    .font(.caption).foregroundStyle(.secondary)
            } else {
                Text(verbatim: step.task.source).font(.caption).foregroundStyle(.secondary)
            }
            if let boundary = step.boundary {
                Text(verbatim: boundary.source + " · " + RhythmStore.time(boundary.start) + " " + boundary.title)
                    .font(.caption).foregroundStyle(.secondary)
            } else {
                let providers = [store.input?.appleCalendar == true ? "Apple Calendar" : nil,
                                 store.input?.googleCalendar == true ? "Google Calendar" : nil].compactMap { $0 }
                Text(verbatim: store.input?.example == true ? "Example calendar" : providers.joined(separator: " · "))
                    .font(.caption).foregroundStyle(.secondary)
            }
            HStack {
                Button("Add to my day plan", action: store.acceptStep).accessibilityIdentifier("rhythm.plan.accept")
                Button("Dismiss", action: store.dismissStep).buttonStyle(.borderless).accessibilityIdentifier("rhythm.plan.dismiss")
            }
        }
        .padding(16).frame(maxWidth: .infinity, alignment: .leading)
        .background(.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 14))
        .accessibilityElement(children: .contain).accessibilityIdentifier("rhythm.plan")
    }

    private var savedPlan: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("Your day plan", systemImage: "checkmark.circle").font(.headline)
            ForEach(store.accepted, id: \.slot.taskKey) { item in
                Text(verbatim: timeRange(item.slot.start, item.slot.end) + " · " + item.task.title)
            }
            Text("Saved in Sakina on this Mac.").font(.caption).foregroundStyle(.secondary)
        }
        .padding(.horizontal, 4)
        .accessibilityElement(children: .contain).accessibilityIdentifier("rhythm.plan.saved")
    }

    private func prep(_ event: RhythmEvent) -> some View {
        let expanded = store.prepOpen || store.hasPrepInterrupt
        return VStack(alignment: .leading, spacing: 8) {
            Label(expanded ? "Meeting prep" : "Next commitment", systemImage: expanded ? "text.book.closed" : "calendar")
                .font(.headline)
            Text(verbatim: event.title).font(.system(size: 21, design: .serif))
            Text(verbatim: event.source + " · " + RhythmStore.time(event.start)).font(.callout).foregroundStyle(.secondary)
            if expanded {
                if !store.notes.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(store.notes) { note in
                            VStack(alignment: .leading, spacing: 3) {
                                if prepSource != note.url {
                                    Text(verbatim: RhythmStore.prepExcerpt(note.text))
                                        .font(.body).fixedSize(horizontal: false, vertical: true)
                                }
                                sourceReader(note, selected: $prepSource, identifier: "rhythm.prep")
                            }
                        }
                    }
                    .accessibilityElement(children: .contain).accessibilityIdentifier("rhythm.prep.evidence")
                } else if store.readingNotes {
                    Text("Checking your notes on this Mac…").font(.callout)
                } else if store.input?.watchesNotes == false {
                    Text("Watching notes is off.").font(.callout).foregroundStyle(.secondary)
                } else if store.input?.example == false && store.input?.vault == nil {
                    Text("Connect a notes folder to look for material about this event.").font(.callout).foregroundStyle(.secondary)
                    Button("Choose a notes folder") { model.connectVault() }
                } else {
                    Text("No closely matching note was found.").font(.callout).foregroundStyle(.secondary)
                }
                HermesMeetingPrep(rhythm: store, model: model, event: event)
            }
            HStack {
                if !expanded {
                    Button("Open prep", action: store.openPrep).accessibilityIdentifier("rhythm.prep.open")
                }
                if expanded {
                    Button("Dismiss", action: store.dismissPrep).buttonStyle(.borderless).accessibilityIdentifier("rhythm.prep.dismiss")
                }
            }
        }
        .padding(16).frame(maxWidth: .infinity, alignment: .leading)
        .background(.primary.opacity(0.04), in: RoundedRectangle(cornerRadius: 14))
        .accessibilityElement(children: .contain).accessibilityIdentifier("rhythm.prep")
    }

    private func sourceReader(_ note: Passage, selected: Binding<URL?>, identifier: String) -> some View {
        let open = selected.wrappedValue == note.url
        let example = store.input?.example == true
        return VStack(alignment: .leading, spacing: 8) {
            Button(open ? "Close source" : "Open source · " + note.title) {
                selected.wrappedValue = open ? nil : note.url
            }
            .buttonStyle(.borderless).accessibilityIdentifier(identifier + ".source")
            if open {
                VStack(alignment: .leading, spacing: 5) {
                    Text(example ? "Fictional workshop journal" : "Excerpt from " + (model.vaultName ?? "your selected folder"))
                        .font(.caption).foregroundStyle(.secondary)
                    Text(verbatim: note.title).font(.headline)
                    Text(verbatim: note.text).font(.body).textSelection(.enabled)
                        .accessibilityIdentifier(identifier + ".reader")
                    if !example {
                        Button("Open original note") { model.openRhythmSource(note) }
                            .accessibilityIdentifier(identifier + ".original")
                    }
                }
                .padding(12).background(.background, in: RoundedRectangle(cornerRadius: 8))
            }
        }
    }

    private func timeRange(_ start: Date, _ end: Date) -> String {
        RhythmStore.time(start) + " – " + RhythmStore.time(end)
    }
}
