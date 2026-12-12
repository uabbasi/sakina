package org.myfastingapp.app.notify

import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.core.content.edit
import androidx.core.content.getSystemService
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.widget.MyFastingAppWidgetProvider
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZonedDateTime

class FastReminderScheduler(private val context: Context) {
    private val alarmManager: AlarmManager?
        get() = context.getSystemService()

    private val notificationController = FastNotificationController(context)

    private val cardPrefs get() = context.getSharedPreferences("ongoing_card", Context.MODE_PRIVATE)

    /**
     * Puts every alarm and notification in line with [session] and [settings]: the next nudge of each kind, nothing else.
     * [appOpen] from the app itself, which brings back a card swiped away.
     */
    fun schedule(session: FastSession?, settings: UserSettings, nowEpochMillis: Long = System.currentTimeMillis(), appOpen: Boolean = false) {
        refreshLiveUpdate(session, nowEpochMillis, appOpen)

        // ponytail: a nudge whose time has passed but that hasn't been delivered yet (its 10 min window, Doze) is dropped
        // when this plans again, say the app is opened just then. Keep a "fired" mark per nudge if that turns out to matter.
        val planned = planNudges(nowEpochMillis, ZoneId.systemDefault(), settings.schedule, session, settings.skipStartNudgesOn)
        NudgeKind.entries.forEach { kind ->
            val nudge = planned.firstOrNull { it.kind == kind }
            if (nudge == null) {
                cancelAlarm(kind.action, kind.requestCode)
            } else {
                val intent = receiverIntent(kind.action).putExtra(ReminderReceiver.EXTRA_AT, nudge.atEpochMillis)
                // Never early, up to 10 min late; no exact-alarm permission needed.
                alarmManager?.setWindow(AlarmManager.RTC_WAKEUP, nudge.atEpochMillis, NUDGE_WINDOW_MILLIS, pendingIntent(kind.requestCode, intent))
            }
        }

        // Starting a fast clears tonight's nudge; ending one clears a goal notice.
        notificationController.cancel(
            if (session != null) FastNotificationController.EVENING_NUDGE_ID else FastNotificationController.GOAL_NUDGE_ID,
        )
    }

    /**
     * Reposts the ongoing card (or clears it with no fast, or once swiped away, see [cardWanted]) and sets the next
     * repost for the coming minute mark, so the title, glyph and ring keep up. The alarm is exact but never wakes the
     * phone: with the screen off it waits. With no card and no widget it runs only at each phase start and the goal.
     * It leaves the nudges alone: planning them again inside Goal reached's delivery window would drop it.
     */
    @SuppressLint("MissingPermission") // lint only knows SCHEDULE_EXACT_ALARM; the manifest has USE_EXACT_ALARM
    fun refreshLiveUpdate(session: FastSession?, nowEpochMillis: Long = System.currentTimeMillis(), appOpen: Boolean = false) {
        val dismissed = cardPrefs.getLong(KEY_DISMISSED_FAST, NO_FAST).takeIf { it != NO_FAST }
        if (appOpen && dismissed != null) cardPrefs.edit { remove(KEY_DISMISSED_FAST) }
        val cardShown = notificationController.showOngoing(session?.takeIf { cardWanted(it.id, dismissed, appOpen) }, nowEpochMillis)
        val repostAt = nextRepostAt(session, nowEpochMillis, cardShown, widgetPlaced = MyFastingAppWidgetProvider.placed(context))
        if (repostAt == null) {
            cancelAlarm(ReminderReceiver.ACTION_LIVE_UPDATE_REFRESH, REQUEST_LIVE_UPDATE_REFRESH)
            return
        }
        val intent = receiverIntent(ReminderReceiver.ACTION_LIVE_UPDATE_REFRESH).putExtra(ReminderReceiver.EXTRA_AT, repostAt)
        val pendingIntent = pendingIntent(REQUEST_LIVE_UPDATE_REFRESH, intent)
        val alarms = alarmManager ?: return
        // Allow-while-idle keeps it clear of the app-standby alarm limit; USE_EXACT_ALARM (family builds, not Play).
        // That permission can't be revoked, but were exact alarms ever refused, an inexact repost beats a crash loop.
        if (alarms.canScheduleExactAlarms()) {
            alarms.setExactAndAllowWhileIdle(AlarmManager.RTC, repostAt, pendingIntent)
        } else {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC, repostAt, pendingIntent)
        }
    }

    /** The owner swiped the card for [fastId] away: it stays away for that fast until the app is opened. */
    fun cardDismissed(fastId: Long) {
        cardPrefs.edit { putLong(KEY_DISMISSED_FAST, fastId) }
    }

    // ponytail: alarms survive an in-place update, so these from before M2b would sit in dumpsys alarm for up to a day.
    // Delete once both of the owner's phones have updated past M2b.
    fun cancelLegacyAlarms() {
        cancelAlarm("org.myfastingapp.app.notify.FAST_REMINDER", 3101)
        listOf(25, 50, 75, 90, 95, 100).forEach { cancelAlarm("org.myfastingapp.app.notify.FAST_MILESTONE", 3300 + it) }
        listOf(4, 12, 18, 24).forEach { cancelAlarm("org.myfastingapp.app.notify.FAST_NOTIFICATION_UPDATE", 3400 + it) }
    }

    private fun receiverIntent(action: String) = Intent(context, ReminderReceiver::class.java).setAction(action)

    private fun pendingIntent(requestCode: Int, intent: Intent): PendingIntent = PendingIntent.getBroadcast(
        context,
        requestCode,
        intent,
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    private fun cancelAlarm(action: String, requestCode: Int) {
        val pendingIntent = PendingIntent.getBroadcast(
            context,
            requestCode,
            receiverIntent(action),
            PendingIntent.FLAG_NO_CREATE or PendingIntent.FLAG_IMMUTABLE,
        ) ?: return
        alarmManager?.cancel(pendingIntent)
        pendingIntent.cancel()
    }

    private companion object {
        const val NUDGE_WINDOW_MILLIS = 10 * 60_000L
        const val REQUEST_LIVE_UPDATE_REFRESH = 3504
        const val KEY_DISMISSED_FAST = "dismissed_fast_id"
        const val NO_FAST = -1L
    }
}

internal enum class NudgeKind(val action: String, val requestCode: Int) {
    LAST_MEAL("org.myfastingapp.app.notify.NUDGE_LAST_MEAL", 3501),
    BEGIN("org.myfastingapp.app.notify.NUDGE_BEGIN", 3502),
    GOAL("org.myfastingapp.app.notify.NUDGE_GOAL", 3503),
}

/** A nudge due at [atEpochMillis]; [forDate] is the date of the start time a Last meal soon or Time to begin belongs to. */
internal data class PlannedNudge(val kind: NudgeKind, val atEpochMillis: Long, val forDate: LocalDate? = null)

internal const val LAST_MEAL_LEAD_MILLIS = 30 * 60_000L

/**
 * The next nudge of each kind strictly after [nowEpochMillis], sorted by time. While fasting only Goal reached
 * (start + target, whatever the day); otherwise Last meal soon and Time to begin for the next scheduled start time
 * that isn't [skipStartNudgesOn]. A start time's day is its own date, so a 12:30 AM start is the next day's.
 * The two evening nudges wait until a schedule has been saved; Goal reached only follows its switch.
 */
internal fun planNudges(
    nowEpochMillis: Long,
    zone: ZoneId,
    schedule: FastingSchedule,
    activeFast: FastSession?,
    skipStartNudgesOn: LocalDate?,
): List<PlannedNudge> {
    if (activeFast != null) {
        val goalAt = activeFast.startEpochMillis + activeFast.targetMillis
        return if (schedule.goalNudge && goalAt > nowEpochMillis) listOf(PlannedNudge(NudgeKind.GOAL, goalAt)) else emptyList()
    }
    if (!schedule.isSet) return emptyList()
    val today = Instant.ofEpochMilli(nowEpochMillis).atZone(zone).toLocalDate()
    val time = LocalTime.of(schedule.startMinuteOfDay / 60, schedule.startMinuteOfDay % 60)
    // Eight days, so a weekly schedule always finds next week's day, whose Last meal soon may fall the evening before.
    val starts = (0L..7L).map(today::plusDays)
        .filter { it.dayOfWeek in schedule.days && it != skipStartNudgesOn }
        .map { it to ZonedDateTime.of(it, time, zone).toInstant().toEpochMilli() }
    return buildList {
        if (schedule.lastMealNudge) {
            starts.firstOrNull { it.second - LAST_MEAL_LEAD_MILLIS > nowEpochMillis }
                ?.let { add(PlannedNudge(NudgeKind.LAST_MEAL, it.second - LAST_MEAL_LEAD_MILLIS, it.first)) }
        }
        if (schedule.beginNudge) {
            starts.firstOrNull { it.second > nowEpochMillis }?.let { add(PlannedNudge(NudgeKind.BEGIN, it.second, it.first)) }
        }
    }.sortedBy { it.atEpochMillis }
}
