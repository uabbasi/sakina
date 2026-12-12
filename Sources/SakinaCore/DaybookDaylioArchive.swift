import Foundation
import Compression

/// Daylio supplies definitions and favorites in a ZIP alongside its CSV. Only the
/// backup.daylio member is read. Photos and other attachments stay in the archive.
struct DaybookDaylioArchive {
    var history = DaybookMoodHistory()
    var favorites: Set<String> = []

    init(_ archive: Data, importedAt: Int64) throws {
        let member = try Self.member(archive)
        guard let data = Data(base64Encoded: member, options: .ignoreUnknownCharacters),
              let object = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw DaybookError("The Daylio backup is unreadable.")
        }
        typealias Row = [String: Any]
        func rows(_ key: String) -> [Row] { object[key] as? [Row] ?? [] }
        func name(_ row: Row, _ key: String = "name") -> String { (row[key] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines) }
        for r in rows("customMoods") {
            guard let levelID = r["mood_group_id"] as? Int, (1...5).contains(levelID) else { continue }
            let title = name(r, "custom_name")
            guard (1...30).contains(title.count) else { continue }
            var m = DaybookMood()
            m.name = title; m.level = 6 - levelID; m.uid = DaybookID.stable("mood", "\(m.level):\(title.lowercased())")
            m.order = r["mood_group_order"] as? Int ?? 0; m.archived = r["state"] as? Int == 1
            m.createdEpochMillis = importedAt; m.updatedEpochMillis = importedAt
            history.moods.append(m)
        }
        var groupIDs: [Int: String] = [:]
        for r in rows("tag_groups") {
            guard let id = r["id"] as? Int, (1...40).contains(name(r).count) else { continue }
            var g = DaybookGroup.named(name(r))
            g.order = r["order"] as? Int ?? 0; g.expanded = r["is_expanded"] as? Bool ?? true
            g.createdEpochMillis = importedAt; g.updatedEpochMillis = importedAt
            groupIDs[id] = g.uid
            history.groups.append(g)
        }
        let other = DaybookGroup.named("Other")
        var activityIDs: [Int: String] = [:]
        for r in rows("tags") {
            guard let id = r["id"] as? Int, (1...40).contains(name(r).count), !name(r).contains("|") else { continue }
            var a = DaybookActivity()
            a.name = name(r); a.uid = DaybookID.stable("activity", a.name.lowercased())
            a.groupUid = (r["id_tag_group"] as? Int).flatMap { groupIDs[$0] } ?? other.uid
            a.order = r["order"] as? Int ?? 0; a.archived = r["state"] as? Int == 1
            a.createdEpochMillis = importedAt; a.updatedEpochMillis = importedAt
            activityIDs[id] = a.uid; history.activities.append(a)
        }
        if history.activities.contains(where: { $0.groupUid == other.uid }), !history.groups.contains(where: { $0.uid == other.uid }) {
            history.groups.append(other)
        }
        let usedGroups = Set(history.activities.filter { !$0.archived }.map(\.groupUid))
        for i in history.groups.indices { history.groups[i].archived = !usedGroups.contains(history.groups[i].uid) }
        for r in rows("scales") {
            guard let kind = r["type"] as? Int, (0...1).contains(kind) else { continue }
            var s = DaybookScale()
            s.name = name(r); s.uid = DaybookID.stable("scale", s.name.lowercased()); s.type = kind == 0 ? "text" : "number"
            if let def = r["number_scale"] as? Row, kind == 1 {
                s.min = def["min"] as? Int; s.max = def["max"] as? Int
                s.unit = name(def, "custom_unit").isEmpty ? "points" : name(def, "custom_unit")
            }
            if let def = r["text_scale"] as? Row, let values = def["values"] as? [Row], kind == 0 {
                s.steps = values.sorted { ($0["order"] as? Int ?? 0) < ($1["order"] as? Int ?? 0) }.map { name($0) }
            }
            s.higherIsBetter = (r["trend"] as? Int).map { $0 != 1 } ?? (s.name.lowercased() != "stress")
            s.order = r["order"] as? Int ?? 0; s.archived = r["state"] as? Int == 1
            s.createdEpochMillis = importedAt; s.updatedEpochMillis = importedAt
            if s.validDefinition { history.scales.append(s) }
        }
        func day(_ number: NSNumber?) -> String? {
            guard let n = number?.int64Value, n > 0 else { return nil }
            // Daylio's Android backup writes milliseconds.
            return DaybookDate.key(DaybookDate.instant(n))
        }
        for r in rows("goals") {
            guard let tagID = r["id_tag"] as? Int, let tag = activityIDs[tagID], let start = day(r["created_at"] as? NSNumber),
                  let frequency = r["repeat_type"] as? Int, let n = r["repeat_value"] as? Int else { continue }
            var g = DaybookGoal()
            switch frequency {
            case 1:
                g.repeat = "daily"
                g.weekdays = DaybookDate.weekdays.enumerated().filter { n & (1 << (($0.offset + 1) % 7)) != 0 }.map(\.element)
            case 2: g.repeat = "weekly"; g.times = n
            case 3: g.repeat = "monthly"; g.times = n
            default: continue
            }
            g.uid = DaybookID.stable("goal", "\(tag):\(g.repeat):\(n)"); g.name = name(r); g.activityUid = tag
            g.startDate = start; g.endDate = day(r["end_date"] as? NSNumber); g.archived = r["state"] as? Int == 1
            g.note = String(name(r, "note").prefix(500)); g.order = r["order"] as? Int ?? 0
            g.createdEpochMillis = importedAt; g.updatedEpochMillis = importedAt
            if g.isValid { history.goals.append(g) }
        }
        var positions: [String: Int] = [:]
        for r in rows("dayEntries").sorted(by: { ($0["id"] as? Int64 ?? 0) < ($1["id"] as? Int64 ?? 0) }) {
            guard let y = r["year"] as? Int, let m = r["month"] as? Int, (0...11).contains(m), let d = r["day"] as? Int,
                  let h = r["hour"] as? Int, (0...23).contains(h), let minute = r["minute"] as? Int, (0...59).contains(minute) else { continue }
            let slot = String(format: "%04d-%02d-%02d", y, m + 1, d) + ":\(h * 60 + minute)"
            let i = positions[slot, default: 0]
            positions[slot] = i + 1
            if r["isFavorite"] as? Bool == true { favorites.insert("\(slot):\(i)") }
        }
    }

    private static func member(_ data: Data) throws -> Data {
        let bad = DaybookError("Choose a Daylio backup containing backup.daylio.")
        let limit = 64 * 1024 * 1024
        let bytes = [UInt8](data)
        guard bytes.count >= 22 else { throw bad }
        func u16(_ i: Int) -> Int { Int(bytes[i]) | Int(bytes[i + 1]) << 8 }
        func u32(_ i: Int) -> Int { u16(i) | u16(i + 2) << 16 }
        let end = (max(0, bytes.count - 65_557)...(bytes.count - 22)).reversed().first { u32($0) == 0x06054b50 && $0 + 22 + u16($0 + 20) == bytes.count }
        guard let end else { throw bad }
        var cursor = u32(end + 16)
        for _ in 0..<u16(end + 10) {
            guard cursor + 46 <= end, u32(cursor) == 0x02014b50 else { throw bad }
            let size = u32(cursor + 20), expanded = u32(cursor + 24), local = u32(cursor + 42)
            let nameStart = cursor + 46, nameEnd = nameStart + u16(cursor + 28)
            guard nameEnd <= end else { throw bad }
            let name = String(decoding: bytes[nameStart..<nameEnd], as: UTF8.self)
            let method = u16(cursor + 10)
            cursor = nameEnd + u16(cursor + 30) + u16(cursor + 32)
            guard name.split(separator: "/").last == "backup.daylio" else { continue }
            guard expanded > 0, expanded <= limit, local + 30 <= end, u32(local) == 0x04034b50 else { throw bad }
            let start = local + 30 + u16(local + 26) + u16(local + 28)
            guard size > 0, start + size <= end else { throw bad }
            if method == 0, size == expanded { return data.subdata(in: start..<start + size) }
            guard method == 8 else { throw bad }
            var result = Data(count: expanded)
            let n = result.withUnsafeMutableBytes { destination in
                data.withUnsafeBytes { source in
                    compression_decode_buffer(destination.bindMemory(to: UInt8.self).baseAddress!, expanded,
                                              source.bindMemory(to: UInt8.self).baseAddress!.advanced(by: start), size, nil, COMPRESSION_ZLIB)
                }
            }
            guard n == expanded else { throw bad }
            return result
        }
        throw bad
    }
}
