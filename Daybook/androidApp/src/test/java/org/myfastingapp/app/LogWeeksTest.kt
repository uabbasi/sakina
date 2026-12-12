package org.myfastingapp.app

import org.junit.Assert.assertEquals
import org.junit.Test
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.ui.groupByWeek
import org.myfastingapp.app.ui.groupWeightsByMonth
import java.time.LocalDate
import java.time.ZoneOffset

class LogWeeksTest {
    @Test
    fun weeksInOtherYearsSayTheYearSoNoTwoWeeksShareALabel() {
        // Sep 14 is a Monday in both 2020 and 2026: without the year both weeks read "SEP 14 – 20",
        // and the Log's LazyColumn would crash on the repeated key.
        val zone = ZoneOffset.UTC
        fun fastOn(date: LocalDate, id: Long): FastSession {
            val start = date.atTime(20, 0).toInstant(zone).toEpochMilli()
            return FastSession(id, "16_8", "16:8", 16 * 3_600L, start, start + 16 * 3_600_000L, start, start)
        }
        val sessions = listOf(fastOn(LocalDate.of(2026, 9, 15), 1), fastOn(LocalDate.of(2020, 9, 15), 2))

        val weeks = groupByWeek(sessions, zone, today = LocalDate.of(2026, 10, 14))

        assertEquals(listOf("SEP 14 – 20", "SEP 14 – 20, 2020"), weeks.map { it.second })
        assertEquals(2, weeks.map { it.first }.toSet().size)
    }

    @Test
    fun weighInsGetMonthHeadersWithTheYearInOtherYears() {
        val zone = ZoneOffset.UTC
        fun weighIn(date: LocalDate, id: Long) = WeightEntry(id, 80.0, date.atTime(7, 0).toInstant(zone).toEpochMilli(), 0)
        val weights = listOf(weighIn(LocalDate.of(2020, 3, 2), 1), weighIn(LocalDate.of(2026, 10, 2), 2), weighIn(LocalDate.of(2026, 3, 31), 3), weighIn(LocalDate.of(2026, 10, 9), 4))

        val months = groupWeightsByMonth(weights, zone, today = LocalDate.of(2026, 10, 14))

        assertEquals(listOf("OCT", "MAR", "MAR 2020"), months.map { it.second })
        assertEquals(listOf(listOf(4L, 2L), listOf(3L), listOf(1L)), months.map { month -> month.third.map { it.id } })
    }
}
