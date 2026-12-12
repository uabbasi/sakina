package io.abbasi.daybook.mood

import io.abbasi.daybook.mood.backup.MoodLists
import io.abbasi.daybook.mood.backup.bringBackMood
import io.abbasi.daybook.mood.backup.moodJson
import io.abbasi.daybook.mood.backup.moodSettingsJson
import io.abbasi.daybook.mood.backup.readMood
import io.abbasi.daybook.mood.importer.MemoryMoodDao
import io.abbasi.daybook.mood.importer.MemoryPreferences
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.time.Clock
import kotlin.time.Instant
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.test.runTest
import kotlinx.datetime.DatePeriod
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.plus
import kotlinx.datetime.toInstant
import kotlinx.serialization.json.Json

/** Goal rules (MOOD_SPEC §3.9 and MOOD4's goal tests), Today's goals line and sheet, Settings' stats. Made-up data. */
class GoalRulesTest {
    private val monday = LocalDate(2026, 9, 28)
    private val tuesday = LocalDate(2026, 9, 29)
    private val wednesday = LocalDate(2026, 9, 30)

    private val kitchen = Activity(uid = "akitchen", name = "kitchen closed 8pm", groupUid = "g", icon = "no_meals")
    private val squats = Activity(uid = "asquats", name = "squats", groupUid = "g", icon = "accessibility_new")
    private val exercise = Activity(uid = "aexercise", name = "exercise", groupUid = "g", icon = "steps")
    private val mediterranean = Activity(uid = "amed", name = "mediterranean", groupUid = "g", icon = "set_meal")
    private val activities = listOf(kitchen, squats, exercise, mediterranean)

    private fun goal(uid: String, activity: Activity, repeat: String = Goal.DAILY, weekdays: List<String> = GOAL_WEEK, times: Int = 1,
                     start: String = "2026-01-05", end: String? = null, name: String = "", order: Int = 0, archived: Boolean = false) =
        Goal(uid, activity.uid, name, repeat, if (repeat == Goal.DAILY) weekdays else emptyList(), times, start, end, archived = archived, order = order)

    // The owner's four: every day, every day, 2 times a week, Monday to Friday.
    private val owners = listOf(
        goal("gkitchen", kitchen, order = 0),
        goal("gsquats", squats, order = 1),
        goal("gexercise", exercise, Goal.WEEKLY, times = 2, order = 2),
        goal("gmed", mediterranean, weekdays = GOAL_WEEK.take(5), name = "eat mediterranean diet", order = 3),
    )

    private var entryCount = 0
    private fun entry(date: LocalDate, vararg activities: Activity, minute: Int = 21 * 60) =
        MoodEntry(uid = "e${entryCount++}", date = date.toString(), minuteOfDay = minute, moodUid = "mood-4", activityUids = activities.mapTo(LinkedHashSet()) { it.uid })

    private fun state(now: LocalDateTime, entries: List<MoodEntry>, goals: List<Goal> = owners, hidden: Set<String> = emptySet()) =
        MoodState(now, MoodPrefs(enabled = true, hiddenGoals = hidden), DEFAULT_MOODS, emptyList(), activities, emptyList(), entries, goals = goals)

    private fun days(vararg dates: LocalDate) = dates.toSet()
    private fun day(date: String) = LocalDate.parse(date)

    // ---- Today ----

    @Test
    fun theOwnersFourGoalsOnATuesday() {
        val mondays = entry(monday, kitchen, squats, exercise)
        val morning = state(LocalDateTime(2026, 9, 29, 9, 20), listOf(mondays))
        val line = checkNotNull(morning.goalLine)
        assertEquals("0 OF 4", line.label)
        assertEquals(listOf("kitchen closed 8pm", "squats", "exercise", "eat mediterranean diet"), line.goals.map { it.name })
        assertEquals(listOf("no_meals", "accessibility_new", "steps", "set_meal"), line.goals.map { it.icon })
        assertTrue(line.goals.none { it.done })

        val evening = state(LocalDateTime(2026, 9, 29, 21, 30), listOf(entry(tuesday, kitchen, squats, mediterranean), mondays))
        val after = checkNotNull(evening.goalLine)
        assertEquals("3 OF 4", after.label)
        assertEquals(listOf(true, true, false, true), after.goals.map { it.done }) // exercise's week isn't met yet
        assertEquals(listOf("2 of 7", "2 of 7", "1 of 2", "1 of 5"), evening.todayGoals.map { it.count })
    }

    @Test
    fun aWeekdayGoalDropsOutOfTheLineOnTheWeekendButStaysInTheSheet() {
        val saturday = state(LocalDateTime(2026, 10, 3, 10, 0), listOf(entry(monday, exercise), entry(tuesday, exercise)))
        val line = checkNotNull(saturday.goalLine)
        assertEquals(listOf("gkitchen", "gsquats", "gexercise"), line.goals.map { it.goal.uid })
        assertEquals("1 OF 3", line.label) // a met weekly goal stays counted, filled
        assertEquals(4, saturday.todayGoals.size)
        assertFalse(saturday.todayGoals.last().due)
    }

    @Test
    fun oneGoalShowsItsNameAndNoneLeavesTheLineOut() {
        val one = state(LocalDateTime(2026, 9, 29, 9, 20), emptyList(), hidden = setOf("gkitchen", "gexercise", "gmed"))
        assertEquals("SQUATS", one.goalLine?.label)
        assertNull(state(LocalDateTime(2026, 9, 29, 9, 20), emptyList(), hidden = owners.mapTo(HashSet()) { it.uid }).goalLine)
        assertNull(state(LocalDateTime(2026, 9, 29, 9, 20), emptyList(), goals = emptyList()).goalLine)
        // Only ended or not-yet-started goals: nothing on Today either.
        val gone = listOf(goal("gold", squats, end = "2026-09-28"), goal("gnew", kitchen, start = "2026-09-30"), goal("garch", exercise, archived = true))
        assertNull(state(LocalDateTime(2026, 9, 29, 9, 20), emptyList(), goals = gone).goalLine)
    }

    @Test
    fun anEntrySavedAfterMidnightForYesterdayCountsForYesterday() {
        val slot = newEntrySlot(LocalDateTime(2026, 9, 30, 1, 30), yesterdayHasEntry = false)
        assertEquals(tuesday, slot.date)
        val s = state(LocalDateTime(2026, 9, 30, 1, 31), listOf(entry(slot.date, kitchen, minute = slot.minuteOfDay)))
        assertEquals(setOf(tuesday), s.goalDays.getValue("akitchen"))
        val row = s.todayGoals.first()
        assertFalse(row.done) // Wednesday has nothing yet
        assertEquals("1 of 7", row.count)
    }

    // ---- on, ended, due ----

    @Test
    fun notYetStartedEndedAndArchivedGoals() {
        val later = goal("g1", squats, start = "2026-10-01")
        assertFalse(later.isOn(wednesday))
        assertFalse(later.isEnded(wednesday))
        assertEquals(emptyList(), goalPeriods(later, days(wednesday), wednesday))

        val ended = goal("g2", squats, start = "2026-09-01", end = "2026-09-29")
        assertTrue(ended.isOn(tuesday))
        assertFalse(ended.isOn(wednesday))
        assertTrue(ended.isEnded(wednesday))
        assertFalse(ended.isEnded(tuesday))

        val archived = goal("g3", squats, archived = true)
        assertFalse(archived.isOn(wednesday))
        assertTrue(archived.isEnded(wednesday))

        val s = state(LocalDateTime(2026, 9, 30, 9, 0), emptyList(), goals = listOf(later, ended, archived, owners[0]))
        assertEquals(listOf("g1", "gkitchen"), s.activeGoals.map { it.uid })
        assertEquals(listOf("g2", "g3"), s.endedGoals.map { it.uid })
        assertEquals(listOf("gkitchen"), s.todayGoals.map { it.goal.uid })
    }

    @Test
    fun aDailyGoalIsDueOnItsWeekdaysAndEmptyMeansEveryDay() {
        val mwf = goal("g", squats, weekdays = listOf("MONDAY", "WEDNESDAY", "FRIDAY"))
        assertTrue(mwf.isDueOn(monday))
        assertFalse(mwf.isDueOn(tuesday))
        assertTrue(goal("g", squats, weekdays = emptyList()).isDueOn(tuesday))
        assertTrue(goal("g", exercise, Goal.WEEKLY, times = 2).isDueOn(tuesday))
    }

    // ---- periods ----

    @Test
    fun aDailyGoalsWeekIsMetWhenEveryDueDayWasDone() {
        val mwf = goal("g", squats, weekdays = listOf("MONDAY", "WEDNESDAY", "FRIDAY"), start = "2026-09-07")
        val done = days(day("2026-09-07"), day("2026-09-09"), day("2026-09-11"), day("2026-09-14"), day("2026-09-15"), day("2026-09-16"))
        val (first, second) = goalPeriods(mwf, done, wednesday)
        assertEquals(GoalPeriod(day("2026-09-07"), 3, 3, current = false), first)
        assertTrue(first.met)
        assertEquals(GoalPeriod(day("2026-09-14"), 2, 3, current = false), second) // Tuesday isn't due; Friday was missed
        assertFalse(second.met)
    }

    @Test
    fun aWeeklyGoalNeedsNDifferentDays() {
        val twice = goal("g", exercise, Goal.WEEKLY, times = 2, start = "2026-09-07")
        val entries = listOf(entry(day("2026-09-08"), exercise), entry(day("2026-09-08"), exercise, minute = 600), entry(day("2026-09-15"), exercise), entry(day("2026-09-17"), exercise))
        val periods = goalPeriods(twice, goalDays(listOf(twice), entries).getValue("aexercise"), wednesday)
        assertEquals(listOf(1, 2, 0, 0), periods.map { it.done }) // two entries on one day count once
        assertEquals(listOf(false, true, false, false), periods.map { it.met })
        assertEquals(listOf(false, false, false, true), periods.map { it.current })
    }

    @Test
    fun aMonthlyGoalNeedsNDifferentDaysOfTheMonth() {
        val thrice = goal("g", exercise, Goal.MONTHLY, times = 3, start = "2026-07-01")
        val done = days(day("2026-07-03"), day("2026-07-10"), day("2026-08-01"), day("2026-08-02"), day("2026-08-03"), day("2026-09-04"))
        val stats = goalStats(thrice, done, wednesday)
        assertEquals(listOf(day("2026-07-01"), day("2026-08-01"), day("2026-09-01")), stats.strip.map { it.start })
        assertEquals(listOf(false, true, false), stats.strip.map { it.met })
        assertEquals(1 to 2, stats.met to stats.of) // September is still going
        // A monthly goal's strip is labelled by year, with its months met.
        assertEquals(listOf("2026 3: 1 of 2"), stats.months.map { "${it.label} ${it.span}: ${it.met} of ${it.of}" })
        assertEquals("3 times a month", goalFrequency(thrice))
    }

    @Test
    fun aWeekTheGoalRanForOnlyPartOfNeedsNoMoreDaysThanItRan() {
        val thrice = goal("g", exercise, Goal.WEEKLY, times = 3, start = "2026-09-19") // a Saturday
        val first = goalPeriods(thrice, days(day("2026-09-19"), day("2026-09-20")), wednesday).first()
        assertEquals(GoalPeriod(day("2026-09-14"), 2, 2, current = false), first)
        assertTrue(first.met)
    }

    @Test
    fun theCurrentPeriodIsNeverAMiss() {
        val daily = goal("g", squats, start = "2026-09-14")
        val done = (0..6).map { day("2026-09-14").plus(DatePeriod(days = it)) } + (0..5).map { day("2026-09-21").plus(DatePeriod(days = it)) } + listOf(monday, tuesday)
        val stats = goalStats(daily, done.toSet(), wednesday)
        assertEquals(listOf(1f, 0f, 2f / 7), stats.strip.map { it.fill })
        assertEquals(1 to 2, stats.met to stats.of)

        // Once this week is met it counts.
        val twice = goal("g", exercise, Goal.WEEKLY, times = 2, start = "2026-09-21")
        val met = goalStats(twice, days(day("2026-09-22"), monday, tuesday), wednesday)
        assertEquals(listOf(false, true), met.strip.map { it.met })
        assertTrue(met.strip.last().current)
        assertEquals(1 to 2, met.met to met.of)
        assertEquals(1f, met.strip.last().fill)
    }

    @Test
    fun anEndedGoalsStripRunsAndCountsByMonth() {
        // reading, 5 times a week, Jun 1 – Aug 30: 13 weeks, 9 met.
        val reading = goal("g", exercise, Goal.WEEKLY, times = 5, start = "2026-06-01", end = "2026-08-30")
        val metWeeks = setOf(0, 1, 2, 4, 5, 7, 8, 10, 11)
        val missedDays = mapOf(3 to 4, 6 to 4, 9 to 3, 12 to 3)
        val done = (0 until 13).flatMap { w ->
            val n = if (w in metWeeks) 5 else missedDays.getValue(w)
            (0 until n).map { day("2026-06-01").plus(DatePeriod(days = w * 7 + it)) }
        }.toSet()
        val stats = goalStats(reading, done, wednesday)
        assertEquals(13, stats.strip.size)
        assertEquals((0 until 13).map { if (it in metWeeks) 1f else 0f }, stats.strip.map { it.fill })
        assertEquals(9 to 13, stats.met to stats.of)
        assertEquals(3, stats.longest)
        assertEquals(59, stats.days)
        assertEquals(listOf("JUN 4 of 5", "JUL 3 of 4", "AUG 2 of 4"), stats.months.map { "${it.label} ${it.met} of ${it.of}" })
        assertEquals("5 times a week · Jun 1 – Aug 30 · ended", goalDetailLine(reading, wednesday))
        assertEquals("3 weeks", goalPeriodsText(stats.longest, reading))
    }

    @Test
    fun endingAGoalMidweekDoesntMakeThatWeekAMiss() {
        // 2 a week from Aug 31: four weeks met, then 1 of 2 by Tuesday. Ended on Wednesday, it ran until Tuesday.
        val twice = goal("g", exercise, Goal.WEEKLY, times = 2, start = "2026-08-31")
        val done = (0 until 4).flatMap { w -> listOf(0, 2).map { day("2026-08-31").plus(DatePeriod(days = w * 7 + it)) } }.toSet() + day("2026-09-28")
        val running = goalStats(twice, done, wednesday)
        assertEquals(4 to 4, running.met to running.of)
        assertEquals(0.5f, running.strip.last().fill)

        val ended = goalStats(twice.copy(endDate = tuesday.toString(), archived = true), done, wednesday)
        assertEquals(4 to 4, ended.met to ended.of) // not 4 of 5
        assertTrue(ended.strip.last().cut)
        assertFalse(ended.strip.last().current)
        assertEquals(0.5f, ended.strip.last().fill)
        assertEquals(listOf("AUG 1: 1 of 1", "SEP 4: 3 of 3"), ended.months.map { "${it.label} ${it.span}: ${it.met} of ${it.of}" })
        // A cut week that was met still counts.
        assertEquals(5 to 5, goalStats(twice.copy(endDate = tuesday.toString(), archived = true), done + tuesday, wednesday).let { it.met to it.of })
    }

    @Test
    fun anArchivedGoalWithNoEndDateRunsToItsLastDoneDay() {
        // A .daylio's end_date -1: every day from Jan 5, done its first 100 days, then archived.
        val daily = goal("g", squats, start = "2026-01-05", archived = true)
        val hundred = generateSequence(day("2026-01-05")) { it.plus(DatePeriod(days = 1)) }.take(100).toSet() // to Tue Apr 14
        val stats = goalStats(daily, hundred, wednesday)
        assertEquals(13 to 13, stats.met to stats.of)
        assertEquals(15, stats.longest) // 14 full weeks and Monday–Tuesday of the 15th
        assertEquals(100, stats.days)
        assertTrue(stats.strip.none { it.current })

        // Its activity done again under a later goal (Start again, or Daylio's replacement) doesn't stretch it.
        val later = goal("g2", squats, start = "2026-09-01")
        val all = hundred + generateSequence(day("2026-09-01")) { it.plus(DatePeriod(days = 1)) }.takeWhile { it <= wednesday }
        val mine = goalDone(daily, listOf(daily, later), mapOf("asquats" to all))
        assertEquals(hundred, mine)
        assertEquals(stats, goalStats(daily, mine, wednesday))
        assertEquals(all, goalDone(later, listOf(daily, later), mapOf("asquats" to all)))
        // MoodState's stats go through goalDone.
        val entries = all.map { entry(it, squats) }
        assertEquals(100, state(LocalDateTime(2026, 9, 30, 9, 0), entries, goals = listOf(daily, later)).goalStats(daily).days)
        // Never done: it ran its first day only.
        assertEquals(0 to 0, goalStats(daily, emptySet(), wednesday).let { it.met to it.of })
    }

    @Test
    fun aDailyGoalWithNoDueDayLeftThisWeekSaysSo() {
        // Monday to Friday, added on Saturday.
        val weekdays = goal("g", mediterranean, weekdays = GOAL_WEEK.take(5), start = "2026-10-03")
        val s = state(LocalDateTime(2026, 10, 3, 10, 0), emptyList(), goals = listOf(weekdays))
        assertEquals(listOf("not this week"), s.todayGoals.map { it.count })
        assertNull(s.goalLine)
    }

    @Test
    fun theStripShowsTheLastThirteenAndTheLongestRunIsEver() {
        val daily = goal("g", squats, start = "2026-01-05")
        val done = generateSequence(day("2026-01-05")) { it.plus(DatePeriod(days = 1)) }.takeWhile { it < day("2026-05-04") }.toSet() // 17 full weeks
        val stats = goalStats(daily, done, wednesday)
        assertEquals(GOAL_STRIP, stats.strip.size)
        assertEquals(0 to 12, stats.met to stats.of)
        assertEquals(17, stats.longest)
        assertEquals(119, stats.days)
    }

    @Test
    fun theFirstStateAlreadyHasTheGoals() = runTest {
        // Today lays out its goals line (and its two trims) from the first frame: the goals don't wait for the other
        // tables, which here never arrive.
        Dispatchers.setMain(UnconfinedTestDispatcher(testScheduler))
        try {
            val memory = MemoryMoodDao(MoodLists(moods = DEFAULT_MOODS, activities = activities, goals = owners))
            val slow = object : MoodDao by memory {
                override fun moods(): Flow<List<Mood>> = flow { awaitCancellation() }
            }
            val viewModel = MoodViewModel(MoodRepository(slow, memory::transaction, Clock.System, { TimeZone.UTC }), MoodSettings(MemoryPreferences()))
            val first = viewModel.state.filterNotNull().first()
            viewModel.viewModelScope.coroutineContext.job.cancelAndJoin() // before Main goes back
            assertFalse(first.loaded)
            assertEquals(owners.map { it.uid }, first.goals.map { it.uid })
        } finally {
            Dispatchers.resetMain()
        }
    }

    // ---- words ----

    @Test
    fun frequencyAndDetailWords() {
        assertEquals("Every day", goalFrequency(goal("g", squats)))
        assertEquals("Every day", goalFrequency(goal("g", squats, weekdays = emptyList())))
        assertEquals("Weekdays", goalFrequency(goal("g", squats, weekdays = GOAL_WEEK.take(5))))
        assertEquals("Mon, Wed, Fri", goalFrequency(goal("g", squats, weekdays = listOf("FRIDAY", "MONDAY", "WEDNESDAY"))))
        assertEquals("2 times a week", goalFrequency(goal("g", exercise, Goal.WEEKLY, times = 2)))
        assertEquals("Once a week", goalFrequency(goal("g", exercise, Goal.WEEKLY, times = 1)))
        assertEquals("8 times a month", goalFrequency(goal("g", exercise, Goal.MONTHLY, times = 8)))

        assertEquals("Every day · since Jun 1", goalDetailLine(goal("g", squats, start = "2026-06-01"), wednesday))
        assertEquals("Weekdays · Mar 4, 2024 – Jan 2, 2025 · ended", goalDetailLine(goal("g", squats, weekdays = GOAL_WEEK.take(5), start = "2024-03-04", end = "2025-01-02"), wednesday))
        // One past year is said once.
        assertEquals("5 times a week · Jun 1 – Aug 30, 2024 · ended", goalDetailLine(goal("g", exercise, Goal.WEEKLY, times = 5, start = "2024-06-01", end = "2024-08-30"), wednesday))
        assertEquals("Every day · Dec 1, 2025 – Feb 1 · ended", goalDetailLine(goal("g", squats, start = "2025-12-01", end = "2026-02-01"), wednesday))
        assertEquals("Every day · from Jun 1 · ended", goalDetailLine(goal("g", squats, start = "2026-06-01", archived = true), wednesday))
        assertEquals("1 week", goalPeriodsText(1, goal("g", squats)))
        assertEquals("2 months", goalPeriodsText(2, goal("g", exercise, Goal.MONTHLY, times = 3)))
    }

    @Test
    fun theExplainingLine() {
        assertEquals("A week is met when 3 of its days, Monday to Sunday, have walk. It starts counting today.", goalMetLine(Goal.WEEKLY, emptyList(), 3, "walk"))
        assertEquals("A week is met when 1 of its days, Monday to Sunday, has walk. It starts counting today.", goalMetLine(Goal.WEEKLY, emptyList(), 1, "walk"))
        assertEquals("A month is met when 8 of its days have walk. It starts counting today.", goalMetLine(Goal.MONTHLY, emptyList(), 8, "walk"))
        assertEquals("A day is met when that day's entry has walk. It starts counting today.", goalMetLine(Goal.DAILY, GOAL_WEEK, 1, "walk"))
        assertEquals("A weekday is met when that day's entry has walk. It starts counting today.", goalMetLine(Goal.DAILY, GOAL_WEEK.take(5), 1, "walk"))
        assertEquals(
            "A Monday, Wednesday or Friday is met when that day's entry has walk. It starts counting today.",
            goalMetLine(Goal.DAILY, listOf("MONDAY", "WEDNESDAY", "FRIDAY"), 1, "walk"),
        )
    }

    // ---- changes, the setting, backups ----

    private var nowMillis = LocalDateTime(2026, 9, 30, 10, 0).toInstant(TimeZone.UTC).toEpochMilliseconds()
    private val clock = object : Clock {
        override fun now() = Instant.fromEpochMilliseconds(nowMillis)
    }
    private var uids = 0

    @Test
    fun addEditEndStartAgainAndDeleteAllSetTheUpdatedTime() = runTest {
        val dao = MemoryMoodDao(MoodLists(moods = DEFAULT_MOODS, activities = activities, goals = listOf(owners[0].copy(order = 4))))
        val repository = MoodRepository(dao, dao::transaction, clock, { TimeZone.UTC }, { "n${uids++}" })
        val start = nowMillis

        val walk = repository.addGoal("aexercise", Goal.WEEKLY, times = 3)
        assertEquals(Goal("n0", "aexercise", repeat = Goal.WEEKLY, times = 3, startDate = "2026-09-30", order = 5, createdEpochMillis = start, updatedEpochMillis = start), walk)
        assertEquals(listOf("MONDAY", "FRIDAY"), repository.addGoal("asquats", Goal.DAILY, listOf("FRIDAY", "MONDAY")).weekdays)
        assertEquals(GOAL_WEEK, repository.addGoal("asquats", Goal.DAILY).weekdays) // none picked = every day
        assertEquals("Pick an activity.", assertFailsWith<RuleBroken> { repository.addGoal("nope", Goal.DAILY) }.message)
        assertEquals("A weekly goal is 1 to 6 days.", assertFailsWith<RuleBroken> { repository.addGoal("asquats", Goal.WEEKLY, times = 7) }.message)

        nowMillis += 60_000
        repository.editGoal(walk.copy(times = 4, name = "walks"))
        val edited = dao.allGoals().single { it.uid == "n0" }
        assertEquals(4, edited.times)
        assertEquals(start to nowMillis, edited.createdEpochMillis to edited.updatedEpochMillis)

        nowMillis += 60_000
        repository.endGoal("gkitchen")
        val ended = dao.allGoals().single { it.uid == "gkitchen" }
        assertEquals("2026-09-29" to true, ended.endDate to ended.archived)
        assertEquals(nowMillis, ended.updatedEpochMillis)
        repository.endGoal("n0") // started today: it ends today
        assertEquals("2026-09-30", dao.allGoals().single { it.uid == "n0" }.endDate)
        repository.endGoal("gkitchen") // already ended: left as it is
        assertEquals(ended, dao.allGoals().single { it.uid == "gkitchen" })

        nowMillis += 60_000
        val again = repository.startGoalAgain("gkitchen")
        assertEquals(owners[0].copy(uid = again.uid, startDate = "2026-09-30", order = 4, createdEpochMillis = nowMillis, updatedEpochMillis = nowMillis), again)
        assertEquals(ended, dao.allGoals().single { it.uid == "gkitchen" }) // the old one keeps its history

        repository.deleteGoal("gkitchen")
        assertFalse(dao.allGoals().any { it.uid == "gkitchen" })
    }

    @Test
    fun theOnTodaySwitchIsASettingThatTravelsInBackupsAndBringBack() = runTest {
        val settings = MoodSettings(MemoryPreferences())
        settings.setGoalOnToday("gsquats", false)
        settings.setGoalOnToday("gmed", false)
        settings.setGoalOnToday("gmed", true)
        val prefs = settings.prefs.first()
        assertEquals(setOf("gsquats"), prefs.hiddenGoals)
        settings.replace(MoodPrefs())
        assertEquals(MoodPrefs(), settings.prefs.first())
        settings.replace(prefs)
        assertEquals(prefs, settings.prefs.first())

        val json = Json { encodeDefaults = true; ignoreUnknownKeys = true }
        val lists = MoodLists(moods = DEFAULT_MOODS, activities = activities, goals = owners)
        val read = readMood(json, moodJson(json, lists), moodSettingsJson(json, prefs.copy(hiddenGoals = setOf("gsquats", "gexercise"))))
        assertEquals(owners.toSet(), read.lists.goals.toSet())
        assertEquals(setOf("gsquats", "gexercise"), read.prefs.hiddenGoals)
        assertEquals("""["gexercise","gsquats"]""", moodSettingsJson(json, read.prefs).getValue("goalsHiddenFromToday").toString())

        // Bring back: a phone still showing every goal takes the copy's choice; one that chose keeps its own.
        assertEquals(read.prefs.hiddenGoals, bringBackMood(MoodLists(), MoodPrefs(), read).prefs.hiddenGoals)
        assertEquals(setOf("gmed"), bringBackMood(MoodLists(), MoodPrefs(hiddenGoals = setOf("gmed")), read).prefs.hiddenGoals)
        assertEquals(owners.toSet(), bringBackMood(MoodLists(), MoodPrefs(), read).lists.goals.toSet())
    }
}
