package org.myfastingapp.app

import android.content.Context
import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.ui.moodFaceBitmap
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.widget.FastData
import org.myfastingapp.app.widget.MoodData
import org.myfastingapp.app.widget.WidgetData
import kotlin.math.roundToInt

/** Widget data for tests and screenshots: a fast somewhere in its plan, and mood with or without today's entry. */
internal class WidgetFixtures(private val context: Context, val now: Long = System.currentTimeMillis()) {
    fun fast(planId: String, planName: String, targetHours: Long, elapsedMinutes: Long) =
        FastSession(1L, planId, planName, targetHours * 3600, now - elapsedMinutes * 60_000L, null, now, now)

    /** [loggedLevel] is today's entry's level (logged at 9:41 PM), or null for the five faces. */
    fun mood(loggedLevel: Int?): MoodData {
        val px = (36 * context.resources.displayMetrics.density).roundToInt()
        return MoodData(
            DEFAULT_MOODS,
            loggedLevel?.let { level -> DEFAULT_MOODS.single { it.level == level } to (21 * 60 + 41) },
            (1..5).associateWith { moodFaceBitmap(it, MoodPrefs.MIST, px) },
        )
    }

    fun fastData(fast: FastSession?) = FastData(fast, "16:8", 16 * 60, now)

    fun daybook(fast: FastSession?, mood: MoodData?) = WidgetData(fastData(fast), mood)

    fun moodOnly(mood: MoodData?, off: Boolean = false) = WidgetData(null, mood, moodOff = off)
}
