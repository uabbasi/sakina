package io.abbasi.daybook.mood

import kotlin.math.floor
import kotlin.random.Random
import kotlinx.datetime.DatePeriod
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.Month
import kotlinx.datetime.minus

// Plain rules for mood (MOOD_SPEC §3.2–3.9, §4.1, §5.5), with no clock or zone of their own:
// callers pass today or now as a local date or date-time.

/** Family releases expose mood only after a successful backup as the configured owner. */
fun moodAllowed(backupLogin: String?, isDevBuild: Boolean, ownerLogin: String): Boolean =
    isDevBuild || (ownerLogin.isNotBlank() && backupLogin == ownerLogin)

// ---- uids (§4.1, §5.5) ----

private const val UID_ALPHABET = "abcdefghijklmnopqrstuvwxyz234567"

/**
 * The uid for a row that the import or a new install creates: FNV-1a 64 over the UTF-8 of "<kind>:<key>", then its
 * top 60 bits as 12 characters of a–z2–7, most significant first. It matches server/daylio_csv.py's uid(), so the same
 * export or starter set gives the same uids on every phone. Kinds: entry, activity, group, scale, mood, goal.
 */
fun hashedUid(kind: String, key: String): String {
    var h = 0xCBF29CE484222325uL
    for (b in "$kind:$key".encodeToByteArray()) {
        h = (h xor b.toUByte().toULong()) * 0x100000001B3uL
    }
    val top60 = h shr 4
    return String(CharArray(12) { i -> UID_ALPHABET[((top60 shr (55 - 5 * i)) and 31uL).toInt()] })
}

/** A uid for a row made by hand: 12 random characters of a–z2–7 (60 bits). */
fun randomUid(random: Random = Random.Default): String = String(CharArray(12) { UID_ALPHABET[random.nextInt(32)] })

// ---- moods and defaults (§4.1) ----

/** Level names, 5 (rad) down to 1 (awful); the same words as Daylio's, so the CSV and weeklies don't change. */
val LEVEL_NAMES = mapOf(5 to "rad", 4 to "good", 3 to "meh", 2 to "bad", 1 to "awful")

fun defaultMoodUid(level: Int): String = "mood-$level"

/**
 * The five default moods. They exist from the first launch, are the same on every phone, and carry created and updated
 * times of 0 so a phone's own edits win in Bring back (§5.5 as built).
 */
val DEFAULT_MOODS: List<Mood> = (5 downTo 1).map { level ->
    Mood(uid = defaultMoodUid(level), level = level, name = LEVEL_NAMES.getValue(level), isDefault = true)
}

const val EVERYDAY = "Everyday"
const val OTHER_GROUP = "Other"

/** A group made by the import or a new install ("Everyday", "Other"): hashed uid, times of 0. */
fun namedGroup(name: String, order: Int = 0) = ActivityGroup(uid = hashedUid("group", name.lowercase()), name = name, order = order)

/**
 * Daybook's 12 starter activities, in one group called "Everyday", made the first time the sheet opens with no
 * activities. Hashed uids and times of 0, so the owner's own definitions with the same names win when they arrive
 * through Bring back, and the import later finds them by name. Icons are keys for [activityIcon].
 */
fun starterSet(): Pair<ActivityGroup, List<Activity>> {
    val group = namedGroup(EVERYDAY)
    val activities = listOf(
        "family" to "family_home", "friends" to "group", "work" to "work", "exercise" to "fitness_center",
        "walking" to "directions_walk", "reading" to "menu_book", "cooking" to "cooking", "outside" to "forest",
        "rest" to "weekend", "good sleep" to "bedtime", "bad sleep" to "bedtime_off", "tired" to "battery_low",
    ).mapIndexed { i, (name, icon) ->
        Activity(uid = hashedUid("activity", name), name = name, groupUid = group.uid, icon = icon, order = i)
    }
    return group to activities
}

// ---- days (§3.2, §3.3, §3.7) ----

/** Where a new entry lands and when. */
data class NewEntrySlot(val date: LocalDate, val minuteOfDay: Int)

/**
 * The 3:00 AM rule: a new entry started between 12:00 and 2:59 AM belongs to yesterday at 11:59 PM if yesterday has
 * no entry. Otherwise it's today, now.
 */
fun newEntrySlot(now: LocalDateTime, yesterdayHasEntry: Boolean): NewEntrySlot =
    if (now.hour < 3 && !yesterdayHasEntry) NewEntrySlot(now.date.minus(DatePeriod(days = 1)), LAST_MINUTE)
    else NewEntrySlot(now.date, now.hour * 60 + now.minute)

/** Past days (Today's yesterday line, an empty calendar day) open at 9:00 PM, since there's no check-in time. */
const val PAST_DAY_MINUTE = 21 * 60

const val LAST_MINUTE = 24 * 60 - 1

/** The MOOD tab's label over the faces when today is empty: before 3:00 AM it can ask about yesterday. */
fun facesLabel(slot: NewEntrySlot, today: LocalDate): String =
    if (slot.date < today) "HOW WAS YESTERDAY" else "HOW'S YOUR DAY"

/** Step 1's title: "How's your day?", "How was yesterday?", "How was Tuesday?" for the last 6 days, else "How was Sep 12?". */
fun sheetTitle(date: LocalDate, today: LocalDate): String {
    val daysAgo = today.toEpochDays() - date.toEpochDays()
    return when (daysAgo) {
        0L -> "How's your day?"
        1L -> "How was yesterday?"
        in 2L..6L -> "How was ${weekdayName(date.dayOfWeek)}?"
        else -> "How was ${monthShort(date.month)} ${date.day}?"
    }
}

/** A new entry can never be dated later than now. */
fun isFuture(date: LocalDate, minuteOfDay: Int, now: LocalDateTime): Boolean =
    date > now.date || (date == now.date && minuteOfDay > now.hour * 60 + now.minute)

const val FUTURE_LINE = "That day hasn't come yet."

/**
 * Days in a row: consecutive calendar days with at least one entry, ending today if today has one and yesterday
 * otherwise. Backfilling a missed day repairs the run. Nothing ever warns about it (§3.9).
 */
fun daysInARow(days: Set<LocalDate>, today: LocalDate): Int {
    var day = if (today in days) today else today.minus(DatePeriod(days = 1))
    var run = 0
    while (day in days) {
        run++
        day = day.minus(DatePeriod(days = 1))
    }
    return run
}

/** The longest run of consecutive days with an entry, ever. */
fun longestRun(days: Set<LocalDate>): Int {
    var best = 0
    var run = 0
    var previous: Long? = null
    for (d in days.map { it.toEpochDays() }.sorted()) {
        run = if (previous != null && d == previous + 1) run + 1 else 1
        best = maxOf(best, run)
        previous = d
    }
    return best
}

/**
 * Today's yesterday line ("YESTERDAY IS STILL OPEN · ADD IT"): yesterday has no entry and the day before has one, so
 * adding yesterday keeps a run going. It never becomes a daily reminder of an old gap (§3.5).
 */
fun yesterdayOpen(days: Set<LocalDate>, today: LocalDate): Boolean =
    today.minus(DatePeriod(days = 1)) !in days && today.minus(DatePeriod(days = 2)) in days

/** Each day's mood: the mean level of that day's entries. Entries whose mood is unknown are left out. */
fun dayMoods(entries: List<MoodEntry>, moods: List<Mood>): Map<LocalDate, Double> {
    val level = moods.associate { it.uid to it.level }
    return entries.mapNotNull { e -> level[e.moodUid]?.let { LocalDate.parse(e.date) to it } }
        .groupBy({ it.first }, { it.second })
        .mapValues { (_, levels) -> levels.average() }
}

/** The level whose color a day's mood takes: the nearest, halves up. */
fun nearestLevel(average: Double): Int = floor(average + 0.5).toInt().coerceIn(1, 5)

/** The days that have at least one entry. */
fun entryDays(entries: List<MoodEntry>): Set<LocalDate> = entries.mapTo(HashSet()) { LocalDate.parse(it.date) }

/** An entry's time as a Clock (§2.9 of SPEC.md): "9:41 PM", "12:05 AM". */
fun clockText(minuteOfDay: Int): String {
    val h = minuteOfDay / 60
    val m = minuteOfDay % 60
    val hour12 = if (h % 12 == 0) 12 else h % 12
    return "$hour12:${m.toString().padStart(2, '0')} ${if (h < 12) "AM" else "PM"}"
}

internal fun weekdayName(day: DayOfWeek): String = day.name.lowercase().replaceFirstChar { it.uppercase() }

internal fun monthShort(month: Month): String = month.name.take(3).lowercase().replaceFirstChar { it.uppercase() }
