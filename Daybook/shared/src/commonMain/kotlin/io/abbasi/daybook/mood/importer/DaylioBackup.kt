package io.abbasi.daybook.mood.importer

import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.OTHER_GROUP
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.activityNameProblem
import io.abbasi.daybook.mood.clockText
import io.abbasi.daybook.mood.goalProblem
import io.abbasi.daybook.mood.groupNameProblem
import io.abbasi.daybook.mood.moodProblem
import io.abbasi.daybook.mood.hashedUid
import io.abbasi.daybook.mood.namedGroup
import io.abbasi.daybook.mood.scaleProblem
import kotlin.io.encoding.Base64
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull

// The `.daylio` backup (MOOD_SPEC §5.3): a zip whose `backup.daylio` member is Base64 text of JSON. The platform unzips
// it (DaylioPick.android.kt); this reads the text. Every section is optional, and one that's missing or unfamiliar is
// named in the dry run as skipped, never fatal: the CSV alone is enough.
//
// The field names below were checked against the owner's real Android .daylio (Sep 2026). Still guesses: the voice
// memo asset type (2; the file had only photos, type 1) and scale units and metrics other than the ones it used.

const val NOT_DAYLIO_BACKUP = "This doesn't look like a Daylio backup."

/** What a `.daylio` adds to the CSV, as Daybook rows with hashed uids. */
data class DaylioBackup(
    /** Custom moods (level = 6 − Daylio's mood group). */
    val moods: List<Mood> = emptyList(),
    val groups: List<ActivityGroup> = emptyList(),
    /** Every tag, used or not: name, group, order and archived state. */
    val activities: List<Activity> = emptyList(),
    val scales: List<Scale> = emptyList(),
    /** Linked by `hashedUid("activity", <lowercase tag name>)`, remapped to the phone's activity by the planner. */
    val goals: List<Goal> = emptyList(),
    /** Favorite entries as (date, minute of day, index among that minute's entries, oldest first). */
    val favorites: Set<Triple<LocalDate, Int, Int>> = emptySet(),
    val entryCount: Int? = null,
    /** "Stays in Daylio" parts, already worded; zeros left out. */
    val stays: List<String> = emptyList(),
    /** Sections that were missing or unfamiliar. */
    val skipped: List<String> = emptyList(),
    /** Goals with no linked tag, or a repeat Daybook can't read. */
    val skippedGoals: Int = 0,
)

/**
 * Reads the `backup.daylio` member's text. Throws [DaylioRefused] when it isn't Base64 JSON at all, or when a mood,
 * group or activity name breaks the phone's §4.1 rules (§5.8), by its position in the file, never its text.
 */
fun readDaylioBackup(base64: String, zone: TimeZone): DaylioBackup {
    val root = runCatching {
        Json.parseToJsonElement(Base64.Mime.decode(base64.trim()).decodeToString()) as JsonObject
    }.getOrNull() ?: throw DaylioRefused(NOT_DAYLIO_BACKUP)
    val skipped = ArrayList<String>()
    fun section(name: String): List<JsonObject>? {
        val list = root[name] as? JsonArray
        val rows = list?.filterIsInstance<JsonObject>()
        if (rows == null || rows.size != list.size) skipped += name
        return rows
    }

    val moods = section("customMoods").orEmpty().mapNotNull { m ->
        val level = m.int("mood_group_id")?.let { 6 - it }?.takeIf { it in 1..5 } ?: return@mapNotNull null
        val name = m.text("custom_name")?.trim()?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        Mood(uid = hashedUid("mood", "$level:${name.lowercase()}"), level = level, name = name, order = m.int("mood_group_order") ?: 0, archived = m.int("state") == 1)
    }

    val groupRows = section("tag_groups").orEmpty()
    val groupById = groupRows.mapNotNull { g ->
        val name = g.text("name")?.trim()?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        g.int("id")?.let { it to namedGroup(name, order = g.int("order") ?: 0).copy(expanded = g.bool("is_expanded") ?: true) }
    }.toMap()
    val other = namedGroup(OTHER_GROUP, order = (groupById.values.maxOfOrNull { it.order } ?: -1) + 1)
    val tagById = HashMap<Int, Activity>()
    val activities = section("tags").orEmpty().mapNotNull { t ->
        val name = t.text("name")?.trim()?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        val group = t.int("id_tag_group")?.let(groupById::get) ?: other
        Activity(uid = hashedUid("activity", name.lowercase()), name = name, groupUid = group.uid, order = t.int("order") ?: 0, archived = t.int("state") == 1)
            .also { a -> t.int("id")?.let { tagById[it] = a } }
    }
    // A group with no active activity comes in hidden (the owner's rule for empty groups, 2026-09-29).
    val groups = (groupById.values.distinctBy { it.uid } + listOfNotNull(other.takeIf { o -> activities.any { it.groupUid == o.uid } }))
        .map { g -> g.copy(archived = activities.none { it.groupUid == g.uid && !it.archived }) }
    // The phone's own backups would drop these rows later, and take them off every entry (MoodBackup.readMood).
    moods.forEachIndexed { i, m -> refuseName("Mood", i, moodProblem(m)) }
    groupById.values.forEachIndexed { i, g -> refuseName("Group", i, groupNameProblem(g.name)) }
    activities.forEachIndexed { i, a -> refuseName("Activity", i, activityNameProblem(a.name, emptyList())) }

    // Each scale row carries both a text_scale and a number_scale; its type (0 text, 1 number) says which applies.
    // trend 1 is lower-is-better. Only unit 1 ("points") and metric 1 (average) have been seen, so others read as those.
    val scales = section("scales").orEmpty().mapNotNull { s ->
        val name = s.text("name")?.trim() ?: return@mapNotNull null
        val type = when (s.int("type")) { 0 -> Scale.TEXT; 1 -> Scale.NUMBER; else -> return@mapNotNull null }
        val number = s["number_scale"] as? JsonObject
        val steps = ((s["text_scale"] as? JsonObject)?.get("values") as? JsonArray).orEmpty().filterIsInstance<JsonObject>()
        Scale(
            uid = hashedUid("scale", name.lowercase()), name = name, type = type,
            min = number?.int("min").takeIf { type == Scale.NUMBER }, max = number?.int("max").takeIf { type == Scale.NUMBER },
            unit = (number?.text("custom_unit")?.trim()?.takeIf { it.isNotEmpty() } ?: "points").takeIf { type == Scale.NUMBER },
            steps = if (type == Scale.TEXT) steps.sortedBy { it.int("order") ?: 0 }.mapNotNull { it.text("name")?.trim() } else emptyList(),
            higherIsBetter = s.int("trend")?.let { it != 1 } ?: (name.lowercase() != "stress"),
            order = s.int("order") ?: 0, archived = s.int("state") == 1,
        ).takeIf { scaleProblem(it) == null }
    }

    var skippedGoals = 0
    var goalReminders = 0
    val goals = section("goals").orEmpty().mapNotNull { g ->
        if (g.bool("reminder_enabled") == true) goalReminders++
        val tag = g.int("id_tag")?.let(tagById::get)
        val value = g.int("repeat_value")
        val goal = when (g.int("repeat_type")) {
            // Bit 0 is Sunday: 62 is Monday to Friday, 127 every day.
            1 -> Goal(uid = "", activityUid = "", repeat = Goal.DAILY, weekdays = DayOfWeek.entries.filter { value != null && value shr (it.ordinal + 1) % 7 and 1 == 1 }.map { it.name }, startDate = "")
            2 -> Goal(uid = "", activityUid = "", repeat = Goal.WEEKLY, times = value ?: 0, startDate = "")
            3 -> Goal(uid = "", activityUid = "", repeat = Goal.MONTHLY, times = value ?: 0, startDate = "")
            else -> null
        }
        val start = g.long("created_at")?.let { localDayOf(it, zone) }
        val row = if (goal == null || tag == null || start == null) null else goal.copy(
            uid = hashedUid("goal", "${tag.uid}:${goal.repeat}:$value"), activityUid = tag.uid, name = g.text("name").orEmpty().trim(),
            startDate = start.toString(), endDate = g.long("end_date")?.takeIf { it > 0 }?.let { localDayOf(it, zone).toString() },
            note = g.text("note").orEmpty().take(500), archived = g.int("state") == 1, order = g.int("order") ?: 0,
        ).takeIf { goalProblem(it) == null }
        if (row == null) skippedGoals++
        row
    }

    // Favorites: matched to CSV rows on the local year, month + 1 (Daylio counts months from 0), day, hour and minute,
    // then position within the minute (oldest first, by Daylio's id).
    val entries = section("dayEntries").orEmpty()
    val favorites = entries.mapNotNull { e ->
        val date = runCatching { LocalDate(e.int("year")!!, e.int("month")!! + 1, e.int("day")!!) }.getOrNull() ?: return@mapNotNull null
        val minute = (e.int("hour") ?: return@mapNotNull null) * 60 + (e.int("minute") ?: return@mapNotNull null)
        Triple(date, minute, e.long("id") ?: 0L) to (e.bool("isFavorite") == true)
    }.groupBy { (slot, _) -> slot.first to slot.second }
        .flatMap { (slot, same) -> same.sortedBy { it.first.third }.mapIndexedNotNull { i, (_, fav) -> if (fav) Triple(slot.first, slot.second, i) else null } }
        .toSet()

    // Stays in Daylio (§5.4): what Daybook doesn't bring. There's no mood reminder (decision 7), so every reminder stays.
    val reminders = if (root.bool("isReminderOn") == false) emptyList() else section("reminders").orEmpty().filter { it.int("state") != 1 }
    val assets = section("assets").orEmpty()
    val templates = section("writingTemplates").orEmpty().count { (it.int("predefined_template_id") ?: -1) <= 0 }
    val stays = listOfNotNull(
        section("milestones")?.size?.let { counted(it, "Important Day") },
        counted(reminders.size, "reminder")?.let { words ->
            "$words (${reminders.mapNotNull { r -> r.int("hour")?.let { h -> clockText(h * 60 + (r.int("minute") ?: 0)) } }.joinToString(", ")})"
        },
        counted(goalReminders, "goal reminder"),
        counted(templates, "custom template"),
        counted(assets.count { it.int("type") == 2 }, "voice memo"),
        counted(assets.count { it.int("type") == 1 }, "photo"),
    )
    val count = (root["metadata"] as? JsonObject)?.int("number_of_entries")
    return DaylioBackup(moods, groups, activities, scales, goals, favorites, count, stays, skipped, skippedGoals)
}

private fun counted(n: Int, noun: String): String? = if (n == 0) null else countOf(n, noun)

private fun refuseName(what: String, index: Int, problem: String?) {
    if (problem != null) {
        throw DaylioRefused("$what ${index + 1} in the .daylio can't come in: ${problem.replaceFirstChar { it.lowercase() }} Rename it in Daylio and export again.")
    }
}

private fun JsonObject.prim(key: String) = this[key] as? JsonPrimitive
private fun JsonObject.text(key: String) = prim(key)?.takeIf { it.isString }?.content
private fun JsonObject.long(key: String) = prim(key)?.longOrNull
private fun JsonObject.int(key: String) = long(key)?.takeIf { it in Int.MIN_VALUE..Int.MAX_VALUE }?.toInt()
private fun JsonObject.bool(key: String) = prim(key)?.booleanOrNull
