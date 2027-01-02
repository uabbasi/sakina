package io.abbasi.sakina.rune

import android.app.Activity
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.Scope
import com.google.android.gms.tasks.Tasks
import java.lang.ref.WeakReference
import java.net.URL
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import javax.net.ssl.HttpsURLConnection
import org.json.JSONArray
import org.json.JSONObject

private const val SCOPE = "https://www.googleapis.com/auth/drive.file"
private const val WORK = "sakina_rune_drive_daily"
private fun Context.drivePrefs() = getSharedPreferences("rune_drive", Context.MODE_PRIVATE)

// Never store a bearer token, forward it to a redirect, or log provider errors.
private fun session(
    context: Context,
    active: () -> Boolean,
    post: DriveWrite = DriveWrite(),
    ask: ((PendingIntent) -> AuthorizationResult)? = null,
): DriveFiles {
    if (!active()) throw DriveRefusal("cancelled")
    val request = AuthorizationRequest.Builder().setRequestedScopes(listOf(Scope(SCOPE))).build()
    val auth = Tasks.await(Identity.getAuthorizationClient(context).authorize(request), 60, TimeUnit.SECONDS)
    val result = if (!auth.hasResolution()) auth else {
        if (!active() || ask == null) throw DriveRefusal("reconnect")
        ask(requireNotNull(auth.pendingIntent))
    }
    val token = result.accessToken?.takeIf { it.isNotBlank() } ?: throw DriveRefusal("reconnect")
    return DriveFiles { path, body, type ->
        if (!active()) throw DriveRefusal("cancelled")
        val endpoint = if (path.startsWith("upload/")) "upload/drive/v3/" + path.removePrefix("upload/")
            else "drive/v3/$path"
        val client = URL("https://www.googleapis.com/$endpoint").openConnection() as HttpsURLConnection
        try {
            client.instanceFollowRedirects = false
            client.useCaches = false
            client.connectTimeout = 20_000
            client.readTimeout = 30_000
            client.setRequestProperty("Authorization", "Bearer $token")
            if (body != null) {
                client.requestMethod = "POST"
                client.doOutput = true
                client.setFixedLengthStreamingMode(body.size)
                client.setRequestProperty("Content-Type", type)
                client.outputStream.use { post.write(it, body, active) }
            }
            when (client.responseCode) {
                in 200..299 -> client.inputStream.use {
                    it.readNBytes(DRIVE_LIMIT + 1).also { data ->
                        if (data.size > DRIVE_LIMIT) throw DriveRefusal("large")
                    }
                }
                401 -> throw DriveRefusal("reconnect")
                else -> throw DriveRefusal("network")
            }
        } finally { client.disconnect() }
    }
}

private class Ticket(val id: String) {
    @Volatile var result: String? = null
    @Volatile var consent: PendingIntent? = null
    val resolved = CompletableFuture<AuthorizationResult>()
}

@Suppress("DEPRECATION")
class DriveConsentActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val sender = DriveHost.sender(intent.getStringExtra("ticket"))
        if (sender == null) finish()
        else if (savedInstanceState == null) {
            try {
                startIntentSenderForResult(sender.intentSender, 1, null, 0, 0, 0)
            } catch (_: Exception) {
                DriveHost.resolve(intent.getStringExtra("ticket"), null)
                finish()
            }
        }
    }
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        val result = if (resultCode == RESULT_OK) runCatching {
            Identity.getAuthorizationClient(this).getAuthorizationResultFromIntent(data)
        }.getOrNull() else null
        DriveHost.resolve(intent.getStringExtra("ticket"), result)
        finish()
    }
}

internal object DriveHost {
    private val executor = Executors.newSingleThreadExecutor()
    @Volatile private var current: Ticket? = null

    fun sender(id: String?): PendingIntent? = current?.takeIf { it.id == id }?.consent
    fun resolve(id: String?, result: AuthorizationResult?) {
        val job = current?.takeIf { it.id == id } ?: return
        if (result == null) job.resolved.cancel(false) else job.resolved.complete(result)
    }

    @Synchronized fun start(activity: Activity?, id: String, request: String, bytes: ByteArray?): Boolean {
        if (current != null || activity == null) return false
        val context = activity.applicationContext
        val activityRef = WeakReference(activity)
        val ticket = Ticket(id)
        current = ticket
        executor.execute {
            val reply = try {
                run(context, activityRef, ticket, JSONObject(request), bytes)
            } catch (e: DriveRefusal) {
                JSONObject().put("error", e.reason)
            } catch (_: Exception) {
                JSONObject().put("error", "unavailable")
            }
            val prefs = context.drivePrefs()
            ticket.result = reply.put("grant", prefs.getString("grant", ""))
                .put("label", prefs.getString("label", ""))
                .put("daily", prefs.contains("daily"))
                .put("last", prefs.getLong("last", 0))
                .put("issue", prefs.getBoolean("issue", false)).toString()
        }
        return true
    }

    @Synchronized fun poll(id: String): String? {
        val ticket = current?.takeIf { it.id == id } ?: return """{"error":"cancelled"}"""
        val result = ticket.result ?: return null
        current = null
        return result
    }

    @Synchronized fun cancel(id: String) {
        val ticket = current?.takeIf { it.id == id } ?: return
        current = null
        ticket.resolved.cancel(false)
    }

    private fun run(
        context: Context,
        activityRef: WeakReference<Activity>,
        ticket: Ticket,
        command: JSONObject,
        bytes: ByteArray?,
    ): JSONObject {
        val prefs = context.drivePrefs()
        val reply = JSONObject()
        val op = command.getString("op")
        val grant = command.getString("grant")
        fun valid() = current === ticket && grant == prefs.getString("grant", "")
        if (op == "state") return reply
        if (!valid()) throw DriveRefusal("changed")
        if (op == "connect") {
            check(grant.isEmpty())
            val account = session(context, ::valid) { pending ->
                ticket.consent = pending
                val activity = activityRef.get()
                if (activity != null) {
                    activity.runOnUiThread {
                        if (valid() && !activity.isFinishing && !activity.isDestroyed) {
                            try {
                                activity.startActivity(Intent(activity, DriveConsentActivity::class.java)
                                    .putExtra("ticket", ticket.id))
                            } catch (_: Exception) { ticket.resolved.cancel(false) }
                        } else ticket.resolved.cancel(false)
                    }
                } else {
                    ticket.resolved.cancel(false)
                }
                ticket.resolved.get(180, TimeUnit.SECONDS)
            }.account()
            synchronized(this) {
                check(valid())
                check(prefs.edit().clear().putString("grant", UUID.randomUUID().toString())
                    .putString("account", account.id).putString("label", account.label).commit())
            }
            return reply
        }
        check(grant.isNotEmpty())
        if (op == "disconnect" || op == "stop") {
            val scheduled = prefs.contains("daily")
            synchronized(this) {
                check(valid())
                val edit = prefs.edit()
                if (op == "disconnect") edit.clear() else edit.remove("daily").remove("issue")
                check(edit.commit())
            }
            if (scheduled) WorkManager.getInstance(context).cancelUniqueWork(WORK)
            return reply
        }
        val api = session(context, ::valid)
        api.requireAccount(requireNotNull(prefs.getString("account", null)))
        when (op) {
            "list" -> reply.put("copies", JSONArray().apply { api.copies().forEach { put(it.json()) } })
            "download" -> reply.put("journal", api.download(command.getString("id"), command.getString("version")))
            "send", "daily" -> {
                send(context, api, requireNotNull(bytes), ::valid)
                if (op == "daily") schedule(context, ::valid)
            }
            else -> error("Unknown Drive operation")
        }
        return reply
    }

    internal fun send(context: Context, api: DriveFiles, bytes: ByteArray, active: () -> Boolean) {
        val at = JSONObject(bytes.decodeToString()).getLong("exportedAtEpochMillis")
        api.upload(bytes, System.currentTimeMillis()) {
            active() && bytes.contentEquals(DaybookBridge.driveCopy(context.timerRoot().path, at))
        }
        synchronized(this) {
            check(active())
            check(context.drivePrefs().edit().putLong("last", System.currentTimeMillis()).remove("issue").commit())
        }
    }

    private fun schedule(context: Context, active: () -> Boolean) {
        val daily = UUID.randomUUID().toString()
        val work = PeriodicWorkRequestBuilder<RuneDriveWorker>(1, TimeUnit.DAYS)
            .setInitialDelay(1, TimeUnit.DAYS)
            .setInputData(workDataOf("daily" to daily))
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        check(active())
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(WORK,
            ExistingPeriodicWorkPolicy.CANCEL_AND_REENQUEUE, work).result.get(20, TimeUnit.SECONDS)
        synchronized(this) {
            check(active())
            check(context.drivePrefs().edit().putString("daily", daily).commit())
        }
    }
}

class RuneDriveWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
    override fun doWork(): Result {
        val context = applicationContext
        val prefs = context.drivePrefs()
        val id = inputData.getString("daily") ?: return Result.failure()
        fun active() = !isStopped && id == prefs.getString("daily", null)
        if (!active()) return Result.success()
        val post = DriveWrite()
        return try {
            val bytes = DaybookBridge.driveCopy(context.timerRoot().path, System.currentTimeMillis())
                ?: throw DriveRefusal("empty")
            val api = session(context, ::active, post)
            api.requireAccount(requireNotNull(prefs.getString("account", null)))
            DriveHost.send(context, api, bytes, ::active)
            Result.success()
        } catch (_: Exception) {
            synchronized(DriveHost) { if (active()) prefs.edit().putBoolean("issue", true).apply() }
            if (active() && post.canRetry && runAttemptCount < 3) Result.retry() else Result.success()
        }
    }
}
