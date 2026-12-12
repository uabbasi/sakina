package io.abbasi.daybook

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.time.Instant
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone

class LocalDatesTest {
    // 10 PM Saturday in Los Angeles is already 1 AM Sunday in New York.
    private val saturdayNightInLosAngeles = Instant.parse("2026-11-01T05:00:00Z").toEpochMilliseconds()

    @Test
    fun oneMomentFallsOnADifferentDateInEachZone() {
        assertEquals(LocalDate(2026, 10, 31), localDate(saturdayNightInLosAngeles, TimeZone.of("America/Los_Angeles")))
        assertEquals(LocalDate(2026, 11, 1), localDate(saturdayNightInLosAngeles, TimeZone.of("America/New_York")))
    }
}
