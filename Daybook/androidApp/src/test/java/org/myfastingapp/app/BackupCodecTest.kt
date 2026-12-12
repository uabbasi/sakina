package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry
import java.io.File
import java.time.DayOfWeek
import java.time.LocalDate

class BackupCodecTest {
    private val codec = BackupCodec()

    @Test
    fun jsonRoundTripPreservesSettingsAndSessions() {
        val schedule = FastingSchedule(
            startMinuteOfDay = 21 * 60 + 30,
            days = setOf(DayOfWeek.MONDAY, DayOfWeek.WEDNESDAY),
            goalNudge = false,
            isSet = true,
        )
        val settings = UserSettings(schedule = schedule, skipStartNudgesOn = LocalDate.of(2026, 9, 28))
        val sessions = listOf(session(planName = "16:8"))
        val weights = listOf(weight())

        val json = codec.encode(settings, sessions, weights, exportedAtEpochMillis = 100L)
        val decoded = codec.decode(json)

        // The schedule travels with the backup; tonight's "Not tonight" doesn't.
        assertEquals(settings.copy(skipStartNudgesOn = null), decoded.settings)
        assertEquals(1, decoded.sessions.size)
        assertEquals("16:8", decoded.sessions.first().planName)
        assertEquals(1, decoded.weights.size)
        assertEquals(82.0, decoded.weights.first().weightKg, 0.001)
    }

    @Test
    fun backupWithoutScheduleRestoresItAsNotSet() {
        val decoded = codec.decode("""{"schemaVersion":3,"exportedAtEpochMillis":100,"settings":{"remindersEnabled":true}}""")

        assertEquals(FastingSchedule(), decoded.settings.schedule)
    }

    @Test
    fun aFastUnderTenHoursAlreadyInHistoryIsRestored() {
        // Only new fasts need 10h; one saved before the rule stays.
        val short = session(planName = "16:8", end = 1_000L + 2 * 60 * 60_000L)
        val decoded = codec.decode(codec.encode(UserSettings(), listOf(short), emptyList(), exportedAtEpochMillis = 100L))

        assertEquals(1, decoded.sessions.size)
        assertEquals(0, decoded.skipped)
    }

    @Test
    fun csvEscapesPlanNames() {
        val csv = codec.encodeCsv(listOf(session(planName = "Custom, long")))

        assertTrue(csv.contains("\"Custom, long\""))
        assertTrue(csv.lines().first().contains("duration_seconds"))
    }

    @Test
    fun rejectsOlderBackupSchemasDuringDevelopment() {
        assertThrows(IllegalArgumentException::class.java) {
            codec.decode("""{"schemaVersion":2,"exportedAtEpochMillis":100}""")
        }
    }

    @Test
    fun rejectsNewerBackupSchemasWithUpdateMessage() {
        val error = assertThrows(IllegalArgumentException::class.java) {
            codec.decode("""{"schemaVersion":5,"exportedAtEpochMillis":100}""")
        }
        assertTrue(error.message!!.contains("Update Daybook first"))
        // A v5 file that drops or retypes a field v4 requires still gets the update message, not a parse error.
        val reshaped = assertThrows(IllegalArgumentException::class.java) {
            codec.decode("""{"schemaVersion":5,"sessions":{}}""")
        }
        assertTrue(reshaped.message!!.contains("Update Daybook first"))
    }

    @Test
    fun skipsAndCountsRowsThatFailValidation() {
        val json = codec.encode(UserSettings(), listOf(session(planName = "16:8")), listOf(weight()), exportedAtEpochMillis = 100L)
            .replace(""""sessions":[""", """"sessions":[$BAD_SESSION,""")
            .replace(""""weights":[""", """"weights":[$BAD_WEIGHT,""")

        val decoded = codec.decode(json)

        assertEquals(listOf("16:8"), decoded.sessions.map { it.planName })
        assertEquals(1, decoded.weights.size)
        assertEquals(2, decoded.skipped)
    }

    @Test
    fun refusesBackupWhoseEveryRowFailsValidation() {
        assertThrows(IllegalArgumentException::class.java) {
            codec.decode("""{"schemaVersion":3,"exportedAtEpochMillis":100,"sessions":[$BAD_SESSION],"weights":[$BAD_WEIGHT]}""")
        }
    }

    @Test
    fun stressBackupRoundTripHandlesLargeLocalHistory() {
        val day = 24L * 60L * 60L * 1_000L
        val sessions = (0 until 400).map { index ->
            val end = 10_000_000_000L + index * day
            session(
                planName = "Stress ${index % 5}",
                id = index.toLong() + 1L,
                start = end - (13L + index % 10) * 60L * 60L * 1_000L,
                end = end,
            )
        }
        val weights = (0 until 365).map { index ->
            weight(
                id = index.toLong() + 1L,
                weightKg = 92.0 - index * 0.02,
                recordedEpochMillis = 9_000_000_000L + index * day,
            )
        }

        val json = codec.encode(UserSettings(targetWeightKg = 78.0), sessions, weights, exportedAtEpochMillis = 123L)
        val decoded = codec.decode(json)

        assertEquals(400, decoded.sessions.size)
        assertEquals(365, decoded.weights.size)
        assertEquals(78.0, decoded.settings.targetWeightKg!!, 0.001)
        assertTrue(json.length > 100_000)
    }

    @Test
    fun backupSaysWhichAppWroteIt() {
        val tagged = BackupCodec(platform = "android", device = "Pixel 10 Pro", appVersion = "1.2.0 (4)")

        val json = tagged.encode(UserSettings(), listOf(session(planName = "16:8")), emptyList(), exportedAtEpochMillis = 100L)

        assertTrue(json.contains(""""platform":"android""""))
        assertTrue(json.contains(""""device":"Pixel 10 Pro""""))
        assertTrue(json.contains(""""appVersion":"1.2.0 (4)""""))
        assertEquals(1, codec.decode(json).sessions.size)
    }

    @Test
    fun decodesTheSampleTheReceiverAndCheckAlsoRead() {
        // server/testdata/backup-v3.json: the one sample the Python, Android and iOS tests all decode.
        val sample = listOf("../server/testdata/backup-v3.json", "server/testdata/backup-v3.json").map(::File).first { it.exists() }

        val decoded = codec.decode(sample.readText())

        assertTrue(decoded.sessions.isNotEmpty())
        assertEquals(0, decoded.skipped)
    }

    private companion object {
        // A 999-hour target, as Log fast used to accept, and a weight outside 20..500 kg.
        const val BAD_SESSION = """{"planId":"manual","planName":"Manual fast","targetSeconds":3596400,"startEpochMillis":5000,"endEpochMillis":9000000,"createdEpochMillis":5000,"updatedEpochMillis":5000}"""
        const val BAD_WEIGHT = """{"weightKg":0.5,"recordedEpochMillis":4000,"createdEpochMillis":4000}"""
    }

    private fun session(
        planName: String,
        id: Long = 7,
        start: Long = 1_000L,
        end: Long = 1_000L + 960 * 60_000L,
    ): FastSession {
        return FastSession(
            id = id,
            planId = "custom",
            planName = planName,
            targetSeconds = 960L * 60L,
            startEpochMillis = start,
            endEpochMillis = end,
            createdEpochMillis = start,
            updatedEpochMillis = end,
        )
    }

    private fun weight(
        id: Long = 3,
        weightKg: Double = 82.0,
        recordedEpochMillis: Long = 3_000L,
    ): WeightEntry {
        return WeightEntry(
            id = id,
            weightKg = weightKg,
            recordedEpochMillis = recordedEpochMillis,
            createdEpochMillis = recordedEpochMillis,
        )
    }
}
