package io.abbasi.daybook.mood.importer

import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.EVERYDAY
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.OTHER_GROUP
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.backup.MoodLists
import io.abbasi.daybook.mood.daysInARow
import io.abbasi.daybook.mood.hashedUid
import io.abbasi.daybook.mood.namedGroup
import io.abbasi.daybook.mood.randomUid
import io.abbasi.daybook.mood.starterSet
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone

// The import planner (MOOD_SPEC §5.4–5.8): a pure function from the phone's mood rows and the picked files to the rows to
// write and delete, with the counts the dry run and the result line show. The first import and every later update from
// a newer export go through the same rules, so running it again with the same files changes nothing.

/** The picked files: the CSV export (required) and the `.daylio` backup's Base64 text (optional). */
class DaylioFiles(val csv: ByteArray, val backup: String? = null, val csvName: String = "")

/** The files read as Daybook rows with hashed uids, the `.daylio`'s additions merged in. */
data class DaylioExport(
    val lists: MoodLists,
    val report: DaylioReport,
    /** A `.daylio` came with the CSV: its groups, order, archived state and scale definitions win. */
    val fromBackup: Boolean = false,
    val stays: List<String> = emptyList(),
    /** Extra dry-run lines: a scale minimum raised, sections not read, counts that differ. */
    val notes: List<String> = emptyList(),
    /** The date in the CSV's name (daylio_export_2026_09_26.csv), if it has one. */
    val nameDate: LocalDate? = null,
    /** Scales the `.daylio` defined (its `scales` section): only their steps, direction and metric replace the phone's. */
    val backupScales: Set<String> = emptySet(),
)

/** Reads the picked files with every row stamped [importedAt]. Throws [DaylioRefused]. */
fun daylioExport(files: DaylioFiles, importedAt: Long, zone: TimeZone): DaylioExport {
    val backup = files.backup?.let { readDaylioBackup(it, zone) }
    val read = readDaylioCsv(files.csv, importedAt, backup?.moods.orEmpty())
    val nameDate = NAME_DATE.find(files.csvName)?.destructured?.let { (y, m, d) -> runCatching { LocalDate(y.toInt(), m.toInt(), d.toInt()) }.getOrNull() }
    if (backup == null) return DaylioExport(read.lists, read.report, nameDate = nameDate)

    val csv = read.lists
    val tags = backup.activities.associateBy { it.uid }
    val csvActs = csv.activities.map { a ->
        tags[a.uid]?.let { t -> a.copy(groupUid = t.groupUid, order = t.order, archived = t.archived) } ?: a
    }
    val unused = backup.activities.filter { t -> csv.activities.none { it.uid == t.uid } }
        .map { it.copy(createdEpochMillis = importedAt, updatedEpochMillis = importedAt) }
    val other = namedGroup(OTHER_GROUP).uid
    val activities = csvActs + unused
    val groups = backup.groups.map { it.copy(createdEpochMillis = importedAt, updatedEpochMillis = importedAt) }.let { g ->
        if (activities.any { it.groupUid == other } && g.none { it.uid == other }) g + csv.groups.filter { it.uid == other } else g
    }

    // Scales: the .daylio's definition where the types agree, widened to hold every value the CSV has.
    val notes = ArrayList<String>()
    val logged = csv.entries.flatMap { it.scaleValues.entries }.groupBy({ it.key }, { it.value })
    val defs = backup.scales.associateBy { it.uid }
    val scales = (csv.scales.map { s -> defs[s.uid]?.takeIf { it.type == s.type }?.let { widen(it, s) } ?: s } +
        backup.scales.filter { d -> csv.scales.none { it.uid == d.uid } })
        .map { s ->
            val raise = s.type == Scale.NUMBER && s.min == 0 && logged[s.uid].orEmpty().none { it == 0 }
            if (raise) notes += "${s.name} now starts at 1, because weeklies reads 0 as not logged."
            s.copy(min = if (raise) 1 else s.min, createdEpochMillis = importedAt, updatedEpochMillis = importedAt)
        }
        .sortedBy { s -> defs[s.uid]?.order ?: Int.MAX_VALUE }
        .mapIndexed { i, s -> s.copy(order = i) }

    // Favorites, by date, minute and position within the minute.
    val entries = csv.entries.groupBy { it.date to it.minuteOfDay }.values.flatMap { same ->
        same.mapIndexed { i, e -> if (Triple(LocalDate.parse(e.date), e.minuteOfDay, i) in backup.favorites) e.copy(favorite = true) else e }
    }

    skippedLine(backup.skipped)?.let { notes += it }
    if (backup.skippedGoals > 0) notes += "Skipped ${countOf(backup.skippedGoals, "goal")} Daybook can't read."
    if (backup.entryCount != null && backup.entryCount != csv.entries.size) {
        notes += "The .daylio has ${countOf(backup.entryCount, "entry", "entries")} and the CSV ${grouped(csv.entries.size)}."
    }
    val goals = backup.goals.map { it.copy(createdEpochMillis = importedAt, updatedEpochMillis = importedAt) }
    val defined = backup.scales.filter { d -> csv.scales.firstOrNull { it.uid == d.uid }?.let { it.type == d.type } ?: true }.mapTo(HashSet()) { it.uid }
    return DaylioExport(MoodLists(csv.moods, groups, activities, scales, goals, entries), read.report, true, backup.stays, notes, nameDate, defined)
}

/** The `.daylio`'s sections as words, the ones the CSV stands in for first. */
private val CSV_HAS = listOf("tag_groups" to "groups", "tags" to "activities", "scales" to "scales")
private val CSV_LACKS = listOf(
    "customMoods" to "custom moods", "goals" to "goals", "dayEntries" to "favorites", "reminders" to "reminders",
    "milestones" to "Important Days", "writingTemplates" to "templates", "assets" to "attachments",
)

/** "Daybook couldn't read the groups and favorites in the .daylio, so it used the CSV's groups." Null when it read them all. */
private fun skippedLine(skipped: List<String>): String? {
    val fromCsv = CSV_HAS.filter { it.first in skipped }.map { it.second }
    val all = fromCsv + CSV_LACKS.filter { it.first in skipped }.map { it.second }
    if (all.isEmpty()) return null
    return "Daybook couldn't read the ${andList(all)} in the .daylio" + if (fromCsv.isEmpty()) "." else ", so it used the CSV's ${andList(fromCsv)}."
}

/** "a", "a and b", "a, b and c". */
internal fun andList(words: List<String>): String = if (words.size < 2) words.joinToString() else words.dropLast(1).joinToString(", ") + " and " + words.last()

private val NAME_DATE = Regex("(\\d{4})_(\\d{2})_(\\d{2})")

/** [def] with its range or steps grown to hold what [seen] holds (the CSV's own reading of the same scale). */
private fun widen(def: Scale, seen: Scale): Scale = when (def.type) {
    Scale.NUMBER -> def.copy(min = minOf(def.min ?: 1, seen.min ?: 1), max = maxOf(def.max ?: 0, seen.max ?: 0), unit = def.unit.orEmpty().ifEmpty { seen.unit.orEmpty() })
    // A step never named ("unnamed") takes the other side's label.
    Scale.TEXT -> def.copy(steps = List(maxOf(def.steps.size, seen.steps.size)) { i -> def.steps.getOrNull(i)?.takeIf { it != UNNAMED } ?: seen.steps.getOrNull(i) ?: UNNAMED })
    else -> def
}

/** What an import will do, and every count its dry run and result line need. */
data class ImportPlan(
    /** The phone has no entries from Daylio yet. */
    val first: Boolean,
    val writes: MoodLists,
    val deleteEntries: Set<String>,
    val deleteActivities: Set<String>,
    val deleteGroups: Set<String>,
    /** The mood settings afterwards: mood on, and which export this was. */
    val prefs: MoodPrefs,
    val export: DaylioExport,
    /** Entries and days taken from the export, and their first and last day. */
    val entries: Int,
    val days: Int,
    val firstDay: LocalDate?,
    val lastDay: LocalDate?,
    /** The export's activities, as they'll be on the phone. */
    val activities: Int,
    val groups: Int,
    val archived: Int,
    val icons: Int,
    val scales: Int,
    val goals: Int,
    /** Daybook-made entries on days the export has; removed when [removedDaybook] > 0. */
    val daybookOnDaylioDays: Int,
    val removedDaybook: Int,
    val newDays: Int,
    val changedDays: Int,
    val keptEdited: Int,
    val keptDaybook: Int,
    val removedDays: Int,
    /** Imported activities no entry uses any more, now archived. */
    val noLongerUsed: List<String>,
    val futureRows: Int,
    /** Days in a row with an entry, counted back from [streakTo], the export's newest date. */
    val streak: Int,
    val streakTo: LocalDate? = null,
    /** On a first import: Daybook-made entries dated after the export's newest date, which later updates leave alone. */
    val daybookAfter: Int = 0,
    /** The entries are in but the settings don't say so (the app stopped between the two): [prefs] catch them up. */
    val settingsBehind: Boolean = false,
) {
    val nothingNew: Boolean
        get() = writes == MoodLists() && deleteEntries.isEmpty() && deleteActivities.isEmpty() && deleteGroups.isEmpty()
}

/**
 * The import itself (§5.5–5.8). [removeDaybook] is the dry run's "Remove them" box, used only on a first import. Throws
 * [DaylioRefused] for an export older than the last one brought in, or one covering under 95% of the imported dates.
 */
fun planImport(
    phone: MoodLists,
    prefs: MoodPrefs,
    export: DaylioExport,
    today: LocalDate,
    now: Long,
    zone: TimeZone,
    removeDaybook: Boolean = true,
    iconFor: (String) -> String = ::keywordIcon,
): ImportPlan {
    val first = phone.entries.none { it.source == MoodEntry.DAYLIO }
    val todayText = today.toString()
    val (future, incoming) = export.lists.entries.partition { it.date > todayText } // ISO dates sort as text
    val exportDates = incoming.mapTo(HashSet()) { it.date }
    if (!first) {
        val imported = phone.entries.filter { it.source == MoodEntry.DAYLIO }.mapTo(HashSet()) { it.date }
        val newest = incoming.maxOfOrNull { it.date }
        val older = prefs.daylioExportDate.isNotEmpty() && (newest == null || newest < prefs.daylioExportDate)
        if (older || imported.count { it in exportDates } * 100 < imported.size * 95) throw DaylioRefused(olderLine(prefs, today, zone))
    }

    // ---- definitions ----
    val starters = untouchedStarters(phone)
    val phoneActs = phone.activities.filter { it.uid !in starters }
    val actByName = phoneActs.sortedWith(compareBy({ it.order }, { it.uid })).groupBy { it.name.trim().lowercase() }.mapValues { it.value.first() }
    val takenActUids = phoneActs.mapTo(HashSet()) { it.uid }
    val groupByName = phone.groups.associateBy { it.name.trim().lowercase() }
    val exportGroups = export.lists.groups.associateBy { it.uid }
    val groupWrites = LinkedHashMap<String, ActivityGroup>()
    var nextGroupOrder = (phone.groups.maxOfOrNull { it.order } ?: -1) + 1
    val groupTarget = HashMap<String, String>()
    fun groupFor(exportUid: String): String = groupTarget.getOrPut(exportUid) {
        val g = exportGroups[exportUid] ?: namedGroup(OTHER_GROUP)
        val have = groupByName[g.name.trim().lowercase()]
        when {
            have == null -> (if (export.fromBackup) g else g.copy(order = nextGroupOrder++)).also { groupWrites[it.uid] = it }.uid
            export.fromBackup && (have.order != g.order || have.expanded != g.expanded || have.archived != g.archived) -> {
                groupWrites[have.uid] = have.copy(order = g.order, expanded = g.expanded, archived = g.archived, updatedEpochMillis = now)
                have.uid
            }
            else -> have.uid
        }
    }
    // Where new activities go in a group without a .daylio: after the phone's own.
    val lastOrder = phoneActs.groupBy { it.groupUid }.mapValues { (_, a) -> a.maxOf { it.order } }
    val actWrites = LinkedHashMap<String, Activity>()
    val actTarget = HashMap<String, String>()
    for (a in export.lists.activities) {
        val have = actByName[a.name.trim().lowercase()]
        if (have != null) {
            var row = have.copy(name = a.name) // the export's spelling wins: the reporting tool' columns depend on it
            if (export.fromBackup) row = row.copy(groupUid = groupFor(a.groupUid), order = a.order, archived = a.archived)
            if (row != have) actWrites[row.uid] = row.copy(updatedEpochMillis = now)
            actTarget[a.uid] = have.uid
        } else {
            val uid = if (a.uid in takenActUids) randomUid() else a.uid // a Daybook rename took the hashed uid
            val group = groupFor(a.groupUid)
            val order = if (export.fromBackup) a.order else (lastOrder[group] ?: -1) + 1 + a.order
            actWrites[uid] = a.copy(uid = uid, groupUid = group, order = order, icon = a.icon.ifEmpty { iconFor(a.name) })
            actTarget[a.uid] = uid
        }
    }

    val scaleByName = phone.scales.associateBy { it.name.trim().lowercase() }
    val takenScaleUids = phone.scales.mapTo(HashSet()) { it.uid }
    val scaleWrites = ArrayList<Scale>()
    val scaleTarget = HashMap<String, Scale>()
    for (s in export.lists.scales) {
        val have = scaleByName[s.name.lowercase()]
        when {
            have == null -> {
                val row = if (s.uid in takenScaleUids) s.copy(uid = randomUid()) else s
                scaleWrites += row
                scaleTarget[s.uid] = row
            }
            have.type == s.type -> {
                // Only a scale the .daylio defined brings its step names, direction and metric; one read from the CSV
                // alone only fills steps the phone hasn't named. A named step never becomes "unnamed" either way.
                val grown = if (s.uid in export.backupScales) {
                    widen(have, s).copy(
                        steps = List(maxOf(have.steps.size, s.steps.size)) { i -> s.steps.getOrNull(i)?.takeIf { it != UNNAMED } ?: have.steps.getOrNull(i) ?: UNNAMED },
                        higherIsBetter = s.higherIsBetter, metric = s.metric,
                    )
                } else {
                    widen(have, s)
                }
                if (grown != have) scaleWrites += grown.copy(updatedEpochMillis = now)
                scaleTarget[s.uid] = grown
            }
            // A scale of another type with the same name keeps its own values; the export's are left out.
        }
    }

    val phoneMoods = phone.moods.mapTo(HashSet()) { it.uid }
    val moodWrites = (DEFAULT_MOODS + export.lists.moods).distinctBy { it.uid }.filter { it.uid !in phoneMoods }
    val phoneGoals = phone.goals.associateBy { it.uid }
    val goalWrites = export.lists.goals.mapNotNull { g ->
        val target = actTarget[g.activityUid] ?: return@mapNotNull null
        val row = g.copy(uid = goalUid(target, g), activityUid = target)
        val have = phoneGoals[row.uid]
        when {
            have == null -> row
            // Changed in Daybook since the last import (edited, ended): the phone's goal stays as it is.
            prefs.daylioImportedAt != null && have.updatedEpochMillis > prefs.daylioImportedAt -> null
            have.copy(createdEpochMillis = row.createdEpochMillis, updatedEpochMillis = row.updatedEpochMillis) != row -> row.copy(createdEpochMillis = have.createdEpochMillis)
            else -> null
        }
    }

    // ---- entries, date by date ----
    fun remap(e: MoodEntry) = e.copy(
        activityUids = e.activityUids.mapNotNullTo(LinkedHashSet()) { actTarget[it] },
        scaleValues = e.scaleValues.mapNotNull { (k, v) -> scaleTarget[k]?.takeIf { v in it.range }?.let { it.uid to v } }.toMap(),
    )
    val phoneByDate = phone.entries.groupBy { it.date }
    val exportByDate = incoming.map(::remap).groupBy { it.date }.toSortedMap()
    val entryWrites = ArrayList<MoodEntry>()
    val entryDeletes = LinkedHashSet<String>()
    var taken = 0
    val takenDays = ArrayList<String>()
    var removedDaybook = 0
    var newDays = 0
    var changedDays = 0
    var keptEdited = 0
    var keptDaybook = 0
    val daybookOnDaylioDays = exportByDate.keys.sumOf { d -> phoneByDate[d].orEmpty().count { it.source != MoodEntry.DAYLIO } }
    val newestDate = incoming.maxOfOrNull { it.date }
    val daybookAfter = if (!first || newestDate == null) 0 else phone.entries.count { it.source != MoodEntry.DAYLIO && it.date > newestDate }
    for ((date, rows) in exportByDate) {
        val here = phoneByDate[date].orEmpty()
        val mine = here.filter { it.source != MoodEntry.DAYLIO }
        if (mine.isNotEmpty()) {
            if (first && removeDaybook) {
                mine.forEach { entryDeletes += it.uid }
                removedDaybook += mine.size
            } else {
                keptDaybook++
                continue
            }
        }
        val imported = here.filter { it.source == MoodEntry.DAYLIO }
        if (imported.any(::edited)) {
            keptEdited++
            continue
        }
        taken += rows.size
        takenDays += date
        val old = imported.associateBy { it.uid }
        var changed = false
        for (e in rows) {
            val o = old[e.uid]
            when {
                o == null -> {
                    entryWrites += e
                    changed = true
                }
                sameContent(o, e) -> if (e.favorite && !o.favorite) entryWrites += o.copy(favorite = true, importedEpochMillis = e.updatedEpochMillis, updatedEpochMillis = e.updatedEpochMillis)
                else -> {
                    entryWrites += e.copy(favorite = o.favorite || e.favorite, createdEpochMillis = o.createdEpochMillis)
                    changed = true
                }
            }
        }
        val rowUids = rows.mapTo(HashSet()) { it.uid }
        imported.filter { it.uid !in rowUids }.forEach {
            entryDeletes += it.uid
            changed = true
        }
        if (imported.isEmpty()) newDays++ else if (changed) changedDays++
    }
    // A date the phone has from Daylio that the export doesn't was deleted in Daylio: its unedited entries go.
    var removedDays = 0
    for ((date, here) in phoneByDate) {
        if (date in exportByDate) continue
        val gone = here.filter { it.source == MoodEntry.DAYLIO && !edited(it) }
        gone.forEach { entryDeletes += it.uid }
        if (gone.isNotEmpty()) removedDays++
    }

    // ---- afterwards ----
    val writtenEntries = entryWrites.associateBy { it.uid }
    val finalEntries = phone.entries.filter { it.uid !in entryDeletes && it.uid !in writtenEntries } + entryWrites
    val used = finalEntries.flatMapTo(HashSet()) { it.activityUids }
    val merged = MoodLists(
        groups = phone.groups.filter { it.uid !in groupWrites } + groupWrites.values,
        activities = phone.activities.filter { it.uid !in actWrites } + actWrites.values,
        entries = finalEntries,
    )
    val (actDeletes, groupDeletes) = if (export.lists.activities.isEmpty()) emptySet<String>() to emptySet() else unusedStarters(merged)
    val finalActs = merged.activities.filter { it.uid !in actDeletes }
    // An imported activity that no entry uses any more (usually a rename in Daylio) is archived, not deleted.
    // With a .daylio, every activity the export lists has its archived state from there, so it's left alone here, or
    // the next run would unarchive it again.
    val usedBefore = phone.entries.filter { it.source == MoodEntry.DAYLIO }.flatMapTo(HashSet()) { it.activityUids }
    val listed = if (export.fromBackup) actTarget.values.toSet() else emptySet()
    val noLongerUsed = if (first) emptyList() else finalActs.filter { !it.archived && it.uid in usedBefore && it.uid !in used && it.uid !in listed }
    noLongerUsed.forEach { actWrites[it.uid] = it.copy(archived = true, updatedEpochMillis = now) }

    val finalByUid = (finalActs + actWrites.values).associateBy { it.uid }
    val exportActs = export.lists.activities.mapNotNull { actTarget[it.uid]?.let(finalByUid::get) }.distinctBy { it.uid }
    val days = finalEntries.mapTo(HashSet()) { LocalDate.parse(it.date) }
    return ImportPlan(
        first = first,
        writes = MoodLists(moodWrites, groupWrites.values.toList(), actWrites.values.toList(), scaleWrites, goalWrites, entryWrites),
        deleteEntries = entryDeletes,
        deleteActivities = actDeletes,
        deleteGroups = groupDeletes,
        prefs = prefs.copy(enabled = true, daylioExportDate = newestDate ?: prefs.daylioExportDate, daylioImportedAt = now),
        export = export,
        entries = taken,
        days = takenDays.size,
        firstDay = takenDays.minOrNull()?.let(LocalDate::parse),
        lastDay = takenDays.maxOrNull()?.let(LocalDate::parse),
        activities = exportActs.size,
        groups = exportActs.mapTo(HashSet()) { it.groupUid }.size,
        archived = exportActs.count { it.archived },
        icons = exportActs.count { it.icon.isNotEmpty() },
        scales = scaleTarget.size,
        goals = export.lists.goals.size,
        daybookOnDaylioDays = daybookOnDaylioDays,
        removedDaybook = removedDaybook,
        newDays = newDays,
        changedDays = changedDays,
        keptEdited = keptEdited,
        keptDaybook = keptDaybook,
        removedDays = removedDays,
        noLongerUsed = noLongerUsed.map { it.name },
        futureRows = future.size,
        // From the export's last day: Daylio is still in use, so an export a few days old mustn't read as a lost streak.
        streak = daysInARow(days, newestDate?.let(LocalDate::parse) ?: today),
        streakTo = newestDate?.let(LocalDate::parse),
        daybookAfter = daybookAfter,
        settingsBehind = !first && newestDate != null && (prefs.daylioImportedAt == null || prefs.daylioExportDate < newestDate),
    )
}

/** An imported entry changed in Daybook since it came in (a star counts: it's an edit). */
private fun edited(e: MoodEntry) = e.updatedEpochMillis > (e.importedEpochMillis ?: 0L)

private val LINE_BREAK = Regex("\r\n|\r|\n")

/** The same row, favorite aside, with raw line breaks counted as spaces (§5.7). */
private fun sameContent(a: MoodEntry, b: MoodEntry) =
    a.date == b.date && a.minuteOfDay == b.minuteOfDay && a.moodUid == b.moodUid && a.activityUids == b.activityUids &&
        a.scaleValues == b.scaleValues && a.noteTitle.replace(LINE_BREAK, " ") == b.noteTitle.replace(LINE_BREAK, " ") &&
        a.noteHtml.replace(LINE_BREAK, " ") == b.noteHtml.replace(LINE_BREAK, " ")

/**
 * The starter activities as a new install made them and nobody changed since: the hashed uid, the starter name, the
 * "Everyday" group and times of 0. An owner's own "reading" with the same hashed uid replaced the row, so it isn't one.
 */
fun untouchedStarters(lists: MoodLists): Set<String> {
    val starter = starterSet().second.associateBy { it.uid }
    return lists.activities.filter { a -> starter[a.uid]?.let { it.name == a.name && it.groupUid == a.groupUid } == true && a.updatedEpochMillis == 0L }
        .mapTo(HashSet()) { it.uid }
}

/**
 * The starter activities no entry or goal uses, and "Everyday" when nothing else is in it: they go once the owner's
 * own activities arrive, by import or a Bring back of definitions (§4.1). Returns (activity uids, group uids).
 */
fun unusedStarters(lists: MoodLists): Pair<Set<String>, Set<String>> {
    val used = lists.entries.flatMapTo(HashSet()) { it.activityUids }
    lists.goals.mapTo(used) { it.activityUid } // as on Mac and desktop: a goal must not lose its activity
    val acts = untouchedStarters(lists).filterTo(HashSet()) { it !in used }
    val everyday = namedGroup(EVERYDAY).uid
    val groups = lists.groups.filter { g -> g.uid == everyday && g.updatedEpochMillis == 0L && lists.activities.none { it.groupUid == g.uid && it.uid !in acts } }
    return acts to groups.mapTo(HashSet()) { it.uid }
}

/** `goal:` + the activity's uid + Daylio's repeat type + its repeat value (a weekday mask for daily goals). */
fun goalUid(activityUid: String, goal: Goal): String {
    val (type, value) = when (goal.repeat) {
        Goal.DAILY -> 1 to DayOfWeek.entries.sumOf { d -> if (d.name in goal.weekdays) 1 shl d.ordinal else 0 }
        Goal.WEEKLY -> 2 to goal.times
        else -> 3 to goal.times
    }
    return hashedUid("goal", "$activityUid:$type:$value")
}

/** An icon by name, from the starter set's words; empty (a monogram) otherwise. */
fun keywordIcon(name: String): String {
    val key = name.trim().lowercase()
    return starterSet().second.firstOrNull { it.name == key }?.icon.orEmpty()
}

private fun olderLine(prefs: MoodPrefs, today: LocalDate, zone: TimeZone): String {
    val on = prefs.daylioImportedAt?.let { " on ${shortDate(localDayOf(it, zone), today)}" }.orEmpty()
    return "This export looks older than the one you brought in$on. Pick the newest export."
}
