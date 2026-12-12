package org.myfastingapp.app

import android.Manifest
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import android.content.Context
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.myfastingapp.app.data.SakinaPlanner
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
        val list = app.onNodeWithTag("sakina-today-list")
        list.performScrollToNode(hasSetTextAction())
        app.onNode(hasSetTextAction()).performTextInput(title)
        list.performScrollToNode(hasText("Add task", ignoreCase = true))
        app.onNodeWithText("Add task", ignoreCase = true).performClick()
        val planner = SakinaPlanner(ApplicationProvider.getApplicationContext<Context>())
        app.waitUntil(8_000) { runBlocking { planner.state.first().tasks.any { it.title == title && !it.done } } }
        list.performScrollToNode(hasText(title) and isOff())
        app.waitUntil(5_000) { app.onAllNodes(hasText(title) and isOff()).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText(title).performClick()
        app.waitUntil(5_000) { app.onAllNodes(hasText(title) and isOn()).fetchSemanticsNodes().isNotEmpty() }
        app.onNodeWithText(title).assertIsOn()
        app.activityRule.scenario.recreate()
        app.waitUntil(10_000) { app.onAllNodesWithTag("sakina-today-list").fetchSemanticsNodes().isNotEmpty() }
        list.performScrollToNode(hasText(title) and isOn())
        app.onNodeWithText(title).assertIsOn().performClick()
        app.waitUntil(8_000) { runBlocking { planner.state.first().tasks.any { it.title == title && !it.done } } }
        list.performScrollToNode(hasText(title) and isOff())
        app.onNodeWithText(title).assertIsOff()
        app.onNodeWithText("TODAY").performClick()
        app.onNodeWithText("YOUR PLAN", substring = true).assertIsDisplayed()
    }
}
