package org.myfastingapp.app.backup

import android.content.Context
import android.content.Intent
import android.util.Log
import org.myfastingapp.app.domain.UserStateError
import org.myfastingapp.app.domain.userCheck
import androidx.core.content.edit
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.Scope
import com.google.android.gms.tasks.Tasks
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.myfastingapp.app.MyFastingAppApplication
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.concurrent.TimeUnit

/**
 * Backs up to a visible "Daybook" folder in the user's Google Drive, with the drive.file scope so the
 * app can only see files it created. Sign-in is Google's native account sheet (Play Services
 * AuthorizationClient), matched to the Android OAuth client in the Daybook Cloud project by package
 * name and signing SHA-1. Once granted, fresh access tokens come back silently, so the daily upload
 * needs no stored secret.
 */
internal object DriveBackup : CloudBackup {
    override val destination = "Google Drive › $FOLDER_NAME"

    override fun isConnected(context: Context) = prefs(context).getBoolean(KEY_CONNECTED, false)

    override fun lastBackupMillis(context: Context) =
        prefs(context).getLong(KEY_LAST_BACKUP, 0L).takeIf { it > 0L }

    override suspend fun connect(context: Context): CloudConnect {
        val result = authorize(context)
        val pending = result.pendingIntent
        if (result.hasResolution() && pending != null) return CloudConnect.NeedsConsent(pending.intentSender)
        onConnected(context)
        return CloudConnect.Connected
    }

    override suspend fun finishConnect(context: Context, data: Intent?): Boolean {
        val granted = runCatching {
            Identity.getAuthorizationClient(context).getAuthorizationResultFromIntent(data).accessToken != null
        }.getOrElse { throw UserStateError("Google sign-in didn't finish. Try again.") }
        if (granted) onConnected(context)
        return granted
    }

    override suspend fun backupNow(context: Context): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val auth = authorize(context)
            val token = auth.accessToken
            userCheck(!auth.hasResolution() && token != null) { "Google Drive needs you to reconnect in Settings." }
            upload(context, token)
            prefs(context).edit { putLong(KEY_LAST_BACKUP, System.currentTimeMillis()) }
        }
    }

    override fun disconnect(context: Context) {
        WorkManager.getInstance(context).cancelUniqueWork(WORK_NAME)
        prefs(context).edit { clear() }
    }

    private suspend fun onConnected(context: Context) {
        prefs(context).edit { putBoolean(KEY_CONNECTED, true) }
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(
            WORK_NAME,
            ExistingPeriodicWorkPolicy.UPDATE,
            PeriodicWorkRequestBuilder<DriveBackupWorker>(1, TimeUnit.DAYS)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .build(),
        )
        backupNow(context).getOrThrow()
    }

    /** A fresh access token (silently, once granted) or a consent sheet to show. */
    private suspend fun authorize(context: Context): AuthorizationResult = withContext(Dispatchers.IO) {
        val request = AuthorizationRequest.Builder()
            .setRequestedScopes(listOf(Scope(DRIVE_FILE_SCOPE)))
            .build()
        try {
            Tasks.await(Identity.getAuthorizationClient(context).authorize(request), 60, TimeUnit.SECONDS)
        } catch (e: java.util.concurrent.ExecutionException) {
            // Status 10 (DEVELOPER_ERROR) means the Android OAuth client is missing or its SHA-1 doesn't match.
            val cause = e.cause
            // The setup detail stays in the log: it's for the person who built this, not for someone using it.
            Log.w("DriveBackup", "Google authorization failed" + if (cause is ApiException) " (status ${cause.statusCode}, 10 means the OAuth client is missing or its SHA-1 doesn't match)" else "", cause ?: e)
            throw UserStateError("Couldn't connect to Google Drive. Try again later.")
        }
    }

    private suspend fun upload(context: Context, token: String) {
        val container = (context.applicationContext as MyFastingAppApplication).container
        // Never replace the last good backup with an empty one, e.g. after clearing data on a new phone.
        if (container.repository.allSessionsSnapshot().isEmpty() && container.repository.allWeightsSnapshot().isEmpty()) return
        val json = container.repository.exportBackupJson(container.settingsStore.settings.first())
        val fileId = prefs(context).getString(KEY_FILE_ID, null)?.takeIf { exists(token, it) }
            ?: createFile(token, ensureFolder(token)).also { id -> prefs(context).edit { putString(KEY_FILE_ID, id) } }
        request(token, "PATCH", "$UPLOAD_API/files/$fileId?uploadType=media", json, "application/json")
    }

    private fun ensureFolder(token: String): String {
        val query = URLEncoder.encode("name='$FOLDER_NAME' and mimeType='$FOLDER_MIME' and trashed=false", "UTF-8")
        val found = request(token, "GET", "$API/files?q=$query&spaces=drive&fields=files(id)")
            .jsonObject["files"]?.jsonArray?.firstOrNull()?.jsonObject?.get("id")?.jsonPrimitive?.content
        return found ?: request(token, "POST", "$API/files?fields=id", """{"name":"$FOLDER_NAME","mimeType":"$FOLDER_MIME"}""")
            .jsonObject.getValue("id").jsonPrimitive.content
    }

    private fun createFile(token: String, folderId: String): String =
        request(token, "POST", "$API/files?fields=id", """{"name":"$FILE_NAME","mimeType":"application/json","parents":["$folderId"]}""")
            .jsonObject.getValue("id").jsonPrimitive.content

    private fun exists(token: String, fileId: String): Boolean = runCatching {
        request(token, "GET", "$API/files/$fileId?fields=trashed").jsonObject["trashed"]?.jsonPrimitive?.content != "true"
    }.getOrDefault(false)

    private fun request(token: String, method: String, url: String, body: String? = null, contentType: String = "application/json; charset=UTF-8") =
        (URL(url).openConnection() as HttpURLConnection).run {
            // HttpURLConnection has no PATCH; Google APIs accept the override header on POST.
            requestMethod = if (method == "PATCH") "POST" else method
            if (method == "PATCH") setRequestProperty("X-HTTP-Method-Override", "PATCH")
            setRequestProperty("Authorization", "Bearer $token")
            connectTimeout = 20_000
            readTimeout = 30_000
            if (body != null) {
                doOutput = true
                setRequestProperty("Content-Type", contentType)
                outputStream.use { it.write(body.toByteArray()) }
            }
            try {
                if (responseCode !in 200..299) {
                    val detail = errorStream?.bufferedReader()?.use { it.readText() }.orEmpty().take(300)
                    Log.w("DriveBackup", "Google Drive error $responseCode: $detail")
                    throw UserStateError("Google Drive didn't take the backup. Try again later.")
                }
                val text = inputStream.bufferedReader().use { it.readText() }
                if (text.isBlank()) JsonObject(emptyMap()) else Json.parseToJsonElement(text)
            } finally {
                disconnect()
            }
        }

    private fun prefs(context: Context) = context.getSharedPreferences("drive_backup", Context.MODE_PRIVATE)

    private const val DRIVE_FILE_SCOPE = "https://www.googleapis.com/auth/drive.file"
    private const val API = "https://www.googleapis.com/drive/v3"
    private const val UPLOAD_API = "https://www.googleapis.com/upload/drive/v3"
    private const val FOLDER_NAME = "Daybook"
    private const val FOLDER_MIME = "application/vnd.google-apps.folder"
    private const val FILE_NAME = "daybook-backup.json"
    private const val WORK_NAME = "drive_backup"
    private const val KEY_CONNECTED = "connected"
    private const val KEY_FILE_ID = "file_id"
    private const val KEY_LAST_BACKUP = "last_backup"
}

class DriveBackupWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result =
        DriveBackup.backupNow(applicationContext).fold(
            { Result.success() },
            { if (runAttemptCount < 3) Result.retry() else Result.failure() },
        )
}
