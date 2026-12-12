package org.myfastingapp.app.backup

import android.content.Context
import android.content.Intent
import android.content.IntentSender

/** Remote backup to a cloud account: Google Drive until the home-server backup replaces it (see [cloudBackup]). */
interface CloudBackup {
    /** Where backups go, shown in Settings, e.g. "Google Drive › Daybook". */
    val destination: String

    fun isConnected(context: Context): Boolean

    /** Epoch millis of the last successful upload, or null. */
    fun lastBackupMillis(context: Context): Long?

    /** Starts connecting: either done already, or Google's consent sheet must be shown. */
    suspend fun connect(context: Context): CloudConnect

    /** Finishes [connect] with the consent sheet's result; true when access was granted. */
    suspend fun finishConnect(context: Context, data: Intent?): Boolean

    suspend fun backupNow(context: Context): Result<Unit>

    fun disconnect(context: Context)
}

sealed interface CloudConnect {
    data object Connected : CloudConnect
    class NeedsConsent(val intentSender: IntentSender) : CloudConnect
}
