import Foundation

public extension DaybookJournal {
    /// Reads Daylio's full-date CSV, including quoted multiline HTML and the non-breaking
    /// spaces that distinguish scale values. Imported ids match Daybook on Android.
    func readDaylioCSV(_ data: Data, archive: Data? = nil, importedAt: Date = Date()) throws -> DaybookImport {
        if let archive {
            let now = DaybookDate.millis(importedAt)
            let metadata = try DaybookDaylioArchive(archive, importedAt: now)
            var definitions = Self()
            definitions.mood = metadata.history
            // Reuse activities that the user previously created under another id.
            let localActivities = Dictionary(mood.activities.map { ($0.name.lowercased(), $0) }, uniquingKeysWith: { first, _ in first })
            var remap: [String: String] = [:]
            for i in definitions.mood.activities.indices {
                let incoming = definitions.mood.activities[i]
                if let local = localActivities[incoming.name.lowercased()] {
                    remap[incoming.uid] = local.uid
                    definitions.mood.activities[i].uid = local.uid
                    definitions.mood.activities[i].icon = local.icon
                    definitions.mood.activities[i].createdEpochMillis = local.createdEpochMillis
                }
            }
            for i in definitions.mood.goals.indices {
                let g = definitions.mood.goals[i]
                definitions.mood.goals[i].activityUid = remap[g.activityUid] ?? g.activityUid
                if let local = mood.goals.first(where: { $0.uid == g.uid }), let previous = settings.daylioImportedAt,
                   local.updatedEpochMillis > previous { definitions.mood.goals[i] = local }
            }
            let context = try merging(definitions)
            var imported = try context.readDaylioCSV(data, importedAt: importedAt)
            let csv = imported.journal
            imported.journal = try csv.merging(definitions)
            var positions: [String: Int] = [:]
            for i in imported.journal.mood.entries.indices {
                let e = imported.journal.mood.entries[i]
                let slot = "\(e.date):\(e.minuteOfDay)"
                let pos = positions[slot, default: 0]
                positions[slot] = pos + 1
                if metadata.favorites.contains("\(slot):\(pos)") && !e.favorite && e.updatedEpochMillis <= (e.importedEpochMillis ?? 0) {
                    imported.journal.mood.entries[i].favorite = true
                    imported.journal.mood.entries[i].updatedEpochMillis = now
                    imported.journal.mood.entries[i].importedEpochMillis = now
                }
            }
            return imported
        }
        guard var text = String(data: data, encoding: .utf8) else { throw DaybookError("Choose a UTF-8 Daylio export.") }
        if text.first == "\u{feff}" { text.removeFirst() }
        let records = try DaylioCSV.records(text)
        guard let headerIndex = records.prefix(2).firstIndex(where: {
            let names = $0.map { $0.trimmingCharacters(in: .whitespaces).lowercased() }
            return names.contains("full_date") && names.contains("mood") && names.contains("time")
        }) else { throw DaybookError("Choose a recent Daylio CSV with full_date, time and mood columns.") }
        let headers = records[headerIndex].map { $0.trimmingCharacters(in: .whitespaces).lowercased() }
        let now = DaybookDate.millis(importedAt)
        var incoming = Self()
        incoming.mood.moods = mood.moods
        let names = Dictionary((DaybookMood.defaults + mood.moods).map { ($0.name.lowercased(), $0.uid) }, uniquingKeysWith: { _, known in known })
        var other = DaybookGroup.named("Other")
        other.createdEpochMillis = now
        other.updatedEpochMillis = now
        var activityMap: [String: DaybookActivity] = [:], counts: [String: Int] = [:], lastUsed: [String: String] = [:]
        var scales: [String: DaybookScale] = [:], scaleOrder: [String] = [], before: [String: Set<String>] = [:]
        var entries: [DaybookEntry] = []
        var skipped = 0, repaired = 0
        for row in records.dropFirst(headerIndex + 1) where row.contains(where: { !$0.isEmpty }) {
            let fields = Dictionary(zip(headers, row), uniquingKeysWith: { a, _ in a })
            let day = fields["full_date"]?.trimmingCharacters(in: .whitespaces) ?? ""
            let name = fields["mood"]?.trimmingCharacters(in: .whitespaces).lowercased() ?? ""
            guard row.count == headers.count, DaybookDate.date(day) != nil, !name.isEmpty, let minute = DaylioCSV.minute(fields["time"] ?? "") else { skipped += 1; continue }
            guard let moodID = names[name] else { throw DaybookError("A custom mood in this CSV needs a matching mood and level in Daybook. Add the mood in journal settings, then import again.") }
            var e = DaybookEntry()
            e.date = day; e.minuteOfDay = minute; e.moodUid = moodID
            e.noteTitle = fields["note_title"] ?? ""; e.noteHtml = fields["note"] ?? ""
            e.source = "daylio"; e.importedEpochMillis = now; e.updatedEpochMillis = now
            for raw in (fields["activities"] ?? "").components(separatedBy: " | ") {
                let name = raw.trimmingCharacters(in: .whitespaces)
                if name.isEmpty { continue }
                guard name.count <= 40 && !name.contains("|") else { throw DaybookError("A Daylio activity name is too long or contains a vertical bar.") }
                let key = name.lowercased()
                if activityMap[key] == nil {
                    var a = mood.activities.first { $0.name.lowercased() == key } ?? DaybookActivity()
                    if a.uid.isEmpty {
                        a.uid = DaybookID.stable("activity", key); a.name = name; a.groupUid = other.uid
                        a.order = activityMap.count; a.createdEpochMillis = now; a.updatedEpochMillis = now
                    }
                    activityMap[key] = a
                }
                let id = activityMap[key]!.uid
                if !e.activityUids.contains(id) { e.activityUids.append(id); counts[key, default: 0] += 1; lastUsed[key] = max(day, lastUsed[key] ?? "") }
            }
            var previous: String?
            for component in (fields["scales"] ?? "").components(separatedBy: " | ") where !component.isEmpty {
                guard let part = DaylioCSV.part(component) else { repaired += 1; continue }
                let key = part.name.lowercased()
                var scale = scales[key] ?? DaybookScale()
                if scale.uid.isEmpty {
                    scale.uid = DaybookID.stable("scale", key); scale.name = part.name; scale.type = part.type
                    scale.higherIsBetter = key != "stress"; scale.createdEpochMillis = now; scale.updatedEpochMillis = now
                    scaleOrder.append(key)
                }
                guard part.type == scale.type, e.scaleValues[scale.uid] == nil else { repaired += 1; continue }
                if part.type == "number" {
                    guard part.value >= 0 && part.value <= part.top else { repaired += 1; continue }
                    scale.min = min(scale.min ?? 1, part.value); scale.max = max(scale.max ?? 0, part.top)
                    if scale.unit == nil { scale.unit = part.extra }
                } else if part.type == "text" {
                    guard (3...10).contains(part.top), (1...part.top).contains(part.value) else { repaired += 1; continue }
                    if scale.steps.count < part.top { scale.steps += Array(repeating: "unnamed", count: part.top - scale.steps.count) }
                    if scale.steps[part.value - 1] == "unnamed" { scale.steps[part.value - 1] = part.extra }
                } else if !(0...1440).contains(part.value) { repaired += 1; continue }
                scales[key] = scale
                if let previous { before[key, default: []].insert(previous) }
                previous = key
                e.scaleValues[scale.uid] = part.value
            }
            entries.append(e)
        }
        let today = DaybookDate.key(importedAt)
        let futureCount = entries.filter { $0.date > today }.count
        entries.removeAll { $0.date > today }
        skipped += futureCount
        guard !entries.isEmpty else { throw DaybookError("No Daylio entries could be read.") }
        let groups = Dictionary(grouping: entries.enumerated(), by: { $0.element.date })
        let existingEntries = Dictionary(mood.entries.map { ($0.uid, $0) }, uniquingKeysWith: { a, _ in a })
        for day in groups.keys.sorted() {
            let ordered = groups[day]!.sorted { ($0.element.minuteOfDay, -$0.offset) < ($1.element.minuteOfDay, -$1.offset) }
            for (pos, row) in ordered.enumerated() {
                var e = row.element
                e.uid = DaybookID.stable("entry", "\(day):\(pos)")
                e.createdEpochMillis = now + Int64(pos)
                if let local = existingEntries[e.uid] {
                    if local.source != "daylio" || local.updatedEpochMillis > (local.importedEpochMillis ?? 0) { e = local }
                    else if local.date == e.date && local.minuteOfDay == e.minuteOfDay && local.moodUid == e.moodUid && Set(local.activityUids) == Set(e.activityUids) && local.scaleValues == e.scaleValues && local.noteTitle == e.noteTitle && local.noteHtml == e.noteHtml { e = local }
                    else { e.createdEpochMillis = local.createdEpochMillis; e.favorite = local.favorite }
                }
                incoming.mood.entries.append(e)
            }
        }
        let newest = groups.keys.max()!
        let previousImports = mood.entries.filter { $0.source == "daylio" }
        let previousDays = Set(previousImports.map(\.date))
        let incomingDays = Set(groups.keys)
        if !previousDays.isEmpty && (newest < settings.daylioExportDate || previousDays.intersection(incomingDays).count * 100 < previousDays.count * 95) {
            throw DaybookError("This export is older or covers fewer than 95% of your imported days. Choose a newer full export from Daylio.")
        }
        let cutoff = DaybookDate.calendar.date(byAdding: .day, value: -365, to: DaybookDate.date(newest)!)!
        let byFrequency = activityMap.keys.sorted { (-(counts[$0] ?? 0), activityMap[$0]!.order, $0) < (-(counts[$1] ?? 0), activityMap[$1]!.order, $1) }
        for (i, key) in byFrequency.enumerated() {
            var a = activityMap[key]!
            if a.createdEpochMillis == now { a.order = i; a.archived = (lastUsed[key] ?? "") < DaybookDate.key(cutoff) }
            incoming.mood.activities.append(a)
        }
        incoming.mood.groups = mood.groups
        if !activityMap.isEmpty && !incoming.mood.groups.contains(where: { $0.uid == other.uid }) { incoming.mood.groups.append(other) }
        var seenScales = Set<String>()
        var remaining = scaleOrder.filter { seenScales.insert($0).inserted }
        while !remaining.isEmpty {
            let key = remaining.first { before[$0, default: []].isDisjoint(with: remaining) } ?? remaining[0]
            remaining.removeAll { $0 == key }
            guard var scale = scales[key] else { continue }
            scale.order = incoming.mood.scales.count
            guard scale.validDefinition else { throw DaybookError("A Daylio scale has an unsupported name, unit, label or range.") }
            // Preserve a local definition whenever it can contain the imported values.
            if let local = mood.scales.first(where: { $0.uid == scale.uid && $0.type == scale.type }), let range = local.range,
               incoming.mood.entries.compactMap({ $0.scaleValues[scale.uid] }).allSatisfy(range.contains) { scale = local }
            incoming.mood.scales.append(scale)
        }
        incoming.settings.moodEnabled = true
        incoming.settings.daylioExportDate = newest
        incoming.settings.daylioImportedAt = now
        var result = DaybookImport(journal: incoming, skipped: skipped, repairedLinks: repaired)
        result.isDaylio = true
        let incomingIDs = Set(incoming.mood.entries.map(\.uid))
        let protectedDays = Set(mood.entries.filter { $0.updatedEpochMillis > ($0.importedEpochMillis ?? 0) }.map(\.date))
        result.removedEntries = previousImports.filter {
            !incomingIDs.contains($0.uid) && $0.updatedEpochMillis <= ($0.importedEpochMillis ?? 0) &&
                (!incomingDays.contains($0.date) || !protectedDays.contains($0.date))
        }
        if previousImports.isEmpty { result.overlappingLocalEntries = mood.entries.filter { incomingDays.contains($0.date) } }
        return result
    }
}

private enum DaylioCSV {
    struct Part { let name: String; let type: String; let value: Int; let top: Int; let extra: String }
    static func part(_ text: String) -> Part? {
        let nbsp = "\u{a0}"
        guard let split = text.range(of: ":" + nbsp) else { return nil }
        let name = String(text[..<split.lowerBound]).trimmingCharacters(in: .whitespaces)
        let value = String(text[split.upperBound...])
        let chunks = value.components(separatedBy: nbsp)
        func fraction(_ s: String) -> (Int, Int)? {
            let f = s.components(separatedBy: "/")
            guard f.count == 2, let n = Int(f[0]), let top = Int(f[1]) else { return nil }
            return (n, top)
        }
        if let (n, top) = fraction(chunks[0]) { return Part(name: name, type: "number", value: n, top: top, extra: chunks.dropFirst().joined(separator: nbsp)) }
        if chunks.count > 1, let (n, top) = fraction(chunks.last!) {
            return Part(name: name, type: "text", value: n, top: top, extra: chunks.dropLast().joined(separator: nbsp))
        }
        let clock = value.components(separatedBy: ":")
        if clock.count == 2, let h = Int(clock[0]), let m = Int(clock[1]), (0...24).contains(h), (0...59).contains(m) {
            return Part(name: name, type: "time", value: h * 60 + m, top: 1440, extra: "")
        }
        return nil
    }
    static func minute(_ s: String) -> Int? {
        var clock = s.lowercased().trimmingCharacters(in: .whitespaces)
        let suffix = String(clock.suffix(2))
        if ["am", "pm"].contains(suffix) { clock = String(clock.dropLast(2)).trimmingCharacters(in: .whitespaces) }
        let parts = clock.components(separatedBy: ":")
        guard parts.count == 2, var h = Int(parts[0]), let m = Int(parts[1]), (0...59).contains(m) else { return nil }
        if ["am", "pm"].contains(suffix) { guard (1...12).contains(h) else { return nil }; h = h % 12 + (suffix == "pm" ? 12 : 0) }
        guard (0...23).contains(h) else { return nil }
        return h * 60 + m
    }
    static func records(_ s: String) throws -> [[String]] {
        var rows: [[String]] = [], row: [String] = [], field = ""
        var quoted = false, justClosed = false
        for ch in s {
            if quoted {
                if ch == "\"" { quoted = false; justClosed = true } else { field.append(ch) }
            } else if ch == "\"" && (field.isEmpty || justClosed) {
                if justClosed { field.append("\"") }
                quoted = true; justClosed = false
            } else if ch == "," {
                row.append(field); field = ""; justClosed = false
            } else if ch.isNewline {
                row.append(field); rows.append(row); row = []; field = ""; justClosed = false
            } else { field.append(ch); justClosed = false }
        }
        guard !quoted else { throw DaybookError("A quoted CSV field is incomplete.") }
        if !row.isEmpty || !field.isEmpty || justClosed { row.append(field); rows.append(row) }
        return rows
    }
}
