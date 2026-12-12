package org.myfastingapp.app.data

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.flow.map
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

internal data class AgendaEvent(val id: String, val title: String, val start: Long, val end: Long, val busy: Boolean = true, val allDay: Boolean = false)
internal data class DayTask(val id: String, val title: String, val due: LocalDate?)
internal data class DayStep(val task: DayTask, val start: Long, val end: Long, val reason: String)
internal data class PhoneDay(val commitment: AgendaEvent?, val due: List<DayTask>, val firstTask: DayTask?, val step: DayStep?)

@Serializable internal data class RhythmSettings(val calendar: Boolean = true, val tasks: Boolean = true, val suggest: Boolean = true,
    val prep: Boolean = true, val briefMinute: Int = 450)
@Serializable internal data class DayBlock(val id: String, val start: Long, val end: Long)
@Serializable internal data class RhythmChoices(val date: String, val saved: List<DayBlock> = emptyList(), val dismissed: Set<String> = emptySet(),
    val hiddenPrep: Set<String> = emptySet(), val preparedAt: Long? = null, val untimed: Set<String> = emptySet()) {
    fun add(step: DayStep): RhythmChoices {
        if (step.task.id in dismissed || step.task.id in untimed || saved.any { it.id == step.task.id || it.start < step.end && it.end > step.start }) return this
        return copy(saved = saved + DayBlock(step.task.id, step.start, step.end))
    }
}

internal class PhoneRhythm(context: Context) {
    private val store = context.applicationContext.sources
    private val options = stringPreferencesKey("today_settings")
    private fun key(example: Boolean) = stringPreferencesKey(if (example) "today_example_choices" else "today_choices")
    val settings = store.data.map { it[options]?.let { json -> Json.decodeFromString<RhythmSettings>(json) } ?: RhythmSettings() }
    suspend fun update(change: (RhythmSettings) -> RhythmSettings) = store.edit { prefs ->
        prefs[options] = Json.encodeToString(change(prefs[options]?.let { Json.decodeFromString<RhythmSettings>(it) } ?: RhythmSettings()))
    }
    fun choices(date: LocalDate, example: Boolean) = store.data.map { readChoices(it[key(example)], date) }
    suspend fun choose(date: LocalDate, example: Boolean, change: (RhythmChoices) -> RhythmChoices) = store.edit { prefs ->
        prefs[key(example)] = Json.encodeToString(change(readChoices(prefs[key(example)], date)))
    }
}

internal fun readChoices(json: String?, date: LocalDate): RhythmChoices = json?.let { Json.decodeFromString<RhythmChoices>(it) }
    ?.takeIf { it.date == date.toString() } ?: RhythmChoices(date.toString())

private val deadline = Regex("""(?:\bdue\b(?:\s+on)?\s*:?\s*|📅\s*)([0-9]{4}-[0-9]{2}-[0-9]{2})(?![\w-]|\s+(?:at\b|noon\b|midnight\b|[0-9]{1,2}(?::|\s*[ap]m\b)))""", RegexOption.IGNORE_CASE)

internal fun PhoneTask.dayTask(): DayTask {
    val match = deadline.find(title)
    val date = match?.groupValues?.get(1)?.let { runCatching { LocalDate.parse(it) }.getOrNull() }
    val label = if (date != null && match != null) title.removeRange(match.range).trim().ifEmpty { title } else title
    return DayTask(id, label, date)
}

private const val minute = 60_000L
private fun roundMinute(millis: Long) = (millis + minute - 1) / minute * minute

internal data class PhoneTimeSlot(val start: Long, val end: Long, val boundary: String)

internal fun firstPhoneSlot(now: Long, zone: ZoneId, events: List<AgendaEvent>): PhoneTimeSlot? {
    val date = Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    fun at(hour: Int) = date.atTime(hour, 0).atZone(zone).toInstant().toEpochMilli()
    val limit = at(17)
    var start = maxOf(at(9), roundMinute(now))
    var boundary = "the 5 PM planning window ends"
    for (event in events.filter { it.busy }.sortedBy { it.start }) {
        if (event.end <= start || event.start >= limit) continue
        if (event.start - start >= 15 * minute) { boundary = event.title; break }
        start = maxOf(start, roundMinute(event.end))
    }
    val end = start + 15 * minute
    return if (end <= limit) PhoneTimeSlot(start, end, boundary) else null
}

internal fun planPhoneDay(now: Long, zone: ZoneId, events: List<AgendaEvent>, tasks: List<PhoneTask>, covered: Boolean, choices: RhythmChoices): PhoneDay {
    val date = Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    val open = tasks.filterNot { it.done }.map { it.dayTask() }.sortedWith(compareBy({ it.due == null }, { it.due }))
    val busy = events.filter { it.busy && it.end > now }.sortedBy { it.start }
    val commitment = busy.firstOrNull { !it.allDay }
    val due = open.filter { it.due != null && it.due <= date }
    val candidates = open.filter { task -> (task.due == null || task.due <= date.plusDays(7)) && task.id !in choices.dismissed && task.id !in choices.untimed && choices.saved.none { it.id == task.id } }
    val first = candidates.firstOrNull()
    fun result(step: DayStep? = null) = PhoneDay(commitment, due, first, step)
    if (!covered || first == null) return result()
    val blocks = choices.saved.mapNotNull { slot -> open.find { it.id == slot.id }?.let { AgendaEvent(slot.id, it.title, slot.start, slot.end) } }
    val (start, end, boundary) = firstPhoneSlot(now, zone, busy + blocks) ?: return result()
    val priority = when {
        first.due == null -> "This is your next undated task."
        first.due < date -> "This task is overdue."
        first.due == date -> "This task is due today."
        else -> "This task is due ${first.due}."
    }
    return result(DayStep(first, start, end, "$priority Your phone calendar has 15 minutes open before $boundary."))
}

private val prepWords = Regex("[\\p{L}\\p{N}]+")
private val common = setOf("with", "the", "and", "for", "team", "weekly", "meeting", "meet", "calls", "call", "sync", "check", "review", "standup", "daily", "monthly", "session", "workshop", "notes", "agenda", "class", "project")
private fun keywords(text: String) = prepWords.findAll(text.lowercase()).map { it.value }.filter { it.length > 2 && it !in common }.toSet()
internal fun meetingMatch(event: String, text: String) = keywords(event).intersect(keywords(text)).size

internal data class MeetingExcerpt(val note: PhoneNote, val passage: Passage)

internal fun meetingPassages(event: String, notes: List<PhoneNote>): List<MeetingExcerpt> = notes.mapNotNull { note ->
    val titleScore = meetingMatch(event, note.title.substringAfterLast('/').substringBeforeLast('.'))
    val lines = note.body.lineSequence().mapIndexedNotNull { i, line ->
        val quote = line.trim()
        if (quote.isEmpty() || quote.startsWith('#') || quote == "---") null else meetingMatch(event, quote) to Passage(note.title, i + 1, quote)
    }
    val best = lines.maxByOrNull { it.first } ?: return@mapNotNull null
    val score = titleScore * 2 + best.first
    if (score == 0) null else score to MeetingExcerpt(note, best.second)
}.sortedByDescending { it.first }.take(3).map { it.second }
