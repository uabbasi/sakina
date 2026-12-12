import Foundation

public enum BriefSchedule {
    /// Only a direct scheduling request can present the native confirmation button.
    public static func requestedMinute(_ text: String) -> Int? {
        let request = text.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard let hit = request.wholeMatch(of: #/brief me at ([0-9]{1,2}):([0-9]{2})(?:\s*(am|pm))? every (morning|day)\.?/#),
              let hour = Int(hit.1), (1...12).contains(hour),
              let minute = Int(hit.2), minute < 60 else { return nil }
        let meridian = hit.3.map(String.init)
        guard meridian != nil || hit.4 == "morning", hit.4 != "morning" || meridian != "pm" else { return nil }
        return (hour % 12 + (meridian == "pm" ? 12 : 0)) * 60 + minute
    }

    public static func label(_ minute: Int) -> String {
        let date = Calendar.current.date(bySettingHour: minute / 60, minute: minute % 60, second: 0, of: .now)
        return date?.formatted(date: .omitted, time: .shortened) ?? ""
    }
}
