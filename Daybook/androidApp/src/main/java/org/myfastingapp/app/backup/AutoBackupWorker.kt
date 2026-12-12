package org.myfastingapp.app.backup

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.flow.first
import org.myfastingapp.app.MyFastingAppApplication
import java.util.concurrent.TimeUnit

/**
 * Rewrites one user-picked document (e.g. a file in a Google Drive folder, chosen through the
 * system picker) with the JSON backup once a day. The target is whichever document the app holds
 * a persisted write grant for; export/import never persist grants, so there is at most one.
 */
class AutoBackupWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val uri = target(applicationContext) ?: return Result.success()
        // Never let a wiped device overwrite the last good backup with an empty one.
        val repository = (applicationContext as MyFastingAppApplication).container.repository
        if (repository.allSessionsSnapshot().isEmpty() && repository.allWeightsSnapshot().isEmpty()) return Result.success()
        return runCatching { write(applicationContext, uri) }
            .fold({ Result.success() }, { if (runAttemptCount < 3) Result.retry() else Result.failure() })
    }

    companion object {
        private const val WORK_NAME = "daily_backup"
        private const val FLAGS = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

        fun target(context: Context): Uri? =
            context.contentResolver.persistedUriPermissions.firstOrNull { it.isWritePermission }?.uri

        /** Keeps [uri] as the backup target, writes it now, and schedules the daily rewrite. */
        suspend fun enable(context: Context, uri: Uri) {
            disable(context)
            context.contentResolver.takePersistableUriPermission(uri, FLAGS)
            write(context, uri)
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(
                WORK_NAME,
                ExistingPeriodicWorkPolicy.UPDATE,
                PeriodicWorkRequestBuilder<AutoBackupWorker>(1, TimeUnit.DAYS).build(),
            )
        }

        fun disable(context: Context) {
            WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
            context.contentResolver.persistedUriPermissions.forEach {
                context.contentResolver.releasePersistableUriPermission(it.uri, FLAGS)
            }
        }

        private suspend fun write(context: Context, uri: Uri) {
            val container = (context.applicationContext as MyFastingAppApplication).container
            val json = container.repository.exportBackupJson(container.settingsStore.settings.first())
            // "wt" truncates local files; some cloud providers only accept "w", which replaces the whole file.
            val stream = runCatching { context.contentResolver.openOutputStream(uri, "wt") }.getOrNull()
                ?: context.contentResolver.openOutputStream(uri, "w")
                ?: error("Could not open backup document.")
            stream.bufferedWriter().use { it.write(json) }
        }
    }
}
