import Foundation
import SakinaCore

/// Phone access is granted to a specific source identity for the current pairing session.
@MainActor
enum PhoneWorkspaceSources {
    static func profiles(model: AppModel, google: GoogleConnection, apple: AppleAgenda,
                         reminders: AppleReminders, tiller: TillerConnection, news: NewsDesk,
                         canvas: CanvasConnection, trello: TrelloConnection) -> [CoachProfile] {
        var list = CoachDirectory.make(model: model, google: google, apple: apple, reminders: reminders, tiller: tiller, news: news)
        guard !model.samples else { return list }
        func append(_ id: String, _ name: String, _ source: String, _ detail: String, _ lines: [String], _ identity: String) {
            list.append(CoachProfile(id: id, title: name, source: source, subtitle: detail, symbol: "iphone",
                                     starter: "", facts: lines, instructions: "Use only the provided records.",
                                     scope: CoachDirectory.scopeID(id, identity: identity), example: false))
        }
        if let name = model.vaultName {
            append("paired-vault", "Ask my notes", name, "Your phone can ask about this folder and read the matching note title and passage.",
                   [], model.coachVaultScope.uuidString)
        }
        if google.connected.contains(.drive), let identity = google.coachAccountIdentity {
            let rows = google.failures[.drive] == nil ? google.rows[.drive] ?? [] : []
            append("paired-files", "Recent files", "Google Drive", "Names and dates from your connected Drive.",
                   rows.map { $0.title + " · " + $0.detail }, identity)
        }
        if canvas.connected, let course = canvas.selectedCourse {
            append("paired-course", "Class deadlines", course.name, "Upcoming assignments from the course selected on your Mac.",
                   canvas.assignments.prefix(8).map { assignment in
                       assignment.name + (assignment.dueAt.map { " · " + $0.formatted(date: .abbreviated, time: assignment.allDay ? .omitted : .shortened) } ?? "")
                   }, canvas.connectionScope.uuidString + "-" + String(course.id))
        }
        if trello.connected {
            append("paired-board", "Board cards", "Trello", "Dated cards from your selected board.",
                   trello.cards.prefix(8).map { $0.title + " · " + $0.date.formatted(date: .abbreviated, time: $0.allDay ? .omitted : .shortened) },
                   trello.connectionScope.uuidString)
        }
        return list
    }
}
