import SakinaCore
import SwiftUI

@MainActor
struct CanvasSetup: View {
    @EnvironmentObject private var canvas: CanvasConnection
    @EnvironmentObject private var rhythm: RhythmStore
    @State private var feed = ""
    @State private var preview = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            if canvas.needsCredentialRemoval {
                Text("Canvas is disconnected. Unlock Keychain to finish removing the private link.")
                Button("Retry removing the saved link") { canvas.disconnect() }
            } else if !canvas.connected {
                Text("See assignment deadlines from one course in Today. Courses appear when they have dated assignments in the feed.")
                Text("In Canvas, open Calendar, then Calendar Feed. Copy the private link and paste it here.")
                    .foregroundStyle(.secondary)
                SecureField("Private Canvas calendar link", text: $feed)
                    .textFieldStyle(.roundedBorder).accessibilityIdentifier("canvas.feed")
                Text("The link gives access to your Canvas calendar feed. Sakina saves it in this Mac’s Keychain and reads the feed here so you can choose a course.")
                    .font(.callout).foregroundStyle(.secondary)
                HStack {
                    Button("Find my courses") {
                        let value = feed
                        feed = ""
                        Task { await canvas.connect(feed: value) }
                    }.buttonStyle(.borderedProminent).disabled(canvas.busy || feed.isEmpty)
                    Button(preview ? "Close example" : "Try a fictional course") { preview.toggle() }
                        .accessibilityIdentifier("canvas.preview")
                }
            } else {
                Label("Canvas feed connected", systemImage: "checkmark.circle")
                if !canvas.courses.isEmpty {
                    Picker("Course for Today", selection: Binding<Int?>(get: { canvas.selectedCourse?.id }, set: { id in
                        if let course = canvas.courses.first(where: { $0.id == id }) { canvas.select(course) }
                    })) {
                        if canvas.selectedCourse == nil { Text("Choose one course").tag(Int?.none) }
                        ForEach(canvas.courses, id: \.id) { Text($0.name).tag(Optional($0.id)) }
                    }.disabled(canvas.busy)
                }
                if !canvas.hasLoaded && !canvas.busy && canvas.message == nil {
                    Text("Refresh Canvas to load your courses and assignments.").foregroundStyle(.secondary)
                }
                HStack {
                    Button("Refresh Canvas") { canvas.refresh() }.disabled(canvas.busy)
                    Button("Disconnect Canvas") { canvas.disconnect(); preview = false }.accessibilityIdentifier("canvas.disconnect")
                }
            }
            if canvas.busy { ProgressView("Reading your Canvas feed…").controlSize(.small) }
            if let message = canvas.message { Text(message).font(.callout).foregroundStyle(.secondary) }
            Divider()
            HermesPreferences()
            if preview && !canvas.connected {
                Divider()
                let sample = CanvasExample()
                CanvasCoursework(course: sample.course, assignments: sample.assignments, example: true,
                                 now: sample.now, events: sample.events, calendarCovered: true)
            } else if canvas.hasLoaded, let course = canvas.selectedCourse {
                Divider()
                CanvasCoursework(course: course, assignments: canvas.assignments, example: false, now: .now,
                                 events: rhythm.input?.example == false ? rhythm.input?.events ?? [] : [],
                                 calendarCovered: rhythm.input?.example == false && rhythm.input?.calendarCovered == true)
                    .id(course.id)
            }
        }
    }
}

struct CanvasCoursework: View {
    let course: CanvasCourse
    let assignments: [CanvasAssignment]
    let example: Bool
    let now: Date
    let events: [RhythmEvent]
    let calendarCovered: Bool
    @AppStorage(HermesRuntime.preference) private var enabled = false
    @State private var showAll = false
    @State private var returned: [CanvasAssignment]?
    @State private var working = false
    @State private var issue: String?
    @State private var runID = UUID()
    @State private var job: Task<Void, Never>?

    var body: some View {
        let pending = CanvasStudy.upcoming(assignments, now: now)
        let shared = Array(pending.prefix(20))
        VStack(alignment: .leading, spacing: 11) {
            Text(example ? "Fictional Canvas course" : "Canvas").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
            Text(course.name).font(.system(size: 24, weight: .medium, design: .serif)).accessibilityAddTraits(.isHeader)
            if pending.isEmpty {
                Text("No upcoming assignments in the loaded feed for this course.").foregroundStyle(.secondary)
            } else {
                ForEach(pending.prefix(showAll ? pending.count : 4), id: \.id) { assignment in
                    HStack {
                        if example { Text(assignment.name) }
                        else { Link(assignment.name, destination: assignment.url) }
                        Spacer()
                        Text(deadline(assignment)).font(.callout).foregroundStyle(.secondary)
                    }
                }
                if pending.count > 4 {
                    Button(showAll ? "Show fewer assignments" : "Show all \(pending.count) assignments") { showAll.toggle() }
                        .buttonStyle(.borderless)
                }
                if enabled && HermesRuntime.available {
                    Divider()
                    Text("Prepare a course brief from \(shared.count) upcoming \(shared.count == 1 ? "assignment" : "assignments"). Hermes reads the titles, dates and school links on this Mac.")
                        .font(.callout).foregroundStyle(.secondary)
                    Button(working ? "Preparing…" : "Prepare my course brief") {
                        let ticket = UUID()
                        runID = ticket; working = true; issue = nil; returned = nil
                        job = Task {
                            do {
                                let result = try await HermesRuntime.readCourse(course, assignments: shared)
                                guard runID == ticket, enabled else { return }
                                returned = result; working = false
                            } catch {
                                guard runID == ticket, enabled else { return }
                                issue = error.localizedDescription; working = false
                            }
                        }
                    }.disabled(working).accessibilityIdentifier("canvas.prepare")
                    if let issue { Text(issue).font(.callout) }
                    if let returned {
                        let study = CanvasStudy(course: course, assignments: returned, now: now, events: events, calendarCovered: calendarCovered)
                        studyResult(study)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onChange(of: assignments) { _, _ in clear() }
        .onChange(of: course.id) { _, _ in clear() }
        .onChange(of: enabled) { _, _ in clear() }
        .onDisappear { clear() }
    }

    private func clear() { job?.cancel(); job = nil; runID = UUID(); working = false; issue = nil; returned = nil }

    private func deadline(_ item: CanvasAssignment) -> String {
        guard let date = item.dueAt else { return "No due date listed" }
        return date.formatted(date: .abbreviated, time: item.allDay ? .omitted : .shortened)
    }

    private func studyResult(_ study: CanvasStudy) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("Course brief · on this Mac", systemImage: "book.pages").font(.headline)
            if let item = study.due {
                row("Due next", item.name + " · " + deadline(item))
            } else { row("Due next", "These assignments have no listed deadline.") }
            if let step = study.step {
                row("Time to start", "\(step.start.formatted(date: .omitted, time: .shortened))–\(step.end.formatted(date: .omitted, time: .shortened)) · \(step.task.title). \(step.reason)")
            } else { row("Time to start", calendarCovered ? "There’s no verified 15-minute study slot for these assignments today." : "Allow calendar access in Daily rhythm to find a study slot.") }
            if let event = study.nextClass, let reading = study.reading {
                row("Before class", "\(event.title) at \(event.start.formatted(date: .omitted, time: .shortened)) · \(reading.name)")
                if !example { Link("Open the reading assignment", destination: reading.url) }
            } else if let event = study.nextClass {
                row("Before class", "\(event.title) at \(event.start.formatted(date: .omitted, time: .shortened)). No matching reading in this feed.")
            } else { row("Before class", calendarCovered ? "No remaining class today matched this course." : "Share a calendar in Daily rhythm to match your next class with a reading.") }
            Text("Assignment data read by " + HermesRuntime.title + (calendarCovered ? " · Calendar checked by Sakina" : "")).font(.caption).foregroundStyle(.secondary)
        }.padding(14).frame(maxWidth: .infinity, alignment: .leading)
        .background(.secondary.opacity(0.08), in: RoundedRectangle(cornerRadius: 12))
        .accessibilityElement(children: .contain).accessibilityIdentifier("canvas.study.result")
    }

    private func row(_ label: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).font(.callout.weight(.semibold))
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct CanvasExample {
    let course = CanvasCourse(id: 7, name: "BIO 101")
    private func at(_ hour: Int, _ minute: Int = 0) -> Date {
        Calendar.current.date(bySettingHour: hour, minute: minute, second: 0, of: .now)!
    }
    var now: Date { at(9, 30) }
    var events: [RhythmEvent] { [RhythmEvent(id: "sample-bio", title: "BIO 101 seminar", start: at(10), end: at(11), source: "Example calendar")] }
    var assignments: [CanvasAssignment] {
        [CanvasAssignment(id: 21, name: "Read chapter 3 on pollination", dueAt: at(10), url: URL(string: "https://school.example/courses/7/assignments/21")!),
         CanvasAssignment(id: 22, name: "Prepare field notes", dueAt: at(15), url: URL(string: "https://school.example/courses/7/assignments/22")!)]
    }
}
