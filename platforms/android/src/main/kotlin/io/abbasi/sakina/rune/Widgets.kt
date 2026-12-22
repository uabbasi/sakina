package io.abbasi.sakina.rune

import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

open class DaybookWidget : AppWidgetProvider() {
    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        TimerController.submit(context, pending = goAsync())
    }
}

class MoodWidget : DaybookWidget()

internal object Widgets {
    data class Placed(val fast: Boolean, val mood: Boolean)

    fun update(context: Context, snapshot: Snapshot?, now: Long): Placed {
        val manager = AppWidgetManager.getInstance(context)
        fun redraw(provider: Class<*>, moodOnly: Boolean): Boolean {
            val ids = manager.getAppWidgetIds(ComponentName(context, provider))
            if (ids.isEmpty()) return false
            val sizes = listOf(110, 180, 250).flatMap { width ->
                listOf(40, 100, 150, 200).map { height ->
                    SizeF(width.toFloat(), height.toFloat()) to
                        render(context, snapshot, now, width, height, moodOnly)
                }
            }.toMap()
            manager.updateAppWidget(ids, RemoteViews(sizes))
            return true
        }
        return Placed(redraw(DaybookWidget::class.java, false), redraw(MoodWidget::class.java, true))
    }

    private fun RemoteViews.show(id: Int, visible: Boolean) =
        setViewVisibility(id, if (visible) View.VISIBLE else View.GONE)

    internal fun render(context: Context, data: Snapshot?, now: Long, width: Int, height: Int, moodOnly: Boolean): RemoteViews {
        if (moodOnly) return mood(context, data, width, height)
        return RemoteViews(context.packageName, R.layout.daybook_widget).apply {
            val active = data?.active
            val tall = height >= 150
            val mood = height >= 100 && data?.moodEnabled == true
            setOnClickPendingIntent(R.id.timer_root, context.openDaybook())
            show(R.id.status, tall || data == null)
            show(R.id.start, data != null && active == null)
            show(R.id.clock, active != null)
            show(R.id.phase, tall && active != null && width >= 180)
            show(R.id.progress, active != null && (tall || (height >= 100 && !mood)))
            if (data == null) {
                setTextViewText(R.id.status, "Open Daybook")
            } else if (active == null) {
                setTextViewText(R.id.status, "Ready to fast · ${data.plan}")
                setOnClickPendingIntent(R.id.start, context.timerAction(START))
            } else {
                val elapsed = (now - active.start).coerceAtLeast(0)
                val total = active.seconds * 1000
                setChronometer(R.id.clock, SystemClock.elapsedRealtime() - elapsed, null, true)
                setTextViewText(R.id.status, active.title(now) + if (now < active.end) " left" else "")
                setTextViewText(R.id.phase, active.phase)
                setProgressBar(R.id.progress, 100, (100 * elapsed.coerceAtMost(total) / total).toInt(), false)
            }
            removeAllViews(R.id.mood_container)
            if (mood) addView(R.id.mood_container, mood(context, data, width, if (height >= 200) 100 else 40))
        }
    }

    private val labels = listOf("Awful", "Bad", "Meh", "Good", "Rad")
    private val faces = listOf("😞", "🙁", "😐", "🙂", "😄")
    private fun mood(context: Context, data: Snapshot?, width: Int, height: Int) =
        RemoteViews(context.packageName, R.layout.mood_widget).apply {
            val level = data?.moodLevel
            val minute = data?.moodMinute
            val asking = data?.moodEnabled == true && level == null && width >= 180
            show(R.id.mood_title, !asking || height >= 100)
            if (data?.moodEnabled != true) {
                setTextViewText(R.id.mood_title, if (data == null) "Open Daybook" else "Check-ins off")
            } else {
                setOnClickPendingIntent(R.id.mood_root, context.openDaybook())
                if (level != null && level in 1..5 && minute != null && minute in 0..1439) {
                    val time = LocalTime.of(minute / 60, minute % 60).format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT))
                    val text = if (width >= 180) "${faces[level - 1]}  ${labels[level - 1]} · $time   +" else "${faces[level - 1]}  Add"
                    setTextViewText(R.id.mood_title, text)
                } else if (width < 180) setTextViewText(R.id.mood_title, "Check in")
            }
            removeAllViews(R.id.faces)
            if (asking) for (index in faces.indices.reversed()) {
                val face = RemoteViews(context.packageName, R.layout.mood_face)
                face.setTextViewText(R.id.face, faces[index])
                face.setContentDescription(R.id.face, labels[index])
                face.setOnClickPendingIntent(R.id.face, context.openDaybook(index + 1))
                addView(R.id.faces, face)
            }
        }
}
