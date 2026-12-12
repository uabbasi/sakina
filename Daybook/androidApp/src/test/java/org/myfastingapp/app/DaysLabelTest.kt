package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Test
import org.myfastingapp.app.ui.daysLabel
import java.time.DayOfWeek
import java.time.DayOfWeek.FRIDAY
import java.time.DayOfWeek.MONDAY
import java.time.DayOfWeek.SATURDAY
import java.time.DayOfWeek.SUNDAY
import java.time.DayOfWeek.WEDNESDAY
import java.util.Locale

class DaysLabelTest {
    private val sundayFirst = listOf(SUNDAY) + DayOfWeek.entries.take(6)

    private fun label(vararg days: DayOfWeek) = daysLabel(days.toSet(), sundayFirst, Locale.US)

    @Test
    fun namesCommonSetsAndListsTheRestInWeekOrder() {
        assertEquals("Every day", label(*DayOfWeek.entries.toTypedArray()))
        assertEquals("Weekdays", label(*DayOfWeek.entries.take(5).toTypedArray()))
        assertEquals("Weekends", label(SUNDAY, SATURDAY))
        assertEquals("No days", label())
        assertEquals("Sun, Mon, Wed, Fri", label(FRIDAY, WEDNESDAY, MONDAY, SUNDAY))
    }
}
