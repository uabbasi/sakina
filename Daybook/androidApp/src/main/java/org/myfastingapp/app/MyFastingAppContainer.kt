package org.myfastingapp.app

import android.content.Context
import android.os.Build
import androidx.room.Room
import androidx.room.withTransaction
import io.abbasi.daybook.copyBeforeV4
import io.abbasi.daybook.localDate
import io.abbasi.daybook.mood.MoodRepository
import io.abbasi.daybook.mood.MoodSettings
import io.abbasi.daybook.mood.backup.MoodBackup
import io.abbasi.daybook.mood.backup.lists
import kotlinx.coroutines.flow.first
import kotlinx.datetime.TimeZone
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.backup.HomeBackup
import org.myfastingapp.app.data.FastRepository
import org.myfastingapp.app.data.MyFastingAppDatabase
import org.myfastingapp.app.data.SettingsStore
import org.myfastingapp.app.data.myFastingAppSettings
import org.myfastingapp.app.notify.FastReminderScheduler

class MyFastingAppContainer(context: Context) {
    private val appContext = context.applicationContext

    // Schema v4 opens only after the dated copy of myfastingapp.db and its -wal and -shm (MOOD_SPEC §4.2). If the copy
    // fails, the app stops here rather than migrate without it.
    init {
        copyBeforeV4(appContext.getDatabasePath("myfastingapp.db"), localDate(System.currentTimeMillis(), TimeZone.currentSystemDefault()))
    }

    val database: MyFastingAppDatabase = Room.databaseBuilder(
        appContext,
        MyFastingAppDatabase::class.java,
        "myfastingapp.db",
    )
        .build()

    val settingsStore = SettingsStore(appContext)
    val backupCodec = BackupCodec(
        platform = "android",
        device = Build.MODEL,
        appVersion = appContext.packageManager.getPackageInfo(appContext.packageName, 0).let { "${it.versionName} (${it.longVersionCode})" },
    )
    val repository = FastRepository(
        database.fastSessionDao(), database.weightEntryDao(), settingsStore, backupCodec,
        moodSnapshot = { MoodBackup(database.moodDao().lists(), moodSettings.prefs.first()) },
    ) { block ->
        database.withTransaction { block() }
    }
    val moodSettings = MoodSettings(appContext.myFastingAppSettings)
    val moodRepository = MoodRepository(database.moodDao(), { block -> database.withTransaction { block() } })
    val reminderScheduler = FastReminderScheduler(appContext)
    val homeBackup = HomeBackup(appContext, repository, settingsStore, backupCodec, moodRepository, database.moodDao(), moodSettings)
}
