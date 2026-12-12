package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.myfastingapp.app.backup.ImportedBackup
import org.myfastingapp.app.backup.SessionBackup
import org.myfastingapp.app.backup.WeightBackup
import org.myfastingapp.app.backup.bringBack
import org.myfastingapp.app.backup.bringBackDone
import org.myfastingapp.app.backup.bringBackOverlapNote
import org.myfastingapp.app.backup.bringBackQuestion
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightUnit
import kotlin.random.Random

class BringBackTest {
    private val h = 60 * 60 * 1_000L
    private val day = 24 * h
    private val t0 = 1_760_000_000_000L // mid-October 2025
    private val now = t0 + 30 * day

    @Test
    fun oldPhoneEndsAStaleFastAfterTheMove() {
        // The old phone's copy: two real fasts, then one left running at the move and ended 3 days later.
        val copy = copyOf(
            sessions = listOf(
                row(t0, t0 + 16 * h),
                row(t0 + day, t0 + day + 16 * h),
                row(t0 + 2 * day, t0 + 5 * day),
            ),
        )
        // Meanwhile the new phone logged two real fasts inside that stale one.
        val phone = listOf(fast(1, t0 + 3 * day, t0 + 3 * day + 18 * h), fast(2, t0 + 4 * day, t0 + 4 * day + 16 * h))

        val result = bringBack(phone, emptyList(), UserSettings(), copy, now)

        assertEquals(listOf(t0, t0 + day, t0 + 3 * day, t0 + 4 * day), result.sessions.map { it.startEpochMillis })
        assertEquals(listOf(1L, 2L), result.sessions.filter { it.id != 0L }.map { it.id })
        assertEquals(2, result.addedFasts)
        assertEquals(0, result.replacedFasts)
        assertEquals(1, result.overlaps)
        assertValid(result.sessions)
    }

    @Test
    fun newPhoneEndsAStaleFastItWasRestoredWith() {
        // The new phone came with the old phone's running fast and ended it days later.
        val phone = listOf(fast(1, t0, t0 + 3 * day))
        // The old phone ended that fast on time and logged another one before it was erased.
        val copy = copyOf(sessions = listOf(row(t0, t0 + 17 * h), row(t0 + day, t0 + day + 16 * h)))

        val result = bringBack(phone, emptyList(), UserSettings(), copy, now)

        assertEquals(listOf(t0 to t0 + 17 * h, t0 + day to t0 + day + 16 * h), result.sessions.map { it.startEpochMillis to it.endEpochMillis })
        assertEquals(2, result.addedFasts)
        assertEquals(1, result.replacedFasts)
        assertEquals(2, result.overlaps)
        assertEquals("Added 2 fasts and 0 weigh-ins. Replaced 1 fast with a shorter copy.", bringBackDone(result))
    }

    @Test
    fun staleRunningFastFromTheCopyIsLeftOut() {
        val phone = listOf(fast(1, now - 3 * h, null))
        val copy = copyOf(sessions = listOf(row(t0, null), row(t0 - day, t0 - day + 16 * h)))

        val result = bringBack(phone, emptyList(), UserSettings(), copy, now)

        assertEquals(1, result.sessions.count { it.endEpochMillis == null })
        assertEquals(now - 3 * h, result.sessions.single { it.endEpochMillis == null }.startEpochMillis)
        assertEquals(1, result.addedFasts)
        assertValid(result.sessions)
    }

    @Test
    fun exactDuplicatesCountOnceAsThePhonesRow() {
        val phone = listOf(fast(5, t0, t0 + 16 * h), fast(6, now - h, null))
        val copy = copyOf(
            sessions = listOf(row(t0, t0 + 16 * h), row(now - h, null), row(t0, t0 + 16 * h)),
            weights = listOf(weighIn(t0, 80.0), weighIn(t0, 80.0), weighIn(t0, 80.5)),
        )

        val result = bringBack(phone, listOf(WeightEntry(9, 80.0, t0, t0)), UserSettings(), copy, now)

        assertEquals(listOf(5L, 6L), result.sessions.map { it.id })
        assertEquals(0, result.addedFasts)
        assertEquals(0, result.overlaps)
        // Same time, different weight: a different weigh-in.
        assertEquals(listOf(80.0, 80.5), result.weights.map { it.weightKg })
        assertEquals(9L, result.weights.first().id)
        assertEquals(1, result.addedWeights)
    }

    @Test
    fun runningItTwiceChangesNothing() {
        val phone = listOf(fast(1, t0, t0 + 3 * day), fast(2, t0 + 5 * day, t0 + 5 * day + 16 * h), fast(3, now - 2 * h, null))
        val copy = copyOf(
            sessions = listOf(row(t0, t0 + 17 * h), row(t0 + day, t0 + day + 16 * h), row(t0 + 4 * day, null), row(t0 - day, t0 - day + 20 * h)),
            weights = listOf(weighIn(t0, 81.0), weighIn(t0 + day, 80.6)),
            settings = UserSettings(weightUnit = WeightUnit.KG, targetWeightKg = 75.0),
        )

        val once = bringBack(phone, listOf(WeightEntry(1, 82.0, t0 - day, t0)), UserSettings(), copy, now)
        val twice = bringBack(once.sessions, once.weights, once.settings, copy, now)

        assertEquals(once.sessions, twice.sessions)
        assertEquals(once.weights, twice.weights)
        assertEquals(once.settings, twice.settings)
        assertEquals(0, twice.addedFasts)
        assertEquals(0, twice.addedWeights)
        assertEquals(0, twice.replacedFasts)
    }

    @Test
    fun settingsStillAtTheirDefaultTakeTheCopysValues() {
        val schedule = FastingSchedule(startMinuteOfDay = 19 * 60, isSet = true)
        val phone = UserSettings(defaultPlanId = "18_6", skipStartNudgesOn = java.time.LocalDate.of(2026, 9, 27))
        val copy = copyOf(
            sessions = listOf(row(t0, t0 + 16 * h)),
            settings = UserSettings(defaultPlanId = "20_4", weightUnit = WeightUnit.KG, targetWeightKg = 72.0, schedule = schedule),
        )

        val settings = bringBack(emptyList(), emptyList(), phone, copy, now).settings

        assertEquals("18_6", settings.defaultPlanId) // chosen on the phone: kept
        assertEquals(WeightUnit.KG, settings.weightUnit)
        assertEquals(72.0, settings.targetWeightKg!!, 0.0)
        assertEquals(schedule, settings.schedule)
        assertEquals(phone.skipStartNudgesOn, settings.skipStartNudgesOn)
    }

    @Test
    fun randomMergesNeverOverlapNorLoseAFastWithoutAShorterOneInItsPlace() {
        val random = Random(42)
        repeat(300) {
            val phone = randomFasts(random, random.nextInt(0, 12)).mapIndexed { i, f -> f.copy(id = i + 1L) }
            val copy = copyOf(sessions = randomRows(random, random.nextInt(0, 15)))

            val result = bringBack(phone, emptyList(), UserSettings(), copy, now)

            assertValid(result.sessions)
            // Every left-out fast, the phone's or the copy's, overlaps a kept one that is no longer.
            val candidates = phone + copy.sessions.map { fast(0, it.startEpochMillis, it.endEpochMillis) }
            candidates.filter { c -> result.sessions.none { it.startEpochMillis == c.startEpochMillis && it.endEpochMillis == c.endEpochMillis } }
                .forEach { left ->
                    assertTrue(result.sessions.any { overlaps(it, left) && it.durationMillis(now) <= left.durationMillis(now) })
                }
            assertEquals(result.sessions, bringBack(result.sessions, emptyList(), result.settings, copy, now).sessions)
        }
    }

    @Test
    fun yearsOfHistoryMergeIntoAPhoneWithCurrentFasts() {
        // The owner's import: ~700 fasts from 2020-2023 and ~420 weigh-ins 2020-2026, into a phone with this month's.
        val start2020 = 1_577_880_000_000L
        val history = (0 until 700).map { i -> row(start2020 + i * 2 * day, start2020 + i * 2 * day + (14 + i % 6) * h) }
        val weights = (0 until 420).map { i -> weighIn(start2020 + i * 5 * day, 110.0 - i * 0.02) }
        val phone = (0 until 9).map { i -> fast(i + 1L, now - (10 - i) * day, now - (10 - i) * day + 16 * h) }
        val phoneWeights = listOf(WeightEntry(1, 115.7, now - day, now - day))

        val started = System.nanoTime()
        val result = bringBack(phone, phoneWeights, UserSettings(), copyOf(history, weights), now)
        val millis = (System.nanoTime() - started) / 1_000_000

        assertEquals(709, result.sessions.size)
        assertEquals(700, result.addedFasts)
        assertEquals(421, result.weights.size)
        assertValid(result.sessions)
        assertTrue("merge took $millis ms", millis < 1_000)
        assertEquals("Restore 700 fasts and 420 weigh-ins from the Android backup of Sep\u00A026?", bringBackQuestion(result, "Android", "Sep 26"))
        assertEquals(
            "Restore 700 fasts and 420 weigh-ins from the file “From file” of Nov\u00A030,\u00A02023?",
            bringBackQuestion(result, "From file", "Nov 30, 2023", fromElsewhere = true),
        )
        assertNull(bringBackOverlapNote(result))
    }

    @Test
    fun skippedRowsAreCountedInTheResult() {
        val result = bringBack(emptyList(), emptyList(), UserSettings(), copyOf(listOf(row(t0, t0 + 16 * h))).copy(skipped = 2), now)

        assertEquals("Added 1 fast and 0 weigh-ins. Skipped 2 unreadable entries.", bringBackDone(result))
    }

    @Test
    fun overlapNoteMatchesThePlan() {
        val phone = listOf(fast(1, t0, t0 + 16 * h), fast(2, t0 + day, t0 + day + 16 * h))
        val copy = copyOf(listOf(row(t0 + h, t0 + 15 * h), row(t0 + day + h, t0 + day + 20 * h)))

        val result = bringBack(phone, emptyList(), UserSettings(), copy, now)

        assertEquals("2 fasts overlap with fasts on this phone. Daybook keeps the shorter of each pair.", bringBackOverlapNote(result))
        assertEquals(1, result.replacedFasts)
        assertEquals(1, result.addedFasts)
    }

    private fun assertValid(sessions: List<FastSession>) {
        assertTrue("at most one running fast", sessions.count { it.endEpochMillis == null } <= 1)
        sessions.sortedBy { it.startEpochMillis }.zipWithNext().forEach { (a, b) ->
            assertTrue("$a overlaps $b", (a.endEpochMillis ?: Long.MAX_VALUE) <= b.startEpochMillis)
        }
    }

    private fun overlaps(a: FastSession, b: FastSession) =
        a.startEpochMillis < (b.endEpochMillis ?: Long.MAX_VALUE) && b.startEpochMillis < (a.endEpochMillis ?: Long.MAX_VALUE)

    private fun randomFasts(random: Random, n: Int): List<FastSession> {
        // Fasts that don't overlap each other, the way a phone holds them, the last one maybe running.
        var at = t0 + random.nextLong(0, 5 * day)
        return (0 until n).map { i ->
            val start = at
            val end = if (i == n - 1 && random.nextBoolean()) null else start + random.nextLong(h, 3 * day)
            at = (end ?: start) + random.nextLong(0, 2 * day)
            fast(0, start, end)
        }
    }

    private fun randomRows(random: Random, n: Int): List<SessionBackup> = (0 until n).map {
        val start = t0 + random.nextLong(0, 20 * day)
        val end = if (random.nextInt(8) == 0) null else start + random.nextLong(h, 4 * day)
        row(start, end)
    }

    private fun fast(id: Long, start: Long, end: Long?) = FastSession(id, "16_8", "16:8", 16 * 3_600L, start, end, start, end ?: start)

    private fun row(start: Long, end: Long?) = SessionBackup("16_8", "16:8", 16 * 3_600L, start, end, start, end ?: start)

    private fun weighIn(at: Long, kg: Double) = WeightBackup(kg, at, at)

    private fun copyOf(sessions: List<SessionBackup> = emptyList(), weights: List<WeightBackup> = emptyList(), settings: UserSettings = UserSettings()) =
        ImportedBackup(settings, sessions, weights)
}
