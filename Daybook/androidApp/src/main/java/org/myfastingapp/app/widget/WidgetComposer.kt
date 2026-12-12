package org.myfastingapp.app.widget

import org.myfastingapp.app.domain.displayPlanName
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.text.SpannableString
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.text.style.RelativeSizeSpan
import android.text.style.TypefaceSpan
import android.util.SizeF
import android.util.TypedValue
import android.view.View
import android.view.ViewGroup
import android.widget.RemoteViews
import io.abbasi.daybook.mood.LEVEL_NAMES
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.clockText
import org.myfastingapp.app.MainActivity
import org.myfastingapp.app.R
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.PhaseBox
import org.myfastingapp.app.domain.TimerMath
import org.myfastingapp.app.domain.fastPhases
import org.myfastingapp.app.domain.indexForElapsed
import org.myfastingapp.app.domain.spoken
import org.myfastingapp.app.domain.spokenDuration
import org.myfastingapp.app.ui.clock
import org.myfastingapp.app.ui.hoursMinutes

/** The fast half of what a widget shows: [fast] is null when none runs, the default plan then names the START. */
internal class FastData(val fast: FastSession?, val planName: String, val planMinutes: Int, val nowMillis: Long)

/** The mood half: today's latest entry's mood and minute of day in [logged] (null: the faces), one bitmap per level. */
internal class MoodData(val moods: List<Mood>, val logged: Pair<Mood, Int>?, val faces: Map<Int, Bitmap>)

/**
 * Everything a widget draws. [fast] is null for the mood widget; [mood] is null where mood isn't wanted (family phones,
 * mood switched off), and [moodOff] makes the mood widget say so instead of showing faces.
 */
internal class WidgetData(val fast: FastData?, val mood: MoodData?, val moodOff: Boolean = false)

/**
 * The Daybook widget and the mood widget, drawn at any size. [build] returns one view per size class for the launcher
 * to choose from as the person resizes (see [widgetPlan]); [build] with a size draws one, for tests and screenshots.
 * Every view is set explicitly in every layout, since a launcher may reapply one layout's changes onto a view it
 * already has.
 */
internal object WidgetComposer {
    fun build(context: Context, data: WidgetData): RemoteViews =
        RemoteViews(SIZE_CLASSES.associate { (w, h) -> SizeF(w, h) to build(context, data, w, h) })

    fun build(context: Context, data: WidgetData, widthDp: Float, heightDp: Float): RemoteViews {
        val moodOnly = data.fast == null
        val running = data.fast?.fast
        val mood = data.mood
        val plan = widgetPlan(widthClass(widthDp), heightClass(heightDp), fasting = running != null, mood = mood != null, moodOnly = moodOnly, logged = mood?.logged != null)
        val row = plan.line && plan.mood != MoodStyle.None && !moodOnly
        val views = RemoteViews(context.packageName, if (row) R.layout.widget_daybook_line else R.layout.widget_daybook_stack)

        // The card opens the app; the mood widget's, in the off state, takes no taps at all.
        if (!(moodOnly && data.moodOff)) views.setOnClickPendingIntent(android.R.id.background, openApp(context))

        views.setViewVisibility(R.id.fast_block, if (moodOnly) View.GONE else View.VISIBLE)
        if (data.fast != null) fastPart(context, views, data.fast, plan, widthClass(widthDp))
        moodPart(context, views, data, plan, widthClass(widthDp))
        return views
    }

    // ------------------------------------------------------------------------------------------------------ the fast

    private fun fastPart(context: Context, views: RemoteViews, data: FastData, plan: WidgetPlan, width: WidthClass) {
        val active = data.fast
        val fasting = active != null
        for (id in FAST_ONLY) views.setViewVisibility(id, View.GONE)
        views.setViewVisibility(R.id.idle_title, View.GONE)
        views.setViewVisibility(R.id.idle_detail, View.GONE)
        views.setViewVisibility(R.id.fast_start, if (fasting) View.GONE else View.VISIBLE)
        views.setOnClickPendingIntent(R.id.fast_start, MyFastingAppWidgetProvider.startIntent(context))

        if (active == null) {
            views.setViewVisibility(R.id.idle_title, if (plan.idleTitle) View.VISIBLE else View.GONE)
            views.setViewVisibility(R.id.idle_detail, if (plan.idleDetail) View.VISIBLE else View.GONE)
            views.setTextViewText(R.id.idle_detail, "${displayPlanName(data.planName)} · ${TimerMath.formatMinutes(data.planMinutes)} fast")
            views.setContentDescription(R.id.fast_start, "Start a ${TimerMath.formatMinutes(data.planMinutes)} fast")
            return
        }

        val progress = TimerMath.progress(active.startEpochMillis, active.targetSeconds, data.nowMillis)
        val elapsedMinutes = (progress.elapsedMillis.coerceAtLeast(0L) / 60_000L).toInt()
        val remaining = if (progress.targetReached) {
            "${hoursMinutes(((progress.elapsedMillis - progress.targetMillis) / 60_000L).toInt())} past goal"
        } else {
            "${hoursMinutes(((progress.remainingMillis + 59_999L) / 60_000L).toInt())} to go"
        }
        val boxes = fastPhases(progress.targetMillis, progress.elapsedMillis)
        val current = boxes.indexForElapsed(progress.elapsedMillis)
        val phase = boxes[current].phase.title
        // "Goal reached · Fat burning" needs a card about 3 cells wide; a narrower one has "past goal" beside the timer.
        val phaseLine = if (progress.targetReached && width != WidthClass.Narrow) "Goal reached · $phase" else phase

        views.setViewVisibility(R.id.fast_time_row, View.VISIBLE)
        views.setTextViewText(R.id.fast_time, smallUnits(hoursMinutes(elapsedMinutes)))
        views.setTextViewText(R.id.fast_remaining, remaining)
        views.setViewVisibility(R.id.fast_remaining, if (plan.remainingBeside) View.VISIBLE else View.GONE)
        views.setTextViewText(R.id.fast_remaining_below, remaining)
        views.setViewVisibility(R.id.fast_remaining_below, if (plan.remainingBelow) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.fast_status, if (plan.status) View.VISIBLE else View.GONE)
        views.setTextViewText(R.id.fast_status, "${displayPlanName(active.planName)} · goal at ${clock(active.startEpochMillis + progress.targetMillis)}")
        views.setViewVisibility(R.id.fast_phase, if (plan.phaseLine) View.VISIBLE else View.GONE)
        views.setTextViewText(R.id.fast_phase, phaseLine)
        views.setContentDescription(
            R.id.fast_block,
            "Fasting ${spokenDuration(elapsedMinutes)}, $remaining. $phaseLine.",
        )
        phaseBar(context, views, boxes, current, plan.bar)
    }

    /** The phase boxes: labelled at full size, thin unlabelled segments in a tile, hidden in a one-row widget. */
    private fun phaseBar(context: Context, views: RemoteViews, boxes: List<PhaseBox>, current: Int, style: BarStyle) {
        views.setViewVisibility(R.id.fast_bar, if (style == BarStyle.None) View.GONE else View.VISIBLE)
        BOXES.forEachIndexed { index, id ->
            val box = boxes.getOrNull(index)
            views.setViewVisibility(id, if (box == null) View.GONE else View.VISIBLE)
            if (box == null) return@forEachIndexed
            val (background, textColor) = when {
                index == current -> R.drawable.widget_box_now to Color.WHITE
                index < current -> R.drawable.widget_box_done to context.getColor(R.color.still_ink)
                else -> R.drawable.widget_box_pending to context.getColor(R.color.still_muted)
            }
            views.setInt(id, "setBackgroundResource", background)
            views.setTextColor(id, textColor)
            val labelled = style == BarStyle.Boxes
            views.setTextViewText(id, if (labelled) box.label else "")
            if (labelled) {
                views.setViewLayoutHeight(id, ViewGroup.LayoutParams.WRAP_CONTENT.toFloat(), TypedValue.COMPLEX_UNIT_PX)
                views.setViewPadding(id, 0, dp(context, 4f), 0, dp(context, 4f))
            } else {
                views.setViewLayoutHeight(id, 5f, TypedValue.COMPLEX_UNIT_DIP)
                views.setViewPadding(id, 0, 0, 0, 0)
            }
            views.setContentDescription(id, box.spoken(index == current))
        }
    }

    // ------------------------------------------------------------------------------------------------------ the mood

    private fun moodPart(context: Context, views: RemoteViews, data: WidgetData, plan: WidgetPlan, width: WidthClass) {
        val mood = data.mood
        val shown = plan.mood != MoodStyle.None || data.moodOff
        views.setViewVisibility(R.id.mood_block, if (shown) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.mood_off, if (data.moodOff) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.mood_label, if (plan.moodLabel) View.VISIBLE else View.GONE)
        val faces = plan.mood == MoodStyle.FacesPlain || plan.mood == MoodStyle.FacesNamed
        views.setViewVisibility(R.id.mood_faces, if (faces) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.mood_summary_row, if (plan.mood == MoodStyle.Summary) View.VISIBLE else View.GONE)
        views.setViewVisibility(R.id.mood_button, if (plan.mood == MoodStyle.Button) View.VISIBLE else View.GONE)
        if (mood == null) return

        val logged = mood.logged
        views.removeAllViews(R.id.mood_faces)
        if (faces) {
            for (level in 5 downTo 1) {
                val name = mood.moods.firstOrNull { it.level == level && it.isDefault }?.name ?: LEVEL_NAMES.getValue(level)
                val cell = RemoteViews(context.packageName, R.layout.widget_mood_face)
                cell.setImageViewBitmap(R.id.mood_face_image, mood.faces.getValue(level))
                val named = plan.mood == MoodStyle.FacesNamed
                cell.setViewVisibility(R.id.mood_face_name, if (named) View.VISIBLE else View.GONE)
                cell.setTextViewText(R.id.mood_face_name, name)
                val size = plan.faceDp.toFloat()
                cell.setViewLayoutWidth(R.id.mood_face_image, size, TypedValue.COMPLEX_UNIT_DIP)
                cell.setViewLayoutHeight(R.id.mood_face_image, size, TypedValue.COMPLEX_UNIT_DIP)
                cell.setContentDescription(R.id.mood_face_cell, "$name, mood $level of 5")
                cell.setOnClickPendingIntent(R.id.mood_face_cell, MoodWidgetProvider.openApp(context, level))
                views.addView(R.id.mood_faces, cell)
            }
        }
        if (plan.mood == MoodStyle.Summary && logged != null) {
            val (entry, minute) = logged
            views.setImageViewBitmap(R.id.mood_summary_face, mood.faces.getValue(entry.level))
            views.setTextViewText(R.id.mood_summary_text, summary(context, entry.name, minute))
            views.setContentDescription(R.id.mood_summary, "Today, ${entry.name} at ${clockText(minute)}. Open today's entries")
            views.setOnClickPendingIntent(R.id.mood_summary, MoodWidgetProvider.openApp(context, MoodWidgetProvider.TAP_TODAY))
            // The plus alone is the whole 48 dp tap: with its label the time wouldn't fit beside the face at 4 cells.
            views.setTextViewText(R.id.mood_add, "")
            views.setContentDescription(R.id.mood_add, "Add another entry")
            views.setOnClickPendingIntent(R.id.mood_add, MoodWidgetProvider.openApp(context, MoodWidgetProvider.TAP_ADD))
        }
        if (plan.mood == MoodStyle.Button) {
            if (logged != null) {
                val (entry, _) = logged
                views.setImageViewBitmap(R.id.mood_button_face, mood.faces.getValue(entry.level))
                views.setTextViewText(R.id.mood_button_text, entry.name)
                views.setContentDescription(R.id.mood_button, "Today, ${entry.name}. Open today's entries")
                views.setOnClickPendingIntent(R.id.mood_button, MoodWidgetProvider.openApp(context, MoodWidgetProvider.TAP_TODAY))
            } else {
                views.setImageViewResource(R.id.mood_button_face, R.drawable.widget_mood_plus)
                // "Mood" beside the plus only where there's room; the plus alone is the 48 dp tap.
                views.setTextViewText(R.id.mood_button_text, if (width == WidthClass.Narrow) "" else context.getString(R.string.widget_mood_button))
                views.setContentDescription(R.id.mood_button, "Log your mood")
                views.setOnClickPendingIntent(R.id.mood_button, MoodWidgetProvider.openApp(context, MoodWidgetProvider.TAP_ADD))
            }
        }
    }

    /** "good · 9:41 PM": the level leads, medium; the time follows, smaller and muted, as on the MOOD tab's today slot. */
    private fun summary(context: Context, name: String, minute: Int): CharSequence {
        val time = " · ${clockText(minute)}"
        return SpannableString(name + time).apply {
            setSpan(TypefaceSpan("sans-serif-medium"), 0, name.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            setSpan(RelativeSizeSpan(0.78f), name.length, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            setSpan(ForegroundColorSpan(context.getColor(R.color.still_muted)), name.length, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
    }

    // --------------------------------------------------------------------------------------------------------- small

    /** "23h 26m" with the h and m small, so the elapsed time never reads as a clock time. */
    internal fun smallUnits(text: String): CharSequence = SpannableString(text).apply {
        text.forEachIndexed { i, char -> if (char.isLetter()) setSpan(RelativeSizeSpan(0.45f), i, i + 1, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
    }

    private fun dp(context: Context, value: Float): Int = (value * context.resources.displayMetrics.density).toInt()

    private fun openApp(context: Context): PendingIntent = PendingIntent.getActivity(
        context,
        0,
        Intent(context, MainActivity::class.java),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    private val BOXES = listOf(R.id.fast_box_0, R.id.fast_box_1, R.id.fast_box_2, R.id.fast_box_3, R.id.fast_box_4)
    private val FAST_ONLY = listOf(R.id.fast_status, R.id.fast_time_row, R.id.fast_remaining_below, R.id.fast_bar, R.id.fast_phase)
}
