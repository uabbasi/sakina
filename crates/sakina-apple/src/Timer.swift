import Foundation
import UserNotifications
import WidgetKit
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
    let menu, enabled, prompt, widget: Bool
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

#if os(iOS)
@_cdecl("sakina_quick_notes_path")
public func quickNotesPath(_ buffer: UnsafeMutablePointer<CChar>, _ capacity: Int) -> Bool {
    guard timerWidgetAvailable(), let group = DaybookTimerState.file?.deletingLastPathComponent()
        else { return false }
    let bytes = group.appendingPathComponent("QuickNotes", isDirectory: true).path.utf8CString
    guard bytes.count <= capacity else { return false }
    bytes.withUnsafeBufferPointer { buffer.initialize(from: $0.baseAddress!, count: bytes.count) }
    return true
}
#endif

@_cdecl("sakina_timer_widget_available")
public func timerWidgetAvailable() -> Bool {
    #if os(iOS)
    // A host-only device build must never request the shared container.
    guard let plugins = Bundle.main.builtInPlugInsURL,
          FileManager.default.fileExists(atPath: plugins.appendingPathComponent("DaybookWidget-iPhone.appex").path)
    else { return false }
    #endif
    return DaybookTimerState.file != nil
}

@MainActor func applyTimer(_ state: TimerProjection) async throws -> Data {
    #if os(macOS)
    Menu.shared.update(state)
    #endif
    var widgetFailed = false
    do {
        if timerWidgetAvailable(), let file = DaybookTimerState.file {
            if state.widget {
                let start = state.started.map { Date(timeIntervalSince1970: Double($0) / 1000) }
                let duration = (Double(state.target ?? 0) - Double(state.started ?? 0)) / 1000
                try JSONEncoder().encode(DaybookTimerState(start: start, target: duration)).write(to: file, options: .atomic)
            } else if FileManager.default.fileExists(atPath: file.path) {
                try Data("null".utf8).write(to: file, options: .atomic)
            }
            WidgetCenter.shared.reloadTimelines(ofKind: DaybookTimerState.kind)
        } else if state.widget {
            widgetFailed = true
        }
    } catch {
        widgetFailed = true
    }
    guard Bundle.main.bundleIdentifier?.hasSuffix(".rune") == true else { return Data("{}".utf8) }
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
    return Data((widgetFailed ? "group" : "true").utf8)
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
