package io.abbasi.sakina.rune

import android.Manifest
import android.app.Activity
import android.app.Application
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Bundle
import android.os.FileObserver
import android.provider.Settings
import dev.rune.RuneActivity
import java.io.File
import java.lang.ref.WeakReference
import java.time.DayOfWeek
import java.time.LocalDate
import org.json.JSONObject

internal object DaybookBridge {
    init { System.loadLibrary("sakina_app") }
    @JvmStatic external fun bind()
    @JvmStatic external fun snapshot(root: String, start: Boolean, today: String, now: Long): String?

    @Volatile var foreground = WeakReference<Activity>(null)

    @JvmStatic external fun driveCopy(root: String, now: Long): ByteArray?
    @JvmStatic fun driveStart(id: String, request: String, bytes: ByteArray?) =
        DriveHost.start(foreground.get(), id, request, bytes)
    @JvmStatic fun drivePoll(id: String) = DriveHost.poll(id)
    @JvmStatic fun driveCancel(id: String) = DriveHost.cancel(id)

    @JvmStatic fun folderCommand(action: Int) = PhoneTree.command(action, foreground.get())
    @JvmStatic fun readFolder(grant: Long) = PhoneTree.read(grant)

    @JvmStatic fun nanoStart(prompt: String) = NanoRequests.start(prompt)
    @JvmStatic fun nanoPoll(id: Long): String? = NanoRequests.poll(id)
    @JvmStatic fun nanoFinish(id: Long) = NanoRequests.finish(id)

    @JvmStatic fun requestCalendar() = CalendarPermissionActivity.request(foreground.get())
    @JvmStatic fun calendarStatus() = CalendarPermissionActivity.status(foreground.get())
    @JvmStatic fun readCalendar(): String? {
        val context = foreground.get()?.applicationContext ?: return null
        return readDay(deviceQuery(context), { calendarStatus() == 1 })
    }

    @JvmStatic fun requestNotifications() {
        val activity = foreground.get() ?: return
        activity.runOnUiThread {
            if (activity.isDestroyed || activity.isFinishing) return@runOnUiThread
            val prefs = activity.getSharedPreferences("timer", Context.MODE_PRIVATE)
            val enabled = activity.getSystemService(NotificationManager::class.java).areNotificationsEnabled()
            if (enabled || (prefs.getBoolean("asked", false) &&
                    !activity.shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS))) {
                activity.startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName))
            } else {
                prefs.edit().putBoolean("asked", true).apply()
                activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 3510)
            }
        }
    }

    fun read(context: Context, start: Boolean, now: Long): Snapshot? {
        val raw = snapshot(context.timerRoot().path, start, LocalDate.now().toString(), now) ?: return null
        val json = JSONObject(raw)
        val days = json.getJSONArray("days")
        val mood = json.optJSONObject("mood")
        return Snapshot(
            plan = json.getString("plan"),
            active = json.optJSONObject("active")?.let {
                Fast(it.getLong("start"), it.getLong("seconds"), it.getString("phase"))
            },
            minute = json.getInt("minute"),
            days = (0 until days.length()).map { DayOfWeek.valueOf(days.getString(it)) }.toSet(),
            scheduled = json.getBoolean("scheduled"),
            lastMeal = json.getBoolean("lastMeal"),
            begin = json.getBoolean("begin"),
            goal = json.getBoolean("goal"),
            skip = if (json.isNull("skip")) null else LocalDate.parse(json.getString("skip")),
            moodEnabled = json.getBoolean("moodEnabled"),
            moodLevel = mood?.getInt("level"),
            moodMinute = mood?.getInt("minute"),
        )
    }
}

// Matches rune::dirs::AppDirs::new("org.sakina.rune").data() on Android.
internal fun Context.timerRoot() = File(filesDir, "data/org.sakina.rune")

class DaybookApplication : Application(), Application.ActivityLifecycleCallbacks {
    private lateinit var watcher: FileObserver

    override fun onCreate() {
        super.onCreate()
        PhoneTree.app = this
        val root = timerRoot()
        root.mkdirs()
        watcher = object : FileObserver(root, FileObserver.MOVED_TO or FileObserver.DELETE or FileObserver.CLOSE_WRITE) {
            override fun onEvent(event: Int, path: String?) {
                if (path == "workspace.json") TimerController.submit(this@DaybookApplication)
            }
        }
        watcher.startWatching()
        registerActivityLifecycleCallbacks(this)
        // Reuse the current activity so an open draft stays on screen.
        runCatching {
            val shortcuts = getSystemService(ShortcutManager::class.java) ?: return
            if (shortcuts.dynamicShortcuts.none { it.id == "new-note" }) {
                val intent = Intent(this, RuneActivity::class.java)
                    .setAction(Intent.ACTION_VIEW)
                    .setData(Uri.parse("sakina-rune://new-note"))
                    .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
                val shortcut = ShortcutInfo.Builder(this, "new-note")
                    .setShortLabel("New note")
                    .setIcon(Icon.createWithResource(this, R.mipmap.sakina))
                    .setIntent(intent).build()
                shortcuts.addDynamicShortcuts(listOf(shortcut))
            }
        }
    }

    override fun onActivityResumed(activity: Activity) {
        if (activity !is RuneActivity) return
        DaybookBridge.bind()
        DaybookBridge.foreground = WeakReference(activity)
        TimerController.submit(this, Intent(OPEN))
    }
    override fun onActivityPaused(activity: Activity) {
        if (DaybookBridge.foreground.get() === activity) DaybookBridge.foreground.clear()
    }
    override fun onActivityStarted(activity: Activity) {}
    override fun onActivityStopped(activity: Activity) {}
    override fun onActivityDestroyed(activity: Activity) {}
    override fun onActivityCreated(activity: Activity, state: Bundle?) {}
    override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
}
