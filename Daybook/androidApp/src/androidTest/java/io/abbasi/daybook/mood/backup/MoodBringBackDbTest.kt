package io.abbasi.daybook.mood.backup

import android.content.Context
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodDao
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodPrefs
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runTest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.backup.ImportedBackup
import org.myfastingapp.app.backup.SessionBackup
import org.myfastingapp.app.data.FastRepository
import org.myfastingapp.app.data.FastSessionEntity
import org.myfastingapp.app.data.MyFastingAppDatabase
import org.myfastingapp.app.data.SettingsStore
import org.myfastingapp.app.domain.UserSettings

/** Bring back with mood against a real (in-memory) Room database: fasts and mood in one transaction (MOOD_SPEC §4.4). */
@RunWith(AndroidJUnit4::class)
class MoodBringBackDbTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private lateinit var database: MyFastingAppDatabase
    private val settingsStore = SettingsStore(context)
    // SettingsStore is the .dev app's own; put it back afterwards.
    private val savedSettings: UserSettings = runBlocking { settingsStore.settings.first() }
    private val h = 60 * 60 * 1_000L
    private val t0 = 1_790_000_000_000L

    @Before
    fun setUp() {
        database = Room.inMemoryDatabaseBuilder(context, MyFastingAppDatabase::class.java).build()
    }

    @After
    fun tearDown() {
        database.close()
        runBlocking { settingsStore.replace(savedSettings) }
    }

    private val repository get() =
        FastRepository(database.fastSessionDao(), database.weightEntryDao(), settingsStore, BackupCodec()) { block -> database.withTransaction { block() } }

    private fun entry(uid: String, day: Int, updated: Long = 1) =
        MoodEntry(uid = uid, date = "2026-09-%02d".format(day), minuteOfDay = 1260, moodUid = "mood-4", updatedEpochMillis = updated)

    private suspend fun seed() {
        database.fastSessionDao().insert(FastSessionEntity(0, "16_8", "16:8", 16 * 3_600L, t0, t0 + 16 * h, t0, t0))
        database.moodDao().upsertMoods(DEFAULT_MOODS)
        database.moodDao().upsertEntries(listOf(entry("mine1", 1, updated = 5), entry("mine2", 2)))
    }

    private val copy = ImportedBackup(
        UserSettings(),
        listOf(SessionBackup("16_8", "16:8", 16 * 3_600L, t0 - 48 * h, t0 - 32 * h, t0, t0)),
        emptyList(),
        // A new mood too, so a mood row is written before the entries fail.
        mood = MoodBackup(MoodLists(moods = DEFAULT_MOODS + Mood("mcalm", 4, "calm", icon = "🌿", updatedEpochMillis = 3), entries = (1..28).map { entry("copy$it", it) } + entry("mine1", 1, updated = 9))),
    )

    private suspend fun state() = repository.allSessionsSnapshot() to database.moodDao().lists()

    @Test
    fun aMoodWriteKilledHalfwayChangesNothing() = runTest {
        seed()
        val before = state()
        val killedHalfway = object : MoodDao by database.moodDao() {
            override suspend fun upsertEntries(rows: List<MoodEntry>) = error("killed halfway")
        }

        val outcome = runCatching { repository.bringBack(copy) { killedHalfway.bringBack(copy.mood, MoodPrefs()) } }

        assertTrue(outcome.isFailure)
        assertEquals(before, state())
    }

    @Test
    fun fastsAndMoodComeBackTogetherAndAgainChangesNothing() = runTest {
        seed()
        lateinit var merge: MoodMerge
        val result = repository.bringBack(copy) { merge = database.moodDao().bringBack(copy.mood, MoodPrefs()) }
        val after = state()

        assertEquals(1, result.addedFasts)
        assertEquals(listOf(28, 1), listOf(merge.addedEntries, merge.updatedEntries))
        assertEquals(30, after.second.entries.size)
        assertEquals(9L, after.second.entries.first { it.uid == "mine1" }.updatedEpochMillis)

        repository.bringBack(copy) { merge = database.moodDao().bringBack(copy.mood, MoodPrefs()) }
        assertEquals(listOf(0, 0), listOf(merge.addedEntries, merge.updatedEntries))
        assertEquals(after.first, repository.allSessionsSnapshot())
        assertEquals(after.second.entries.toSet(), database.moodDao().lists().entries.toSet())
    }
}
