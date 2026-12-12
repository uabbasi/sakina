package io.abbasi.daybook.mood.backup

import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.MAX_NOTE_HTML
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.namedGroup
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement

/** Codec v4's mood part (MOOD_SPEC §4.3): written in a fixed order, read leniently. */
class MoodBackupReadTest {
    private val json = Json { encodeDefaults = true; ignoreUnknownKeys = true }
    private val group = namedGroup("Hobbies")
    private val reading = Activity(uid = "aread", name = "reading", groupUid = group.uid, updatedEpochMillis = 5)
    private val energy = Scale(uid = "senergy", name = "Energy", type = Scale.TEXT, steps = listOf("Drained", "Low", "OK", "Good", "Full"))
    private val stress = Scale(uid = "sstress", name = "Stress", type = Scale.NUMBER, min = 1, max = 10, unit = "points")
    private val entry = MoodEntry(uid = "e1", date = "2026-10-14", minuteOfDay = 1301, moodUid = "mood-4", activityUids = setOf("aread"))

    private fun parse(text: String): JsonElement = json.parseToJsonElement(text)
    private fun read(mood: String?, settings: String? = null) = readMood(json, mood?.let(::parse), settings?.let(::parse))

    @Test
    fun rowsRoundTripAndAreWrittenInAFixedOrder() {
        val lists = MoodLists(
            moods = DEFAULT_MOODS,
            groups = listOf(group),
            activities = listOf(reading),
            scales = listOf(stress, energy),
            entries = listOf(entry.copy(uid = "e2", date = "2026-10-15"), entry, entry.copy(uid = "e0", scaleValues = mapOf("senergy" to 3))),
        )
        val written = moodJson(json, lists)
        val back = readMood(json, written, null)
        assertEquals(listOf("e0", "e1", "e2"), back.lists.entries.map { it.uid }) // date, time, created, uid
        assertEquals(listOf("senergy", "sstress"), back.lists.scales.map { it.uid })
        assertEquals(lists.entries.toSet(), back.lists.entries.toSet())
        assertEquals(MoodBackup(back.lists), back) // nothing skipped or cut
        assertEquals(written, moodJson(json, back.lists)) // the same rows give the same bytes
    }

    @Test
    fun aV3FileHasNoMoodData() {
        assertEquals(MoodBackup(), read(null))
        assertEquals(MoodBackup(), read("""[1, 2]"""))
        assertEquals(MoodBackup(), read("""{"entries": {"not": "a list"}}"""))
    }

    @Test
    fun badRowsAreSkippedAndCountedNeverFatal() {
        val read = read(
            """{
              "moods": [{"uid": "mcalm", "level": 4, "name": "calm"}, {"uid": "mbig", "level": 7, "name": "huge"}, {"uid": " ", "level": 3, "name": "x"}, "no"],
              "groups": [{"uid": "g1", "name": "Hobbies"}, {"name": "no uid"}],
              "activities": [{"uid": "aread", "name": "reading", "groupUid": "g1"}, {"uid": "a2", "name": 5}],
              "scales": [{"uid": "senergy", "name": "Energy", "type": "text", "steps": ["a", "b", "c"]}, {"uid": "scolor", "name": "Hue", "type": "color"}],
              "goals": [{"uid": "go1", "activityUid": "aread", "repeat": "weekly", "times": 3, "startDate": "2026-09-01"},
                        {"uid": "go2", "activityUid": "agone", "repeat": "weekly", "times": 3, "startDate": "2026-09-01"}],
              "entries": [
                {"uid": "ok1", "date": "2026-10-11", "minuteOfDay": 0, "moodUid": "mcalm"},
                {"uid": "ok2", "date": "2026-10-11", "minuteOfDay": 1439, "moodUid": "mood-1"},
                {"uid": "bad-date", "date": "2026-13-01", "minuteOfDay": 600, "moodUid": "mood-4"},
                {"uid": "short-date", "date": "2026-1-01", "minuteOfDay": 600, "moodUid": "mood-4"},
                {"uid": "bad-time", "date": "2026-10-11", "minuteOfDay": 1440, "moodUid": "mood-4"},
                {"uid": "bad-mood", "date": "2026-10-11", "minuteOfDay": 600, "moodUid": "mbig"},
                {"uid": "typed-wrong", "date": "2026-10-11", "minuteOfDay": "noon", "moodUid": "mood-4"},
                {"date": "2026-10-11", "minuteOfDay": 600, "moodUid": "mood-4"}
              ]
            }""",
        )
        assertEquals(listOf("mcalm"), read.lists.moods.map { it.uid })
        assertEquals(listOf("g1"), read.lists.groups.map { it.uid })
        assertEquals(listOf("aread"), read.lists.activities.map { it.uid })
        assertEquals(listOf("senergy"), read.lists.scales.map { it.uid })
        assertEquals(listOf("go1"), read.lists.goals.map { it.uid })
        // A default mood counts as known even when the file lists no moods: every phone has them.
        assertEquals(listOf("ok1", "ok2"), read.lists.entries.map { it.uid })
        assertEquals(3 + 1 + 1 + 1 + 1 + 6, read.skipped)
    }

    @Test
    fun definitionsOutsideTheNameRulesAreSkippedAndTheirLinksDropped() {
        // Each would reach the backup server' CSV writer: a | splits a name in the reporting tool, a scale name with digits isn't read there,
        // and a number scale with no range can't be written at all.
        val read = read(
            """{
              "groups": [{"uid": "g1", "name": "Hobbies"}, {"uid": "g2", "name": ""}],
              "activities": [{"uid": "aread", "name": "reading", "groupUid": "g1"}, {"uid": "apipe", "name": "a | b", "groupUid": "g1"},
                             {"uid": "along", "name": "${"x".repeat(41)}", "groupUid": "g1"}, {"uid": "atwin", "name": "Reading", "groupUid": "g1"}],
              "scales": [{"uid": "sok", "name": "Stress", "type": "number", "min": 1, "max": 10},
                         {"uid": "snorange", "name": "Water", "type": "number"},
                         {"uid": "sdigits", "name": "Sleep 2", "type": "time"},
                         {"uid": "sstep", "name": "Food", "type": "text", "steps": ["ok", "3 meals", "good"]}],
              "goals": [{"uid": "go1", "activityUid": "aread", "repeat": "weekly", "times": 3, "startDate": "2026-09-01"},
                        {"uid": "go2", "activityUid": "aread", "repeat": "weekly", "times": 9, "startDate": "2026-09-01"}],
              "moods": [{"uid": "mnameless", "level": 4, "name": " "}],
              "entries": [{"uid": "e1", "date": "2026-10-11", "minuteOfDay": 600, "moodUid": "mood-4",
                           "activityUids": ["aread", "apipe", "atwin"], "scaleValues": {"sok": 3, "snorange": 3, "sdigits": 60}}]
            }""",
        )
        assertEquals(listOf("g1"), read.lists.groups.map { it.uid })
        assertEquals(listOf("aread", "atwin"), read.lists.activities.map { it.uid }) // two with one name are both kept (§4.4)
        assertEquals(listOf("sok"), read.lists.scales.map { it.uid })
        assertEquals(listOf("go1"), read.lists.goals.map { it.uid })
        assertEquals(emptyList(), read.lists.moods)
        assertEquals(setOf("aread", "atwin"), read.lists.entries.single().activityUids)
        assertEquals(mapOf("sok" to 3), read.lists.entries.single().scaleValues)
        assertEquals(listOf(1 + 2 + 3 + 1 + 1, 1, 2), listOf(read.skipped, read.droppedLinks, read.droppedValues))
    }

    @Test
    fun danglingLinksOutOfRangeValuesAndLongNotesAreFixedAndCounted() {
        val long = "a".repeat(MAX_NOTE_HTML - 1) + "🌙" + "tail" // the emoji straddles the limit
        val lists = MoodLists(
            activities = listOf(reading),
            scales = listOf(energy, stress),
            entries = listOf(
                entry.copy(activityUids = setOf("aread", "agone", "agone2"), scaleValues = mapOf("senergy" to 5, "sstress" to 0, "sgone" to 3)),
                entry.copy(uid = "e2", noteHtml = long),
                entry.copy(uid = "e3", noteHtml = "x".repeat(MAX_NOTE_HTML)),
            ),
        )
        val read = readMood(json, moodJson(json, lists), null)
        val (e1, e2, e3) = read.lists.entries.sortedBy { it.uid }
        assertEquals(setOf("aread"), e1.activityUids)
        assertEquals(mapOf("senergy" to 5), e1.scaleValues)
        assertEquals(MAX_NOTE_HTML - 1, e2.noteHtml.length) // cut before the pair, not inside it
        assertEquals(MAX_NOTE_HTML, e3.noteHtml.length)
        assertEquals(listOf(0, 2, 2, 1), listOf(read.skipped, read.droppedLinks, read.droppedValues, read.cutNotes))
    }

    @Test
    fun moodSettingsReadWithDefaultsAndKnownValuesOnly() {
        val prefs = MoodPrefs(enabled = true, palette = MoodPrefs.SOFT, showGroups = false, activitySort = MoodPrefs.SORT_COUNT,
            daylioExportDate = "2026-10-11", daylioImportedAt = 1_790_000_000_000, hiddenGoals = setOf("gsquats"))
        assertEquals(prefs, read(null, moodSettingsJson(json, prefs).toString()).prefs)
        // v3 settings, or a file from elsewhere with no settings object: the defaults, so Bring back switches nothing on.
        assertEquals(MoodPrefs(), read(null, """{"defaultPlanId": "16_8", "checkInOn": true}""").prefs)
        assertEquals(MoodPrefs(), read(null, null).prefs)
        assertEquals(MoodPrefs(enabled = true), read(null, """{"moodEnabled": true, "moodPalette": "neon", "activitySort": "z", "daylioExportDate": "Oct 11"}""").prefs)
        assertEquals(MoodPrefs(), read(null, """{"moodEnabled": "yes"}""").prefs)
        assertEquals(
            """{"moodEnabled":true,"moodPalette":"soft","showGroups":false,"activitySort":"count","daylioExportDate":"2026-10-11","daylioImportedAt":1790000000000,"goalsHiddenFromToday":["gsquats"]}""",
            moodSettingsJson(json, prefs).toString(),
        )
    }
}
