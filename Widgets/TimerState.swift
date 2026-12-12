import Foundation
#if os(macOS)
import Security
#endif

struct DaybookTimerState: Codable {
    var start: Date?
    var target: TimeInterval

    static let kind = "DaybookFastingTimer"
    static let address = URL(string: "sakina://daybook")!

    static var file: URL? {
        #if os(macOS)
        guard let task = SecTaskCreateFromSelf(nil),
              let groups = SecTaskCopyValueForEntitlement(task, "com.apple.security.application-groups" as CFString, nil) as? [String],
              groups.contains("group.org.sakina.daybook") else { return nil }
        #endif
        let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: "group.org.sakina.daybook")
        return container?.appendingPathComponent("widget-timer.json")
    }

    static func read() -> Self? {
        guard let file, let data = try? Data(contentsOf: file) else { return nil }
        return try? JSONDecoder().decode(Self.self, from: data)
    }
}
