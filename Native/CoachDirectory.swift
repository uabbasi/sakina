import CryptoKit
import Foundation
import SakinaCore

struct CoachProfile: Identifiable, Equatable {
    let id: String
    let title: String
    let source: String
    let subtitle: String
    let symbol: String
    let starter: String
    let facts: [String]
    let instructions: String
    let scope: String
    let example: Bool
    var sourceRevision: Date?
}

enum CoachDirectory {
    @MainActor
    static func make(model: AppModel, google: GoogleConnection, apple: AppleAgenda, reminders: AppleReminders,
                     tiller: TillerConnection, news: NewsDesk) -> [CoachProfile] {
        if model.samples { return examples(student: model.student) }

        let now = Date.now
        var result: [CoachProfile] = [dayPlanner(model: model, google: google, apple: apple, reminders: reminders, now: now)]
        if google.connected.contains(.gmail) {
            let ready = google.fetched[.gmail] != nil && google.failures[.gmail] == nil
            let rows = ready ? google.rows[.gmail] ?? [] : []
            result.append(profile("gmail", "Inbox", "Gmail",
                                  ready ? "Subjects and senders from your recent inbox." : "Refresh Gmail in Settings to see recent messages.",
                                  "envelope", "What landed in my inbox?",
                                  facts: rows.prefix(5).map { [$0.title, $0.detail].filter { !$0.isEmpty }.joined(separator: " · ") },
                                  scope: google.coachAccountIdentity ?? "",
                                  instructions: "Use only the subject and sender. Never infer what the message body says."))
        }
        if !news.subscribed.isEmpty {
            let facts = news.headlines.prefix(5).map { "\($0.headline.title) · \($0.source.name)" }
            result.append(profile("news", "News", "News", "Headlines from the publications you selected.", "newspaper",
                                  "What headlines are worth a look?", facts: facts, scope: news.subscribed.sorted().joined(separator: ","),
                                  instructions: "Use headline wording and publisher names. Treat headlines as claims, and avoid summarizing articles you haven’t read."))
        }
        if google.authorized.contains(.fitbit) {
            let status = google.fitbitStatus
            let facts: [String]
            switch status {
            case .verified: facts = google.rows[.fitbit]?.first.map { ["\($0.title) steps recorded today."] } ?? []
            case .noSamples: facts = ["Fitbit returned no step readings for today."]
            default: facts = []
            }
            result.append(profile("fitbit", "Health", "Fitbit", status.title, "figure.walk",
                                  "How many steps have I logged today?", facts: facts, scope: google.coachAccountIdentity ?? "",
                                  instructions: "Report the recorded count. Don’t infer fitness, sleep, or medical advice."))
        }
        if let workbook = tiller.workbook {
            result.append(profile("tiller", "Finance", "Tiller",
                                  "Saved on this Mac · \(date(workbook.updated, allDay: true)).", "tablecells",
                                  "What does my saved workbook show?", scope: workbook.conversationIdentity, sourceRevision: workbook.updated,
                                  instructions: financeInstructions))
        } else if let importScope = FinanceLocalStore.coachImportScope {
            result.append(profile("finance", "Finance", "Finance imports", "Review recent totals from your CSV imports.",
                                  "chart.bar", "What’s the latest in my imported finances?", scope: importScope,
                                  instructions: financeInstructions))
        }
        return result
    }

    @MainActor
    private static func dayPlanner(model: AppModel, google: GoogleConnection, apple: AppleAgenda,
                                   reminders: AppleReminders, now: Date) -> CoachProfile {
        let defaults = UserDefaults.standard
        let useCalendar = defaults.object(forKey: "todayAssistantWatchCalendar") as? Bool ?? true
        let useTasks = defaults.object(forKey: "todayAssistantWatchTasks") as? Bool ?? true
        let events = useCalendar ? apple.rhythmEvents + google.rhythmEvents : []
        let tasks = useTasks ? (model.snapshot?.tasks ?? []).filter { !$0.completed }
            .map { RhythmTask.vault($0, now: now) } + reminders.rhythmTasks : []
        let currentEvents = events.filter { $0.allDay || ($0.end ?? $0.start) >= now }
            .sorted { $0.start < $1.start }.prefix(3).map { eventFact($0) + " · " + $0.source }
        let currentTasks = taskFacts(tasks).prefix(2)
        let googleCalendar = useCalendar && google.connected.contains(.calendar) ? google.coachAccountIdentity ?? "" : ""
        let identity = [String(useCalendar), String(useTasks), String(apple.enabled), googleCalendar, model.vaultLocation ?? "",
                        reminders.selectedListID ?? ""].joined(separator: "\0")
        return profile("day", "Day planner", "Daily rhythm", "Plan around the calendars and tasks you use for your brief.",
                       "sun.horizon", "What should I focus on today?", facts: currentEvents + currentTasks, scope: identity,
                       instructions: "Use the listed events and tasks to suggest one first step. Don’t infer free time or claim to have scheduled anything.")
    }

    private static func examples(student: Bool) -> [CoachProfile] {
        let morning = DailyRhythm.example(now: .now)
        let commitments = morning.events.map(eventFact)
        let tasks = taskFacts(morning.tasks)
        let definitions: [(String, String, String, String, String, [String], String)] = [
            ("day", "Day planner", "Example daily rhythm", "sun.horizon", "What should I focus on today?",
             tasks + commitments,
             "Help choose a specific first step using the day’s deadlines and open block."),
            ("gmail", "Inbox", "Example inbox", "envelope", "What landed in my inbox?",
             ["Library events team · Please confirm the workshop room by noon",
              "Community Press · This week in the neighborhood"],
             "Use only the supplied subjects and senders."),
            ("news", "News", "Example headlines", "newspaper", "What’s in the news?",
             ["The local library opens a repair café for old laptops · Community Press",
              "City pilots late-night buses on three routes · City Journal"],
             "Name the publication and stick to the supplied headline."),
            ("health", "Health", "Example Fitbit", "figure.walk", "How many steps have I logged today?",
             ["The example tracker recorded 4,320 steps today."],
             "Report the recorded count. Don’t infer fitness, sleep, or medical advice."),
            ("finance", "Finance", "Example spending", "chart.bar", "What did I spend this week?",
             ["Spending this week was $84, which is $8 below the usual week.",
              "The example recorded $46 in groceries, $18 in transit, and $20 in books."],
             financeInstructions)
        ]
        return definitions.map { id, title, source, symbol, starter, facts, instructions in
            profile(id, title, source, "Fictional data you can try.", symbol, starter, facts: facts,
                    scope: student ? "student" : "day", instructions: instructions, example: true)
        }
    }

    private static func profile(_ id: String, _ title: String, _ source: String, _ subtitle: String, _ symbol: String,
                                _ starter: String, facts: [String] = [], scope: String = "", sourceRevision: Date? = nil,
                                instructions: String, example: Bool = false) -> CoachProfile {
        CoachProfile(id: id, title: title, source: source, subtitle: subtitle, symbol: symbol, starter: starter,
                     facts: facts.prefix(5).map { line in
                         let compact = line.split(whereSeparator: \.isWhitespace).joined(separator: " ")
                         return compact.count > 850 ? String(compact.prefix(849)) + "…" : compact
                     }, instructions: instructions, scope: scopeID(id, identity: scope, example: example), example: example, sourceRevision: sourceRevision)
    }

    static func scopeID(_ id: String, identity: String, example: Bool = false) -> String {
        SHA256.hash(data: Data([example ? "example" : "personal", id, identity].joined(separator: "\0").utf8))
            .map { String(format: "%02x", $0) }.joined()
    }

    private static func taskFacts(_ tasks: some Sequence<RhythmTask>) -> [String] {
        tasks.sorted { ($0.due ?? .distantFuture) < ($1.due ?? .distantFuture) }.prefix(5).map { task in
            task.title + (task.due.map { " · due " + date($0, allDay: task.allDay) } ?? " · no due date")
        }
    }

    private static func eventFact(_ event: RhythmEvent) -> String {
        event.title + " · " + (event.allDay ? "all day" : date(event.start))
    }

    private static func date(_ value: Date, allDay: Bool = false) -> String {
        value.formatted(date: .abbreviated, time: allDay ? .omitted : .shortened)
    }

    private static let financeInstructions =
        "Explain the dated totals as recorded. Keep the dates and amounts exact. Give no investment, tax, or financial advice."

    static func workbookFacts(_ snapshot: TillerSnapshot) -> [String] {
        let transactions = snapshot.transactions.map {
            FinanceTransaction(date: $0.date, description: $0.description, amount: $0.amount,
                               category: $0.category, account: $0.account, type: $0.type)
        }
        let balances = snapshot.balances.map {
            FinanceBalance(date: $0.date, account: $0.account, balance: $0.balance,
                           accountClass: $0.accountClass, accountID: $0.accountID)
        }
        return financeFacts(transactions, balances)
    }

    static func financeFacts(_ transactions: [FinanceTransaction], _ balances: [FinanceBalance]) -> [String] {
        var facts = FinanceMonth.history(transactions).suffix(2).reversed().map { month in
            "In \(month.id), recorded income was \(month.income.formatted(.currency(code: "USD"))) and spending was \(month.expense.formatted(.currency(code: "USD")))."
        }
        if let point = FinanceNetWorthPoint.history(balances).last {
            facts.append("Latest recorded net balance through \(point.id): \(point.net.formatted(.currency(code: "USD"))) across \(point.accounts) accounts.")
        }
        return facts
    }
}
