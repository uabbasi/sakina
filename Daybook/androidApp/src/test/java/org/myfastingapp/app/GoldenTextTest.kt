package org.myfastingapp.app

import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.StatsCalculator
import org.myfastingapp.app.domain.TimerMath
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightTrendCalculator
import org.myfastingapp.app.domain.WeightUnit
import org.myfastingapp.app.notify.ongoingCard
import org.myfastingapp.app.ui.FastTrack
import org.myfastingapp.app.ui.clock
import org.myfastingapp.app.ui.clockAt
import org.myfastingapp.app.ui.endSummary
import org.myfastingapp.app.ui.formatFriendlyDateTime
import org.myfastingapp.app.ui.formatWeight
import org.myfastingapp.app.ui.formatWeightAxisValue
import org.myfastingapp.app.ui.hoursMinutes
import org.myfastingapp.app.ui.weightTrendSummary
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals

/** Golden text for SPEC.md §2.4, §2.7, §2.9, §4 and §10.2, captured from Daybook 1.3.2 in en-US. */
class GoldenTextTest {
    private val la = ZoneId.of("America/Los_Angeles")
    private val ny = ZoneId.of("America/New_York")
    private val hour = 3_600_000L
    private val minute = 60_000L
    private val goal16 = 16 * hour

    private fun ms(utc: String) = Instant.parse(utc).toEpochMilli()

    @Test
    fun hoursAndMinutesText() {
        assertEquals(listOf("0h", "0h 40m", "1h", "16h", "16h 30m", "168h"), listOf(0, 40, 60, 960, 990, 10_080).map(TimerMath::formatMinutes))
        assertEquals(listOf("0m", "40m", "59m", "1h", "2h 5m", "16h"), listOf(0, 40, 59, 60, 125, 960).map(::hoursMinutes))
    }

    @Test
    fun todayTimerRoundsMinutesLeftUpAndMinutesPastDown() {
        val now = ms("2026-11-01T20:00:00Z")
        fun line(elapsed: Long?) = FastTrack(now - (elapsed ?: 0L), elapsed, goal16, now).let { "${it.timerText} ${it.remainingText}" }
        assertEquals("16h planned", line(null))
        assertEquals("0m 16h to go", line(0L))
        assertEquals("12m 15h 48m to go", line(12 * minute))
        // 2:39:46 left reads 2h 40m.
        assertEquals("13h 20m 2h 40m to go", line(goal16 - (2 * hour + 39 * minute + 46_000L)))
        assertEquals("15h 59m 1m to go", line(goal16 - 1_000L))
        assertEquals("16h 0m past goal", line(goal16))
        assertEquals("16h 17m 17m past goal", line(goal16 + 17 * minute))
        assertEquals("17h 20m 1h 20m past goal", line(goal16 + 80 * minute + 59_999L))
        assertEquals("168h 152h past goal", line(168 * hour))
    }

    @Test
    fun endSummaries() {
        fun summary(elapsed: Long) = endSummary(elapsed, goal16).let { "${it.title} / ${it.body} / saved=${it.saved} met=${it.goalMet}" }
        assertEquals("Stopped. / Fasts under 10h aren't saved. / saved=false met=false", summary(30_000L))
        assertEquals("Stopped at 12m. / Fasts under 10h aren't saved. / saved=false met=false", summary(12 * minute))
        assertEquals("Ended at 12h. / That still counts. / saved=true met=false", summary(12 * hour))
        assertEquals("Fast complete · 16h / Break it gently when you're ready. / saved=true met=true", summary(goal16))
        assertEquals("Fast complete · 16h 47m / Break it gently when you're ready. / saved=true met=true", summary(16 * hour + 47 * minute))
    }

    @Test
    fun ongoingCardWords() {
        val start = ms("2026-11-01T03:00:00Z")
        val plan = FastSession(9, "16_8", "16:8", 57_600, start, null, start, start)
        val custom = FastSession(9, "custom", "Custom", 59_400, start, null, start, start)
        fun card(fast: FastSession, elapsed: Long) = ongoingCard(fast, start + elapsed).let { "${it.title} | ${it.text}" }
        assertEquals("16h | left in your 16:8 · Food energy", card(plan, 0L))
        assertEquals("15h 48m | left in your 16:8 · Food energy", card(plan, 12 * minute))
        assertEquals("4h | left in your 16:8 · Fat switch", card(plan, 12 * hour + 1))
        assertEquals("Goal reached · 16h | 0m past goal · Fat switch", card(plan, goal16))
        assertEquals("Goal reached · 16h | 17m past goal · Fat switch", card(plan, goal16 + 17 * minute))
        assertEquals("16h 30m | left in your 16h 30m fast · Food energy", card(custom, 30_000L))
        assertEquals("Goal reached · 16h 30m | 17m past goal · Fat switch", card(custom, 16 * hour + 47 * minute))
    }

    @Test
    fun clocksAcrossTheFallBackInLosAngeles() {
        fun all(utc: String) = ms(utc).let { "${clock(it, la)} | ${formatFriendlyDateTime(it, la, it)}" }
        assertEquals("12:05 AM | Nov 1, 12:05 AM", all("2026-11-01T07:05:00Z"))
        // 1:30 AM happens twice: first in PDT, then an hour later in PST. Nothing shows which.
        assertEquals("1:30 AM | Nov 1, 1:30 AM", all("2026-11-01T08:30:00Z"))
        assertEquals("1:30 AM | Nov 1, 1:30 AM", all("2026-11-01T09:30:00Z"))
        assertEquals("2:00 AM | Nov 1, 2:00 AM", all("2026-11-01T10:00:00Z"))
        assertEquals("12:00 PM | Nov 1, 12:00 PM", all("2026-11-01T20:00:00Z"))
        // ENDS for a 16:8 begun Sat 8:00 PM PDT: 16 real hours later is 11:00 AM PST, not noon.
        assertEquals("11:00 AM", clock(ms("2026-11-01T03:00:00Z") + goal16, la))
    }

    @Test
    fun clocksAcrossTheSpringForwardInLosAngeles() {
        fun all(utc: String) = ms(utc).let { "${clock(it, la)} | ${formatFriendlyDateTime(it, la, it)}" }
        assertEquals("1:59 AM | Mar 8, 1:59 AM", all("2026-03-08T09:59:00Z"))
        // One minute later the clock reads 3:00 AM; 2:xx AM never shows.
        assertEquals("3:00 AM | Mar 8, 3:00 AM", all("2026-03-08T10:00:00Z"))
        assertEquals("3:30 AM | Mar 8, 3:30 AM", all("2026-03-08T10:30:00Z"))
    }

    @Test
    fun theSameMomentReadsInTheZonePassed() {
        val t = ms("2026-11-01T09:30:00Z")
        assertEquals("4:30 AM | Nov 1, 4:30 AM", "${clock(t, ny)} | ${formatFriendlyDateTime(t, ny, t)}")
        // Another year than now's adds the year: Log reaches back to 2023.
        assertEquals("Nov 30, 2023, 9:58 PM", formatFriendlyDateTime(ms("2023-12-01T05:58:00Z"), la, t))
    }

    @Test
    fun clockForAMinuteOfTheDay() {
        assertEquals(listOf("12:00 AM", "12:05 AM", "12:00 PM", "8:00 PM", "11:59 PM"), listOf(0, 5, 720, 1200, 1439).map(::clockAt))
    }

    @Test
    fun weightsRoundHalfUpOnTheirShortestDecimalForm() {
        assertEquals("72.3 kg", formatWeight(72.25, WeightUnit.KG, 1))
        assertEquals("159.3 lb", formatWeight(72.25, WeightUnit.LB, 1))
        // 72.35 is really 72.3499999…; it still rounds up.
        assertEquals("72.4 kg", formatWeight(72.35, WeightUnit.KG, 1))
        assertEquals("159.5 lb", formatWeight(72.35, WeightUnit.LB, 1))
        assertEquals("159.28 lb", formatWeight(72.25, WeightUnit.LB, 2))
        assertEquals("0.13 kg", formatWeight(0.125, WeightUnit.KG, 2))
        assertEquals("0.1 kg", formatWeight(0.05, WeightUnit.KG, 1))
        // 74.1 - 72.25 is 1.8499999999999943, whose shortest form has no 5 to round.
        assertEquals("1.8 kg", formatWeight(74.1 - 72.25, WeightUnit.KG, 1))
        assertEquals("4.1 lb", formatWeight(74.1 - 72.25, WeightUnit.LB, 1))
    }

    @Test
    fun weightAxisLabels() {
        assertEquals("72.3 kg", formatWeightAxisValue(72.25, WeightUnit.KG))
        assertEquals("72.4 kg", formatWeightAxisValue(72.35, WeightUnit.KG))
        assertEquals("160 lb", formatWeightAxisValue(159.5, WeightUnit.LB))
        assertEquals("161 lb", formatWeightAxisValue(160.5, WeightUnit.LB))
        assertEquals("159 lb", formatWeightAxisValue(159.28398442505, WeightUnit.LB))
    }

    @Test
    fun trendSentencesAtFives() {
        fun weigh(kg: Double, utc: String) = WeightEntry(0, kg, ms(utc), ms(utc))
        val sevenWeeks = WeightTrendCalculator.calculate(listOf(weigh(74.1, "2026-08-10T15:00:00Z"), weigh(72.25, "2026-09-28T15:00:00Z")), null)
        assertEquals("You have lost 1.8 kg. Pace is about 0.3 kg per week. Set a target weight to estimate a date.", weightTrendSummary(sevenWeeks, null, WeightUnit.KG))
        assertEquals("You have lost 4.1 lb. Pace is about 0.6 lb per week. Set a target weight to estimate a date.", weightTrendSummary(sevenWeeks, null, WeightUnit.LB))
        val oneWeek = WeightTrendCalculator.calculate(listOf(weigh(72.35, "2026-09-21T15:00:00Z"), weigh(72.25, "2026-09-28T15:00:00Z")), null)
        // A 0.1 kg drop is past the 0.05 kg "held steady" band. A week of weigh-ins is too few for a pace.
        assertEquals("You have lost 0.1 kg.", weightTrendSummary(oneWeek, null, WeightUnit.KG))
        assertEquals("You have lost 0.2 lb.", weightTrendSummary(oneWeek, null, WeightUnit.LB))
        val steady = WeightTrendCalculator.calculate(listOf(weigh(72.25, "2026-09-21T15:00:00Z"), weigh(72.28, "2026-09-28T15:00:00Z")), null)
        assertEquals("Your weight has held steady.", weightTrendSummary(steady, null, WeightUnit.KG))
    }

    @Test
    fun computedPercentagesRoundHalfUp() {
        // Neither is shown anywhere (SPEC §2.8), but both are computed: the goal hit rate and the fast's progress.
        fun hitRate(hits: Int, of: Int) = StatsCalculator.calculate(
            (0 until of).map { i ->
                val start = 1 + i * 100 * hour
                FastSession(i.toLong(), "16_8", "16:8", 57_600, start, start + if (i < hits) goal16 else 14 * hour, 1, 1)
            },
            la,
            LocalDate.of(2026, 11, 3),
        ).targetHitRatePercent
        assertEquals(listOf(13, 38, 50, 63, 88, 33, 67), listOf(1 to 8, 3 to 8, 1 to 2, 5 to 8, 7 to 8, 1 to 3, 2 to 3).map { (h, n) -> hitRate(h, n) })
        fun progress(elapsed: Long) = TimerMath.progress(0L, 57_600, elapsed).progressPercent
        // 12.5 %, 72.5 %, 72.45 %, 0.5 %, 1 %, 50 % of 16 h.
        assertEquals(listOf(13, 73, 72, 1, 1, 50), listOf(2 * hour, 41_760_000L, 41_732_000L, 288_000L, 576_000L, 8 * hour).map(::progress))
    }
}
