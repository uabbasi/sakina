package io.abbasi.daybook.mood

import kotlinx.datetime.DatePeriod
import kotlinx.datetime.DayOfWeek
import kotlinx.datetime.LocalDate
import kotlinx.datetime.Month
import kotlinx.datetime.minus
import kotlinx.datetime.plus

// Goal rules (MOOD_SPEC §3.9), plain functions of the goals, the entries and today, like MoodRules.kt.
// - A goal is done on a day when any entry dated that day has its activity. MoodEntry.date already follows the 3:00 AM
//   rule, so an entry saved at 1:00 AM for yesterday counts for yesterday.
// - It runs from startDate to endDate (open when null). Archived means ended by hand: it's off Today, but the days
//   it ran still count in its history. One archived with no end date (a .daylio's end_date -1) ran until its last done
//   day before a later goal on the same activity started.
// - A daily goal is due on its weekdays (none listed = every day), and its week is met when every due day in it was
//   done. A weekly goal's Monday–Sunday week is met on N different days, a monthly goal's calendar month likewise. A
//   week or month the goal ran for only part of needs no more days than that part has.
// - The week or month today is in never counts as missed; it counts once it's met. Nor does the last one when the goal
//   ended partway through it: ending it on a Wednesday doesn't turn that week into a miss.

/** "MONDAY" … "SUNDAY", the stored weekday names. */
val GOAL_WEEK: List<String> = DayOfWeek.entries.map { it.name }

/** Periods on the Settings strip, and in its "MET 9 of 13". */
const val GOAL_STRIP = 13

/** The dates each goal's activity was done on, by activity uid. */
fun goalDays(goals: List<Goal>, entries: List<MoodEntry>): Map<String, Set<LocalDate>> {
    val wanted = goals.mapTo(HashSet()) { it.activityUid }
    val days = HashMap<String, MutableSet<LocalDate>>()
    for (e in entries) for (uid in e.activityUids) if (uid in wanted) days.getOrPut(uid) { HashSet() } += LocalDate.parse(e.date)
    return days
}

/** Running that day and not ended by hand: it can show on Today. */
fun Goal.isOn(day: LocalDate): Boolean = !archived && inSpan(day)

/** Settings' Ended list: ended by hand, or past its end date. */
fun Goal.isEnded(today: LocalDate): Boolean = archived || endDate != null && LocalDate.parse(endDate) < today

/** A daily goal on one of its weekdays; a weekly or monthly one on any day it's on. */
fun Goal.isDueOn(day: LocalDate): Boolean = isOn(day) && scheduled(day)

private fun Goal.inSpan(day: LocalDate) = LocalDate.parse(startDate) <= day && (endDate == null || day <= LocalDate.parse(endDate))

/**
 * The last day this goal's history counts: its end date, or for one archived with none, the last day in [done] (its
 * start when there's none); null while it runs.
 */
private fun Goal.stop(done: Set<LocalDate>): LocalDate? = endDate?.let(LocalDate::parse)
    ?: if (archived) done.filter { inSpan(it) }.maxOrNull() ?: LocalDate.parse(startDate) else null

/**
 * The days that count for [goal]: its activity's [days], less, for one archived with no end date, those from when a
 * later goal on the same activity started (Start again, or Daylio's replacement for it).
 */
fun goalDone(goal: Goal, goals: List<Goal>, days: Map<String, Set<LocalDate>>): Set<LocalDate> {
    val done = days[goal.activityUid].orEmpty()
    if (!goal.archived || goal.endDate != null) return done
    val next = goals.filter { it.activityUid == goal.activityUid && it.startDate > goal.startDate }.minOfOrNull { LocalDate.parse(it.startDate) }
    return if (next == null) done else done.filterTo(HashSet()) { it < next }
}

private fun Goal.scheduled(day: LocalDate) = repeat != Goal.DAILY || weekdays.isEmpty() || day.dayOfWeek.name in weekdays

/** The Monday of [day]'s week, or the 1st of its month for a monthly goal. */
fun Goal.periodOf(day: LocalDate): LocalDate =
    if (repeat == Goal.MONTHLY) LocalDate(day.year, day.month, 1) else day.minus(DatePeriod(days = day.dayOfWeek.ordinal))

private fun Goal.nextPeriod(start: LocalDate) = start.plus(if (repeat == Goal.MONTHLY) DatePeriod(months = 1) else DatePeriod(days = 7))

/** One week (daily and weekly goals) or month of a goal. */
data class GoalPeriod(
    /** Its Monday, or the 1st. */
    val start: LocalDate,
    /** Days done in it: a daily goal's due days only. */
    val done: Int,
    /** Days it needs: a daily goal's due days while it ran, else the goal's times (at most the days it ran). */
    val needed: Int,
    /** Still going: today is in it and the goal hasn't ended. It's never a miss. */
    val current: Boolean,
    /** The goal ended partway through it. It's never a miss either. */
    val cut: Boolean = false,
) {
    val met: Boolean get() = done >= needed

    /** In MET's "of": met, or over and run in full. */
    val counts: Boolean get() = met || !current && !cut

    /** The strip's box: full when met, empty when missed, the current one (or the cut one) in proportion. */
    val fill: Float get() = when {
        met -> 1f
        current || cut -> done.toFloat() / needed
        else -> 0f
    }
}

/** The period of [goal] that starts on [start] (a [periodOf] date), from its activity's [done] days. */
fun goalPeriod(goal: Goal, done: Set<LocalDate>, start: LocalDate, today: LocalDate): GoalPeriod = period(goal, done, start, today, goal.stop(done))

private fun period(goal: Goal, done: Set<LocalDate>, start: LocalDate, today: LocalDate, stop: LocalDate?): GoalPeriod {
    val end = goal.nextPeriod(start).minus(DatePeriod(days = 1))
    val last = stop?.let { minOf(it, end) } ?: end
    val days = (maxOf(start, LocalDate.parse(goal.startDate))..last).toList()
    val current = !goal.archived && last >= today
    val cut = stop != null && stop < end
    return if (goal.repeat == Goal.DAILY) {
        val due = days.filter { goal.scheduled(it) }
        GoalPeriod(start, due.count { it in done }, due.size, current, cut)
    } else {
        GoalPeriod(start, days.count { it in done }, minOf(goal.times, days.size), current, cut)
    }
}

/** Every period the goal has run in, oldest first, up to today's; periods with no due day are left out. */
fun goalPeriods(goal: Goal, done: Set<LocalDate>, today: LocalDate): List<GoalPeriod> {
    val start = LocalDate.parse(goal.startDate)
    val stop = goal.stop(done)
    val last = stop?.let { minOf(it, today) } ?: today
    if (last < start) return emptyList()
    return generateSequence(goal.periodOf(start)) { goal.nextPeriod(it) }.takeWhile { it <= last }
        .map { period(goal, done, it, today, stop) }.filter { it.needed > 0 }.toList()
}

// ---- Today ----

/** One goal as Today shows it: a disc on the line (when due) and a row in its sheet. */
data class GoalToday(
    val goal: Goal,
    /** The goal's name, or its activity's. */
    val name: String,
    /** The activity's icon key, for [activityIcon]; empty for a monogram. */
    val icon: String,
    /** Due today: a daily goal on one of its weekdays, any weekly or monthly goal. Only these are on the line. */
    val due: Boolean,
    /** Filled: a daily goal done today, a weekly or monthly one whose week or month is met. */
    val done: Boolean,
    /** The sheet's count for this week or month: "2 of 7", "1 of 2"; "not this week" for a daily goal with no due day left in it. */
    val count: String,
)

/** The goals on Today: those on today and not hidden from it, in the owner's order ([goals] as the DAO sorts them). */
fun todayGoals(
    goals: List<Goal>,
    activities: List<Activity>,
    days: Map<String, Set<LocalDate>>,
    hidden: Set<String>,
    today: LocalDate,
): List<GoalToday> {
    val byUid = activities.associateBy { it.uid }
    return goals.filter { it.isOn(today) && it.uid !in hidden }.map { goal ->
        val done = days[goal.activityUid].orEmpty()
        val period = goalPeriod(goal, done, goal.periodOf(today), today)
        val activity = byUid[goal.activityUid]
        GoalToday(
            goal, goal.name.ifEmpty { activity?.name.orEmpty() }, activity?.icon.orEmpty(), goal.scheduled(today),
            done = if (goal.repeat == Goal.DAILY) today in done else period.met,
            count = if (period.needed == 0) "not this week" else "${period.done} of ${period.needed}",
        )
    }
}

/** Today's quiet line: a disc per goal due today, then "N OF M". */
data class GoalLine(val goals: List<GoalToday>) {
    val done: Int get() = goals.count { it.done }

    /** "0 OF 4"; with one goal, its name instead: "SQUATS". */
    val label: String get() = goals.singleOrNull()?.name?.uppercase() ?: "$done OF ${goals.size}"
}

/** The line, or null when no goal on Today is due today: then it isn't laid out at all. */
fun goalLine(today: List<GoalToday>): GoalLine? = today.filter { it.due }.takeIf { it.isNotEmpty() }?.let(::GoalLine)

// ---- Settings ----

/**
 * A label under the strip, spanning [span] boxes: a month and its weeks met ("JUN 4 of 5"), or for a monthly goal a year
 * and its months met ("2026 2 of 3").
 */
data class GoalMonth(val label: String, val span: Int, val met: Int, val of: Int)

data class GoalStats(
    /** "MET 9 of 13": periods met on the strip, of those that count (today's, or one cut short, only once met). */
    val met: Int,
    val of: Int,
    /** The longest run of met periods, ever. */
    val longest: Int,
    /** Days the activity was on while the goal ran. */
    val days: Int,
    /** The last [GOAL_STRIP] periods, oldest first, ending with today's or the goal's last. */
    val strip: List<GoalPeriod>,
    val months: List<GoalMonth>,
)

fun goalStats(goal: Goal, done: Set<LocalDate>, today: LocalDate): GoalStats {
    val all = goalPeriods(goal, done, today)
    val strip = all.takeLast(GOAL_STRIP)
    fun counted(periods: List<GoalPeriod>) = periods.filter { it.counts }
    var run = 0
    var longest = 0
    for (p in all) {
        run = if (p.met) run + 1 else 0
        longest = maxOf(longest, run)
    }
    val monthly = goal.repeat == Goal.MONTHLY
    val months = strip.groupBy { LocalDate(it.start.year, if (monthly) Month.JANUARY else it.start.month, 1) }.map { (first, periods) ->
        counted(periods).let { c -> GoalMonth(if (monthly) "${first.year}" else first.month.name.take(3), periods.size, c.count { it.met }, c.size) }
    }
    return GoalStats(
        met = strip.count { it.met }, of = counted(strip).size, longest = longest,
        days = done.count { it <= today && goal.inSpan(it) }, strip = strip, months = months,
    )
}

// ---- words ----

/** "Every day", "Weekdays", "Mon, Wed, Fri", "2 times a week", "8 times a month". */
fun goalFrequency(goal: Goal): String = when (goal.repeat) {
    Goal.WEEKLY -> "${timesText(goal.times)} a week"
    Goal.MONTHLY -> "${timesText(goal.times)} a month"
    else -> when (val days = GOAL_WEEK.filter { it in goal.weekdays }) {
        emptyList<String>(), GOAL_WEEK -> "Every day"
        WORKDAYS -> "Weekdays"
        else -> days.joinToString(", ") { weekdayName(DayOfWeek.valueOf(it)).take(3) }
    }
}

/**
 * + GOAL's explaining line for the choice so far: "A week is met when 3 of its days, Monday to Sunday, have walk. It
 * starts counting today."
 */
fun goalMetLine(repeat: String, weekdays: List<String>, times: Int, activity: String): String {
    val have = if (times == 1) "has" else "have"
    val rule = when (repeat) {
        Goal.WEEKLY -> "A week is met when $times of its days, Monday to Sunday, $have $activity."
        Goal.MONTHLY -> "A month is met when $times of its days $have $activity."
        else -> {
            val day = when (val days = GOAL_WEEK.filter { it in weekdays }) {
                emptyList<String>(), GOAL_WEEK -> "day"
                WORKDAYS -> "weekday"
                else -> days.map { weekdayName(DayOfWeek.valueOf(it)) }.let { it.dropLast(1).joinToString(", ") + (if (it.size > 1) " or " else "") + it.last() }
            }
            "A $day is met when that day's entry has $activity."
        }
    }
    return "$rule It starts counting today."
}

/**
 * The detail sheet's line: "5 times a week · Jun 1 – Aug 30 · ended", "Every day · since Jun 1". Dates in one past year
 * give it once: "Jun 1 – Aug 30, 2024".
 */
fun goalDetailLine(goal: Goal, today: LocalDate): String {
    val start = LocalDate.parse(goal.startDate)
    val from = shortDay(start, today)
    val span = when {
        !goal.isEnded(today) -> "since $from"
        goal.endDate != null -> LocalDate.parse(goal.endDate).let { end ->
            "${if (end.year == start.year) shortDay(start, start) else from} – ${shortDay(end, today)} · ended"
        }
        else -> "from $from · ended"
    }
    return "${goalFrequency(goal)} · $span"
}

/** "3 weeks", "1 week", "2 months": a count of the goal's periods. */
fun goalPeriodsText(count: Int, goal: Goal): String {
    val unit = if (goal.repeat == Goal.MONTHLY) "month" else "week"
    return "$count $unit${if (count == 1) "" else "s"}"
}

private val WORKDAYS = GOAL_WEEK.take(5)

private fun timesText(times: Int) = if (times == 1) "Once" else "$times times"

/** "Jun 1", with the year when it isn't this one: "Jun 1, 2024". */
private fun shortDay(day: LocalDate, today: LocalDate) =
    "${monthShort(day.month)} ${day.day}" + if (day.year == today.year) "" else ", ${day.year}"
