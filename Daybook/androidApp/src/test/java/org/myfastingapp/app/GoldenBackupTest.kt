package org.myfastingapp.app

import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.backup.SessionBackup
import org.myfastingapp.app.backup.WeightBackup
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightUnit
import kotlinx.serialization.json.Json
import java.io.File
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertFailsWith

/**
 * Golden backup JSON and CSV for SPEC.md §13.1 and §13.3, captured from Daybook 1.3.2's codec. Schema 4 (MOOD_SPEC
 * §4.3) keeps every v3 key in its place, adds the mood keys and the `mood` object, and is written compact: the
 * goldens below are laid out for reading and compared compact.
 */
class GoldenBackupTest {
    private fun ms(utc: String) = Instant.parse(utc).toEpochMilli()

    private val codec = BackupCodec(platform = "android", device = "Pixel 10 Pro", appVersion = "1.3.2 (7)")

    private val settings = UserSettings(
        defaultPlanId = "custom",
        customFastingMinutes = 990,
        weightUnit = WeightUnit.KG,
        targetWeightKg = 72.35,
        schedule = FastingSchedule(
            startMinuteOfDay = 30,
            days = setOf(DayOfWeek.SUNDAY, DayOfWeek.MONDAY),
            lastMealNudge = false,
            beginNudge = true,
            goalNudge = false,
            isSet = true,
        ),
        skipStartNudgesOn = LocalDate.of(2026, 11, 1),
    )

    // Given newest first; written oldest start first.
    private val sessions = listOf(
        FastSession(5, "16_8", "16:8", 57_600, ms("2026-11-04T04:00:00Z"), null, ms("2026-11-04T04:00:00Z"), ms("2026-11-04T04:00:00Z")),
        FastSession(1, "16_8", "16:8", 57_600, ms("2026-11-01T03:00:00Z"), ms("2026-11-01T20:00:00Z"), ms("2026-11-01T03:00:00Z"), ms("2026-11-01T20:00:00Z")),
    )
    private val weights = listOf(WeightEntry(3, 72.25, ms("2026-09-28T15:00:00Z"), ms("2026-09-28T15:00:05Z")))
    private val exportedAt = ms("2026-11-03T12:00:00Z")

    private fun compact(pretty: String) = Json.parseToJsonElement(pretty).toString()

    private val noMood = """
        "moodEnabled": false,
        "moodPalette": "mist",
        "showGroups": true,
        "activitySort": "yours",
        "daylioExportDate": "",
        "daylioImportedAt": null,
        "goalsHiddenFromToday": []
    """
    private val emptyMood = """"mood": {"moods": [], "groups": [], "activities": [], "scales": [], "goals": [], "entries": []}"""

    @Test
    fun encodesEveryFieldInOrder() {
        val expected = """
            {
                "schemaVersion": 4,
                "exportedAtEpochMillis": 1793707200000,
                "appVersion": "1.3.2 (7)",
                "platform": "android",
                "device": "Pixel 10 Pro",
                "settings": {
                    "defaultPlanId": "custom",
                    "customFastingMinutes": 990,
                    "weightUnit": "kg",
                    "targetWeightKg": 72.35,
                    "fastStartMinute": 30,
                    "fastDays": [
                        "MONDAY",
                        "SUNDAY"
                    ],
                    "nudgeLastMeal": false,
                    "nudgeBegin": true,
                    "nudgeGoal": false,
                    "scheduleSet": true,
                    $noMood
                },
                "sessions": [
                    {
                        "planId": "16_8",
                        "planName": "16:8",
                        "targetSeconds": 57600,
                        "startEpochMillis": 1793502000000,
                        "endEpochMillis": 1793563200000,
                        "createdEpochMillis": 1793502000000,
                        "updatedEpochMillis": 1793563200000
                    },
                    {
                        "planId": "16_8",
                        "planName": "16:8",
                        "targetSeconds": 57600,
                        "startEpochMillis": 1793764800000,
                        "endEpochMillis": null,
                        "createdEpochMillis": 1793764800000,
                        "updatedEpochMillis": 1793764800000
                    }
                ],
                "weights": [
                    {
                        "weightKg": 72.25,
                        "recordedEpochMillis": 1790607600000,
                        "createdEpochMillis": 1790607605000
                    }
                ],
                $emptyMood
            }
        """.trimIndent()
        assertEquals(compact(expected), codec.encode(settings, sessions, weights, exportedAt))
    }

    @Test
    fun encodesDefaultsAndNullsToo() {
        val expected = """
            {
                "schemaVersion": 4,
                "exportedAtEpochMillis": 1,
                "appVersion": null,
                "platform": null,
                "device": null,
                "settings": {
                    "defaultPlanId": "16_8",
                    "customFastingMinutes": 960,
                    "weightUnit": "lb",
                    "targetWeightKg": null,
                    "fastStartMinute": 1200,
                    "fastDays": [
                        "MONDAY",
                        "TUESDAY",
                        "WEDNESDAY",
                        "THURSDAY",
                        "FRIDAY",
                        "SATURDAY",
                        "SUNDAY"
                    ],
                    "nudgeLastMeal": true,
                    "nudgeBegin": true,
                    "nudgeGoal": true,
                    "scheduleSet": false,
                    $noMood
                },
                "sessions": [],
                "weights": [],
                $emptyMood
            }
        """.trimIndent()
        assertEquals(compact(expected), BackupCodec().encode(UserSettings(), emptyList(), emptyList(), 1L))
    }

    @Test
    fun roundTripKeepsEverythingButIdsAndTheNotTonightDate() {
        val back = codec.decode(codec.encode(settings, sessions, weights, exportedAt))
        assertEquals(settings.copy(skipStartNudgesOn = null), back.settings)
        assertEquals(
            sessions.reversed().map { SessionBackup(it.planId, it.planName, it.targetSeconds, it.startEpochMillis, it.endEpochMillis, it.createdEpochMillis, it.updatedEpochMillis) },
            back.sessions,
        )
        assertEquals(weights.map { WeightBackup(it.weightKg, it.recordedEpochMillis, it.createdEpochMillis) }, back.weights)
        assertEquals(0, back.skipped)
    }

    // Read-only; another workflow owns server/testdata.
    private val sample by lazy { File("../server/testdata/backup-v3.json").readText() }

    @Test
    fun decodesTheV3Sample() {
        val backup = BackupCodec().decode(sample)
        assertEquals(
            UserSettings(
                defaultPlanId = "16_8",
                customFastingMinutes = 960,
                weightUnit = WeightUnit.LB,
                targetWeightKg = 77.1,
                schedule = FastingSchedule(startMinuteOfDay = 1200, days = DayOfWeek.entries.toSet(), isSet = true),
            ),
            backup.settings,
        )
        assertEquals(
            listOf(
                SessionBackup("16_8", "16:8", 57_600, 1_789_959_600_000, 1_790_019_720_000, 1_789_959_600_000, 1_790_019_720_000),
                SessionBackup("18_6", "18:6", 64_800, 1_790_479_800_000, null, 1_790_479_800_000, 1_790_479_800_000),
            ),
            backup.sessions,
        )
        assertEquals(listOf(WeightBackup(81.6, 1_790_003_400_000, 1_790_003_400_000)), backup.weights)
        assertEquals(0, backup.skipped)
    }

    @Test
    fun theV3SampleReencodesAsV4() {
        val backup = BackupCodec().decode(sample)
        val again = BackupCodec(platform = "android", device = "Pixel 10 Pro", appVersion = "1.2.0 (1790380800)").encode(
            backup.settings,
            backup.sessions.mapIndexed { i, s -> FastSession(i + 1L, s.planId, s.planName, s.targetSeconds, s.startEpochMillis, s.endEpochMillis, s.createdEpochMillis, s.updatedEpochMillis) },
            backup.weights.mapIndexed { i, w -> WeightEntry(i + 1L, w.weightKg, w.recordedEpochMillis, w.createdEpochMillis) },
            1_790_524_800_000,
        )
        // Byte for byte what the sample holds, as schema 4: its keys in order, then mood's (no mood data).
        val v4 = sample.replace("\"schemaVersion\": 3", "\"schemaVersion\": 4")
            .replace("\"scheduleSet\": true\n", "\"scheduleSet\": true, $noMood\n")
            .replace(Regex("\\]\\s*}\\s*$"), "], $emptyMood }")
        assertEquals(compact(v4), again)
    }

    private fun decode(json: String) = BackupCodec().decode(json)

    @Test
    fun schemaVersionChecks() {
        assertEquals(
            "This backup is from a newer Daybook. Update Daybook first.",
            assertFailsWith<IllegalArgumentException> { decode("""{"schemaVersion":5,"exportedAtEpochMillis":1,"sessions":"renamed"}""") }.message,
        )
        assertEquals(
            "Unsupported backup schema: 2",
            assertFailsWith<IllegalArgumentException> { decode("""{"schemaVersion":2,"exportedAtEpochMillis":1}""") }.message,
        )
        // Missing counts as 3, and so does a quoted "3".
        assertEquals(UserSettings(), decode("""{"exportedAtEpochMillis":1}""").settings)
        assertEquals(UserSettings(), decode("""{"schemaVersion":"3","exportedAtEpochMillis":1}""").settings)
        // Anything else that isn't a whole number fails with the parser's own message.
        for (odd in listOf("null", "3.0", "\"x\"")) assertFails { decode("""{"schemaVersion":$odd,"exportedAtEpochMillis":1}""") }
        assertFails { decode("""{"schemaVersion":3}""") }
        assertFails { decode("not json") }
        assertFails { decode("""{"exportedAtEpochMillis":1,"sessions":[{"planId":"16_8","planName":"16:8"}]}""") }
    }

    @Test
    fun settingsAreClampedAndUnknownValuesIgnored() {
        val read = decode(
            """{"exportedAtEpochMillis":1,"settings":{"customFastingMinutes":5,"fastStartMinute":2000,"targetWeightKg":900,
               "weightUnit":"stone","fastDays":["MONDAY","FUNDAY"],"remindersEnabled":true,"reminderLeadMinutes":30}}""",
        ).settings
        assertEquals(
            UserSettings(customFastingMinutes = 30, targetWeightKg = 500.0, schedule = FastingSchedule(startMinuteOfDay = 1439, days = setOf(DayOfWeek.MONDAY))),
            read,
        )
    }

    @Test
    fun unreadableRowsAreSkippedAndCounted() {
        fun session(planId: String, target: Long, start: Long, end: Long?, created: Long = 1) =
            """{"planId":"$planId","planName":"x","targetSeconds":$target,"startEpochMillis":$start,"endEpochMillis":$end,"createdEpochMillis":$created,"updatedEpochMillis":$created}"""
        fun weight(kg: Double, recorded: Long, created: Long) = """{"weightKg":$kg,"recordedEpochMillis":$recorded,"createdEpochMillis":$created}"""
        val read = decode(
            """{"exportedAtEpochMillis":1,"sessions":[${
                listOf(
                    session("16_8", 57_600, 10, null), // kept: running
                    session(" ", 57_600, 10, 20), // blank plan id
                    session("a", 1_799, 10, 20), // target under 30 min
                    session("a", 1_800, 10, 10), // end not after start
                    session("a", 604_801, 10, null), // target over 7 days
                    session("a", 1_800, 0, null), // start not after 1970
                    session("a", 1_800, 10, 11, created = 0), // kept: 1 ms long, created 0; short fasts aren't skipped
                ).joinToString(",")
            }],"weights":[${
                listOf(weight(19.99, 1, 1), weight(500.0, 1, 1), weight(20.0, 0, 1), weight(20.0, 1, 0)).joinToString(",")
            }]}""",
        )
        assertEquals(listOf(10L to null, 10L to 11L), read.sessions.map { it.startEpochMillis to it.endEpochMillis })
        assertEquals(listOf(500.0), read.weights.map { it.weightKg })
        assertEquals(8, read.skipped)
        assertEquals(
            "None of the entries in this backup could be read.",
            assertFailsWith<IllegalArgumentException> { decode("""{"exportedAtEpochMillis":1,"weights":[${weight(10.0, 1, 1)}]}""") }.message,
        )
    }

    @Test
    fun csvTimestampsAreUtcInstants() {
        val csv = BackupCodec().encodeCsv(
            listOf(
                FastSession(8, "16_8", "16:8", 57_600, ms("2026-11-01T08:30:00.001Z"), null, 1, 1),
                FastSession(1, "16_8", "16:8", 57_600, ms("2026-11-01T03:00:00Z"), ms("2026-11-01T20:00:00Z"), 1, 1),
                FastSession(7, "manual", "Evening, \"long\" one", 57_600, ms("2026-09-29T06:12:30Z"), ms("2026-09-29T22:13:33.266Z"), 1, 1),
            ),
        )
        assertEquals(
            "id,plan_id,plan_name,target_seconds,start_iso,end_iso,duration_seconds\n" +
                "7,manual,\"Evening, \"\"long\"\" one\",57600,2026-09-29T06:12:30Z,2026-09-29T22:13:33.266Z,57663\n" +
                // Across the fall-back: 17 real hours, 61,200 s.
                "1,16_8,16:8,57600,2026-11-01T03:00:00Z,2026-11-01T20:00:00Z,61200\n" +
                "8,16_8,16:8,57600,2026-11-01T08:30:00.001Z,,\n",
            csv,
        )
    }
}
