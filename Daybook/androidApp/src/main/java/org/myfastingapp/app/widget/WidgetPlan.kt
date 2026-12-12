package org.myfastingapp.app.widget

/**
 * What the Daybook widget shows at a given size: the plain-logic half of its layout, with no Android in it, so every
 * size and state can be tested without drawing.
 *
 * A launcher gives a widget any size the person drags it to, so the widget hands it one layout per size class (a
 * `RemoteViews` map, Android 12+) and the launcher picks the best fit. A class is a width (about 2, 3 or 4+ cells) and
 * a height (one row, two rows, three or more), the smallest content that must still fit in it:
 *
 * - **Line** (under 100 dp): one row. The fast on the left, and on a wide one the mood on the right.
 * - **Tile** (under 150 dp): the fast on top, the mood below.
 * - **Roomy** (under 200 dp): the timer, the phase boxes and the phase, then the mood.
 * - **Full**: the same with the status line, a label over the mood and, on a wide one, the faces named. Under about
 *   200 dp the status, timer, boxes, phase and named faces don't fit together at font scale 1.3.
 */
internal enum class WidthClass { Narrow, Medium, Wide }

internal enum class HeightClass { Line, Tile, Roomy, Full }

internal fun widthClass(dp: Float): WidthClass = when {
    dp < 180f -> WidthClass.Narrow
    dp < 250f -> WidthClass.Medium
    else -> WidthClass.Wide
}

internal fun heightClass(dp: Float): HeightClass = when {
    dp < 100f -> HeightClass.Line
    dp < 150f -> HeightClass.Tile
    dp < 200f -> HeightClass.Roomy
    else -> HeightClass.Full
}

/** The smallest size each class is drawn for; the launcher chooses among these by the widget's real size. */
internal val SIZE_CLASSES: List<Pair<Float, Float>> =
    listOf(110f, 180f, 250f).flatMap { w -> listOf(40f, 100f, 150f, 200f).map { h -> w to h } }

internal enum class BarStyle { None, Thin, Boxes }

/** How the mood part is drawn. [Button] and [Summary] are one tap each; the faces are five. */
internal enum class MoodStyle { None, Button, FacesPlain, FacesNamed, Summary }

internal data class WidgetPlan(
    /** One horizontal row (fast, then mood) instead of a column. */
    val line: Boolean,
    val status: Boolean,
    val remainingBeside: Boolean,
    val remainingBelow: Boolean,
    val bar: BarStyle,
    val phaseLine: Boolean,
    val idleTitle: Boolean,
    val idleDetail: Boolean,
    val mood: MoodStyle,
    val moodLabel: Boolean,
    /** How big the faces are drawn, in dp (the bitmaps are 36). */
    val faceDp: Int,
)

/**
 * @param fasting a fast is running (else the idle "Ready to fast" with its START button)
 * @param moodOnly the mood widget, which has no fast part, rather than the Daybook widget
 * @param logged today already has a mood entry
 * @param mood the mood part is wanted at all (the owner's installs with mood on; always for [moodOnly])
 */
internal fun widgetPlan(width: WidthClass, height: HeightClass, fasting: Boolean, mood: Boolean, moodOnly: Boolean, logged: Boolean): WidgetPlan {
    val line = height == HeightClass.Line
    val tile = height == HeightClass.Tile
    val tall = height == HeightClass.Roomy || height == HeightClass.Full
    val full = height == HeightClass.Full
    val narrow = width == WidthClass.Narrow
    val wide = width == WidthClass.Wide

    val moodStyle = when {
        !mood -> MoodStyle.None
        // The fast takes a one-row widget's room unless it's wide enough to share it.
        line && !moodOnly -> if (wide) MoodStyle.Button else MoodStyle.None
        // Five faces need about 36 dp each to be tapped; under that, one button that opens the sheet.
        narrow -> MoodStyle.Button
        logged -> MoodStyle.Summary
        // Names under the faces need a row of their own: not in a one-row widget.
        wide && !line && (moodOnly || full) -> MoodStyle.FacesNamed
        else -> MoodStyle.FacesPlain
    }
    val faces = moodStyle == MoodStyle.FacesPlain || moodStyle == MoodStyle.FacesNamed
    val showFast = !moodOnly
    return WidgetPlan(
        line = line,
        // The status line and labelled boxes need a wide card; a narrower one gets the phase on two lines and thin boxes.
        status = showFast && fasting && full && wide,
        // What's left or past goes beside the timer where there's width for both, and a one-row widget that also has
        // mood gives its room to mood. Elsewhere it goes under the timer, except in the narrowest tile, which is full.
        remainingBeside = showFast && fasting && wide && (!line || moodStyle == MoodStyle.None),
        remainingBelow = showFast && fasting && !wide && !line && !(narrow && tile),
        bar = when {
            !showFast || !fasting || line -> BarStyle.None
            wide && tall -> BarStyle.Boxes
            // A tile with what's left under the timer has no room for the bar as well.
            tile && !wide && !narrow -> BarStyle.None
            else -> BarStyle.Thin
        },
        phaseLine = showFast && fasting && tall,
        // "Ready to fast" and the plan only where there's height for them and START and mood together.
        idleTitle = showFast && !fasting && tall,
        idleDetail = showFast && !fasting && tall,
        mood = moodStyle,
        moodLabel = (faces && full) || (moodOnly && !line && (faces || moodStyle == MoodStyle.Summary)),
        faceDp = when {
            moodStyle == MoodStyle.FacesNamed -> 36
            width == WidthClass.Medium -> 26
            else -> 30
        },
    )
}
