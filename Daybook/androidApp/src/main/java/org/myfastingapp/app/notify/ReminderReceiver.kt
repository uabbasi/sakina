package org.myfastingapp.app.notify

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.widget.MyFastingAppWidgetProvider
import java.time.LocalDate
import java.time.ZoneId

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val nudge = NudgeKind.entries.firstOrNull { it.action == intent.action }
        if (nudge == null && intent.action !in OTHER_ACTIONS) return
        val pending = goAsync()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            try {
                val app = context.applicationContext as MyFastingAppApplication
                val repository = app.container.repository
                val settingsStore = app.container.settingsStore
                val settings = settingsStore.settings.first()

                when {
                    nudge != null -> {
                        // Post only if it's still due: planning again from just before it fired must give this same nudge,
                        // so a fast that has started, a switch turned off, a moved start time or Not tonight all drop it.
                        val firedAt = intent.getLongExtra(EXTRA_AT, -1L)
                        val active = repository.activeSession.first()
                        val due = planNudges(firedAt - 1, ZoneId.systemDefault(), settings.schedule, active, settings.skipStartNudgesOn)
                            .firstOrNull { it.kind == nudge && it.atEpochMillis == firedAt }
                            // Held back by Doze past the start time, "starts at 8:00 PM" would already be wrong.
                            ?.takeUnless { it.kind == NudgeKind.LAST_MEAL && System.currentTimeMillis() >= firedAt + LAST_MEAL_LEAD_MILLIS }
                        if (due != null) {
                            // One evening nudge per evening, even if the schedule is edited after this.
                            if (due.kind == NudgeKind.BEGIN) settingsStore.setSkipStartNudgesOn(requireNotNull(due.forDate))
                            FastNotificationController(context).showNudge(due, active, settings.defaultPlan)
                        }
                    }
                    intent.action == ACTION_NOTIFICATION_START -> {
                        if (repository.activeSession.first() == null) repository.startFast(settings.defaultPlan)
                    }
                    intent.action == ACTION_CARD_DISMISSED -> {
                        app.container.reminderScheduler.cardDismissed(intent.getLongExtra(EXTRA_FAST_ID, -1L))
                    }
                    intent.action == ACTION_NOT_TONIGHT -> {
                        // The date comes from the notification, not the clock: Not tonight can be tapped after midnight.
                        settingsStore.setSkipStartNudgesOn(LocalDate.ofEpochDay(intent.getLongExtra(EXTRA_FOR_DATE, 0L)))
                        FastNotificationController(context).cancel(FastNotificationController.EVENING_NUDGE_ID)
                    }
                }

                repository.repairActivePlanTarget()
                // ponytail: a fast ended in the app between this read and the repost gets its card back once, until the next
                // minute mark clears it (with the screen off, until it wakes). A shared Mutex around read + schedule if it shows up.
                val active = repository.activeSession.first()
                // A swipe only moves the repost alarm to the widget's box edges; planning the nudges again could drop Goal reached.
                if (intent.action == ACTION_LIVE_UPDATE_REFRESH || intent.action == ACTION_CARD_DISMISSED) {
                    val now = System.currentTimeMillis()
                    app.container.reminderScheduler.refreshLiveUpdate(active, now)
                    // Each minute mark redraws the widget too, so its timer keeps up.
                    MyFastingAppWidgetProvider.redraw(context)
                } else {
                    app.container.reminderScheduler.schedule(active, settingsStore.settings.first())
                    MyFastingAppWidgetProvider.redraw(context)
                }
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        const val ACTION_NOTIFICATION_START = "org.myfastingapp.app.notify.START_FAST"
        const val ACTION_NOT_TONIGHT = "org.myfastingapp.app.notify.NOT_TONIGHT"
        const val ACTION_LIVE_UPDATE_REFRESH = "org.myfastingapp.app.notify.LIVE_UPDATE_REFRESH"
        const val ACTION_CARD_DISMISSED = "org.myfastingapp.app.notify.CARD_DISMISSED"
        const val EXTRA_AT = "at"
        const val EXTRA_FOR_DATE = "for_date"
        const val EXTRA_FAST_ID = "fast_id"
        private val OTHER_ACTIONS = setOf(ACTION_NOTIFICATION_START, ACTION_NOT_TONIGHT, ACTION_LIVE_UPDATE_REFRESH, ACTION_CARD_DISMISSED)
    }
}
