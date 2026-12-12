package io.abbasi.daybook.mood

import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime

// Limits and name rules (MOOD_SPEC §4.1, §3.13). Each check returns the line to show, or null when the row is fine.
// The rules apply on every phone: the reporting tool splits activities on | and reads only scale names of letters and spaces
// and values shaped like "label N/M", so a name outside them would silently vanish there.

/** A change that breaks one of these rules; its message is the line to show. */
class RuleBroken(line: String) : Exception(line)

const val MAX_NOTE_TITLE = 200
const val MAX_NOTE_HTML = 200_000

private val SCALE_NAME = Regex("[A-Za-z][A-Za-z ]*")
private val UNIT = Regex("[A-Za-z]{0,10}")
private val WEEKDAYS = DayOfWeek.entries.map { it.name }.toSet()

/** An activity name: 1–40 characters once trimmed, no |, and not another activity's name ignoring case. */
fun activityNameProblem(name: String, activities: List<Activity>, selfUid: String? = null): String? {
    val trimmed = name.trim()
    lengthProblem(trimmed, 40)?.let { return it }
    if ('|' in trimmed) return "Names can't contain |."
    val same = activities.firstOrNull { it.uid != selfUid && it.name.trim().equals(trimmed, ignoreCase = true) }
    return same?.let { "You already have ${it.name}." }
}

fun groupNameProblem(name: String): String? = lengthProblem(name.trim(), 40)

fun moodProblem(mood: Mood): String? = when {
    mood.level !in 1..5 -> "A mood's level is 1 to 5."
    mood.isDefault && mood.archived -> "A default mood can't be archived."
    mood.icon.isEmpty() -> "Pick a face or an emoji."
    else -> lengthProblem(mood.name.trim(), 30)
}

/** A scale: its name is letters and spaces (1–22); its kind's own fields fit. */
fun scaleProblem(scale: Scale): String? {
    val name = scale.name.trim()
    lengthProblem(name, 22)?.let { return it }
    if (!SCALE_NAME.matches(name)) return "Letters and spaces only."
    if (scale.metric != Scale.AVERAGE && scale.metric != Scale.SUM) return "A scale shows an average or a sum."
    return when (scale.type) {
        Scale.NUMBER -> {
            val min = scale.min
            val max = scale.max
            when {
                min == null || max == null || min < 0 || max > 10_000 || min >= max -> "The range is 0 to 10,000, low to high."
                !UNIT.matches(scale.unit.orEmpty()) -> "A unit is up to 10 letters."
                else -> null
            }
        }
        Scale.TEXT ->
            if (scale.steps.size !in 3..10) "A text scale has 3 to 10 steps." else scale.steps.firstNotNullOfOrNull(::stepProblem)
        Scale.TIME -> null
        else -> "A scale is a number, text or time scale."
    }
}

/** A text scale's step name: 1–20 characters with no digits, | or :. */
fun stepProblem(step: String): String? {
    lengthProblem(step.trim(), 20)?.let { return it }
    return if (step.any { it.isDigit() || it == '|' || it == ':' }) "Step names can't contain numbers, | or :." else null
}

fun goalProblem(goal: Goal): String? {
    val start = runCatching { LocalDate.parse(goal.startDate) }.getOrNull() ?: return "Pick a start date."
    val end = goal.endDate?.let { runCatching { LocalDate.parse(it) }.getOrNull() ?: return "Pick an end date." }
    return when {
        end != null && end < start -> "The end comes before the start."
        goal.note.length > 500 -> "A note is up to 500 characters."
        goal.repeat == Goal.DAILY -> if (goal.weekdays.isEmpty() || !WEEKDAYS.containsAll(goal.weekdays)) "Pick at least one day." else null
        goal.repeat == Goal.WEEKLY -> if (goal.times !in 1..6) "A weekly goal is 1 to 6 days." else null
        goal.repeat == Goal.MONTHLY -> if (goal.times !in 1..31) "A monthly goal is 1 to 31 times." else null
        else -> "A goal repeats daily, weekly or monthly."
    }
}

/**
 * An entry about to be saved: a real date and time that isn't in the future, a known mood, known activities, scale
 * values in range, and notes within their limits. Archived moods, activities and scales are allowed, since an edited
 * entry can already have one.
 */
fun entryProblem(
    entry: MoodEntry,
    now: LocalDateTime,
    moods: List<Mood>,
    activities: List<Activity>,
    scales: List<Scale>,
): String? {
    val date = runCatching { LocalDate.parse(entry.date) }.getOrNull() ?: return "Pick a date."
    val scaleByUid = scales.associateBy { it.uid }
    val activityUids = activities.mapTo(HashSet()) { it.uid }
    return when {
        entry.minuteOfDay !in 0..LAST_MINUTE -> "Pick a time."
        isFuture(date, entry.minuteOfDay, now) -> FUTURE_LINE
        moods.none { it.uid == entry.moodUid } -> "Pick a mood."
        !activityUids.containsAll(entry.activityUids) -> "An activity is missing. Try again."
        entry.scaleValues.any { (uid, value) -> scaleByUid[uid]?.range?.contains(value) != true } -> "A scale value is out of range."
        entry.noteTitle.length > MAX_NOTE_TITLE -> "A title is up to 200 characters."
        entry.noteHtml.length > MAX_NOTE_HTML -> "A note is up to 200,000 characters."
        entry.source != MoodEntry.DAYBOOK && entry.source != MoodEntry.DAYLIO -> "Unknown source."
        else -> null
    }
}

private fun lengthProblem(name: String, max: Int): String? = when {
    name.isEmpty() -> "Give it a name."
    name.length > max -> "Names are up to $max characters."
    else -> null
}
