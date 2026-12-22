package org.myfastingapp.app

import android.content.Context
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.backup.MoodBackup
import io.abbasi.daybook.mood.backup.lists
import java.io.File
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.data.*
import org.myfastingapp.app.domain.UserSettings

@RunWith(AndroidJUnit4::class)
class RuneTransferDbTest {
    @Test fun copiesRoomAndDataStoreWithoutMutatingEither() = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        check(context.packageName.endsWith(".dev"))
        val db = Room.inMemoryDatabaseBuilder(context, MyFastingAppDatabase::class.java).build()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        val file = File(context.cacheDir, "transfer-${UUID.randomUUID()}.preferences_pb")
        val prefs = PreferenceDataStoreFactory.create(scope = scope, produceFile = { file })
        try {
            val codec = BackupCodec(platform = "android")
            val repo = FastRepository(
                db.fastSessionDao(), db.weightEntryDao(), SettingsStore(context), codec,
                moodSnapshot = { MoodBackup(lists = db.moodDao().lists()) },
            ) { block -> db.withTransaction { block() } }
            val now = 1_791_234_567_000L
            db.fastSessionDao().insert(FastSessionEntity(0, "16_8", "16:8", 57600L, now, null, now, now))
            db.weightEntryDao().insert(WeightEntryEntity(0, 79.5, now, now))
            db.moodDao().upsertMoods(DEFAULT_MOODS)
            db.moodDao().upsertEntries(listOf(MoodEntry(uid = "test", date = "2026-10-01", minuteOfDay = 123, moodUid = "mood-3")))
            val saved = prefs.edit {
                it[stringPreferencesKey("statement")] = """[{"date":"2026-10-01","name":"Example","dollars":"0.10"}]"""
                it[stringPreferencesKey("vault_folder")] = "content://private"
            }
            val original = Triple(repo.allSessionsSnapshot(), repo.allWeightsSnapshot(), db.moodDao().lists())
            val journal = db.snapshotForRune(repo, UserSettings())
            val transfer = encodeRuneTransfer(journal, emptyList(), prefs.data.first(), FeedState(), null)
            val payload = Json.parseToJsonElement(transfer).jsonObject
            val imported = codec.decode(payload.getValue("journal").toString())
            assertEquals(now, imported.sessions.single().startEpochMillis)
            assertNull(imported.sessions.single().endEpochMillis)
            assertEquals(79.5, imported.weights.single().weightKg, 0.0)
            assertEquals("test", imported.mood.lists.entries.single().uid)
            assertEquals("0.10", payload.getValue("statement").jsonArray.single().jsonObject.getValue("dollars").jsonPrimitive.content)
            assertFalse(transfer.contains("content://private"))
            assertEquals(saved, prefs.data.first())
            assertEquals(original, Triple(repo.allSessionsSnapshot(), repo.allWeightsSnapshot(), db.moodDao().lists()))
        } finally {
            scope.cancel()
            db.close()
        }
    }
}
