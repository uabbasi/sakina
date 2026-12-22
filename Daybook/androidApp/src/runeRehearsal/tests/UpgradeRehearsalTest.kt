package org.myfastingapp.app

import android.os.Build
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.backup.lists
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.data.*

/** Only compiled for the legacy APK's opt-in instrumentation runner. */
@RunWith(AndroidJUnit4::class)
class UpgradeRehearsalTest {
    @Test fun checkLegacyData() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<MyFastingAppApplication>()
        check(BuildConfig.DEBUG && app.packageName == "io.abbasi.daybook.dev")
        check(Build.HARDWARE.startsWith("ranchu") || Build.HARDWARE.startsWith("goldfish"))
        val stage = InstrumentationRegistry.getArguments().getString("rehearsal")
        val store = app.container
        val db = store.database
        val prefs = store.settingsStore
        val planner = SakinaPlanner(app)
        val sources = PhoneSources(app)
        val now = 1_791_234_567_000L
        val fast = FastSessionEntity(29, "16_8", "16:8", 57600L, now, null, now, now)
        val weight = WeightEntryEntity(31, 79.5, now, now)
        val mood = MoodEntry(uid = "rehearsal", date = "2026-10-01", minuteOfDay = 123, moodUid = "mood-3")
        val task = PhoneTask("2d4a8fd1-2cdd-4228-b317-4a49fdd88186", "Synthetic rehearsal task")
        val note = PhoneNote("content://private/source", "Example.md", "Synthetic rehearsal note")
        val row = LedgerRow("2026-10-01", "Synthetic materials", "-10.25", "Expense")
        val root = File(app.filesDir, "data/org.sakina.rune")
        if (stage == "seed") {
            check(!root.exists() && !store.homeBackup.configured)
            check(store.repository.allSessionsSnapshot().isEmpty() && store.repository.allWeightsSnapshot().isEmpty())
            check(db.moodDao().lists().entries.isEmpty() && planner.state.first().tasks.isEmpty())
            check(sources.notes.first().isEmpty() && sources.transactions.first().isEmpty())
            db.fastSessionDao().insert(fast)
            db.weightEntryDao().insert(weight)
            db.moodDao().upsertMoods(DEFAULT_MOODS)
            db.moodDao().upsertEntries(listOf(mood))
            prefs.setTargetWeightKg(74.25)
            planner.merge(listOf(task))
            sources.import(ReviewedFile(ImportKind.Markdown, note.title, note.source, markdown = note.body))
            sources.import(ReviewedFile(ImportKind.Transactions, "ledger.csv", "content://private/ledger", listOf(row)))
        } else {
            check(stage == "rollback")
            check(File(root, "workspace.json").isFile)
            check(!File(root, "pending-android-transfer.json").exists())
        }
        assertEquals(4, db.openHelper.readableDatabase.version)
        assertEquals(listOf(fast.toDomain()), store.repository.allSessionsSnapshot())
        assertEquals(listOf(weight.toDomain()), store.repository.allWeightsSnapshot())
        assertEquals(listOf(mood), db.moodDao().lists().entries)
        assertEquals(74.25, prefs.settings.first().targetWeightKg!!, 0.0)
        assertEquals(listOf(task), planner.state.first().tasks)
        assertEquals(listOf(note), sources.notes.first())
        assertEquals(listOf(row), sources.transactions.first())
    }
}
