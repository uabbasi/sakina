package io.abbasi.sakina.rune

import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import dev.rune.RuneActivity
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.concurrent.Executors

internal const val OPEN = "daybook.OPEN"
internal const val START = "daybook.START"
internal const val DISMISS = "daybook.DISMISS"
internal const val SKIP = "daybook.SKIP"
internal const val TICK = "daybook.TICK"
internal const val MIDNIGHT = "daybook.MIDNIGHT"
internal const val CARD_ID = 3500
private const val NUDGE_ID = 3501
private const val EVENING_ID = 3502
private const val CHANNEL = "fasting_timer"
private const val REMINDERS = "fasting_reminders"

internal fun Context.openDaybook(level: Int? = null): PendingIntent {
    val url = if (level == null) "sakina://daybook" else "sakina://daybook/mood/$level"
    val activity = Intent(this, RuneActivity::class.java).setAction(Intent.ACTION_VIEW)
        .setData(Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
    return PendingIntent.getActivity(this, level ?: 0, activity, PendingIntent.FLAG_IMMUTABLE)
}

internal fun Context.timerAction(action: String, at: Long = 0): PendingIntent =
    PendingIntent.getBroadcast(this, 0, Intent(this, TimerReceiver::class.java)
        .setAction(action).putExtra("at", at), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)

class TimerReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        TimerController.submit(context, intent, goAsync())
    }
}

internal object TimerController {
    private val executor = Executors.newSingleThreadExecutor()
    fun submit(context: Context, intent: Intent? = null, pending: BroadcastReceiver.PendingResult? = null) {
        val app = context.applicationContext
        executor.execute {
            try {
                sync(app, intent)
            } catch (e: Exception) {
                // Never log paths, IDs, journal data or native exception messages.
                Log.w("Daybook", "Timer refresh failed (${e.javaClass.simpleName})")
            } finally {
                pending?.finish()
            }
        }
    }

    @Synchronized fun sync(context: Context, intent: Intent?, now: Long = System.currentTimeMillis()) {
        val alarms = context.getSystemService(AlarmManager::class.java)
        val notices = context.getSystemService(NotificationManager::class.java)
        val action = intent?.action
        val at = intent?.getLongExtra("at", 0L) ?: 0L
        val prefs = context.getSharedPreferences("timer", Context.MODE_PRIVATE)
        val zone = ZoneId.systemDefault()
        val snapshot = DaybookBridge.read(context, action == START, now)
        if (snapshot == null) {
            notices.cancel(CARD_ID)
            notices.cancel(NUDGE_ID)
            notices.cancel(EVENING_ID)
            for (kind in Kind.entries) alarms.cancel(context.timerAction(kind.name))
            alarms.cancel(context.timerAction(TICK))
            alarms.cancel(context.timerAction(MIDNIGHT))
            Widgets.update(context, null, now)
            return
        }
        when (action) {
            OPEN -> prefs.edit().remove("dismissed").apply()
            DISMISS -> prefs.edit().putLong("dismissed", at).apply()
            SKIP -> {
                prefs.edit().putLong("skip", at).apply()
                notices.cancel(EVENING_ID)
            }
        }
        fun current(): Snapshot {
            val skip = prefs.getLong("skip", Long.MIN_VALUE)
            return if (skip == Long.MIN_VALUE) snapshot else {
                val skipped = LocalDate.ofEpochDay(skip)
                if (skipped < LocalDate.now(zone)) snapshot else snapshot.copy(skip = skipped)
            }
        }
        val active = snapshot.active
        val canPost = notices.areNotificationsEnabled()
        notices.createNotificationChannels(listOf(
            NotificationChannel(CHANNEL, "Fasting timer", NotificationManager.IMPORTANCE_LOW),
            NotificationChannel(REMINDERS, "Fasting reminders", NotificationManager.IMPORTANCE_DEFAULT),
        ))
        val timerAllowed = canPost && notices.getNotificationChannel(CHANNEL).importance != NotificationManager.IMPORTANCE_NONE
        val remindersAllowed = canPost && notices.getNotificationChannel(REMINDERS).importance != NotificationManager.IMPORTANCE_NONE
        val shown = timerAllowed && active != null && prefs.getLong("dismissed", -1) != active.start
        if (shown) {
            val progress = ((now - active.start).coerceIn(0, active.end - active.start) * 100 / (active.end - active.start)).toInt()
            val card = context.notice(CHANNEL)
                .setContentTitle(active.title(now))
                .setContentText(active.detail(now, snapshot.plan))
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setProgress(100, progress, false)
                .setDeleteIntent(context.timerAction(DISMISS, active.start))
                .build()
            notices.notify(CARD_ID, card)
        } else {
            notices.cancel(CARD_ID)
        }
        notices.cancel(if (active == null) NUDGE_ID else EVENING_ID)
        val placed = Widgets.update(context, snapshot, now)
        if (active != null && (shown || placed.fast)) {
            val tick = context.timerAction(TICK)
            val next = active.nextTick(now)
            if (alarms.canScheduleExactAlarms()) {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC, next, tick)
            } else {
                alarms.setAndAllowWhileIdle(AlarmManager.RTC, next, tick)
            }
        } else alarms.cancel(context.timerAction(TICK))
        if (action == TICK || action == DISMISS) return

        if ((placed.mood || placed.fast) && snapshot.moodEnabled) {
            val midnight = Instant.ofEpochMilli(now).atZone(zone).toLocalDate().plusDays(1)
                .atStartOfDay(zone).toInstant().toEpochMilli()
            alarms.set(AlarmManager.RTC, midnight, context.timerAction(MIDNIGHT))
        } else alarms.cancel(context.timerAction(MIDNIGHT))

        // Revalidate a delayed broadcast against the last committed journal.
        val kind = Kind.entries.firstOrNull { it.name == action }
        if (kind != null && remindersAllowed && current().due(kind, at, zone, now)) {
            val date = Instant.ofEpochMilli(at).atZone(zone).toLocalDate()
            val notice = context.notice(REMINDERS).setAutoCancel(true)
            when (kind) {
                Kind.LAST_MEAL -> {
                    val time = Instant.ofEpochMilli(at + LEAD).atZone(zone)
                        .format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT))
                    notice.setContentTitle("Last meal soon")
                        .setContentText("Your ${snapshot.plan} starts at $time. Enjoy your meal, no rush.")
                }
                Kind.BEGIN -> {
                    prefs.edit().putLong("skip", date.toEpochDay()).apply()
                    notice.setContentTitle("Time to begin your fast")
                        .setContentText("Your ${snapshot.plan} begins when your last bite is done.")
                        .addAction(Notification.Action.Builder(null, "Start fast", context.timerAction(START)).build())
                        .addAction(Notification.Action.Builder(null, "Not tonight", context.timerAction(SKIP, date.toEpochDay())).build())
                }
                Kind.GOAL -> notice.setContentTitle(active?.title(now))
                    .setContentText("Your ${snapshot.plan} is complete. Break it gently when you're ready.")
            }
            notices.notify(if (kind == Kind.GOAL) NUDGE_ID else EVENING_ID, notice.build())
        }
        val planned = if (remindersAllowed) current().nudges(now, zone) else emptyList()
        for (type in Kind.entries) {
            val next = planned.find { it.kind == type }
            if (next == null) alarms.cancel(context.timerAction(type.name))
            else alarms.setWindow(AlarmManager.RTC_WAKEUP, next.at, WINDOW, context.timerAction(type.name, next.at))
        }
    }

    private fun Context.notice(channel: String) = Notification.Builder(this, channel)
        .setSmallIcon(R.drawable.ic_stat_daybook)
        .setVisibility(Notification.VISIBILITY_PRIVATE)
        .setLocalOnly(true)
        .setShowWhen(false)
        .setColor(getColor(R.color.still_accent))
        .setContentIntent(openDaybook())
}
