import AppKit
import Combine
import EventKit
import SakinaCore
import SwiftUI

@MainActor
struct RhythmLifecycle: ViewModifier {
    let model: AppModel
    let store: RhythmStore
    let example: Bool
    @EnvironmentObject private var apple: AppleAgenda
    @EnvironmentObject private var google: GoogleConnection
    @EnvironmentObject private var reminders: AppleReminders

    func body(content: Content) -> some View {
        content
            .onAppear {
                store.example = example
                store.observe(model: model, apple: apple, google: google, reminders: reminders)
            }
            .onChange(of: example) { _, value in
                store.example = value
                store.synchronize?(true)
            }
    }
}

@MainActor
extension RhythmStore {
    private static var clock: Date {
        #if SAKINA_UI_TESTING
        if let raw = ProcessInfo.processInfo.environment["SAKINA_RHYTHM_NOW"],
           let date = ISO8601DateFormatter().date(from: raw) { return date }
        #endif
        return .now
    }

    func observe(model: AppModel, apple: AppleAgenda, google: GoogleConnection, reminders: AppleReminders) {
        guard observations.isEmpty else { synchronize?(true); return }
        let defaults = UserDefaults.standard
        defaults.register(defaults: ["todayAssistantEnabled": true, "todayAssistantWatchCalendar": true,
                                     "todayAssistantWatchTasks": true, "todayAssistantWatchNotes": true,
                                     "rhythm.briefMinute": DailyRhythm.defaultBriefMinute, "rhythm.showPlan": true, "rhythm.showPrep": true])
        synchronize = { [weak self] refreshNotes in
            guard let self else { return }
            let time = Self.clock
            let enabled = defaults.bool(forKey: "todayAssistantEnabled")
            let watchesCalendar = defaults.bool(forKey: "todayAssistantWatchCalendar")
            let watchesTasks = defaults.bool(forKey: "todayAssistantWatchTasks")
            let useCalendar = enabled && watchesCalendar && !self.example
            let useTasks = enabled && watchesTasks && !self.example
            let googleCalendar = google.connected.contains(.calendar)
            let covered = useCalendar && (apple.enabled || googleCalendar) && (!apple.enabled || apple.rhythmCalendarCovered) &&
                          (!googleCalendar || google.rhythmCalendarCovered)
            let tasks = !useTasks || model.vaultName == nil ? [] : (model.snapshot?.tasks ?? []).filter { !$0.completed }
                .map { RhythmTask.vault($0, now: time) }
            let engine = model.downloadedModel(for: model.ai.engine)
            let ready = engine.map { $0.state == .ready && $0.unavailableReason == nil } ?? true
            let input = RhythmInput(enabled: enabled, example: self.example,
                                    watchesCalendar: watchesCalendar, watchesTasks: watchesTasks,
                                    watchesNotes: defaults.bool(forKey: "todayAssistantWatchNotes"),
                                    showPlan: defaults.bool(forKey: "rhythm.showPlan"), showPrep: defaults.bool(forKey: "rhythm.showPrep"),
                                    briefMinute: defaults.integer(forKey: "rhythm.briefMinute"), vault: model.vaultLocation,
                                    list: reminders.selectedListID, accountRevision: google.accountRevision,
                                    appleCalendar: apple.enabled, googleCalendar: googleCalendar,
                                    events: useCalendar ? apple.rhythmEvents + google.rhythmEvents : [],
                                    tasks: useTasks ? tasks + reminders.rhythmTasks : [],
                                    calendarCovered: covered, engineRevision: model.inferenceRevision, engineReady: ready,
                                    remindersLoaded: useTasks && reminders.hasLoadedSelectedList)
            self.update(input, at: time, model: model, refreshNotes: refreshNotes)
        }
        // App-owned subscriptions keep running while the scene is closed.
        for publisher in [model.objectWillChange, apple.objectWillChange, google.objectWillChange, reminders.objectWillChange,
                          model.qwen.objectWillChange, model.gemma.objectWillChange] {
            publisher.receive(on: DispatchQueue.main).sink { [weak self] in self?.synchronize?(false) }.store(in: &observations)
        }
        let center = NotificationCenter.default
        center.publisher(for: UserDefaults.didChangeNotification)
            .receive(on: DispatchQueue.main).sink { [weak self] _ in self?.synchronize?(false) }.store(in: &observations)
        Timer.publish(every: 30, on: .main, in: .common).autoconnect()
            .sink { [weak self] _ in self?.synchronize?(false) }.store(in: &observations)
        let resumed = center.publisher(for: NSApplication.didBecomeActiveNotification)
            .merge(with: center.publisher(for: .NSCalendarDayChanged), center.publisher(for: .EKEventStoreChanged),
                   NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.didWakeNotification))
            .merge(with: center.publisher(for: .NSSystemTimeZoneDidChange))
        func refreshSources(force: Bool = false) {
            apple.refresh()
            reminders.refresh()
            if !model.samples, defaults.bool(forKey: "todayAssistantEnabled"), defaults.bool(forKey: "todayAssistantWatchCalendar") {
                google.refreshCalendarForToday(force: force)
            }
        }
        refreshInputs = {
            if defaults.bool(forKey: "todayAssistantWatchTasks") { model.refresh() }
            refreshSources(force: true)
        }
        resumed.receive(on: DispatchQueue.main).sink { [weak self] _ in
            refreshSources()
            self?.synchronize?(true)
        }.store(in: &observations)
        refreshSources()
        synchronize?(true)
    }
}
