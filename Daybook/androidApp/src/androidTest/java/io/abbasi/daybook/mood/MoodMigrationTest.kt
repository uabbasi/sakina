package io.abbasi.daybook.mood

import androidx.room.testing.MigrationTestHelper
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.data.MyFastingAppDatabase

/** Schema 3 to 4 (MOOD_SPEC §4.2): the six mood tables are added, and every fast and weigh-in stays exactly as it was. */
@RunWith(AndroidJUnit4::class)
class MoodMigrationTest {
    private val name = "mood-migration-test.db"

    @get:Rule
    val helper = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), MyFastingAppDatabase::class.java)

    @Test
    fun fastsAndWeighInsSurviveAndTheMoodTablesAreEmpty() {
        helper.createDatabase(name, 3).use { db ->
            db.execSQL(
                "INSERT INTO fast_sessions (id, planId, planName, targetSeconds, startEpochMillis, endEpochMillis, createdEpochMillis, updatedEpochMillis) " +
                    "VALUES (1, '16_8', '16:8', 57600, 1790000000000, 1790057600000, 1790000000000, 1790057600000), " +
                    "(2, '18_6', '18:6', 64800, 1790100000000, NULL, 1790100000000, 1790100000000)",
            )
            db.execSQL("INSERT INTO weight_entries (id, weightKg, recordedEpochMillis, createdEpochMillis) VALUES (1, 78.2, 1790000000000, 1790000000000)")
        }

        // Validates every table, index and column against 4.json.
        helper.runMigrationsAndValidate(name, 4, true).use { db ->
            db.query("SELECT id, planId, endEpochMillis FROM fast_sessions ORDER BY id").use { c ->
                assertEquals(2, c.count)
                c.moveToFirst(); assertEquals("16_8", c.getString(1)); assertEquals(1790057600000, c.getLong(2))
                c.moveToNext(); assertEquals("18_6", c.getString(1)); assertEquals(true, c.isNull(2))
            }
            db.query("SELECT weightKg FROM weight_entries").use { c -> c.moveToFirst(); assertEquals(78.2, c.getDouble(0), 0.0) }
            for (table in listOf("moods", "activity_groups", "activities", "scales", "goals", "mood_entries")) {
                db.query("SELECT COUNT(*) FROM $table").use { c -> c.moveToFirst(); assertEquals(table, 0, c.getInt(0)) }
            }
            db.query("PRAGMA user_version").use { c -> c.moveToFirst(); assertEquals(4, c.getInt(0)) }
        }
    }
}
