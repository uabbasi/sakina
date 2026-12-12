import Foundation

public actor Workspace: TodayService {
    public static let tasksChanged = Notification.Name("SakinaTasksChanged")
    private let access = VaultAccess()
    private let root: URL?
    private let ownsSecurityScope: Bool
    private var student: Bool
    private var samples: Bool

    public init(root: URL?, student: Bool, samples: Bool, ownsSecurityScope: Bool = false) {
        self.root = root
        self.student = student
        self.samples = samples
        self.ownsSecurityScope = ownsSecurityScope
    }

    deinit { revoke() }

    public nonisolated func revoke() {
        if access.revoke(), ownsSecurityScope { root?.stopAccessingSecurityScopedResource() }
    }

    private nonisolated func files() throws -> VaultFiles {
        try access.check()
        guard let root else { throw WorkspaceError.vaultRequired }
        return VaultFiles(root: root, access: access)
    }

    public func today() throws -> TodaySnapshot {
        try access.check()
        return TodaySnapshot(version: 1, student: student, vaultReady: root != nil,
                      tasks: root == nil ? [] : try files().tasks(),
                      sample: samples ? DaySample.preview(student: student) : nil)
    }

    public func preferences(student: Bool, samples: Bool) throws -> TodaySnapshot {
        self.student = student
        self.samples = samples
        return try today()
    }

    public func capture(id: UUID, title: String) throws -> TodaySnapshot {
        try files().capture(id: id, title: title)
        NotificationCenter.default.post(name: Self.tasksChanged, object: self)
        return try today()
    }

    public func complete(id: UUID, completed: Bool) throws -> TodaySnapshot {
        try files().complete(id: id, completed: completed)
        NotificationCenter.default.post(name: Self.tasksChanged, object: self)
        return try today()
    }

    public func coachMemory(_ coachID: String) throws -> String {
        try files().coachMemory(coachID)
    }

    public func saveCoachMemory(_ text: String, coachID: String) throws {
        try files().saveCoachMemory(text, coachID: coachID)
    }

    public func coachMemoryURL(_ coachID: String) throws -> URL? {
        try files().coachMemoryURL(coachID)
    }

    public nonisolated func search(_ text: String) async throws -> [Passage] {
        try files().search(text)
    }

    public nonisolated func prepPassages(for eventTitle: String) async throws -> [Passage] {
        try files().prepPassages(for: eventTitle)
    }

    public nonisolated func readNote(_ url: URL) async throws -> String {
        try files().readNote(url)
    }

    public func createNote(title: String, body: String) throws {
        try files().createNote(title: title, body: body)
    }

    public nonisolated func recentNotes() async throws -> [RecentVaultNote] {
        try files().recentNotes()
    }

    public nonisolated func dailyQuote(day: Int, selection: VaultQuotePointer?) async throws -> VaultQuote? {
        try files().dailyQuote(day: day, selection: selection)
    }

    public nonisolated func quoteCollection(selection: VaultQuotePointer?) async throws -> [VaultQuote] {
        try files().quoteCollection(selection: selection)
    }

    public nonisolated func isOpenableNote(_ url: URL) async throws -> Bool {
        try files().isOpenableNote(url)
    }
}

extension DaySample {
    private static let workshopStart = "2:30"
    public static let workshopOpenBlock = "\(workshopStart)–3:00 PM"
    public static let workshopSuggestion = "Your workshop outline is due tomorrow, and you have half an hour free at \(workshopStart)."

    static func preview(student: Bool) -> Self {
        let calendar = Calendar.current
        let day = calendar.startOfDay(for: Date())
        let next = calendar.date(byAdding: .day, value: 1, to: day) ?? day
        let due = next.formatted(.dateTime.weekday(.abbreviated).month(.abbreviated).day())
        let asOf = day.formatted(.dateTime.weekday(.abbreviated).month(.abbreviated).day().year())
        let trends = [
            Trend(label: "Sleep", value: "7.6 h", change: "+0.4 h", weeks: [7.0, 7.3, 7.2, 7.3, 7.6]),
            Trend(label: "Focus time", value: "6 h", change: "+1 h", weeks: [4, 6, 5, 5, 6]),
            Trend(label: "Tasks finished", value: "12", change: "+3", weeks: [7, 10, 9, 10, 12]),
            Trend(label: "Spending", value: "$84", change: "−$8", weeks: [86, 98, 96, 88, 84])
        ]
        if student {
            return Self(heading: "Your day at school", agenda: [
                .init(time: "9:00 AM", title: "Intro to Biology"),
                .init(time: "11:30 AM", title: "Writing seminar"),
                .init(time: "3:00 PM", title: "Open study block")],
                suggestion: "Make the Biology lab chart and outline two findings",
                evidence: [.init(label: "Course note", detail: "Biology lab notes · Plot the two growth curves and describe where they diverge."),
                           .init(label: "Assignment", detail: "Biology lab report · Due tomorrow at noon. Include the chart and a brief discussion."),
                           .init(label: "Calendar", detail: "Today, 3:00–3:45 PM · Open between seminar and the library shift.")],
                deadline: "Biology lab report · \(due) at noon", trends: trends, asOf: asOf)
        }
        return Self(heading: "Your day", agenda: [
            .init(time: "9:00 AM", title: "Planning session"),
            .init(time: "12:00 PM", title: "Lunch with Maya"),
            .init(time: workshopOpenBlock, title: "Open focus block")],
            suggestion: "Draft the library workshop outline",
            evidence: [.init(label: "Example note", detail: "Workshop journal · Start the library workshop with a ten-minute writing exercise."),
                       .init(label: "Example task list", detail: "Draft the library workshop outline · Due tomorrow at 4 PM."),
                       .init(label: "Example calendar", detail: "Today, \(workshopOpenBlock) · Open focus block.")],
            deadline: "Workshop outline · \(due) at 4 PM", trends: trends, asOf: asOf)
    }
}
