import SakinaCore
import SwiftUI

struct PhoneCourses: View {
    @StateObject private var canvas = CanvasConnection()
    @EnvironmentObject private var agenda: AppleAgenda
    @State private var feed = ""

    var body: some View {
        Form {
            if canvas.needsCredentialRemoval {
                Section { Button("Remove saved Canvas link", action: canvas.disconnect) }
            } else if canvas.connected {
                Section("Your course") {
                    if !canvas.courses.isEmpty {
                        Picker("Course", selection: Binding(get: { canvas.selectedCourse?.id }, set: { value in
                            if let course = canvas.courses.first(where: { $0.id == value }) { canvas.select(course) }
                        })) {
                            Text("Choose a course").tag(nil as Int?)
                            ForEach(canvas.courses) { course in Text(course.name).tag(Optional(course.id)) }
                        }
                    }
                    Button("Refresh assignments", action: canvas.refresh).disabled(canvas.busy)
                    Button("Disconnect Canvas", role: .destructive, action: canvas.disconnect)
                }
                if let course = canvas.selectedCourse, canvas.hasLoaded {
                    let study = CanvasStudy(course: course, assignments: canvas.assignments, now: .now,
                                            events: agenda.rhythmEvents, calendarCovered: agenda.rhythmCalendarCovered)
                    if let step = study.step {
                        Section("Study plan") {
                            Text(step.task.title).font(.headline)
                            Text(step.start.formatted(date: .abbreviated, time: .shortened))
                            Text(step.reason)
                        }
                    }
                    Section("Upcoming assignments") {
                        ForEach(canvas.assignments) { row in
                            Link(destination: row.url) {
                                VStack(alignment: .leading) {
                                    Text(row.name)
                                    if let due = row.dueAt {
                                        Text(due.formatted(date: .abbreviated, time: row.allDay ? .omitted : .shortened))
                                            .font(.caption).foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                Section {
                    SecureField("Private calendar feed", text: $feed)
                        .textInputAutocapitalization(.never).autocorrectionDisabled().keyboardType(.URL)
                    Button("Find my courses") {
                        let value = feed
                        feed = ""
                        Task { await canvas.connect(feed: value) }
                    }.disabled(feed.isEmpty || canvas.busy)
                } header: { Text("Connect Canvas") }
                footer: { Text("In Canvas, open Calendar and copy Calendar Feed. Sakina keeps the link in your iPhone’s Keychain.") }
            }
            if canvas.busy { ProgressView("Reading Canvas…") }
            if let message = canvas.message { Text(message).font(.callout) }
        }
        .navigationTitle("Classes")
        .task { if canvas.connected { canvas.refresh() } }
    }
}
