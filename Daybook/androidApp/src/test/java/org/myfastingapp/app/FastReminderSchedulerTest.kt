package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.notify.NudgeKind
import org.myfastingapp.app.notify.PlannedNudge
import org.myfastingapp.app.notify.planNudges
import java.time.DayOfWeek.FRIDAY
import java.time.DayOfWeek.MONDAY
import java.time.DayOfWeek.SATURDAY
import java.time.DayOfWeek.THURSDAY
import java.time.DayOfWeek.TUESDAY
import java.time.DayOfWeek.WEDNESDAY
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId

/** Sep 28 2026 is a Monday; times are Los Angeles unless they end in Z. */
class FastReminderSchedulerTest {
    @Test
    fun noEveningNudgesUntilTheScheduleIsSavedButGoalReachedFollowsItsSwitch() {
        assertEquals(emptyList<PlannedNudge>(), plan(la("2026-09-28T12:00"), FastingSchedule()))
        assertEquals(listOf(goal(la("2026-09-29T04:00"))), plan(la("2026-09-28T12:00"), FastingSchedule(), fast(la("2026-09-28T12:00"), 16)))
        assertEquals(
            emptyList<PlannedNudge>(),
            plan(la("2026-09-28T12:00"), FastingSchedule(goalNudge = false), fast(la("2026-09-28T12:00"), 16)),
        )
    }

    @Test
    fun idleGetsTonightsTwoNudges() {
        assertEquals(tonight("2026-09-28"), plan(la("2026-09-28T12:00")))
    }

    @Test
    fun startAlreadyPassedMovesToTomorrow() {
        assertEquals(tonight("2026-09-29"), plan(la("2026-09-28T21:00")))
    }

    @Test
    fun betweenTheTwoNudgesTheSoonerComesFirst() {
        assertEquals(
            listOf(begin("2026-09-28T20:00", "2026-09-28"), lastMeal("2026-09-29T19:30", "2026-09-29")),
            plan(la("2026-09-28T19:45")),
        )
    }

    @Test
    fun aTriggerAtNowCountsAsFired() {
        assertEquals(tonight("2026-09-29"), plan(la("2026-09-28T20:00")))
        assertEquals(
            listOf(begin("2026-09-28T20:00", "2026-09-28"), lastMeal("2026-09-29T19:30", "2026-09-29")),
            plan(la("2026-09-28T19:30")),
        )
    }

    @Test
    fun atFireTimeTheNudgeIsStillDueUnlessAFastStarted() {
        val firedAt = la("2026-09-28T20:00")
        assertTrue(begin("2026-09-28T20:00", "2026-09-28") in plan(firedAt - 1))
        assertTrue(plan(firedAt - 1, active = fast(la("2026-09-28T19:50"), 16)).none { it.kind == NudgeKind.BEGIN })
    }

    @Test
    fun fastRunningAtStartTimeOnlyGetsItsGoal() {
        val running = fast(la("2026-09-28T12:00"), 16)
        assertEquals(listOf(goal(la("2026-09-29T04:00"))), plan(la("2026-09-28T19:00"), active = running))
        assertEquals(emptyList<PlannedNudge>(), plan(la("2026-09-28T19:00"), S.copy(goalNudge = false), running))
    }

    @Test
    fun goalAfterMidnight() {
        assertEquals(
            listOf(goal(Instant.parse("2026-09-29T10:00:00Z").toEpochMilli())),
            plan(la("2026-09-28T20:30"), active = fast(la("2026-09-28T14:00"), 13)),
        )
    }

    @Test
    fun daysDontBlockTheGoal() {
        assertEquals(
            listOf(goal(la("2026-09-29T12:00"))),
            plan(la("2026-09-28T21:00"), S.copy(days = setOf(SATURDAY)), fast(la("2026-09-28T20:00"), 16)),
        )
    }

    @Test
    fun goalAlreadyPassedIsNotPlanned() {
        assertEquals(emptyList<PlannedNudge>(), plan(la("2026-09-28T17:00"), active = fast(la("2026-09-28T00:00"), 16)))
    }

    @Test
    fun planChangedMidFastMovesTheGoal() {
        val running = fast(la("2026-09-28T20:00"), 16)
        assertEquals(listOf(goal(la("2026-09-29T12:00"))), plan(la("2026-09-28T20:30"), active = running))
        assertEquals(listOf(goal(la("2026-09-29T14:00"))), plan(la("2026-09-28T23:00"), active = running.copy(targetSeconds = 18 * 3_600L)))
        assertEquals(emptyList<PlannedNudge>(), plan(la("2026-09-29T10:00"), active = running.copy(targetSeconds = 13 * 3_600L)))
    }

    @Test
    fun notTonightSkipsToTomorrow() {
        val skip = LocalDate.parse("2026-09-28")
        assertEquals(tonight("2026-09-29"), plan(la("2026-09-28T20:05"), skip = skip))
        assertEquals(tonight("2026-09-29"), plan(la("2026-09-28T12:00"), skip = skip))
    }

    @Test
    fun notTonightYesterdayDoesNothingToday() {
        assertEquals(tonight("2026-09-28"), plan(la("2026-09-28T12:00"), skip = LocalDate.parse("2026-09-27")))
    }

    @Test
    fun notTonightTappedAfterMidnightKeepsTheNextEvening() {
        assertEquals(
            listOf(lastMeal("2026-09-29T23:00", "2026-09-29"), begin("2026-09-29T23:30", "2026-09-29")),
            plan(la("2026-09-29T00:05"), S.copy(startMinuteOfDay = 23 * 60 + 30), skip = LocalDate.parse("2026-09-28")),
        )
    }

    @Test
    fun daysOffAreSkipped() {
        val weekdays = S.copy(days = setOf(MONDAY, TUESDAY, WEDNESDAY, THURSDAY, FRIDAY))
        assertEquals(tonight("2026-10-05"), plan(la("2026-10-02T21:00"), weekdays))
    }

    @Test
    fun noDaysMeansNoNudges() {
        assertEquals(emptyList<PlannedNudge>(), plan(la("2026-09-28T12:00"), S.copy(days = emptySet())))
    }

    @Test
    fun oneDayAWeekFindsNextWeek() {
        assertEquals(tonight("2026-10-05"), plan(la("2026-09-28T21:00"), S.copy(days = setOf(MONDAY))))
    }

    @Test
    fun eachSwitchTurnsOffOnlyItsNudge() {
        assertEquals(listOf(begin("2026-09-28T20:00", "2026-09-28")), plan(la("2026-09-28T12:00"), S.copy(lastMealNudge = false)))
        assertEquals(listOf(lastMeal("2026-09-28T19:30", "2026-09-28")), plan(la("2026-09-28T12:00"), S.copy(beginNudge = false)))
    }

    @Test
    fun startAfterMidnightBelongsToItsOwnDay() {
        assertEquals(
            listOf(lastMeal("2026-09-29T00:00", "2026-09-29"), begin("2026-09-29T00:30", "2026-09-29")),
            plan(la("2026-09-28T22:00"), S.copy(startMinuteOfDay = 30, days = setOf(TUESDAY))),
        )
    }

    @Test
    fun lastMealBeforeMidnightBelongsToTheNextDaysStart() {
        val tenPast = S.copy(startMinuteOfDay = 10)
        assertEquals(
            listOf(lastMeal("2026-09-28T23:40", "2026-09-29"), begin("2026-09-29T00:10", "2026-09-29")),
            plan(la("2026-09-28T12:00"), tenPast.copy(days = setOf(TUESDAY))),
        )
        assertEquals(
            listOf(lastMeal("2026-10-04T23:40", "2026-10-05"), begin("2026-10-05T00:10", "2026-10-05")),
            plan(la("2026-09-28T12:00"), tenPast.copy(days = setOf(MONDAY))),
        )
    }

    @Test
    fun springForward() {
        assertEquals(
            listOf(PlannedNudge(NudgeKind.LAST_MEAL, utc("2026-03-09T02:30"), date("2026-03-08")), PlannedNudge(NudgeKind.BEGIN, utc("2026-03-09T03:00"), date("2026-03-08"))),
            plan(la("2026-03-07T20:05")),
        )
    }

    @Test
    fun startInsideTheSpringForwardGapMovesAnHourLater() {
        assertEquals(
            listOf(PlannedNudge(NudgeKind.LAST_MEAL, utc("2026-03-08T10:00"), date("2026-03-08")), PlannedNudge(NudgeKind.BEGIN, utc("2026-03-08T10:30"), date("2026-03-08"))),
            plan(la("2026-03-07T12:00"), S.copy(startMinuteOfDay = 2 * 60 + 30)),
        )
    }

    @Test
    fun startInsideTheFallBackOverlapFiresOnce() {
        val halfPastOne = S.copy(startMinuteOfDay = 60 + 30)
        assertEquals(
            listOf(PlannedNudge(NudgeKind.LAST_MEAL, utc("2026-11-01T08:00"), date("2026-11-01")), PlannedNudge(NudgeKind.BEGIN, utc("2026-11-01T08:30"), date("2026-11-01"))),
            plan(la("2026-10-31T12:00"), halfPastOne),
        )
        assertEquals(
            listOf(PlannedNudge(NudgeKind.LAST_MEAL, utc("2026-11-02T09:00"), date("2026-11-02")), PlannedNudge(NudgeKind.BEGIN, utc("2026-11-02T09:30"), date("2026-11-02"))),
            plan(utc("2026-11-01T08:31"), halfPastOne),
        )
    }

    @Test
    fun fallBackDayIsTwentyFiveHoursLong() {
        assertEquals(PlannedNudge(NudgeKind.BEGIN, utc("2026-11-02T04:00"), date("2026-11-01")), plan(la("2026-10-31T20:05")).single { it.kind == NudgeKind.BEGIN })
    }

    @Test
    fun goalIsElapsedTimeAcrossDst() {
        assertEquals(listOf(goal(utc("2026-03-08T20:00"))), plan(la("2026-03-07T21:00"), active = fast(la("2026-03-07T20:00"), 16)))
        assertEquals(listOf(goal(utc("2026-11-01T19:00"))), plan(la("2026-10-31T21:00"), active = fast(la("2026-10-31T20:00"), 16)))
    }

    @Test
    fun scheduleEditedAfterTimeToBeginFiredWaitsForTomorrow() {
        assertEquals(
            listOf(lastMeal("2026-09-29T20:30", "2026-09-29"), begin("2026-09-29T21:00", "2026-09-29")),
            plan(la("2026-09-28T20:05"), S.copy(startMinuteOfDay = 21 * 60), skip = LocalDate.parse("2026-09-28")),
        )
    }

    @Test
    fun scheduleEditedAfterLastMealSoonFired() {
        val now = la("2026-09-28T19:35")
        assertEquals(
            listOf(begin("2026-09-28T19:50", "2026-09-28"), lastMeal("2026-09-29T19:20", "2026-09-29")),
            plan(now, S.copy(startMinuteOfDay = 19 * 60 + 50)),
        )
        // The one repeat allowed: moved later, Last meal soon comes again tonight, replacing the first in the same slot.
        assertEquals(
            listOf(lastMeal("2026-09-28T19:45", "2026-09-28"), begin("2026-09-28T20:15", "2026-09-28")),
            plan(now, S.copy(startMinuteOfDay = 20 * 60 + 15)),
        )
    }

    @Test
    fun discardedFastBringsTonightsNudgesBack() {
        assertEquals(tonight("2026-09-28"), plan(la("2026-09-28T19:10")))
        // Started from Time to begin, which already skipped tonight.
        assertEquals(tonight("2026-09-29"), plan(la("2026-09-28T21:00"), skip = LocalDate.parse("2026-09-28")))
    }

    @Test
    fun timeZoneChangeMovesStartsButNotTheGoal() {
        val now = utc("2026-09-28T01:00")
        assertEquals(
            listOf(PlannedNudge(NudgeKind.LAST_MEAL, utc("2026-09-28T02:30"), date("2026-09-27")), PlannedNudge(NudgeKind.BEGIN, utc("2026-09-28T03:00"), date("2026-09-27"))),
            plan(now),
        )
        assertEquals(
            listOf(PlannedNudge(NudgeKind.LAST_MEAL, utc("2026-09-28T23:30"), date("2026-09-28")), PlannedNudge(NudgeKind.BEGIN, utc("2026-09-29T00:00"), date("2026-09-28"))),
            plan(now, zone = NEW_YORK),
        )
        val running = fast(utc("2026-09-27T20:00"), 16)
        assertEquals(plan(now, active = running), plan(now, active = running, zone = NEW_YORK))
        assertEquals(listOf(goal(utc("2026-09-28T12:00"))), plan(now, active = running))
    }

    private fun plan(
        now: Long,
        schedule: FastingSchedule = S,
        active: FastSession? = null,
        skip: LocalDate? = null,
        zone: ZoneId = LA,
    ) = planNudges(now, zone, schedule, active, skip)

    /** Last meal soon at 7:30 PM and Time to begin at 8:00 PM on [day]. */
    private fun tonight(day: String) = listOf(lastMeal("${day}T19:30", day), begin("${day}T20:00", day))

    private fun lastMeal(at: String, forDate: String) = PlannedNudge(NudgeKind.LAST_MEAL, la(at), date(forDate))
    private fun begin(at: String, forDate: String) = PlannedNudge(NudgeKind.BEGIN, la(at), date(forDate))
    private fun goal(at: Long) = PlannedNudge(NudgeKind.GOAL, at)

    private fun fast(start: Long, hours: Int) = FastSession(
        id = 1L,
        planId = "custom",
        planName = "Custom",
        targetSeconds = hours * 3_600L,
        startEpochMillis = start,
        endEpochMillis = null,
        createdEpochMillis = start,
        updatedEpochMillis = start,
    )

    private fun la(local: String) = LocalDateTime.parse(local).atZone(LA).toInstant().toEpochMilli()
    private fun utc(at: String) = Instant.parse("$at:00Z").toEpochMilli()
    private fun date(value: String) = LocalDate.parse(value)

    private companion object {
        val LA: ZoneId = ZoneId.of("America/Los_Angeles")
        val NEW_YORK: ZoneId = ZoneId.of("America/New_York")
        val S = FastingSchedule(isSet = true)
    }
}
