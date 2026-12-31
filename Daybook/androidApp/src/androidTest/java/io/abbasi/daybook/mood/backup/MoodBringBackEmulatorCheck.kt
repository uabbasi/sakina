package io.abbasi.daybook.mood.backup

import android.content.Context
import android.os.Build
import android.util.Log
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodRepository
import io.abbasi.daybook.mood.MoodSettings
import io.abbasi.daybook.mood.starterSet
import kotlin.time.TimeSource
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.backup.CopyPick
import org.myfastingapp.app.backup.HomeBackup
import org.myfastingapp.app.backup.UploadResult
import org.myfastingapp.app.backup.bringBackDone
import org.myfastingapp.app.data.FastRepository
import org.myfastingapp.app.data.FastSessionEntity
import org.myfastingapp.app.data.MyFastingAppDatabase
import org.myfastingapp.app.data.SettingsStore
import org.myfastingapp.app.data.myFastingAppSettings

/**
 * MOOD1's emulator check of Bring back with mood, through the .dev app's own HomeBackup and a local receiver (FAMILY_PLAN
 * M4's "Build A"): `DAYBOOK_DATA=/tmp/… cargo run --locked -p sakina-receivers --bin daybook-backup -- --dev-login me@example.com`,
 * `bin/adb-emu reverse tcp:8787 tcp:8787`, and the .dev app's files/backup-url holding http://127.0.0.1:8787. The copy
 * is any v4 file placed in a UUID folder under that login. The phone side is an in-memory database, so the app's own
 * rows are never touched; the settings it writes are put back. Skipped unless run with `-e copy <installId>/<name>`:
 *
 *     bin/adb-emu shell am instrument -w -e class io.abbasi.daybook.mood.backup.MoodBringBackEmulatorCheck \
 *       -e copy <installId>/<name> io.abbasi.daybook.dev.test/androidx.test.runner.AndroidJUnitRunner
 */
@RunWith(AndroidJUnit4::class)
class MoodBringBackEmulatorCheck {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    @Test
    fun bringsBackACopyFromTheLocalReceiver(): Unit = runBlocking {
        val pick = InstrumentationRegistry.getArguments().getString("copy")
        assumeTrue("needs -e copy <installId>/<name> and a local receiver", pick != null)
        val (install, name) = pick!!.split("/")

        val database = Room.inMemoryDatabaseBuilder(context, MyFastingAppDatabase::class.java).build()
        val moodDao = database.moodDao()
        val settingsStore = SettingsStore(context)
        val moodSettings = MoodSettings(context.myFastingAppSettings)
        val savedSettings = settingsStore.settings.first()
        val savedPrefs = moodSettings.prefs.first()
        val codec = BackupCodec(platform = "android", device = Build.MODEL, appVersion = "emulator check")
        val repository = FastRepository(
            database.fastSessionDao(), database.weightEntryDao(), settingsStore, codec,
            moodSnapshot = { MoodBackup(moodDao.lists(), moodSettings.prefs.first()) },
        ) { block -> database.withTransaction { block() } }
        val home = HomeBackup(context, repository, settingsStore, codec, MoodRepository(moodDao, { block -> database.withTransaction { block() } }), moodDao, moodSettings)
        try {
            var mark = TimeSource.Monotonic.markNow()
            val copy = home.download(CopyPick(install, name))
            val downloaded = mark.elapsedNow()
            val theirs = copy.mood.lists.entries

            // The phone: a fast, the starter set, and three entries: one the copy also has but edited later here, one the
            // copy has with a newer edit, and one made only here.
            database.fastSessionDao().insert(FastSessionEntity(0, "16_8", "16:8", 57_600, 1_790_650_800_000, 1_790_712_000_000, 1_790_650_800_000, 1_790_712_000_000))
            val (everyday, starters) = starterSet()
            moodDao.upsertMoods(DEFAULT_MOODS)
            moodDao.upsertGroups(listOf(everyday))
            moodDao.upsertActivities(starters)
            val mine = theirs[100].copy(moodUid = "mood-5", noteHtml = "Edited later on the phone.", updatedEpochMillis = theirs[100].updatedEpochMillis + 10)
            val stale = theirs[200].copy(moodUid = "mood-3", noteHtml = "An older copy.", updatedEpochMillis = theirs[200].updatedEpochMillis - 10)
            val only = MoodEntry("p3phone2kq7m", "2026-09-28", 1290, "mood-4", noteHtml = "Made here.", createdEpochMillis = 1_790_700_000_000, updatedEpochMillis = 1_790_700_000_000)
            moodDao.upsertEntries(listOf(mine, stale, only))

            mark = TimeSource.Monotonic.markNow()
            val result = checkNotNull(home.bringBack(copy)) { "the backup before Bring back failed" }
            val merged = mark.elapsedNow()
            val after = moodDao.lists()
            Log.i(TAG, "downloaded and read ${theirs.size} entries in $downloaded; backed up and merged in $merged: ${bringBackDone(result)}")

            assertEquals(theirs.size + 1, after.entries.size)
            assertEquals(theirs.size - 2, result.addedMoodEntries)
            assertEquals(1, result.updatedMoodEntries)
            val byUid = after.entries.associateBy { it.uid }
            assertEquals(mine, byUid.getValue(mine.uid))
            assertEquals(theirs[200], byUid.getValue(stale.uid))
            assertEquals(only, byUid.getValue(only.uid))
            val copyActivities = copy.mood.lists.activities.map { it.uid }
            assertEquals((starters.map { it.uid } + copyActivities).toSet(), after.activities.map { it.uid }.toSet())
            assertTrue(merged.inWholeMilliseconds < 3_000)

            // Again with the same copy: nothing changes.
            val again = checkNotNull(home.bringBack(copy))
            assertEquals(listOf(0, 0), listOf(again.addedMoodEntries, again.updatedMoodEntries))
            assertEquals(after.entries.toSet(), moodDao.lists().entries.toSet())

            // The merged phone backs up as v4 with every entry.
            mark = TimeSource.Monotonic.markNow()
            assertTrue(home.upload(manual = true) is UploadResult.Saved)
            Log.i(TAG, "uploaded ${after.entries.size} entries in ${mark.elapsedNow()}")
        } finally {
            settingsStore.replace(savedSettings)
            moodSettings.replace(savedPrefs)
            database.close()
        }
    }

    private companion object {
        const val TAG = "MoodBringBackCheck"
    }
}
