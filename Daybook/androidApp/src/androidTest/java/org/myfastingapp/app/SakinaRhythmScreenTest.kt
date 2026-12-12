package org.myfastingapp.app

import android.Manifest
import android.content.Context
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.test.core.app.ApplicationProvider
import androidx.test.rule.GrantPermissionRule
import java.time.LocalDate
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.myfastingapp.app.data.PhoneRhythm
import org.myfastingapp.app.data.RhythmChoices

class SakinaRhythmScreenTest {
    @get:Rule(order = 0) val permissions = GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)
    @get:Rule(order = 1) val app = createAndroidComposeRule<MainActivity>()

    @Test fun fictionalBriefPlanAndMeetingSourceStaySeparateFromPersonalPlans(): Unit = runBlocking {
        val context = ApplicationProvider.getApplicationContext<Context>()
        check(context.packageName.endsWith(".dev"))
        val date = LocalDate.now()
        val store = PhoneRhythm(context)
        val previous = store.choices(date, true).first()
        val personal = store.choices(date, false).first()
        store.choose(date, true) { RhythmChoices(date.toString()) }
        fun tap(text: String) {
            app.waitUntil(8_000) { app.onAllNodesWithText(text, ignoreCase = true).fetchSemanticsNodes().isNotEmpty() }
            app.onNodeWithText(text, ignoreCase = true).performScrollTo().performClick()
        }
        try {
            app.waitUntil(10_000) { app.onAllNodesWithText("SAKINA").fetchSemanticsNodes().isNotEmpty() }
            app.onNodeWithText("SAKINA").performClick()
            tap("Try a fictional day")
            app.waitUntil(8_000) { app.onAllNodesWithText("Fictional day · 1 of 3").fetchSemanticsNodes().isNotEmpty() }
            app.onNodeWithText("Phone tasks").assertDoesNotExist()
            tap("Make a plan")
            tap("Add to day plan")
            app.waitUntil(5_000) { app.onAllNodesWithText("Remove from plan").fetchSemanticsNodes().isNotEmpty() }
            assertTrue(store.choices(date, true).first().saved.any { it.id == "example-print" })
            tap("Open meeting prep")
            tap("Open source · Harbor workshop.md")
            app.onNodeWithText("Who will lead the first exercise?", substring = true).assertExists()
            app.onNodeWithText("Close", ignoreCase = true).performClick()
            tap("Finish example")
            app.onNodeWithText("Daily brief").assertExists()
            val after = store.choices(date, false).first()
            assertEquals(personal.saved, after.saved)
            assertEquals(personal.dismissed, after.dismissed)
        } finally {
            store.choose(date, true) { previous }
        }
    }
}
