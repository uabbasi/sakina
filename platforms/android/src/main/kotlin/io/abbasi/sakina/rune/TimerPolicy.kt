package io.abbasi.sakina.rune

import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId

internal const val MINUTE = 60_000L
internal const val LEAD = 30 * MINUTE
internal const val WINDOW = 10 * MINUTE

internal enum class Kind { LAST_MEAL, BEGIN, GOAL }
internal data class Nudge(val kind: Kind, val at: Long, val date: LocalDate? = null)
internal data class Fast(val start: Long, val seconds: Long, val phase: String) {
    init {
        require(start > 0 && seconds in 1800..604800)
    }
    val end = Math.addExact(start, seconds * 1_000)
    fun nextTick(now: Long) = end + (Math.floorDiv(now - end, MINUTE) + 1) * MINUTE
    fun title(now: Long) = if (now >= end) "Goal reached · " + duration(seconds / 60)
        else duration((end - now + MINUTE - 1) / MINUTE)
    fun detail(now: Long, plan: String) = if (now >= end)
        duration((now - end) / MINUTE) + " past goal · " + phase else "Left in your $plan · $phase"

    private fun duration(minutes: Long) = when {
        minutes < 60 -> "${minutes}m"
        minutes % 60 == 0L -> "${minutes / 60}h"
        else -> "${minutes / 60}h ${minutes % 60}m"
    }
}

internal data class Snapshot(
    val plan: String = "16:8",
    val active: Fast? = null,
    val minute: Int = 1200,
    val days: Set<DayOfWeek> = emptySet(),
    val scheduled: Boolean = false,
    val lastMeal: Boolean = true,
    val begin: Boolean = true,
    val goal: Boolean = true,
    val skip: LocalDate? = null,
    val moodEnabled: Boolean = false,
    val moodLevel: Int? = null,
    val moodMinute: Int? = null,
) {
    fun nudges(now: Long, zone: ZoneId): List<Nudge> {
        if (active != null) return if (goal && active.end > now)
            listOf(Nudge(Kind.GOAL, active.end)) else emptyList()
        if (!scheduled || minute !in 0..1439) return emptyList()
        val today = Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
        val time = LocalTime.of(minute / 60, minute % 60)
        val starts = (0L..7L).map(today::plusDays)
            .filter { it.dayOfWeek in days && it != skip }
            .map { it to it.atTime(time).atZone(zone).toInstant().toEpochMilli() }
        return buildList {
            if (lastMeal) starts.firstOrNull { it.second - LEAD > now }?.let {
                add(Nudge(Kind.LAST_MEAL, it.second - LEAD, it.first))
            }
            if (begin) starts.firstOrNull { it.second > now }?.let {
                add(Nudge(Kind.BEGIN, it.second, it.first))
            }
        }.sortedBy { it.at }
    }

    fun due(kind: Kind, at: Long, zone: ZoneId, now: Long): Boolean =
        at > 0 && now >= at && (kind != Kind.LAST_MEAL || now - at < LEAD) &&
            nudges(at - 1, zone).any { it.at == at && it.kind == kind }
}
