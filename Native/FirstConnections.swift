import SwiftUI

enum FirstConnection: String, Identifiable, CaseIterable {
    case calendar = "Calendar, mail & files", ai = "AI answers", news = "News"
    case canvas = "Canvas", hermes = "Hermes"
    case fitbit = "Fitbit", trello = "Trello", reminders = "Apple Reminders"
    static let welcome: [Self] = [.calendar, .reminders, .ai, .news]
    var id: Self { self }
    var icon: String {
        switch self { case .hermes: "puzzlepiece.extension"; case .canvas: "graduationcap"; case .calendar: "calendar"; case .ai: "text.magnifyingglass"; case .news: "newspaper"; case .trello: "checklist"; case .reminders: "list.bullet"; case .fitbit: "figure.walk" }
    }
    var detail: String {
        switch self {
        case .hermes: "Choose whether to use the optional tools on this Mac."
        case .canvas: "See assignments from one Canvas course."
        case .calendar: "Choose what to bring in from Google, or use the calendars already on your Mac."
        case .reminders: "Choose one list of unfinished reminders for Today."
        case .trello: "Bring dated cards from a Trello board into To-do."
        case .fitbit: "Read your daily steps from Google Health."
        case .ai: "Choose how Sakina answers questions about your notes."
        case .news: "Pick the publications you want to hear from."
        }
    }
}

struct ConnectionDetail: View {
    let selection: FirstConnection
    @ObservedObject var model: AppModel
    let done: () -> Void
    @EnvironmentObject private var google: GoogleConnection
    @EnvironmentObject private var news: NewsDesk
    @EnvironmentObject private var apple: AppleAgenda
    @EnvironmentObject private var reminders: AppleReminders
    @EnvironmentObject private var trello: TrelloConnection

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            Button(action: done) { Label("Back", systemImage: "arrow.left") }
                .buttonStyle(.borderless).accessibilityIdentifier("settings.back")
            Text(selection.rawValue).font(.system(size: 31, weight: .medium, design: .serif))
                .accessibilityAddTraits(.isHeader)
            switch selection {
            case .calendar:
                GoogleSetupView(connection: google)
                Divider()
                AppleAgendaSetup(agenda: apple)
            case .canvas: CanvasSetup()
            case .hermes: HermesPreferences()
            case .fitbit: FitbitSetupView(connection: google)
            case .ai: AISetupView(model: model)
            case .reminders: AppleRemindersSetup(reminders: reminders)
            case .trello: TrelloSetup(trello: trello)
            case .news: NewsSourcePicker(desk: news, onClose: done)
            }
        }.frame(maxWidth: .infinity, alignment: .leading)
    }
}
