package io.abbasi.sakina.rune

import android.app.NotificationManager
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetHost
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.SystemClock
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.nio.file.Files
import java.time.LocalDate
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TimerIntegrationTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val app: Context get() = instrumentation.targetContext

    @Before fun requireSandbox() {
        check(app.packageName == "io.abbasi.sakina.rune.dev.sandbox") {
            "Use the dedicated -PtimerTests sandbox"
        }
    }

    @Test fun rustCreatesOneValidatedSessionAndPreservesUnknownWorkspaces() {
        val dir = Files.createTempDirectory(app.cacheDir.toPath(), "timer-test")
        val day = LocalDate.now().toString()
        fun read(start: Boolean) = DaybookBridge.snapshot(dir.toString(), start, day, System.currentTimeMillis())
        assertTrue(JSONObject(requireNotNull(read(false))).isNull("active"))
        val started = JSONObject(requireNotNull(read(true))).getJSONObject("active")
        assertEquals(57600, started.getInt("seconds"))
        assertEquals(started.getLong("start"), JSONObject(requireNotNull(read(true))).getJSONObject("active").getLong("start"))
        val file = dir.resolve("workspace.json")
        assertEquals(1, JSONObject(file.toFile().readText()).getJSONObject("journal").getJSONArray("sessions").length())
        file.toFile().writeText( """{"version":999}""")
        assertNull(read(true))
        assertEquals("""{"version":999}""", file.toFile().readText())
    }

    @Test fun widgetProvidersAndRemoteViewsCoverIdleActiveAndMoodStates() {
        val manager = AppWidgetManager.getInstance(app)
        for (provider in listOf(DaybookWidget::class.java, MoodWidget::class.java)) {
            assertTrue(manager.installedProviders.any { it.provider == ComponentName(app, provider) })
        }
        val now = System.currentTimeMillis()
        val active = Fast(now - 120000, 3600, "Food energy")
        instrumentation.runOnMainSync {
            val parent = FrameLayout(app)
            for (data in listOf(null, Snapshot(), Snapshot(active = active, moodEnabled = true),
                    Snapshot(moodEnabled = true, moodLevel = 4, moodMinute = 450))) {
                for (mood in listOf(false, true)) for (width in listOf(110, 180, 250)) {
                    for (height in listOf(40, 100, 150, 200)) {
                        val views = Widgets.render(app, data, now, width, height, mood)
                        val view = views.apply(app, parent)
                        if (!mood && data?.active != null) {
                            assertEquals(android.view.View.VISIBLE, view.findViewById<TextView>(R.id.clock).visibility)
                        }
                        if (mood && data?.moodEnabled == true && data.moodLevel == null && width >= 180) {
                            assertEquals(5, view.findViewById<LinearLayout>(R.id.faces).childCount)
                        }
                    }
                }
            }
        }
    }

    private fun eventually(predicate: () -> Boolean) {
        val deadline = SystemClock.elapsedRealtime() + 5000
        while (SystemClock.elapsedRealtime() < deadline) {
            if (predicate()) return
            SystemClock.sleep(50)
        }
        fail("Timed out waiting for the Android timer")
    }

    @Test fun launcherCanBindBothProvidersAndReceiveSizedRemoteViews() {
        val manager = AppWidgetManager.getInstance(app)
        val host = AppWidgetHost(app, 42)
        val ids = listOf(DaybookWidget::class.java, MoodWidget::class.java).map { provider ->
            val id = host.allocateAppWidgetId()
            assertTrue("Grant appwidget binding to sandbox", manager.bindAppWidgetIdIfAllowed(id, ComponentName(app, provider)))
            id
        }
        try {
            val now = System.currentTimeMillis()
            val placed = Widgets.update(app, DaybookBridge.read(app, false, now), now)
            assertTrue(placed.fast && placed.mood)
            for (id in ids) assertNotNull(manager.getAppWidgetInfo(id))
        } finally {
            host.deleteHost()
        }
    }

    @Test fun goalMustMatchTheCurrentTimerAndItsDeadline() {
        val notifications = app.getSystemService(NotificationManager::class.java)
        val active = requireNotNull(DaybookBridge.read(app, true, System.currentTimeMillis())?.active)
        fun hasGoal() = notifications.activeNotifications.any { it.id == 3501 }
        fun alarm(at: Long) = Intent(Kind.GOAL.name).putExtra("at", at)
        notifications.cancel(3501)
        eventually { !hasGoal() }
        try {
            TimerController.sync(app, alarm(active.end - 1), active.end)
            assertFalse(hasGoal())
            TimerController.sync(app, alarm(active.end), active.end)
            eventually { hasGoal() }
        } finally {
            notifications.cancel(3501)
            TimerController.sync(app, Intent(OPEN))
        }
    }

    @Test fun widgetStartShowsACardAndDismissalLastsUntilReopen() {
        val notifications = app.getSystemService(NotificationManager::class.java)
        assertTrue("Grant POST_NOTIFICATIONS to the sandbox", notifications.areNotificationsEnabled())
        TimerController.submit(app, Intent(OPEN))
        app.timerAction(START).send()
        fun card() = notifications.activeNotifications.firstOrNull { it.id == CARD_ID }?.notification
        eventually { card() != null }
        val active = requireNotNull(DaybookBridge.read(app, false, System.currentTimeMillis())?.active)
        assertEquals(57600L, active.seconds)
        val notification = requireNotNull(card())
        assertEquals(android.app.Notification.VISIBILITY_PRIVATE, notification.visibility)
        notification.deleteIntent.send()
        eventually { card() == null }
        TimerController.submit(app, Intent(TICK))
        TimerController.submit(app, Intent(OPEN))
        eventually { card() != null }
    }
}
