package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Test
import org.myfastingapp.app.ui.EndSummary
import org.myfastingapp.app.ui.endSummary

class EndSummaryTest {
    private val hour = 3_600_000L
    private val minute = 60_000L
    private val goal16 = 16 * hour

    @Test
    fun underTenHoursSaysItWasntSaved() {
        assertEquals(
            EndSummary("Stopped at 6h 12m.", "Fasts under 10h aren't saved.", goalMet = false, saved = false),
            endSummary(6 * hour + 12 * minute + 59_000L, goal16),
        )
        assertEquals(false, endSummary(10 * hour - 1L, goal16).saved)
        // Not "Stopped at 0m."
        assertEquals("Stopped.", endSummary(59_000L, goal16).title)
        assertEquals("Stopped at 1m.", endSummary(minute, goal16).title)
    }

    @Test
    fun fromTenHoursToTheGoalStillCounts() {
        assertEquals(EndSummary("Ended at 10h.", "That still counts.", goalMet = false, saved = true), endSummary(10 * hour, goal16))
        assertEquals("Ended at 12h 10m.", endSummary(12 * hour + 10 * minute, goal16).title)
    }

    @Test
    fun atOrPastTheGoalIsComplete() {
        assertEquals(
            EndSummary("Fast complete · 16h", "Break it gently when you're ready.", goalMet = true, saved = true),
            endSummary(goal16, goal16),
        )
        assertEquals("Fast complete · 16h 20m", endSummary(16 * hour + 20 * minute, goal16).title)
    }
}
