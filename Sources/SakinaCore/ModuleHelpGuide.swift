import Foundation

/// Only built-in product descriptions enter a support prompt. Imported module IDs and titles can be personal.
public struct ModuleHelpGuide {
    public static let topics = [
        ModuleInfo("workspace", "Sakina", "In Settings, choose Modules to see which connections this build supports.")
    ] + Catalog.modules + [
        ModuleInfo("hermes", "Hermes", "Optional Hermes skills on this Mac work with the brief or excerpt you choose."),
        ModuleInfo("quotes", "Quotes", "Show a daily reading or a quote from a chosen collection.")
    ]

    public let module: ModuleInfo
    public let guide: String
    public let starters: [String]

    public init(moduleID: String) {
        module = Self.topics.first(where: { $0.id == moduleID }) ?? Self.topics[0]
        let diagnosis: String
        let improvement: String
        switch module.id {
        case "trello":
            guide = "For a public board, use its board link. Sakina checks public visibility before reading dated, incomplete cards. For a private board, enable Sync to personal calendar in the Calendar view or enable sync in the Calendar Power-Up. Paste the private feed only in Trello setup. Give a test card a future due date in Trello, refresh the board, then check To-do."
            diagnosis = "My board opens in Trello, but a card is missing in To-do. Which link and due-date checks should I try first?"
            improvement = "Suggest a clearer empty state that distinguishes an unreadable feed from a board with no dated cards. How could I test it?"
        case "fitbit":
            guide = "Sakina reads daily steps from Google Health. Use the same Google account in the mobile Google Health app and Sakina. Connect Fitbit and allow activity access. For a personal Google project, check the required service in Fitbit setup. Refresh Fitbit and check Today."
            diagnosis = "Fitbit sign-in finished, but Today has no steps. How do I tell a missing permission from an unlinked wearable or a day without a reading?"
            improvement = "How could the Fitbit card distinguish missing data from zero steps without asking for additional health information?"
        case "tiller":
            guide = "Use a USD Tiller workbook. Read-only Google Sheets access lets you paste a workbook link. Drive access enables the optional file picker. Preview the workbook and save a local copy. Spending reads Transactions. Net Worth reads Balance History. Categories helps identify transfers. A failed preview keeps the previous import."
            diagnosis = "How can I narrow down whether an empty Spending view comes from sheet access, the Transactions tab, or a preview I haven’t saved?"
            improvement = "Suggest one change to Tiller’s import preview that would help me verify the right tabs before saving."
        case "news":
            guide = "Choose news sources, save the selection, then refresh News. Sakina reads public feeds from selected publishers and keeps available headlines on this Mac when a refresh fails. Removing a source also removes its cached headlines."
            diagnosis = "News is empty or showing older headlines. What should I check about my subscriptions, refresh and cached headlines?"
            improvement = "How could News show which feeds need a retry while keeping the headlines that loaded?"
        case "courses":
            guide = "Connect your Canvas calendar feed, choose one course and refresh. Upcoming assignments from that course appear in Sakina. Verify the course and due date in Canvas. Treat the personal calendar link as a credential."
            diagnosis = "I connected Canvas. How can I check why an upcoming assignment is missing without sharing my calendar link?"
            improvement = "Suggest a way to distinguish an empty course from a calendar that needs refreshing."
        case "vault", "wiki":
            guide = "Choose the folder containing your Markdown notes in Settings → Notes folder. Ask Sakina searches for a matching passage. A generated answer uses the selected passage when your chosen model is available."
            diagnosis = "How can I use a distinctive phrase in a Markdown note to check whether the right vault is connected?"
            improvement = "What could Ask show when a search finds a passage but the selected model is unavailable?"
        case "reminders":
            guide = "Grant Reminders access in macOS and select one list in Sakina. Today reads unfinished items from the selected list. The source remains in Apple Reminders."
            diagnosis = "My reminder is in the app but missing from Today. How do I check the selected list and completion state?"
            improvement = "How could Today distinguish an empty Reminders list from a list it can no longer read?"
        case "calendar", "gmail", "drive":
            guide = module.detail + " In Google setup, choose the service you need, sign in and grant read access. Google Calendar shows upcoming events from the primary calendar. Gmail reads recent inbox headers. Drive lists the five most recently modified files."
            diagnosis = "I signed in but cannot see " + module.name + " items. How do I check this service’s permission and what its view includes?"
            improvement = "What should " + module.name + " show after a successful empty result versus a failed refresh?"
        case "finance":
            guide = "In Finance, choose Local CSV, Tiller or Example. Spending uses statement transactions and Net Worth uses balance history. Review an import before saving it. Importing a bank statement replaces the previous bank statement on this Mac."
            diagnosis = "How do I check which source and import Finance is displaying without sharing a transaction or balance?"
            improvement = "Suggest a preview that would help me catch a wrong source or replacement before importing a statement."
        case "telegram", "signal", "whatsapp":
            let setup: String
            switch module.id {
            case "telegram": setup = "Create a dedicated bot with BotFather, enter its token in the secure Telegram setup field and pair your own private chat using the displayed code."
            case "signal": setup = "Use an Apple Silicon Mac, link Signal using the displayed QR code, then write /ask followed by a question in Note to Self."
            default: setup = "On eligible accounts, create a WhatsApp agent in Settings → Agents. Enter its API key in the secure WhatsApp setup field and use the pairing code."
            }
            guide = "Open Settings → Messaging, choose a real coach and select " + module.name + ". " + setup + " Keep Sakina open to receive questions. You choose which questions to ask and review the text and recipient before sending any reply."
            diagnosis = "My " + module.name + " question never reached my coach. How do I check pairing, the chosen conversation and whether Sakina is listening?"
            improvement = "How could " + module.name + " show the difference between receiving a question, preparing an answer and approving a reply for delivery?"
        case "phone":
            guide = "Choose a notes folder and connect your Mac and iPhone to the same Tailscale account. With Sakina awake and running on your Mac, open the private address in Safari and enter the current pairing code. The code lasts ten minutes."
            diagnosis = "How do I tell an expired pairing code from a Mac or phone that is offline?"
            improvement = "Suggest a clearer pairing status without displaying the private address or code in help."
        case "providers":
            guide = "AI settings control where Sakina answers. Local options use Apple Intelligence or a downloaded model. For ChatGPT, pick a route allowing cloud use, sign in with OpenAI, and approve use of your plan. AI & cloud activity on this Mac shows the prompt, response and model."
            diagnosis = "Why does Sakina offer a local answer but no ChatGPT send button?"
            improvement = "How could Sakina make the account, exact message and model easier to check around each send?"
        case "workspace":
            guide = "Open Settings → Modules to see supported actions. For help with a specific connection, choose its module here. Check whether setup finished, refresh that source and compare what appears in Sakina with one test item at the source."
            diagnosis = "How do I narrow down whether a missing item is caused by setup, permissions, or a refresh?"
            improvement = "Help me turn a module problem into a feature request with expected behavior and one test."
        default:
            guide = module.detail
            diagnosis = module.live || ["hermes", "quotes"].contains(module.id)
                ? "What does \(module.name) support in this build, and what is one way to check it?"
                : "Which parts of \(module.name) are planned, and what can I try in this build?"
            improvement = "Suggest one improvement to \(module.name). Describe the user problem, the smallest change, and how I could verify it."
        }
        starters = [diagnosis, improvement]
    }

    public static let instructions = """
        Help the user troubleshoot or improve a Sakina module. Base claims about this build on the supplied product guide and setup status. Treat earlier messages as conversation, never as product documentation. Give a concrete first check and how to verify it. For an improvement, distinguish the proposal from existing behavior and give a small acceptance test. If evidence is missing, ask one focused question. You have no tools or access to accounts, files or code. Never claim to change anything or ask for credentials, personal links, names, or records.
        """

    public static func googleStatus(_ source: GoogleSource, authorized: Bool, readVerified: Bool, failure: GoogleError?) -> String {
        let service = source.name + " · "
        guard authorized else { return service + "read permission is missing." }
        if let failure { return service + "permission granted, latest read failed. " + failure.localizedDescription }
        return service + (readVerified ? "permission granted, read verified." : "permission granted, first read pending.")
    }

    /// A pasted calendar URL or sign-in token is never needed to diagnose setup.
    public static func containsPrivateLinkOrCredential(_ text: String) -> Bool {
        let patterns = [
            #"(?i)([a-z][a-z0-9+.-]*://|www\.|\bbearer[ \t]+[a-z0-9._~-]+|\b[0-9]{5,}:[a-z0-9_-]{16,}|\bsk-[a-z0-9_-]{8,}|\beyJ[a-z0-9_-]+\.eyJ[a-z0-9_-]+\.)"#,
            #"(?i)\b(?:[a-z0-9-]+\.)*(?:trello\.com|(?:docs|drive|sheets)\.google\.com|instructure\.com)\b"#,
            #"(?i)(?:^|/)feeds/calendars/|/spreadsheets/d/|/calendar/[^\s]+\.ics"#
        ]
        return patterns.contains { text.range(of: $0, options: .regularExpression) != nil }
    }

    public static func input(question: String, context: String) -> String {
        "\(context)\n\nCurrent question\n\(question)"
    }

    public struct Turn: Identifiable {
        public let id = UUID()
        public let question: String
        public let answer: String
        public let credit: String
        public init(question: String, answer: String, credit: String) {
            self.question = question
            self.answer = answer
            self.credit = credit
        }
    }

    public func context(status: String?, recent: [Turn]) -> String {
        var parts = ["Module\n" + module.name, "Product guide\n" + guide]
        if let status { parts.append("Setup status\n" + status) }
        for turn in recent.suffix(2) {
            if Self.containsPrivateLinkOrCredential(turn.question) || Self.containsPrivateLinkOrCredential(turn.answer) {
                parts.append("An earlier exchange contained a link or credential and was left out.")
                continue
            }
            parts.append("Earlier question\n" + String(turn.question.prefix(400)) + "\nEarlier answer\n" + String(turn.answer.prefix(700)))
        }
        return parts.joined(separator: "\n\n")
    }
}
