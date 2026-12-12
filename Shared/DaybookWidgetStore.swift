import Foundation
import SakinaCore
import WidgetKit

enum DaybookWidgetStore {
    static let preference = "daybook.timerWidget.enabled"

    static func refresh(_ journal: DaybookJournal, enabled: Bool) throws {
        guard let url = DaybookTimerState.file else {
            throw DaybookError("This build needs the Daybook app group to share your timer with the widget.")
        }
        if enabled {
            let active = journal.activeFast
            let state = DaybookTimerState(start: active.map { Date(timeIntervalSince1970: Double($0.startEpochMillis) / 1000) },
                                         target: active.map { Double($0.targetSeconds) } ?? 0)
            try JSONEncoder().encode(state).write(to: url, options: .atomic)
        } else if FileManager.default.fileExists(atPath: url.path) {
            try FileManager.default.removeItem(at: url)
        }
        WidgetCenter.shared.reloadTimelines(ofKind: DaybookTimerState.kind)
    }
}
