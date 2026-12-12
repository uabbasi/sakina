package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Test
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.domain.FastingPhases
import org.myfastingapp.app.domain.fastPhases
import org.myfastingapp.app.domain.indexForElapsed
import org.myfastingapp.app.domain.planPhases

class PlanPhasesTest {
    private fun labels(hours: Double) = planPhases((hours * HOUR).toLong()).map { it.label }
    private fun names(hours: Double) = planPhases((hours * HOUR).toLong()).map { it.phase.title }
    private fun plan(id: String) = FastPlans.builtInById(id)!!.fastingMinutes / 60.0

    @Test
    fun boxesEndAtEachPlansTarget() {
        assertEquals(listOf("0-4h", "4-12h", "12-13h"), labels(plan("13_11")))
        assertEquals(listOf("0-4h", "4-12h", "12-16h"), labels(plan("16_8")))
        assertEquals(listOf("0-4h", "4-12h", "12-18h"), labels(plan("18_6")))
        assertEquals(listOf("0-4h", "4-12h", "12-18h", "18-20h"), labels(plan("20_4")))
        assertEquals(listOf("0-4h", "4-12h", "12-18h", "18-23h"), labels(plan("omad")))
        assertEquals(listOf("0-4h", "4-12h", "12-18h", "18-24h"), labels(plan("24h")))
        assertEquals(listOf("0-4h", "4-10h"), labels(10.0))
        assertEquals(listOf("0-4h", "4-12h", "12-18h", "18-24h", "24-36h"), labels(36.0))
        assertEquals(listOf("0-4h", "4-12h", "12-13h 30m"), labels(13.5))
    }

    @Test
    fun namesUnderTheBoxesMatch() {
        assertEquals(listOf("Food energy", "Stored glucose", "Fat switch"), names(16.0))
        assertEquals(listOf("Food energy", "Stored glucose"), names(10.0))
        assertEquals("Extended fast", names(36.0).last())
    }

    @Test
    fun lastBoxStaysCurrentPastTheGoal() {
        val boxes = planPhases(16 * HOUR)
        assertEquals(0, boxes.indexForElapsed(0))
        assertEquals(1, boxes.indexForElapsed(4 * HOUR))
        assertEquals(2, boxes.indexForElapsed(12 * HOUR))
        assertEquals(2, boxes.indexForElapsed(30 * HOUR))
        assertEquals(16 * HOUR, boxes.last().endMillis)
    }

    @Test
    fun pastTheGoalTheBoxesRunOnToTheRealPhase() {
        fun at(target: Long, elapsed: Long?) = fastPhases(target, elapsed).let { boxes ->
            boxes.map { it.label } to elapsed?.let { boxes[boxes.indexForElapsed(it)].phase.title }
        }
        // Before the goal, and not fasting, the plan's own boxes.
        assertEquals(listOf("0-4h", "4-12h", "12-13h") to null, at(13 * HOUR, null))
        assertEquals(listOf("0-4h", "4-12h", "12-13h") to "Fat switch", at(13 * HOUR, 13 * HOUR - 1))
        // At the goal the last box opens; at 23h on 13:11 Fat burning is lit, as the card says.
        assertEquals(listOf("0-4h", "4-12h", "12h+") to "Fat switch", at(13 * HOUR, 13 * HOUR))
        assertEquals(listOf("0-4h", "4-12h", "12-18h", "18h+") to "Fat burning", at(13 * HOUR, 23 * HOUR))
        assertEquals(FastingPhases.forElapsed(23 * HOUR).title, at(13 * HOUR, 23 * HOUR).second)
        assertEquals(listOf("0-4h", "4-12h", "12-18h", "18-24h", "24h+") to "Extended fast", at(16 * HOUR, 30 * HOUR))
    }

    private companion object {
        const val HOUR = 3_600_000L
    }
}
