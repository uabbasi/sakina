package org.myfastingapp.app

import android.content.Context
import android.os.Parcel
import android.util.SizeF
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.widget.SIZE_CLASSES
import org.myfastingapp.app.widget.WidgetComposer
import org.myfastingapp.app.widget.WidgetData

/**
 * Draws the Daybook and mood widgets at the sizes a launcher offers, in every state, to PNGs ([WidgetShots]), and checks
 * that the whole size map stays well inside the binder's 1 MB. Run at the phone's density and font scale (1.3).
 */
@RunWith(AndroidJUnit4::class)
class WidgetRenderTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val fixtures = WidgetFixtures(context)

    private val comboStates: Map<String, WidgetData> = mapOf(
        "past-goal-mood" to fixtures.daybook(fixtures.fast("13_11", "13:11", 13, 23 * 60 + 14), fixtures.mood(null)),
        "running-logged" to fixtures.daybook(fixtures.fast("16_8", "16:8", 16, 5 * 60 + 20), fixtures.mood(4)),
        "idle-mood" to fixtures.daybook(null, fixtures.mood(null)),
        "idle-logged" to fixtures.daybook(null, fixtures.mood(2)),
        "running-no-mood" to fixtures.daybook(fixtures.fast("16_8", "16:8", 16, 9 * 60 + 5), null),
        "idle-no-mood" to fixtures.daybook(null, null),
    )
    private val moodStates: Map<String, WidgetData> = mapOf(
        "faces" to fixtures.moodOnly(fixtures.mood(null)),
        "logged" to fixtures.moodOnly(fixtures.mood(5)),
        "off" to fixtures.moodOnly(null, off = true),
    )

    /** What a launcher draws for a widget of this size: the largest class that fits, else the smallest. */
    private fun entryFor(width: Int, height: Int): SizeF {
        val fits = SIZE_CLASSES.filter { (w, h) -> w <= width && h <= height }
        val (w, h) = fits.maxByOrNull { (w, h) -> w * h } ?: SIZE_CLASSES.minBy { (w, h) -> w * h }
        return SizeF(w, h)
    }

    @Test
    fun shootEverySizeAndState() {
        val sizes = listOf(
            "2x1" to (110 to 50), "3x1" to (180 to 50), "4x1" to (250 to 50),
            "2x2" to (110 to 110), "3x2" to (180 to 110), "4x2" to (250 to 110),
            "2x3" to (110 to 180), "4x3" to (250 to 180), "4x4" to (250 to 250),
        )
        for ((label, size) in sizes) {
            val entry = entryFor(size.first, size.second)
            for ((state, data) in comboStates) {
                WidgetShots.shoot("daybook-$state-$label", size.first, size.second, WidgetComposer.build(context, data, entry.width, entry.height))
            }
            for ((state, data) in moodStates) {
                WidgetShots.shoot("mood-$state-$label", size.first, size.second, WidgetComposer.build(context, data, entry.width, entry.height))
            }
        }
    }

    @Test
    fun theWholeSizeMapStaysFarInsideTheBinderLimit() {
        for ((state, data) in comboStates + moodStates) {
            val parcel = Parcel.obtain()
            try {
                WidgetComposer.build(context, data).writeToParcel(parcel, 0)
                android.util.Log.i("WidgetSize", "widget size map, $state: ${parcel.dataSize()} bytes")
                assertTrue("$state is ${parcel.dataSize()} bytes", parcel.dataSize() < 700_000)
            } finally {
                parcel.recycle()
            }
        }
    }
}
