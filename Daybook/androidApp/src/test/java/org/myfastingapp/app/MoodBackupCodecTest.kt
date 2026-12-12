package org.myfastingapp.app

import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.backup.MoodBackup
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.backup.BackupCopy
import org.myfastingapp.app.backup.ImportedBackup
import org.myfastingapp.app.backup.InstallBackups
import org.myfastingapp.app.backup.bringBack
import org.myfastingapp.app.backup.bringBackDone
import org.myfastingapp.app.backup.bringBackQuestion
import org.myfastingapp.app.backup.copyLine
import org.myfastingapp.app.backup.installRowLines
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry
import java.io.File
import java.time.ZoneOffset

/** Codec v4 (MOOD_SPEC §4.3) as the whole file, and Bring back's mood lines (§4.4). */
class MoodBackupCodecTest {
    private val codec = BackupCodec(platform = "android", device = "Pixel 10 Pro", appVersion = "1.4.0 (7)")

    // Read-only: the Python reader and receiver tests decode the same files.
    private val v4 = File("../server/testdata/backup-v4.json").readText()
    private val v3 = File("../server/testdata/backup-v3.json").readText()

    @Test
    fun theV4FixtureDecodesWithItsCounts() {
        val backup = BackupCodec().decode(v4)
        assertEquals(listOf(2, 1, 0), listOf(backup.sessions.size, backup.weights.size, backup.skipped))
        assertEquals(BackupCodec().decode(v3).settings, backup.settings) // the fasting keys are v3's
        assertEquals(
            MoodPrefs(enabled = true, daylioExportDate = "2026-10-11", daylioImportedAt = 1_790_000_000_000),
            backup.mood.prefs,
        )
        val lists = backup.mood.lists
        assertEquals(listOf(6, 3, 9, 5, 1, 6), listOf(lists.moods, lists.groups, lists.activities, lists.scales, lists.goals, lists.entries).map { it.size })
        // eg… has an unknown mood (skipped); eb… links an activity that isn't there and has Stress 0 (both dropped).
        assertEquals(listOf(1, 1, 1, 0), backup.mood.let { listOf(it.skipped, it.droppedLinks, it.droppedValues, it.cutNotes) })
        val byUid = lists.entries.associateBy { it.uid }
        assertFalse("eg2kq7m2zaag" in byUid)
        assertEquals(setOf("agrate2kq7ma"), byUid.getValue("eb2kq7m2zaab").activityUids)
        assertEquals(mapOf("senrg2kq7maz" to 5), byUid.getValue("eb2kq7m2zaab").scaleValues)
        assertEquals("Walked after dinner.<br>Tea & cake &lt;3\nEarly night.", byUid.getValue("ea2kq7m2zaaa").noteHtml) // bytes kept
        assertEquals(7, byUid.getValue("ea2kq7m2zaaa").activityUids.size)
    }

    @Test
    fun aV3FileDecodesAsHavingNoMood() {
        assertEquals(MoodBackup(), BackupCodec().decode(v3).mood)
    }

    @Test
    fun v4RoundTripsCompactAndTheSameRowsGiveTheSameBytes() {
        val read = BackupCodec().decode(v4)
        val sessions = read.sessions.mapIndexed { i, s -> FastSession(i + 1L, s.planId, s.planName, s.targetSeconds, s.startEpochMillis, s.endEpochMillis, s.createdEpochMillis, s.updatedEpochMillis) }
        val weights = read.weights.mapIndexed { i, w -> WeightEntry(i + 1L, w.weightKg, w.recordedEpochMillis, w.createdEpochMillis) }
        val written = codec.encode(read.settings, sessions, weights, 1_791_234_567_000, read.mood)

        assertFalse(written.contains('\n'))
        assertTrue(written.startsWith("""{"schemaVersion":4,"exportedAtEpochMillis":1791234567000,"appVersion":"1.4.0 (7)","platform":"android","""))
        val settings = Json.parseToJsonElement(written).jsonObject.getValue("settings").jsonObject
        assertEquals(
            listOf("scheduleSet", "moodEnabled", "moodPalette", "showGroups", "activitySort", "daylioExportDate", "daylioImportedAt", "goalsHiddenFromToday"),
            settings.keys.toList().takeLast(8),
        )
        val again = BackupCodec().decode(written)
        assertEquals(read.settings, again.settings)
        assertEquals(read.mood.prefs, again.mood.prefs)
        fun rows(backup: ImportedBackup) = backup.mood.lists.let { listOf(it.moods, it.groups, it.activities, it.scales, it.goals, it.entries) }.map { it.toSet() }
        assertEquals(rows(read), rows(again)) // definitions come back sorted by uid, entries by date and time
        assertEquals(0, again.mood.skipped + again.mood.droppedLinks + again.mood.droppedValues)
        assertEquals(written, codec.encode(again.settings, sessions, weights, 1_791_234_567_000, again.mood))
    }

    @Test
    fun aBadMoodPartNeverFailsTheFile() {
        val broken = JsonObject(Json.parseToJsonElement(v4).jsonObject + ("mood" to JsonPrimitive("oops"))).toString()
        val backup = BackupCodec().decode(broken)
        assertEquals(2, backup.sessions.size)
        assertEquals(MoodBackup(prefs = backup.mood.prefs), backup.mood)
        // A file of mood only (the the desktop importer route: no settings, no fasts) reads too.
        val moodOnly = BackupCodec().decode(File("../server/testdata/daylio/export.mood.json").readText())
        assertEquals(12, moodOnly.mood.lists.entries.size)
        assertEquals(MoodPrefs(), moodOnly.mood.prefs)
        assertEquals(4, Json.parseToJsonElement(codec.encode(UserSettings(), emptyList(), emptyList(), 1)).jsonObject.getValue("schemaVersion").jsonPrimitive.int)
    }

    // ---- Bring back's lines ----

    private val fixture = BackupCodec().decode(v4)

    private fun result(copy: ImportedBackup, added: Int = 0, updated: Int = 0, activities: Int = 0, groups: Int = 0, starters: Int = 0) =
        bringBack(emptyList(), emptyList(), UserSettings(), copy, now = 1_791_300_000_000)
            .copy(addedMoodEntries = added, updatedMoodEntries = updated, addedActivities = activities, addedActivityGroups = groups, removedStarters = starters)

    @Test
    fun theConfirmAndResultCountMoodEntries() {
        val big = fixture.copy(mood = fixture.mood.copy(lists = fixture.mood.lists.copy(entries = List(2_888) { fixture.mood.lists.entries[it % 6].copy(uid = "e$it") })))
        val r = result(big, added = 2_885, updated = 3)
        assertEquals("Restore 2 fasts, 1 weigh-in and 2,888 mood entries from the Android backup of Oct\u00A012?", bringBackQuestion(r, "Android", "Oct 12"))
        assertEquals("Added 2 fasts, 1 weigh-in and 2,885 mood entries. Updated 3 mood entries with newer edits. Skipped 1 unreadable entry.", bringBackDone(r))
        // Without mood, the lines are as before.
        val plain = result(fixture.copy(mood = MoodBackup()))
        assertEquals("Restore 2 fasts and 1 weigh-in from the Android backup of Oct\u00A012?", bringBackQuestion(plain, "Android", "Oct 12"))
        assertEquals("Added 2 fasts and 1 weigh-in.", bringBackDone(plain))
    }

    @Test
    fun aDefinitionsOnlyFileSaysWhatItBrings() {
        val defs = ImportedBackup(UserSettings(), emptyList(), emptyList(), mood = fixture.mood.copy(lists = fixture.mood.lists.copy(entries = emptyList()), skipped = 0))
        val r = result(defs, activities = 3, groups = 2, starters = 11)
        assertTrue(r.definitionsOnly)
        assertEquals("Restore 9 activities in 3 groups from the file “From file” of Sep\u00A029?", bringBackQuestion(r, "From file", "Sep 29", fromElsewhere = true))
        // It says the file has no entries and where the Daylio history comes from (owner feedback on MOOD2).
        val where = "This file has no entries. Your Daylio history comes in from Settings → Mood → Bring in Daylio history."
        assertEquals("Added 3 activities in 2 groups. Removed 11 starter activities you hadn't used. $where", bringBackDone(r))
        assertEquals("You already have these 9 activities. $where", bringBackDone(result(defs)))
    }

    @Test
    fun restoreRowsShowMoodEntries() {
        val copy = BackupCopy("2026-10-12", sessions = 342, weights = 118, moodEntries = 2_888, platform = "android")
        val row = InstallBackups("0b6f1c2e-6a53-4c1e-9d2f-5a7e9b1c3d40", JsonPrimitive("2026-09-30"), listOf(copy))
        val now = 1_791_900_000_000L // Oct 13, 2026
        assertEquals("last backup Oct 12 · 342 fasts, 118 weigh-ins · 2,888 mood entries", installRowLines(row, now, ZoneOffset.UTC).second)
        assertEquals("Oct 12 · 342 fasts, 118 weigh-ins", copyLine(copy.copy(moodEntries = 0), now, ZoneOffset.UTC))
        assertEquals(copy, row.newestWithData)
        assertEquals(BackupCopy("2026-10-12", moodEntries = 1), InstallBackups("x", null, listOf(BackupCopy("2026-10-12", moodEntries = 1))).newestWithData)
    }
}
