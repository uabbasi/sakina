package org.myfastingapp.app.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.util.Log
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.myfastingapp.app.MyFastingAppApplication

/**
 * The Daybook widget: the running fast (or START) and, on the owner's installs with mood on, mood, drawn afresh at
 * whatever size the person gives it ([WidgetComposer], [widgetPlan]). The class name stays: renaming it would take
 * every placed widget off the home screen (SPEC §14.4).
 *
 * It redraws on every fast event, at each minute while a fast runs (so its timer never freezes between phase starts),
 * after every mood change and at midnight (MoodWidgetProvider's watcher). It never polls.
 */
class MyFastingAppWidgetProvider : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, appWidgetIds: IntArray) {
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                render(context)
            } finally {
                pending.finish()
            }
        }
    }

    /** The first one placed: with the notification card off, the per-minute reposts that keep its timer going start now. */
    override fun onEnabled(context: Context) {
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                val app = context.applicationContext as MyFastingAppApplication
                app.container.reminderScheduler.refreshLiveUpdate(app.container.repository.activeSession.first())
            } finally {
                pending.finish()
            }
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        when (intent.action) {
            ACTION_START_DEFAULT -> {
                val pending = goAsync()
                CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
                    try {
                        val app = context.applicationContext as MyFastingAppApplication
                        val repository = app.container.repository
                        val settings = app.container.settingsStore.settings.first()
                        if (repository.activeSession.first() == null) {
                            repository.startFast(settings.defaultPlan)
                        }
                        repository.repairActivePlanTarget()
                        val active = repository.activeSession.first()
                        app.container.reminderScheduler.schedule(active, settings)
                        redraw(context)
                    } finally {
                        pending.finish()
                    }
                }
            }
        }
    }

    companion object {
        const val ACTION_START_DEFAULT = "org.myfastingapp.app.widget.START_DEFAULT"
        private const val TAG = "DaybookWidget"

        /** START on the widget: starts a fast on the default plan if none runs. No moment: one tap, as on the notification. */
        internal fun startIntent(context: Context): PendingIntent {
            val intent = Intent(context, MyFastingAppWidgetProvider::class.java).setAction(ACTION_START_DEFAULT)
            return PendingIntent.getBroadcast(context, 1001, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }

        fun placed(context: Context): Boolean = AppWidgetManager.getInstance(context)
            .getAppWidgetIds(ComponentName(context, MyFastingAppWidgetProvider::class.java)).isNotEmpty()

        /**
         * Redraws from inside a receiver's `goAsync` work, so the draw finishes before the system may freeze the process: a
         * minute-by-minute timer that depends on a coroutine nobody waits for stops ticking once the app's been in the
         * background a while.
         */
        suspend fun redraw(context: Context) {
            if (!placed(context)) return
            try {
                render(context)
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                Log.w(TAG, "couldn't draw the Daybook widget", e)
            }
        }

        /** For callers with nothing to wait on (the app's own screens): draws in the background. */
        fun updateWidgets(context: Context) {
            if (!placed(context)) return
            CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
                try {
                    render(context)
                } catch (e: Exception) {
                    if (e is CancellationException) throw e
                    Log.w(TAG, "couldn't draw the Daybook widget", e)
                }
            }
        }

        /** Loads the fast and, where it's wanted, mood, and draws every placed Daybook widget. */
        suspend fun render(context: Context) {
            val manager = AppWidgetManager.getInstance(context)
            val ids = manager.getAppWidgetIds(ComponentName(context, MyFastingAppWidgetProvider::class.java))
            if (ids.isEmpty()) return
            manager.updateAppWidget(ids, WidgetComposer.build(context, loadWidgetData(context)))
        }

        private suspend fun loadWidgetData(context: Context): WidgetData {
            val app = context.applicationContext as MyFastingAppApplication
            app.container.repository.repairActivePlanTarget()
            val active = app.container.repository.activeSession.first()
            val settings = app.container.settingsStore.settings.first()
            val plan = settings.defaultPlan
            return WidgetData(
                fast = FastData(active, plan.name, plan.fastingMinutes, System.currentTimeMillis()),
                // Mood only where it's allowed and on; a login that isn't read yet counts as not allowed, so a family
                // phone never flashes it.
                mood = MoodWidgetProvider.loadMood(context, onlyIfAllowed = true),
            )
        }
    }
}
