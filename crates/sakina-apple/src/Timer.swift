import Foundation
import UserNotifications
#if os(macOS)
import AppKit
#endif

// Only the selected schedule and the current timer cross this boundary.
struct TimerProjection: Decodable {
    struct Reminder: Decodable {
        let id, title: String
        let weekday, minute: Int?
        let due: Int64?
    }
    let menu, enabled, prompt: Bool
    let started, target: Int64?
    let alerts: [Reminder]
}

#if os(macOS)
@MainActor private final class Menu: NSObject {
    static let shared = Menu()
    var item: NSStatusItem?

    @objc func showDaybook() {
        NSApp.activate(ignoringOtherApps: true)
        NSApp.windows.first(where: { $0.canBecomeMain })?.makeKeyAndOrderFront(nil)
        menuRequested = true
    }
    func update(_ state: TimerProjection) {
        guard state.menu else {
            if let item { NSStatusBar.system.removeStatusItem(item) }
            item = nil
            return
        }
        if item == nil {
            item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
            item?.button?.image = NSImage(systemSymbolName: "timer", accessibilityDescription: "Daybook timer")
        }
        let menu = NSMenu()
        if let start = state.started, let goal = state.target {
            for (title, time) in [("Started", start), ("Goal", goal)] {
                let date = Date(timeIntervalSince1970: Double(time) / 1000)
                menu.addItem(withTitle: title + " " + date.formatted(date: .abbreviated, time: .shortened), action: nil, keyEquivalent: "")
            }
        } else {
            menu.addItem(withTitle: "No fast running", action: nil, keyEquivalent: "")
        }
        menu.addItem(withTitle: "Open Daybook", action: #selector(showDaybook), keyEquivalent: "").target = self
        item?.menu = menu
    }
}
@MainActor private var menuRequested = false
@_cdecl("sakina_timer_menu")
@MainActor public func menuCommand() -> Bool {
    defer { menuRequested = false }
    return menuRequested
}
#endif

@MainActor func applyTimer(_ state: TimerProjection) async throws -> Data {
    #if os(macOS)
    Menu.shared.update(state)
    #endif
    // Never ask the OS for notification permission during startup or import.
    let center = UNUserNotificationCenter.current()
    let prefix = "SakinaRune.Daybook."
    let pending = await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix(prefix) }
    try Task.checkCancellation()
    center.removePendingNotificationRequests(withIdentifiers: pending)
    if state.enabled {
        if state.prompt {
            _ = try await center.requestAuthorization(options: [.alert, .sound])
        }
        let status = await center.notificationSettings().authorizationStatus
        guard status == .authorized || status == .provisional else {
            return Data("false".utf8)
        }
        for alert in state.alerts {
            try Task.checkCancellation()
            let content = UNMutableNotificationContent()
            content.title = alert.title
            content.body = "Daybook"
            let trigger: UNNotificationTrigger
            if let due = alert.due {
                let seconds = Double(due) / 1000 - Date().timeIntervalSince1970
                guard seconds > 0 else { continue }
                trigger = UNTimeIntervalNotificationTrigger(timeInterval: max(1, seconds), repeats: false)
            } else if let day = alert.weekday, let time = alert.minute {
                let date = DateComponents(hour: time / 60, minute: time % 60, weekday: day)
                trigger = UNCalendarNotificationTrigger(dateMatching: date, repeats: true)
            } else { continue }
            try await center.add(UNNotificationRequest(identifier: prefix + alert.id, content: content, trigger: trigger))
        }
    }
    return Data("true".utf8)
}

@_cdecl("sakina_exclude_backup")
public func excludeBackup(_ path: UnsafePointer<UInt8>, _ count: Int) -> Bool {
    let bytes = UnsafeBufferPointer(start: path, count: count)
    guard let folder = String(bytes: bytes, encoding: .utf8) else { return false }
    var url = URL(fileURLWithPath: folder, isDirectory: true)
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    do {
        try url.setResourceValues(values)
        return try url.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true
    } catch { return false }
}
