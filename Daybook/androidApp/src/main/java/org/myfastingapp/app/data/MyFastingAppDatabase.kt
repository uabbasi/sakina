package org.myfastingapp.app.data

import androidx.room.AutoMigration
import androidx.room.Database
import androidx.room.RoomDatabase
import androidx.room.TypeConverters
import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodConverters
import io.abbasi.daybook.mood.MoodDao
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.Scale

@Database(
    entities = [
        FastSessionEntity::class, WeightEntryEntity::class,
        // v4 (MOOD_SPEC §4.2): new tables only, from shared. The container makes the dated copy before Room opens it.
        Mood::class, ActivityGroup::class, Activity::class, Scale::class, Goal::class, MoodEntry::class,
    ],
    version = 4,
    autoMigrations = [AutoMigration(from = 3, to = 4)],
    exportSchema = true,
)
@TypeConverters(MoodConverters::class)
abstract class MyFastingAppDatabase : RoomDatabase() {
    abstract fun fastSessionDao(): FastSessionDao
    abstract fun weightEntryDao(): WeightEntryDao
    abstract fun moodDao(): MoodDao
}
