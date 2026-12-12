package io.abbasi.daybook.mood

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.datetime.LocalDateTime

class MoodValidationTest {
    private val group = namedGroup("Hobbies")
    private val reading = Activity(uid = "aread", name = "reading", groupUid = group.uid)
    private val archived = Activity(uid = "aold", name = "old hobby", groupUid = group.uid, archived = true)
    private val energy = Scale(uid = "senergy", name = "Energy", type = Scale.TEXT, steps = listOf("Drained", "Low", "OK", "Good", "Full"))
    private val stress = Scale(uid = "sstress", name = "Stress", type = Scale.NUMBER, min = 1, max = 10, unit = "points", higherIsBetter = false)
    private val sleep = Scale(uid = "ssleep", name = "Sleep time", type = Scale.TIME)
    private val now = LocalDateTime(2026, 10, 14, 21, 41)
    private val entry = MoodEntry(uid = "e1", date = "2026-10-14", minuteOfDay = 1301, moodUid = "mood-4")

    private fun problem(e: MoodEntry) = entryProblem(e, now, DEFAULT_MOODS, listOf(reading, archived), listOf(energy, stress, sleep))

    // ---- names ----

    @Test
    fun activityNamesAreTrimmedOneToFortyWithNoPipe() {
        assertNull(activityNameProblem("  kite flying ", listOf(reading)))
        assertEquals("Give it a name.", activityNameProblem("   ", listOf(reading)))
        assertNull(activityNameProblem("x".repeat(40), emptyList()))
        assertEquals("Names are up to 40 characters.", activityNameProblem("x".repeat(41), emptyList()))
        assertEquals("Names can't contain |.", activityNameProblem("tea | cake", emptyList()))
    }

    @Test
    fun anActivityNameCantMatchAnotherIgnoringCase() {
        assertEquals("You already have reading.", activityNameProblem("Reading ", listOf(reading)))
        assertNull(activityNameProblem("Reading", listOf(reading), selfUid = reading.uid)) // renaming itself
        assertEquals("You already have old hobby.", activityNameProblem("OLD HOBBY", listOf(archived))) // archived too
    }

    @Test
    fun groupAndMoodNameLimits() {
        assertNull(groupNameProblem("Hobbies"))
        assertEquals("Names are up to 40 characters.", groupNameProblem("x".repeat(41)))
        assertNull(moodProblem(Mood(uid = "m", level = 4, name = "calm", icon = "🌿")))
        assertEquals("Names are up to 30 characters.", moodProblem(Mood(uid = "m", level = 4, name = "x".repeat(31))))
        assertEquals("A mood's level is 1 to 5.", moodProblem(Mood(uid = "m", level = 6, name = "wild")))
        assertEquals("A default mood can't be archived.", moodProblem(DEFAULT_MOODS[0].copy(archived = true)))
    }

    @Test
    fun scaleNamesAreLettersAndSpaces() {
        assertNull(scaleProblem(energy))
        assertNull(scaleProblem(Scale(uid = "s", name = "Food Healthiness", type = Scale.TEXT, steps = listOf("Poor", "Mixed", "Great"))))
        assertEquals("Letters and spaces only.", scaleProblem(sleep.copy(name = "Sleep-time")))
        assertEquals("Letters and spaces only.", scaleProblem(sleep.copy(name = "Sleep 2")))
        assertEquals("Letters and spaces only.", scaleProblem(sleep.copy(name = "Énergie"))) // the reporting tool reads ASCII letters
        assertEquals("Names are up to 22 characters.", scaleProblem(sleep.copy(name = "x".repeat(23))))
    }

    @Test
    fun stepNamesHaveNoDigitsPipeOrColonAndThereAreThreeToTen() {
        val problem = "Step names can't contain numbers, | or :."
        assertEquals(problem, scaleProblem(energy.copy(steps = listOf("Low", "OK 2", "High"))))
        assertEquals(problem, scaleProblem(energy.copy(steps = listOf("Low", "OK|fine", "High"))))
        assertEquals(problem, scaleProblem(energy.copy(steps = listOf("Low", "OK:", "High"))))
        assertEquals("Names are up to 20 characters.", scaleProblem(energy.copy(steps = listOf("Low", "x".repeat(21), "High"))))
        assertEquals("A text scale has 3 to 10 steps.", scaleProblem(energy.copy(steps = listOf("Low", "High"))))
        assertEquals("A text scale has 3 to 10 steps.", scaleProblem(energy.copy(steps = List(11) { "Step" })))
    }

    @Test
    fun numberScalesRunWithinZeroToTenThousandWithAShortUnit() {
        assertNull(scaleProblem(stress))
        assertNull(scaleProblem(stress.copy(min = 0, max = 10_000, unit = "")))
        val range = "The range is 0 to 10,000, low to high."
        assertEquals(range, scaleProblem(stress.copy(min = 5, max = 5)))
        assertEquals(range, scaleProblem(stress.copy(min = -1)))
        assertEquals(range, scaleProblem(stress.copy(max = 10_001)))
        assertEquals(range, scaleProblem(stress.copy(max = null)))
        assertEquals("A unit is up to 10 letters.", scaleProblem(stress.copy(unit = "centimetres")))
        assertEquals("A unit is up to 10 letters.", scaleProblem(stress.copy(unit = "km/h")))
        assertEquals("A scale shows an average or a sum.", scaleProblem(stress.copy(metric = "median")))
    }

    @Test
    fun goalLimits() {
        val weekly = Goal(uid = "g", activityUid = reading.uid, repeat = Goal.WEEKLY, times = 5, startDate = "2026-09-01")
        assertNull(goalProblem(weekly))
        assertEquals("A weekly goal is 1 to 6 days.", goalProblem(weekly.copy(times = 7)))
        assertNull(goalProblem(weekly.copy(repeat = Goal.MONTHLY, times = 31)))
        assertEquals("A monthly goal is 1 to 31 times.", goalProblem(weekly.copy(repeat = Goal.MONTHLY, times = 32)))
        assertNull(goalProblem(weekly.copy(repeat = Goal.DAILY, weekdays = listOf("MONDAY", "FRIDAY"))))
        assertEquals("Pick at least one day.", goalProblem(weekly.copy(repeat = Goal.DAILY)))
        assertEquals("A note is up to 500 characters.", goalProblem(weekly.copy(note = "x".repeat(501))))
        assertEquals("The end comes before the start.", goalProblem(weekly.copy(endDate = "2026-08-31")))
    }

    // ---- entries ----

    @Test
    fun aPlainEntryIsFine() {
        assertNull(problem(entry))
        assertNull(problem(entry.copy(activityUids = setOf(reading.uid, archived.uid)))) // archived stays on old entries
    }

    @Test
    fun theFutureIsBlocked() {
        assertEquals("That day hasn't come yet.", problem(entry.copy(minuteOfDay = 1302)))
        assertEquals("That day hasn't come yet.", problem(entry.copy(date = "2026-10-15", minuteOfDay = 0)))
        assertNull(problem(entry.copy(date = "2018-03-01")))
    }

    @Test
    fun anEntryNeedsARealDateTimeAndMood() {
        assertEquals("Pick a date.", problem(entry.copy(date = "2026-02-30")))
        assertEquals("Pick a time.", problem(entry.copy(minuteOfDay = 1440)))
        assertEquals("Pick a mood.", problem(entry.copy(moodUid = "mood-9")))
        assertEquals("An activity is missing. Try again.", problem(entry.copy(activityUids = setOf("gone"))))
    }

    @Test
    fun scaleValuesStayInRange() {
        assertNull(problem(entry.copy(scaleValues = mapOf(energy.uid to 5, stress.uid to 1, sleep.uid to 1440))))
        assertEquals("A scale value is out of range.", problem(entry.copy(scaleValues = mapOf(energy.uid to 6))))
        assertEquals("A scale value is out of range.", problem(entry.copy(scaleValues = mapOf(stress.uid to 0)))) // the reporting tool reads 0 as not logged
        assertEquals("A scale value is out of range.", problem(entry.copy(scaleValues = mapOf(sleep.uid to 1441))))
        assertEquals("A scale value is out of range.", problem(entry.copy(scaleValues = mapOf("gone" to 1))))
    }

    @Test
    fun noteLimits() {
        assertNull(problem(entry.copy(noteTitle = "x".repeat(200), noteHtml = "x".repeat(200_000))))
        assertEquals("A title is up to 200 characters.", problem(entry.copy(noteTitle = "x".repeat(201))))
        assertEquals("A note is up to 200,000 characters.", problem(entry.copy(noteHtml = "x".repeat(200_001))))
    }
}
