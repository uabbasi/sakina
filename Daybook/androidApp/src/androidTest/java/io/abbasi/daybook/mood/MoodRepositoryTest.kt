package io.abbasi.daybook.mood

import android.content.Context
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlin.time.Clock
import kotlin.time.Instant
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import kotlinx.datetime.TimeZone
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.data.MyFastingAppDatabase

/** MoodRepository against a real (in-memory) Room database: the DAO's SQL, the converters and the save rules. */
@RunWith(AndroidJUnit4::class)
class MoodRepositoryTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private lateinit var database: MyFastingAppDatabase
    private lateinit var repository: MoodRepository
    private val zone = TimeZone.of("America/Los_Angeles")
    // Wed Oct 14 2026, 9:41 PM in Los Angeles.
    private var nowMillis = Instant.parse("2026-10-15T04:41:00Z").toEpochMilliseconds()
    private var uids = 0

    @Before
    fun setUp() {
        database = Room.inMemoryDatabaseBuilder(context, MyFastingAppDatabase::class.java).build()
        val clock = object : Clock {
            override fun now() = Instant.fromEpochMilliseconds(nowMillis)
        }
        repository = MoodRepository(
            database.moodDao(), { block -> database.withTransaction { block() } }, clock, { zone }, { "uid${++uids}".padEnd(12, 'x') },
        )
    }

    @After
    fun tearDown() = database.close()

    private fun entry(date: String = "2026-10-14", minute: Int = 1301, mood: String = "mood-4") =
        MoodEntry(uid = "", date = date, minuteOfDay = minute, moodUid = mood)

    private suspend fun refused(block: suspend () -> Unit): String {
        try {
            block()
        } catch (e: RuleBroken) {
            return e.message!!
        }
        fail("expected a RuleBroken")
        error("unreachable")
    }

    @Test
    fun defaultMoodsAreAddedOnceAndARenamedDefaultIsKept() = runTest {
        repository.ensureDefaultMoods()
        assertEquals(listOf("rad", "good", "meh", "bad", "awful"), repository.moods.first().map { it.name })
        database.moodDao().upsertMoods(listOf(DEFAULT_MOODS[1].copy(name = "fine", updatedEpochMillis = 5)))
        repository.ensureDefaultMoods()
        assertEquals(listOf("rad", "fine", "meh", "bad", "awful"), repository.moods.first().map { it.name })
    }

    @Test
    fun theStarterSetComesOnlyToAPhoneWithNoActivities() = runTest {
        repository.ensureStarterActivities()
        repository.ensureStarterActivities()
        assertEquals(12, repository.activities.first().size)
        assertEquals(listOf("Everyday"), repository.groups.first().map { it.name })

        repository.deleteAll()
        database.moodDao().upsertActivities(listOf(Activity(uid = "a1", name = "reading", groupUid = "g1")))
        repository.ensureStarterActivities()
        assertEquals(listOf("reading"), repository.activities.first().map { it.name })
    }

    @Test
    fun aNewEntryGetsItsUidTimesAndSourceAndRoundTripsThroughTheTable() = runTest {
        repository.ensureDefaultMoods()
        repository.ensureStarterActivities()
        val (_, starter) = starterSet()
        val energy = Scale(uid = "senergy", name = "Energy", type = Scale.TEXT, steps = listOf("Drained", "Low", "OK", "Good", "Full"))
        database.moodDao().upsertScales(listOf(energy))

        val saved = repository.saveEntry(
            entry().copy(
                activityUids = linkedSetOf(starter[5].uid, starter[0].uid),
                scaleValues = mapOf(energy.uid to 3),
                noteTitle = "A \"quiet\" evening",
                noteHtml = plainToNoteHtml("Tea & cake <3\nEarly night."),
                source = MoodEntry.DAYLIO, // ignored for a new entry
            ),
        )

        assertEquals("uid1xxxxxxxx", saved.uid)
        assertEquals(MoodEntry.DAYBOOK, saved.source)
        assertNull(saved.importedEpochMillis)
        assertEquals(nowMillis, saved.createdEpochMillis)
        assertEquals(nowMillis, saved.updatedEpochMillis)
        assertEquals(listOf(saved), repository.entries.first())
        assertEquals("Tea & cake &lt;3<br>Early night.", repository.entries.first().single().noteHtml)
    }

    @Test
    fun anEditKeepsCreatedAndSourceAndMovesUpdated() = runTest {
        repository.ensureDefaultMoods()
        val saved = repository.saveEntry(entry())
        nowMillis += 60_000
        val edited = repository.saveEntry(saved.copy(moodUid = "mood-5", minuteOfDay = 1200))
        assertEquals(saved.uid, edited.uid)
        assertEquals(saved.createdEpochMillis, edited.createdEpochMillis)
        assertEquals(nowMillis, edited.updatedEpochMillis)
        assertEquals(listOf("mood-5"), repository.entries.first().map { it.moodUid })
    }

    @Test
    fun movingAnImportedEntryToAnotherDateMakesItADaybookEntryWithANewUid() = runTest {
        repository.ensureDefaultMoods()
        val imported = MoodEntry(
            uid = hashedUid("entry", "2026-10-10:0"), date = "2026-10-10", minuteOfDay = 1260, moodUid = "mood-3",
            source = MoodEntry.DAYLIO, importedEpochMillis = 1_790_000_000_000, createdEpochMillis = 1_790_000_000_000,
            updatedEpochMillis = 1_790_000_000_000,
        )
        database.moodDao().upsertEntries(listOf(imported))

        val sameDay = repository.saveEntry(imported.copy(minuteOfDay = 1200))
        assertEquals(imported.uid, sameDay.uid)
        assertEquals(MoodEntry.DAYLIO, sameDay.source)
        assertEquals(imported.importedEpochMillis, sameDay.importedEpochMillis)

        val moved = repository.saveEntry(sameDay.copy(date = "2026-10-11"))
        assertNotEquals(imported.uid, moved.uid)
        assertEquals(MoodEntry.DAYBOOK, moved.source)
        assertNull(moved.importedEpochMillis)
        assertEquals(listOf(moved), repository.entries.first())
    }

    @Test
    fun savesThatBreakARuleChangeNothing() = runTest {
        repository.ensureDefaultMoods()
        assertEquals("That day hasn't come yet.", refused { repository.saveEntry(entry(minute = 1302)) })
        assertEquals("That day hasn't come yet.", refused { repository.saveEntry(entry(date = "2026-10-15", minute = 0)) })
        assertEquals("Pick a mood.", refused { repository.saveEntry(entry(mood = "mood-9")) })
        assertEquals("An activity is missing. Try again.", refused { repository.saveEntry(entry().copy(activityUids = setOf("gone"))) })
        assertEquals(emptyList<MoodEntry>(), repository.entries.first())
    }

    @Test
    fun entriesComeNewestFirstByDateTimeThenCreated() = runTest {
        repository.ensureDefaultMoods()
        val a = repository.saveEntry(entry(date = "2026-10-13", minute = 1260))
        val b = repository.saveEntry(entry(date = "2026-10-14", minute = 480))
        nowMillis += 1
        val c = repository.saveEntry(entry(date = "2026-10-14", minute = 480))
        val d = repository.saveEntry(entry(date = "2026-10-14", minute = 1200))
        assertEquals(listOf(d, c, b, a).map { it.uid }, repository.entries.first().map { it.uid })
    }

    @Test
    fun theThreeAmRuleReadsYesterdayFromTheTable() = runTest {
        repository.ensureDefaultMoods()
        nowMillis = Instant.parse("2026-10-15T08:30:00Z").toEpochMilliseconds() // 1:30 AM Thursday in Los Angeles
        assertEquals(NewEntrySlot(kotlinx.datetime.LocalDate(2026, 10, 14), 1439), repository.newEntrySlot())
        repository.saveEntry(entry(date = "2026-10-14", minute = 1439))
        assertEquals(NewEntrySlot(kotlinx.datetime.LocalDate(2026, 10, 15), 90), repository.newEntrySlot())
    }

    @Test
    fun theStarCountsAsAnEdit() = runTest {
        repository.ensureDefaultMoods()
        val saved = repository.saveEntry(entry())
        nowMillis += 1_000
        repository.setFavorite(saved.uid, true)
        val starred = repository.entries.first().single()
        assertTrue(starred.favorite)
        assertEquals(nowMillis, starred.updatedEpochMillis)
        repository.setFavorite("missing", true) // nothing to star, nothing thrown
    }

    @Test
    fun inlineAddGoesToTheEndOfItsGroupOrToOther() = runTest {
        repository.ensureStarterActivities()
        val everyday = repository.groups.first().single()
        val kite = repository.addActivity("  kite flying ", everyday.uid)
        assertEquals("kite flying", kite.name)
        assertEquals(12, kite.order)
        assertEquals("", kite.icon)

        val chess = repository.addActivity("chess", null)
        val other = repository.groups.first().single { it.uid == chess.groupUid }
        assertEquals("Other", other.name)
        assertEquals(1, other.order)
        assertEquals(0, chess.order)
        assertEquals(other.uid, repository.addActivity("go", null).groupUid) // the same Other, not a second one

        assertEquals("You already have reading.", refused { repository.addActivity("Reading", null) })
        assertEquals("Names can't contain |.", refused { repository.addActivity("a | b", null) })
    }

    @Test
    fun aGroupsExpandedStateIsStored() = runTest {
        repository.ensureStarterActivities()
        val group = repository.groups.first().single()
        repository.setGroupExpanded(group.uid, false)
        assertFalse(repository.groups.first().single().expanded)
        assertEquals(nowMillis, repository.groups.first().single().updatedEpochMillis)
    }

    @Test
    fun deleteAndDeleteAll() = runTest {
        repository.ensureDefaultMoods()
        repository.ensureStarterActivities()
        val a = repository.saveEntry(entry())
        val b = repository.saveEntry(entry(minute = 1200))
        repository.deleteEntry(a.uid)
        assertEquals(listOf(b.uid), repository.entries.first().map { it.uid })
        repository.deleteAll()
        assertEquals(0, database.moodDao().entryCount())
        assertTrue(repository.activities.first().isEmpty() && repository.groups.first().isEmpty())
        // The phone is a new install again: the default moods are there, so an entry saves without a relaunch.
        assertEquals(DEFAULT_MOODS, repository.moods.first())
        repository.saveEntry(entry())
        assertEquals(1, database.moodDao().entryCount())
    }
}
