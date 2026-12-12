package org.myfastingapp.app.notify

import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingPhases
import org.myfastingapp.app.domain.TimerMath
import org.myfastingapp.app.domain.phaseEdges
import org.myfastingapp.app.domain.planPhases

/**
 * The words on the ongoing-fast card at one moment (M2c, One number). Before the goal the minutes left round up,
 * so 2:39:46 to go reads "2h 40m" and 0 lands on the goal; after it the minutes past round down.
 */
internal data class OngoingCard(
    /** "2h 40m", "40m", "Goal reached · 16h". */
    val title: String,
    /** The collapsed row: "left in your 16:8 · Fat switch", "40m past goal · Fat switch". */
    val text: String,
    /** The same two parts on two lines. */
    val bigText: String,
    /** The status-bar glyph, see [fastGlyph]. */
    val glyph: Int,
    val ring: RingGeometry,
)

internal fun ongoingCard(fast: FastSession, nowEpochMillis: Long): OngoingCard {
    val progress = TimerMath.progress(fast.startEpochMillis, fast.targetSeconds, nowEpochMillis)
    // The real phase by elapsed time, not the plan's last box: Fat burning only from 18h.
    val phase = FastingPhases.forElapsed(progress.elapsedMillis).title
    val first: String
    val title: String
    if (progress.targetReached) {
        val minutesPast = (progress.elapsedMillis - progress.targetMillis) / MINUTE
        first = "${hoursMinutes(minutesPast)} past goal"
        title = "Goal reached · ${TimerMath.formatMinutes(fast.targetMinutes)}"
    } else {
        val minutesLeft = (progress.remainingMillis + MINUTE - 1) / MINUTE
        first = "left in your ${planPhrase(fast.planId, fast.planName, fast.targetMinutes)}"
        title = hoursMinutes(minutesLeft)
    }
    return OngoingCard(
        title = title,
        text = "$first · $phase",
        bigText = "$first\n$phase",
        glyph = fastGlyph(progress.elapsedMillis, progress.targetMillis),
        ring = ringGeometry(progress.elapsedMillis, progress.targetMillis),
    )
}

/**
 * The status-bar glyph: eighths of the plan done, floor(8 * elapsed / target), so 0 (the bare track) only in the
 * first eighth and 7 in the last; 8 from the goal on, the closed ring with a dot.
 */
internal fun fastGlyph(elapsedMillis: Long, targetMillis: Long): Int =
    (8 * elapsedMillis.coerceIn(0L, targetMillis) / targetMillis).toInt()

/**
 * The ring in the card's large icon, in degrees clockwise from 12 o'clock, where the fast starts and the goal is:
 * [sweep] is the time done, [ticks] the phase starts inside the plan, [dot] now. From the goal on the ring is closed
 * (360) with the dot back at the top.
 */
internal data class RingGeometry(val sweep: Float, val ticks: List<Float>, val dot: Float)

internal fun ringGeometry(elapsedMillis: Long, targetMillis: Long): RingGeometry {
    val ticks = planPhases(targetMillis).drop(1).map { degrees(it.startMillis, targetMillis) }
    if (elapsedMillis >= targetMillis) return RingGeometry(360f, ticks, 0f)
    val sweep = degrees(elapsedMillis.coerceAtLeast(0L), targetMillis)
    return RingGeometry(sweep, ticks, sweep)
}

/**
 * When to repost the card next: the first minute mark counted to [fast]'s goal after [nowEpochMillis], so the
 * countdown's 0 lands on the goal; after the goal the marks carry on counting up. Null once the fast has ended.
 * The Daybook widget's timer is minute-precise too, so while one is on the home screen ([widgetPlaced]) the marks
 * run with or without a card. With neither ([cardShown] false, say notifications are off, and no widget) there's
 * nothing to keep up, and it's only each phase start and the goal, which the app's own screens don't need either.
 */
internal fun nextRepostAt(fast: FastSession?, nowEpochMillis: Long, cardShown: Boolean = true, widgetPlaced: Boolean = false): Long? {
    if (fast == null || !fast.isActive) return null
    if (!cardShown && !widgetPlaced) return phaseEdges(fast.targetMillis).map { fast.startEpochMillis + it }.firstOrNull { it > nowEpochMillis }
    val goal = fast.startEpochMillis + fast.targetMillis
    return goal + (Math.floorDiv(nowEpochMillis - goal, MINUTE) + 1) * MINUTE
}

/**
 * Whether to post the card for the running fast [fastId]: not once the owner swiped it away for that fast
 * ([dismissedFastId]) until the app is opened ([appOpen]). A new fast has a new id, so its card always shows.
 */
internal fun cardWanted(fastId: Long, dismissedFastId: Long?, appOpen: Boolean): Boolean = appOpen || fastId != dismissedFastId

/** "40m" under an hour, else "2h 40m" or "3h". */
private fun hoursMinutes(minutes: Long): String =
    if (minutes < 60) "${minutes}m" else TimerMath.formatMinutes(minutes.toInt())

private fun degrees(millis: Long, targetMillis: Long): Float = (360.0 * millis / targetMillis).toFloat()

private const val MINUTE = 60_000L
