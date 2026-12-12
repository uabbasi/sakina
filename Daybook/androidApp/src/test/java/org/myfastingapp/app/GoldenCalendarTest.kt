package org.myfastingapp.app

import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.StatsCalculator
import org.myfastingapp.app.ui.FastTrendBucket
import org.myfastingapp.app.ui.TrendPeriod
import org.myfastingapp.app.ui.completedInPeriod
import org.myfastingapp.app.ui.fastTrendBuckets
import org.myfastingapp.app.ui.groupByWeek
import org.myfastingapp.app.ui.trendMillisRange
import org.myfastingapp.app.ui.trendRangeLabel
import org.myfastingapp.app.ui.trendXAxisLabels
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Golden values for SPEC.md §2.8, §7.1 and §8, captured from Daybook 1.3.2 on Tue Nov 3 2026, around the US
 * fall-back on Sun Nov 1 2026. Local dates come from the zone passed in: nothing stores a zone (SPEC "How to read it").
 */
class GoldenCalendarTest {
    private val la = ZoneId.of("America/Los_Angeles")
    private val ny = ZoneId.of("America/New_York")
    private val today = LocalDate.of(2026, 11, 3)

    private fun ms(utc: String) = Instant.parse(utc).toEpochMilli()

    private fun fast(id: Long, planId: String, planName: String, targetSeconds: Long, startUtc: String, endUtc: String?) =
        FastSession(id, planId, planName, targetSeconds, ms(startUtc), endUtc?.let(::ms), ms(startUtc), ms(endUtc ?: startUtc))

    // Crosses midnight and the fall-back: Sat Oct 31 8:00 PM PDT to Sun Nov 1 12:00 PM PST, 17 real hours.
    private val overFallBack = fast(1, "16_8", "16:8", 57_600, "2026-11-01T03:00:00Z", "2026-11-01T20:00:00Z")

    // Started in New York Mon Nov 2 1:30 AM EST (Sun 10:30 PM in LA), ended in LA Mon Nov 2 10:00 PM PST
    // (Tue 1:00 AM in NY). 23.5 h on a 24h plan, so short of its goal.
    private val newYorkToLa = fast(2, "24h", "24h", 86_400, "2026-11-02T06:30:00Z", "2026-11-03T06:00:00Z")

    // Wed Oct 21 8:00 PM PDT to Thu Oct 22 10:00 AM PDT, 14 h on 16:8.
    private val october = fast(3, "16_8", "16:8", 57_600, "2026-10-22T03:00:00Z", "2026-10-22T17:00:00Z")

    // Tue Dec 30 2025 8:00 PM PST to Wed Dec 31 8:00 PM PST, 24 h on 24h: a week whose Monday is in another year.
    private val lastYear = fast(4, "24h", "24h", 86_400, "2025-12-31T04:00:00Z", "2026-01-01T04:00:00Z")

    // Running since Tue Nov 3 8:00 PM PST (11:00 PM EST).
    private val running = fast(5, "16_8", "16:8", 57_600, "2026-11-04T04:00:00Z", null)

    private val fasts = listOf(overFallBack, newYorkToLa, october, lastYear, running)

    private fun weeks(zone: ZoneId) = groupByWeek(fasts, zone, today).map { (monday, label, rows) -> Triple(monday.toString(), label, rows.map { it.id }) }

    @Test
    fun logGroupsByStartWeekInLosAngeles() {
        // The New York fast started on Sunday by LA's clock, so it sits in the week of the fall-back (SPEC §7.1 quirk).
        assertEquals(
            listOf(
                Triple("2026-11-02", "THIS WEEK", listOf(5L)),
                Triple("2026-10-26", "LAST WEEK", listOf(2L, 1L)),
                Triple("2026-10-19", "OCT 19 – 25", listOf(3L)),
                Triple("2025-12-29", "DEC 29 – JAN 4, 2025", listOf(4L)),
            ),
            weeks(la),
        )
    }

    @Test
    fun logGroupsByStartWeekInNewYork() {
        assertEquals(
            listOf(
                Triple("2026-11-02", "THIS WEEK", listOf(5L, 2L)),
                Triple("2026-10-26", "LAST WEEK", listOf(1L)),
                Triple("2026-10-19", "OCT 19 – 25", listOf(3L)),
                Triple("2025-12-29", "DEC 29 – JAN 4, 2025", listOf(4L)),
            ),
            weeks(ny),
        )
    }

    private fun empty(label: String) = FastTrendBucket(label, 0.0, false)

    @Test
    fun weekBarsAreThisCalendarWeekWithEachFastOnItsStartDay() {
        // Mon Nov 2 to Sun Nov 8. In LA the New York fast started Sunday night, last week; in New York, on Monday.
        val days = listOf("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
        assertEquals(days.map(::empty), fastTrendBuckets(fasts, TrendPeriod.Week, la, today))
        assertEquals(
            listOf(FastTrendBucket("Mon", 23.5, false)) + days.drop(1).map(::empty),
            fastTrendBuckets(fasts, TrendPeriod.Week, ny, today),
        )
    }

    @Test
    fun monthBarsAreFiveMondayWeeksOfAverageFasts() {
        // LA: Sat Oct 31 (17 h on 16:8) and Sun Nov 1 (23.5 h on 24h) share the week of Oct 26, so its bar is their
        // average, 20.25 h, against their average target, 20 h: met.
        assertEquals(
            listOf(
                empty("Oct 5"),
                empty("Oct 12"),
                FastTrendBucket("Oct 19", 14.0, false),
                FastTrendBucket("Oct 26", 20.25, true),
                empty("Nov 2"),
            ),
            fastTrendBuckets(fasts, TrendPeriod.Month, la, today),
        )
        assertEquals(
            listOf(
                empty("Oct 5"),
                empty("Oct 12"),
                FastTrendBucket("Oct 19", 14.0, false),
                FastTrendBucket("Oct 26", 17.0, true),
                FastTrendBucket("Nov 2", 23.5, false),
            ),
            fastTrendBuckets(fasts, TrendPeriod.Month, ny, today),
        )

        // The Month range is the five weeks its bars show, so a fast in the first bar is in the average too.
        val sunday = LocalDate.of(2026, 11, 8)
        val beforeRange = fast(6, "16_8", "16:8", 57_600, "2026-10-07T03:00:00Z", "2026-10-07T19:00:00Z")
        assertEquals("Oct 5 – Nov 8", trendRangeLabel(TrendPeriod.Month, la, sunday))
        assertEquals(FastTrendBucket("Oct 5", 16.0, true), fastTrendBuckets(fasts + beforeRange, TrendPeriod.Month, la, sunday).first())
        assertEquals(listOf(1L, 2L, 3L, 6L), (fasts + beforeRange).completedInPeriod(TrendPeriod.Month, la, sunday).map { it.id })
    }

    @Test
    fun yearBarsAreTwelveMonthsOfAverageFastsLabeledAtFive() {
        // October: 14 h and 17 h on 16:8, 15.5 h on average, short. November: the 23.5 h on 24h.
        val expected = listOf(
            FastTrendBucket("Dec", 24.0, true),
            empty(""), empty(""), empty("Mar"), empty(""), empty(""), empty("Jun"), empty(""), empty(""), empty("Sep"),
            FastTrendBucket("", 15.5, false),
            FastTrendBucket("Nov", 23.5, false),
        )
        assertEquals(expected, fastTrendBuckets(fasts, TrendPeriod.Year, la, today))
        assertEquals(expected, fastTrendBuckets(fasts, TrendPeriod.Year, ny, today))
    }

    @Test
    fun completedInPeriodUsesStartDatesAndSkipsTheRunningFast() {
        assertEquals(emptyList(), fasts.completedInPeriod(TrendPeriod.Week, la, today).map { it.id })
        assertEquals(listOf(2L), fasts.completedInPeriod(TrendPeriod.Week, ny, today).map { it.id })
        for (zone in listOf(la, ny)) {
            assertEquals(listOf(1L, 2L, 3L), fasts.completedInPeriod(TrendPeriod.Month, zone, today).map { it.id })
            assertEquals(listOf(1L, 2L, 3L, 4L), fasts.completedInPeriod(TrendPeriod.Year, zone, today).map { it.id })
        }
    }

    @Test
    fun rangeLabelsAndAxisLabels() {
        assertEquals("Nov 2 – Nov 8", trendRangeLabel(TrendPeriod.Week, la, today))
        assertEquals("Oct 5 – Nov 8", trendRangeLabel(TrendPeriod.Month, la, today))
        assertEquals("Dec 2025 – Nov 2026", trendRangeLabel(TrendPeriod.Year, la, today))
        assertEquals(listOf("Nov 2", "Nov 5", "Nov 8"), trendXAxisLabels(TrendPeriod.Week, la, today))
        assertEquals(listOf("Oct 5", "Oct 22", "Nov 8"), trendXAxisLabels(TrendPeriod.Month, la, today))
        assertEquals(listOf("Dec", "May", "Nov"), trendXAxisLabels(TrendPeriod.Year, la, today))
    }

    @Test
    fun rangesRunFromLocalMidnightToTheEndOfTheirLastDay() {
        fun range(period: TrendPeriod, zone: ZoneId) =
            trendMillisRange(period, zone, today).let { (from, to) -> "${Instant.ofEpochMilli(from)} ${Instant.ofEpochMilli(to)}" }
        // Week and Month end on this Sunday; Month starts in PDT and ends in PST; Year ends today.
        assertEquals("2026-11-02T08:00:00Z 2026-11-09T07:59:59.999Z", range(TrendPeriod.Week, la))
        assertEquals("2026-10-05T07:00:00Z 2026-11-09T07:59:59.999Z", range(TrendPeriod.Month, la))
        assertEquals("2025-12-01T08:00:00Z 2026-11-04T07:59:59.999Z", range(TrendPeriod.Year, la))
        assertEquals("2026-11-02T05:00:00Z 2026-11-09T04:59:59.999Z", range(TrendPeriod.Week, ny))
    }

    @Test
    fun statsCountFinishedFastsAndTheStreakFollowsStartDates() {
        val inLa = StatsCalculator.calculate(fasts, la, today)
        assertEquals(4, inLa.completedCount)
        // (17 + 23.5 + 14 + 24) h / 4 = 19 h 37.5 m: shown as 19h 37m.
        assertEquals(70_650L, inLa.averageSeconds)
        assertEquals(1_177L, inLa.averageMinutes)
        // LA: fasts started Oct 31 and Nov 1, none on Nov 2 or today (the running one isn't finished): no streak.
        assertEquals(0, inLa.currentStreakDays)
        // New York: the second fast started on Nov 2, yesterday, and Nov 1 has none.
        assertEquals(1, StatsCalculator.calculate(fasts, ny, today).currentStreakDays)
    }
}
