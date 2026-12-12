package io.abbasi.daybook

import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.datetime.TimeZone

class LocalDatesHostTest {
    @Test
    fun agreesWithJavaTimeHourByHourAcrossTheFallBackWeekend() {
        val zone = "America/Los_Angeles"
        val fridayMidnightUtc = java.time.Instant.parse("2026-10-30T00:00:00Z").toEpochMilli()
        for (hour in 0 until 96) {
            val millis = fridayMidnightUtc + hour * 3_600_000L
            val expected = java.time.Instant.ofEpochMilli(millis).atZone(ZoneId.of(zone)).toLocalDate()
            assertEquals(expected.toString(), localDate(millis, TimeZone.of(zone)).toString(), "hour $hour")
        }
    }
}
