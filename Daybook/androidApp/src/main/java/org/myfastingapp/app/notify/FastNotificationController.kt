package org.myfastingapp.app.notify

import org.myfastingapp.app.domain.displayPlanName
import android.Manifest
import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.graphics.createBitmap
import androidx.core.graphics.withRotation
import org.myfastingapp.app.MainActivity
import org.myfastingapp.app.MyFastingAppApplication
import org.myfastingapp.app.R
import org.myfastingapp.app.domain.FastPlan
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.TimerMath
import org.myfastingapp.app.ui.clock
import kotlin.math.roundToInt

class FastNotificationController(private val context: Context) {
    /** The quiet ongoing card while [session] runs; with no fast there is no ongoing notification. True if it posted. */
    @SuppressLint("MissingPermission")
    fun showOngoing(session: FastSession?, nowEpochMillis: Long = System.currentTimeMillis()): Boolean {
        if (session == null) {
            cancel(ONGOING_NOTIFICATION_ID)
            return false
        }
        if (!canPostNotifications()) return false

        val card = ongoingCard(session, nowEpochMillis)
        val builder = NotificationCompat.Builder(context, MyFastingAppApplication.FASTING_PROGRESS_CHANNEL_ID)
            .setSmallIcon(FAST_GLYPHS[card.glyph])
            .setContentIntent(openAppIntent())
            // Swiped away (Android 14+ allows it for ongoing cards): gone for this fast until the app is opened.
            .setDeleteIntent(
                actionIntent(ReminderReceiver.ACTION_CARD_DISMISSED, REQUEST_CARD_DISMISSED) { putExtra(ReminderReceiver.EXTRA_FAST_ID, session.id) },
            )
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setLocalOnly(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            // One number: the time left, then the plan and the phase. Reposted every minute, so the words keep up.
            .setContentTitle(card.title)
            .setContentText(card.text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(card.bigText))
            .setLargeIcon(ringBitmap(card.ring))
            // Not a Live Update: even an icon-only chip crowded the status bar, so it shows the glyph like any other app.
            .setShowWhen(false)
            .setColor(ACCENT)

        NotificationManagerCompat.from(context).notify(ONGOING_NOTIFICATION_ID, builder.build())
        return true
    }

    /** Posts [nudge]. [active] is the running fast (for Goal reached), [nextPlan] the plan a start time begins. */
    @SuppressLint("MissingPermission")
    internal fun showNudge(nudge: PlannedNudge, active: FastSession?, nextPlan: FastPlan) {
        if (!canPostNotifications()) return
        val nextPlanName = planPhrase(nextPlan.id, nextPlan.name, nextPlan.fastingMinutes)
        val builder = NotificationCompat.Builder(context, MyFastingAppApplication.GENTLE_REMINDERS_CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_stat_daybook)
            .setContentIntent(openAppIntent())
            .setAutoCancel(true)
            .setLocalOnly(true)
            .setColor(ACCENT)
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
        val (id, title, body) = when (nudge.kind) {
            NudgeKind.LAST_MEAL -> Triple(
                EVENING_NUDGE_ID,
                "Last meal soon",
                "Your $nextPlanName starts at ${clock(nudge.atEpochMillis + LAST_MEAL_LEAD_MILLIS)}. Enjoy your meal, no rush.",
            )
            NudgeKind.BEGIN -> {
                val forDate = requireNotNull(nudge.forDate).toEpochDay()
                builder
                    .addAction(R.drawable.ic_stat_daybook, "Start fast", actionIntent(ReminderReceiver.ACTION_NOTIFICATION_START, REQUEST_START))
                    .addAction(
                        R.drawable.ic_stat_daybook,
                        "Not tonight",
                        actionIntent(ReminderReceiver.ACTION_NOT_TONIGHT, REQUEST_NOT_TONIGHT) { putExtra(ReminderReceiver.EXTRA_FOR_DATE, forDate) },
                    )
                Triple(EVENING_NUDGE_ID, "Time to begin your fast", "Your $nextPlanName begins when your last bite is done.")
            }
            NudgeKind.GOAL -> {
                val fast = requireNotNull(active)
                Triple(GOAL_NUDGE_ID, goalTitle(fast), "Your ${planPhrase(fast.planId, fast.planName, fast.targetMinutes)} is complete. Break it gently when you're ready.")
            }
        }
        builder.setContentTitle(title).setContentText(body).setStyle(NotificationCompat.BigTextStyle().bigText(body))
        NotificationManagerCompat.from(context).notify(id, builder.build())
    }

    fun cancel(id: Int) {
        NotificationManagerCompat.from(context).cancel(id)
    }

    private fun goalTitle(session: FastSession) = "Goal reached · ${TimerMath.formatMinutes(session.targetMinutes)}"

    /** The large icon: a 48 dp ring at the device's density on a transparent background, lighter at night. */
    private fun ringBitmap(ring: RingGeometry): Bitmap {
        val size = (48 * context.resources.displayMetrics.density).roundToInt()
        val unit = size / 48f
        val center = size / 2f
        val radius = 17 * unit
        val night = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        val colors = if (night) NIGHT_RING else DAY_RING
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
        val bitmap = createBitmap(size, size)
        val canvas = Canvas(bitmap)
        paint.strokeWidth = 4 * unit
        paint.color = colors.track
        canvas.drawCircle(center, center, radius, paint)
        paint.color = colors.ink
        canvas.drawArc(center - radius, center - radius, center + radius, center + radius, -90f, ring.sweep, false, paint)
        paint.strokeWidth = 1.2f * unit
        paint.color = colors.tick
        ring.ticks.forEach { angle ->
            canvas.withRotation(angle, center, center) { drawLine(center, center - 20 * unit, center, center - 14 * unit, paint) }
        }
        canvas.withRotation(ring.dot, center, center) {
            paint.style = Paint.Style.FILL
            paint.color = ACCENT
            drawCircle(center, center - radius, 3.2f * unit, paint)
            // A thin card-coloured edge keeps the dot apart from the ink under it.
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = 1.4f * unit
            paint.color = colors.edge
            drawCircle(center, center - radius, 3.2f * unit, paint)
        }
        return bitmap
    }

    private fun canPostNotifications(): Boolean {
        return ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED
    }

    private fun openAppIntent(): PendingIntent {
        val intent = Intent(context, MainActivity::class.java)
        return PendingIntent.getActivity(
            context,
            0,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun actionIntent(action: String, requestCode: Int, extras: Intent.() -> Unit = {}): PendingIntent {
        val intent = Intent(context, ReminderReceiver::class.java).setAction(action).apply(extras)
        return PendingIntent.getBroadcast(
            context,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    companion object {
        const val ONGOING_NOTIFICATION_ID = 4001
        /** Last meal soon, then Time to begin in its place: one evening nudge at a time. */
        const val EVENING_NUDGE_ID = 4102
        const val GOAL_NUDGE_ID = 4103
        private const val REQUEST_START = 4301
        private const val REQUEST_NOT_TONIGHT = 4303
        private const val REQUEST_CARD_DISMISSED = 4304
        private const val ACCENT = 0xFFE4572E.toInt()
        /** By [OngoingCard.glyph]: the ring filling in eighths, then closed with a dot from the goal on. */
        private val FAST_GLYPHS = intArrayOf(
            R.drawable.ic_stat_fast_0,
            R.drawable.ic_stat_fast_1,
            R.drawable.ic_stat_fast_2,
            R.drawable.ic_stat_fast_3,
            R.drawable.ic_stat_fast_4,
            R.drawable.ic_stat_fast_5,
            R.drawable.ic_stat_fast_6,
            R.drawable.ic_stat_fast_7,
            R.drawable.ic_stat_fast_done,
        )
        private val DAY_RING = RingColors(track = 0xFFD7DFE4.toInt(), ink = 0xFF2F4250.toInt(), tick = 0xFFA7B6C0.toInt(), edge = 0xFFF7F9FB.toInt())
        private val NIGHT_RING = RingColors(track = 0xFF3B4852.toInt(), ink = 0xFFD7DFE4.toInt(), tick = 0xFF7D8C97.toInt(), edge = 0xFF1F2A33.toInt())
    }
}

private class RingColors(val track: Int, val ink: Int, val tick: Int, val edge: Int)

/** "16:8", or "14h fast" for a custom plan, as in "Your 16:8 is complete." */
internal fun planPhrase(planId: String, planName: String, fastingMinutes: Int): String =
    if (planId == FastPlans.CUSTOM_ID) "${TimerMath.formatMinutes(fastingMinutes)} fast" else displayPlanName(planName)
