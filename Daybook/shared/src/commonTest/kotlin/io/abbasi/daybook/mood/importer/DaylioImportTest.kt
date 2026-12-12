package io.abbasi.daybook.mood.importer

import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.EVERYDAY
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.MoodRepository
import io.abbasi.daybook.mood.MoodSettings
import io.abbasi.daybook.mood.OTHER_GROUP
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.backup.MoodLists
import io.abbasi.daybook.mood.hashedUid
import io.abbasi.daybook.mood.namedGroup
import io.abbasi.daybook.mood.starterSet
import io.abbasi.daybook.mood.ui.scalesLine
import kotlin.io.encoding.Base64
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.time.Clock
import kotlin.time.Instant
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.datetime.DatePeriod
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime
import kotlinx.datetime.TimeZone
import kotlinx.datetime.plus
import kotlinx.datetime.toInstant

/** The Daylio import on the phone (MOOD_SPEC §5.4–5.8), every JVM case in MOOD2's list but the check-in's. Made-up data. */
class DaylioImportTest {
    private val zone = TimeZone.UTC
    private var now = at(2026, 9, 26, 10)
    private val clock = object : Clock {
        override fun now() = Instant.fromEpochMilliseconds(now)
    }
    private val dao = MemoryMoodDao(MoodLists(moods = DEFAULT_MOODS))
    private val settings = MoodSettings(MemoryPreferences())
    private val importer = DaylioImporter(dao, dao::transaction, settings, clock, { zone })
    private val repository = MoodRepository(dao, dao::transaction, clock, { zone })

    private fun at(y: Int, m: Int, d: Int, h: Int) = LocalDateTime(y, m, d, h, 0).toInstant(TimeZone.UTC).toEpochMilliseconds()

    // ---- made-up exports ----

    private fun row(date: String, time: String = "9:00 PM", mood: String = "good", acts: String = "reading", scales: String = "", note: String = "Note $date") =
        "$date,x,${LocalDate.parse(date).dayOfWeek.name.lowercase()},$time,$mood,\"$acts\",\"$scales\",\"\",\"$note\""

    private fun csv(rows: List<String>) = ("﻿full_date,date,weekday,time,mood,activities,scales,note_title,note\n" + rows.reversed().joinToString("\n")).encodeToByteArray()

    /** One entry a day, oldest first, from [from] for [days] days; [change] rewrites a day's row. */
    private fun days(from: String = "2026-08-27", days: Int = 30, change: (String) -> String? = { row(it) }): List<String> =
        (0 until days).mapNotNull { change(LocalDate.parse(from).plus(DatePeriod(days = it)).toString()) }

    private fun files(rows: List<String>, backup: String? = null) = DaylioFiles(csv(rows), backup, "daylio_export_2026_09_26.csv")

    private fun daylio(json: String) = Base64.encode(json.encodeToByteArray())

    private suspend fun bringIn(rows: List<String>, backup: String? = null, remove: Boolean = true): ImportPlan =
        checkNotNull(importer.apply(files(rows, backup), remove) { true })

    private fun entriesOn(date: String) = dao.snapshot().entries.filter { it.date == date }

    // ---- a first import ----

    @Test
    fun aFirstImportsCountsAndTheStaysInDaylioLine() = runTest {
        val rows = listOf(row("2026-09-23", acts = "reading | walk"), row("2026-09-24"), row("2026-09-25", "8:00 AM"), row("2026-09-25"))
        val backup = daylio(
            """{"tag_groups":[{"id":1,"name":"Hobbies","order":0,"is_expanded":true}],"tags":[{"id":1,"name":"reading","id_tag_group":1,"order":0,"state":0}],
               "customMoods":[],"scales":[],"goals":[],"dayEntries":[],"metadata":{"number_of_entries":4},
               "milestones":[{},{}],"isReminderOn":true,"reminders":[{"hour":20,"minute":0,"state":0}],
               "writingTemplates":[{"predefined_template_id":3},{"title":"Mine"}],"assets":[{"type":1}]}""",
        )
        val plan = importer.dryRun(files(rows, backup))
        val today = LocalDate(2026, 9, 26)
        assertEquals("Bring in 4 Daylio entries from the export of Sep\u00A026?", importQuestion(plan, today))
        assertEquals(
            listOf("3 days, Sep\u00A023 2026 to Sep\u00A025 2026 · 2 activities in 2 groups · icons for 1 activity, letters for 1 · 3 days in a row to Sep\u00A025."),
            importDetails(plan, today),
        )
        // The quieter lines under it.
        assertEquals(listOf("Stays in Daylio: 2 Important Days · 1 reminder (8:00 PM) · 1 custom template · 1 photo."), importNotes(plan))
        assertEquals(MoodLists(moods = DEFAULT_MOODS), dao.snapshot()) // a dry run changes nothing
        // Without a .daylio nothing is known to stay in Daylio, so there's no such line.
        assertTrue(importNotes(importer.dryRun(files(rows))).none { it.startsWith("Stays") })

        val done = bringIn(rows, backup)
        assertEquals("Added 4 entries over 3 days. 3 days in a row to Sep\u00A025.", importDone(done, today))
        assertEquals("Daylio history is in", importDoneTitle(done, today))
        assertEquals(4, dao.snapshot().entries.size)
        assertTrue(dao.snapshot().entries.all { it.source == MoodEntry.DAYLIO && it.importedEpochMillis == now })
        assertEquals("Hobbies", dao.snapshot().groups.first { g -> g.uid == dao.snapshot().activities.first { it.name == "reading" }.groupUid }.name)
        // Mood comes on and the export is recorded; there's no check-in to switch (decision 7).
        assertEquals(MoodPrefs(enabled = true, daylioExportDate = "2026-09-25", daylioImportedAt = now), settings.prefs.first())
    }

    @Test
    fun daybookEntriesOnDaylioDaysAreRemovedWhenTickedAndKeptWhenNot() = runTest {
        val tried = repository.saveEntry(MoodEntry(uid = "", date = "2026-09-24", minuteOfDay = 600, moodUid = "mood-3"))
        val todays = repository.saveEntry(MoodEntry(uid = "", date = "2026-09-26", minuteOfDay = 540, moodUid = "mood-4"))
        val rows = days()
        val plan = importer.dryRun(files(rows))
        assertEquals("1 entry you made in Daybook is on a day Daylio already has. Remove it.", removeLine(plan))

        // Not ticked: that day keeps the Daybook entry and takes nothing from the export, so it never becomes a mixed day.
        val kept = importer.dryRun(files(rows), removeDaybook = false)
        assertEquals(29, kept.entries)
        assertEquals(1, kept.keptDaybook)

        bringIn(rows) // ticked, the default
        assertEquals(listOf(MoodEntry.DAYLIO), entriesOn("2026-09-24").map { it.source })
        assertNull(dao.snapshot().entries.firstOrNull { it.uid == tried.uid })
        assertEquals(todays, entriesOn("2026-09-26").single()) // not a Daylio day: untouched
    }

    @Test
    fun untickedTheDaybookEntryStaysAlone() = runTest {
        val tried = repository.saveEntry(MoodEntry(uid = "", date = "2026-09-24", minuteOfDay = 600, moodUid = "mood-3"))
        bringIn(days(), remove = false)
        assertEquals(listOf(tried), entriesOn("2026-09-24"))
        assertEquals(29 + 1, dao.snapshot().entries.size)
    }

    // ---- updating from a newer export (§5.7) ----

    @Test
    fun repeatingAnUpdateChangesNothing() = runTest {
        bringIn(days())
        val after = dao.snapshot()
        now += 86_400_000
        val again = importer.dryRun(files(days()))
        assertTrue(again.nothingNew)
        assertEquals("Nothing new", importQuestion(again, LocalDate(2026, 9, 27)))
        assertEquals(listOf("The export of Sep\u00A026 has nothing Daybook doesn't already have."), importDetails(again, LocalDate(2026, 9, 27)))

        val newer = days(days = 31)
        bringIn(newer)
        val updated = dao.snapshot()
        assertEquals(after.entries.size + 1, updated.entries.size)
        now += 86_400_000
        assertTrue(importer.dryRun(files(newer)).nothingNew)
        assertEquals(updated, dao.snapshot())
    }

    @Test
    fun aChangedDayIsReplacedAnEditedDayKeptAndADaybookDayTakesNothing() = runTest {
        bringIn(days())
        val imported = now
        val edited = entriesOn("2026-09-23").single()
        now += 3_600_000
        repository.saveEntry(edited.copy(moodUid = "mood-1")) // edited in Daybook
        val mine = repository.saveEntry(MoodEntry(uid = "", date = "2026-09-22", minuteOfDay = 60, moodUid = "mood-5"))
        now = at(2026, 9, 27, 10)

        val newer = days(days = 31) { d ->
            when (d) {
                "2026-09-25" -> row(d, note = "Changed in Daylio.")
                "2026-09-23" -> row(d, mood = "rad")
                "2026-09-22" -> row(d, mood = "awful")
                else -> row(d)
            }
        }
        val plan = importer.dryRun(files(newer))
        assertEquals("Update from the Daylio export of Sep\u00A026?", importQuestion(plan, LocalDate(2026, 9, 27)))
        assertEquals(
            listOf("1 new day · 1 changed day · 1 day kept as you edited it in Daybook · 1 day kept, made in Daybook."),
            importDetails(plan, LocalDate(2026, 9, 27)),
        )
        val before25 = entriesOn("2026-09-25").single()
        bringIn(newer)

        val replaced = entriesOn("2026-09-25").single()
        assertEquals(before25.uid, replaced.uid) // uids reused by position
        assertEquals("Changed in Daylio.", replaced.noteHtml)
        assertEquals(now to now, replaced.updatedEpochMillis to replaced.importedEpochMillis)
        assertEquals(before25.createdEpochMillis, replaced.createdEpochMillis)
        assertEquals("mood-1", entriesOn("2026-09-23").single().moodUid) // as edited in Daybook
        assertEquals(setOf("mood-4", mine.moodUid), entriesOn("2026-09-22").map { it.moodUid }.toSet()) // took nothing
        assertEquals(1, entriesOn("2026-09-26").size)
        assertTrue(entriesOn("2026-09-24").single().let { it.updatedEpochMillis == imported && it.importedEpochMillis == imported })
    }

    @Test
    fun aMovedEntryThenAnUpdateNeitherClashesNorLosesTheMove() = runTest {
        bringIn(days())
        val original = entriesOn("2026-09-24").single()
        now += 3_600_000
        val moved = repository.saveEntry(original.copy(date = "2026-08-20"))
        assertEquals(MoodEntry.DAYBOOK, moved.source)
        now += 86_400_000

        bringIn(days())
        assertEquals(moved, entriesOn("2026-08-20").single()) // the move stays
        assertEquals(original.uid, entriesOn("2026-09-24").single().uid) // and the export's row is back, at its own uid
        assertEquals(dao.snapshot().entries.size, dao.snapshot().entries.map { it.uid }.toSet().size)
    }

    @Test
    fun favoritesSurviveAnUpdate() = runTest {
        // The .daylio stars 2026-09-25 (Daylio counts months from 0); the star comes across.
        val backup = daylio("""{"dayEntries":[{"id":7,"year":2026,"month":8,"day":25,"hour":21,"minute":0,"isFavorite":true}]}""")
        bringIn(days(), backup)
        assertTrue(entriesOn("2026-09-25").single().favorite)
        now += 3_600_000
        repository.setFavorite(entriesOn("2026-09-24").single().uid, true) // a star made in Daybook
        now += 86_400_000

        // A newer CSV has no favorite column; the day changed in Daylio, and the phone's star stays.
        bringIn(days { d -> if (d == "2026-09-25") row(d, note = "Edited in Daylio.") else row(d) })
        val starred = entriesOn("2026-09-25").single()
        assertEquals("Edited in Daylio." to true, starred.noteHtml to starred.favorite)
        assertTrue(entriesOn("2026-09-24").single().favorite)
    }

    @Test
    fun aDateDeletedInDaylio() = runTest {
        // 60 days, so two missing dates keep the export above the 95% of dates a partial export falls under.
        fun sixty(change: (String) -> String? = { row(it) }) = days(from = "2026-07-28", days = 60, change = change)
        bringIn(sixty())
        val edited = entriesOn("2026-09-10").single()
        now += 3_600_000
        repository.saveEntry(edited.copy(noteHtml = "Mine now."))
        now += 86_400_000

        val newer = sixty { d -> if (d == "2026-09-12" || d == "2026-09-10") null else row(d) }
        assertEquals(listOf("1 day removed in Daylio."), importDetails(importer.dryRun(files(newer)), LocalDate(2026, 9, 27)))
        bringIn(newer)
        assertEquals(emptyList(), entriesOn("2026-09-12"))
        assertEquals("Mine now.", entriesOn("2026-09-10").single().noteHtml) // an edited day stays
    }

    // ---- refusals and edge cases (§5.8) ----

    @Test
    fun olderAndPartialExportsAreRefused() = runTest {
        bringIn(days())
        now += 86_400_000
        val line = "This export looks older than the one you brought in on Sep\u00A026. Pick the newest export."
        assertEquals(line, assertFailsWith<DaylioRefused> { importer.dryRun(files(days(days = 25))) }.message) // ends Sep 20
        assertEquals(line, assertFailsWith<DaylioRefused> { importer.dryRun(files(days(from = "2026-09-06", days = 20))) }.message) // 20 of 30 days
        assertEquals(30, dao.snapshot().entries.size)
    }

    @Test
    fun anUnknownMoodIsRefusedWithoutADaylioAndReadWithOne() = runTest {
        val rows = listOf(row("2026-09-25", mood = "calm"))
        assertEquals(
            "Daylio mood \"calm\" isn't rad, good, meh, bad or awful. Add the .daylio backup so Daybook knows its level.",
            assertFailsWith<DaylioRefused> { importer.dryRun(files(rows)) }.message,
        )
        bringIn(rows, daylio("""{"customMoods":[{"id":6,"custom_name":"calm","mood_group_id":2,"mood_group_order":1}]}"""))
        val calm = dao.snapshot().moods.single { it.name == "calm" }
        assertEquals(hashedUid("mood", "4:calm") to 4, calm.uid to calm.level) // Daylio's group 2 is good: 6 − 2
        assertEquals(calm.uid, dao.snapshot().entries.single().moodUid)
    }

    @Test
    fun aScaleMinimumOfZeroIsRaisedToOne() = runTest {
        val stress = """{"scales":[{"name":"Stress","type":1,"trend":1,"number_scale":{"min":0,"max":10,"custom_unit":"","predefined_unit":1},"text_scale":{"values":[]}}]}"""
        val rows = listOf(row("2026-09-24", scales = "Stress: 3/10 points"), row("2026-09-25", scales = "Stress: 5/10 points"))
        val plan = importer.dryRun(files(rows, daylio(stress)))
        assertTrue("Stress now starts at 1, because weeklies reads 0 as not logged." in importNotes(plan))
        assertEquals(1..10, plan.writes.scales.single().range)
        assertEquals(false, plan.writes.scales.single().higherIsBetter)
        // A 0 in the history keeps it at 0.
        val zero = importer.dryRun(files(rows + row("2026-09-23", scales = "Stress: 0/10 points"), daylio(stress)))
        assertEquals(0..10, zero.writes.scales.single().range)
    }

    @Test
    fun unusedStarterActivitiesAreDeletedAndAUsedOneKept() = runTest {
        repository.ensureStarterActivities()
        val walking = dao.snapshot().activities.single { it.name == "walking" }
        repository.saveEntry(MoodEntry(uid = "", date = "2026-09-26", minuteOfDay = 540, moodUid = "mood-4", activityUids = setOf(walking.uid)))
        bringIn(days())
        val names = dao.snapshot().activities.associate { it.name to it.groupUid }
        assertEquals(mapOf("walking" to namedGroup(EVERYDAY).uid, "reading" to namedGroup(OTHER_GROUP).uid), names)
        assertEquals(setOf(EVERYDAY, OTHER_GROUP), dao.snapshot().groups.map { it.name }.toSet()) // Everyday still holds walking
    }

    @Test
    fun theStarterGroupGoesWhenNothingIsLeftInIt() = runTest {
        repository.ensureStarterActivities()
        bringIn(days())
        assertEquals(listOf(OTHER_GROUP), dao.snapshot().groups.map { it.name })
        assertEquals(listOf("reading"), dao.snapshot().activities.map { it.name })
        assertTrue(starterSet().second.none { s -> dao.snapshot().activities.any { it.uid == s.uid && it.groupUid == namedGroup(EVERYDAY).uid } })
    }

    // ---- data safety ----

    @Test
    fun backingUpFirstAnUploadFailureChangesNothing() = runTest {
        val before = dao.snapshot()
        assertNull(importer.apply(files(days()), removeDaybook = true) { false })
        assertEquals(0, dao.writes)
        assertEquals(before, dao.snapshot())
        assertEquals(MoodPrefs(), settings.prefs.first())
    }

    @Test
    fun anExceptionHalfwayLeavesTheDatabaseUnchanged() = runTest {
        bringIn(days())
        val before = dao.snapshot()
        val prefs = settings.prefs.first()
        now += 86_400_000
        dao.failAt = "entries" // after the definitions are written
        assertFailsWith<IllegalStateException> { importer.apply(files(days(days = 31) { row(it, mood = "meh") }), true) { true } }
        assertEquals(before, dao.snapshot())
        assertEquals(prefs, settings.prefs.first())
    }

    // ---- found in review (MOOD2) ----

    @Test
    fun aDaylioWithoutScalesLeavesThePhonesStepNamesAlone() = runTest {
        val names = listOf("Drained", "Low", "OK", "Good", "Full")
        dao.upsertScales(listOf(Scale(uid = "s2mx7kq4pz3a", name = "Energy", type = Scale.TEXT, steps = names)))
        val rows = listOf(row("2026-09-24", scales = "Energy:\u00A0OK\u00A03/5"), row("2026-09-25", scales = "Energy:\u00A0Good\u00A04/5"))
        bringIn(rows, daylio("""{"tags":[]}"""))
        assertEquals(names, dao.snapshot().scales.single().steps) // the CSV's guesses ("unnamed") never replace a name
        assertTrue(dao.snapshot().entries.all { it.scaleValues.keys == setOf("s2mx7kq4pz3a") })
        // A .daylio that defines the scale brings its names, and a step it leaves unnamed keeps the phone's.
        now += 86_400_000
        val steps = listOf("Good", "Low", "unnamed", "Empty", "Steady").zip(listOf(4, 2, 5, 1, 3)) // Daylio's order field, not the list's
            .joinToString(",") { (name, order) -> """{"order":$order,"name":"$name"}""" }
        val defined = """{"scales":[{"name":"Energy","type":0,"trend":2,"text_scale":{"values":[$steps]},"number_scale":{"min":1,"max":10}}]}"""
        bringIn(rows, daylio(defined))
        assertEquals(listOf("Empty", "Low", "Steady", "Good", "Full"), dao.snapshot().scales.single().steps)
    }

    @Test
    fun anUnnamedStepShowsAsItsNumber() {
        val energy = Scale(uid = "e", name = "Energy", type = Scale.TEXT, steps = listOf(UNNAMED, "Low", "OK", UNNAMED, "Full"))
        val entry = MoodEntry(uid = "x", date = "2026-09-25", minuteOfDay = 0, moodUid = "mood-3", scaleValues = mapOf("e" to 2))
        assertEquals("Energy Low", scalesLine(entry, listOf(energy)))
        assertEquals("Energy 4 of 5", scalesLine(entry.copy(scaleValues = mapOf("e" to 4)), listOf(energy)))
    }

    @Test
    fun repeatingAnUpdateWithADaylioChangesNothing() = runTest {
        // "walk" is still active in Daylio but no entry uses it any more: the .daylio's state wins, and it isn't archived.
        val tags = daylio("""{"tags":[{"id":1,"name":"reading","order":0,"state":0},{"id":2,"name":"walk","order":1,"state":0}]}""")
        bringIn(days { d -> if (d == "2026-09-20") row(d, acts = "reading | walk") else row(d) }, tags)
        now += 86_400_000
        val newer = days(days = 31)
        val plan = bringIn(newer, tags)
        assertEquals(emptyList(), plan.noLongerUsed)
        assertEquals(false, dao.snapshot().activities.single { it.name == "walk" }.archived)
        val after = dao.snapshot()
        now += 86_400_000
        assertTrue(importer.dryRun(files(newer, tags)).nothingNew)
        assertEquals(after, dao.snapshot())
    }

    @Test
    fun anUpdateKeepsAGoalChangedInDaybookAndTakesDaylioChangesToTheOthers() = runTest {
        fun goals(walkState: Int) = daylio(
            """{"tags":[{"id":1,"name":"reading","order":0,"state":0},{"id":2,"name":"walk","order":1,"state":0}],"goals":[
            {"id_tag":1,"repeat_type":2,"repeat_value":3,"created_at":1788000000000,"end_date":-1,"state":0},
            {"id_tag":2,"repeat_type":2,"repeat_value":2,"created_at":1788000000000,"end_date":-1,"state":$walkState}]}""",
        )
        val rows = days { d -> row(d, acts = "reading | walk") }
        bringIn(rows, goals(walkState = 0))
        val reading = dao.snapshot().activities.single { it.name == "reading" }.uid
        val goal = dao.snapshot().goals.single { it.activityUid == reading }
        now += 3_600_000
        repository.endGoal(goal.uid)
        val ended = dao.snapshot().goals.single { it.uid == goal.uid }
        assertTrue(ended.archived)
        now += 3_600_000
        // Daylio still has reading's goal active, and has archived walk's.
        bringIn(rows, goals(walkState = 1))
        assertEquals(ended, dao.snapshot().goals.single { it.uid == goal.uid })
        assertTrue(dao.snapshot().goals.single { it.uid != goal.uid }.archived)
    }

    @Test
    fun theRunCountsBackFromTheExportsLastDay() = runTest {
        now = at(2026, 9, 29, 10) // the export is 4 days old: Daylio is still in use
        val plan = bringIn(days(days = 30))
        assertEquals(30 to LocalDate(2026, 9, 25), plan.streak to plan.streakTo)
        assertEquals("Added 30 entries over 30 days. 30 days in a row to Sep\u00A025.", importDone(plan, LocalDate(2026, 9, 29)))
        // A run under 2 days isn't worth a clause.
        dao.deleteEntries(dao.snapshot().entries.map { it.uid })
        settings.replace(MoodPrefs())
        val one = bringIn(listOf(row("2026-09-25")))
        assertEquals("Added 1 entry over 1 day.", importDone(one, LocalDate(2026, 9, 29)))
        assertTrue(importDetails(one, LocalDate(2026, 9, 29)).single().endsWith("letters for 0."))
    }

    @Test
    fun settingsTheAppNeverWroteAreCaughtUpByTheNextDryRun() = runTest {
        bringIn(days())
        settings.replace(MoodPrefs()) // the app stopped after the transaction, before the settings
        now += 86_400_000
        assertTrue(importer.dryRun(files(days())).nothingNew)
        assertEquals(MoodPrefs(enabled = true, daylioExportDate = "2026-09-25", daylioImportedAt = now), settings.prefs.first())
        assertFailsWith<DaylioRefused> { importer.dryRun(files(days(days = 25))) } // so an older export is refused again
        // Settings that are up to date aren't touched, and mood switched off stays off.
        settings.replace(settings.prefs.first().copy(enabled = false))
        val prefs = settings.prefs.first()
        now += 86_400_000
        importer.dryRun(files(days()))
        assertEquals(prefs, settings.prefs.first())
    }

    @Test
    fun daybookEntriesAfterTheExportAreNamedOnAFirstImport() = runTest {
        repository.saveEntry(MoodEntry(uid = "", date = "2026-09-26", minuteOfDay = 540, moodUid = "mood-4"))
        val plan = importer.dryRun(files(days()))
        assertEquals(1, plan.daybookAfter)
        assertEquals(
            "1 entry you made in Daybook is dated after Sep\u00A025, this export's last day. Updates won't bring in Daylio's entry for that day while it's there.",
            importDetails(plan, LocalDate(2026, 9, 26)).last(),
        )
        // Then a newer export whose only new day is that one: nothing comes in, and the dry run says why.
        bringIn(days())
        now += 3 * 86_400_000
        val newer = importer.dryRun(files(days(days = 31)))
        assertTrue(newer.nothingNew)
        assertEquals(listOf("Nothing from the export of Sep\u00A026 comes in: 1 day kept, made in Daybook."), importDetails(newer, LocalDate(2026, 9, 29)))
    }

    @Test
    fun sectionsTheDaylioLacksAreNamedInWords() = runTest {
        val plan = importer.dryRun(files(days(), daylio("""{"tags":[],"scales":[],"customMoods":[],"goals":[],"reminders":[],"milestones":[],"writingTemplates":[],"assets":[]}""")))
        assertEquals(listOf("Daybook couldn't read the groups and favorites in the .daylio, so it used the CSV's groups."), importNotes(plan))
    }

    @Test
    fun namesAndScalesOutsideThePhonesRulesAreRefusedByPosition() {
        fun refusal(acts: String = "reading", scales: String = "") =
            assertFailsWith<DaylioRefused> { readDaylioCsv(csv(listOf(row("2026-09-25", acts = acts, scales = scales))), 1) }.message
        // The same answers as server/daylio_csv.py's test_refusals_for_the_phones_other_rules.
        assertEquals("Activity 2 can't come in: names are up to 40 characters. Rename it in Daylio and export again.", refusal("reading | " + "x".repeat(41)))
        assertEquals("Activity 1 can't come in: names are up to 40 characters. Rename it in Daylio and export again.", refusal("😊".repeat(21)))
        mapOf(
            "Energy:\u00A0OK\u00A03/5 | Emotional Wellbeingness:\u00A04/10\u00A0points" to "Scale 2 can't come in: names are up to 22 characters. Rename it in Daylio and export again.",
            "Stress:\u00A01/1\u00A0points" to "Scale 1 can't come in: the range is 0 to 10,000, low to high. Change it in Daylio and export again.",
            "Steps:\u00A09000/12000" to "Scale 1 can't come in: the range is 0 to 10,000, low to high. Change it in Daylio and export again.",
            "Speed:\u00A05/10\u00A0km/h" to "Scale 1 can't come in: a unit is up to 10 letters. Change it in Daylio and export again.",
            "Energy:\u00A0OK\u00A01/2" to "Scale 1 can't come in: a text scale has 3 to 10 steps. Change it in Daylio and export again.",
            "Energy:\u00A0OK\u00A03/11" to "Scale 1 can't come in: a text scale has 3 to 10 steps. Change it in Daylio and export again.",
            "Energy:\u00A0${"Very ".repeat(5)}\u00A03/5" to "Scale 1 can't come in: step names are 1 to 20 characters. Rename it in Daylio and export again.",
        ).forEach { (scales, line) -> assertEquals(line, refusal(scales = scales), scales) }
        // At the limits, it reads.
        assertEquals(2, readDaylioCsv(csv(listOf(row("2026-09-25", acts = "x".repeat(40), scales = "Stress:\u00A05/10000\u00A0pointsabcd | Energy:\u00A0${"y".repeat(20)}\u00A03/10"))), 1).lists.scales.size)

        // The .daylio's own names, by their place in the file.
        fun backupRefusal(json: String) = assertFailsWith<DaylioRefused> { readDaylioBackup(daylio(json), zone) }.message
        assertEquals(
            "Group 2 in the .daylio can't come in: names are up to 40 characters. Rename it in Daylio and export again.",
            backupRefusal("""{"tag_groups":[{"id":1,"name":"Hobbies"},{"id":2,"name":"${"g".repeat(41)}"}]}"""),
        )
        assertEquals(
            "Activity 1 in the .daylio can't come in: names can't contain |. Rename it in Daylio and export again.",
            backupRefusal("""{"tags":[{"id":1,"name":"tea | cake"}]}"""),
        )
        assertEquals(
            "Mood 1 in the .daylio can't come in: names are up to 30 characters. Rename it in Daylio and export again.",
            backupRefusal("""{"customMoods":[{"id":6,"custom_name":"${"m".repeat(31)}","mood_group_id":2}]}"""),
        )
    }

    @Test
    fun goalWeekdaysCountFromSunday() {
        fun weekdays(value: Int) = readDaylioBackup(daylio("""{"tags":[{"id":1,"name":"squats","state":0}],
            "goals":[{"id_tag":1,"repeat_type":1,"repeat_value":$value,"created_at":1790000000000,"end_date":-1,"state":0}]}"""), zone)
            .goals.single().weekdays
        assertEquals(listOf("MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY"), weekdays(62))
        assertEquals(listOf("SUNDAY"), weekdays(1))
        assertEquals(7, weekdays(127).size)
    }

    @Test
    fun aGroupWithNoActiveActivityComesInHidden() = runTest {
        val json = daylio("""{"tag_groups":[{"id":1,"name":"Food"},{"id":2,"name":"Weather"},{"id":3,"name":"Empty"}],
            "tags":[{"id":1,"name":"reading","id_tag_group":1,"state":0},{"id":2,"name":"rain","id_tag_group":2,"state":1}]}""")
        assertEquals(mapOf("Food" to false, "Weather" to true, "Empty" to true), readDaylioBackup(json, zone).groups.associate { it.name to it.archived })
        // The phone's own copy of the group is hidden too.
        dao.upsertGroups(listOf(namedGroup("Weather", order = 5)))
        bringIn(days(), json)
        assertEquals(true, dao.snapshot().groups.single { it.name == "Weather" }.archived)
    }

    @Test
    fun wordsForTheRow() {
        assertEquals("Brought in Sep\u00A026 · Pick a newer export to update", importRowDetail(at(2026, 9, 26, 22), LocalDate(2026, 10, 1), zone))
        assertNull(importRowDetail(null, LocalDate(2026, 10, 1), zone))
        assertEquals("2,888", grouped(2888))
    }
}
