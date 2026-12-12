package org.myfastingapp.app.data

import java.net.URI
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.serialization.Serializable

@Serializable
internal data class CanvasSource(val courseId: Long, val courseName: String, val assignmentId: Long) {
    fun assignmentUrl(feedUrl: String): String? {
        if (courseId <= 0 || assignmentId <= 0) return null
        val host = calendarAddress("Canvas", feedUrl)?.let { URI(it).host } ?: return null
        return "https://$host/courses/$courseId/assignments/$assignmentId"
    }
}

private val calendarEscape = Regex("""\\([,;\\nN])""")
internal fun unescapeCalendarText(text: String) = calendarEscape.replace(text) {
    val value = it.groupValues[1]
    if (value.equals("n", true)) " " else value
}

private fun canvasLabel(value: String) = value.trim().replace(Regex("\\s+"), " ")
    .takeIf { it.isNotEmpty() && it.toByteArray().size <= 500 && it.none(Char::isISOControl) }

internal fun canvasAssignment(host: String, uid: String, summary: String, rawUrl: String, dateProperty: String,
                             stamp: String, at: Long, allDay: Boolean): FeedEvent? {
    if (allDay && dateProperty != "DTSTART;VALUE=DATE") return null
    if (!allDay && dateProperty != "DTSTART;TZID=UTC" && !(dateProperty == "DTSTART" && stamp.endsWith('Z'))) return null
    if (rawUrl.toByteArray().size > 2048) return null
    val uri = runCatching { URI(unescapeCalendarText(rawUrl)) }.getOrNull() ?: return null
    if (!uri.scheme.equals("https", true) || !uri.host.equals(host, true) || uri.rawUserInfo != null ||
        uri.port !in listOf(-1, 443) || uri.rawPath != "/calendar") return null
    val query = uri.rawQuery?.split('&') ?: return null
    if (query.size != 3 || query.none { it.matches(Regex("month=(0[1-9]|1[0-2])")) } ||
        query.none { it.matches(Regex("year=[0-9]{4}")) }) return null
    val courseId = query.firstNotNullOfOrNull { Regex("include_contexts=course_([1-9][0-9]*)").matchEntire(it)?.groupValues?.get(1)?.toLongOrNull() } ?: return null
    val assignmentId = Regex("assignment_([1-9][0-9]*)").matchEntire(uri.rawFragment.orEmpty())?.groupValues?.get(1)?.toLongOrNull() ?: return null
    val identity = Regex("event-(assignment|sub-assignment|assignment-override)-([1-9][0-9]*)").matchEntire(uid) ?: return null
    val itemId = identity.groupValues[2].toLongOrNull() ?: return null
    if (identity.groupValues[1] == "assignment" && itemId != assignmentId) return null
    val split = summary.lastIndexOf(" [")
    if (split < 1 || !summary.endsWith(']')) return null
    val title = canvasLabel(summary.substring(0, split)) ?: return null
    val courseName = canvasLabel(summary.substring(split + 2, summary.lastIndex)) ?: return null
    return FeedEvent(uid, title, at, allDay, CanvasSource(courseId, courseName, assignmentId))
}

internal fun mergeCanvasOverrides(events: Collection<FeedEvent>): List<FeedEvent> {
    val assignments = linkedMapOf<Pair<Long, Long>, FeedEvent>()
    val plain = mutableListOf<FeedEvent>()
    for (event in events) {
        val source = event.canvas
        if (source == null) { plain.add(event); continue }
        val id = if (event.id.startsWith("event-sub-assignment-")) event.id.substringAfterLast('-').toLong() else source.assignmentId
        val key = source.courseId to id
        if (key !in assignments || event.id.startsWith("event-assignment-override-")) assignments[key] = event
    }
    return plain + assignments.values
}

internal fun FeedEvent.dueDate(zone: ZoneId): LocalDate {
    // Earlier caches only stored the instant. A refresh supplies the original Canvas calendar date.
    if (allDay && calendarDate != null) runCatching { LocalDate.parse(calendarDate) }.getOrNull()?.let { return it }
    return Instant.ofEpochMilli(at).atZone(zone).toLocalDate()
}

private fun FeedEvent.deadline(zone: ZoneId): Long {
    if (!allDay) return at
    return dueDate(zone).plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()
}

internal fun CalendarFeed.upcomingCanvas(now: Long, zone: ZoneId): List<FeedEvent> = events.filter {
    (selectedCourse == null || it.canvas?.courseId == selectedCourse) && (if (it.allDay) it.deadline(zone) > now else it.at >= now)
}.sortedWith(compareBy({ it.deadline(zone) }, { it.id }))

internal data class CanvasStudyStep(val assignment: FeedEvent, val slot: PhoneTimeSlot?, val outsideWeek: Boolean = false)

internal fun canvasStudy(feed: CalendarFeed, now: Long, zone: ZoneId, events: List<AgendaEvent>,
                         covered: Boolean, saved: List<DayBlock>): CanvasStudyStep? {
    val course = feed.selectedCourse ?: return null
    val assignments = feed.upcomingCanvas(now, zone).filter { it.canvas?.courseId == course }
    val next = assignments.firstOrNull() ?: return null
    val lastStudyDay = Instant.ofEpochMilli(now).atZone(zone).toLocalDate().plusDays(7)
    val thisWeek = assignments.filter { it.dueDate(zone) <= lastStudyDay }
    if (thisWeek.isEmpty()) return CanvasStudyStep(next, null, outsideWeek = true)
    if (covered) {
        val commitments = events + saved.map { AgendaEvent(it.id, "a saved day-plan block", it.start, it.end) }
        val slot = firstPhoneSlot(now, zone, commitments)
        if (slot != null) thisWeek.firstOrNull { it.deadline(zone) >= slot.end }?.let { return CanvasStudyStep(it, slot) }
    }
    return CanvasStudyStep(next, null)
}
