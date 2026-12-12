package org.myfastingapp.app

import android.appwidget.AppWidgetManager
import android.content.Intent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.BeforeClass
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.widget.MyFastingAppWidgetProvider
import org.myfastingapp.app.widget.WidgetComposer
import org.myfastingapp.app.widget.WidgetData

@RunWith(AndroidJUnit4::class)
class MyFastingAppWidgetProviderTest {
    @Test
    fun widgetProviderIsDiscoverableByAppWidgetManager() {
        val context = ApplicationProvider.getApplicationContext<android.content.Context>()
        assertNotNull(MyFastingAppWidgetProvider())
        assertNotNull(AppWidgetManager.getInstance(context))
    }

    private val context = ApplicationProvider.getApplicationContext<android.content.Context>()
    private val fixtures = WidgetFixtures(context)

    private fun draw(data: WidgetData, width: Float, height: Float): View =
        WidgetComposer.build(context, data, width, height).apply(context, FrameLayout(context))

    @Test
    fun idleWidgetRendersStartState() {
        val root = draw(fixtures.daybook(null, mood = null), 250f, 180f)
        assertNotNull(root.findViewById<View>(android.R.id.background).background)
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.idle_title).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.fast_time_row).visibility)
        assertTrue(root.findViewById<TextView>(R.id.idle_title).text.contains("Ready"))
        assertTrue(root.findViewById<TextView>(R.id.idle_detail).text.contains("16:8"))
        assertTrue(root.findViewById<TextView>(R.id.fast_start).text.contains("Start"))
        assertEquals(View.VISIBLE, root.findViewById<View>(R.id.fast_start).visibility)
    }

    @Test
    fun activeWidgetRendersProgressState() {
        val root = draw(fixtures.daybook(fixtures.fast("16_8", "16:8", 16, 8 * 60), mood = null), 250f, 180f)

        assertEquals(View.GONE, root.findViewById<View>(R.id.idle_title).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.fast_start).visibility)
        assertEquals("Stored glucose", root.findViewById<TextView>(R.id.fast_phase).text.toString())
        assertTrue(root.findViewById<TextView>(R.id.fast_status).text.startsWith("16:8 · goal at "))
        assertEquals("8h", root.findViewById<TextView>(R.id.fast_time).text.toString())
        assertTrue(root.findViewById<TextView>(R.id.fast_remaining).text.contains("to go"))
        // A 16:8 has three boxes, the last ending at its goal.
        assertEquals("4-12h", root.findViewById<TextView>(R.id.fast_box_1).text.toString())
        assertEquals("12-16h", root.findViewById<TextView>(R.id.fast_box_2).text.toString())
        assertEquals("4 to 12 hours, Stored glucose, now", root.findViewById<View>(R.id.fast_box_1).contentDescription)
        assertEquals(View.GONE, root.findViewById<View>(R.id.fast_box_3).visibility)
        assertEquals(View.GONE, root.findViewById<View>(R.id.fast_box_4).visibility)
    }

    @Test
    fun pastTheGoalTheBoxesRunOnAndTheWordsMatchTodayAndTheCard() {
        val root = draw(fixtures.daybook(fixtures.fast("13_11", "13:11", 13, 23 * 60 + 14), mood = null), 250f, 180f)
        assertEquals("Goal reached · Fat burning", root.findViewById<TextView>(R.id.fast_phase).text.toString())
        assertEquals("23h 14m", root.findViewById<TextView>(R.id.fast_time).text.toString())
        assertEquals("10h 14m past goal", root.findViewById<TextView>(R.id.fast_remaining).text.toString())
        assertEquals("18h+", root.findViewById<TextView>(R.id.fast_box_3).text.toString())
    }

    @Test
    fun aSmallerWidgetDropsDetailNotTheTimer() {
        val data = fixtures.daybook(fixtures.fast("16_8", "16:8", 16, 8 * 60), mood = null)
        // One row, narrow: the timer alone.
        val line = draw(data, 110f, 50f)
        assertEquals("8h", line.findViewById<TextView>(R.id.fast_time).text.toString())
        assertEquals(View.GONE, line.findViewById<View>(R.id.fast_remaining).visibility)
        assertEquals(View.GONE, line.findViewById<View>(R.id.fast_bar).visibility)
        assertEquals(View.GONE, line.findViewById<View>(R.id.fast_phase).visibility)
        // A tile: thin unlabelled segments.
        val tile = draw(data, 250f, 110f)
        assertEquals(View.VISIBLE, tile.findViewById<View>(R.id.fast_bar).visibility)
        assertEquals("", tile.findViewById<TextView>(R.id.fast_box_1).text.toString())
    }

    @Test
    fun theDaybookWidgetShowsMoodBesideTheFastOnYourOwnPhone() {
        val data = fixtures.daybook(fixtures.fast("16_8", "16:8", 16, 8 * 60), fixtures.mood(null))
        // Wide and tall: the five named faces under the fast.
        val full = draw(data, 250f, 180f)
        assertEquals(View.VISIBLE, full.findViewById<View>(R.id.mood_faces).visibility)
        assertEquals("rad", full.findViewById<ViewGroup>(R.id.mood_faces).getChildAt(0).findViewById<TextView>(R.id.mood_face_name).text.toString())
        // A one-row widget that's wide enough: the fast, and one mood button.
        val line = draw(data, 250f, 50f)
        assertEquals(View.VISIBLE, line.findViewById<View>(R.id.mood_button).visibility)
        assertEquals(View.GONE, line.findViewById<View>(R.id.mood_faces).visibility)
        // A narrow one-row widget has no room for either.
        assertEquals(View.GONE, draw(data, 110f, 50f).findViewById<View>(R.id.mood_block).visibility)
    }

    @Test
    fun widgetStartActionStartsAFast() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<MyFastingAppApplication>()
        val context = app.applicationContext
        val repository = app.container.repository
        // This runs against the app's real database, so keep whatever is there and put it back afterwards, mood's
        // settings too: wiping clears the whole settings file, and the fasting backup doesn't hold them.
        val saved = repository.exportBackupJson(app.container.settingsStore.settings.first())
        val moodPrefs = app.container.moodSettings.prefs.first()
        repository.deleteAllLocalData()
        try {
            startFromWidget(app)
        } finally {
            repository.importBackupJson(saved)
            app.container.moodSettings.replace(moodPrefs)
        }
    }

    // The widget's end button only opens the app, so there is no end broadcast to test.
    private suspend fun startFromWidget(app: MyFastingAppApplication) {
        val context = app.applicationContext
        context.sendBroadcast(
            Intent(context, MyFastingAppWidgetProvider::class.java)
                .setAction(MyFastingAppWidgetProvider.ACTION_START_DEFAULT),
        )
        waitUntil { app.container.repository.activeSession.first() != null }

        val sessions = app.container.repository.allSessionsSnapshot()
        assertEquals(1, sessions.size)
        assertEquals(UserSettings().defaultPlan.name, sessions.single().planName)
    }

    private suspend fun waitUntil(timeoutMillis: Long = 5_000L, condition: suspend () -> Boolean) {
        val deadline = System.currentTimeMillis() + timeoutMillis
        while (System.currentTimeMillis() < deadline) {
            if (condition()) return
            delay(100L)
        }
        fail("Condition was not met within $timeoutMillis ms.")
    }

    companion object {
        // widgetStartActionStartsAFast wipes the installed app's data, so only ever run on "Daybook dev".
        @BeforeClass
        @JvmStatic
        fun refuseToRunOnTheRealApp() {
            val packageName = ApplicationProvider.getApplicationContext<android.content.Context>().packageName
            check(packageName.endsWith(".dev")) { "Refusing to run against $packageName: it wipes the app's data." }
        }
    }
}
