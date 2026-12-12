package org.myfastingapp.app

import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.widget.WidgetComposer

/** The mood widget's looks (MOOD_SPEC §3.11) and mood's part of the Daybook widget, drawn as the launcher would. */
@RunWith(AndroidJUnit4::class)
class MoodWidgetProviderTest {
    private val context = ApplicationProvider.getApplicationContext<android.content.Context>()
    private val fixtures = WidgetFixtures(context)

    private fun draw(data: org.myfastingapp.app.widget.WidgetData, width: Float, height: Float): View =
        WidgetComposer.build(context, data, width, height).apply(context, FrameLayout(context))

    @Test
    fun todayEmptyShowsTheFiveFacesRadFirst() {
        val root = draw(fixtures.moodOnly(fixtures.mood(null)), 250f, 110f)
        val faces = root.findViewById<ViewGroup>(R.id.mood_faces)
        assertEquals(View.VISIBLE, faces.visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.mood_summary_row).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.fast_block).visibility)
        assertEquals(listOf("rad", "good", "meh", "bad", "awful"), (0 until faces.childCount).map { faces.getChildAt(it).findViewById<TextView>(R.id.mood_face_name).text.toString() })
        assertEquals("good, mood 4 of 5", faces.getChildAt(1).contentDescription)
    }

    @Test
    fun todayLoggedShowsItsFaceTimeAndAddAnother() {
        val root = draw(fixtures.moodOnly(fixtures.mood(4)), 250f, 50f)
        assertEquals(View.GONE, root.findViewById<View>(R.id.mood_faces).visibility)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.mood_summary_row).visibility)
        assertEquals("good · 9:41 PM", root.findViewById<TextView>(R.id.mood_summary_text).text.toString())
        // The plus alone, 48 dp: its label would leave the time no room beside the face at 4 cells.
        assertEquals("", root.findViewById<TextView>(R.id.mood_add).text.toString())
        assertEquals("Add another entry", root.findViewById<View>(R.id.mood_add).contentDescription)
    }

    @Test
    fun moodOffShowsOneLineAndNothingToTap() {
        val root = draw(fixtures.moodOnly(null, off = true), 250f, 50f)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.mood_off).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.mood_faces).visibility)
        assertEquals("Mood is off in Daybook", root.findViewById<TextView>(R.id.mood_off).text.toString())
        assertFalse(root.hasOnClickListeners())
        // Mood back on: the launcher reapplies the next look onto these same views, so the line must go again.
        WidgetComposer.build(context, fixtures.moodOnly(fixtures.mood(null)), 250f, 50f).reapply(context, root)
        assertEquals(View.GONE, root.findViewById<View>(R.id.mood_off).visibility)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.mood_faces).visibility)
    }

    @Test
    fun aNarrowWidgetGetsOneButtonNotFiveTooSmallFaces() {
        val root = draw(fixtures.moodOnly(fixtures.mood(null)), 110f, 50f)
        assertEquals(View.GONE, root.findViewById<View>(R.id.mood_faces).visibility)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.mood_button).visibility)
        assertEquals("Log your mood", root.findViewById<View>(R.id.mood_button).contentDescription)
    }

    @Test
    fun theDaybookWidgetLeavesMoodOutWhereItIsntWanted() {
        // A family phone, or mood switched off: no mood data at all, and nothing of it on the card.
        val root = draw(fixtures.daybook(fixtures.fast("16_8", "16:8", 16, 5 * 60), mood = null), 250f, 180f)
        assertEquals(View.GONE, root.findViewById<View>(R.id.mood_block).visibility)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.fast_block).visibility)
    }
}
