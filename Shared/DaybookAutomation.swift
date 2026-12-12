import SwiftUI
import Combine
import UserNotifications
import SakinaCore
#if os(iOS)
import BackgroundTasks
import UIKit
#else
import AppKit
#endif

@MainActor
enum DaybookAutomation {
    nonisolated static let refreshID = "org.sakina.workspace.iphone.daybook-refresh"

    static func start() {
        DaybookNotificationHandler.install()
        DaybookScheduledBackup.shared.start()
    }

    static func backgroundRefresh() async {
        await DaybookScheduledBackup.shared.refreshInBackground()
    }
}

/// The immutable permission binds a server, a verified login and the selected
/// records. Editing or forgetting the server requires fresh authorization.
@MainActor
final class DaybookScheduledBackup: ObservableObject {
    static let shared = DaybookScheduledBackup()
    @Published private(set) var permission: DaybookBackupPermission?
    @Published private(set) var lastSuccess: Date?
    @Published private(set) var issue: String?
    @Published private(set) var busy = false
    private let defaults = UserDefaults.standard
    private let key = "daybook.autoBackup."
    private var observers: Set<AnyCancellable> = []
    private var journalChanges: AnyCancellable?
    private var upload: Task<Void, Never>?
    private var uploadID: UUID?
    private var lastAttempt: Date?
    #if os(macOS)
    private var timer: NSBackgroundActivityScheduler?
    #endif

    private init() {
        // The authorization is device-only Keychain data. Migrating app preferences to a new
        // device cannot authorize that device to send a journal to a server.
        if defaults.bool(forKey: key + "enabled"), let saved = try? LocalSecrets.read(key + "permission") {
            permission = try? JSONDecoder().decode(DaybookBackupPermission.self, from: saved)
        }
        lastSuccess = defaults.object(forKey: key + "success") as? Date
        lastAttempt = defaults.object(forKey: key + "attempt") as? Date
        issue = defaults.string(forKey: key + "issue")
    }

    func start() {
        guard observers.isEmpty else { return }
        #if os(iOS)
        let active = NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)
            .merge(with: NotificationCenter.default.publisher(for: UIApplication.protectedDataDidBecomeAvailableNotification))
        NotificationCenter.default.publisher(for: UIApplication.protectedDataWillBecomeUnavailableNotification)
            .receive(on: RunLoop.main).sink { _ in DaybookStore.shared.markLocked() }.store(in: &observers)
        #else
        let active = NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)
        #endif
        active.receive(on: RunLoop.main).sink { [weak self] _ in
            DaybookStore.shared.retryLoadingIfNeeded()
            self?.restoreAfterUnlock()
            self?.schedule()
            self?.launchIfDue()
        }.store(in: &observers)
        NotificationCenter.default.publisher(for: UserDefaults.didChangeNotification).receive(on: RunLoop.main).sink { [weak self] _ in
            self?.checkDestination()
        }.store(in: &observers)
        checkDestination()
        if permission != nil { observeJournal(); schedule(); launchIfDue() }
    }

    func authorize(_ grant: DaybookBackupPermission) throws {
        guard destination == grant.origin, !grant.login.isEmpty else { throw DaybookError("Check this server again before enabling backups.") }
        let saved = try JSONEncoder().encode(grant)
        stop()
        try LocalSecrets.save(saved, account: key + "permission")
        defaults.set(true, forKey: key + "enabled")
        permission = grant
        observeJournal()
        schedule()
        launchIfDue()
    }

    func preparePermission(address: String, includeMood: Bool) async throws -> DaybookBackupPermission {
        let client = try DaybookHomeClient(address: address)
        let login = try await client.listing().login
        guard destination == client.origin.absoluteString, !login.isEmpty else { throw DaybookError("The backup destination changed. Review it again.") }
        // Keep fasting-only copies independent of any full-journal backup history.
        let installKey = key + "install." + client.origin.absoluteString + "|" + login + (includeMood ? "|journal" : "|fasting")
        let id = defaults.string(forKey: installKey).flatMap(UUID.init(uuidString:)) ?? UUID()
        defaults.set(id.uuidString, forKey: installKey)
        return DaybookBackupPermission(origin: client.origin.absoluteString, login: login, includeMood: includeMood, install: id)
    }

    func stop() {
        upload?.cancel()
        upload = nil
        uploadID = nil
        busy = false
        permission = nil
        issue = nil
        lastSuccess = nil
        lastAttempt = nil
        journalChanges = nil
        for field in ["enabled", "success", "attempt", "issue"] { defaults.removeObject(forKey: key + field) }
        try? LocalSecrets.remove(key + "permission")
        #if os(iOS)
        BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: DaybookAutomation.refreshID)
        #else
        timer?.invalidate()
        timer = nil
        #endif
    }

    private func restoreAfterUnlock() {
        guard permission == nil, journalAvailable, defaults.bool(forKey: key + "enabled") else { return }
        do {
            guard let data = try LocalSecrets.read(key + "permission") else {
                stop()
                return
            }
            permission = try JSONDecoder().decode(DaybookBackupPermission.self, from: data)
            checkDestination()
            if permission != nil { observeJournal(); schedule() }
        } catch { issue = error.localizedDescription }
    }

    private var destination: String? {
        defaults.string(forKey: "daybook.home.address").flatMap { try? DaybookHomeClient(address: $0).origin.absoluteString }
    }

    private func checkDestination() {
        if let permission, permission.origin != destination { stop() }
    }

    private var journalAvailable: Bool {
        (try? DaybookStore.shared.readJournal()) != nil
    }

    private func observeJournal() {
        guard journalAvailable, journalChanges == nil else { return }
        journalChanges = DaybookStore.shared.$journal.dropFirst().debounce(for: .seconds(1), scheduler: RunLoop.main)
            .sink { [weak self] _ in self?.launchIfDue() }
    }

    private func schedule() {
        guard permission != nil, journalAvailable else { return }
        #if os(iOS)
        let request = BGAppRefreshTaskRequest(identifier: DaybookAutomation.refreshID)
        let dailyDue = (lastSuccess ?? .distantPast).addingTimeInterval(86_400)
        request.earliestBeginDate = max(Date().addingTimeInterval(900), dailyDue)
        // iOS may decline background refresh. App launch and foregrounding use the same due check.
        try? BGTaskScheduler.shared.submit(request)
        #else
        if timer == nil {
            let scheduler = NSBackgroundActivityScheduler(identifier: "org.sakina.workspace.daybook-refresh")
            scheduler.interval = 3600
            scheduler.tolerance = 300
            scheduler.repeats = true
            scheduler.schedule { completion in
                Task { @MainActor in
                    await DaybookScheduledBackup.shared.refreshInBackground()
                    completion(.finished)
                }
            }
            timer = scheduler
        }
        #endif
    }

    func refreshInBackground() async {
        checkDestination()
        guard permission != nil else { return }
        launchIfDue()
        if let upload {
            await withTaskCancellationHandler(operation: { await upload.value }, onCancel: { upload.cancel() })
        }
        schedule()
    }

    func launchIfDue(force: Bool = false) {
        checkDestination()
        guard let grant = permission, journalAvailable, upload == nil else { return }
        observeJournal()
        guard force || DaybookBackupPermission.isDue(now: Date(), lastSuccess: lastSuccess, lastAttempt: lastAttempt) else { return }
        let id = UUID()
        uploadID = id
        busy = true
        upload = Task { [weak self] in
            guard let self else { return }
            defer {
                if uploadID == id { upload = nil; uploadID = nil; busy = false; schedule() }
            }
            do {
                try Task.checkCancellation()
                let now = Date()
                guard let data = try grant.payload(from: DaybookStore.shared.readJournal(), at: now) else { return }
                guard permission == grant, destination == grant.origin else { return }
                lastAttempt = now
                defaults.set(now, forKey: key + "attempt")
                let client = try DaybookHomeClient(address: grant.origin)
                try await client.upload(data, install: grant.install, login: grant.login)
                try Task.checkCancellation()
                guard permission == grant, uploadID == id else { return }
                lastSuccess = now
                defaults.set(now, forKey: key + "success")
                issue = nil
                defaults.removeObject(forKey: key + "issue")
            } catch {
                if permission == grant && uploadID == id && !Task.isCancelled {
                    issue = error.localizedDescription
                    defaults.set(issue, forKey: key + "issue")
                }
            }
        }
    }
}

struct DaybookScheduledBackupView: View {
    @ObservedObject private var backup = DaybookScheduledBackup.shared
    @AppStorage("daybook.home.address") private var address = ""
    @State private var includeMood = false
    @State private var checked: DaybookBackupPermission?
    @State private var confirming = false
    @State private var checking = false
    @State private var error: String?

    var body: some View {
        Section("Daily server backup") {
            if let p = backup.permission {
                Text(p.origin + " · " + p.login)
                Text(p.includeMood ? "Includes fasting, weight and the full mood journal." : "Includes fasting and weight.").font(.caption)
                Text(backup.lastSuccess.map { "Last verified " + $0.formatted(date: .abbreviated, time: .shortened) } ?? "Waiting for the first backup.")
                if let issue = backup.issue { Text(issue).font(.caption) }
                Button("Back up now") { backup.launchIfDue(force: true) }.disabled(backup.busy)
                Button("Stop daily backups") { backup.stop() }
            } else {
                if address.isEmpty {
                    Text("Enter your private server address above to set up daily backups.").foregroundStyle(.secondary)
                } else {
                    Toggle("Include mood entries, notes, activities and goals", isOn: $includeMood)
                    Button(checking ? "Checking server…" : "Review daily backup…") {
                        checking = true; error = nil
                        Task {
                            defer { checking = false }
                            do { checked = try await backup.preparePermission(address: address, includeMood: includeMood); confirming = true }
                            catch { self.error = error.localizedDescription }
                        }
                    }.disabled(checking)
                }
            }
            if let error { Text(error).font(.caption) }
        }
        .alert("Allow daily backups to this server?", isPresented: $confirming) {
            Button("Cancel", role: .cancel) { checked = nil }
            Button("Enable daily backups") {
                guard let checked else { return }
                do { try backup.authorize(checked) } catch { self.error = error.localizedDescription }
                self.checked = nil
            }
        } message: {
            if let checked {
                Text("Sakina will send \(checked.includeMood ? "fasting, weight, mood entries, notes, activities, scales and goals" : "fasting and weight records") to \(checked.origin) for \(checked.login). The server stores readable JSON. Sakina sends a copy now when records are available, then once a day when the system allows it or when you next open the app.")
            }
        }
    }
}

private final class DaybookNotificationHandler: NSObject, UNUserNotificationCenterDelegate, @unchecked Sendable {
    private static let instance = DaybookNotificationHandler()
    @MainActor static func install() {
        let center = UNUserNotificationCenter.current()
        center.delegate = instance
        // Installing must finish before the system delivers an action following a cold launch.
        center.getNotificationCategories { existing in
            let start = UNNotificationAction(identifier: DaybookReminderAction.start.rawValue, title: "Start fast", options: [.authenticationRequired])
            let skip = UNNotificationAction(identifier: DaybookReminderAction.skip.rawValue, title: "Not tonight", options: [.authenticationRequired])
            let category = UNNotificationCategory(identifier: "Daybook.begin", actions: [start, skip], intentIdentifiers: [])
            var categories = existing.filter { $0.identifier != category.identifier }
            categories.insert(category)
            UNUserNotificationCenter.current().setNotificationCategories(categories)
        }
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        [.banner, .list]
    }
    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let request = response.notification.request
        guard request.content.categoryIdentifier == "Daybook.begin",
              let action = DaybookReminderAction(rawValue: response.actionIdentifier),
              let weekday = request.content.userInfo["weekday"] as? String,
              let minute = request.content.userInfo["startMinute"] as? Int else { return }
        let delivered = response.notification.date
        await MainActor.run {
            guard DaybookReminders.enabled else { return }
            let store = DaybookStore.shared
            guard let journal = try? store.readJournal(),
                  journal.acceptsReminder(delivered: delivered, weekday: weekday, startMinute: minute,
                                          skippedDay: DaybookReminders.skippedDay, now: Date()) else { return }
            switch action {
            case .start: store.change { try $0.startFast() }
            case .skip: DaybookReminders.skip(day: DaybookDate.key(delivered), journal: journal)
            }
            center.removeDeliveredNotifications(withIdentifiers: ["Daybook.begin-" + weekday, "Daybook.meal-" + weekday])
        }
    }
}
