package org.myfastingapp.app

import android.Manifest
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performCustomAccessibilityActionWithLabel
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTouchInput
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.BeforeClass
import org.myfastingapp.app.domain.FastSession
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class MyFastingAppComposeTest {
    @get:Rule(order = 0)
    val notificationPermissionRule: GrantPermissionRule = GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)

    @get:Rule(order = 1)
    val composeRule = createAndroidComposeRule<MainActivity>()

    @Test
    fun dashboardShowsPrimaryAction() {
        awaitToday()
        composeRule.onNodeWithText("YOUR PLAN", substring = true).assertIsDisplayed()
        composeRule.waitUntil(timeoutMillis = 5_000L) {
            composeRule.onAllNodes(hasText("START FAST") or hasText("HOLD TO", substring = true)).fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Test
    fun yourPlanOpensThePlanSheetAndThereIsNoFastsTab() {
        awaitToday()
        composeRule.onAllNodesWithText("FASTS").assertCountEquals(0)
        composeRule.onNodeWithText("YOUR PLAN", substring = true).performClick()
        composeRule.onNodeWithText("Your plan").assertIsDisplayed()
        composeRule.onNodeWithText("13:11").assertIsDisplayed()
    }

    @Test
    fun holdToEndCancelsOnAnEarlyReleaseThenEndsAndUndoResumesTheSameFast() = withNoData {
        val started = startFromToday()

        // A short press only shows the hint; the fast keeps running.
        composeRule.mainClock.autoAdvance = false
        mainButton().performTouchInput { down(center) }
        composeRule.mainClock.advanceTimeBy(800L)
        mainButton().performTouchInput { up() }
        composeRule.mainClock.autoAdvance = true
        composeRule.waitForIdle()
        assertEquals(started.id, activeFast()?.id)

        // Held to the end: a fast this short is stopped, not saved, and Undo brings the same one back.
        composeRule.mainClock.autoAdvance = false
        mainButton().performTouchInput { down(center) }
        composeRule.mainClock.advanceTimeBy(1_600L)
        mainButton().performTouchInput { up() }
        composeRule.mainClock.autoAdvance = true
        composeRule.waitUntil(5_000L) { composeRule.onAllNodesWithText("Undo").fetchSemanticsNodes().isNotEmpty() }
        composeRule.onNodeWithText("Fasts under 10h aren't saved.").assertIsDisplayed()
        composeRule.onNodeWithText("Fast stopped").assertIsDisplayed()
        assertNull(activeFast())

        composeRule.onNodeWithText("Undo").performClick()
        composeRule.waitUntil(5_000L) { activeFast() != null }
        assertEquals(started, activeFast()?.copy(updatedEpochMillis = started.updatedEpochMillis))
    }

    @OptIn(ExperimentalTestApi::class)
    @Test
    fun withAScreenReaderEndingAsksFirst() = withNoData {
        startFromToday()

        mainButton().performSemanticsAction(SemanticsActions.OnClick)
        composeRule.onNodeWithText("Stop this fast?").assertIsDisplayed()
        composeRule.onNodeWithText("Keep fasting").performClick()
        composeRule.onAllNodesWithText("Stop this fast?").assertCountEquals(0)

        mainButton().performCustomAccessibilityActionWithLabel("End fast")
        composeRule.onNodeWithText("Stop").performClick()
        composeRule.waitUntil(5_000L) { composeRule.onAllNodesWithText("Fast stopped").fetchSemanticsNodes().isNotEmpty() }
        assertNull(activeFast())
    }

    private val app get() = ApplicationProvider.getApplicationContext<MyFastingAppApplication>()

    private fun activeFast(): FastSession? = runBlocking { app.container.repository.activeSession.first() }

    /** Today draws only once the data has loaded. */
    private fun awaitToday() {
        composeRule.waitUntil(5_000L) { composeRule.onAllNodesWithText("YOUR PLAN", substring = true).fetchSemanticsNodes().isNotEmpty() }
    }

    /** The START / HOLD TO … button, whichever it shows. */
    private fun mainButton(): SemanticsNodeInteraction =
        composeRule.onNode(hasText("START FAST") or hasText("HOLD TO", substring = true))

    private fun startFromToday(): FastSession {
        composeRule.waitUntil(5_000L) { composeRule.onAllNodesWithText("START FAST").fetchSemanticsNodes().isNotEmpty() }
        mainButton().performClick()
        composeRule.waitUntil(5_000L) { composeRule.onAllNodesWithText("HOLD TO STOP").fetchSemanticsNodes().isNotEmpty() }
        return activeFast()!!
    }

    // MainActivity uses the installed app's real database: keep what's there and put it back afterwards. Wiping clears
    // the whole settings file, mood's keys too, which the fasting backup doesn't hold, so they're put back as well.
    private fun withNoData(test: () -> Unit) {
        val repository = app.container.repository
        val saved = runBlocking { repository.exportBackupJson(app.container.settingsStore.settings.first()) }
        val moodPrefs = runBlocking { app.container.moodSettings.prefs.first() }
        runBlocking { repository.deleteAllLocalData() }
        try {
            test()
        } finally {
            runBlocking {
                repository.deleteAllLocalData()
                repository.importBackupJson(saved)
                app.container.moodSettings.replace(moodPrefs)
            }
        }
    }

    companion object {
        // MainActivity opens the installed app's real database and settings, so only ever run on "Daybook dev".
        // @BeforeClass runs before the rule launches the activity.
        @BeforeClass
        @JvmStatic
        fun refuseToRunOnTheRealApp() {
            val packageName = ApplicationProvider.getApplicationContext<android.content.Context>().packageName
            check(packageName.endsWith(".dev")) { "Refusing to run against $packageName: it uses the app's real data." }
        }
    }
}
