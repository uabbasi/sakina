package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.notify.RingGeometry
import org.myfastingapp.app.notify.cardWanted
import org.myfastingapp.app.notify.fastGlyph
import org.myfastingapp.app.notify.nextRepostAt
import org.myfastingapp.app.notify.ongoingCard
import org.myfastingapp.app.notify.ringGeometry
import java.time.LocalDateTime
import java.time.ZoneId

/** A 16:8 from 8:00 PM Sep 26 2026, Los Angeles: the goal is 12:00 PM Sep 27. */
class OngoingCardTest {
    private val sixteen = fast(la("2026-09-26T20:00:00"), 16 * 60, "16_8", "16:8")
    private val goal = la("2026-09-27T12:00:00")

    @Test
    fun beforeTheGoalTheTitleIsTheTimeLeft() {
        val card = ongoingCard(sixteen, la("2026-09-27T09:20:14"))
        assertEquals("2h 40m", card.title)
        assertEquals("left in your 16:8 · Fat switch", card.text)
        assertEquals("left in your 16:8\nFat switch", card.bigText)
        assertEquals(6, card.glyph)
    }

    @Test
    fun minutesLeftRoundUp() {
        assertLeft("2h 40m", 2 * H + 39 * M + 1 * S)
        assertLeft("2h 40m", 2 * H + 40 * M)
        assertLeft("2h 41m", 2 * H + 40 * M + 1)
        assertLeft("2h 39m", 2 * H + 39 * M)
        assertLeft("3h", 3 * H)
        assertLeft("1h", 59 * M + 59 * S)
        assertLeft("59m", 59 * M)
        assertLeft("5m", 4 * M + 1)
    }

    @Test
    fun theLastMinuteShowsOne() {
        assertLeft("1m", 59 * S)
        assertLeft("1m", 1)
    }

    @Test
    fun atTheGoalItFlipsToDone() {
        val before = ongoingCard(sixteen, goal - 1)
        assertEquals(7, before.glyph)
        assertEquals("1m", before.title)
        val at = ongoingCard(sixteen, goal)
        assertEquals(8, at.glyph)
        assertEquals("Goal reached · 16h", at.title)
        assertEquals("0m past goal · Fat switch", at.text)
        assertEquals("0m past goal\nFat switch", at.bigText)
        assertEquals(at, ongoingCard(sixteen, goal + 1))
    }

    @Test
    fun minutesPastRoundDown() {
        assertPast("40m past goal · Fat switch", 40 * M + 14 * S)
        assertPast("40m past goal · Fat switch", 41 * M - 1)
        assertPast("41m past goal · Fat switch", 41 * M)
        assertPast("1h 59m past goal · Fat switch", 2 * H - 1)
        assertPast("2h past goal · Fat burning", 2 * H)
        assertPast("9h 5m past goal · Extended fast", 9 * H + 5 * M + 59 * S)
    }

    @Test
    fun tenHoursAndMoreLeft() {
        val card = ongoingCard(sixteen, la("2026-09-27T01:20:00"))
        assertEquals("10h 40m", card.title)
        assertEquals("left in your 16:8 · Stored glucose", card.text)
        val atStart = ongoingCard(sixteen, sixteen.startEpochMillis)
        assertEquals("16h", atStart.title)
        assertEquals("left in your 16:8 · Food energy", atStart.text)
    }

    @Test
    fun aThirtySixHourFast() {
        val long = fast(0L, 36 * 60)
        assertCard(long, 0L, "36h", "left in your 36h fast · Food energy")
        assertCard(long, 20 * H, "16h", "left in your 36h fast · Fat burning")
        assertCard(long, 25 * H + 20 * M, "10h 40m", "left in your 36h fast · Extended fast")
        assertCard(long, 36 * H, "Goal reached · 36h", "0m past goal · Extended fast")
    }

    @Test
    fun otherPlans() {
        assertCard(fast(0L, 13 * 60, "13_11", "13:11"), 12 * H, "1h", "left in your 13:11 · Fat switch")
        assertCard(fast(0L, 13 * 60 + 30), 13 * H + 30 * M, "Goal reached · 13h 30m", "0m past goal · Fat switch")
    }

    @Test
    fun thePhaseIsTheRealOneFatBurningOnlyFrom18h() {
        val day = fast(0L, 24 * 60, "24h", "24h")
        assertPhase(day, 4 * H - 1, "Food energy")
        assertPhase(day, 4 * H, "Stored glucose")
        assertPhase(day, 12 * H - 1, "Stored glucose")
        assertPhase(day, 12 * H, "Fat switch")
        assertPhase(day, 18 * H - 1, "Fat switch")
        assertPhase(day, 18 * H, "Fat burning")
        assertPhase(day, 24 * H, "Extended fast")
        // Past a 16:8's goal the phase keeps moving, though the plan's last box is Fat switch.
        assertPhase(sixteen, sixteen.startEpochMillis + 18 * H, "Fat burning")
    }

    @Test
    fun springForwardCountsRealTime() {
        // 8:00 PM PST to 1:00 PM PDT is 16 real hours; 9:20 AM PDT is 12h 20m in, not 13h 20m.
        val fast = fast(la("2026-03-07T20:00:00"), 16 * 60, "16_8", "16:8")
        assertCard(fast, la("2026-03-08T09:20:14"), "3h 40m", "left in your 16:8 · Fat switch")
        assertCard(fast, la("2026-03-08T08:59:59"), "4h 1m", "left in your 16:8 · Stored glucose")
        assertCard(fast, la("2026-03-08T12:00:00"), "1h", "left in your 16:8 · Fat switch")
        assertCard(fast, la("2026-03-08T13:00:00"), "Goal reached · 16h", "0m past goal · Fat switch")
    }

    @Test
    fun fallBackCountsRealTime() {
        // 8:00 PM PDT to 11:00 AM PST is 16 real hours.
        val fast = fast(la("2026-10-31T20:00:00"), 16 * 60, "16_8", "16:8")
        assertCard(fast, la("2026-11-01T10:20:00"), "40m", "left in your 16:8 · Fat switch")
        assertCard(fast, la("2026-11-01T11:00:00"), "Goal reached · 16h", "0m past goal · Fat switch")
        assertCard(fast, la("2026-11-01T11:40:14"), "Goal reached · 16h", "40m past goal · Fat switch")
        // Across the repeated 1 AM hour the marks stay a real minute apart.
        val lastPdtMinute = la("2026-11-01T01:59:30") // the first 1:59, still PDT
        assertEquals(lastPdtMinute + 30 * S, nextRepostAt(fast, lastPdtMinute))
    }

    @Test
    fun theGlyphFillsInEighthsThenClosesAtTheGoal() {
        val target = 16 * H
        assertEquals(0, fastGlyph(0L, target))
        (1..7).forEach { k ->
            assertEquals(k - 1, fastGlyph(k * 2 * H - 1, target))
            assertEquals(k, fastGlyph(k * 2 * H, target))
        }
        assertEquals(7, fastGlyph(target - 1, target))
        assertEquals(8, fastGlyph(target, target))
        assertEquals(8, fastGlyph(target + 9 * H, target))
    }

    @Test
    fun aThirtySixHourFastsGlyphMovesEveryFourAndAHalfHours() {
        val long = fast(0L, 36 * 60)
        assertEquals(0, ongoingCard(long, 4 * H + 30 * M - 1).glyph)
        assertEquals(1, ongoingCard(long, 4 * H + 30 * M).glyph)
        assertEquals(4, ongoingCard(long, 18 * H).glyph)
        assertEquals(7, ongoingCard(long, 36 * H - 1).glyph)
        assertEquals(8, ongoingCard(long, 36 * H).glyph)
        assertEquals(8, ongoingCard(long, 40 * H).glyph)
    }

    @Test
    fun ringSweepsClockwiseFromTheTopWithTicksAtThePhaseStarts() {
        assertRing(RingGeometry(300f, listOf(90f, 270f), 300f), ringGeometry(13 * H + 20 * M, 16 * H))
        assertRing(RingGeometry(0f, listOf(90f, 270f), 0f), ringGeometry(0L, 16 * H))
        assertRing(RingGeometry(60f, listOf(60f, 180f, 270f), 60f), ringGeometry(4 * H, 24 * H))
        assertRing(RingGeometry(0f, listOf(40f, 120f, 180f, 240f), 0f), ringGeometry(0L, 36 * H))
        assertRing(RingGeometry(180f, listOf(4 * 360f / 13, 12 * 360f / 13), 180f), ringGeometry(6 * H + 30 * M, 13 * H))
        assertRing(RingGeometry(90f, emptyList(), 90f), ringGeometry(H, 4 * H))
    }

    @Test
    fun fromTheGoalTheRingIsClosedWithTheDotAtTheTop() {
        assertRing(RingGeometry(360f, listOf(90f, 270f), 0f), ringGeometry(16 * H, 16 * H))
        assertRing(RingGeometry(360f, listOf(90f, 270f), 0f), ringGeometry(16 * H + 40 * M, 16 * H))
        assertRing(ringGeometry(13 * H + 20 * M, 16 * H), ongoingCard(sixteen, la("2026-09-27T09:20:00")).ring)
        assertRing(ringGeometry(16 * H, 16 * H), ongoingCard(sixteen, goal + 40 * M).ring)
    }

    @Test
    fun repostsOnTheMinuteMarksCountedToTheGoal() {
        assertEquals(la("2026-09-27T09:21:00"), nextRepostAt(sixteen, la("2026-09-27T09:20:14")))
        assertEquals(la("2026-09-27T09:22:00"), nextRepostAt(sixteen, la("2026-09-27T09:21:00")))
        assertEquals(goal, nextRepostAt(sixteen, goal - 1))
        assertEquals(goal + M, nextRepostAt(sixteen, goal))
        assertEquals(la("2026-09-27T12:41:00"), nextRepostAt(sixteen, la("2026-09-27T12:40:14")))
        assertEquals(sixteen.startEpochMillis + M, nextRepostAt(sixteen, sixteen.startEpochMillis))
        // A fast started at 8:02:37 PM has its marks at :37 past each minute.
        val odd = fast(la("2026-09-26T20:02:37") + 123, 16 * 60)
        assertEquals(la("2026-09-27T09:20:37") + 123, nextRepostAt(odd, la("2026-09-27T09:20:00")))
    }

    @Test
    fun eachRepostShowsOneMinuteLess() {
        var now = la("2026-09-27T09:20:14")
        assertEquals("2h 40m", ongoingCard(sixteen, now).title)
        listOf("2h 39m", "2h 38m", "2h 37m").forEach { expected ->
            now = requireNotNull(nextRepostAt(sixteen, now))
            assertEquals(expected, ongoingCard(sixteen, now).title)
        }
        now = requireNotNull(nextRepostAt(sixteen, goal - 30 * S))
        assertEquals(goal, now)
        assertEquals("0m past goal · Fat switch", ongoingCard(sixteen, now).text)
        assertEquals("1m past goal · Fat switch", ongoingCard(sixteen, requireNotNull(nextRepostAt(sixteen, now))).text)
    }

    @Test
    fun theChainStopsWhenTheFastEnds() {
        assertNull(nextRepostAt(null, goal))
        assertNull(nextRepostAt(sixteen.copy(endEpochMillis = goal - H), goal - H))
        assertNull(nextRepostAt(sixteen.copy(endEpochMillis = goal + H), goal - H))
    }

    @Test
    fun aPlacedWidgetKeepsTheMinuteMarksGoingEvenWithoutTheCard() {
        // The widget's timer is minute-precise: with it on the home screen the marks run with or without a card, and
        // a frozen between-the-edges timer was the bug.
        val start = sixteen.startEpochMillis
        assertEquals(start + M, nextRepostAt(sixteen, start, cardShown = false, widgetPlaced = true))
        assertEquals(nextRepostAt(sixteen, start + 5 * H + 20 * S), nextRepostAt(sixteen, start + 5 * H + 20 * S, cardShown = false, widgetPlaced = true))
        assertEquals(goal + M, nextRepostAt(sixteen, goal, cardShown = false, widgetPlaced = true))
        assertNull(nextRepostAt(null, goal, cardShown = false, widgetPlaced = true))
    }

    @Test
    fun withoutTheCardOrAWidgetOnlyPhaseStartsAndTheGoalAreSet() {
        val start = sixteen.startEpochMillis
        assertEquals(start + 4 * H, nextRepostAt(sixteen, start, cardShown = false))
        assertEquals(start + 12 * H, nextRepostAt(sixteen, start + 4 * H, cardShown = false))
        assertEquals(goal, nextRepostAt(sixteen, start + 12 * H + 5 * M, cardShown = false))
        // Past the goal the widget's boxes run on to the real phase, so it still redraws at 18h and 24h.
        assertEquals(start + 18 * H, nextRepostAt(sixteen, goal, cardShown = false))
        assertEquals(start + 24 * H, nextRepostAt(sixteen, start + 18 * H, cardShown = false))
        assertNull(nextRepostAt(sixteen, start + 24 * H, cardShown = false))
        assertNull(nextRepostAt(null, goal, cardShown = false))
    }

    private fun assertLeft(title: String, left: Long) {
        val card = ongoingCard(sixteen, goal - left)
        assertEquals(title, card.title)
        assertTrue(card.glyph < 8)
    }

    private fun assertPast(text: String, past: Long) {
        val card = ongoingCard(sixteen, goal + past)
        assertEquals("Goal reached · 16h", card.title)
        assertEquals(text, card.text)
        assertEquals(8, card.glyph)
    }

    private fun assertCard(fast: FastSession, now: Long, title: String, text: String) {
        val card = ongoingCard(fast, now)
        assertEquals(title, card.title)
        assertEquals(text, card.text)
    }

    private fun assertPhase(fast: FastSession, now: Long, phase: String) {
        assertTrue(ongoingCard(fast, now).text.endsWith(" · $phase"))
    }

    private fun assertRing(expected: RingGeometry, actual: RingGeometry) {
        assertEquals(expected.sweep, actual.sweep, 0.001f)
        assertEquals(expected.dot, actual.dot, 0.001f)
        assertEquals(expected.ticks.size, actual.ticks.size)
        expected.ticks.zip(actual.ticks).forEach { (e, a) -> assertEquals(e, a, 0.001f) }
    }

    @Test
    fun aSwipedAwayCardStaysAwayForThatFastUntilTheAppIsOpened() {
        assertTrue(cardWanted(fastId = 7, dismissedFastId = null, appOpen = false))
        // The minute reposts, a reboot and the widget leave it away.
        assertFalse(cardWanted(fastId = 7, dismissedFastId = 7, appOpen = false))
        assertTrue(cardWanted(fastId = 7, dismissedFastId = 7, appOpen = true))
        // A new fast shows its card.
        assertTrue(cardWanted(fastId = 8, dismissedFastId = 7, appOpen = false))
    }

    private fun fast(start: Long, minutes: Int, planId: String = "custom", planName: String = "Custom") = FastSession(
        id = 1L,
        planId = planId,
        planName = planName,
        targetSeconds = minutes * 60L,
        startEpochMillis = start,
        endEpochMillis = null,
        createdEpochMillis = start,
        updatedEpochMillis = start,
    )

    private fun la(local: String) = LocalDateTime.parse(local).atZone(LA).toInstant().toEpochMilli()

    private companion object {
        val LA: ZoneId = ZoneId.of("America/Los_Angeles")
        const val S = 1_000L
        const val M = 60_000L
        const val H = 3_600_000L
    }
}
