package io.abbasi.daybook.mood.importer

import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.LEVEL_NAMES
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.OTHER_GROUP
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.backup.MoodLists
import io.abbasi.daybook.mood.defaultMoodUid
import io.abbasi.daybook.mood.hashedUid
import io.abbasi.daybook.mood.namedGroup
import io.abbasi.daybook.mood.scaleProblem
import kotlinx.datetime.DatePeriod
import kotlinx.datetime.LocalDate
import kotlinx.datetime.minus

// The Daylio CSV reader (MOOD_SPEC §5.2, §5.5), written to give the same rows as server/daylio_csv.py, the reference
// the fixtures in server/testdata/daylio/ were made with. Every rule the spec leaves open is fixed there; this follows it.

/** The whole import is refused. The message is shown as is and never holds an activity name or a note. */
class DaylioRefused(message: String) : Exception(message)

const val OLDER_FORMAT = "This is an older Daylio export format. Export again from Daylio."
const val NOT_DAYLIO = "This doesn't look like a Daylio export."
private const val AGAIN = "Rename it in Daylio and export again."
private const val NBSP = ' '

/** What a read counted, with the reference reader's names. */
data class DaylioReport(
    val rows: Int = 0,
    val unreadable: Int = 0,
    val weekdayMismatch: Int = 0,
    val scalePartsSkipped: Int = 0,
    /** Names that differ only in case, made one activity: weeklies would see a column change. */
    val caseMerged: Int = 0,
)

/** A CSV export as Daybook rows: the five default moods, "Other", activities, scales and entries, all with hashed uids. */
data class DaylioRead(val lists: MoodLists, val report: DaylioReport)

/**
 * Reads a Daylio CSV export made at [importedAt] (epoch ms). [customMoods] are the `.daylio`'s own moods, so a mood name
 * other than rad…awful finds its level; without them such a name refuses the import.
 */
fun readDaylioCsv(data: ByteArray, importedAt: Long, customMoods: List<Mood> = emptyList()): DaylioRead {
    val (cols, recs) = records(data)
    var rows = 0
    var unreadable = 0
    var weekdayMismatch = 0
    var partsSkipped = 0
    val acts = LinkedHashMap<String, Act>()
    val scales = LinkedHashMap<String, Sc>()
    val before = LinkedHashMap<String, MutableSet<String>>()
    val parsed = ArrayList<Row>()
    val custom = customMoods.associateBy { it.name.trim().lowercase() }

    recs.forEachIndexed { idx, rec ->
        if (rec.isEmpty() || rec == listOf("")) return@forEachIndexed
        rows++
        val r = cols.zip(rec).toMap()
        val d = if (rec.size == cols.size) day(r.getValue("full_date").trim()) else null
        val m = if (rec.size == cols.size) minute(r["time"].orEmpty()) else null
        val moodName = r["mood"].orEmpty().trim().lowercase()
        if (d == null || m == null || moodName.isEmpty()) {
            unreadable++
            return@forEachIndexed
        }
        val level = LEVELS[moodName]
        val moodUid = if (level != null) defaultMoodUid(level) else custom[moodName]?.uid ?: throw DaylioRefused(
            "Daylio mood \"${r.getValue("mood").trim()}\" isn't rad, good, meh, bad or awful. Add the .daylio backup so Daybook knows its level.",
        )
        if ("weekday" in r && r.getValue("weekday").trim().lowercase() != d.dayOfWeek.name.lowercase()) weekdayMismatch++

        val keys = ArrayList<String>()
        for (name in r["activities"].orEmpty().split(" | ").map { it.trim() }) {
            if (name.isEmpty()) continue
            val key = name.lowercase()
            val a = acts.getOrPut(key) {
                if ('|' in name) throw DaylioRefused("Activity ${acts.size + 1} has a | in its name. $AGAIN")
                if (name.length > 40) throw DaylioRefused("Activity ${acts.size + 1} can't come in: names are up to 40 characters. $AGAIN")
                Act(name, first = acts.size, last = d)
            }
            a.spellings += name
            if (key !in keys) {
                keys += key
                a.count++
                if (d > a.last) a.last = d
            }
        }

        val values = LinkedHashMap<String, Int>()
        for (part in r["scales"].orEmpty().split(" | ")) {
            if (part.isEmpty()) continue
            val p = scalePart(part)
            if (p == null) {
                partsSkipped++
                continue
            }
            val key = p.name.lowercase()
            val s = scales.getOrPut(key) {
                if (!SCALE_NAME.matches(p.name)) {
                    throw DaylioRefused("Scale ${scales.size + 1} has characters other than letters and spaces in its name. $AGAIN")
                }
                Sc(p.name, p.type)
            }
            if (p.type == Scale.TEXT && p.extra.any { it.isDigit() || it == '|' || it == ':' }) {
                throw DaylioRefused("Scale ${scales.keys.indexOf(key) + 1} has a step name with a number, | or :. $AGAIN")
            }
            val n = p.value
            val ok = p.type == s.type && key !in values && when (p.type) {
                Scale.TIME -> n in 0..Scale.MAX_TIME_MINUTES
                Scale.NUMBER -> n in 0..(p.top ?: 0)
                else -> n in 1..(p.top ?: 0)
            }
            if (!ok) {
                partsSkipped++
                continue
            }
            values[key] = n
            if (p.type == Scale.TEXT) s.labels.getOrPut(n) { p.extra }
            if (p.type == Scale.NUMBER) {
                if (s.unit == null) s.unit = p.extra
                if (n == 0) s.zero = true
            }
            s.top = maxOf(s.top, p.top ?: 0)
        }
        val ks = values.keys.toList()
        ks.forEachIndexed { i, k -> before.getOrPut(k) { LinkedHashSet() }.addAll(ks.subList(maxOf(i - 1, 0), i)) }
        parsed += Row(idx, d, m, moodUid, keys, values, r["note_title"].orEmpty(), r["note"].orEmpty())
    }

    // A scale order every row agrees with (a row may lack some scales); the first left breaks a cycle.
    val scaleOrder = ArrayList<String>()
    val left = before.keys.toMutableList()
    while (left.isNotEmpty()) {
        val k = left.firstOrNull { scaleOrder.containsAll(before.getValue(it)) } ?: left.first()
        scaleOrder += k
        left.remove(k)
    }

    // The rest of the phone's scale rules (§4.1), which its own backups keep too: a scale outside them would come in
    // here and be dropped, from every entry, by a later Bring back of this phone's backup.
    for (k in scaleOrder) scaleRefusal(scales.getValue(k))?.let { throw DaylioRefused("Scale ${scales.keys.indexOf(k) + 1} can't come in: $it") }

    val newest = parsed.maxOfOrNull { it.date }
    val other = namedGroup(OTHER_GROUP).uid
    val ranked = acts.keys.sortedWith(compareBy({ -acts.getValue(it).count }, { acts.getValue(it).first }))
    val activities = ranked.mapIndexed { i, k ->
        val a = acts.getValue(k)
        Activity(
            uid = hashedUid("activity", k), name = a.name, groupUid = other, order = i,
            archived = a.last < newest!!.minus(DatePeriod(days = 365)), createdEpochMillis = importedAt, updatedEpochMillis = importedAt,
        )
    }
    val scaleRows = scaleOrder.mapIndexed { i, k ->
        val s = scales.getValue(k)
        Scale(
            uid = hashedUid("scale", k), name = s.name, type = s.type,
            min = if (s.type == Scale.NUMBER) (if (s.zero) 0 else 1) else null,
            max = if (s.type == Scale.NUMBER) s.top else null,
            unit = if (s.type == Scale.NUMBER) s.unit else null,
            steps = if (s.type == Scale.TEXT) (1..s.top).map { s.labels[it] ?: UNNAMED } else emptyList(),
            higherIsBetter = k != "stress", order = i, createdEpochMillis = importedAt, updatedEpochMillis = importedAt,
        )
    }
    // The editor's own check as well, so nothing Bring back would drop gets past this reader.
    scaleRows.forEach { row -> if (scaleProblem(row) != null) throw DaylioRefused("Scale ${scales.keys.indexOf(row.name.lowercase()) + 1} can't come in. $CHANGE") }
    val actOrder = ranked.withIndex().associate { (i, k) -> k to i }
    val entries = parsed.groupBy { it.date }.toSortedMap().flatMap { (d, dayRows) ->
        dayRows.sortedWith(compareBy({ it.minute }, { -it.idx })).mapIndexed { pos, r ->
            MoodEntry(
                uid = hashedUid("entry", "$d:$pos"), date = d.toString(), minuteOfDay = r.minute, moodUid = r.moodUid,
                activityUids = r.acts.sortedBy { actOrder[it] }.mapTo(LinkedHashSet()) { hashedUid("activity", it) },
                scaleValues = scaleOrder.filter { it in r.values }.associate { hashedUid("scale", it) to r.values.getValue(it) },
                noteTitle = r.title, noteHtml = r.note, source = MoodEntry.DAYLIO, importedEpochMillis = importedAt,
                createdEpochMillis = importedAt + pos, updatedEpochMillis = importedAt,
            )
        }
    }
    val groups = if (acts.isEmpty()) emptyList() else listOf(namedGroup(OTHER_GROUP).copy(createdEpochMillis = importedAt, updatedEpochMillis = importedAt))
    val report = DaylioReport(rows, unreadable, weekdayMismatch, partsSkipped, acts.values.sumOf { it.spellings.size - 1 })
    return DaylioRead(MoodLists(DEFAULT_MOODS + customMoods, groups, activities, scaleRows, emptyList(), entries), report)
}

/** A text scale's label for a step no row ever used. */
const val UNNAMED = "unnamed"

private const val CHANGE = "Change it in Daylio and export again."
private val UNIT = Regex("[A-Za-z]{0,10}")

/** The phone's rules for a scale read from rows, worded as server/daylio_csv.py words them; its name's letters are checked earlier. */
private fun scaleRefusal(s: Sc): String? = when {
    s.name.length > 22 -> "names are up to 22 characters. $AGAIN"
    s.type == Scale.NUMBER && !((if (s.zero) 0 else 1) < s.top && s.top <= 10_000) -> "the range is 0 to 10,000, low to high. $CHANGE"
    s.type == Scale.NUMBER && !UNIT.matches(s.unit.orEmpty()) -> "a unit is up to 10 letters. $CHANGE"
    s.type == Scale.TEXT && s.top !in 3..10 -> "a text scale has 3 to 10 steps. $CHANGE"
    s.type == Scale.TEXT && s.labels.values.any { it.trim().length !in 1..20 } -> "step names are 1 to 20 characters. $AGAIN"
    else -> null
}

private val LEVELS: Map<String, Int> = LEVEL_NAMES.entries.associate { (level, name) -> name to level }
private val SCALE_NAME = Regex("[A-Za-z][A-Za-z ]*")
private val DATE = Regex("[0-9]{4}-[0-9]{2}-[0-9]{2}")
private val CLOCK = Regex("([0-9]{1,2}):([0-9]{2})([\\s\\S]*)")
private val DIGITS = Regex("[0-9]+")

private class Act(val name: String, val first: Int, var last: LocalDate) {
    var count = 0
    val spellings = LinkedHashSet<String>()
}

private class Sc(val name: String, val type: String) {
    var top = 0
    val labels = HashMap<Int, String>()
    var unit: String? = null
    var zero = false
}

private class Row(
    val idx: Int, val date: LocalDate, val minute: Int, val moodUid: String, val acts: List<String>,
    val values: Map<String, Int>, val title: String, val note: String,
)

private class Part(val name: String, val type: String, val value: Int, val top: Int?, val extra: String)

private fun day(s: String): LocalDate? = if (DATE.matches(s)) runCatching { LocalDate.parse(s) }.getOrNull() else null

/** `h:mm AM/PM` (case and a space before AM/PM optional) or 24-hour `H:mm`, as minute of the day. */
internal fun minute(s: String): Int? {
    val m = CLOCK.matchEntire(s.trim()) ?: return null
    val h = m.groupValues[1].toInt()
    val mm = m.groupValues[2].toInt()
    val ampm = m.groupValues[3].trimStart().lowercase()
    if (ampm.isNotEmpty() && ampm != "am" && ampm != "pm") return null
    if (mm > 59 || (if (ampm.isEmpty()) h > 23 else h !in 1..12)) return null
    val hour = if (ampm.isEmpty()) h else h % 12 + if (ampm == "pm") 12 else 0
    return hour * 60 + mm
}

/**
 * One part of the scales column: the name, `:` and a no-break space, then `N/max[ unit]` (number), `H:MM` (time) or
 * `label N/steps` (text), where the space before a unit or N is also a no-break space. Null when it doesn't parse.
 */
private fun scalePart(part: String): Part? {
    val sep = part.indexOf(":$NBSP")
    if (sep < 0 || part.substring(0, sep).isBlank()) return null
    val name = part.substring(0, sep).trim()
    val v = part.substring(sep + 2)
    fun num(s: String) = s.takeIf { DIGITS.matches(it) }?.toIntOrNull()
    fun fraction(s: String): Pair<Int, Int>? {
        val slash = s.indexOf('/')
        if (slash < 0) return null
        return (num(s.substring(0, slash)) ?: return null) to (num(s.substring(slash + 1)) ?: return null)
    }
    // Number: N/max, then optionally a no-break space and a unit (one line).
    val unitAt = v.indexOf(NBSP)
    val head = if (unitAt < 0) v else v.substring(0, unitAt)
    val unit = if (unitAt < 0) "" else v.substring(unitAt + 1)
    fraction(head)?.let { (n, top) -> if (unitAt < 0 || (unit.isNotEmpty() && '\n' !in unit)) return Part(name, Scale.NUMBER, n, top, unit) }
    // Time: H:MM.
    val colon = v.indexOf(':')
    if (colon >= 0) {
        val h = num(v.substring(0, colon))
        val mm = v.substring(colon + 1).takeIf { it.length == 2 }?.let(::num)
        if (h != null && mm != null) return if (mm < 60) Part(name, Scale.TIME, h * 60 + mm, null, "") else null
    }
    // Text: label, a no-break space, N/steps.
    val last = v.lastIndexOf(NBSP)
    if (last <= 0) return null
    val label = v.substring(0, last)
    val (n, top) = fraction(v.substring(last + 1)) ?: return null
    return if ('\n' in label) null else Part(name, Scale.TEXT, n, top, label)
}

/** The lowercased header and the records after it, skipping a byte-order mark and one title line. */
private fun records(data: ByteArray): Pair<List<String>, List<List<String>>> {
    val text = runCatching { data.decodeToString(throwOnInvalidSequence = true) }.getOrNull() ?: throw DaylioRefused(NOT_DAYLIO)
    val recs = csvRecords(text.removePrefix("﻿"))
    val first = recs.take(2)
    first.forEachIndexed { i, rec ->
        val cols = rec.map { it.trim().lowercase() }
        if ("full_date" in cols && "mood" in cols) return cols to recs.drop(i + 1)
    }
    if (first.any { rec -> rec.map { it.trim().lowercase() }.containsAll(listOf("year", "mood")) }) throw DaylioRefused(OLDER_FORMAT)
    throw DaylioRefused(NOT_DAYLIO)
}

/**
 * CSV records as Python's csv module reads them (the reference reader's): quoted fields double their quotes and may hold
 * line breaks; a quote after text is kept as text; an empty line is an empty record; a quote left open runs to the end.
 */
internal fun csvRecords(text: String): List<List<String>> {
    val out = ArrayList<List<String>>()
    var fields = ArrayList<String>()
    val field = StringBuilder()
    var state = START_RECORD
    fun save() {
        fields += field.toString()
        field.clear()
    }
    fun endLine() { // after each line, as Python feeds an end-of-line mark
        when (state) {
            START_FIELD, IN_FIELD, QUOTE_IN_QUOTED -> {
                save()
                state = START_RECORD
            }
            EAT_CRNL -> state = START_RECORD
        }
        if (state == START_RECORD) {
            out += fields
            fields = ArrayList()
        }
    }
    var i = 0
    while (i < text.length) {
        val c = text[i]
        val newline = c == '\n' || c == '\r'
        when (state) {
            START_RECORD, START_FIELD -> when {
                newline -> {
                    if (state == START_FIELD) save()
                    state = EAT_CRNL
                }
                c == '"' -> state = IN_QUOTED
                c == ',' -> {
                    save()
                    state = START_FIELD
                }
                else -> {
                    field.append(c)
                    state = IN_FIELD
                }
            }
            IN_FIELD -> when {
                newline -> {
                    save()
                    state = EAT_CRNL
                }
                c == ',' -> {
                    save()
                    state = START_FIELD
                }
                else -> field.append(c)
            }
            IN_QUOTED -> if (c == '"') state = QUOTE_IN_QUOTED else field.append(c)
            QUOTE_IN_QUOTED -> when {
                c == '"' -> {
                    field.append(c)
                    state = IN_QUOTED
                }
                c == ',' -> {
                    save()
                    state = START_FIELD
                }
                newline -> {
                    save()
                    state = EAT_CRNL
                }
                else -> {
                    field.append(c)
                    state = IN_FIELD
                }
            }
            EAT_CRNL -> Unit // only line-break characters reach here
        }
        // A line ends at \n, at \r\n, or at a \r not followed by \n.
        if (c == '\n' || (c == '\r' && text.getOrNull(i + 1) != '\n')) endLine()
        i++
    }
    if (text.isNotEmpty() && text.last() != '\n' && text.last() != '\r') endLine()
    if (state == IN_QUOTED) {
        save()
        out += fields
    }
    return out
}

private const val START_RECORD = 0
private const val START_FIELD = 1
private const val IN_FIELD = 2
private const val IN_QUOTED = 3
private const val QUOTE_IN_QUOTED = 4
private const val EAT_CRNL = 5
