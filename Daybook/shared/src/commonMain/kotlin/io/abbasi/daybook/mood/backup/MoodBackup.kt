package io.abbasi.daybook.mood.backup

import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.LAST_MINUTE
import io.abbasi.daybook.mood.MAX_NOTE_HTML
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodDao
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.activityNameProblem
import io.abbasi.daybook.mood.goalProblem
import io.abbasi.daybook.mood.groupNameProblem
import io.abbasi.daybook.mood.moodProblem
import io.abbasi.daybook.mood.scaleProblem
import kotlinx.datetime.LocalDate
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject

// Mood's part of backup JSON v4 (MOOD_SPEC §4.3). androidApp's BackupCodec writes the rest of the file and calls
// these for the `mood` object and the mood keys of `settings`.

/** The backup's `mood` object: the six lists, each row as stored (MoodRows.kt). */
@Serializable
data class MoodLists(
    val moods: List<Mood> = emptyList(),
    val groups: List<ActivityGroup> = emptyList(),
    val activities: List<Activity> = emptyList(),
    val scales: List<Scale> = emptyList(),
    val goals: List<Goal> = emptyList(),
    val entries: List<MoodEntry> = emptyList(),
)

/** Mood's part of a backup: its rows and settings, and, when read from a file, what was left out or cut. */
data class MoodBackup(
    val lists: MoodLists = MoodLists(),
    val prefs: MoodPrefs = MoodPrefs(),
    /** Rows left out: unreadable ones, entries with a bad date, time or mood, definitions with no uid or a bad kind. */
    val skipped: Int = 0,
    /** Links to an activity the file doesn't have, taken off their entries. */
    val droppedLinks: Int = 0,
    /** Scale values out of range, or for a scale the file doesn't have. */
    val droppedValues: Int = 0,
    /** Notes over 200,000 characters, cut. */
    val cutNotes: Int = 0,
)

/** Every mood row now, for an upload, an export or Bring back. */
suspend fun MoodDao.lists() = MoodLists(allMoods(), allGroups(), allActivities(), allScales(), allGoals(), allEntries())

/** The `mood` object. Rows go in a fixed order, so the same rows always give the same bytes. */
fun moodJson(json: Json, lists: MoodLists): JsonElement = json.encodeToJsonElement(
    MoodLists.serializer(),
    MoodLists(
        lists.moods.sortedBy { it.uid },
        lists.groups.sortedBy { it.uid },
        lists.activities.sortedBy { it.uid },
        lists.scales.sortedBy { it.uid },
        lists.goals.sortedBy { it.uid },
        lists.entries.sortedWith(compareBy({ it.date }, { it.minuteOfDay }, { it.createdEpochMillis }, { it.uid })),
    ),
)

/** The mood keys that go into the backup's `settings` object, after the fasting ones. */
fun moodSettingsJson(json: Json, prefs: MoodPrefs): JsonObject = json.encodeToJsonElement(
    MoodSettingsBackup.serializer(),
    MoodSettingsBackup(
        prefs.enabled, prefs.palette, prefs.showGroups, prefs.activitySort, prefs.daylioExportDate, prefs.daylioImportedAt,
        prefs.hiddenGoals.sorted(),
    ),
).jsonObject

/**
 * Mood's part of a file, read leniently like v3: a bad row is skipped and counted, never fatal. [mood] and [settings]
 * are the file's `mood` and `settings` values; a v3 file has no `mood`, so it reads as having no mood data.
 * - Definitions follow §4.1's rules (a mood's level 1–5, names and their lengths, a scale's kind and range, a goal's
 *   repeat); goals also need their activity.
 * - An entry needs a date (YYYY-MM-DD), a time and a mood: one of the file's, or a default mood every phone has.
 * - Links to activities the file doesn't have come off their entry; out-of-range scale values are dropped; a note
 *   over 200,000 characters is cut at a character boundary. Each is counted.
 */
fun readMood(json: Json, mood: JsonElement?, settings: JsonElement?): MoodBackup {
    val obj = mood as? JsonObject ?: JsonObject(emptyMap())
    var skipped = 0
    fun <T> rows(key: String, serializer: KSerializer<T>, ok: (T) -> Boolean): List<T> =
        (obj[key] as? JsonArray).orEmpty().mapNotNull { element ->
            val row = runCatching { json.decodeFromJsonElement(serializer, element) }.getOrNull()?.takeIf(ok)
            if (row == null) skipped++
            row
        }

    // Definitions keep the §4.1 rules, so a file from elsewhere can't bring in a name the reporting tool' CSV would lose (a | in
    // an activity, digits in a scale name) or a number scale with no range. Two activities may share a name (§4.4).
    val moods = rows("moods", Mood.serializer()) { it.uid.isNotBlank() && moodProblem(it) == null }
    val groups = rows("groups", ActivityGroup.serializer()) { it.uid.isNotBlank() && groupNameProblem(it.name) == null }
    val activities = rows("activities", Activity.serializer()) { it.uid.isNotBlank() && activityNameProblem(it.name, emptyList()) == null }
    val scales = rows("scales", Scale.serializer()) { it.uid.isNotBlank() && scaleProblem(it) == null }
    val activityUids = activities.mapTo(HashSet()) { it.uid }
    val goals = rows("goals", Goal.serializer()) { it.uid.isNotBlank() && it.activityUid in activityUids && goalProblem(it) == null }
    val moodUids = (moods + DEFAULT_MOODS).mapTo(HashSet()) { it.uid }
    val scaleByUid = scales.associateBy { it.uid }

    var links = 0
    var values = 0
    var notes = 0
    val entries = rows("entries", MoodEntry.serializer()) {
        it.uid.isNotBlank() && isDate(it.date) && it.minuteOfDay in 0..LAST_MINUTE && it.moodUid in moodUids
    }.map { entry ->
        val kept = entry.activityUids.filterTo(LinkedHashSet()) { it in activityUids }
        val inRange = entry.scaleValues.filter { (uid, value) -> scaleByUid[uid]?.range?.contains(value) == true }
        val note = cut(entry.noteHtml)
        links += entry.activityUids.size - kept.size
        values += entry.scaleValues.size - inRange.size
        if (note.length != entry.noteHtml.length) notes++
        if (kept.size == entry.activityUids.size && inRange.size == entry.scaleValues.size && note === entry.noteHtml) entry
        else entry.copy(activityUids = kept, scaleValues = inRange, noteHtml = note)
    }

    val keys = runCatching { json.decodeFromJsonElement(MoodSettingsBackup.serializer(), settings ?: JsonObject(emptyMap())) }
        .getOrDefault(MoodSettingsBackup())
    val prefs = MoodPrefs(
        enabled = keys.moodEnabled,
        palette = keys.moodPalette.takeIf { it == MoodPrefs.MIST || it == MoodPrefs.SOFT } ?: MoodPrefs.MIST,
        showGroups = keys.showGroups,
        activitySort = keys.activitySort.takeIf { it in SORTS } ?: MoodPrefs.SORT_YOURS,
        daylioExportDate = keys.daylioExportDate.takeIf(::isDate).orEmpty(),
        daylioImportedAt = keys.daylioImportedAt,
        hiddenGoals = keys.goalsHiddenFromToday.toSet(),
    )
    return MoodBackup(MoodLists(moods, groups, activities, scales, goals, entries), prefs, skipped, links, values, notes)
}

/** The mood keys in `settings` (§4.1). The check-in keys are left out with the check-in (decision 7), and ignored when read. */
@Serializable
private data class MoodSettingsBackup(
    val moodEnabled: Boolean = false,
    val moodPalette: String = MoodPrefs.MIST,
    val showGroups: Boolean = true,
    val activitySort: String = MoodPrefs.SORT_YOURS,
    val daylioExportDate: String = "",
    val daylioImportedAt: Long? = null,
    /** Goal uids left off Today, sorted so the same choice gives the same bytes. */
    val goalsHiddenFromToday: List<String> = emptyList(),
)

private val SORTS = setOf(MoodPrefs.SORT_YOURS, MoodPrefs.SORT_AZ, MoodPrefs.SORT_COUNT)

private fun isDate(text: String) = runCatching { LocalDate.parse(text).toString() == text }.getOrDefault(false)

/** A note cut to 200,000 characters, never between the two halves of a surrogate pair. */
private fun cut(note: String): String {
    if (note.length <= MAX_NOTE_HTML) return note
    val end = if (note[MAX_NOTE_HTML - 1].isHighSurrogate()) MAX_NOTE_HTML - 1 else MAX_NOTE_HTML
    return note.substring(0, end)
}
