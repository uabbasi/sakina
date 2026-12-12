package io.abbasi.daybook.mood

import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime

class MoodRulesTest {
    private val today = LocalDate(2026, 10, 14) // a Wednesday
    private fun at(date: LocalDate, hour: Int, minute: Int) = LocalDateTime(date.year, date.month, date.day, hour, minute)
    private fun days(vararg daysAgo: Int) = daysAgo.mapTo(HashSet()) { LocalDate.fromEpochDays(today.toEpochDays() - it) }

    // ---- uids ----

    @Test
    fun hashedUidsMatchThePythonReader() {
        // Values from server/daylio_csv.py's uid().
        assertEquals("clb4goozhh7p", hashedUid("activity", "reading"))
        assertEquals("zj4x3age6ps3", hashedUid("activity", "good sleep"))
        assertEquals("sdihiphcduvv", hashedUid("group", "everyday"))
        assertEquals("3xpqhubbdkxw", hashedUid("group", "other"))
        assertEquals("fseu7jswbxy5", hashedUid("entry", "2026-10-11:0"))
        assertEquals("6wmn7qci5e3g", hashedUid("mood", "4:calm"))
        assertEquals("3zg7i2aixx5h", hashedUid("activity", "café ☕")) // UTF-8, not UTF-16
    }

    @Test
    fun theKindPrefixKeepsAGroupAndAnActivityWithTheSameNameApart() {
        assertEquals("um67febvp6xp", hashedUid("group", "reading"))
        assertTrue(hashedUid("group", "reading") != hashedUid("activity", "reading"))
    }

    @Test
    fun randomUidsAreTwelveCharactersOfTheBase32Alphabet() {
        val random = Random(7)
        repeat(200) { assertTrue(Regex("[a-z2-7]{12}").matches(randomUid(random))) }
    }

    // ---- defaults ----

    @Test
    fun fiveDefaultMoodsWithFixedUidsDaylioNamesAndZeroTimes() {
        assertEquals(listOf("mood-5", "mood-4", "mood-3", "mood-2", "mood-1"), DEFAULT_MOODS.map { it.uid })
        assertEquals(listOf("rad", "good", "meh", "bad", "awful"), DEFAULT_MOODS.map { it.name })
        assertEquals(listOf(5, 4, 3, 2, 1), DEFAULT_MOODS.map { it.level })
        assertTrue(DEFAULT_MOODS.all { it.isDefault && !it.archived && it.icon == Mood.FACE && it.updatedEpochMillis == 0L })
    }

    @Test
    fun theStarterSetIsTwelveActivitiesInEverydayWithHashedUids() {
        val (group, activities) = starterSet()
        assertEquals("Everyday", group.name)
        assertEquals(hashedUid("group", "everyday"), group.uid)
        assertEquals(
            listOf("family", "friends", "work", "exercise", "walking", "reading", "cooking", "outside", "rest", "good sleep", "bad sleep", "tired"),
            activities.map { it.name },
        )
        assertEquals((0..11).toList(), activities.map { it.order })
        assertTrue(activities.all { it.groupUid == group.uid && it.uid == hashedUid("activity", it.name) && it.icon.isNotEmpty() })
        assertTrue(activities.all { it.createdEpochMillis == 0L && it.updatedEpochMillis == 0L }) // the owner's own definitions win
        assertEquals(starterSet(), starterSet()) // the same on every phone
    }

    @Test
    fun moodShowsOnlyForTheOwnerOrTheDevBuild() {
        assertTrue(moodAllowed("owner@example.test", isDevBuild = false, ownerLogin = "owner@example.test"))
        assertTrue(moodAllowed(null, isDevBuild = true, ownerLogin = "owner@example.test"))
        assertFalse(moodAllowed("someone@example.com", isDevBuild = false, ownerLogin = "owner@example.test"))
        assertFalse(moodAllowed(null, isDevBuild = false, ownerLogin = "owner@example.test")) // before the first backup, a release install is family
        assertFalse(moodAllowed("OWNER@example.test", isDevBuild = false, ownerLogin = "owner@example.test"))
    }

    // ---- the 3:00 AM rule ----

    @Test
    fun beforeThreeAnEntryGoesToYesterdayAt1159WhenYesterdayIsEmpty() {
        assertEquals(NewEntrySlot(LocalDate(2026, 10, 13), 1439), newEntrySlot(at(today, 0, 0), yesterdayHasEntry = false))
        assertEquals(NewEntrySlot(LocalDate(2026, 10, 13), 1439), newEntrySlot(at(today, 2, 59), yesterdayHasEntry = false))
    }

    @Test
    fun beforeThreeAnEntryIsTodayNowWhenYesterdayHasOne() {
        assertEquals(NewEntrySlot(today, 90), newEntrySlot(at(today, 1, 30), yesterdayHasEntry = true))
    }

    @Test
    fun fromThreeOnAnEntryIsTodayNow() {
        assertEquals(NewEntrySlot(today, 180), newEntrySlot(at(today, 3, 0), yesterdayHasEntry = false))
        assertEquals(NewEntrySlot(today, 1301), newEntrySlot(at(today, 21, 41), yesterdayHasEntry = false))
    }

    @Test
    fun theFacesLabelAsksAboutYesterdayOnlyWhenTheRuleFilesThere() {
        assertEquals("HOW WAS YESTERDAY", facesLabel(newEntrySlot(at(today, 1, 0), yesterdayHasEntry = false), today))
        assertEquals("HOW'S YOUR DAY", facesLabel(newEntrySlot(at(today, 1, 0), yesterdayHasEntry = true), today))
        assertEquals("HOW'S YOUR DAY", facesLabel(newEntrySlot(at(today, 9, 0), yesterdayHasEntry = false), today))
    }

    @Test
    fun theRuleCrossesAMonthAndAYear() {
        assertEquals(NewEntrySlot(LocalDate(2025, 12, 31), 1439), newEntrySlot(LocalDateTime(2026, 1, 1, 0, 30), yesterdayHasEntry = false))
    }

    // ---- sheet title and the future ----

    @Test
    fun theSheetTitleNamesTheDay() {
        assertEquals("How's your day?", sheetTitle(today, today))
        assertEquals("How was yesterday?", sheetTitle(LocalDate(2026, 10, 13), today))
        assertEquals("How was Monday?", sheetTitle(LocalDate(2026, 10, 12), today))
        assertEquals("How was Thursday?", sheetTitle(LocalDate(2026, 10, 8), today)) // 6 days ago
        assertEquals("How was Oct 7?", sheetTitle(LocalDate(2026, 10, 7), today)) // 7 days ago
        assertEquals("How was Sep 12?", sheetTitle(LocalDate(2026, 9, 12), today))
    }

    @Test
    fun anEntryCanNeverBeLaterThanNow() {
        val now = at(today, 21, 41)
        assertFalse(isFuture(today, 1301, now))
        assertTrue(isFuture(today, 1302, now))
        assertTrue(isFuture(LocalDate(2026, 10, 15), 0, now))
        assertFalse(isFuture(LocalDate(2026, 10, 13), 1439, now))
    }

    // ---- streak ----

    @Test
    fun theRunEndsTodayWhenTodayHasAnEntry() {
        assertEquals(3, daysInARow(days(0, 1, 2, 4), today))
    }

    @Test
    fun anEmptyTodayDoesNotBreakTheRunThatEndedYesterday() {
        assertEquals(2, daysInARow(days(1, 2, 4, 5), today))
    }

    @Test
    fun aGapBeforeYesterdayEndsTheRun() {
        assertEquals(0, daysInARow(days(2, 3, 4), today))
        assertEquals(0, daysInARow(emptySet(), today))
    }

    @Test
    fun backfillingAMissedDayRepairsTheRun() {
        val withGap = days(0, 1, 3, 4, 5)
        assertEquals(2, daysInARow(withGap, today))
        assertEquals(6, daysInARow(withGap + days(2), today))
    }

    @Test
    fun theLongestRunEver() {
        assertEquals(4, longestRun(days(0, 1, 5, 6, 7, 8, 10)))
        assertEquals(0, longestRun(emptySet()))
        // Across a leap day.
        assertEquals(3, longestRun(setOf(LocalDate(2028, 2, 28), LocalDate(2028, 2, 29), LocalDate(2028, 3, 1))))
    }

    @Test
    fun yesterdaysLineShowsOnlyWhenAddingYesterdayKeepsARunGoing() {
        assertTrue(yesterdayOpen(days(2, 3), today))
        assertTrue(yesterdayOpen(days(0, 2), today)) // today already logged, yesterday still open
        assertFalse(yesterdayOpen(days(1, 2), today)) // yesterday has one
        assertFalse(yesterdayOpen(days(3, 4), today)) // an old gap is never a daily reminder
        assertFalse(yesterdayOpen(emptySet(), today))
    }

    // ---- day mood ----

    @Test
    fun aDaysMoodIsTheMeanOfItsEntriesAndItsColorTheNearestLevel() {
        val entries = listOf(
            MoodEntry(uid = "a", date = "2026-10-13", minuteOfDay = 480, moodUid = "mood-5"),
            MoodEntry(uid = "b", date = "2026-10-13", minuteOfDay = 1260, moodUid = "mood-2"),
            MoodEntry(uid = "c", date = "2026-10-12", minuteOfDay = 1260, moodUid = "mood-4"),
            MoodEntry(uid = "d", date = "2026-10-11", minuteOfDay = 1260, moodUid = "unknown"),
        )
        val moods = dayMoods(entries, DEFAULT_MOODS)
        assertEquals(mapOf(LocalDate(2026, 10, 13) to 3.5, LocalDate(2026, 10, 12) to 4.0), moods)
        assertEquals(4, nearestLevel(3.5))
        assertEquals(3, nearestLevel(3.49))
        assertEquals(1, nearestLevel(0.2))
        assertEquals(setOf(LocalDate(2026, 10, 13), LocalDate(2026, 10, 12), LocalDate(2026, 10, 11)), entryDays(entries))
    }

    @Test
    fun clockTextIsTwelveHourWithNoLeadingZero() {
        assertEquals("12:05 AM", clockText(5))
        assertEquals("9:41 PM", clockText(1301))
        assertEquals("12:00 PM", clockText(720))
        assertEquals("11:59 PM", clockText(1439))
    }
}
