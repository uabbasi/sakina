import Foundation

/// The capabilities that a module can actually perform in this build.
public enum Capability: String, Codable, Sendable {
    case today = "Read Today", readTasks = "Read tasks", createTask = "Create task"
    case readCalendar = "Read calendar events", readMail = "Read inbox headers", readNews = "Read selected feeds", importStatement = "Import a statement"
    case coachMessaging = "Pair a coach chat and send reviewed replies"
    case readAssignments = "Read selected course assignments"
    case steps = "Read daily steps", sheet = "Read a selected Tiller workbook"
    case readFileMetadata = "Read file names, modification dates, and links"
    case suggestNextStep = "Suggest a next step on this Mac"
    case completeTask = "Complete task", search = "Search Markdown", readQuotes = "Read quotes", pairPhone = "Pair an iPhone"
}

public struct ModuleInfo: Codable, Identifiable, Sendable {
    public let id: String
    public let name: String
    public let detail: String
    public let actions: [Capability]
    public var capabilities: [String] { actions.map(\.rawValue) }
    public var live: Bool { !actions.isEmpty }
    public let version: Int
    public let apiVersion: Int
    public let destination: String?

    init(_ id: String, _ name: String, _ detail: String, _ actions: [Capability] = [], destination: String? = nil) {
        self.id = id
        self.name = name
        self.detail = detail
        self.actions = actions
        self.version = 1
        self.apiVersion = 1
        self.destination = destination
    }
}

public enum Catalog {
    public static func quoteModule(_ module: QuoteModuleDefinition) -> ModuleInfo {
        .init(module.id, module.name, module.isBuiltIn ? "Sakina’s daily readings and your own quote collection." : "Imported daily readings and your own quote collection.",
              [.readQuotes])
    }

    public static let modules: [ModuleInfo] = [
        .init("today", "Today", "See your tasks and try an example day in Today.", [.today]),
        .init("today-assistant", "Today assistant", "Prepare a daily brief, plan a next step, and find notes for the next event on this Mac.", [.suggestNextStep]),
        .init("vault", "Obsidian vault", "Connect a notes folder or create one in Welcome. Search its Markdown notes on this Mac.", [.search]),
        .init("tasks", "Obsidian Tasks", "Sakina reads and updates the tasks it creates in Sakina Tasks.md.", [.readTasks, .createTask, .completeTask], destination: "Sakina Tasks.md"),
        .init("courses", "Canvas", "Read assignments from your selected course and open them in Canvas.", [.readAssignments]),
        .init("board", "Board and Focus", "The sample day has a focus block. A task board and timer are planned."),
        .init("notes", "Apple Notes", "Planned import of notes you select and export from Apple Notes."),
        .init("reminders", "Apple Reminders", "Read unfinished tasks from the one Reminders list you select.", [.readTasks]),
        .init("trello", "Trello", "Read dated cards from a public board or the private board calendar you connect.", [.readCalendar]),
        .init("gmail", "Gmail", "Connect Google to see recent inbox subjects and senders on this Mac.", [.readMail]),
        .init("calendar", "Calendar", "Read calendar events from a Google or Apple calendar you connect.", [.readCalendar]),
        .init("drive", "Google Drive", "See five recently modified files on Today and open them in Google Drive.", [.readFileMetadata]),
        .init("news", "News", "Choose your publications and read today’s headlines.", [.readNews]),
        .init("wiki", "Wiki and Ask", "Search the vault for supporting passages. Ask can use your chosen Mac model or ChatGPT plan. Wiki generation is planned.", [.search]),
        .init("health", "Health", "The weekly comparison previews sleep trends. Apple Health export import is planned."),
        .init("fitbit", "Fitbit", "Connect Google Health to read steps recorded by your Fitbit or Pixel Watch.", [.steps]),
        .init("daybook", "Daybook", "Planned selective import of weight and fasting exports from the optional companion."),
        .init("finance", "Finance", "Explore spending, net worth and Portfolio Atlas from your local imports.", [.importStatement]),
        .init("tiller", "Tiller", "Choose a Tiller Google Sheet to review transactions and balance history.", [.sheet]),
        .init("signal", "Signal", "Link Signal on an Apple Silicon Mac and send questions to a coach from Note to Self.", [.coachMessaging]),
        .init("telegram", "Telegram", "Pair a private chat with your dedicated Telegram bot and review coach replies before sending.", [.coachMessaging]),
        .init("whatsapp", "WhatsApp", "Pair an eligible WhatsApp agent chat and review coach replies before sending.", [.coachMessaging]),
        .init("market", "Market data", "Planned quotes with source and as-of dates."),
        .init("phone", "Phone", "Open Today and manage tasks on your paired iPhone over a private Tailscale connection.", [.pairPhone]),
        .init("providers", "AI providers", "Choose answers on this Mac, use your ChatGPT subscription for a reviewed question, or turn AI off.", [.search]),
        .init("builder", "Module builder", "Planned drafts will preview permissions and destinations before installation.")
    ]
}
