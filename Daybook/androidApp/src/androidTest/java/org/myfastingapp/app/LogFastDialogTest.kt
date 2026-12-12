package org.myfastingapp.app

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.myfastingapp.app.domain.FastPlan
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.ui.LogFastDialog

@RunWith(AndroidJUnit4::class)
class LogFastDialogTest {
    @get:Rule
    val composeRule = createComposeRule()

    private var savedTarget: Long? = null

    private fun showDialogWithTarget(hours: String, plan: FastPlan = FastPlans.builtIns.first { it.id == FastPlans.DEFAULT_ID }) {
        composeRule.setContent {
            LogFastDialog(
                selectedPlan = plan,
                onDismiss = {},
                onSave = { _, target, _, _ -> savedTarget = target },
            )
        }
        composeRule.onNodeWithText("Goal (hours)").performTextReplacement(hours)
        composeRule.onNodeWithText("Save").performClick()
    }

    @Test
    fun rejectsTargetOverSevenDays() {
        showDialogWithTarget("169")

        composeRule.onNodeWithText("Target can be at most 168 hours (7 days).").assertIsDisplayed()
        assertNull(savedTarget)
    }

    @Test
    fun refusesFastUnderTenHours() {
        // The dialog's times default to the plan's length, here 9h 30m ending now.
        showDialogWithTarget("9.5", plan = FastPlan("custom", "Custom", 9 * 60 + 30))

        composeRule.onNodeWithText("Fasts under 10h aren't saved. Check the times.").assertIsDisplayed()
        assertNull(savedTarget)
    }

    @Test
    fun acceptsSevenDayTarget() {
        showDialogWithTarget("168")

        composeRule.waitForIdle()
        assertEquals(FastPlans.MAX_TARGET_SECONDS, savedTarget)
    }
}
