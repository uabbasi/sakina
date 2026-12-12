import EventKit
import SakinaCore
import SwiftUI

@MainActor
struct RootView: View {
    @ObservedObject var model: AppModel
    @EnvironmentObject private var google: GoogleConnection
    @EnvironmentObject private var news: NewsDesk
    @EnvironmentObject private var apple: AppleAgenda
    @EnvironmentObject private var summaries: ConnectionSummaryStore
    @EnvironmentObject private var tiller: TillerConnection
    @EnvironmentObject private var trello: TrelloConnection
    @AppStorage("setupProgressDismissed") private var hideProgress = false
    @State private var showingTiller = false
    @EnvironmentObject private var canvas: CanvasConnection
    @Environment(\.openWindow) private var openWindow
    @StateObject private var chats = CoachChats()
    @StateObject private var channels = CoachChannels()
    @StateObject private var quoteModules = QuoteModules()
    @State private var connection: FirstConnection?
    @State private var destination: Destination? = .today
    @State private var taskDraft = ""
    @State private var query = ""
    @State private var issuedQuery = ""
    @EnvironmentObject private var rhythm: RhythmStore
    @EnvironmentObject private var reminders: AppleReminders
    @State private var captureRequested = false
    @FocusState private var captureFocused: Bool
    @FocusState private var searchFocused: Bool

    private enum Destination: Hashable {
        case today, search, activity, finance, daybook, tasks, settings, modules, hermes, phone, vault, watches, messaging, coach(String), quote(String)
        var title: String {
            switch self {
            case .today: "Today"
            case .search: "Ask Sakina"
            case .tasks: "To-do"
            case .settings: "Settings"
            case .vault: "Your notes"
            case .watches: "Today suggestions"
            case .messaging: "Messaging"
            case .coach: "Conversation"
            case .activity: "AI & cloud activity"
            case .daybook: "Daybook"
            case .finance: "Finance"
            case .modules: "Modules"
            case .hermes: "Hermes"
            case .phone: "Phone"
            case .quote: "Quotes"
            }
        }
        var symbol: String {
            switch self {
            case .today: "sun.horizon"
            case .search: "bubble.left"
            case .tasks: "checklist"
            case .settings: "gearshape"
            case .vault: "folder"
            case .watches: "sun.horizon"
            case .messaging, .coach: "bubble.left.and.bubble.right"
            case .activity: "clock.arrow.circlepath"
            case .quote: "quote.opening"
            case .daybook: "heart.text.square"
            case .finance: "chart.bar"
            case .modules: "square.grid.2x2"
            case .hermes: "link"
            case .phone: "iphone"
            }
        }
    }

    private var coachRoster: [CoachProfile] {
        CoachDirectory.make(model: model, google: google, apple: apple, reminders: reminders, tiller: tiller, news: news)
    }

    private var phoneProfiles: [CoachProfile] {
        PhoneWorkspaceSources.profiles(model: model, google: google, apple: apple, reminders: reminders,
                                      tiller: tiller, news: news, canvas: canvas, trello: trello)
    }

    private var restoringCoachSources: Set<String> {
        if model.samples { return Set(Messenger.allCases.compactMap(channels.routeCoach)) }
        var awaiting: Set<String> = google.restoringCoachAccount ? ["day", "gmail", "fitbit"] : []
        if tiller.workbook != nil && FinanceLocalStore.hasImports { awaiting.insert("finance") }
        if reminders.selectedListID != nil, reminders.selectedListName == nil {
            awaiting.insert("day")
        }
        return awaiting
    }

    private func refreshCoaches() {
        let roster = coachRoster
        chats.update(roster, vaultScope: model.coachVaultScope, vaultLocation: model.vaultLocation,
                     restoring: restoringCoachSources, channels: channels)
        if case .coach(let id) = destination, !roster.contains(where: { $0.id == id }) { destination = .today }
    }

    private var palette: TodayPalette { TodayPalette(light: model.light) }
    private var hasWorkspaceSources: Bool {
        model.vaultName != nil || apple.enabled || !google.authorized.isEmpty || !news.subscribed.isEmpty ||
            reminders.selectedListID != nil || trello.connected || canvas.selectedCourse != nil || tiller.workbook != nil || FinanceLocalStore.hasImports
    }
    private var visibleSample: DaySample? {
        guard model.samples, model.snapshot?.student == model.student else { return nil }
        return model.snapshot?.sample
    }

    var body: some View {
        Group {
            if model.showSetup {
                SetupView(model: model, hasWorkspaceSources: hasWorkspaceSources)
            } else {
                NavigationSplitView {
                    sidebar
                        .navigationSplitViewColumnWidth(min: 178, ideal: 200, max: 250)
                } detail: {
                    Group {
                        switch destination ?? .today {
                        case .today: today
                        case .search: page { search }
                        case .coach(let id):
                            if let coach = coachRoster.first(where: { $0.id == id }) {
                                CoachRoom(profile: coach, chats: chats, model: model, channels: channels) { destination = .messaging }
                                    .id(coach.scope + model.coachVaultScope.uuidString + coach.id)
                            } else { today }
                        case .messaging: page {
                            backToSettings
                            heading("Messaging", detail: "Choose where to message Sakina.")
                            CoachChannelsSettings(channels: channels, coaches: coachRoster)
                        }
                        case .settings: page {
                            if let connection { ConnectionDetail(selection: connection, model: model) { self.connection = nil } }
                            else { settingsHome }
                        }
                        case .activity: page { backToSettings; AIActivityView(activity: model.activity) }
                        case .watches: page { backToSettings; heading("Daily rhythm", detail: "Choose when to prepare your brief and which sources it may use.")
                            TodayWatchSettings(enabled: $todayAssistantEnabled, watchesCalendar: $watchesCalendar, watchesTasks: $watchesTasks, watchesNotes: $watchesNotes, reset: resetTodayWatchPreferences)
                        }
                        case .vault: page { backToSettings; heading("Your notes", detail: "Choose the folder Sakina can use."); SetupView(model: model, vaultOnly: true) }
                        case .tasks: page { todoPage }
                        case .daybook: DaybookView()
                        case .quote(let id):
                            if let module = quoteModules.enabled.first(where: { $0.id == id }) {
                                QuotesView(model: model, module: module).id(module.id)
                            } else {
                                today
                            }
                        case .finance: if showingTiller { TillerSetupView(tiller: tiller, onClose: { showingTiller = false }) } else { page { finance } }
                        case .modules: page { backToSettings; modules }
                        case .hermes: page {
                            Button { destination = .modules } label: { Label("Modules", systemImage: "arrow.left") }
                                .buttonStyle(.borderless)
                            heading("Hermes", detail: "Try a skill with your morning brief, or take a brief into Hermes Agent.")
                            surface { HermesPreferences() }
                            surface { HermesSkillsView(model: model, rhythm: rhythm) }
                            surface { HermesSharingView(rhythm: rhythm, model: model) }
                        }
                        case .phone: page {
                            backToSettings
                            heading("Phone", detail: "Take your day plan and task capture with you.")
                            surface { PhoneSetupView(model: model, sections: phoneProfiles) }
                        }
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(palette.paper)
                    .navigationTitle("")
                }
                .toolbar {
                    ToolbarItem(placement: .primaryAction) {
                        Button(action: showCapture) { Label("New task", systemImage: "square.and.pencil") }
                            .keyboardShortcut("k", modifiers: .command)
                            .help("New task (⌘K)")
                    }
                }
                .sakinaError(model, inSetup: false)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .sakinaDaybook)) { _ in model.showSetup = false; destination = .daybook }
        .onOpenURL { url in
            guard url == DaybookTimerState.address else { return }
            model.showSetup = false
            destination = .daybook
        }
        .onReceive(NotificationCenter.default.publisher(for: .sakinaSettings)) { _ in
            model.showSetup = false
            openSettings()
        }
        .onAppear { [model, google, apple, reminders, tiller, news, canvas, trello] in
            if trello.connected { trello.refresh() }
            model.phoneQuestion = { [weak model, weak google, weak apple, weak reminders, weak tiller, weak news, weak canvas, weak trello] device, scope, question in
                guard let model, let google, let apple, let reminders, let tiller, let news, let canvas, let trello else { return nil }
                @MainActor func currentProfile() -> CoachProfile? {
                    PhoneWorkspaceSources.profiles(model: model, google: google, apple: apple, reminders: reminders,
                                                  tiller: tiller, news: news, canvas: canvas, trello: trello).first { $0.scope == scope }
                }
                guard let profile = currentProfile() else { return nil }
                if profile.id == "paired-vault" { return await model.answerPairedVault(question, scope: scope) }
                let supportsMemory = !profile.id.hasPrefix("paired-")
                let useMemory = supportsMemory && model.phoneShareMemory && !profile.example
                let vault = model.coachVaultScope
                let revision = model.phoneSourceRevision
                @MainActor func stillShared() -> Bool {
                    !Task.isCancelled && model.phoneSourceRevision == revision && model.coachVaultScope == vault &&
                        model.phoneSharedScopes.contains(scope) && model.phoneDevices.contains(where: { $0.id == device }) &&
                        currentProfile()?.scope == scope
                }
                let memory = useMemory ? (try? await model.coachMemory(profile.id)) : ""
                guard let memory, stillShared() else { return nil }
                // When reflections are shared, read the current file each time so edits or deletions take effect.
                let history = useMemory ? [] : model.phoneHistory[device]?[scope] ?? []
                let response = await CoachAnswer.reply(profile: profile, question: question, history: history, memory: memory,
                                                       model: model, memoryAvailable: useMemory || profile.example)
                guard stillShared() else { return nil }
                if useMemory {
                    guard (try? await model.coachMemory(profile.id)) == memory, stillShared() else { return nil }
                } else {
                    model.phoneHistory[device, default: [:]][scope] = Array((history + ["You: " + question, "Sakina: " + String(response.text.prefix(450))]).suffix(6))
                }
                return PhoneAnswer(text: response.text, credit: response.credit, sources: response.sources)
            }
            model.phoneSections = { [weak model, weak google, weak apple, weak reminders, weak tiller, weak news, weak canvas, weak trello] allowed in
                guard !allowed.isEmpty, let model, let google, let apple, let reminders, let tiller, let news, let canvas, let trello else { return [] }
                let profiles = PhoneWorkspaceSources.profiles(model: model, google: google, apple: apple, reminders: reminders, tiller: tiller, news: news, canvas: canvas, trello: trello)
                return profiles.filter { allowed.contains($0.scope) }.map { profile in
                    var lines = profile.facts
                    if profile.id == "tiller", let workbook = tiller.workbook { lines = CoachDirectory.workbookFacts(workbook.snapshot) }
                    if profile.id == "finance", !profile.example {
                        let statement = try? FinanceLocalStore.spendingStatement()
                        let portfolio = try? FinanceLocalStore.portfolio()
                        lines = CoachDirectory.financeFacts(statement.map(FinanceTransaction.from) ?? [], portfolio?.balances ?? [])
                    }
                    return PhoneSection(title: profile.title, source: profile.source,
                                        lines: lines.isEmpty ? [profile.subtitle] : lines, example: profile.example, conversationID: profile.scope,
                                        allowsCloudReview: profile.id == "paired-vault" && model.phoneShareCloud && model.ai.route.allowsCloud && model.chatGPT.activeAccount?.canUsePlan == true)
                }
            }
        }
        .onChange(of: coachRoster, initial: true) { _, _ in refreshCoaches() }
        .onChange(of: model.coachVaultScope) { _, _ in refreshCoaches() }
        .onChange(of: restoringCoachSources) { _, _ in refreshCoaches() }
        .modifier(RhythmLifecycle(model: model, store: rhythm, example: model.samples))
        .modifier(AutomaticSummaries(model: model, qwen: model.qwen, gemma: model.gemma))
        .tint(palette.accent)
        .onChange(of: model.showSetup) { _, open in
            if !open, destination != .settings { destination = .today }
        }
        .onChange(of: quoteModules.enabled.map(\.id)) { _, visibleIDs in
            if case .quote(let id) = destination, !visibleIDs.contains(id) { destination = .today }
        }
        .onChange(of: model.vaultLocation) { _, _ in
            taskDraft = ""
            query = ""
            issuedQuery = ""
            captureRequested = false
        }
    }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 10) {
                Image("MoonpathMark").foregroundStyle(palette.accent).accessibilityHidden(true)
                Text("Sakina").font(.system(size: 24, weight: .medium, design: .serif)).foregroundStyle(sidebarText)
            }
            .padding(.horizontal, 20).padding(.top, 13).padding(.bottom, 22)
            List(selection: $destination) {
                Section {
                    navigationRows([.today, .search, .tasks, .daybook, .finance])
                    ForEach(quoteModules.enabled) { module in
                        let item = Destination.quote(module.id)
                        Label {
                            Text(verbatim: module.name)
                        } icon: {
                            Image(systemName: item.symbol).foregroundStyle(sidebarText)
                        }
                        .foregroundStyle(sidebarText)
                        .padding(.vertical, 4).tag(item)
                        .accessibilityIdentifier("nav-" + module.id)
                    }
                } header: {
                    Text("Workspace").foregroundStyle(sidebarText.opacity(0.72))
                }
                Section {
                    ForEach(coachRoster) { coach in
                        Button { destination = .coach(coach.id) } label: {
                            HStack(spacing: 8) {
                                Image(systemName: coach.symbol).frame(width: 17)
                                Text(coach.title)
                                if channels.inbox.contains(where: { $0.coachID == coach.id }) {
                                    Image(systemName: "message.fill").font(.caption2).accessibilityLabel("New message")
                                }
                            }.frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                        }.buttonStyle(.plain).foregroundStyle(sidebarText).padding(.vertical, 4)
                            .tag(Destination.coach(coach.id)).accessibilityIdentifier("nav-coach-" + coach.id)
                    }
                } header: { Text("Conversations").foregroundStyle(sidebarText.opacity(0.72)) }
            }
            .listStyle(.sidebar)
            Divider().padding(.horizontal, 14)
            VStack(alignment: .leading, spacing: 12) {
                Button { model.light.toggle() } label: {
                    Image(systemName: model.light ? "sun.max" : "moon").frame(width: 22, height: 22)
                }
                .accessibilityLabel("Appearance")
                .accessibilityValue(model.light ? "Daftar, light" : "Ink, dark")
                .help(model.light ? "Switch to dark appearance" : "Switch to light appearance")
                if !hideProgress && readyCount < setupChecks.count {
                    HStack {
                        Button { openSettings() } label: { Text("\(readyCount) of \(setupChecks.count) connected") }
                        Spacer()
                        Button { hideProgress = true } label: { Image(systemName: "xmark") }
                            .accessibilityLabel("Dismiss setup reminder")
                    }.font(.caption)
                    ProgressView(value: Double(readyCount), total: Double(setupChecks.count))
                }
                Button { openSettings() } label: { Label("Settings", systemImage: "gearshape") }
                    .accessibilityIdentifier("nav-settings")
            }
            .buttonStyle(.plain).foregroundStyle(sidebarText.opacity(0.82)).padding(19)
        }
    }

    private func navigationRows(_ items: [Destination]) -> some View {
        ForEach(items, id: \.self) { item in
            Label { Text(item.title) } icon: { Image(systemName: item.symbol).foregroundStyle(sidebarText) }
                .foregroundStyle(sidebarText)
                .padding(.vertical, 4).tag(item)
                .accessibilityIdentifier("nav-" + String(describing: item))
        }
    }

    private var sidebarText: Color {
        model.light ? Color(white: 0.13) : Color(white: 0.90)
    }

    private func page<Content: View>(@ViewBuilder content: () -> Content) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 26, content: content)
                .frame(maxWidth: 825, alignment: .leading)
                .padding(.horizontal, 32).padding(.top, 22).padding(.bottom, 42)
                .frame(maxWidth: .infinity)
        }
    }

    @AppStorage("todayAssistantEnabled") private var todayAssistantEnabled = true
    @AppStorage("todayAssistantWatchCalendar") private var watchesCalendar = true
    @AppStorage("todayAssistantWatchTasks") private var watchesTasks = true
    @AppStorage("todayAssistantWatchNotes") private var watchesNotes = true

    private func resetTodayWatchPreferences() {
        todayAssistantEnabled = true
        watchesCalendar = true
        watchesTasks = true
        watchesNotes = true
        for key in ["todayAssistantEnabled", "todayAssistantHiddenDay", "todayAssistantWatchCalendar",
                    "todayAssistantWatchTasks", "todayAssistantWatchNotes", "rhythm.briefMinute", "rhythm.showPrep", "rhythm.showPlan"] {
            UserDefaults.standard.removeObject(forKey: key)
        }
    }

    private var today: some View {
        ScrollViewReader { proxy in
            page {
                let example = model.samples
                let scene = timeOfDay(at: .now)
                VStack(alignment: .leading, spacing: 8) {
                    eyebrow(example ? "Fictional example day" : Date.now.formatted(.dateTime.weekday(.wide).month(.wide).day()))
                    Text(example ? "A morning with Sakina." : scene.greeting)
                        .font(.system(size: 41, weight: .regular, design: .serif))
                        .accessibilityAddTraits(.isHeader)
                    if example {
                        HStack {
                            Text("Try a brief, make a plan, and open a meeting note.").font(.callout)
                            Spacer()
                            Button("Hide example") { model.samples = false }
                                .buttonStyle(.bordered)
                        }
                    }
                }
                .padding(22).frame(maxWidth: .infinity, alignment: .leading)
                .foregroundStyle(.white)
                .background {
                    GeometryReader { geo in
                        Image(example ? "DawnMeadow" : scene.landscape)
                            .resizable().scaledToFill().frame(width: geo.size.width, height: geo.size.height)
                            .clipped().overlay(LinearGradient(colors: [.black.opacity(0.75), .black.opacity(0.38)], startPoint: .leading, endPoint: .trailing))
                    }.accessibilityHidden(true)
                }.clipShape(.rect(cornerRadius: 15))
                if todayAssistantEnabled {
                    RhythmCards(store: rhythm, model: model) { destination = .hermes }
                } else {
                    Button("Set up daily rhythm") { destination = .watches }
                }
                if !example {
                    if let course = canvas.selectedCourse {
                        surface {
                            if canvas.hasLoaded {
                                CanvasCoursework(course: course, assignments: canvas.assignments, example: false, now: .now,
                                                 events: rhythm.input?.example == false ? rhythm.input?.events ?? [] : [],
                                                 calendarCovered: rhythm.input?.example == false && rhythm.input?.calendarCovered == true)
                            } else {
                                sectionTitle(course.name)
                                if canvas.busy { ProgressView("Reading Canvas…").controlSize(.small) }
                                else {
                                    Text(canvas.message ?? "Refresh Canvas to see this course’s assignments.")
                                    Button("Refresh Canvas") { canvas.refresh() }
                                }
                            }
                            Button("Manage Canvas") { openSettings(.canvas) }.buttonStyle(.borderless)
                        }
                    }
                    if apple.enabled {
                        VStack(alignment: .leading, spacing: 8) {
                            sectionTitle("Apple Calendar")
                            if apple.entries.isEmpty { Text("No events on your Apple calendars today.").foregroundStyle(.secondary) }
                            ForEach(apple.visibleEntries(at: .now)) { event in
                                LabeledContent(event.title, value: event.time)
                                Divider()
                            }
                            ConnectionSummaryView(store: summaries, source: "apple-calendar")
                        }
                    }
                    GoogleTodayView(connection: google, onCapture: model.vaultName == nil ? nil : { title in
                        showCapture()
                        taskDraft = title
                    }).id("google-calendar")
                    FitbitTodayView(connection: google)
                    if model.vaultName != nil {
                        VaultTodayView(model: model)
                        tasks.id("tasks")
                    }
                    HStack {
                        Button("See an example") { model.samples = true }.accessibilityIdentifier("show-example")
                        Button("Choose connections") { openSettings() }
                    }.buttonStyle(.bordered)
                    NewsTodayView(desk: news, sample: false)
                } else if let sample = visibleSample {
                    if model.student { dayPlan(sample) }
                    trends(sample)
                    ExampleBrief(student: model.student)
                }
            }
            .onChange(of: captureRequested, initial: true) { _, requested in
                guard requested else { return }
                proxy.scrollTo("tasks", anchor: .top)
                captureFocused = true
                captureRequested = false
            }
        }
    }

    private func timeOfDay(at date: Date) -> (greeting: String, landscape: String) {
        switch Calendar.current.component(.hour, from: date) {
        case 5..<12: ("Good morning.", "DawnMeadow")
        case 12..<18: ("Good afternoon.", "Tideland")
        default: ("Good evening.", "Moonlake")
        }
    }

    private func dayPlan(_ sample: DaySample) -> some View {
        VStack(alignment: .leading, spacing: 15) {
            HStack {
                sectionTitle(model.student ? "Example course day" : "Example day plan")
                Spacer()
                Button("Hide example") { model.samples = false }.buttonStyle(.borderless)
            }
            Text("Fictional schedule · " + sample.asOf).font(.callout).foregroundStyle(.secondary)
            VStack(spacing: 0) {
                ForEach(sample.agenda) { entry in
                    Divider()
                    HStack(alignment: .firstTextBaseline, spacing: 18) {
                        Text(entry.time).font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                            .frame(width: 110, alignment: .leading)
                        Text(entry.title).font(.system(size: 16, weight: .medium))
                        Spacer(minLength: 0)
                    }.padding(.vertical, 10).accessibilityElement(children: .combine)
                }
                Divider()
            }
            Label(sample.deadline, systemImage: "calendar.badge.clock").foregroundStyle(.secondary)
        }
    }

    private func trends(_ sample: DaySample) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            sectionTitle("This week against the last four")
            Text("Oldest week first · latest week highlighted")
                .font(.caption)
                .foregroundStyle(.secondary)
            Grid(alignment: .leading, horizontalSpacing: 14, verticalSpacing: 6) {
                ForEach(sample.trends) { trend in
                    let maxValue = CGFloat(max(1, trend.weeks.max() ?? 1))
                    GridRow {
                        Text(trend.label)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Text(trend.value).fontWeight(.semibold).monospacedDigit()
                            .gridColumnAlignment(.trailing)
                        Text(trend.change).foregroundStyle(.secondary).monospacedDigit()
                            .gridColumnAlignment(.trailing)
                        HStack(alignment: .bottom, spacing: 3) {
                            ForEach(trend.weeks.indices, id: \.self) { index in
                                RoundedRectangle(cornerRadius: 1.5)
                                    .fill(palette.accent.opacity(index == trend.weeks.count - 1 ? 1 : 0.45))
                                    .frame(width: 8, height: max(2, CGFloat(trend.weeks[index]) / maxValue * 20))
                            }
                        }
                        .accessibilityHidden(true)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityValue("Weeks, oldest first: " + trend.weeks.map { $0.formatted() }.joined(separator: ", "))
                }
            }
        }
    }

    private var tasks: some View {
        VStack(alignment: .leading, spacing: 13) {
            sectionTitle("Your tasks")
            HStack(spacing: 10) {
                Image(systemName: "plus").foregroundStyle(.secondary).accessibilityHidden(true)
                TextField("New task", text: $taskDraft, prompt: Text("Add something to do…"))
                    .textFieldStyle(.plain).focused($captureFocused).onSubmit(saveDraft)
                    .accessibilityIdentifier("task-input")
                Button("Add", action: saveDraft)
                    .disabled(taskDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.saving)
            }
            .padding(12).background(palette.card, in: .rect(cornerRadius: 9))
            .overlay { RoundedRectangle(cornerRadius: 9).strokeBorder(captureFocused ? palette.accent : palette.line).allowsHitTesting(false) }
            if model.saving {
                Label("Saving to your vault…", systemImage: "clock").font(.callout)
            } else if let confirmation = model.lastCapture {
                Label(confirmation, systemImage: "checkmark.circle").foregroundStyle(palette.accent)
                    .font(.callout).accessibilityAddTraits(.updatesFrequently)
            }
            ForEach(model.snapshot?.tasks ?? []) { task in
                Button { model.complete(task) } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 9) {
                        Image(systemName: task.completed ? "checkmark.circle.fill" : "circle").foregroundStyle(palette.accent)
                        Text(task.title).strikethrough(task.completed)
                            .foregroundStyle(task.completed ? .secondary : .primary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                }
                .buttonStyle(.plain).accessibilityLabel(task.title)
                .accessibilityValue(task.completed ? "Completed" : "Open")
                .accessibilityHint(task.completed ? "Reopen task" : "Complete task")
                Divider()
            }
            ConnectionSummaryView(store: summaries, source: "tasks")
        }
    }

    @ViewBuilder private var search: some View {
        heading("Ask Sakina", detail: "What would you like to know from your notes?")
        if let vault = model.vaultName {
            surface {
                Label(vault, systemImage: "folder").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                TextField("Ask a question about your notes", text: $query)
                    .lineLimit(1).textFieldStyle(.plain).font(.title3).focused($searchFocused)
                    .accessibilityIdentifier("ask.question")
                    .onSubmit(askQuestion).onAppear { searchFocused = true }
                    .onChange(of: query) { _, value in
                        if value != issuedQuery && (model.pendingQuestion != nil || model.answering) { model.cancelAsk() }
                    }
                HStack {
                    if model.answering { Button("Cancel", action: model.cancelAsk) }
                    else if model.pendingQuestion == nil {
                        Button("Ask", action: askQuestion).buttonStyle(.borderedProminent)
                            .disabled(trimmedQuery.isEmpty).accessibilityIdentifier("ask.submit")
                        if model.ai.route == .subscription {
                            Button("Preview before sending") { issuedQuery = query; model.reviewForChatGPT(query) }
                                .disabled(trimmedQuery.isEmpty)
                        }
                    }
                    Spacer()
                    Button { openSettings(.ai) } label: {
                        Label(model.ai.route.rawValue, systemImage: model.ai.route == .subscription ? "cloud" : "laptopcomputer")
                    }.buttonStyle(.borderless).accessibilityLabel("Change AI preferences")
                }
                if model.ai.route == .subscription {
                    Text("Ask sends your question and one matching passage to your ChatGPT account.")
                        .font(.callout).foregroundStyle(.secondary)
                }
            }.task(id: model.ai.route) { if model.ai.route == .subscription { await model.chatGPT.load() } }
            if query == issuedQuery {
                if model.answering { ProgressView(model.progress).controlSize(.small) }
                if let question = model.pendingQuestion, let first = model.passages.first, model.ai.route.allowsCloud {
                    surface {
                        HostedQuestionReview(model: model, chatGPT: model.chatGPT, question: question,
                                             excerpt: first.answerEvidence, reviewID: model.reviewID).id(model.reviewID)
                    }
                } else if let answer = model.answer {
                    surface {
                        Label(answer.generated ? (answer.cloud ? "Answered by ChatGPT" : "Answered on this Mac") : "From your notes",
                              systemImage: answer.cloud ? "cloud" : "laptopcomputer")
                            .font(.headline).foregroundStyle(.tint).accessibilityIdentifier("answer.location")
                        Text(verbatim: answer.text).font(.title3).textSelection(.enabled).accessibilityIdentifier("answer.text")
                        Text(verbatim: answer.credit).font(.caption).foregroundStyle(.secondary).accessibilityIdentifier("answer.receipt")
                        Divider()
                        Button { model.open(answer.source) } label: { Label(answer.source.title, systemImage: "doc.text") }
                            .buttonStyle(.borderless).accessibilityLabel("Read source: " + answer.source.title)
                            .accessibilityIdentifier("answer.source")
                        Text(verbatim: answer.evidence).font(.callout).foregroundStyle(.secondary)
                            .textSelection(.enabled).accessibilityIdentifier("answer.evidence")
                        if model.ai.route == .localFirst {
                            Button("Get a second opinion from ChatGPT…") { model.reviewForChatGPT(query) }
                        }
                    }
                } else if model.ai.route == .off, let first = model.passages.first {
                    surface {
                        Text("AI is paused").font(.headline)
                        Text(first.text).textSelection(.enabled)
                        Button(first.title) { model.open(first) }
                    }
                } else if !issuedQuery.isEmpty && !model.answering && model.passages.isEmpty {
                    Text("I couldn’t find enough in “\(vault)” to answer that. Try the name of the note or one more detail.")
                        .accessibilityIdentifier("ask.noEvidence")
                }
            }
        } else {
            surface {
                sectionTitle("Which notes should I use?")
                Text("Choose a folder so Sakina can answer with the passage it found.")
                Button("Choose my notes") { destination = .vault }.buttonStyle(.borderedProminent)
            }
        }
    }

    @ViewBuilder private var finance: some View {
        heading("Finance", detail: "Follow your spending and see what you own and owe.")
        Button(tiller.workbook == nil ? "Connect a Tiller workbook…" : "Manage Tiller workbook…") { showingTiller = true }
            .accessibilityIdentifier("finance.tiller")
        FinanceDashboardView(showExamples: model.samples, tiller: tiller.workbook?.snapshot)
    }

    @ViewBuilder private var modules: some View {
        heading("Modules", detail: "Choose the pieces that belong in your workspace.")
        settingsCard("Hermes", "Use a skill on your Mac or share a brief with Hermes Agent.", "link") { destination = .hermes }
            .accessibilityIdentifier("modules.hermes")
        settingsCard("Canvas", canvas.selectedCourse?.name ?? "Read assignments from one course.", "graduationcap") { openSettings(.canvas) }
        surface { QuoteModulesView(store: quoteModules) }
        settingsCard("Daily rhythm", "Morning brief, day plan, and meeting prep.", "sun.horizon") { destination = .watches }
        settingsCard("Course example", "Explore a fictional student day.", "graduationcap") {
            model.student.toggle(); model.samples = true; destination = .today
        }.accessibilityIdentifier("course-example")
    }

    private var setupChecks: [Bool] {
        [model.vaultName != nil, apple.enabled || googleReady(.calendar), googleReady(.gmail),
         googleReady(.drive), google.fitbitStatus.readVerified, tiller.workbook != nil, !news.subscribed.isEmpty, reminders.selectedListID != nil, trello.connected && trello.lastLoaded != nil && !trello.refreshFailed] + (canvas.connected ? [canvas.selectedCourse != nil] : [])
    }
    private var readyCount: Int { setupChecks.filter { $0 }.count }
    private func googleReady(_ source: GoogleSource) -> Bool {
        google.connected.contains(source) && google.fetched[source] != nil && google.failures[source] == nil
    }

    private func connectionStatus(_ sources: [GoogleSource], available: String, includesAppleCalendar: Bool = false) -> String {
        var connected = sources.filter(googleReady).map(\.name)
        if includesAppleCalendar && apple.enabled { connected.insert("Apple Calendar", at: 0) }
        let pending = sources.filter { !googleReady($0) && (google.lastRequested.contains($0) ||
            (google.hasSavedClient && google.selection.contains($0))) }.map(\.name)
        var lines: [String] = []
        if !pending.isEmpty { lines.append("Finish setup for " + pending.formatted() + ".") }
        if !connected.isEmpty { lines.append(connected.formatted() + " connected.") }
        return lines.isEmpty ? available : lines.joined(separator: " ")
    }

    private func openSettings(_ selection: FirstConnection? = nil) {
        connection = selection
        destination = .settings
    }
    private var backToSettings: some View {
        Button { openSettings() } label: { Label("Settings", systemImage: "arrow.left") }
            .buttonStyle(.borderless).accessibilityIdentifier("settings.back")
    }

    private func settingsCard(_ title: String, _ detail: String, _ symbol: String,
                              action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(alignment: .top, spacing: 12) {
                Image(systemName: symbol).font(.title3).foregroundStyle(.tint).frame(width: 24)
                VStack(alignment: .leading, spacing: 5) {
                    Text(title).font(.headline)
                    Text(detail).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 2)
            }.padding(15).frame(maxWidth: .infinity, minHeight: 76, alignment: .leading)
                .background(palette.card, in: RoundedRectangle(cornerRadius: 12))
                .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(palette.line) }
                .contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityLabel(title)
    }

    private var settingsHome: some View {
        VStack(alignment: .leading, spacing: 18) {
            heading("Settings", detail: "Choose what Sakina can see and how it helps.")
            Button("Revisit welcome") {
                destination = .today
                model.showSetup = true
            }.buttonStyle(.borderless)
            sectionTitle("Your assistant")
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 225))], alignment: .leading, spacing: 10) {
                settingsCard("Daily rhythm", "Brief time, sources and suggestions.", "sun.horizon") { destination = .watches }
                settingsCard("AI preferences", model.ai.route.rawValue, "laptopcomputer") { openSettings(.ai) }
                settingsCard("AI & cloud activity", "See what ran here and what left your Mac.", "clock.arrow.circlepath") { destination = .activity }
                settingsCard("Modules", "Hermes skills, quotes and daily suggestions.", "square.grid.2x2") { destination = .modules }
                settingsCard("Module help", "Ask about a connection or work through an idea.", "questionmark.bubble") {
                    model.moduleHelpSelection = "workspace"
                    openWindow(id: "module-help")
                }
                    .accessibilityIdentifier("settings.moduleHelp")
                settingsCard("Messaging", "Continue a conversation through Signal, Telegram or WhatsApp.", "bubble.left.and.bubble.right") { destination = .messaging }
                    .accessibilityIdentifier("settings.messaging")
                settingsCard("Phone", model.phoneActive ? "Private connection running" : "Set up private phone access.", "iphone") { destination = .phone }
            }
            sectionTitle("Your connections")
            Text("\(readyCount) of \(setupChecks.count) connected. Choose the ones you use.").font(.callout).foregroundStyle(.secondary)
            if hideProgress && readyCount < setupChecks.count {
                Button("Show setup progress in the sidebar") { hideProgress = false }.buttonStyle(.borderless)
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 225))], alignment: .leading, spacing: 10) {
                settingsCard("Notes folder", model.vaultName ?? "Choose or create a folder.", "folder") { destination = .vault }
                settingsCard("Calendar, mail & files", connectionStatus([.calendar, .gmail, .drive], available: "Apple Calendar, Gmail, Google Calendar and Drive.", includesAppleCalendar: true), "calendar") { openSettings(.calendar) }
                settingsCard("Fitbit", google.fitbitStatus.title, "figure.walk") { openSettings(.fitbit) }
                settingsCard("Tiller", tiller.workbook?.title ?? "Choose a finance workbook.", "tablecells") { destination = .finance; showingTiller = true }
                settingsCard("Apple Reminders", reminders.selectedListName ?? "Choose one list to read.", "list.bullet") { openSettings(.reminders) }
                settingsCard("Canvas", canvas.selectedCourse?.name ?? (canvas.connected ? "Choose a course." : "Bring deadlines from a course calendar."), "graduationcap") { openSettings(.canvas) }
                settingsCard("Trello", trello.connected ? (trello.refreshFailed ? "Check board connection" : (trello.lastLoaded == nil ? "Board saved · awaiting refresh" : (trello.usesPublicBoard ? "Public board connected" : "Board calendar connected"))) : "Bring in a board’s dated cards.", "checklist") { openSettings(.trello) }
                settingsCard("News", news.subscribed.isEmpty ? "Pick your publications." : "\(news.subscribed.count) publications", "newspaper") { openSettings(.news) }
            }
        }
    }

    @ViewBuilder private var todoPage: some View {
        heading("To-do", detail: "Keep track of what you want to do next.")
        if model.vaultName != nil { tasks }
        else {
            surface {
                sectionTitle("My tasks")
                Text("Choose a notes folder to keep your list on this Mac.")
                Button("Choose my notes") { destination = .vault }
            }
        }
        surface {
            sectionTitle("Apple Reminders")
            if let name = reminders.selectedListName {
                Text(name).font(.callout).foregroundStyle(.secondary)
                if reminders.rhythmTasks.isEmpty {
                    Text(reminders.hasLoadedSelectedList ? "No unfinished reminders in this list." :
                            (reminders.message.isEmpty ? "Reading this list…" : reminders.message))
                }
                ForEach(reminders.rhythmTasks, id: \.id) { reminder in
                    HStack {
                        Text(reminder.title)
                        Spacer()
                        if let due = reminder.due { Text(due.formatted(date: .abbreviated, time: .omitted)).foregroundStyle(.secondary) }
                    }
                }
            }
            Button(reminders.selectedListID == nil ? "Choose a Reminders list" : "Manage Reminders list") { openSettings(.reminders) }
        }
        surface {
            sectionTitle("Trello")
            if trello.connected {
                let today = Calendar.current.startOfDay(for: .now)
                let upcoming = trello.cards.filter { $0.date >= today }
                if trello.lastLoaded != nil {
                    Text(upcoming.isEmpty ? "No upcoming dated cards." : "Upcoming board dates").foregroundStyle(.secondary)
                }
                if let last = trello.lastLoaded { Text("Last read " + last.formatted()).font(.caption).foregroundStyle(.secondary) }
                ForEach(upcoming) { card in
                    LabeledContent(card.title, value: card.date.formatted(date: .abbreviated, time: card.allDay ? .omitted : .shortened))
                }
                if let status = trello.status { Text(status).font(.caption).foregroundStyle(.secondary) }
            }
            Button(trello.connected ? "Manage board" : "Connect a Trello board") { openSettings(.trello) }
        }
        Text("Todoist · Planned").font(.callout).foregroundStyle(.secondary)
    }

    private func heading(_ title: String, detail: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.system(size: 40, weight: .regular, design: .serif)).accessibilityAddTraits(.isHeader)
            Text(detail).font(.body).foregroundStyle(.secondary)
        }
    }

    private func eyebrow(_ text: String) -> some View {
        Text(text.uppercased()).font(.system(size: 10, weight: .semibold)).tracking(1.6).foregroundStyle(.secondary)
    }

    private func sectionTitle(_ title: String) -> some View {
        Text(title).font(.system(size: 25, weight: .regular, design: .serif)).accessibilityAddTraits(.isHeader)
    }

    private func surface<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 12, content: content)
            .padding(20).frame(maxWidth: .infinity, alignment: .leading)
            .background(palette.card, in: .rect(cornerRadius: 13))
            .overlay { RoundedRectangle(cornerRadius: 13).strokeBorder(palette.line).allowsHitTesting(false) }
    }

    private func showCapture() {
        if model.samples { model.samples = false }
        destination = .today
        guard model.vaultName != nil else { model.showSetup = true; return }
        captureRequested = true
    }

    private func saveDraft() {
        let title = taskDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty, !model.saving else { return }
        Task {
            if await model.capture(title), taskDraft.trimmingCharacters(in: .whitespacesAndNewlines) == title { taskDraft = "" }
        }
    }

    private var trimmedQuery: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }
    private func askQuestion() {
        guard !trimmedQuery.isEmpty, model.pendingQuestion == nil, !model.answering else { return }
        issuedQuery = query
        model.ask(query)
    }
}

private struct TodayPalette {
    var light: Bool
    var paper: Color { light ? Color(red: 0.975, green: 0.963, blue: 0.935) : Color(red: 0.068, green: 0.080, blue: 0.083) }
    var card: Color { light ? Color(red: 0.999, green: 0.991, blue: 0.965) : Color(red: 0.105, green: 0.119, blue: 0.120) }
    var line: Color { light ? .black.opacity(0.12) : .white.opacity(0.11) }
    var accent: Color { light ? Color(red: 0.24, green: 0.37, blue: 0.34) : Color(red: 0.72, green: 0.83, blue: 0.77) }
}
