package org.myfastingapp.app

import android.Manifest
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.test.rule.GrantPermissionRule
import org.junit.Rule
import org.junit.Test

class SakinaNavigationTest {
    @get:Rule(order = 0) val permissions = GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)
    @get:Rule(order = 1) val app = createAndroidComposeRule<MainActivity>()

    @Test fun offlineTaskPersistsAcrossActivityRecreationAndDaybookStaysReachable() {
        val title = "Plan a walk " + System.nanoTime()
        app.waitUntil(10_000) { app.onAllNodesWithText("SAKINA").fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText("SAKINA").performClick()
        app.onNodeWithText("Daily brief").assertIsDisplayed()
        app.onNode(hasSetTextAction()).performTextInput(title)
        app.onNodeWithText("Add task", ignoreCase = true).performClick()
        app.waitUntil(5_000) { app.onAllNodes(hasText(title) and isOff()).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText(title).performClick()
        app.waitUntil(5_000) { app.onAllNodes(hasText(title) and isOn()).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText(title).assertIsOn()
        app.activityRule.scenario.recreate()
        app.waitUntil(10_000) { app.onAllNodesWithText(title).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText(title).assertIsOn().performClick()
        app.waitUntil(5_000) { app.onAllNodes(hasText(title) and isOff()).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText("TODAY").performClick()
        app.onNodeWithText("YOUR PLAN", substring = true).assertIsDisplayed()
    }
}
