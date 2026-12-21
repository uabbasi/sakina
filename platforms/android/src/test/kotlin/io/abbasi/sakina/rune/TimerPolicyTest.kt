package io.abbasi.sakina.rune

import java.time.*
import org.junit.Assert.*
import org.junit.Test

class TimerPolicyTest {
    private val zone = ZoneId.of("America/New_York")
    private fun time(local: String) = LocalDateTime.parse(local).atZone(zone).toInstant().toEpochMilli()
    private val now = time("2026-03-07T22:00")
    private val base = Snapshot(scheduled = true, minute = 15, days = setOf(DayOfWeek.SUNDAY))

    @Test fun eveningLeadCanBelongToTomorrowAndSkipUsesTheStartDay() {
        val alarms = base.nudges(now, zone)
        assertEquals(listOf(time("2026-03-07T23:45"), time("2026-03-08T00:15")), alarms.map { it.at })
        assertEquals(alarms.first().date, alarms.last().date)
        assertTrue(base.copy(skip = LocalDate.parse("2026-03-08")).nudges(now, zone).isEmpty())
        assertTrue(base.copy(scheduled = false).nudges(now, zone).isEmpty())
    }

    @Test fun daylightSavingGapKeepsAndroidWallClockPolicy() {
        val late = base.copy(minute = 150, lastMeal = false)
        assertEquals(time("2026-03-08T03:30"), late.nudges(now, zone).single().at)
    }

    @Test fun staleNudgesNeverPost() {
        val (meal, begin) = base.nudges(now, zone)
        assertFalse(base.due(meal.kind, meal.at, zone, begin.at))
        assertTrue(base.due(begin.kind, begin.at, zone, begin.at))
        assertFalse(base.copy(begin = false).due(begin.kind, begin.at, zone, begin.at))
        val fast = base.copy(active = Fast(now, 3600, "Food energy"))
        assertFalse(fast.due(begin.kind, begin.at, zone, begin.at))
        assertEquals(Nudge(Kind.GOAL, now + 3600000), fast.nudges(now, zone).single())
        assertTrue(fast.copy(goal = false).nudges(now, zone).isEmpty())
    }

    @Test fun timerRoundsToTheGoalAndCrossesItOnce() {
        val fast = Fast(now, 3600, "Food energy")
        assertEquals("1h", fast.title(now + 1))
        assertEquals("1m", fast.title(fast.end - 1))
        assertEquals("Goal reached · 1h", fast.title(fast.end))
        assertEquals(fast.end, fast.nextTick(fast.end - 1))
        assertEquals(fast.end + 60_000, fast.nextTick(fast.end))
    }
}
