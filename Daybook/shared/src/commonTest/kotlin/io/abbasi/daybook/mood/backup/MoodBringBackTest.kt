package io.abbasi.daybook.mood.backup

import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.OTHER_GROUP
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.hashedUid
import io.abbasi.daybook.mood.namedGroup
import io.abbasi.daybook.mood.starterSet
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.time.TimeSource
import kotlinx.datetime.LocalDate
import kotlinx.datetime.plus
import kotlinx.datetime.DatePeriod
import kotlinx.serialization.json.Json

/** Bring back for mood (MOOD_SPEC §4.4), every case from MOOD1's test list. */
class MoodBringBackTest {
    private val json = Json { encodeDefaults = true; ignoreUnknownKeys = true }
    private val hobbies = ActivityGroup(uid = "ghobby", name = "Hobbies", updatedEpochMillis = 10)
    private val reading = Activity(uid = "aread", name = "reading", groupUid = "ghobby", updatedEpochMillis = 10)
    private val walk = Activity(uid = "awalk", name = "walk", groupUid = "ghobby", updatedEpochMillis = 10)

    private fun entry(uid: String, updated: Long, mood: String = "mood-4", date: String = "2026-10-11", minute: Int = 1301, activities: Set<String> = emptySet()) =
        MoodEntry(uid = uid, date = date, minuteOfDay = minute, moodUid = mood, activityUids = activities, createdEpochMillis = 1, updatedEpochMillis = updated)

    private fun phone(vararg entries: MoodEntry, activities: List<Activity> = listOf(reading, walk)) =
        MoodLists(moods = DEFAULT_MOODS, groups = listOf(hobbies), activities = activities, entries = entries.toList())

    private fun copy(vararg entries: MoodEntry, lists: MoodLists = phone(*entries), prefs: MoodPrefs = MoodPrefs()) =
        MoodBackup(lists.copy(entries = entries.toList()), prefs)

    /** A copy as it arrives: written by the codec and read back, so the read's rules apply too. */
    private fun fromFile(lists: MoodLists, prefs: MoodPrefs = MoodPrefs()) =
        readMood(json, moodJson(json, lists), moodSettingsJson(json, prefs))

    private fun merge(phone: MoodLists, copy: MoodBackup, prefs: MoodPrefs = MoodPrefs()) = bringBackMood(phone, prefs, copy)

    // ---- entries ----

    @Test
    fun theSameUidKeepsTheLaterEdit() {
        val phone = phone(entry("e1", updated = 100, mood = "mood-3"), entry("e2", updated = 300, mood = "mood-2"))
        val result = merge(phone, copy(entry("e1", updated = 200, mood = "mood-5"), entry("e2", updated = 250, mood = "mood-1")))
        assertEquals(mapOf("e1" to "mood-5", "e2" to "mood-2"), result.lists.entries.associate { it.uid to it.moodUid })
        assertEquals(0, result.addedEntries)
        assertEquals(1, result.updatedEntries)
    }

    @Test
    fun onATieThePhonesEntryStays() {
        val mine = entry("e1", updated = 100, mood = "mood-3").copy(favorite = true)
        val result = merge(phone(mine), copy(entry("e1", updated = 100, mood = "mood-5")))
        assertEquals(listOf(mine), result.lists.entries)
        assertEquals(0, result.updatedEntries)
    }

    @Test
    fun differentUidsAreAlwaysDifferentEntries() {
        // Two entries at the same minute of the same day, one from each side: several a day are normal.
        val result = merge(phone(entry("e1", updated = 1)), copy(entry("e2", updated = 1), entry("e3", updated = 1, date = "2026-10-10")))
        assertEquals(setOf("e1", "e2", "e3"), result.lists.entries.map { it.uid }.toSet())
        assertEquals(2, result.addedEntries)
    }

    @Test
    fun runningItAgainChangesNothing() {
        val phone = phone(entry("e1", updated = 100), entry("e2", updated = 300))
        val theirs = fromFile(
            MoodLists(
                moods = DEFAULT_MOODS + Mood("mcalm", 4, "calm", icon = "🌿", order = 1, updatedEpochMillis = 50),
                groups = listOf(hobbies.copy(name = "Fun", updatedEpochMillis = 20), ActivityGroup("gpeople", "People", order = 1, updatedEpochMillis = 20)),
                activities = listOf(reading, Activity("afriends", "friends", "gpeople", updatedEpochMillis = 20), Activity("astray", "kite", "gnowhere", updatedEpochMillis = 20)),
                scales = listOf(Scale("senergy", "Energy", Scale.TEXT, steps = listOf("Low", "OK", "Full"), updatedEpochMillis = 20)),
                entries = listOf(entry("e1", updated = 200, mood = "mcalm", activities = setOf("afriends", "astray")), entry("e3", updated = 1)),
            ),
            MoodPrefs(enabled = true),
        )
        val once = merge(phone, theirs)
        val twice = merge(once.lists, theirs, once.prefs)
        assertEquals(once.lists, twice.lists)
        assertEquals(once.prefs, twice.prefs)
        assertEquals(listOf(0, 0, 0), listOf(twice.addedEntries, twice.updatedEntries, twice.addedActivities))
        assertEquals(listOf(1, 1, 2), listOf(once.addedEntries, once.updatedEntries, once.addedActivities))
    }

    // ---- definitions ----

    @Test
    fun definitionsMergeByUidWithTheLaterEditWinning() {
        val renamedGood = DEFAULT_MOODS[1].copy(name = "fine", updatedEpochMillis = 40)
        val energy = Scale("senergy", "Energy", Scale.TEXT, steps = listOf("Low", "OK", "Full"), updatedEpochMillis = 10)
        val goal = Goal("goal1", activityUid = "aread", repeat = Goal.WEEKLY, times = 5, startDate = "2026-09-01", updatedEpochMillis = 10)
        val phone = phone().copy(scales = listOf(energy), groups = listOf(hobbies.copy(expanded = false, updatedEpochMillis = 30)))
        val theirs = MoodBackup(
            MoodLists(
                moods = DEFAULT_MOODS.map { if (it.uid == renamedGood.uid) renamedGood else it },
                groups = listOf(hobbies.copy(name = "Fun", updatedEpochMillis = 20), namedGroup("People")),
                activities = listOf(reading.copy(name = "books", updatedEpochMillis = 20), walk.copy(archived = true, updatedEpochMillis = 5)),
                scales = listOf(energy.copy(steps = listOf("Low", "OK", "Good", "Full"), updatedEpochMillis = 11)),
                goals = listOf(goal),
            ),
        )
        val result = merge(phone, theirs).lists
        assertEquals("fine", result.moods.first { it.uid == "mood-4" }.name) // a default renamed on the other phone
        assertEquals(listOf(false to "Hobbies", true to "People"), result.groups.map { it.expanded to it.name }) // phone's edit is later
        assertEquals(listOf("books" to false, "walk" to false), result.activities.map { it.name to it.archived })
        assertEquals(4, result.scales.single().steps.size)
        assertEquals(listOf(goal), result.goals)
    }

    @Test
    fun twoActivitiesWithTheSameNameAreBothKept() {
        // Made by hand on two phones: different uids, so different activities. The editor's Replace merges them later.
        val otherWalk = Activity("awalk2", "walk", "ghobby", updatedEpochMillis = 99)
        val result = merge(phone(), copy(lists = phone(activities = listOf(otherWalk))))
        assertEquals(listOf("aread", "awalk", "awalk2"), result.lists.activities.map { it.uid })
        assertEquals(2, result.lists.activities.count { it.name == "walk" })
    }

    @Test
    fun aDefinitionsOnlyFileFromElsewhereBringsTheOwnersActivities() {
        // The phone has made its starter set and has entries; the file (the the desktop importer route) has no settings and no entries.
        val (everyday, starters) = starterSet()
        val today = entry("e1", updated = 5, activities = setOf(starters[5].uid))
        val phone = MoodLists(moods = DEFAULT_MOODS, groups = listOf(everyday), activities = starters, entries = listOf(today))
        val groups = (0 until 12).map { g -> ActivityGroup(hashedUid("group", "group $g"), "Group $g", order = g, createdEpochMillis = 7, updatedEpochMillis = 7) }
        val activities = (0 until 240).map { i ->
            val name = if (i == 0) "reading" else "activity $i" // "reading" is also a starter: the hashed uid is the same
            Activity(hashedUid("activity", name), name, groups[i % 12].uid, icon = "menu_book", order = i / 12, createdEpochMillis = 7, updatedEpochMillis = 7)
        }
        val file = readMood(json, moodJson(json, MoodLists(groups = groups, activities = activities)), null)
        val prefs = MoodPrefs(enabled = true, palette = MoodPrefs.SOFT)
        val result = merge(phone, file, prefs)

        // The 11 starters no entry uses go, and "Everyday" with them (owner feedback, MOOD2); "reading" is the file's now.
        assertEquals(12, result.lists.groups.size)
        assertEquals(240, result.lists.activities.size)
        assertEquals(starters.filter { it.name != "reading" }.map { it.uid }.toSet(), result.deletedActivities)
        assertEquals(setOf(everyday.uid), result.deletedGroups)
        assertEquals("Group 0", result.lists.groups.first { g -> g.uid == result.lists.activities.first { it.name == "reading" }.groupUid }.name)
        assertEquals(239, result.addedActivities)
        assertEquals(listOf(today), result.lists.entries) // entries untouched, and the link to reading still resolves
        assertEquals(prefs, result.prefs) // no settings in the file: nothing switches
        assertEquals(result.lists, merge(result.lists, file, prefs).lists)
    }

    @Test
    fun aStarterWithAGoalStaysWhenTheOwnersActivitiesArrive() {
        val (everyday, starters) = starterSet()
        val goal = Goal("goal1", activityUid = starters[3].uid, repeat = Goal.DAILY, startDate = "2026-09-01")
        val phone = MoodLists(moods = DEFAULT_MOODS, groups = listOf(everyday), activities = starters, goals = listOf(goal))
        val own = Activity(uid = "aown", name = "pottery", groupUid = everyday.uid, updatedEpochMillis = 7)
        val file = readMood(json, moodJson(json, MoodLists(groups = listOf(everyday), activities = listOf(own))), null)
        val result = merge(phone, file, MoodPrefs(enabled = true))

        assertEquals(setOf(starters[3].uid, "aown"), result.lists.activities.map { it.uid }.toSet())
        assertEquals(listOf(goal), result.lists.goals)
    }

    // ---- dangling references ----

    @Test
    fun danglingReferencesAreRepairedOrDropped() {
        // The phone has no moods yet (mood never shown), and its one activity's group is gone.
        val phone = MoodLists(activities = listOf(Activity("alone", "alone", "ggone", updatedEpochMillis = 3)))
        val file = fromFile(
            MoodLists(
                // No moods list at all, like a partial file: entries on default moods still count.
                groups = listOf(hobbies),
                activities = listOf(reading, Activity("akite", "kite", "gnowhere", updatedEpochMillis = 2)),
                scales = listOf(Scale("sstress", "Stress", Scale.NUMBER, min = 1, max = 10)),
                goals = listOf(Goal("goal1", "agone", repeat = Goal.WEEKLY, times = 2, startDate = "2026-09-01")),
                entries = listOf(
                    entry("e1", updated = 1, activities = setOf("aread", "agone")).copy(scaleValues = mapOf("sstress" to 11, "sgone" to 2)),
                    entry("e2", updated = 1, mood = "mcustom"),
                ),
            ),
        )
        assertEquals(listOf(2, 1, 2), listOf(file.skipped, file.droppedLinks, file.droppedValues)) // goal and e2; agone; 11 and sgone

        val result = merge(phone, file).lists
        assertEquals(DEFAULT_MOODS.map { it.uid }, result.moods.map { it.uid })
        val other = namedGroup(OTHER_GROUP)
        assertEquals(listOf(hobbies.uid, other.uid), result.groups.map { it.uid })
        assertEquals(1, result.groups.last().order)
        assertEquals(mapOf("alone" to other.uid, "aread" to hobbies.uid, "akite" to other.uid), result.activities.associate { it.uid to it.groupUid })
        val e1 = result.entries.single()
        assertEquals(setOf("aread"), e1.activityUids)
        assertEquals(emptyMap(), e1.scaleValues)
        assertEquals(emptyList(), result.goals)
        assertEquals(result, merge(result, file).lists) // "Other" is made once
    }

    // ---- settings ----

    @Test
    fun moodSettingsStillAtTheirDefaultTakeTheCopysValue() {
        val theirs = MoodPrefs(enabled = true, palette = MoodPrefs.SOFT, showGroups = false, daylioExportDate = "2026-09-26", daylioImportedAt = 9)
        val mine = MoodPrefs(showGroups = true, activitySort = MoodPrefs.SORT_AZ)
        assertEquals(theirs.copy(activitySort = MoodPrefs.SORT_AZ), merge(phone(), copy(prefs = theirs), mine).prefs)
        assertEquals(mine, merge(phone(), copy(prefs = MoodPrefs()), mine).prefs)
    }

    // ---- size ----

    @Test
    fun eightYearsOfEntriesMergeQuickly() {
        val random = Random(4)
        val groups = (0 until 12).map { ActivityGroup("g$it", "Group $it", order = it, updatedEpochMillis = 1) }
        val activities = (0 until 240).map { Activity("a$it", "activity $it", "g${it % 12}", order = it / 12, updatedEpochMillis = 1) }
        val start = LocalDate(2018, 3, 1)
        val entries = (0 until 2_900).map { i ->
            val set = (0 until random.nextInt(0, 12)).mapTo(LinkedHashSet()) { "a${random.nextInt(240)}" }
            entry("e$i", updated = 1_000L + i, mood = "mood-${random.nextInt(1, 6)}", date = start.plus(DatePeriod(days = i)).toString(), activities = set)
                .copy(noteHtml = "A few words.<br>".repeat(random.nextInt(0, 5)))
        }
        val file = fromFile(MoodLists(DEFAULT_MOODS, groups, activities, entries = entries))
        assertEquals(2_900, file.lists.entries.size)
        // The phone already has this year's last 30 entries, 5 of them edited later on the phone.
        val phone = MoodLists(DEFAULT_MOODS, groups, activities, entries = entries.takeLast(30).mapIndexed { i, e -> if (i < 5) e.copy(favorite = true, updatedEpochMillis = 9_999) else e })

        val mark = TimeSource.Monotonic.markNow()
        val result = merge(phone, file)
        val took = mark.elapsedNow()
        assertEquals(2_900, result.lists.entries.size)
        assertEquals(2_870, result.addedEntries)
        assertEquals(0, result.updatedEntries)
        assertEquals(5, result.lists.entries.count { it.favorite })
        assertTrue(took.inWholeMilliseconds < 500, "merge took $took")
    }
}
