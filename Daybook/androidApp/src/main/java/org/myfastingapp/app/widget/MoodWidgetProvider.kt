package org.myfastingapp.app.widget

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.util.Log
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodRepository
import org.myfastingapp.app.BuildConfig
import io.abbasi.daybook.mood.moodAllowed
import io.abbasi.daybook.mood.ui.MoodSheet
import io.abbasi.daybook.mood.ui.moodFaceBitmap
import java.time.LocalDate
import java.time.ZoneId
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.launch
import org.myfastingapp.app.MainActivity
import org.myfastingapp.app.MyFastingAppApplication

/**
 * "How's your day" (MOOD_SPEC §3.11): the five faces, or, once today has an entry, its face, "good · 9:41 PM" and
 * Add another. A face opens the entry sheet at step 2 with that mood, over the MOOD tab. It redraws after every change
 * to the entries or the moods (a Room invalidation, never a poll) and at midnight, by a non-waking inexact alarm. It
 * never shows notes or activities.
 *
 * Owner-only (decision 4): the manifest ships it disabled and [watch] turns it on only on the owner's installs, so a
 * family phone's widget picker never lists it. It's turned off again only for a known family login, never because
 * mood was switched off or the login isn't read yet: turning it off takes a placed widget off the home screen. With
 * mood off it shows one quiet line and takes no taps.
 */
class MoodWidgetProvider : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, appWidgetIds: IntArray) = renderAsync(context)

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        when (intent.action) {
            ACTION_NEW_DAY, Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED -> renderAsync(context)
        }
    }

    private fun renderAsync(context: Context) {
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                render(context)
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                Log.w(TAG, "couldn't draw the mood widget", e)
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        private const val TAG = "MoodWidget"
        private const val ACTION_NEW_DAY = "io.abbasi.daybook.mood.widget.NEW_DAY"
        private const val EXTRA_TAP = "io.abbasi.daybook.mood.widget.TAP"

        /** What a tap asks for: 1–5 a face at step 2, [TAP_ADD] step 1, [TAP_TODAY] today's entries. */
        internal const val TAP_ADD = 0
        internal const val TAP_TODAY = 6
        private const val FACE_DP = 36

        /** The app process's watcher, started once from Application.onCreate. */
        fun watch(app: MyFastingAppApplication, scope: CoroutineScope) {
            val container = app.container
            val isDev = app.packageName.endsWith(".dev")
            scope.launch {
                container.homeBackup.state.map { it.login }.distinctUntilChanged().collect { login ->
                    when {
                        moodAllowed(login, isDev, BuildConfig.DAYBOOK_OWNER_LOGIN) -> setListed(app, true)
                        login != null -> setListed(app, false) // a family login
                    }
                }
            }
            // Only changes: drawing at every process start would compete with the app's first frame.
            scope.launch {
                merge(
                    container.database.invalidationTracker.createFlow("mood_entries", "moods", emitInitialState = false),
                    container.moodSettings.prefs.map { it.palette to it.enabled }.distinctUntilChanged().drop(1),
                ).collect {
                    // A failed draw must not end the watcher or crash the app: the next change draws again.
                    try {
                        render(app)
                    } catch (e: Exception) {
                        if (e is CancellationException) throw e
                        Log.w(TAG, "couldn't draw the mood widget", e)
                    }
                }
            }
        }

        /** In the widget picker or not. Turning it off takes placed ones off the home screen too. */
        private fun setListed(context: Context, listed: Boolean) {
            val component = ComponentName(context, MoodWidgetProvider::class.java)
            val state = if (listed) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DEFAULT
            if (context.packageManager.getComponentEnabledSetting(component) != state) {
                context.packageManager.setComponentEnabledSetting(component, state, PackageManager.DONT_KILL_APP)
            }
        }

        /**
         * Draws what's placed: the mood widget and the Daybook widget, which shows mood too. The midnight alarm turns a
         * logged day back to the faces and runs while either is on the home screen.
         */
        suspend fun render(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val moodIds = manager.getAppWidgetIds(ComponentName(context, MoodWidgetProvider::class.java))
            val alarms = context.getSystemService(AlarmManager::class.java)
            val daybookPlaced = MyFastingAppWidgetProvider.placed(context)
            if (moodIds.isEmpty() && !daybookPlaced) {
                alarms.cancel(newDayIntent(context))
                return
            }
            if (daybookPlaced) MyFastingAppWidgetProvider.render(context)
            if (moodIds.isNotEmpty()) {
                // Mood switched off: the mood widget stays and says so, since unlisting it would take it off the home screen.
                val mood = loadMood(context, onlyIfAllowed = false)
                manager.updateAppWidget(moodIds, WidgetComposer.build(context, WidgetData(fast = null, mood = mood, moodOff = mood == null)))
            }
            // Midnight turns it back to the faces. RTC doesn't wake the phone; the window keeps it within 10 minutes.
            val midnight = LocalDate.now().plusDays(1).atStartOfDay(ZoneId.systemDefault()).toInstant().toEpochMilli()
            alarms.setWindow(AlarmManager.RTC, midnight, 10 * 60_000L, newDayIntent(context))
        }

        /**
         * Mood as the widgets draw it: today's latest entry's mood and time (only those are read), the moods, and the
         * five faces drawn once, so every size's view shares the same bitmaps. Null with mood switched off, or, with
         * [onlyIfAllowed], where mood isn't allowed (family phones, and a login that isn't read yet).
         */
        internal suspend fun loadMood(context: Context, onlyIfAllowed: Boolean): MoodData? {
            val app = context.applicationContext as MyFastingAppApplication
            val container = app.container
            val prefs = container.moodSettings.prefs.first()
            if (!prefs.enabled) return null
            if (onlyIfAllowed && !moodAllowed(container.homeBackup.state.first().login, app.packageName.endsWith(".dev"), BuildConfig.DAYBOOK_OWNER_LOGIN)) return null
            val moods = container.database.moodDao().allMoods()
            // Today's latest entry, in the order MoodDao.entries() lists them; only its mood and time are read.
            val latest = container.database.query(
                "SELECT moodUid, minuteOfDay FROM mood_entries WHERE date = ? ORDER BY minuteOfDay DESC, createdEpochMillis DESC, uid DESC LIMIT 1",
                arrayOf(LocalDate.now().toString()),
            ).use { if (it.moveToFirst()) it.getString(0) to it.getInt(1) else null }
            val logged = latest?.let { (uid, minute) -> moods.firstOrNull { it.uid == uid }?.let { it to minute } }
            val px = (FACE_DP * context.resources.displayMetrics.density).roundToInt()
            return MoodData(moods, logged, (1..5).associateWith { moodFaceBitmap(it, prefs.palette, px) })
        }

        /** The widget tap in [intent], if it's a fresh one (not the app reopened from Recents). */
        fun tapOf(intent: Intent?): Int? {
            if (intent == null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return null
            return intent.getIntExtra(EXTRA_TAP, -1).takeIf { it in TAP_ADD..TAP_TODAY }
        }

        /** The sheet a tap opens. A new entry lands where the MOOD tab's faces save, by the 3:00 AM rule. */
        suspend fun sheetFor(tap: Int, repository: MoodRepository): MoodSheet {
            val slot = repository.newEntrySlot()
            return when (tap) {
                TAP_TODAY -> MoodSheet.Day(repository.now().date)
                TAP_ADD -> MoodSheet.New(slot.date, slot.minuteOfDay)
                else -> MoodSheet.New(slot.date, slot.minuteOfDay, level = tap)
            }
        }

        /** Brings the running app forward (onNewIntent) rather than stacking a second one. */
        internal fun openApp(context: Context, tap: Int): PendingIntent {
            val intent = Intent(context, MainActivity::class.java)
                .putExtra(EXTRA_TAP, tap)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            return PendingIntent.getActivity(context, 2000 + tap, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }

        private fun newDayIntent(context: Context): PendingIntent = PendingIntent.getBroadcast(
            context,
            2100,
            Intent(context, MoodWidgetProvider::class.java).setAction(ACTION_NEW_DAY),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }
}
