package org.myfastingapp.app.domain

data class FastingPhase(
    val title: String,
    val body: String,
)

object FastingPhases {
    val all = listOf(
        FastingPhase(
            title = "Food energy",
            body = "Using your last meal.",
        ),
        FastingPhase(
            title = "Stored glucose",
            body = "Tapping stored fuel.",
        ),
        FastingPhase(
            title = "Fat switch",
            body = "Fat use is rising.",
        ),
        FastingPhase(
            title = "Fat burning",
            body = "More energy from fat.",
        ),
        FastingPhase(
            title = "Extended fast",
            body = "Past a full day.",
        ),
    )

    /** Hour at which each entry of [all] begins. */
    val startHours = listOf(0, 4, 12, 18, 24)

    fun indexForElapsed(elapsedMillis: Long): Int {
        return startHours.indexOfLast { elapsedMillis >= it * HOUR_MILLIS }.coerceAtLeast(0)
    }

    fun forElapsed(elapsedMillis: Long): FastingPhase = all[indexForElapsed(elapsedMillis)]
}

/**
 * One phase box of a plan: [phase] from [startMillis], cut off at the plan's target if that comes first.
 * [endMillis] is [OPEN] for the last box of a fast past its goal, which runs on.
 */
data class PhaseBox(val phase: FastingPhase, val startMillis: Long, val endMillis: Long) {
    /** "0-4h", "12-16h", "12-13h 30m" for a custom target that isn't a whole hour, or "18h+" when open. */
    val label: String
        get() = if (endMillis == OPEN) "${startMillis / HOUR_MILLIS}h+"
        else "${startMillis / HOUR_MILLIS}-${TimerMath.formatMinutes((endMillis / 60_000L).toInt())}"

    companion object {
        const val OPEN = Long.MAX_VALUE
    }
}

/**
 * The boxes Today and the widget draw for a fast [elapsedMillis] into a plan of [targetMillis] (null: not fasting).
 * Before the goal they're the plan's ([planPhases]). From the goal on they run through the real phase by elapsed
 * time, the last one open: at 23h on 13:11, 0-4h, 4-12h, 12-18h, 18h+ with Fat burning lit, as the card says.
 */
fun fastPhases(targetMillis: Long, elapsedMillis: Long?): List<PhaseBox> {
    if (elapsedMillis == null || elapsedMillis < targetMillis) return planPhases(targetMillis)
    val starts = FastingPhases.startHours.map { it * HOUR_MILLIS }.filter { it <= elapsedMillis }
    return starts.mapIndexed { index, start ->
        PhaseBox(FastingPhases.all[index], start, starts.getOrNull(index + 1) ?: PhaseBox.OPEN)
    }
}

/** Every moment a fast of [targetMillis] changes what its boxes show: each phase start and the goal. */
fun phaseEdges(targetMillis: Long): List<Long> =
    (FastingPhases.startHours.drop(1).map { it * HOUR_MILLIS } + targetMillis).distinct().sorted()

/**
 * The phases that fall within a plan of [targetMillis], the last box ending at the target:
 * 16:8 is 0-4h, 4-12h, 12-16h and 24h is all four up to 24h. Today, the widget and the Live Update draw these.
 */
fun planPhases(targetMillis: Long): List<PhaseBox> {
    val target = targetMillis.coerceAtLeast(60_000L)
    val starts = FastingPhases.startHours.map { it * HOUR_MILLIS }.filter { it < target }
    return starts.mapIndexed { index, start ->
        PhaseBox(FastingPhases.all[index], start, starts.getOrNull(index + 1) ?: target)
    }
}

/** The box [elapsedMillis] falls in; past the goal the last box stays current. */
fun List<PhaseBox>.indexForElapsed(elapsedMillis: Long): Int =
    indexOfLast { elapsedMillis >= it.startMillis }.coerceAtLeast(0)

private const val HOUR_MILLIS = 3_600_000L

/** "15 hours 33 minutes", for a screen reader. */
fun spokenDuration(minutes: Int): String {
    val h = minutes / 60
    val m = minutes % 60
    return listOfNotNull(
        if (h > 0) "$h ${if (h == 1) "hour" else "hours"}" else null,
        if (m > 0 || h == 0) "$m ${if (m == 1) "minute" else "minutes"}" else null,
    ).joinToString(" ")
}

/** "4 to 12 hours, Stored glucose, now" (the lit box says it's now); "18 hours and on, Fat burning" for an open one. */
fun PhaseBox.spoken(lit: Boolean): String {
    val start = startMillis / HOUR_MILLIS
    val range = if (endMillis == PhaseBox.OPEN) "$start hours and on" else "$start to ${spokenDuration((endMillis / 60_000L).toInt())}"
    return "$range, ${phase.title}" + if (lit) ", now" else ""
}
