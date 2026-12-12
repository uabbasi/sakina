package org.myfastingapp.app

import android.content.Context
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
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
import org.myfastingapp.app.backup.WeightBackup
import org.myfastingapp.app.data.FastRepository
import org.myfastingapp.app.data.FastSessionEntity
import org.myfastingapp.app.data.MyFastingAppDatabase
import org.myfastingapp.app.data.SettingsStore
import org.myfastingapp.app.data.WeightEntryDao
import org.myfastingapp.app.data.WeightEntryEntity
import org.myfastingapp.app.domain.UserSettings

/** Bring back against a real (in-memory) Room database: one transaction, the phone's ids kept. */
@RunWith(AndroidJUnit4::class)
class BringBackDbTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private lateinit var database: MyFastingAppDatabase
    private val settingsStore = SettingsStore(context)
    // SettingsStore is the .dev app's own; put it back afterwards.
    private val savedSettings: UserSettings = runBlocking { settingsStore.settings.first() }
    private val h = 60 * 60 * 1_000L
    private val day = 24 * h
    private val t0 = 1_700_000_000_000L

    @Before
    fun setUp() {
        database = Room.inMemoryDatabaseBuilder(context, MyFastingAppDatabase::class.java).build()
    }

    @After
    fun tearDown() {
        database.close()
        runBlocking { settingsStore.replace(savedSettings) }
    }

    @Test
    fun aWriteKilledBetweenTheTwoTablesChangesNothing() = runTest {
        val killedHalfway = object : WeightEntryDao by database.weightEntryDao() {
            override suspend fun replaceAll(entries: List<WeightEntryEntity>) = error("killed halfway")
        }
        val repository = repository(killedHalfway)
        seed()
        val before = repository.allSessionsSnapshot() to repository.allWeightsSnapshot()

        val outcome = runCatching { repository.bringBack(copy(), nowEpochMillis = t0 + 100 * day) }

        assertTrue(outcome.isFailure)
        assertEquals(before, repository.allSessionsSnapshot() to repository.allWeightsSnapshot())
    }

    @Test
    fun bringBackAddsTheCopyAndKeepsThePhonesRows() = runTest {
        val repository = repository(database.weightEntryDao())
        val ids = seed()

        val result = repository.bringBack(copy(), nowEpochMillis = t0 + 100 * day)
        val sessions = repository.allSessionsSnapshot()

        assertEquals(700, result.addedFasts)
        assertEquals(702, sessions.size)
        assertTrue(sessions.map { it.id }.containsAll(ids))
        assertEquals(421, repository.allWeightsSnapshot().size)
        // Again with the same copy: nothing changes.
        assertEquals(0, repository.bringBack(copy(), nowEpochMillis = t0 + 100 * day).addedFasts)
        assertEquals(sessions, repository.allSessionsSnapshot())
    }

    private fun repository(weights: WeightEntryDao) =
        FastRepository(database.fastSessionDao(), weights, settingsStore, BackupCodec()) { block -> database.withTransaction { block() } }

    private suspend fun seed(): List<Long> {
        val ids = listOf(t0 + 90 * day, t0 + 91 * day).map { start ->
            database.fastSessionDao().insert(FastSessionEntity(0, "16_8", "16:8", 16 * 3_600L, start, start + 16 * h, start, start))
        }
        database.weightEntryDao().insert(WeightEntryEntity(0, 90.0, t0 + 90 * day, t0 + 90 * day))
        return ids
    }

    /** Years of history, like the owner's import: 700 fasts and 420 weigh-ins before the phone's. */
    private fun copy() = ImportedBackup(
        UserSettings(),
        (0 until 700).map { i ->
            val start = t0 - (i + 1) * 2 * day
            SessionBackup("16_8", "16:8", 16 * 3_600L, start, start + 16 * h, start, start)
        },
        (0 until 420).map { i -> WeightBackup(100.0 - i * 0.01, t0 - i * 3 * day, t0) },
    )
}
