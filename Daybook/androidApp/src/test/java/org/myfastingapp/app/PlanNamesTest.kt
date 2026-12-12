package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Test
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.domain.displayPlanName
import org.myfastingapp.app.domain.fastPhases
import org.myfastingapp.app.domain.spoken
import org.myfastingapp.app.ui.planNameFor

class PlanNamesTest {
    @Test
    fun omadIsWordsOnScreenAndStaysOmadInTheData() {
        assertEquals("One meal", displayPlanName("OMAD"))
        assertEquals("16:8", displayPlanName("16:8"))
        assertEquals("OMAD", FastPlans.builtInById("omad")!!.name)
    }

    @Test
    fun aLoggedFastTakesItsPlanFromItsGoal() {
        assertEquals("16:8", planNameFor(16 * 3600L))
        assertEquals("13:11", planNameFor(13 * 3600L))
        assertEquals("OMAD", planNameFor(23 * 3600L))
        assertEquals("Custom", planNameFor(14 * 3600L + 30 * 60L))
    }

    @Test
    fun phaseBoxesAreSpokenForAScreenReader() {
        val hour = 3_600_000L
        val boxes = fastPhases(13 * hour, 5 * hour)
        assertEquals("0 to 4 hours, Food energy", boxes[0].spoken(lit = false))
        assertEquals("4 to 12 hours, Stored glucose, now", boxes[1].spoken(lit = true))
        val past = fastPhases(13 * hour, 23 * hour)
        assertEquals("18 hours and on, Fat burning, now", past.last().spoken(lit = true))
    }
}
